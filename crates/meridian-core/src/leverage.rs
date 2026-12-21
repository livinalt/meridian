use serde::{Deserialize, Serialize};

use crate::lending::LendingProtocolDescriptor;
use crate::market_data::MarketDataSnapshot;
use crate::model::{AssetId, ExecutionDomain};
use crate::strategy::{
    OpportunityCandidate, Strategy, StrategyDescriptor, StrategyError, StrategyId, StrategyKind,
};

const BPS_DENOMINATOR: u128 = 10_000;
const LEVERAGE_STEP_BPS: u32 = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeverageConfig {
    pub id: StrategyId,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub protocol: LendingProtocolDescriptor,
    pub collateral_asset: String,
    pub debt_asset: String,
    pub liquidation_threshold_bps: u32,
    pub max_leverage_bps: u32,
    pub min_post_trade_health_factor_bps: u32,
    pub stress_collateral_drop_bps: u32,
    pub min_stressed_health_factor_bps: u32,
    pub base_collateral_quote: u128,
    pub collateral_yield_bps: u32,
    pub borrow_cost_bps: u32,
    pub estimated_gas_cost: i128,
}

impl LeverageConfig {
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

        if !self
            .protocol
            .allowed_collateral_assets
            .contains(&self.collateral_asset)
        {
            return Err(StrategyError::InvalidConfiguration(
                "collateral_asset is not in protocol allowed_collateral_assets".into(),
            ));
        }
        if !self.protocol.allowed_debt_assets.contains(&self.debt_asset) {
            return Err(StrategyError::InvalidConfiguration(
                "debt_asset is not in protocol allowed_debt_assets".into(),
            ));
        }
        if self.liquidation_threshold_bps == 0
            || self.liquidation_threshold_bps > BPS_DENOMINATOR as u32
        {
            return Err(StrategyError::InvalidConfiguration(
                "liquidation_threshold_bps must be in 1..=10000".into(),
            ));
        }
        if self.max_leverage_bps <= BPS_DENOMINATOR as u32 {
            return Err(StrategyError::InvalidConfiguration(
                "max_leverage_bps must be > 10000 (1.00x)".into(),
            ));
        }
        if self.min_post_trade_health_factor_bps <= BPS_DENOMINATOR as u32 {
            return Err(StrategyError::InvalidConfiguration(
                "min_post_trade_health_factor_bps must be strictly > 10000".into(),
            ));
        }
        if self.stress_collateral_drop_bps >= BPS_DENOMINATOR as u32 {
            return Err(StrategyError::InvalidConfiguration(
                "stress_collateral_drop_bps must be < 10000".into(),
            ));
        }
        if self.min_stressed_health_factor_bps < BPS_DENOMINATOR as u32 {
            return Err(StrategyError::InvalidConfiguration(
                "min_stressed_health_factor_bps must be >= 10000".into(),
            ));
        }
        if self.base_collateral_quote == 0 {
            return Err(StrategyError::InvalidConfiguration(
                "base_collateral_quote must be positive".into(),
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeveragePlan {
    pub leverage_bps: u32,
    pub total_collateral_quote: u128,
    pub borrowed_debt_quote: u128,
    pub post_trade_health_factor_bps: u128,
    pub stressed_health_factor_bps: u128,
    pub expected_gross_carry: i128,
}

/// Evaluates a single leverage level against post-trade and stressed health-factor controls.
pub fn evaluate_leverage_level(config: &LeverageConfig, leverage_bps: u32) -> Option<LeveragePlan> {
    if config.collateral_yield_bps <= config.borrow_cost_bps {
        return None;
    }
    if leverage_bps <= BPS_DENOMINATOR as u32 || leverage_bps > config.max_leverage_bps {
        return None;
    }

    let total_collateral = config
        .base_collateral_quote
        .checked_mul(u128::from(leverage_bps))?
        / BPS_DENOMINATOR;
    let borrowed_debt = total_collateral.checked_sub(config.base_collateral_quote)?;
    if borrowed_debt == 0 {
        return None;
    }

    let post_trade_hf =
        total_collateral.checked_mul(u128::from(config.liquidation_threshold_bps))? / borrowed_debt;
    if post_trade_hf < u128::from(config.min_post_trade_health_factor_bps) {
        return None;
    }

    let stressed_factor = BPS_DENOMINATOR - u128::from(config.stress_collateral_drop_bps);
    let stressed_collateral = total_collateral.checked_mul(stressed_factor)? / BPS_DENOMINATOR;
    let stressed_hf = stressed_collateral
        .checked_mul(u128::from(config.liquidation_threshold_bps))?
        / borrowed_debt;
    if stressed_hf < u128::from(config.min_stressed_health_factor_bps) {
        return None;
    }

    let collateral_return =
        total_collateral.checked_mul(u128::from(config.collateral_yield_bps))? / BPS_DENOMINATOR;
    let borrow_cost = if config.borrow_cost_bps == 0 {
        0
    } else {
        borrowed_debt
            .checked_mul(u128::from(config.borrow_cost_bps))?
            .checked_add(BPS_DENOMINATOR - 1)?
            / BPS_DENOMINATOR
    };

    let gross_carry = i128::try_from(collateral_return)
        .ok()?
        .checked_sub(i128::try_from(borrow_cost).ok()?)?;

    Some(LeveragePlan {
        leverage_bps,
        total_collateral_quote: total_collateral,
        borrowed_debt_quote: borrowed_debt,
        post_trade_health_factor_bps: post_trade_hf,
        stressed_health_factor_bps: stressed_hf,
        expected_gross_carry: gross_carry,
    })
}

/// Selects the highest-carry leverage plan within `config` that passes all health-factor
/// and stress-test bounds.
pub fn compute_safe_leverage_plan(config: &LeverageConfig) -> Option<LeveragePlan> {
    let mut best: Option<LeveragePlan> = None;
    let mut lev = (BPS_DENOMINATOR as u32) + LEVERAGE_STEP_BPS;

    while lev <= config.max_leverage_bps {
        if let Some(plan) = evaluate_leverage_level(config, lev) {
            if plan.expected_gross_carry > 0
                && best
                    .as_ref()
                    .is_none_or(|b| plan.expected_gross_carry > b.expected_gross_carry)
            {
                best = Some(plan);
            }
        }
        lev = lev.saturating_add(LEVERAGE_STEP_BPS);
    }

    best
}

/// Deterministic leveraged yield/carry strategy with collateral and health-factor controls.
#[derive(Debug, Clone)]
pub struct LeveragedStrategy {
    config: LeverageConfig,
}

impl LeveragedStrategy {
    pub fn new(config: LeverageConfig) -> Result<Self, StrategyError> {
        config.validate()?;
        Ok(Self { config })
    }

    pub fn config(&self) -> &LeverageConfig {
        &self.config
    }
}

impl Strategy for LeveragedStrategy {
    fn descriptor(&self) -> StrategyDescriptor {
        StrategyDescriptor {
            id: self.config.id.clone(),
            name: self.config.name.clone(),
            version: self.config.version.clone(),
            kind: StrategyKind::LeveragedOpportunity,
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

        let Some(plan) = compute_safe_leverage_plan(&self.config) else {
            return Ok(Vec::new());
        };

        Ok(vec![OpportunityCandidate {
            id: format!(
                "{}:{}:{}:{}:{}",
                self.config.id,
                snapshot.sequence,
                self.config.collateral_asset,
                self.config.debt_asset,
                plan.leverage_bps
            ),
            strategy_id: self.config.id.clone(),
            domain: ExecutionDomain::new(&snapshot.network),
            input_asset: AssetId::new(&self.config.collateral_asset),
            output_asset: AssetId::new(&self.config.debt_asset),
            expected_gross_profit: plan.expected_gross_carry,
            estimated_costs: self.config.estimated_gas_cost,
            observed_at_unix: snapshot.observed_at_unix,
            confidence: Some(1.0),
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
            liquidation_bonus_bps: 500,
            close_factor_bps: 5_000,
        }
    }

    fn default_config() -> LeverageConfig {
        LeverageConfig {
            id: "stellar-leveraged-carry".into(),
            name: "Stellar Leveraged Carry".into(),
            version: "0.1.0".into(),
            enabled: true,
            protocol: verified_protocol(),
            collateral_asset: "XLM".into(),
            debt_asset: "USDC".into(),
            liquidation_threshold_bps: 8_000,         // 80%
            max_leverage_bps: 30_000,                 // 3.00x max
            min_post_trade_health_factor_bps: 15_000, // 1.50x min HF
            stress_collateral_drop_bps: 1_500,        // 15% drop stress test
            min_stressed_health_factor_bps: 12_000,   // 1.20x min HF after 15% drop
            base_collateral_quote: 10_000,
            collateral_yield_bps: 800, // 8%
            borrow_cost_bps: 300,      // 3%
            estimated_gas_cost: 25,
        }
    }

    fn market_snapshot() -> MarketDataSnapshot {
        MarketDataSnapshot {
            source_id: SourceId("stellar-horizon-fixture".into()),
            sequence: 5,
            observed_at_unix: 1_000,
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

    #[test]
    fn rejects_unsafe_health_factor_configuration() {
        let mut cfg = default_config();
        cfg.min_post_trade_health_factor_bps = 10_000; // Must be strictly > 10_000
        assert!(matches!(
            LeveragedStrategy::new(cfg),
            Err(StrategyError::InvalidConfiguration(_))
        ));

        let mut cfg2 = default_config();
        cfg2.min_stressed_health_factor_bps = 9_500; // Must be >= 10_000
        assert!(matches!(
            LeveragedStrategy::new(cfg2),
            Err(StrategyError::InvalidConfiguration(_))
        ));
    }

    #[test]
    fn caps_leverage_using_health_factor_and_stress_test() {
        let cfg = default_config();
        let plan = compute_safe_leverage_plan(&cfg).unwrap();

        // At 2.10x (21_000 bps): total=21_000, debt=11_000 -> HF = 21_000 * 0.8 / 11_000 = 1.527 (15_272 >= 15_000)
        // Stressed (15% drop): stressed_col=17_850 -> stressed HF = 17_850 * 0.8 / 11_000 = 1.298 (12_981 >= 12_000)
        // At 2.15x (21_500 bps): total=21_500, debt=11_500 -> HF = 21_500 * 0.8 / 11_500 = 1.495 < 1.50 (rejected!)
        assert_eq!(plan.leverage_bps, 21_000);
        assert!(plan.post_trade_health_factor_bps >= 15_000);
        assert!(plan.stressed_health_factor_bps >= 12_000);
        assert!(plan.expected_gross_carry > 0);
    }

    #[test]
    fn emits_no_candidate_when_borrow_cost_exceeds_yield() {
        let mut cfg = default_config();
        cfg.collateral_yield_bps = 200;
        cfg.borrow_cost_bps = 600;
        let strategy = LeveragedStrategy::new(cfg).unwrap();

        assert!(strategy.evaluate(&market_snapshot()).unwrap().is_empty());
    }

    #[test]
    fn integrates_with_opportunity_pipeline() {
        let strategy = LeveragedStrategy::new(default_config()).unwrap();
        let mut registry = StrategyRegistry::new();
        registry.register(Box::new(strategy)).unwrap();

        let health = SourceHealth {
            source_id: SourceId("stellar-horizon-fixture".into()),
            status: SourceStatus::Healthy,
            checked_at_unix: 1_002,
            last_success_at_unix: Some(1_000),
            detail: None,
        };
        let policy = RiskPolicy {
            max_trade_notional: 25_000,
            min_expected_net_profit: 100,
            max_data_age_secs: 30,
            max_daily_loss: 1_000,
            live_enabled: false,
        };
        let ctx = PipelineContext {
            now_unix: 1_005,
            mode: ExecutionMode::Paper,
            trade_notional: 10_000,
            realized_daily_pnl: 0,
            kill_switch_active: false,
        };

        let report = OpportunityPipeline::evaluate(
            &registry,
            &market_snapshot(),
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
        assert!(report.approved[0].expected_net_profit >= 100);
    }
}
