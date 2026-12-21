use std::collections::{BTreeSet, VecDeque};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::market_data::{MarketDataSnapshot, PoolState};
use crate::model::{AssetId, ExecutionDomain};
use crate::strategy::{
    OpportunityCandidate, Strategy, StrategyDescriptor, StrategyError, StrategyId, StrategyKind,
};

const BPS_DENOMINATOR: u128 = 10_000;
const PRICE_SCALE: u128 = 1_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignalStrategyConfig {
    pub id: StrategyId,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub allowed_network: String,
    pub allowed_venues: BTreeSet<String>,
    pub base_asset: String,
    pub quote_asset: String,
    pub short_window: usize,
    pub long_window: usize,
    pub min_divergence_bps: u32,
    pub trade_notional: u128,
    pub estimated_gas_cost: i128,
}

impl SignalStrategyConfig {
    pub fn validate(&self) -> Result<(), StrategyError> {
        if self.id.trim().is_empty()
            || self.name.trim().is_empty()
            || self.version.trim().is_empty()
        {
            return Err(StrategyError::InvalidConfiguration(
                "strategy id, name, and version must be non-empty".into(),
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
        if self.short_window == 0 || self.short_window >= self.long_window {
            return Err(StrategyError::InvalidConfiguration(
                "moving-average windows must satisfy 0 < short_window < long_window".into(),
            ));
        }
        if self.min_divergence_bps == 0 || self.min_divergence_bps >= BPS_DENOMINATOR as u32 {
            return Err(StrategyError::InvalidConfiguration(
                "min_divergence_bps must be in 1..10000".into(),
            ));
        }
        if self.trade_notional == 0 {
            return Err(StrategyError::InvalidConfiguration(
                "trade_notional must be positive".into(),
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

/// Deterministic moving-average crossover signal strategy using scaled integer prices.
pub struct SignalStrategy {
    config: SignalStrategyConfig,
    price_history: Mutex<VecDeque<u128>>,
}

impl SignalStrategy {
    pub fn new(config: SignalStrategyConfig) -> Result<Self, StrategyError> {
        config.validate()?;
        let cap = config.long_window;
        Ok(Self {
            config,
            price_history: Mutex::new(VecDeque::with_capacity(cap)),
        })
    }

    pub fn config(&self) -> &SignalStrategyConfig {
        &self.config
    }

    fn extract_scaled_price(&self, pool: &PoolState) -> Option<u128> {
        if pool.network != self.config.allowed_network
            || !self.config.allowed_venues.contains(&pool.venue)
        {
            return None;
        }
        if pool.asset_a == self.config.base_asset && pool.asset_b == self.config.quote_asset {
            pool.reserve_b
                .checked_mul(PRICE_SCALE)?
                .checked_div(pool.reserve_a)
        } else if pool.asset_b == self.config.base_asset && pool.asset_a == self.config.quote_asset
        {
            pool.reserve_a
                .checked_mul(PRICE_SCALE)?
                .checked_div(pool.reserve_b)
        } else {
            None
        }
    }
}

impl Strategy for SignalStrategy {
    fn descriptor(&self) -> StrategyDescriptor {
        StrategyDescriptor {
            id: self.config.id.clone(),
            name: self.config.name.clone(),
            version: self.config.version.clone(),
            kind: StrategyKind::SignalTrading,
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

        let Some(price) = snapshot
            .pools
            .iter()
            .find_map(|p| self.extract_scaled_price(p))
        else {
            return Ok(Vec::new());
        };

        let mut history = self
            .price_history
            .lock()
            .map_err(|_| StrategyError::Evaluation("signal price history lock poisoned".into()))?;

        if history.len() == self.config.long_window {
            history.pop_front();
        }
        history.push_back(price);

        if history.len() < self.config.long_window {
            return Ok(Vec::new());
        }

        let long_sum: u128 = history.iter().copied().sum();
        let long_sma = long_sum / (self.config.long_window as u128);

        let short_sum: u128 = history
            .iter()
            .rev()
            .take(self.config.short_window)
            .copied()
            .sum();
        let short_sma = short_sum / (self.config.short_window as u128);

        if short_sma <= long_sma || long_sma == 0 {
            return Ok(Vec::new());
        }

        let divergence_bps = (short_sma - long_sma)
            .checked_mul(BPS_DENOMINATOR)
            .and_then(|v| v.checked_div(long_sma))
            .unwrap_or(0);

        if divergence_bps < u128::from(self.config.min_divergence_bps) {
            return Ok(Vec::new());
        }

        let expected_gross = self
            .config
            .trade_notional
            .checked_mul(divergence_bps)
            .and_then(|v| v.checked_div(BPS_DENOMINATOR))
            .and_then(|v| i128::try_from(v).ok())
            .unwrap_or(0);

        if expected_gross <= 0 {
            return Ok(Vec::new());
        }

        let confidence = ((divergence_bps as f64) / 1_000.0).clamp(0.1, 1.0);

        Ok(vec![OpportunityCandidate {
            id: format!(
                "{}:{}:{}:{}",
                self.config.id, snapshot.sequence, self.config.base_asset, divergence_bps
            ),
            strategy_id: self.config.id.clone(),
            domain: ExecutionDomain::new(&snapshot.network),
            input_asset: AssetId::new(&self.config.quote_asset),
            output_asset: AssetId::new(&self.config.base_asset),
            expected_gross_profit: expected_gross,
            estimated_costs: self.config.estimated_gas_cost,
            observed_at_unix: snapshot.observed_at_unix,
            confidence: Some(confidence),
        }])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market_data::SourceId;

    fn snap(seq: u64, reserve_xlm: u128, reserve_usdc: u128) -> MarketDataSnapshot {
        MarketDataSnapshot {
            source_id: SourceId("stellar-horizon-fixture".into()),
            sequence: seq,
            observed_at_unix: 1_000 + seq,
            network: "stellar-testnet".into(),
            pools: vec![PoolState {
                pool_id: "p-1".into(),
                venue: "soroswap".into(),
                network: "stellar-testnet".into(),
                asset_a: "XLM".into(),
                asset_b: "USDC".into(),
                reserve_a: reserve_xlm,
                reserve_b: reserve_usdc,
                fee_bps: 30,
            }],
        }
    }

    fn default_config() -> SignalStrategyConfig {
        SignalStrategyConfig {
            id: "stellar-sma-signal".into(),
            name: "Stellar SMA Signal".into(),
            version: "0.1.0".into(),
            enabled: true,
            allowed_network: "stellar-testnet".into(),
            allowed_venues: ["soroswap".into()].into_iter().collect(),
            base_asset: "XLM".into(),
            quote_asset: "USDC".into(),
            short_window: 2,
            long_window: 4,
            min_divergence_bps: 200, // 2%
            trade_notional: 10_000,
            estimated_gas_cost: 10,
        }
    }

    #[test]
    fn rejects_invalid_windows() {
        let mut cfg = default_config();
        cfg.short_window = 4;
        cfg.long_window = 4;
        assert!(matches!(
            SignalStrategy::new(cfg),
            Err(StrategyError::InvalidConfiguration(_))
        ));
    }

    #[test]
    fn emits_signal_only_after_warmup_and_positive_crossover() {
        let strategy = SignalStrategy::new(default_config()).unwrap();

        // Warmup at price 0.10 USDC/XLM
        assert!(strategy
            .evaluate(&snap(1, 100_000, 10_000))
            .unwrap()
            .is_empty());
        assert!(strategy
            .evaluate(&snap(2, 100_000, 10_000))
            .unwrap()
            .is_empty());
        assert!(strategy
            .evaluate(&snap(3, 100_000, 10_000))
            .unwrap()
            .is_empty());

        // Price jumps to 0.14 USDC/XLM -> short_sma > long_sma
        let candidates = strategy.evaluate(&snap(4, 100_000, 14_000)).unwrap();
        assert_eq!(candidates.len(), 1);
        assert!(candidates[0].expected_net_profit() > 0);
    }
}
