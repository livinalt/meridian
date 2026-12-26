# Meridian

**Find better DeFi opportunities. Understand the risk. Execute with confidence.**

Meridian is an intelligent, Stellar-native DeFi trading assistant that scans supported markets, identifies potential trading opportunities, calculates fees and risks, and lets users simulate or execute approved trades with transparent risk controls.

- **Explainable Opportunity Engine**: Every opportunity shows expected net profit, estimated costs, and why it passed shared risk checks—with inline AI-assisted anomaly and confidence insights.
- **User-Controlled Safety**: Choose simple presets (**Conservative**, **Balanced**, **Aggressive**), enforce daily loss and max-trade limits, and halt all activity anytime with the **Emergency Stop**.
- **Stellar-Native**: Built for Stellar Horizon & Soroban RPC (`Replay`, `Paper`, `Simulation`, and gated `Live` modes), supporting Freighter/Varial, xBull, Albedo, Rabet, and direct Horizon Testnet mode (`Horizon Direct`) for browser-only deployments.
- **User Stories & Journey**: See [docs/USER_STORIES.md](docs/USER_STORIES.md) for the end-to-end user journey and 5-section UX architecture.

> [!NOTE]
> Meridian is not a guaranteed-yield product. Returns are uncertain, strategies can lose money, and small balances may be uneconomic after fees, spreads, slippage, and failed transactions. Live mode is disabled by default.

## Who Meridian Is For

Meridian is built for **Stellar DeFi users and active traders** who want to monitor SDEX/AMM markets, test custom rules (plain-form or JSON), understand fees and risk before committing capital, and execute or halt trades from one transparent interface—without blindly trusting opaque bots.

## How to Run (One-Command Demo)

### Option A — Full Stack (Rust Engine + Stellar Testnet + Web UI)

1. Start the Rust CLI & HTTP control-plane server (streams live Stellar Testnet ledgers, SDEX liquidity pools, and account balances):
   ```bash
   cargo run -p meridian-cli --locked -- simulation --testnet --account GABPSEEQMX6GWD75SGPDQR2W4NLNCCSWSBODDIR2JOWH4CGC6FGPBSO6 --sync-balances --strategies examples/custom_strategies.json --cycles 0 --interval 5 --serve --bind 127.0.0.1:8090
   ```
2. In a second terminal, start the React frontend (`http://127.0.0.1:5173`):
   ```bash
   cd frontend && npm install && npm run dev
   ```
   *(Or open the built-in HTML dashboard directly at `http://127.0.0.1:8090/`.)*

### Option B — Live Frontend Only (Vercel / Horizon Direct Mode)

When deployed to static hosting (such as Vercel) without `VITE_API_BASE` pointing to a hosted Rust backend, the React app automatically runs in **Horizon Direct** mode: it connects straight to `https://horizon-testnet.stellar.org` and `https://friendbot.stellar.org` for live ledger tracking, SDEX pool quotes, wallet connection, Friendbot funding, and browser-side trade simulation.

### Environment Variables (No Secrets Committed)

| Variable | Required For | Description |
| :--- | :--- | :--- |
| `MERIDIAN_STELLAR_SECRET_KEY` | Live Testnet submission (`live-testnet` / UI **Submit Live**) | 56-character Stellar `S...` secret seed for signing transactions |
| `VITE_API_BASE` | Hosted frontend -> hosted Rust backend | Optional API base URL (e.g. `https://api.example.com`); defaults to relative `/api` with automatic **Horizon Direct** fallback |

## Honest Scope & Stellar Testnet Verification

