pub mod advisory;
pub mod api;
pub mod capital;
pub mod custom_strategy;
pub mod execution;
pub mod flash_loan;
pub mod lending;
pub mod leverage;
pub mod liquidation;
pub mod market_data;
pub mod model;
pub mod paper_trading;
pub mod pipeline;
pub mod risk;
pub mod signal;
pub mod spot_arbitrage;
pub mod strategy;

pub use advisory::{
    AdvisoryProvider, AdvisoryRanker, AdvisorySignal, HeuristicAdvisoryProvider, RankedOpportunity,
};
pub use api::{
    render_dashboard_html, AssetBalanceView, ControlPlaneError, ControlPlaneState,
    DashboardSnapshot, MarketPoolView, NotificationSettings, NotificationSettingsView,
    PlatformNotification, PortfolioRiskView, PortfolioView, PricePoint, StrategyPnlView,
    UserProfile,
};
pub use capital::{
    CapitalError, CapitalManager, CapitalReservation, PortfolioRiskPolicy, ReservationStatus,
};
pub use custom_strategy::{CustomStrategy, CustomStrategyRule, CustomStrategySpec};
pub use execution::{
    ExecutionCoordinator, ExecutionError, ExecutionPolicy, ExecutionRecord, ExecutionRequest,
    ExecutionStatus, SignedTransaction, SigningPolicy, SimulationResult, StellarExecutionAdapter,
    SubmissionResult, TransactionSigner,
};
pub use flash_loan::{
    flash_loan_fee_ceil, FlashLoanArbitrageStrategy, FlashLoanConfig, FlashLoanFeasibilityError,
    FlashLoanProtocol,
};
pub use lending::{
    InMemoryLendingAdapter, LendingAdapter, LendingError, LendingPosition,
    LendingProtocolDescriptor, LendingSnapshot,
};
pub use leverage::{
    compute_safe_leverage_plan, evaluate_leverage_level, LeverageConfig, LeveragePlan,
    LeveragedStrategy,
};
pub use liquidation::{compute_liquidation_bonus, LiquidationConfig, LiquidationStrategy};
pub use market_data::{
    FreshnessPolicy, MarketDataError, MarketDataSnapshot, PoolState, ReplayBuffer, SequenceTracker,
    SourceHealth, SourceId, SourceStatus,
};
pub use model::{AssetId, ExecutionDomain};
pub use paper_trading::{
    BacktestConfig, BacktestRunner, BacktestSummary, PaperLedger, PaperTrade, PaperTradingError,
    PnlKind,
};
pub use pipeline::{
    ApprovedOpportunity, OpportunityPipeline, PipelineContext, PipelineError,
    PipelineRejectionReason, PipelineReport, RejectedCandidate, StrategyEvaluationError,
};
pub use risk::{evaluate_candidate, ExecutionMode, RiskContext, RiskPolicy, RiskRejection};
pub use signal::{SignalStrategy, SignalStrategyConfig};
pub use spot_arbitrage::{constant_product_amount_out, SpotArbitrageConfig, SpotArbitrageStrategy};
pub use strategy::{
    OpportunityCandidate, Strategy, StrategyDescriptor, StrategyError, StrategyId, StrategyKind,
    StrategyRegistry,
};
