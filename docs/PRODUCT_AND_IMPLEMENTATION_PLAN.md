# Meridian — Product and Implementation Plan

## Product

Meridian is a modular, quantitative DeFi opportunity-analysis and execution system.
It is designed to monitor supported markets, evaluate opportunities using deterministic
models, apply portfolio and transaction risk controls, and—only after explicit
configuration and security gates—execute approved strategies automatically.

It is not a guaranteed-yield product. Returns are uncertain; strategies can lose money.
Small balances may be uneconomic after fees, spreads, slippage and failed transactions.

## Quantitative and AI approach

The quantitative engine is the decision foundation: deterministic pricing and quote
calculations, spread and net-profit calculations, statistical signals and backtesting,
capital allocation, exposure limits and risk-adjusted strategy evaluation.

An optional AI intelligence module may later rank opportunities, detect anomalies and
generate research signals. AI output is advisory input only. It must never sign or submit
transactions, override risk policy, or directly control user funds.

## Strategy modules

Each strategy is independently configurable:
1. Spot arbitrage.
2. Flash-loan arbitrage (only where a verified supported protocol exists).
3. Leveraged opportunities.
4. Liquidation opportunities.
5. Signal-based trading.

Strategies share common market-data, risk, capital, accounting and execution services.
They do not own signing keys or bypass the shared risk engine.

## Execution modes

- Replay: process historical or recorded market data.
- Paper: record hypothetical trades without submitting transactions.
- Simulation: simulate proposed transactions against supported network state.
- Live: submit real transactions only after explicit user enablement, verified adapters,
  policy checks, configured limits, monitoring and a security review.

Live mode must be off by default. A kill switch must stop new execution requests.

## Core safety requirements

- Per-trade and daily loss limits.
- Maximum position and total exposure limits.
- Slippage and minimum-net-profit thresholds.
- Stale or incomplete market-data rejection.
- Token, venue, network and contract allowlists.
- Transaction simulation and bounded retries.
- Idempotency / duplicate-submission protection.
- Secure signing isolation; never store private keys in logs or source control.
- Circuit breakers, emergency stop and auditable decision records.
- Clear separation of estimated, paper, simulated and realized PnL.

## Monetization & Fee Model

1. **Option 1 — Performance & Execution Fee (Integrated in `FeeSchedule`)**:
   - `FeeSchedule` in `meridian-core` (`risk.rs` / `api.rs`) defines an execution fee (`5 bps` / `0.05%` on trade notional) and a performance fee (`500 bps` / `5%` on positive realized net profit), with an optional Stellar treasury account for on-chain fee settlement.
   - Free on Testnet; fees are transparent and surfaced alongside `estimated_costs` before execution.
2. **Option 2 — Pro Tier for 24/7 Hosted Automation (Planned)**:
   - **Free Tier**: Self-hosted CLI, simulation, strategy presets, and manual/Horizon Direct execution.
   - **Pro Tier (USDC / XLM or Stellar x402 micropayments)**: Hosted 24/7 cloud monitoring workers, multi-channel alerts (Telegram, WhatsApp, Email), and extended AI anomaly/market-regime insights.

## Implementation sequence

1. [x] Quantitative strategy contracts and risk-policy foundation.
2. [x] Market-data normalization, freshness and source-health checks.
3. [x] Strategy registry and opportunity pipeline.
4. [x] Spot-arbitrage strategy on verified Stellar venues.
5. [x] Flash-loan strategy after protocol feasibility verification.
6. [x] Liquidation strategy and verified lending adapter.
7. [x] Leveraged strategy with collateral and health-factor controls.
8. [x] Signal strategy, backtesting and paper trading.
9. [x] Shared capital manager, reservations and portfolio risk.
10. [x] Stellar execution adapters, simulation, signing policy and settlement.
11. [x] API and dashboard for strategy settings, balances, risk and monitoring.
12. [x] End-to-end testing, security review, deployment and operational runbooks.
13. [x] Runnable CLI (`meridian-cli`), HTTP monitoring dashboard, and Stellar Testnet Horizon/Soroban RPC read & health adapters.
14. [x] Stellar XDR transaction building (SDEX / Soroban) and real Soroban `simulateTransaction` integration.
15. [x] Isolated Ed25519 / KMS `TransactionSigner`, `sendTransaction` submission, and Horizon on-chain balance synchronization.
16. [x] Stellar Testnet soak testing (funded Friendbot account, end-to-end Testnet `Live` settlement, and explorer verification).
17. [x] User-defined declarative custom strategies (`--strategies <PATH.json>`) and advisory-only AI ranking/anomaly layer.
18. [x] Interactive web frontend & expanded control-plane API (visual custom-strategy builder, advisory AI insights, live charts, and risk/kill-switch controls).
19. [ ] Pre-Mainnet security gate signoff, optional atomic Soroban router/flash-loan fee-splitter contract (Option 1), and Mainnet deployment.
20. [ ] Pro Tier 24/7 hosted automation, x402/USDC subscription billing, and cloud alert workers (Option 2).

EVM and cross-chain support follow after the Stellar-first path is proven.