In the spirit of transparent engineering:
- **Live on Stellar Testnet**: Horizon ledger & SDEX liquidity-pool streaming, account balance sync (`--sync-balances`), Friendbot funding (`fund-testnet`), pure-Rust XDR transaction building (`xdr.rs`), isolated Ed25519 signing (`EnvSecretSigner`), Horizon `POST /transactions` & Soroban RPC `simulateTransaction` / `sendTransaction`, and wallet connection (Freighter/Varial, xBull, Albedo, Rabet, or `G...` key).
- **Simulated / In-Memory**: Strategy backtesting (`replay`), `Paper` mode, `Horizon Direct` browser fallback (when no Rust backend is hosted), and Telegram/WhatsApp/Email alert webhooks unless configured with external webhook URLs/tokens.
- **Testnet Account**: `GABPSEEQMX6GWD75SGPDQR2W4NLNCCSWSBODDIR2JOWH4CGC6FGPBSO6`
- **Deployed Soroban Vault Contract (`meridian-vault`)**: `CAJRP2U5MIEAAKF4V64O5LPODAPGFJQYVZKXRL43Q533QLNTEQ65DNND` ([Stellar Lab](https://lab.stellar.org/r/testnet/contract/CAJRP2U5MIEAAKF4V64O5LPODAPGFJQYVZKXRL43Q533QLNTEQ65DNND))
  - WASM Upload TX: [`c956075bd83c21b360758d1241022373386ad24bfc0b6f5cd9717ea4ca38abb1`](https://stellar.expert/explorer/testnet/tx/c956075bd83c21b360758d1241022373386ad24bfc0b6f5cd9717ea4ca38abb1)
  - Contract Deploy TX: [`ffee4653221480996e436d80e9d2ce337ba333b40179ff2d042fa7ca5c29643c`](https://stellar.expert/explorer/testnet/tx/ffee4653221480996e436d80e9d2ce337ba333b40179ff2d042fa7ca5c29643c)

## Core Principles

- **Deterministic quantitative foundation**: Strategies propose `OpportunityCandidate`s from validated market-data snapshots; they never own signing keys or execute transactions. AI output (if added later) is advisory only and cannot sign transactions or bypass risk policy.
- **Shared risk & safety gates**: Every candidate passes centralized `RiskPolicy` evaluation, freshness/source-health checks, and kill-switch enforcement.
- **Chain-neutral core**: The core crate (`crates/meridian-core`) keeps strategy, market-data, risk, and pipeline contracts independent of network-specific adapters.
- **Execution modes**: `Replay` (historical/recorded data), `Paper` (hypothetical trades), `Simulation` (network state simulation), and `Live` (off by default; requires explicit user enablement, verified adapters, policy checks, limits, monitoring, and security review).

## Workspace Structure

- [Cargo.toml](Cargo.toml) — Workspace manifest
- [crates/meridian-core](crates/meridian-core) — Core quantitative contracts, market-data validation, risk policy, strategy registry, capital manager, execution coordinator, backtester, and control-plane dashboard
- [crates/meridian-cli](crates/meridian-cli) — Runnable CLI & HTTP API/dashboard server (`replay`, `paper`, `simulation`, `live-testnet`, `fund-testnet`, `dashboard`) with Stellar Testnet Horizon & Soroban RPC adapters
- [frontend](frontend) — Dedicated React + Vite + TypeScript web frontend for live portfolios, custom-strategy builder, execution history, and risk/kill-switch controls
- [docs/PRODUCT_AND_IMPLEMENTATION_PLAN.md](docs/PRODUCT_AND_IMPLEMENTATION_PLAN.md) — Product scope, safety requirements, and 12-stage implementation sequence
- [docs/decisions](docs/decisions) — Architecture Decision Records (ADRs)

## Builds

### Build 01 — Quantitative Strategy and Risk Foundation
- **Spec & ADR**: [docs/BUILD_01.md](docs/BUILD_01.md) | [ADR 0001](docs/decisions/0001-modular-quant-strategy-boundaries.md)
- **Deliverables**:
  - `strategy.rs`: `Strategy` trait, `StrategyDescriptor`, `StrategyKind`, `OpportunityCandidate`, `StrategyError`, and `StrategyRegistry`.
  - `risk.rs`: `ExecutionMode`, `RiskPolicy`, `RiskContext`, `RiskRejection`, and deterministic `evaluate_candidate` checks.
- **Safety invariants**: Strategies only propose candidates; every candidate must pass shared risk evaluation; live mode is never the default; stale/missing data is rejected; net expected profit must exceed configured minimum after estimated costs.
- **Non-goals**: No live market-data integration, DEX/lending adapter, key handling, signing, transaction submission, AI model, or autonomous live trading.

### Build 02 — Normalized Market Data Foundation
- **Spec & ADR**: [docs/BUILD_02.md](docs/BUILD_02.md) | [ADR 0002](docs/decisions/0002-normalized-market-data.md)
- **Deliverables**:
  - `market_data.rs`: Chain-neutral `PoolState` and `MarketDataSnapshot` models with validation for identifiers, assets, non-zero reserves, fee bounds (`< 10000` bps), network consistency, and duplicate pool IDs.
  - `SourceHealth`, `SourceStatus`, and `FreshnessPolicy` checks to treat stale or unhealthy sources as unavailable.
  - `SequenceTracker` for monotonic per-source sequence/cursor validation (rejecting out-of-order snapshots).
  - `ReplayBuffer` for bounded, deterministic in-memory replay workflows.
- **Safety invariants**: Reject zero reserves, invalid fees, duplicate pool IDs, and out-of-order snapshots; preserve source identity, sequence, and observation time for auditability; replay data is never represented as realized trading results.
- **Non-goals**: No RPC client, websocket, indexer, DEX integration, oracle integration, live execution, transaction signing, or AI model.

### Build 03 — Strategy Registry and Opportunity Pipeline
- **Spec**: [docs/BUILD_03.md](docs/BUILD_03.md)
- **Deliverables**:
  - Workspace `Cargo.toml`, `crates/meridian-core/Cargo.toml`, and `model.rs` (`AssetId`, `ExecutionDomain`), wiring `Strategy::evaluate` to `MarketDataSnapshot`.
  - Enhanced `StrategyRegistry` with non-empty `id`/`name`/`version` validation on registration, `unregister`, runtime `set_enabled` / `is_enabled` overrides, and deterministic `enabled_strategies` ordering.
  - `pipeline.rs`: `OpportunityPipeline::evaluate`, `PipelineContext`, `PipelineReport`, `ApprovedOpportunity`, `RejectedCandidate`, `PipelineRejectionReason`, `StrategyEvaluationError`, and `PipelineError`.
- **Safety invariants**: Halts immediately when `kill_switch_active` is `true`; validates snapshot integrity, `SourceHealth`, `FreshnessPolicy`, and optional `SequenceTracker` before running strategies; isolates per-strategy errors; rejects spoofed `strategy_id`s and duplicate candidate IDs; enforces `evaluate_candidate` on every candidate; ranks approved opportunities deterministically by expected net profit descending.
- **Non-goals**: No live DEX adapters, Stellar RPC/Horizon clients, flash-loan or lending integrations, capital reservations, transaction building, or signing.

### Build 04 — Spot-Arbitrage Strategy on Verified Stellar Venues
- **Spec**: [docs/BUILD_04.md](docs/BUILD_04.md)
- **Deliverables**:
  - `spot_arbitrage.rs`: `SpotArbitrageConfig` (with `allowed_network`, `allowed_venues`, `allowed_assets` allowlists and `stellar_testnet_preset`), checked integer `constant_product_amount_out` AMM math, and `SpotArbitrageStrategy` (deterministic discrete ternary search for two-hop cross-venue spreads).
- **Safety invariants**: Rejects/ignores pools outside configured network, venue, and asset allowlists; uses checked integer arithmetic (no floating-point token amounts); skips same-venue pairs by default; proposes candidates only (all execution remains gated by `OpportunityPipeline` and `RiskPolicy`).
- **Non-goals**: No live Stellar RPC/Horizon client, Soroban contract invocation, orderbook/SDEX adapter, capital reservation, or transaction signing/submission.

### Build 05 — Flash-Loan Strategy After Protocol Feasibility Verification
- **Spec**: [docs/BUILD_05.md](docs/BUILD_05.md)
- **Deliverables**:
  - `flash_loan.rs`: `FlashLoanProtocol`, `FlashLoanFeasibilityError`, `flash_loan_fee_ceil`, `FlashLoanConfig`, and `FlashLoanArbitrageStrategy`.
- **Safety invariants**: Rejects protocols unless both `audit_verified` and `atomic_callback_verified` are `true`; enforces per-asset borrow caps and network/asset/venue allowlists; uses conservative ceiling-division for flash-loan fees; proposes candidates only (`OpportunityPipeline` and `RiskPolicy` remain mandatory).
- **Non-goals**: No live flash-loan contract calls, Soroban/EVM callback adapters, transaction building, or signing/submission.

### Build 06 — Liquidation Strategy and Verified Lending Adapter
- **Spec**: [docs/BUILD_06.md](docs/BUILD_06.md)
- **Deliverables**:
  - `lending.rs`: `LendingProtocolDescriptor`, `LendingPosition` (`health_factor_bps`, `is_liquidatable`), `LendingSnapshot`, `LendingAdapter` trait, and `InMemoryLendingAdapter`.
  - `liquidation.rs`: `LiquidationConfig`, `LiquidationStrategy`, and `compute_liquidation_bonus`.
- **Safety invariants**: Requires `audit_verified == true`; rejects stale lending snapshots/positions; caps liquidation size by `close_factor_bps`, `max_repay_value_quote`, and collateral value; proposes candidates only (`OpportunityPipeline` and `RiskPolicy` remain mandatory).
- **Non-goals**: No live Stellar/Soroban lending RPC integration, oracle client, transaction building, or signing/submission.

### Build 07 — Leveraged Strategy with Collateral and Health-Factor Controls
- **Spec**: [docs/BUILD_07.md](docs/BUILD_07.md)
- **Deliverables**:
  - `leverage.rs`: `LeverageConfig`, `LeveragePlan`, `evaluate_leverage_level`, `compute_safe_leverage_plan`, and `LeveragedStrategy`.
- **Safety invariants**: Requires an `audit_verified` lending protocol and allowlisted assets; enforces `min_post_trade_health_factor_bps > 10_000` and `min_stressed_health_factor_bps >= 10_000` under `stress_collateral_drop_bps`; uses ceiling division for borrow costs; proposes candidates only (`OpportunityPipeline` and `RiskPolicy` remain mandatory).
- **Non-goals**: No live borrowing/looping transactions, flash-leverage execution adapters, or autonomous deleveraging bots.

### Build 08 — Signal Strategy, Backtesting, and Paper Trading
- **Spec**: [docs/BUILD_08.md](docs/BUILD_08.md)
- **Deliverables**:
  - `signal.rs`: `SignalStrategyConfig` and `SignalStrategy` (`StrategyKind::SignalTrading`) using bounded integer moving-average crossover signals.
  - `paper_trading.rs`: `PnlKind`, `PaperTrade`, `PaperLedger`, `BacktestConfig`, `BacktestSummary`, and `BacktestRunner`.
- **Safety invariants**: Strictly separates `PnlKind::Paper` from `Realized` PnL; `PaperLedger` rejects `ExecutionMode::Live` reports; `BacktestRunner` enforces `SequenceTracker`, `FreshnessPolicy`, and `RiskPolicy` via `OpportunityPipeline`.
- **Non-goals**: No ML/AI inference runtime, live order execution, capital reservations, or transaction signing/submission.

### Build 09 — Shared Capital Manager, Reservations, and Portfolio Risk
- **Spec**: [docs/BUILD_09.md](docs/BUILD_09.md)
- **Deliverables**:
  - `capital.rs`: `PortfolioRiskPolicy`, `CapitalReservation`, `ReservationStatus`, `CapitalError`, and `CapitalManager` (`reserve`, `release`, `settle`, `expire_stale`).
- **Safety invariants**: Enforces `candidate_id` idempotency, available balance checks, total/per-asset/per-strategy exposure caps, max concurrent reservations, daily drawdown halt, and automatic TTL expiry.
- **Non-goals**: No persistent database storage, on-chain balance synchronization, or transaction submission.

### Build 10 — Stellar Execution Adapters, Simulation, Signing Policy, and Settlement
- **Spec**: [docs/BUILD_10.md](docs/BUILD_10.md)
- **Deliverables**:
  - `execution.rs`: `SigningPolicy`, `ExecutionPolicy`, `ExecutionRequest`, `SimulationResult`, `SignedTransaction`, `SubmissionResult`, `TransactionSigner`, `StellarExecutionAdapter`, and `ExecutionCoordinator`.
- **Safety invariants**: `live_signing_enabled` defaults to `false`; requires simulation, network/contract allowlists, and fee caps; isolates private keys from core structs/logs; enforces `idempotency_key` deduplication and bounded retries; releases reserved capital on non-live or failed runs and settles `PnlKind::Realized` only on live settlement.
- **Non-goals**: No live Stellar RPC/Horizon HTTP client, hardware-wallet/KMS driver, or dashboard UI.

### Build 11 — API and Dashboard for Strategy Settings, Balances, Risk, and Monitoring
- **Spec**: [docs/BUILD_11.md](docs/BUILD_11.md)
- **Deliverables**:
  - `api.rs`: `ControlPlaneState`, `DashboardSnapshot`, `AssetBalanceView`, `PortfolioRiskView`, `ControlPlaneError`, and `render_dashboard_html`.
- **Safety invariants**: Defaults to `ExecutionMode::Paper`; validates risk policy updates; surfaces kill switch and execution mode in both JSON and HTML views; escapes HTML output.
- **Non-goals**: No HTTP server/TLS binding, authentication middleware, or external frontend bundler.

### Build 12 — End-to-End Testing, Security Review, Deployment, and Operational Runbooks
- **Spec & Docs**: [docs/BUILD_12.md](docs/BUILD_12.md) | [Security Review](docs/SECURITY_REVIEW.md) | [Operational Runbooks](docs/RUNBOOK.md)
- **Deliverables**:
  - `crates/meridian-core/tests/e2e_pipeline.rs`: End-to-end integration tests across market data, all strategy modules, `OpportunityPipeline`, `CapitalManager`, `ExecutionCoordinator`, `BacktestRunner`, and `ControlPlaneState` dashboard rendering.
  - `docs/SECURITY_REVIEW.md`: Safety-controls matrix and pre-live security gate checklist.
  - `docs/RUNBOOK.md`: Incident response and staged deployment runbooks (`Replay` → `Paper` → `Simulation` → `Live`).
- **Status**: Core builds 01–12 complete; CLI & Stellar Testnet integration continuing in Builds 13–14.

### Build 13 — Runnable CLI, HTTP Monitoring Dashboard, and Stellar Testnet Adapters
- **Deliverables**:
  - `crates/meridian-cli`: `replay`, `paper`, `simulation`, and `dashboard` commands.
  - `http_server.rs`: `std::net::TcpListener` server exposing `GET /` (HTML dashboard), `GET /api/status` (JSON `DashboardSnapshot`), `POST /api/kill-switch/on|off`, and `GET /health`.
  - `stellar_rpc.rs`: `HorizonMarketDataClient`, `SorobanExecutionAdapter`, and `SorobanLendingAdapter` targeting Stellar Testnet.

### Build 14 — Stellar XDR Transaction Building and Soroban `simulateTransaction`
- **Spec**: [docs/BUILD_14.md](docs/BUILD_14.md)
- **Deliverables**:
  - `xdr.rs`: Pure-Rust Stellar XDR encoder, `decode_strkey` (CRC16-XModem), `encode_base64`, and `build_unsigned_path_payment_xdr`.
  - `stellar_rpc.rs`: `HorizonMarketDataClient::fetch_account_sequence`, `SorobanExecutionAdapter::simulate_transaction_rpc`, and `--account <G...>` CLI support.
- **Safety invariants**: Live signing and submission remain disabled (`ReadOnlySigner`, `allow_live_submit = false`).

### Build 15 — Isolated Ed25519 Signer, `sendTransaction`, and Horizon Balance Sync
- **Spec**: [docs/BUILD_15.md](docs/BUILD_15.md)
- **Deliverables**:
  - `signer.rs`: `EnvSecretSigner` (`ed25519-dalek` + `sha2` network-passphrase transaction hashing), `extract_tx_v1_body`, and `attach_signature_to_envelope`.
  - `stellar_rpc.rs`: `HorizonMarketDataClient::fetch_account_balances`, `SorobanExecutionAdapter::submit_signed` (`sendTransaction`), and `--sync-balances` CLI flag.
- **Safety invariants**: Secret seeds are never logged or serialized; `allow_live_submit` defaults to `false`.

### Build 16 — Stellar Testnet Soak Testing and Explorer Verification
- **Spec**: [docs/BUILD_16.md](docs/BUILD_16.md)
- **Deliverables**:
  - `fund-testnet` CLI subcommand (Friendbot) and `getTransaction` confirmation polling in `SorobanExecutionAdapter`.
  - `live-testnet` CLI subcommand gated by `--testnet`, `--account <G...>`, `--allow-live-testnet`, and `MERIDIAN_STELLAR_SECRET_KEY`, printing `https://stellar.expert/explorer/testnet/tx/<hash>` for settled trades.

### Build 17 — User-Defined Custom Strategies and Advisory AI Layer
- **Spec**: [docs/BUILD_17.md](docs/BUILD_17.md) | [Example JSON](examples/custom_strategies.json)
- **Deliverables**:
  - `custom_strategy.rs`: `CustomStrategySpec`, `CustomStrategyRule` (`spot_spread`, `price_threshold`, `pool_liquidity`), and `CustomStrategy` loaded at runtime via `--strategies <PATH>`.
  - `advisory.rs`: `AdvisoryProvider`, `AdvisorySignal`, `HeuristicAdvisoryProvider`, and `AdvisoryRanker`.
- **Safety invariants**: Custom strategies are validated and gated by `OpportunityPipeline` and `RiskPolicy`; AI/advisory signals only rank already-approved opportunities and can never bypass risk or sign transactions.

### Build 18 — Dedicated Frontend & Expanded Live Control-Plane API
- **Spec**: [docs/BUILD_18.md](docs/BUILD_18.md)
- **Deliverables**:
  - `frontend/`: React + Vite + TypeScript UI with live polling, multi-portfolio switcher & Stellar Horizon wallet sync, live custom-strategy builder, execution history (with Stellar Expert links), advisory AI signals, and risk policy / kill-switch controls.
  - `http_server.rs`: CORS-enabled JSON endpoints (`POST /api/strategies`, `POST /api/portfolios`, `POST /api/portfolios/select`, `POST /api/risk-policy`).

## Getting Started & Running Meridian

`meridian-core` is the deterministic quantitative core library (strategies, market-data validation, risk gating, capital management, execution coordinator, backtester, and control-plane dashboard renderer). It ships with in-memory/fixture adapters and full end-to-end tests; live Stellar Horizon/Soroban RPC clients, KMS/HSM signers, and an HTTP server wrapper plug into the adapter traits (`LendingAdapter`, `StellarExecutionAdapter`, `TransactionSigner`).

### 1. Prerequisites & Toolchain Setup

You need **Rust** (`1.75+` / stable) and a working native linker:

- **Ubuntu / Debian**:
  1. Install build tools and system utilities (`gcc`, `ld`, `pkg-config`, `curl`, `git`):
     ```bash
     sudo apt update
     sudo apt install -y build-essential pkg-config curl git
     ```
  2. Install Rust via `rustup` and load it into your shell:
     ```bash
     curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
     source "$HOME/.cargo/env"
     ```
  3. Ensure `rustfmt` and `clippy` components are installed:
     ```bash
     rustup component add rustfmt clippy
     ```
  4. Verify the toolchain:
     ```bash
     rustc --version
     cargo --version
     ```
- **Windows (Recommended — MSVC)**:
  1. Install **Visual Studio Build Tools** (2019 or later) with the **Desktop development with C++** workload (includes `link.exe` and the Windows SDK).
  2. Ensure the MSVC toolchain is active:
     ```powershell
     rustup default stable-x86_64-pc-windows-msvc
     ```
- **Windows (Alternative — GNU/MinGW)**:
  1. Install MSYS2 / MinGW-w64 (`gcc`, `ld`) and add its `bin` directory to `PATH`.
  2. Switch Rust to the GNU target:
     ```powershell
     rustup toolchain install stable-x86_64-pc-windows-gnu
     rustup default stable-x86_64-pc-windows-gnu
     ```
- **macOS**:
  Install Xcode Command Line Tools (`xcode-select --install`) and Rust via `rustup`.

### 2. Build, Format, Lint, and Run Tests

From the repository root (`cd meridian` on Ubuntu/macOS, or `c:\dripps\meridian` on Windows):

```bash
# 1. Check formatting
cargo fmt --all -- --check

# 2. Build the workspace
cargo build --workspace --locked

# 3. Run Clippy across all crates, unit tests, and integration tests
cargo clippy --workspace --all-targets --locked -- -D warnings

# 4. Run all unit tests and end-to-end integration tests
cargo test --workspace --locked

# 5. Run only the end-to-end pipeline & backtest suite
cargo test --workspace --test e2e_pipeline -- --nocapture
```

### 3. Running `meridian-cli` (Replay, Paper, Simulation, Dashboard & Stellar Testnet)

`meridian-cli` provides runnable loops, an HTTP monitoring dashboard, and Stellar Testnet Horizon (`https://horizon-testnet.stellar.org`) / Soroban RPC (`https://soroban-testnet.stellar.org`) adapters (requires `curl` in `PATH` when `--testnet` is used).

```bash
# 1. Run deterministic historical Replay / Backtest
cargo run -p meridian-cli --locked -- replay --cycles 5

# 2. Run Paper-mode loop with fixture data + HTTP dashboard
cargo run -p meridian-cli --locked -- paper --cycles 5 --interval 2 --serve --bind 127.0.0.1:8080

# 3. Run Paper-mode loop against live Stellar Testnet Horizon pools
cargo run -p meridian-cli --locked -- paper --testnet --cycles 3 --interval 5 --serve

# 4. Run Simulation-mode loop against Stellar Testnet Horizon + Soroban RPC
cargo run -p meridian-cli --locked -- simulation --testnet --cycles 3 --interval 5 --serve --bind 127.0.0.1:8090

# 4b. With a funded Stellar Testnet G... account + custom JSON strategies + balance sync
cargo run -p meridian-cli --locked -- simulation --testnet --account G... --sync-balances --strategies examples/custom_strategies.json --cycles 3 --interval 5 --serve --bind 127.0.0.1:8090

# 5. Fund a Stellar Testnet account via Friendbot & run explicit Testnet Live soak
cargo run -p meridian-cli --locked -- fund-testnet --account G...
export MERIDIAN_STELLAR_SECRET_KEY="S..."
cargo run -p meridian-cli --locked -- live-testnet --testnet --account G... --sync-balances --allow-live-testnet --cycles 3 --interval 5 --serve --bind 127.0.0.1:8090

# 6. Serve only the monitoring dashboard & JSON status API
cargo run -p meridian-cli --locked -- dashboard --bind 127.0.0.1:8090
```

**HTTP Endpoints** (when `--serve` or `dashboard` is active):
- `GET /` — Built-in live auto-refreshing HTML monitoring & control dashboard
- `GET /api/status` (or `/api/dashboard`) — Full JSON `DashboardSnapshot`
- `POST /api/strategies` — Create and activate a custom JSON strategy live
- `POST /api/strategies/<id>/enable` | `/disable` — Toggle a strategy at runtime
- `POST /api/portfolios` — Add a portfolio (syncs Horizon balances if `account_id` is set)
- `POST /api/portfolios/select` — Switch active portfolio
- `POST /api/risk-policy` — Update `RiskPolicy` limits live
- `POST /api/kill-switch/on` | `/off` — Arm or disarm emergency kill switch
- `GET /health` — Health check (`{"status":"ok"}`)

### Running the Dedicated React Frontend (`frontend/`)

1. Start the Rust backend API (use `--cycles 0` for continuous live polling):
   ```bash
   cargo run -p meridian-cli --locked -- simulation --testnet --account YOUR_G_KEY --sync-balances --strategies examples/custom_strategies.json --cycles 0 --interval 5 --serve --bind 127.0.0.1:8090
   ```
2. In a second terminal, install dependencies and start the Vite dev server (proxies `/api` to `127.0.0.1:8090`):
   ```bash
   cd frontend
   npm install
   npm run dev
   ```
3. Open **`http://127.0.0.1:5173/`** in your browser.

### 4. Staged Execution Workflow

Follow the staged progression in [docs/RUNBOOK.md](docs/RUNBOOK.md) before enabling any live funds:

1. **Replay / Backtest (`ExecutionMode::Replay`)**:
   - Feed historical `MarketDataSnapshot`s into a `ReplayBuffer` and run `BacktestRunner::run(&registry, replay.iter(), &risk_policy, config)`.
   - Inspect `BacktestSummary` (`total_paper_pnl`, `max_drawdown`, `PnlKind::Paper`).
2. **Paper Trading (`ExecutionMode::Paper`)**:
   - Register strategies in `StrategyRegistry` and evaluate live/testnet snapshots through `OpportunityPipeline::evaluate(...)`.
   - Record `PipelineReport`s into `ControlPlaneState` (`PaperLedger`) without submitting transactions.
3. **Simulation (`ExecutionMode::Simulation`)**:
   - Reserve capital with `CapitalManager::reserve(...)`, then call `ExecutionCoordinator::execute(...)` with a `StellarExecutionAdapter` implementing `simulate(...)`.
   - `ExecutionCoordinator` enforces simulation, fee caps, and allowlists, then releases the reservation without signing or submitting.
4. **Monitoring Dashboard**:
   - Build a `DashboardSnapshot` via `ControlPlaneState::dashboard_snapshot(...)` and render HTML via `render_dashboard_html(&snapshot)`.
5. **Live Execution (`ExecutionMode::Live`)**:
   - Complete every item in [docs/SECURITY_REVIEW.md](docs/SECURITY_REVIEW.md).
   - Provide a live `StellarExecutionAdapter` and isolated `TransactionSigner` (KMS/HSM), then explicitly enable `RiskPolicy::live_enabled = true` and `SigningPolicy::live_signing_enabled = true`.
   - Keep `ControlPlaneState::set_kill_switch(true)` ready to halt both `OpportunityPipeline` and `ExecutionCoordinator` immediately.

See [crates/meridian-core/tests/e2e_pipeline.rs](crates/meridian-core/tests/e2e_pipeline.rs) for a complete working reference of steps 1–4 wired together.
