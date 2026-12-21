use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::market_data::{MarketDataSnapshot, PoolState};
use crate::model::{AssetId, ExecutionDomain};
use crate::spot_arbitrage::constant_product_amount_out;
use crate::strategy::{
    OpportunityCandidate, Strategy, StrategyDescriptor, StrategyError, StrategyId, StrategyKind,
};

const BPS_DENOMINATOR: u128 = 10_000;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum FlashLoanFeasibilityError {
    #[error("flash-loan protocol {0} has not passed audit verification")]
    UnverifiedAudit(String),
    #[error("flash-loan protocol {0} does not support verified atomic callbacks")]
    UnsupportedAtomicCallback(String),
    #[error("flash-loan protocol network mismatch: expected {expected}, got {actual}")]
    NetworkMismatch { expected: String, actual: String },
    #[error("asset {0} is not supported by flash-loan protocol")]
    UnsupportedAsset(String),
    #[error("borrow amount {requested} exceeds protocol cap {cap} for asset {asset}")]
    ExceedsBorrowCap {
        asset: String,
        requested: u128,
        cap: u128,
    },
    #[error("invalid borrow amount or protocol fee")]
    InvalidParameters,
}

/// Verified flash-loan protocol descriptor and feasibility constraints.
///
/// A flash-loan strategy may only execute against a protocol where both
/// `audit_verified` and `atomic_callback_verified` are `true`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlashLoanProtocol {
    pub protocol_id: String,
    pub network: String,
    pub supported_assets: BTreeSet<String>,
    pub max_borrow_by_asset: BTreeMap<String, u128>,
    pub fee_bps: u32,
    pub atomic_callback_verified: bool,
    pub audit_verified: bool,
}

impl FlashLoanProtocol {
    /// Verifies protocol feasibility for borrowing `borrow_amount` of `asset` on `network`
    /// and returns the conservative (ceiling) flash-loan fee in base units.
    pub fn verify_feasibility(
        &self,
        network: &str,
        asset: &str,
        borrow_amount: u128,
    ) -> Result<u128, FlashLoanFeasibilityError> {
        if self.protocol_id.trim().is_empty() || self.fee_bps >= BPS_DENOMINATOR as u32 {
            return Err(FlashLoanFeasibilityError::InvalidParameters);
        }
        if !self.audit_verified {
            return Err(FlashLoanFeasibilityError::UnverifiedAudit(
                self.protocol_id.clone(),
            ));
        }
        if !self.atomic_callback_verified {
            return Err(FlashLoanFeasibilityError::UnsupportedAtomicCallback(
                self.protocol_id.clone(),
            ));
        }
        if self.network != network {
            return Err(FlashLoanFeasibilityError::NetworkMismatch {
                expected: self.network.clone(),
                actual: network.to_string(),
            });
        }
        if !self.supported_assets.contains(asset) {
            return Err(FlashLoanFeasibilityError::UnsupportedAsset(
                asset.to_string(),
            ));
        }
        if borrow_amount == 0 {
            return Err(FlashLoanFeasibilityError::InvalidParameters);
        }

        let cap = self
            .max_borrow_by_asset
            .get(asset)
            .copied()
            .ok_or_else(|| FlashLoanFeasibilityError::UnsupportedAsset(asset.to_string()))?;

        if borrow_amount > cap {
            return Err(FlashLoanFeasibilityError::ExceedsBorrowCap {
                asset: asset.to_string(),
                requested: borrow_amount,
                cap,
            });
        }

        flash_loan_fee_ceil(borrow_amount, self.fee_bps)
            .ok_or(FlashLoanFeasibilityError::InvalidParameters)
    }

    pub fn max_borrow_for(&self, asset: &str) -> Option<u128> {
        if !self.supported_assets.contains(asset) {
            return None;
        }
        self.max_borrow_by_asset.get(asset).copied()
    }
}

