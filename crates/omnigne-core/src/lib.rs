pub mod risk;
pub mod strategy;

pub use risk::{evaluate_candidate, ExecutionMode, RiskContext, RiskPolicy, RiskRejection};
pub use strategy::{
    OpportunityCandidate, Strategy, StrategyDescriptor, StrategyError, StrategyId,
    StrategyKind, StrategyRegistry,
};
