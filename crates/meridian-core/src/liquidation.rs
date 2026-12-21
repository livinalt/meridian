use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::lending::{LendingAdapter, LendingPosition, LendingProtocolDescriptor};
use crate::market_data::MarketDataSnapshot;
use crate::model::{AssetId, ExecutionDomain};
use crate::strategy::{
    OpportunityCandidate, Strategy, StrategyDescriptor, StrategyError, StrategyId, StrategyKind,
};

const BPS_DENOMINATOR: u128 = 10_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiquidationConfig {
    pub id: StrategyId,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub protocol: LendingProtocolDescriptor,
    pub max_position_age_secs: u64,
    pub min_repay_value_quote: u128,
    pub max_repay_value_quote: u128,
    pub estimated_gas_cost: i128,
}

impl LiquidationConfig {
    pub fn validate(&self) -> Result<(), StrategyError> {
        if self.id.trim().is_empty()
            || self.name.trim().is_empty()
            || self.version.trim().is_empty()
        {
            return Err(StrategyError::InvalidConfiguration(
                "strategy id, name, and version must be non-empty".into(),
            ));
        }
        self.protocol
            .validate()
            .map_err(|e| StrategyError::InvalidConfiguration(e.to_string()))?;

        if self.min_repay_value_quote == 0
            || self.min_repay_value_quote > self.max_repay_value_quote
        {
            return Err(StrategyError::InvalidConfiguration(
                "repay bounds must satisfy 0 < min_repay_value_quote <= max_repay_value_quote"
                    .into(),
            ));
        }
        if self.estimated_gas_cost < 0 {
            return Err(StrategyError::InvalidConfiguration(
                "estimated_gas_cost must be non-negative".into(),
            ));
        }
        Ok(())
    }
}

/// Deterministic liquidation strategy backed by a verified `LendingAdapter`.
pub struct LiquidationStrategy {
    config: LiquidationConfig,
    adapter: Arc<dyn LendingAdapter>,
}

impl LiquidationStrategy {
    pub fn new(
        config: LiquidationConfig,
        adapter: Arc<dyn LendingAdapter>,
    ) -> Result<Self, StrategyError> {
        config.validate()?;
        if adapter.protocol() != &config.protocol {
            return Err(StrategyError::InvalidConfiguration(
                "adapter protocol descriptor does not match strategy config".into(),
            ));
        }
        Ok(Self { config, adapter })
    }

    pub fn config(&self) -> &LiquidationConfig {
        &self.config
    }

    fn is_position_eligible(&self, pos: &LendingPosition, reference_time_unix: u64) -> bool {
        if !pos.is_liquidatable() {
            return false;
        }
        if !self
            .config
            .protocol
            .allowed_debt_assets
            .contains(&pos.debt_asset)
            || !self
                .config
                .protocol
                .allowed_collateral_assets
                .contains(&pos.collateral_asset)
        {
            return false;
        }
        reference_time_unix >= pos.observed_at_unix
            && reference_time_unix - pos.observed_at_unix <= self.config.max_position_age_secs
    }
}

impl Strategy for LiquidationStrategy {
    fn descriptor(&self) -> StrategyDescriptor {
        StrategyDescriptor {
            id: self.config.id.clone(),
            name: self.config.name.clone(),
            version: self.config.version.clone(),
            kind: StrategyKind::Liquidation,
            enabled: self.config.enabled,
        }
    }

