use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::market_data::{MarketDataSnapshot, PoolState};
use crate::model::{AssetId, ExecutionDomain};
use crate::spot_arbitrage::constant_product_amount_out;
use crate::strategy::{
    OpportunityCandidate, Strategy, StrategyDescriptor, StrategyError, StrategyId, StrategyKind,
};

const BPS_DENOMINATOR: u128 = 10_000;
const PRICE_SCALE: u128 = 1_000_000;

/// Declarative rule that end-users can author in JSON to define custom strategies
/// without writing or recompiling Rust code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CustomStrategyRule {
    /// Triggers a two-pool arbitrage candidate when the cross-venue spot spread
    /// meets or exceeds `min_spread_bps`.
    SpotSpread {
        min_spread_bps: u32,
        trade_amount: u64,
    },
    /// Triggers a signal candidate when the scaled price (`quote / base * 1_000_000`)
    /// is within `[min_price_scaled, max_price_scaled]`.
    PriceThreshold {
        min_price_scaled: Option<u64>,
        max_price_scaled: Option<u64>,
        trade_notional: u64,
        expected_edge_bps: u32,
    },
    /// Triggers when a pool's reserves and fee satisfy minimum liquidity bounds.
    PoolLiquidity {
        min_reserve_base: u64,
        max_fee_bps: u32,
        trade_notional: u64,
        expected_edge_bps: u32,
    },
}

/// JSON-serializable specification for an end-user custom strategy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomStrategySpec {
    pub id: StrategyId,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub allowed_network: String,
    pub allowed_venues: BTreeSet<String>,
    pub base_asset: String,
    pub quote_asset: String,
    pub estimated_gas_cost: i128,
    pub rule: CustomStrategyRule,
}

