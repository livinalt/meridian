# Build 18 — Dedicated Frontend & Expanded Live Control-Plane API

## Goal
Provide a dedicated React + Vite + TypeScript frontend (`frontend/`) backed by an
expanded, CORS-enabled Rust JSON API in `meridian-cli` supporting live multi-portfolio
management, live custom-strategy creation, risk-policy updates, and real-time activity
telemetry.

## Deliverables
- `crates/meridian-core/src/api.rs`:
  - `PortfolioView`, `active_portfolio_id`, `portfolios`, `register_strategy`,
    `upsert_portfolio`, `select_portfolio`, and `registry()` accessors.
- `crates/meridian-cli/src/http_server.rs`:
  - Full `Content-Length` body parsing, CORS headers, and `OPTIONS` preflight support.
  - `POST /api/strategies` (create & activate `CustomStrategySpec` live).
  - `POST /api/portfolios` (create or sync live Horizon Testnet `G...` wallet).
  - `POST /api/portfolios/select` (switch active portfolio).
  - `POST /api/risk-policy` (update `RiskPolicy` limits live).
- `crates/meridian-cli/src/main.rs`:
  - Evaluates `OpportunityPipeline` against `ControlPlaneState`'s live registry &
    risk policy so UI changes take effect immediately; `--cycles 0` runs continuously.
- `frontend/`:
  - React + Vite + TypeScript dashboard (`Overview & Live Activity`, `Strategies & Builder`,
    `Portfolios & Stellar Wallets`, `Advisory AI & Risk Policy`).
