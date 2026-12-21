# Build 06 — Liquidation Strategy and Verified Lending Adapter

## Goal
Define a verified lending adapter contract and implement a deterministic liquidation
strategy that evaluates undercollateralized positions using integer health-factor math.

## Deliverables
- `lending.rs`:
  - `LendingProtocolDescriptor`, `LendingPosition`, `LendingSnapshot`, `LendingError`,
    and `LendingAdapter` trait.
  - Integer `health_factor_bps()` calculation (`10_000 == 1.00`) and `is_liquidatable()`.
  - `InMemoryLendingAdapter` for deterministic testing, replay, and paper workflows.
- `liquidation.rs`:
  - `LiquidationConfig`, `LiquidationStrategy`, and `compute_liquidation_bonus`.
- Unit tests covering unverified protocol rejection, health-factor liquidation
  thresholding, close-factor & collateral-backed caps, and `OpportunityPipeline`
  integration.

## Safety invariants
- Lending adapters and protocols must pass `audit_verified == true`.
- Stale lending snapshots or positions older than `max_position_age_secs` are rejected.
- Repay amounts are capped by `close_factor_bps`, `max_repay_value_quote`, and
  available collateral value.
- Strategy proposes `OpportunityCandidate`s only; all execution remains gated by
  `OpportunityPipeline` and `RiskPolicy`.

## Non-goals
No live Stellar/Soroban lending RPC integration, oracle client, transaction building,
or signing/submission.

## Acceptance
Run formatting, all workspace tests, and Clippy. Verify unverified protocol rejection,
health-factor evaluation, close-factor capping, and pipeline integration.