impl CustomStrategySpec {
    pub fn validate(&self) -> Result<(), StrategyError> {
        if self.id.trim().is_empty()
            || self.name.trim().is_empty()
            || self.version.trim().is_empty()
        {
            return Err(StrategyError::InvalidConfiguration(
                "custom strategy id, name, and version must be non-empty".into(),
            ));
        }
        if self.allowed_network.trim().is_empty() || self.allowed_venues.is_empty() {
            return Err(StrategyError::InvalidConfiguration(
                "allowed_network and allowed_venues must not be empty".into(),
            ));
        }
        if self.base_asset.trim().is_empty()
            || self.quote_asset.trim().is_empty()
            || self.base_asset == self.quote_asset
        {
            return Err(StrategyError::InvalidConfiguration(
                "base_asset and quote_asset must be distinct and non-empty".into(),
            ));
        }
        if self.estimated_gas_cost < 0 {
            return Err(StrategyError::InvalidConfiguration(
                "estimated_gas_cost must be non-negative".into(),
            ));
        }
        match &self.rule {
            CustomStrategyRule::SpotSpread {
                min_spread_bps,
                trade_amount,
            } => {
                if *min_spread_bps == 0 || *trade_amount == 0 {
                    return Err(StrategyError::InvalidConfiguration(
                        "SpotSpread min_spread_bps and trade_amount must be positive".into(),
                    ));
                }
            }
            CustomStrategyRule::PriceThreshold {
                min_price_scaled,
                max_price_scaled,
                trade_notional,
                expected_edge_bps,
            } => {
                if min_price_scaled.is_none() && max_price_scaled.is_none() {
                    return Err(StrategyError::InvalidConfiguration(
                        "PriceThreshold requires at least one of min_price_scaled or max_price_scaled".into(),
                    ));
                }
                if *trade_notional == 0 || *expected_edge_bps == 0 {
                    return Err(StrategyError::InvalidConfiguration(
                        "PriceThreshold trade_notional and expected_edge_bps must be positive"
                            .into(),
                    ));
                }
            }
            CustomStrategyRule::PoolLiquidity {
                min_reserve_base,
                max_fee_bps,
                trade_notional,
                expected_edge_bps,
            } => {
                if *min_reserve_base == 0
                    || *max_fee_bps >= BPS_DENOMINATOR as u32
                    || *trade_notional == 0
                    || *expected_edge_bps == 0
                {
                    return Err(StrategyError::InvalidConfiguration(
                        "PoolLiquidity bounds must be positive and max_fee_bps < 10000".into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Deterministic `Strategy` wrapper executing a validated `CustomStrategySpec`.
#[derive(Debug, Clone)]
pub struct CustomStrategy {
    spec: CustomStrategySpec,
}

impl CustomStrategy {
    pub fn new(spec: CustomStrategySpec) -> Result<Self, StrategyError> {
        spec.validate()?;
        Ok(Self { spec })
    }

    pub fn spec(&self) -> &CustomStrategySpec {
        &self.spec
    }

    fn matches_pair<'a>(&self, pool: &'a PoolState) -> Option<(u128, u128, &'a PoolState)> {
        if pool.network != self.spec.allowed_network
            || !self.spec.allowed_venues.contains(&pool.venue)
        {
            return None;
        }
        if pool.asset_a == self.spec.base_asset && pool.asset_b == self.spec.quote_asset {
            Some((pool.reserve_a, pool.reserve_b, pool))
        } else if pool.asset_b == self.spec.base_asset && pool.asset_a == self.spec.quote_asset {
            Some((pool.reserve_b, pool.reserve_a, pool))
        } else {
            None
        }
    }
}

impl Strategy for CustomStrategy {
    fn descriptor(&self) -> StrategyDescriptor {
        let kind = match &self.spec.rule {
            CustomStrategyRule::SpotSpread { .. } => StrategyKind::SpotArbitrage,
            CustomStrategyRule::PriceThreshold { .. }
            | CustomStrategyRule::PoolLiquidity { .. } => StrategyKind::SignalTrading,
        };
        StrategyDescriptor {
            id: self.spec.id.clone(),
            name: self.spec.name.clone(),
            version: self.spec.version.clone(),
            kind,
            enabled: self.spec.enabled,
        }
    }

    fn evaluate(
        &self,
        snapshot: &MarketDataSnapshot,
    ) -> Result<Vec<OpportunityCandidate>, StrategyError> {
        if !self.spec.enabled {
            return Err(StrategyError::Disabled(self.spec.id.clone()));
        }

        snapshot
            .validate()
            .map_err(|e| StrategyError::InvalidMarketData(e.to_string()))?;

        if snapshot.network != self.spec.allowed_network {
            return Ok(Vec::new());
        }

        let matching: Vec<(u128, u128, &PoolState)> = snapshot
            .pools
            .iter()
            .filter_map(|p| self.matches_pair(p))
            .collect();

        let mut candidates = Vec::new();

        match &self.spec.rule {
            CustomStrategyRule::SpotSpread {
                min_spread_bps,
                trade_amount,
            } => {
                let trade_amount = u128::from(*trade_amount);
                for i in 0..matching.len() {
                    for j in (i + 1)..matching.len() {
                        let (res_a1, res_b1, p1) = matching[i];
                        let (res_a2, res_b2, p2) = matching[j];
                        for ((r_in1, r_out1, first), (r_in2, r_out2, second)) in [
                            ((res_a1, res_b1, p1), (res_b2, res_a2, p2)),
                            ((res_a2, res_b2, p2), (res_b1, res_a1, p1)),
                        ] {
                            let Some(mid) = constant_product_amount_out(
                                trade_amount,
                                r_in1,
                                r_out1,
                                first.fee_bps,
                            ) else {
                                continue;
                            };
                            let Some(out) =
                                constant_product_amount_out(mid, r_in2, r_out2, second.fee_bps)
                            else {
                                continue;
                            };
                            if out <= trade_amount {
                                continue;
                            }
                            let gross = out - trade_amount;
                            let spread_bps = gross
                                .saturating_mul(BPS_DENOMINATOR)
                                .checked_div(trade_amount)
                                .unwrap_or(0);
                            if spread_bps >= u128::from(*min_spread_bps) {
                                if let Ok(gross_i128) = i128::try_from(gross) {
                                    candidates.push(OpportunityCandidate {
                                        id: format!(
                                            "{}:{}:{}:{}",
                                            self.spec.id,
                                            snapshot.sequence,
                                            first.pool_id,
                                            second.pool_id
                                        ),
                                        strategy_id: self.spec.id.clone(),
                                        domain: ExecutionDomain::new(&snapshot.network),
                                        input_asset: AssetId::new(&self.spec.base_asset),
                                        output_asset: AssetId::new(&self.spec.quote_asset),
                                        expected_gross_profit: gross_i128,
                                        estimated_costs: self.spec.estimated_gas_cost,
                                        observed_at_unix: snapshot.observed_at_unix,
                                        confidence: Some(1.0),
                                    });
                                }
                            }
                        }
                    }
                }
            }
            CustomStrategyRule::PriceThreshold {
                min_price_scaled,
                max_price_scaled,
                trade_notional,
                expected_edge_bps,
            } => {
                for (res_base, res_quote, pool) in matching {
                    let Some(price_scaled) = res_quote
                        .checked_mul(PRICE_SCALE)
                        .and_then(|v| v.checked_div(res_base))
                    else {
                        continue;
                    };
                    let min_ok =
                        min_price_scaled.is_none_or(|min_p| price_scaled >= u128::from(min_p));
                    let max_ok =
                        max_price_scaled.is_none_or(|max_p| price_scaled <= u128::from(max_p));
                    if min_ok && max_ok {
                        let gross = u128::from(*trade_notional)
                            .saturating_mul(u128::from(*expected_edge_bps))
                            / BPS_DENOMINATOR;
                        if let Ok(gross_i128) = i128::try_from(gross) {
                            if gross_i128 > 0 {
                                candidates.push(OpportunityCandidate {
                                    id: format!(
                                        "{}:{}:{}",
                                        self.spec.id, snapshot.sequence, pool.pool_id
                                    ),
                                    strategy_id: self.spec.id.clone(),
                                    domain: ExecutionDomain::new(&snapshot.network),
                                    input_asset: AssetId::new(&self.spec.base_asset),
                                    output_asset: AssetId::new(&self.spec.quote_asset),
                                    expected_gross_profit: gross_i128,
                                    estimated_costs: self.spec.estimated_gas_cost,
                                    observed_at_unix: snapshot.observed_at_unix,
                                    confidence: Some(0.9),
                                });
                            }
                        }
                    }
                }
            }
            CustomStrategyRule::PoolLiquidity {
                min_reserve_base,
                max_fee_bps,
                trade_notional,
                expected_edge_bps,
            } => {
                for (res_base, _, pool) in matching {
                    if res_base >= u128::from(*min_reserve_base) && pool.fee_bps <= *max_fee_bps {
                        let gross = u128::from(*trade_notional)
                            .saturating_mul(u128::from(*expected_edge_bps))
                            / BPS_DENOMINATOR;
                        if let Ok(gross_i128) = i128::try_from(gross) {
                            if gross_i128 > 0 {
                                candidates.push(OpportunityCandidate {
                                    id: format!(
                                        "{}:{}:{}",
                                        self.spec.id, snapshot.sequence, pool.pool_id
                                    ),
                                    strategy_id: self.spec.id.clone(),
                                    domain: ExecutionDomain::new(&snapshot.network),
                                    input_asset: AssetId::new(&self.spec.base_asset),
                                    output_asset: AssetId::new(&self.spec.quote_asset),
                                    expected_gross_profit: gross_i128,
                                    estimated_costs: self.spec.estimated_gas_cost,
                                    observed_at_unix: snapshot.observed_at_unix,
                                    confidence: Some(0.85),
                                });
                            }
                        }
                    }
                }
            }
        }

        Ok(candidates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market_data::SourceId;
    use crate::strategy::StrategyRegistry;

    fn snapshot() -> MarketDataSnapshot {
        MarketDataSnapshot {
            source_id: SourceId("fixture".into()),
            sequence: 1,
            observed_at_unix: 1_000,
            network: "stellar-testnet".into(),
            pools: vec![
                PoolState {
                    pool_id: "p1".into(),
                    venue: "soroswap".into(),
                    network: "stellar-testnet".into(),
                    asset_a: "XLM".into(),
                    asset_b: "USDC".into(),
                    reserve_a: 100_000,
                    reserve_b: 10_000,
                    fee_bps: 30,
                },
                PoolState {
                    pool_id: "p2".into(),
                    venue: "aquarius".into(),
                    network: "stellar-testnet".into(),
                    asset_a: "XLM".into(),
                    asset_b: "USDC".into(),
                    reserve_a: 100_000,
                    reserve_b: 15_000,
                    fee_bps: 30,
                },
            ],
        }
    }

    #[test]
    fn custom_spot_spread_rule_evaluates_and_registers() {
        let spec = CustomStrategySpec {
            id: "user-custom-arb".into(),
            name: "User Custom Arb".into(),
            version: "0.1.0".into(),
            enabled: true,
            allowed_network: "stellar-testnet".into(),
            allowed_venues: ["soroswap".into(), "aquarius".into()].into_iter().collect(),
            base_asset: "XLM".into(),
            quote_asset: "USDC".into(),
            estimated_gas_cost: 10,
            rule: CustomStrategyRule::SpotSpread {
                min_spread_bps: 200,
                trade_amount: 5_000,
            },
        };

        let strat = CustomStrategy::new(spec).unwrap();
        let mut registry = StrategyRegistry::new();
        registry.register(Box::new(strat)).unwrap();

        let candidates = registry
            .get("user-custom-arb")
            .unwrap()
            .evaluate(&snapshot())
            .unwrap();
        assert_eq!(candidates.len(), 1);
        assert!(candidates[0].expected_net_profit() > 0);
    }

    #[test]
    fn custom_price_threshold_rule_matches_range() {
        let spec = CustomStrategySpec {
            id: "user-price-band".into(),
            name: "User Price Band".into(),
            version: "0.1.0".into(),
            enabled: true,
            allowed_network: "stellar-testnet".into(),
            allowed_venues: ["soroswap".into()].into_iter().collect(),
            base_asset: "XLM".into(),
            quote_asset: "USDC".into(),
            estimated_gas_cost: 5,
            rule: CustomStrategyRule::PriceThreshold {
                min_price_scaled: Some(90_000),  // 0.09
                max_price_scaled: Some(110_000), // 0.11
                trade_notional: 10_000,
                expected_edge_bps: 50,
            },
        };

        let strat = CustomStrategy::new(spec).unwrap();
        let candidates = strat.evaluate(&snapshot()).unwrap();
        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].expected_gross_profit, 50);
    }
}
