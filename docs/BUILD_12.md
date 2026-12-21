# Build 12 — End-to-End Testing, Security Review, Deployment, and Operational Runbooks

## Goal
Validate the full Meridian stack end-to-end and provide security review documentation
and operational runbooks for safe deployment and incident response.

## Deliverables
- `crates/meridian-core/tests/e2e_pipeline.rs`:
  - Full end-to-end integration test combining `SpotArbitrageStrategy`,
    `FlashLoanArbitrageStrategy`, `LiquidationStrategy`, `LeveragedStrategy`,
    `OpportunityPipeline`, `CapitalManager`, `ExecutionCoordinator`, and
    `ControlPlaneState` / `render_dashboard_html`.
  - End-to-end replay backtest integration test with `SignalStrategy`, `ReplayBuffer`,
    and `BacktestRunner`.
- `docs/SECURITY_REVIEW.md`: safety controls matrix and pre-live security gate.
- `docs/RUNBOOK.md`: operational runbooks for kill switch, stale data, daily loss
  circuit breaker, reservation recovery, and staged deployment.

## Acceptance
Run formatting, all unit and integration tests, and Clippy before any testnet or live
deployment.
