use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::market_data::{MarketDataSnapshot, PoolState};
use crate::model::{AssetId, ExecutionDomain};
use crate::strategy::{
    OpportunityCandidate, Strategy, StrategyDescriptor, StrategyError, StrategyId, StrategyKind,
};

const BPS_DENOMINATOR: u128 = 10_000;

/// Configuration for the deterministic constant-product spot-arbitrage strategy.
///
/// Only pools matching `allowed_network`, `allowed_venues`, and `allowed_assets`
/// are considered. All arithmetic uses integer base units.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotArbitrageConfig {
    pub id: StrategyId,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub allowed_network: String,
    pub allowed_venues: BTreeSet<String>,
    pub allowed_assets: BTreeSet<String>,
    pub min_trade_amount: u128,
    pub max_trade_amount: u128,
    pub estimated_gas_cost: i128,
    pub allow_same_venue: bool,
}

impl SpotArbitrageConfig {
    /// Conservative Stellar-testnet preset with explicit venue and asset allowlists.
    pub fn stellar_testnet_preset(
        id: impl Into<String>,
        allowed_venues: impl IntoIterator<Item = String>,
        allowed_assets: impl IntoIterator<Item = String>,
        min_trade_amount: u128,
        max_trade_amount: u128,
        estimated_gas_cost: i128,
    ) -> Self {
        Self {
            id: id.into(),
            name: "Stellar Spot Arbitrage".into(),
            version: "0.1.0".into(),
            enabled: true,
            allowed_network: "stellar-testnet".into(),
            allowed_venues: allowed_venues.into_iter().collect(),
            allowed_assets: allowed_assets.into_iter().collect(),
            min_trade_amount,
            max_trade_amount,
            estimated_gas_cost,
            allow_same_venue: false,
        }
    }

