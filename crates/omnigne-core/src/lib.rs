pub mod market_data;
pub mod model;
pub mod pipeline;
pub mod risk;
pub mod spot_arbitrage;
pub mod strategy;

pub use market_data::{
    FreshnessPolicy, MarketDataError, MarketDataSnapshot, PoolState, ReplayBuffer, SequenceTracker,
    SourceHealth, SourceId, SourceStatus,
};
pub use model::{AssetId, ExecutionDomain};
pub use pipeline::{
    ApprovedOpportunity, OpportunityPipeline, PipelineContext, PipelineError,
    PipelineRejectionReason, PipelineReport, RejectedCandidate, StrategyEvaluationError,
};
pub use risk::{evaluate_candidate, ExecutionMode, RiskContext, RiskPolicy, RiskRejection};
pub use spot_arbitrage::{constant_product_amount_out, SpotArbitrageConfig, SpotArbitrageStrategy};
pub use spot_arbitrage::{
    constant_product_amount_out, SpotArbitrageConfig, SpotArbitrageStrategy,
};
pub use strategy::{
    OpportunityCandidate, Strategy, StrategyDescriptor, StrategyError, StrategyId, StrategyKind,
    StrategyRegistry,
};
