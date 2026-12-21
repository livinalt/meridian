# Build 04 — Spot-Arbitrage Strategy on Verified Stellar Venues

## Goal
Implement a deterministic two-leg constant-product spot-arbitrage strategy that
evaluates cross-venue spreads on allowlisted Stellar networks, venues, and assets.

## Deliverables
- `spot_arbitrage.rs`:
  - `SpotArbitrageConfig` with explicit `allowed_network`, `allowed_venues`, and
    `allowed_assets` allowlists, trade-size bounds, and `stellar_testnet_preset`.
  - `constant_product_amount_out`: checked integer `u128` AMM swap math with floor
    division.
  - `SpotArbitrageStrategy`: `Strategy` implementation using discrete ternary search
    over `[min_trade_amount, max_trade_amount]` to find profitable two-hop opportunities.
- Unit tests covering config validation, allowlist enforcement, balanced-pool rejection,
  and end-to-end `OpportunityPipeline` integration.

## Safety invariants
- Pools outside `allowed_network`, `allowed_venues`, or `allowed_assets` are ignored.
- All token amounts and swap calculations use checked integer arithmetic (no floats).
- Same-venue pairs are skipped by default (`allow_same_venue = false`).
- Strategy proposes `OpportunityCandidate`s only; every candidate still passes
  `OpportunityPipeline` and `RiskPolicy` gates.

## Non-goals
No live Stellar RPC/Horizon client, Soroban contract invocation, orderbook/SDEX adapter,
capital reservation, or transaction signing/submission.

## Acceptance
Run formatting, all workspace tests, and Clippy. Verify allowlist filtering, integer
AMM math, balanced-pool handling, and pipeline integration.
