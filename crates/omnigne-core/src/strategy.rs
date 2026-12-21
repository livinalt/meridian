use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::market_data::MarketDataSnapshot;
use crate::model::{AssetId, ExecutionDomain};

pub type StrategyId = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrategyKind {
    SpotArbitrage,
    FlashLoanArbitrage,
    LeveragedOpportunity,
    Liquidation,
    SignalTrading,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrategyDescriptor {
    pub id: StrategyId,
    pub name: String,
    pub version: String,
    pub kind: StrategyKind,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpportunityCandidate {
    pub id: String,
    pub strategy_id: StrategyId,
    pub domain: ExecutionDomain,
    pub input_asset: AssetId,
    pub output_asset: AssetId,
    pub expected_gross_profit: i128,
    pub estimated_costs: i128,
    pub observed_at_unix: u64,
    pub confidence: Option<f64>,
}

impl OpportunityCandidate {
    pub fn expected_net_profit(&self) -> i128 {
        self.expected_gross_profit
            .saturating_sub(self.estimated_costs)
    }
}

pub trait Strategy: Send + Sync {
    fn descriptor(&self) -> StrategyDescriptor;
    fn evaluate(
        &self,
        snapshot: &MarketDataSnapshot,
    ) -> Result<Vec<OpportunityCandidate>, StrategyError>;
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum StrategyError {
    #[error("strategy is disabled: {0}")]
    Disabled(String),
    #[error("invalid strategy configuration: {0}")]
    InvalidConfiguration(String),
    #[error("market data is not usable: {0}")]
    InvalidMarketData(String),
    #[error("strategy evaluation failed: {0}")]
    Evaluation(String),
    #[error("strategy identifier is already registered: {0}")]
    DuplicateId(String),
    #[error("strategy not found: {0}")]
    NotFound(String),
}

#[derive(Default)]
pub struct StrategyRegistry {
    strategies: BTreeMap<StrategyId, Box<dyn Strategy>>,
    enabled_overrides: BTreeMap<StrategyId, bool>,
}

impl StrategyRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, strategy: Box<dyn Strategy>) -> Result<(), StrategyError> {
        let descriptor = strategy.descriptor();
        if descriptor.id.trim().is_empty()
            || descriptor.name.trim().is_empty()
            || descriptor.version.trim().is_empty()
        {
            return Err(StrategyError::InvalidConfiguration(
                "strategy id, name, and version must be non-empty".into(),
            ));
        }
        if self.strategies.contains_key(&descriptor.id) {
            return Err(StrategyError::DuplicateId(descriptor.id));
        }
        self.strategies.insert(descriptor.id, strategy);
        Ok(())
    }

    pub fn unregister(&mut self, id: &str) -> Option<Box<dyn Strategy>> {
        self.enabled_overrides.remove(id);
        self.strategies.remove(id)
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<(), StrategyError> {
        if !self.strategies.contains_key(id) {
            return Err(StrategyError::NotFound(id.to_string()));
        }
        self.enabled_overrides.insert(id.to_string(), enabled);
        Ok(())
    }

    pub fn is_enabled(&self, id: &str) -> Option<bool> {
        self.strategies.get(id).map(|strategy| {
            self.enabled_overrides
                .get(id)
                .copied()
                .unwrap_or_else(|| strategy.descriptor().enabled)
        })
    }

    pub fn get(&self, id: &str) -> Option<&dyn Strategy> {
        self.strategies.get(id).map(Box::as_ref)
    }

    pub fn descriptors(&self) -> Vec<StrategyDescriptor> {
        self.strategies
            .values()
            .map(|strategy| {
                let mut descriptor = strategy.descriptor();
                if let Some(&override_enabled) = self.enabled_overrides.get(&descriptor.id) {
                    descriptor.enabled = override_enabled;
                }
                descriptor
            })
            .collect()
    }

    pub fn enabled_strategies(&self) -> Vec<&dyn Strategy> {
        self.strategies
            .iter()
            .filter(|(id, strategy)| {
                self.enabled_overrides
                    .get(*id)
                    .copied()
                    .unwrap_or_else(|| strategy.descriptor().enabled)
            })
            .map(|(_, strategy)| strategy.as_ref())
            .collect()
    }

    pub fn len(&self) -> usize {
        self.strategies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.strategies.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market_data::{PoolState, SourceId};

    struct StubStrategy {
        descriptor: StrategyDescriptor,
    }

    impl Strategy for StubStrategy {
        fn descriptor(&self) -> StrategyDescriptor {
            self.descriptor.clone()
        }

        fn evaluate(
            &self,
            _snapshot: &MarketDataSnapshot,
        ) -> Result<Vec<OpportunityCandidate>, StrategyError> {
            Ok(Vec::new())
        }
    }

    fn stub(id: &str, enabled: bool) -> Box<dyn Strategy> {
        Box::new(StubStrategy {
            descriptor: StrategyDescriptor {
                id: id.into(),
                name: format!("Strategy {id}"),
                version: "0.1.0".into(),
                kind: StrategyKind::SpotArbitrage,
                enabled,
            },
        })
    }

    #[test]
    fn registers_and_lists_in_deterministic_order() {
        let mut registry = StrategyRegistry::new();
        registry.register(stub("strat-b", true)).unwrap();
        registry.register(stub("strat-a", false)).unwrap();

        let ids: Vec<String> = registry.descriptors().into_iter().map(|d| d.id).collect();
        assert_eq!(ids, vec!["strat-a", "strat-b"]);
        assert_eq!(registry.len(), 2);
        assert!(!registry.is_empty());
    }

    #[test]
    fn rejects_duplicate_and_empty_strategy_ids() {
        let mut registry = StrategyRegistry::new();
        assert!(matches!(
            registry.register(stub("  ", true)),
            Err(StrategyError::InvalidConfiguration(_))
        ));

        registry.register(stub("strat-a", true)).unwrap();
        assert!(matches!(
            registry.register(stub("strat-a", true)),
            Err(StrategyError::DuplicateId(id)) if id == "strat-a"
        ));
    }

    #[test]
    fn toggles_strategy_enablement_and_filters_enabled() {
        let mut registry = StrategyRegistry::new();
        registry.register(stub("strat-a", true)).unwrap();
        registry.register(stub("strat-b", false)).unwrap();

        assert_eq!(registry.is_enabled("strat-a"), Some(true));
        assert_eq!(registry.is_enabled("strat-b"), Some(false));
        assert_eq!(registry.enabled_strategies().len(), 1);

        registry.set_enabled("strat-a", false).unwrap();
        registry.set_enabled("strat-b", true).unwrap();

        assert_eq!(registry.is_enabled("strat-a"), Some(false));
        assert_eq!(registry.is_enabled("strat-b"), Some(true));
        let enabled_ids: Vec<String> = registry
            .enabled_strategies()
            .into_iter()
            .map(|s| s.descriptor().id)
            .collect();
        assert_eq!(enabled_ids, vec!["strat-b"]);

        assert!(matches!(
            registry.set_enabled("missing", true),
            Err(StrategyError::NotFound(_))
        ));
    }

    #[test]
    fn unregisters_strategy_and_clears_override() {
        let mut registry = StrategyRegistry::new();
        registry.register(stub("strat-a", true)).unwrap();
        registry.set_enabled("strat-a", false).unwrap();

        assert!(registry.unregister("strat-a").is_some());
        assert!(registry.is_empty());
        assert_eq!(registry.is_enabled("strat-a"), None);

        // Re-registering starts with the strategy's own descriptor default again.
        registry.register(stub("strat-a", true)).unwrap();
        assert_eq!(registry.is_enabled("strat-a"), Some(true));
    }

    #[test]
    fn candidate_net_profit_saturates_cleanly() {
        let candidate = OpportunityCandidate {
            id: "opp-1".into(),
            strategy_id: "strat-a".into(),
            domain: ExecutionDomain::new("stellar-testnet"),
            input_asset: AssetId::new("XLM"),
            output_asset: AssetId::new("USDC"),
            expected_gross_profit: 100,
            estimated_costs: 35,
            observed_at_unix: 100,
            confidence: Some(0.9),
        };
        assert_eq!(candidate.expected_net_profit(), 65);

        let _unused = MarketDataSnapshot {
            source_id: SourceId("s".into()),
            sequence: 1,
            observed_at_unix: 100,
            network: "stellar-testnet".into(),
            pools: vec![PoolState {
                pool_id: "p1".into(),
                venue: "v".into(),
                network: "stellar-testnet".into(),
                asset_a: "A".into(),
                asset_b: "B".into(),
                reserve_a: 10,
                reserve_b: 10,
                fee_bps: 30,
            }],
        };
    }
}
