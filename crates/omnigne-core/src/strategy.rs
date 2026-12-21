use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::model::{AssetId, ExecutionDomain};

/// Stable identifier for a strategy implementation.
pub type StrategyId = String;

/// The strategy family. Individual strategies can be enabled independently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrategyKind {
    SpotArbitrage,
    FlashLoanArbitrage,
    LeveragedOpportunity,
    Liquidation,
    SignalTrading,
}

/// Public metadata used by the registry and future API/dashboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrategyDescriptor {
    pub id: StrategyId,
    pub name: String,
    pub version: String,
    pub kind: StrategyKind,
    pub enabled: bool,
}

/// A strategy's proposed opportunity. This is an analysis result, not an order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpportunityCandidate {
    pub id: String,
    pub strategy_id: StrategyId,
    pub domain: ExecutionDomain,
    pub input_asset: AssetId,
    pub output_asset: AssetId,
    /// Expected gross profit in the smallest unit of the chosen accounting asset.
    pub expected_gross_profit: i128,
    /// Estimated costs in the same accounting unit.
    pub estimated_costs: i128,
    /// Unix timestamp at which the underlying data was observed.
    pub observed_at_unix: u64,
    /// Optional model/signal confidence in the inclusive range [0, 1].
    pub confidence: Option<f64>,
}

impl OpportunityCandidate {
    pub fn expected_net_profit(&self) -> i128 {
        self.expected_gross_profit.saturating_sub(self.estimated_costs)
    }
}

/// Strategy implementations analyse snapshots and return candidates only.
/// Signing and transaction submission are deliberately outside this trait.
pub trait Strategy: Send + Sync {
    fn descriptor(&self) -> StrategyDescriptor;

    fn evaluate(
        &self,
        snapshot: &crate::model::MarketSnapshot,
    ) -> Result<Vec<OpportunityCandidate>, StrategyError>;
}

#[derive(Debug, Error)]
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
}

/// Registry for independently managed strategy implementations.
#[derive(Default)]
pub struct StrategyRegistry {
    strategies: BTreeMap<StrategyId, Box<dyn Strategy>>,
}

impl StrategyRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, strategy: Box<dyn Strategy>) -> Result<(), StrategyError> {
        let id = strategy.descriptor().id;
        if self.strategies.contains_key(&id) {
            return Err(StrategyError::DuplicateId(id));
        }
        self.strategies.insert(id, strategy);
        Ok(())
    }

    pub fn get(&self, id: &str) -> Option<&dyn Strategy> {
        self.strategies.get(id).map(Box::as_ref)
    }

    pub fn descriptors(&self) -> Vec<StrategyDescriptor> {
        self.strategies
            .values()
            .map(|strategy| strategy.descriptor())
            .collect()
    }

    pub fn len(&self) -> usize {
        self.strategies.len()
    }

    pub fn is_empty(&self) -> bool {
        self.strategies.is_empty()
    }
}