    pub fn validate(&self) -> Result<(), StrategyError> {
        if self.id.trim().is_empty()
            || self.name.trim().is_empty()
            || self.version.trim().is_empty()
        {
            return Err(StrategyError::InvalidConfiguration(
                "strategy id, name, and version must be non-empty".into(),
            ));
        }
        if self.allowed_network.trim().is_empty() {
            return Err(StrategyError::InvalidConfiguration(
                "allowed_network must be non-empty".into(),
            ));
        }
        if self.allowed_venues.is_empty() {
            return Err(StrategyError::InvalidConfiguration(
                "allowed_venues allowlist must not be empty".into(),
            ));
        }
        if self.allowed_assets.is_empty() {
            return Err(StrategyError::InvalidConfiguration(
                "allowed_assets allowlist must not be empty".into(),
            ));
        }
        if self.min_trade_amount == 0 || self.min_trade_amount > self.max_trade_amount {
            return Err(StrategyError::InvalidConfiguration(
                "trade amount bounds must satisfy 0 < min_trade_amount <= max_trade_amount".into(),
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

/// Deterministic two-leg spot-arbitrage strategy over constant-product AMM pools.
#[derive(Debug, Clone)]
pub struct SpotArbitrageStrategy {
    config: SpotArbitrageConfig,
}

impl SpotArbitrageStrategy {
    pub fn new(config: SpotArbitrageConfig) -> Result<Self, StrategyError> {
        config.validate()?;
        Ok(Self { config })
    }

    pub fn config(&self) -> &SpotArbitrageConfig {
        &self.config
    }

    fn is_pool_allowed(&self, pool: &PoolState) -> bool {
        pool.network == self.config.allowed_network
            && self.config.allowed_venues.contains(&pool.venue)
            && self.config.allowed_assets.contains(&pool.asset_a)
            && self.config.allowed_assets.contains(&pool.asset_b)
    }
}

impl Strategy for SpotArbitrageStrategy {
    fn descriptor(&self) -> StrategyDescriptor {
        StrategyDescriptor {
            id: self.config.id.clone(),
            name: self.config.name.clone(),
            version: self.config.version.clone(),
            kind: StrategyKind::SpotArbitrage,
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

        if snapshot.network != self.config.allowed_network {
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

                // Only compare pools sharing the same unordered asset pair.
                if !shares_asset_pair(pool_x, pool_y) {
                    continue;
                }

                // Evaluate both directions: (pool_x -> pool_y) and (pool_y -> pool_x)
                // starting and ending in pool_x.asset_a.
                let base_asset = &pool_x.asset_a;
                let quote_asset = &pool_x.asset_b;

                for (first, second) in [(pool_x, pool_y), (pool_y, pool_x)] {
                    if let Some((best_in, gross_profit)) = find_best_two_hop_profit(
                        first,
                        second,
                        base_asset,
                        self.config.min_trade_amount,
                        self.config.max_trade_amount,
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
                                    best_in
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

/// Constant-product AMM output amount in integer base units.
///
/// Uses checked `u128` arithmetic and integer floor division so output is never
/// overestimated and overflow never panics.
pub fn constant_product_amount_out(
    amount_in: u128,
    reserve_in: u128,
    reserve_out: u128,
    fee_bps: u32,
) -> Option<u128> {
    if amount_in == 0 || reserve_in == 0 || reserve_out == 0 || fee_bps >= BPS_DENOMINATOR as u32 {
        return None;
    }

    let fee_factor = BPS_DENOMINATOR - u128::from(fee_bps);
    let amount_in_with_fee = amount_in.checked_mul(fee_factor)?;
    let numerator = amount_in_with_fee.checked_mul(reserve_out)?;
    let denominator = reserve_in
        .checked_mul(BPS_DENOMINATOR)?
        .checked_add(amount_in_with_fee)?;

    if denominator == 0 {
        return None;
    }
    Some(numerator / denominator)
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

fn two_hop_gross_profit(
    first: &PoolState,
    second: &PoolState,
    start_asset: &str,
    amount_in: u128,
) -> Option<i128> {
    let (res_in_1, res_out_1, mid_asset) = reserves_for_input(first, start_asset)?;
    let mid_amount = constant_product_amount_out(amount_in, res_in_1, res_out_1, first.fee_bps)?;

    let (res_in_2, res_out_2, end_asset) = reserves_for_input(second, mid_asset)?;
    if end_asset != start_asset {
        return None;
    }
    let final_amount =
        constant_product_amount_out(mid_amount, res_in_2, res_out_2, second.fee_bps)?;

    let final_i128 = i128::try_from(final_amount).ok()?;
    let in_i128 = i128::try_from(amount_in).ok()?;
    final_i128.checked_sub(in_i128)
}

/// Finds the integer trade size in `[min_amount, max_amount]` maximizing two-hop profit
/// via discrete ternary search (the constant-product two-hop profit curve is unimodal).
fn find_best_two_hop_profit(
    first: &PoolState,
    second: &PoolState,
    start_asset: &str,
    min_amount: u128,
    max_amount: u128,
) -> Option<(u128, i128)> {
    let mut lo = min_amount;
    let mut hi = max_amount;

    while hi.saturating_sub(lo) > 3 {
        let third = (hi - lo) / 3;
        let m1 = lo + third;
        let m2 = hi - third;

        let p1 = two_hop_gross_profit(first, second, start_asset, m1)?;
        let p2 = two_hop_gross_profit(first, second, start_asset, m2)?;

        if p1 < p2 {
            lo = m1;
        } else {
            hi = m2;
        }
    }

    let mut best_amount = lo;
    let mut best_profit = two_hop_gross_profit(first, second, start_asset, lo)?;

    for amt in (lo + 1)..=hi {
        let profit = two_hop_gross_profit(first, second, start_asset, amt)?;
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

    #[allow(clippy::too_many_arguments)]
    fn pool(
        pool_id: &str,
        venue: &str,
        network: &str,
        asset_a: &str,
        asset_b: &str,
        reserve_a: u128,
        reserve_b: u128,
        fee_bps: u32,
    ) -> PoolState {
        PoolState {
            pool_id: pool_id.into(),
            venue: venue.into(),
            network: network.into(),
            asset_a: asset_a.into(),
            asset_b: asset_b.into(),
            reserve_a,
            reserve_b,
            fee_bps,
        }
    }

    fn snapshot(network: &str, pools: Vec<PoolState>) -> MarketDataSnapshot {
        MarketDataSnapshot {
            source_id: SourceId("stellar-horizon-fixture".into()),
            sequence: 42,
            observed_at_unix: 1_000,
            network: network.into(),
            pools,
        }
    }

    fn default_config() -> SpotArbitrageConfig {
        SpotArbitrageConfig::stellar_testnet_preset(
            "stellar-spot-arb",
            ["soroswap".into(), "aquarius".into()],
            ["XLM".into(), "USDC".into()],
            100,
            50_000,
            5,
        )
    }

    #[test]
    fn validates_config_allowlists_and_bounds() {
        let mut cfg = default_config();
        assert!(cfg.validate().is_ok());

        cfg.allowed_venues.clear();
        assert!(matches!(
            SpotArbitrageStrategy::new(cfg.clone()),
            Err(StrategyError::InvalidConfiguration(_))
        ));

        let mut cfg2 = default_config();
        cfg2.min_trade_amount = 0;
        assert!(matches!(
            SpotArbitrageStrategy::new(cfg2),
            Err(StrategyError::InvalidConfiguration(_))
        ));
    }

    #[test]
    fn detects_cross_venue_arbitrage_and_ignores_unlisted_venues() {
        let strategy = SpotArbitrageStrategy::new(default_config()).unwrap();

        // Pool 1 (soroswap): 1 XLM ~ 0.10 USDC (100_000 XLM / 10_000 USDC)
        // Pool 2 (aquarius): 1 XLM ~ 0.15 USDC (100_000 XLM / 15_000 USDC)
        // Pool 3 (unverified-dex): huge mispricing that MUST be ignored.
        let snap = snapshot(
            "stellar-testnet",
            vec![
                pool(
                    "p-soro",
                    "soroswap",
                    "stellar-testnet",
                    "XLM",
                    "USDC",
                    100_000,
                    10_000,
                    30,
                ),
                pool(
                    "p-aqua",
                    "aquarius",
                    "stellar-testnet",
                    "XLM",
                    "USDC",
                    100_000,
                    15_000,
                    30,
                ),
                pool(
                    "p-evil",
                    "unverified-dex",
                    "stellar-testnet",
                    "XLM",
                    "USDC",
                    100_000,
                    99_000,
                    0,
                ),
            ],
        );

        let candidates = strategy.evaluate(&snap).unwrap();
        assert_eq!(candidates.len(), 1);
        let opp = &candidates[0];
        assert_eq!(opp.strategy_id, "stellar-spot-arb");
        assert_eq!(opp.input_asset.as_str(), "XLM");
        assert_eq!(opp.output_asset.as_str(), "USDC");
        assert_eq!(opp.estimated_costs, 5);
        assert!(opp.expected_net_profit() > 0);
        assert!(!opp.id.contains("p-evil"));
    }

    #[test]
    fn ignores_balanced_pools_with_no_profitable_spread() {
        let strategy = SpotArbitrageStrategy::new(default_config()).unwrap();
        let snap = snapshot(
            "stellar-testnet",
            vec![
                pool(
                    "p-soro",
                    "soroswap",
                    "stellar-testnet",
                    "XLM",
                    "USDC",
                    100_000,
                    10_000,
                    30,
                ),
                pool(
                    "p-aqua",
                    "aquarius",
                    "stellar-testnet",
                    "XLM",
                    "USDC",
                    100_000,
                    10_000,
                    30,
                ),
            ],
        );

        let candidates = strategy.evaluate(&snap).unwrap();
        assert!(candidates.is_empty());
    }

    #[test]
    fn integrates_end_to_end_with_registry_and_opportunity_pipeline() {
        let strategy = SpotArbitrageStrategy::new(default_config()).unwrap();
        let mut registry = StrategyRegistry::new();
        registry.register(Box::new(strategy)).unwrap();

        let snap = snapshot(
            "stellar-testnet",
            vec![
                pool(
                    "p-soro",
                    "soroswap",
                    "stellar-testnet",
                    "XLM",
                    "USDC",
                    100_000,
                    10_000,
                    30,
                ),
                pool(
                    "p-aqua",
                    "aquarius",
                    "stellar-testnet",
                    "XLM",
                    "USDC",
                    100_000,
                    15_000,
                    30,
                ),
            ],
        );

        let health = SourceHealth {
            source_id: SourceId("stellar-horizon-fixture".into()),
            status: SourceStatus::Healthy,
            checked_at_unix: 1_002,
            last_success_at_unix: Some(1_000),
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
            now_unix: 1_005,
            mode: ExecutionMode::Paper,
            trade_notional: 10_000,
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

        assert_eq!(report.strategies_evaluated, vec!["stellar-spot-arb"]);
        assert!(report.strategy_errors.is_empty());
        assert_eq!(report.approved.len(), 1);
        assert!(report.approved[0].expected_net_profit >= 100);
    }
}
