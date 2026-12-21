# Build 11 — API and Dashboard for Strategy Settings, Balances, Risk, and Monitoring

## Goal
Provide a deterministic control-plane API model and self-contained monitoring dashboard
for managing strategy settings, viewing balances and portfolio exposure, updating risk
limits, toggling the kill switch, and inspecting pipeline/execution telemetry.

## Deliverables
- `api.rs`:
  - `ControlPlaneState` managing `StrategyRegistry`, `CapitalManager`, `RiskPolicy`,
    `ExecutionMode`, `kill_switch_active`, `SourceHealth` map, bounded audit history
    (`PipelineReport`, `ExecutionRecord`), and `PaperLedger`.
  - `DashboardSnapshot`, `AssetBalanceView`, `PortfolioRiskView`, and `ControlPlaneError`.
  - `render_dashboard_html(&DashboardSnapshot)` rendering a self-contained HTML
    monitoring page.
- Unit tests covering strategy toggling, kill switch state, risk-policy validation,
  balance/source snapshots, and HTML dashboard rendering.

## Safety invariants
- `ControlPlaneState` defaults to `ExecutionMode::Paper` and validates non-negative
  risk limits on `update_risk_policy`.
- Kill switch state and execution mode are surfaced explicitly in both JSON snapshots
  and the HTML dashboard.
- HTML rendering escapes all dynamic identifiers/labels.

## Non-goals
No HTTP server/TLS binding, authentication middleware, or external frontend bundler.

## Acceptance
Run formatting, all workspace tests, and Clippy. Verify strategy settings, risk
validation, kill switch, dashboard snapshot, and HTML rendering.