    fn evaluate(
        &self,
        snapshot: &MarketDataSnapshot,
    ) -> Result<Vec<OpportunityCandidate>, StrategyError> {
        if !self.config.enabled {
            return Err(StrategyError::Disabled(self.config.id.clone()));
        }

        snapshot
            .validate()
            .map_err(|e| StrategyError::InvalidMarketData(e.to_string()))?;

        if snapshot.network != self.config.protocol.network {
            return Ok(Vec::new());
        }

        let lending_snapshot = self
            .adapter
            .snapshot_positions()
            .map_err(|e| StrategyError::Evaluation(e.to_string()))?;

        lending_snapshot
            .validate(&self.config.protocol)
            .map_err(|e| StrategyError::InvalidMarketData(e.to_string()))?;

        if snapshot.observed_at_unix < lending_snapshot.observed_at_unix
            || snapshot.observed_at_unix - lending_snapshot.observed_at_unix
                > self.config.max_position_age_secs
        {
            return Err(StrategyError::InvalidMarketData(
                "lending snapshot is stale relative to market snapshot".into(),
            ));
        }

        let mut candidates = Vec::new();
        for pos in &lending_snapshot.positions {
            if !self.is_position_eligible(pos, snapshot.observed_at_unix) {
                continue;
            }

            let Some((repay_value, bonus_value)) = compute_liquidation_bonus(
                pos,
                &self.config.protocol,
                self.config.max_repay_value_quote,
            ) else {
                continue;
            };

            if repay_value < self.config.min_repay_value_quote || bonus_value == 0 {
                continue;
            }

            let Ok(gross_profit) = i128::try_from(bonus_value) else {
                continue;
            };

            candidates.push(OpportunityCandidate {
                id: format!(
                    "{}:{}:{}:{}",
                    self.config.id, lending_snapshot.sequence, pos.position_id, repay_value
                ),
                strategy_id: self.config.id.clone(),
                domain: ExecutionDomain::new(&snapshot.network),
                input_asset: AssetId::new(&pos.debt_asset),
                output_asset: AssetId::new(&pos.collateral_asset),
                expected_gross_profit: gross_profit,
                estimated_costs: self.config.estimated_gas_cost,
                observed_at_unix: pos.observed_at_unix.min(snapshot.observed_at_unix),
                confidence: Some(1.0),
            });
        }

        Ok(candidates)
    }
}

