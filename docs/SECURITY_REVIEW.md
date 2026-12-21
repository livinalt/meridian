# Meridian — Security Review

This document maps Meridian's core safety requirements from
[PRODUCT_AND_IMPLEMENTATION_PLAN.md](PRODUCT_AND_IMPLEMENTATION_PLAN.md) to their
implemented controls in `crates/meridian-core`.

## Safety Controls Matrix

| Requirement | Implementation | Module |
|---|---|---|
| Per-trade & daily loss limits | `RiskPolicy::max_trade_notional`, `RiskPolicy::max_daily_loss`, `PortfolioRiskPolicy::max_daily_drawdown` | `risk.rs`, `capital.rs` |
| Maximum position & total exposure limits | `max_total_exposure`, `max_asset_exposure`, `max_strategy_exposure`, `max_concurrent_reservations` | `capital.rs` |
| Slippage & minimum net profit thresholds | `constant_product_amount_out` (integer floor), `RiskPolicy::min_expected_net_profit`, `ExecutionPolicy::min_simulated_net_profit` | `spot_arbitrage.rs`, `risk.rs`, `execution.rs` |
| Stale or incomplete market-data rejection | `MarketDataSnapshot::validate`, `SourceHealth::is_usable`, `FreshnessPolicy::accepts`, `SequenceTracker::accept` | `market_data.rs`, `pipeline.rs` |
| Token, venue, network & contract allowlists | `allowed_network`, `allowed_venues`, `allowed_assets`, `SigningPolicy::allowed_networks`, `SigningPolicy::allowed_contracts` | `spot_arbitrage.rs`, `flash_loan.rs`, `execution.rs` |
| Transaction simulation & bounded retries | `ExecutionPolicy::signing.require_simulation`, `StellarExecutionAdapter::simulate`, `SigningPolicy::max_retries` | `execution.rs` |
| Idempotency / duplicate submission protection | `CapitalManager::candidate_index`, `ExecutionCoordinator::submitted_keys` | `capital.rs`, `execution.rs` |
| Secure signing isolation | `TransactionSigner` trait; `SignedTransaction` & `ExecutionRecord` never store private keys | `execution.rs` |
| Circuit breakers, kill switch & audit records | `PipelineContext::kill_switch_active`, `ExecutionRequest::kill_switch_active`, `PipelineReport`, `ControlPlaneState` | `pipeline.rs`, `execution.rs`, `api.rs` |
| PnL separation | `PnlKind::{Estimated, Paper, Simulated, Realized}`; `PaperLedger` rejects `ExecutionMode::Live` | `paper_trading.rs`, `execution.rs` |

## Pre-Live Security Gate

Before enabling `RiskPolicy::live_enabled = true` or `SigningPolicy::live_signing_enabled = true`:
1. Verify all Stellar protocol/contract addresses and asset issuers in allowlists.
2. Confirm `TransactionSigner` is backed by an isolated KMS/HSM or hardware signer with no keys in env files, logs, or source control.
3. Run `ExecutionMode::Replay` and `ExecutionMode::Simulation` on Stellar testnet until telemetry and error rates are verified.
4. Confirm `max_trade_notional`, `max_daily_drawdown`, `max_fee_stroops`, and `reservation_ttl_secs` are set to conservative initial limits.
5. Verify kill-switch toggle (`ControlPlaneState::set_kill_switch(true)`) halts both `OpportunityPipeline` and `ExecutionCoordinator`.
