<p align="center">
  <img src="docs/assets/meridian-logo.png" alt="Meridian Logo" width="320" />
</p>

# Meridian

**Find better DeFi opportunities. Understand the risk. Execute with confidence.**

Meridian is an intelligent, Stellar-native DeFi trading assistant that scans supported markets, identifies potential trading opportunities, calculates fees and risks, and lets users simulate or execute approved trades with transparent risk controls.

- **Explainable Opportunity Engine**: Every opportunity shows expected net profit, estimated costs, and why it passed shared risk checks—with inline AI-assisted anomaly and confidence insights.
- **User-Controlled Safety**: Choose simple presets (**Conservative**, **Balanced**, **Aggressive**), enforce daily loss and max-trade limits, and halt all activity anytime with the **Emergency Stop**.
- **Stellar-Native & Self-Custodial**: Connects directly to Varial (Freighter), xBull, Albedo, Rabet, or Testnet `G...` accounts, backed by a deployed Soroban Vault contract (`meridian-vault`) and **Horizon Direct** mode for browser-only use.

> [!NOTE]
> Meridian is not a guaranteed-yield product. Returns are uncertain, strategies can lose money, and small balances may be uneconomic after fees, spreads, slippage, and failed transactions. Live mode is disabled by default.

## Important Links

| Resource | Link |
| :--- | :--- |
| **Live Web App (Vercel)** | https://meridian-beta-wheat.vercel.app/ |
| **GitHub Repository** | https://github.com/livinalt/meridian |
| **Soroban Vault Contract (`meridian-vault`)** | [`CAJRP2U5MIEAAKF4V64O5LPODAPGFJQYVZKXRL43Q533QLNTEQ65DNND`](https://lab.stellar.org/r/testnet/contract/CAJRP2U5MIEAAKF4V64O5LPODAPGFJQYVZKXRL43Q533QLNTEQ65DNND) |
| **WASM Upload TX** | [`c956075bd83c21b360758d1241022373386ad24bfc0b6f5cd9717ea4ca38abb1`](https://stellar.expert/explorer/testnet/tx/c956075bd83c21b360758d1241022373386ad24bfc0b6f5cd9717ea4ca38abb1) |
| **Contract Deploy TX** | [`ffee4653221480996e436d80e9d2ce337ba333b40179ff2d042fa7ca5c29643c`](https://stellar.expert/explorer/testnet/tx/ffee4653221480996e436d80e9d2ce337ba333b40179ff2d042fa7ca5c29643c) |
| **Contract Initialize TX** | [`a3e8c856d55e5567a63d2b40a240fba86dcdf8bd077dacae12af154b22bff3b1`](https://stellar.expert/explorer/testnet/tx/a3e8c856d55e5567a63d2b40a240fba86dcdf8bd077dacae12af154b22bff3b1) |
| **User Journey & UX** | [docs/USER_STORIES.md](docs/USER_STORIES.md) |
| **Product & Implementation Plan** | [docs/PRODUCT_AND_IMPLEMENTATION_PLAN.md](docs/PRODUCT_AND_IMPLEMENTATION_PLAN.md) |
| **Security Review & Runbooks** | [docs/SECURITY_REVIEW.md](docs/SECURITY_REVIEW.md) · [docs/RUNBOOK.md](docs/RUNBOOK.md) |

## Who Meridian Is For

Meridian is built for **Stellar DeFi users and active traders** who want to monitor SDEX/AMM markets, test custom rules (plain-form or JSON), understand fees and risk before committing capital, and execute or halt trades from one transparent interface—without blindly trusting opaque bots.

## How Meridian Works

1. **Connect Self-Custodially**: Sign in with **Varial (Freighter)**, xBull, Albedo, Rabet, or a Stellar Testnet `G...` key (with one-click Friendbot funding) and link to the deployed **`meridian-vault`** Soroban contract.
2. **Stream & Validate Stellar Markets**: Meridian polls Horizon Testnet ledgers and SDEX liquidity pools, checking data freshness (`max_data_age_secs`), source health, and monotonic ledger sequences before any strategy runs.
3. **Evaluate Strategies & AI Risk Insights**: Built-in quantitative strategies (`SpotArbitrage`, `SignalTrading`) and user-defined custom strategies propose `OpportunityCandidate`s. An advisory-only AI layer scores and flags anomalies—never holding keys or bypassing risk.
4. **Enforce Risk & Capital Guardrails**: Every trade passes shared `RiskPolicy` checks, **Exposure Guardrail** (`CapitalManager` max concurrent & total exposure reservations), **Daily Loss Limit**, and the **Emergency Stop** kill switch.
5. **Simulate or Settle On-Chain**: Transactions are simulated first; in `Live` mode they are signed via Varial in the browser or isolated `EnvSecretSigner` (`MERIDIAN_STELLAR_SECRET_KEY`) on the backend and verified on Stellar Expert.

## Architecture & Workspace

- [crates/meridian-core](crates/meridian-core) — Deterministic quantitative engine: strategy traits, spot-arbitrage/signal/flash-loan/liquidation/leverage modules, market-data freshness & sequence validation, shared `RiskPolicy`, `CapitalManager`, `ExecutionCoordinator`, `PaperLedger`, `FeeSchedule`, and `ControlPlaneState`.
- [crates/meridian-cli](crates/meridian-cli) — Runnable CLI & HTTP API server (`replay`, `paper`, `simulation`, `live-testnet`, `fund-testnet`, `dashboard`) with Horizon & Soroban RPC adapters, pure-Rust XDR builder, and isolated Ed25519 signing.
- [contracts/meridian-vault](contracts/meridian-vault) — Self-custodial Soroban smart contract (`deposit`, `withdraw`, `set_risk_cap`, `record_trade`) deployed on Stellar Testnet.
- [frontend](frontend) — React + Vite + TypeScript dashboard supporting both full-stack backend mode and **Horizon Direct** browser mode.
- [docs](docs) — Architecture Decision Records (`docs/decisions`), build specs (`docs/BUILD_01.md`–`docs/BUILD_18.md`), security review, and runbooks.

## How to Run

### Option A — Live Hosted App (No Setup)

Open **https://meridian-beta-wheat.vercel.app/**. When no hosted Rust backend is configured, Meridian automatically runs in **Horizon Direct** mode, connecting straight to `https://horizon-testnet.stellar.org` and `https://friendbot.stellar.org`.

### Option B — Full Stack (Rust Backend + Stellar Testnet + Web UI)

1. Start the Rust CLI & HTTP control-plane server:
   ```bash
   cargo run -p meridian-cli --locked -- simulation --testnet --account GABPSEEQMX6GWD75SGPDQR2W4NLNCCSWSBODDIR2JOWH4CGC6FGPBSO6 --sync-balances --strategies examples/custom_strategies.json --cycles 0 --interval 5 --serve --bind 127.0.0.1:8090
   ```
2. In a second terminal, start the React frontend (`http://127.0.0.1:5173`):
   ```bash
   cd frontend && npm install && npm run dev
   ```
   *(Or open the built-in HTML status dashboard at `http://127.0.0.1:8090/`.)*

### Option C — Build, Lint & Test the Rust Workspace

```bash
cargo fmt --all -- --check
cargo build --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

### Environment Variables (No Secrets Committed)

| Variable | Required For | Description |
| :--- | :--- | :--- |
| `MERIDIAN_STELLAR_SECRET_KEY` | Live Testnet submission (`live-testnet` / UI **Submit Live**) | 56-character Stellar `S...` secret seed exported in your shell |
| `VITE_API_BASE` | Hosted frontend -> hosted Rust backend | Optional API URL; defaults to relative `/api` with **Horizon Direct** fallback |
| `VITE_MERIDIAN_VAULT_CONTRACT_ID` | Soroban Vault contract override | Public `C...` contract ID (defaults to `CAJRP2U5MIEAAKF4V64O5LPODAPGFJQYVZKXRL43Q533QLNTEQ65DNND`) |

See [frontend/.env.example](frontend/.env.example) for a template.

## Honest Scope

- **Live on Stellar Testnet**: Deployed `meridian-vault` Soroban contract, Horizon ledger & SDEX liquidity-pool streaming, account balance sync (`--sync-balances`), Friendbot funding (`fund-testnet`), pure-Rust XDR building, isolated Ed25519 signing (`EnvSecretSigner`), Horizon `POST /transactions` & Soroban RPC `simulateTransaction` / `sendTransaction`, and Stellar wallet connections (Varial/Freighter, xBull, Albedo, Rabet, or `G...` key).
- **Simulated / Planned**: `replay` and `paper` modes, browser-side trade simulation in **Horizon Direct** mode, external alert webhooks (Telegram/WhatsApp/Email require webhook tokens), and the planned Pro Tier 24/7 cloud automation (see [docs/PRODUCT_AND_IMPLEMENTATION_PLAN.md](docs/PRODUCT_AND_IMPLEMENTATION_PLAN.md)).
