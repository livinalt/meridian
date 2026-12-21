# Build 08 — Signal Strategy, Backtesting, and Paper Trading

## Goal
Implement a deterministic signal-trading strategy, a hypothetical paper-trading ledger
with explicit PnL classification, and a replay-driven backtest runner.

## Deliverables
- `signal.rs`:
  - `SignalStrategyConfig` and `SignalStrategy` (`StrategyKind::SignalTrading`):
    bounded integer moving-average crossover signal over allowlisted pools.
- `paper_trading.rs`:
  - `PnlKind` (`Estimated`, `Paper`, `Simulated`, `Realized`) for strict PnL separation.
  - `PaperTrade`, `PaperLedger`, and `PaperTradingError` (rejects `ExecutionMode::Live`
    and duplicate candidate IDs, computes `total_paper_pnl` and `max_drawdown`).
  - `BacktestConfig`, `BacktestSummary`, and `BacktestRunner::run` to replay
    `MarketDataSnapshot` sequences through `OpportunityPipeline` in `ExecutionMode::Replay`.
- Unit and integration tests covering warmup, crossover signal generation, `ReplayBuffer`
  backtesting, and live-mode rejection in `PaperLedger`.

## Safety invariants
- Paper and backtest PnL are explicitly tagged `PnlKind::Paper` and never represented
  as realized trading results.
- `PaperLedger` rejects `ExecutionMode::Live` reports.
- `BacktestRunner` enforces `SequenceTracker`, `FreshnessPolicy`, and `RiskPolicy`
  via `OpportunityPipeline`.
- No AI model or autonomous live execution is included.

## Non-goals
No ML/AI inference runtime, live order execution, capital reservations, or transaction
signing/submission.

## Acceptance
Run formatting, all workspace tests, and Clippy. Verify signal warmup/crossover,
replay backtesting, drawdown calculation, and live-mode rejection.