/// Conservative ceiling flash-loan fee in integer base units.
pub fn flash_loan_fee_ceil(borrow_amount: u128, fee_bps: u32) -> Option<u128> {
    if fee_bps >= BPS_DENOMINATOR as u32 {
        return None;
    }
    if fee_bps == 0 || borrow_amount == 0 {
        return Some(0);
    }
    let numerator = borrow_amount
        .checked_mul(u128::from(fee_bps))?
        .checked_add(BPS_DENOMINATOR - 1)?;
    Some(numerator / BPS_DENOMINATOR)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlashLoanConfig {
    pub id: StrategyId,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub protocol: FlashLoanProtocol,
    pub allowed_venues: BTreeSet<String>,
    pub allowed_assets: BTreeSet<String>,
    pub min_borrow_amount: u128,
    pub max_borrow_amount: u128,
    pub estimated_gas_cost: i128,
    pub allow_same_venue: bool,
}

impl FlashLoanConfig {
    pub fn validate(&self) -> Result<(), StrategyError> {
        if self.id.trim().is_empty()
            || self.name.trim().is_empty()
            || self.version.trim().is_empty()
        {
            return Err(StrategyError::InvalidConfiguration(
                "strategy id, name, and version must be non-empty".into(),
            ));
        }
        if self.protocol.protocol_id.trim().is_empty() || self.protocol.network.trim().is_empty() {
            return Err(StrategyError::InvalidConfiguration(
                "flash-loan protocol id and network must be non-empty".into(),
            ));
        }
        if !self.protocol.audit_verified || !self.protocol.atomic_callback_verified {
            return Err(StrategyError::InvalidConfiguration(
                "flash-loan protocol must pass audit and atomic-callback verification".into(),
            ));
        }
        if self.protocol.fee_bps >= BPS_DENOMINATOR as u32 {
            return Err(StrategyError::InvalidConfiguration(
                "flash-loan fee_bps must be below 10000".into(),
            ));
        }
        if self.protocol.supported_assets.is_empty() {
            return Err(StrategyError::InvalidConfiguration(
                "flash-loan protocol supported_assets must not be empty".into(),
            ));
        }
        if self.allowed_venues.is_empty() || self.allowed_assets.is_empty() {
            return Err(StrategyError::InvalidConfiguration(
                "allowed_venues and allowed_assets must not be empty".into(),
            ));
        }
        if self.min_borrow_amount == 0 || self.min_borrow_amount > self.max_borrow_amount {
            return Err(StrategyError::InvalidConfiguration(
                "borrow bounds must satisfy 0 < min_borrow_amount <= max_borrow_amount".into(),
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

/// Deterministic two-leg flash-loan arbitrage strategy gated by protocol feasibility.
#[derive(Debug, Clone)]
pub struct FlashLoanArbitrageStrategy {
    config: FlashLoanConfig,
}

impl FlashLoanArbitrageStrategy {
    pub fn new(config: FlashLoanConfig) -> Result<Self, StrategyError> {
        config.validate()?;
        Ok(Self { config })
    }

    pub fn config(&self) -> &FlashLoanConfig {
        &self.config
    }

    fn is_pool_allowed(&self, pool: &PoolState) -> bool {
        pool.network == self.config.protocol.network
            && self.config.allowed_venues.contains(&pool.venue)
            && self.config.allowed_assets.contains(&pool.asset_a)
            && self.config.allowed_assets.contains(&pool.asset_b)
    }
}

impl Strategy for FlashLoanArbitrageStrategy {
    fn descriptor(&self) -> StrategyDescriptor {
        StrategyDescriptor {
            id: self.config.id.clone(),
            name: self.config.name.clone(),
            version: self.config.version.clone(),
            kind: StrategyKind::FlashLoanArbitrage,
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

        let allowed_pools: Vec<&PoolState> = snapshot
            .pools
            .iter()
            .filter(|pool| self.is_pool_allowed(pool))
            .collect();

        let mut candidates = Vec::new();

        for i in 0..allowed_pools.len() {
            for j in (i + 1)..allowed_pools.len() {
                let pool_x = allowed_pools[i];
                let pool_y = allowed_pools[j];

                if !self.config.allow_same_venue && pool_x.venue == pool_y.venue {
                    continue;
                }
                if !shares_asset_pair(pool_x, pool_y) {
                    continue;
                }

                let base_asset = &pool_x.asset_a;
                let quote_asset = &pool_x.asset_b;

                let Some(protocol_cap) = self.config.protocol.max_borrow_for(base_asset) else {
                    continue;
                };
                let effective_max = self.config.max_borrow_amount.min(protocol_cap);
                if effective_max < self.config.min_borrow_amount {
                    continue;
                }

                for (first, second) in [(pool_x, pool_y), (pool_y, pool_x)] {
                    if let Some((best_borrow, gross_profit)) = find_best_flash_loan_profit(
                        &self.config.protocol,
                        first,
                        second,
                        base_asset,
                        self.config.min_borrow_amount,
                        effective_max,
                    ) {
                        if gross_profit > 0 {
                            candidates.push(OpportunityCandidate {
                                id: format!(
                                    "{}:{}:{}:{}:{}:{}",
                                    self.config.id,
                                    snapshot.sequence,
                                    base_asset,
                                    first.pool_id,
                                    second.pool_id,
                                    best_borrow
                                ),
                                strategy_id: self.config.id.clone(),
                                domain: ExecutionDomain::new(&snapshot.network),
                                input_asset: AssetId::new(base_asset),
                                output_asset: AssetId::new(quote_asset),
                                expected_gross_profit: gross_profit,
                                estimated_costs: self.config.estimated_gas_cost,
                                observed_at_unix: snapshot.observed_at_unix,
                                confidence: Some(1.0),
                            });
                        }
                    }
                }
            }
        }

        Ok(candidates)
    }
}

fn shares_asset_pair(a: &PoolState, b: &PoolState) -> bool {
    (a.asset_a == b.asset_a && a.asset_b == b.asset_b)
        || (a.asset_a == b.asset_b && a.asset_b == b.asset_a)
}

fn reserves_for_input<'a>(pool: &'a PoolState, input_asset: &str) -> Option<(u128, u128, &'a str)> {
    if pool.asset_a == input_asset {
        Some((pool.reserve_a, pool.reserve_b, &pool.asset_b))
    } else if pool.asset_b == input_asset {
        Some((pool.reserve_b, pool.reserve_a, &pool.asset_a))
    } else {
        None
    }
}

fn flash_loan_two_hop_profit(
    protocol: &FlashLoanProtocol,
    first: &PoolState,
    second: &PoolState,
    borrow_asset: &str,
    borrow_amount: u128,
) -> Option<i128> {
    let loan_fee = protocol
        .verify_feasibility(&first.network, borrow_asset, borrow_amount)
        .ok()?;

    let (res_in_1, res_out_1, mid_asset) = reserves_for_input(first, borrow_asset)?;
    let mid_amount =
        constant_product_amount_out(borrow_amount, res_in_1, res_out_1, first.fee_bps)?;

    let (res_in_2, res_out_2, end_asset) = reserves_for_input(second, mid_asset)?;
    if end_asset != borrow_asset {
        return None;
    }
    let final_amount =
        constant_product_amount_out(mid_amount, res_in_2, res_out_2, second.fee_bps)?;

    let total_repay = borrow_amount.checked_add(loan_fee)?;
    let final_i128 = i128::try_from(final_amount).ok()?;
    let repay_i128 = i128::try_from(total_repay).ok()?;
    final_i128.checked_sub(repay_i128)
}

fn find_best_flash_loan_profit(
    protocol: &FlashLoanProtocol,
    first: &PoolState,
    second: &PoolState,
    borrow_asset: &str,
    min_borrow: u128,
    max_borrow: u128,
) -> Option<(u128, i128)> {
    let mut lo = min_borrow;
    let mut hi = max_borrow;

    while hi.saturating_sub(lo) > 3 {
        let third = (hi - lo) / 3;
        let m1 = lo + third;
        let m2 = hi - third;

        let p1 = flash_loan_two_hop_profit(protocol, first, second, borrow_asset, m1)?;
        let p2 = flash_loan_two_hop_profit(protocol, first, second, borrow_asset, m2)?;

        if p1 < p2 {
            lo = m1;
        } else {
            hi = m2;
        }
    }

    let mut best_amount = lo;
    let mut best_profit = flash_loan_two_hop_profit(protocol, first, second, borrow_asset, lo)?;

    for amt in (lo + 1)..=hi {
        let profit = flash_loan_two_hop_profit(protocol, first, second, borrow_asset, amt)?;
        if profit > best_profit {
            best_profit = profit;
            best_amount = amt;
        }
    }

    Some((best_amount, best_profit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market_data::{FreshnessPolicy, SourceHealth, SourceId, SourceStatus};
    use crate::pipeline::{OpportunityPipeline, PipelineContext};
    use crate::risk::{ExecutionMode, RiskPolicy};
    use crate::strategy::StrategyRegistry;

    fn verified_protocol() -> FlashLoanProtocol {
        let mut supported_assets = BTreeSet::new();
        supported_assets.insert("XLM".into());

        let mut max_borrow_by_asset = BTreeMap::new();
        max_borrow_by_asset.insert("XLM".into(), 25_000);

        FlashLoanProtocol {
            protocol_id: "verified-flash-v1".into(),
            network: "stellar-testnet".into(),
            supported_assets,
            max_borrow_by_asset,
            fee_bps: 9, // 0.09%
            atomic_callback_verified: true,
            audit_verified: true,
        }
    }

    fn default_config() -> FlashLoanConfig {
        FlashLoanConfig {
            id: "stellar-flash-arb".into(),
            name: "Flash-Loan Arbitrage".into(),
            version: "0.1.0".into(),
            enabled: true,
            protocol: verified_protocol(),
            allowed_venues: ["soroswap".into(), "aquarius".into()].into_iter().collect(),
            allowed_assets: ["XLM".into(), "USDC".into()].into_iter().collect(),
            min_borrow_amount: 100,
            max_borrow_amount: 50_000,
            estimated_gas_cost: 20,
            allow_same_venue: false,
        }
    }

    fn pool(
        pool_id: &str,
        venue: &str,
        reserve_a: u128,
        reserve_b: u128,
        fee_bps: u32,
    ) -> PoolState {
        PoolState {
            pool_id: pool_id.into(),
            venue: venue.into(),
            network: "stellar-testnet".into(),
            asset_a: "XLM".into(),
            asset_b: "USDC".into(),
            reserve_a,
            reserve_b,
            fee_bps,
        }
    }

    fn snapshot(pools: Vec<PoolState>) -> MarketDataSnapshot {
        MarketDataSnapshot {
            source_id: SourceId("stellar-horizon-fixture".into()),
            sequence: 7,
            observed_at_unix: 2_000,
            network: "stellar-testnet".into(),
            pools,
        }
    }

    #[test]
    fn rejects_unverified_flash_loan_protocol() {
        let mut cfg = default_config();
        cfg.protocol.audit_verified = false;
        assert!(matches!(
            FlashLoanArbitrageStrategy::new(cfg),
            Err(StrategyError::InvalidConfiguration(_))
        ));

        let mut cfg2 = default_config();
        cfg2.protocol.atomic_callback_verified = false;
        assert!(matches!(
            FlashLoanArbitrageStrategy::new(cfg2),
            Err(StrategyError::InvalidConfiguration(_))
        ));
    }

    #[test]
    fn protocol_feasibility_checks_caps_and_computes_ceiling_fee() {
        let protocol = verified_protocol();
        // 10_000 * 9 / 10_000 = 9
        assert_eq!(
            protocol
                .verify_feasibility("stellar-testnet", "XLM", 10_000)
                .unwrap(),
            9
        );
        // 100 * 9 = 900 -> ceil(900 / 10_000) = 1
        assert_eq!(
            protocol
                .verify_feasibility("stellar-testnet", "XLM", 100)
                .unwrap(),
            1
        );
        assert!(matches!(
            protocol.verify_feasibility("stellar-testnet", "XLM", 30_000),
            Err(FlashLoanFeasibilityError::ExceedsBorrowCap { .. })
        ));
        assert!(matches!(
            protocol.verify_feasibility("stellar-testnet", "USDC", 100),
            Err(FlashLoanFeasibilityError::UnsupportedAsset(_))
        ));
    }

    #[test]
    fn finds_profitable_flash_loan_arbitrage_respecting_protocol_cap() {
        let strategy = FlashLoanArbitrageStrategy::new(default_config()).unwrap();
        let snap = snapshot(vec![
            pool("p-soro", "soroswap", 100_000, 10_000, 30),
            pool("p-aqua", "aquarius", 100_000, 15_000, 30),
        ]);

        let candidates = strategy.evaluate(&snap).unwrap();
        assert_eq!(candidates.len(), 1);
        let opp = &candidates[0];
        assert_eq!(opp.strategy_id, "stellar-flash-arb");
        assert!(opp.expected_net_profit() > 0);
    }

    #[test]
    fn rejects_marginal_spread_eaten_by_high_flash_loan_fee() {
        let mut cfg = default_config();
        cfg.protocol.fee_bps = 6_000; // 60% fee wipes out 50% spread
        let strategy = FlashLoanArbitrageStrategy::new(cfg).unwrap();

        let snap = snapshot(vec![
            pool("p-soro", "soroswap", 100_000, 10_000, 30),
            pool("p-aqua", "aquarius", 100_000, 15_000, 30),
        ]);

        let candidates = strategy.evaluate(&snap).unwrap();
        assert!(candidates.is_empty());
    }

    #[test]
    fn integrates_with_pipeline_in_simulation_mode() {
        let strategy = FlashLoanArbitrageStrategy::new(default_config()).unwrap();
        let mut registry = StrategyRegistry::new();
        registry.register(Box::new(strategy)).unwrap();

        let snap = snapshot(vec![
            pool("p-soro", "soroswap", 100_000, 10_000, 30),
            pool("p-aqua", "aquarius", 100_000, 15_000, 30),
        ]);

        let health = SourceHealth {
            source_id: SourceId("stellar-horizon-fixture".into()),
            status: SourceStatus::Healthy,
            checked_at_unix: 2_002,
            last_success_at_unix: Some(2_000),
            detail: None,
        };

        let policy = RiskPolicy {
            max_trade_notional: 50_000,
            min_expected_net_profit: 100,
            max_data_age_secs: 30,
            max_daily_loss: 1_000,
            live_enabled: false,
        };

        let ctx = PipelineContext {
            now_unix: 2_005,
            mode: ExecutionMode::Simulation,
            trade_notional: 25_000,
            realized_daily_pnl: 0,
            kill_switch_active: false,
        };

        let report = OpportunityPipeline::evaluate(
            &registry,
            &snap,
            &health,
            FreshnessPolicy {
                max_snapshot_age_secs: 30,
            },
            &policy,
            ctx,
            None,
        )
        .unwrap();

        assert_eq!(report.mode, ExecutionMode::Simulation);
        assert_eq!(report.approved.len(), 1);
    }
}