/// Computes `(repay_value_quote, expected_bonus_quote)` using conservative integer floor division.
pub fn compute_liquidation_bonus(
    pos: &LendingPosition,
    protocol: &LendingProtocolDescriptor,
    max_repay_value_quote: u128,
) -> Option<(u128, u128)> {
    if !pos.is_liquidatable() {
        return None;
    }
    let close_cap = pos
        .debt_value_quote
        .checked_mul(u128::from(protocol.close_factor_bps))?
        / BPS_DENOMINATOR;

    // Cannot seize more collateral value than exists after bonus.
    let bonus_factor = BPS_DENOMINATOR.checked_add(u128::from(protocol.liquidation_bonus_bps))?;
    let collateral_backed_cap =
        pos.collateral_value_quote.checked_mul(BPS_DENOMINATOR)? / bonus_factor;

    let repay_value = close_cap
        .min(max_repay_value_quote)
        .min(collateral_backed_cap);
    if repay_value == 0 {
        return None;
    }

    let bonus_value =
        repay_value.checked_mul(u128::from(protocol.liquidation_bonus_bps))? / BPS_DENOMINATOR;
    Some((repay_value, bonus_value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lending::{InMemoryLendingAdapter, LendingSnapshot};
    use crate::market_data::{FreshnessPolicy, PoolState, SourceHealth, SourceId, SourceStatus};
    use crate::pipeline::{OpportunityPipeline, PipelineContext};
    use crate::risk::{ExecutionMode, RiskPolicy};
    use crate::strategy::StrategyRegistry;

    fn verified_protocol() -> LendingProtocolDescriptor {
        LendingProtocolDescriptor {
            protocol_id: "blend-stellar-v1".into(),
            network: "stellar-testnet".into(),
            audit_verified: true,
            allowed_debt_assets: ["USDC".into()].into_iter().collect(),
            allowed_collateral_assets: ["XLM".into()].into_iter().collect(),
            liquidation_bonus_bps: 500, // 5%
            close_factor_bps: 5_000,    // 50%
        }
    }

    fn position(
        id: &str,
        debt_val: u128,
        collateral_val: u128,
        observed_at: u64,
    ) -> LendingPosition {
        LendingPosition {
            position_id: id.into(),
            protocol_id: "blend-stellar-v1".into(),
            network: "stellar-testnet".into(),
            borrower: "GABC...".into(),
            debt_asset: "USDC".into(),
            collateral_asset: "XLM".into(),
            debt_amount: debt_val,
            collateral_amount: collateral_val,
            debt_value_quote: debt_val,
            collateral_value_quote: collateral_val,
            liquidation_threshold_bps: 8_000, // 80%
            observed_at_unix: observed_at,
        }
    }

    fn market_snapshot(observed_at: u64) -> MarketDataSnapshot {
        MarketDataSnapshot {
            source_id: SourceId("stellar-horizon-fixture".into()),
            sequence: 1,
            observed_at_unix: observed_at,
            network: "stellar-testnet".into(),
            pools: vec![PoolState {
                pool_id: "p-1".into(),
                venue: "soroswap".into(),
                network: "stellar-testnet".into(),
                asset_a: "XLM".into(),
                asset_b: "USDC".into(),
                reserve_a: 100_000,
                reserve_b: 10_000,
                fee_bps: 30,
            }],
        }
    }

    fn default_config(protocol: LendingProtocolDescriptor) -> LiquidationConfig {
        LiquidationConfig {
            id: "stellar-liquidation".into(),
            name: "Stellar Liquidation".into(),
            version: "0.1.0".into(),
            enabled: true,
            protocol,
            max_position_age_secs: 30,
            min_repay_value_quote: 100,
            max_repay_value_quote: 10_000,
            estimated_gas_cost: 15,
        }
    }

    #[test]
    fn rejects_unverified_lending_protocol() {
        let mut protocol = verified_protocol();
        protocol.audit_verified = false;
        let cfg = default_config(protocol);
        assert!(matches!(
            cfg.validate(),
            Err(StrategyError::InvalidConfiguration(_))
        ));
    }

    #[test]
    fn detects_undercollateralized_positions_and_skips_healthy_ones() {
        let protocol = verified_protocol();
        let lending_snap = LendingSnapshot {
            protocol_id: "blend-stellar-v1".into(),
            network: "stellar-testnet".into(),
            sequence: 10,
            observed_at_unix: 1_000,
            positions: vec![
                // Healthy: 20_000 * 0.80 = 16_000 > 10_000 debt (HF = 1.60)
                position("pos-healthy", 10_000, 20_000, 1_000),
                // Liquidatable: 11_000 * 0.80 = 8_800 < 10_000 debt (HF = 0.88)
                position("pos-liq", 10_000, 11_000, 1_000),
            ],
        };

        let adapter =
            Arc::new(InMemoryLendingAdapter::new(protocol.clone(), lending_snap).unwrap());
        let strategy = LiquidationStrategy::new(default_config(protocol), adapter).unwrap();

        let candidates = strategy.evaluate(&market_snapshot(1_005)).unwrap();
        assert_eq!(candidates.len(), 1);
        let opp = &candidates[0];
        // Close factor 50% of 10_000 = 5_000 repay; 5% bonus = 250 gross profit
        assert_eq!(opp.expected_gross_profit, 250);
        assert_eq!(opp.expected_net_profit(), 235);
        assert!(opp.id.contains("pos-liq"));
    }

    #[test]
    fn integrates_with_pipeline() {
        let protocol = verified_protocol();
        let lending_snap = LendingSnapshot {
            protocol_id: "blend-stellar-v1".into(),
            network: "stellar-testnet".into(),
            sequence: 11,
            observed_at_unix: 1_000,
            positions: vec![position("pos-liq", 10_000, 11_000, 1_000)],
        };

        let adapter =
            Arc::new(InMemoryLendingAdapter::new(protocol.clone(), lending_snap).unwrap());
        let strategy = LiquidationStrategy::new(default_config(protocol), adapter).unwrap();

        let mut registry = StrategyRegistry::new();
        registry.register(Box::new(strategy)).unwrap();

        let health = SourceHealth {
            source_id: SourceId("stellar-horizon-fixture".into()),
            status: SourceStatus::Healthy,
            checked_at_unix: 1_005,
            last_success_at_unix: Some(1_000),
            detail: None,
        };
        let policy = RiskPolicy {
            max_trade_notional: 20_000,
            min_expected_net_profit: 100,
            max_data_age_secs: 30,
            max_daily_loss: 1_000,
            live_enabled: false,
        };
        let ctx = PipelineContext {
            now_unix: 1_005,
            mode: ExecutionMode::Paper,
            trade_notional: 5_000,
            realized_daily_pnl: 0,
            kill_switch_active: false,
        };

        let report = OpportunityPipeline::evaluate(
            &registry,
            &market_snapshot(1_005),
            &health,
            FreshnessPolicy {
                max_snapshot_age_secs: 30,
            },
            &policy,
            ctx,
            None,
        )
        .unwrap();

        assert_eq!(report.approved.len(), 1);
        assert_eq!(report.approved[0].expected_net_profit, 235);
    }
}
