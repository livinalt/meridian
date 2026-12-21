# Build 07 — Leveraged Strategy with Collateral and Health-Factor Controls

## Goal
Implement a deterministic leveraged carry strategy that enforces leverage caps,
post-trade health-factor minimums, and adverse collateral price-shock stress tests.

## Deliverables
- `leverage.rs`:
  - `LeverageConfig` with `max_leverage_bps`, `min_post_trade_health_factor_bps`
    (`> 10_000`), `stress_collateral_drop_bps`, and `min_stressed_health_factor_bps`
    (`>= 10_000`).
  - `evaluate_leverage_level` and `compute_safe_leverage_plan` using integer `u128`
    health-factor and ceiling borrow-cost math.
  - `LeveragedStrategy` implementing `Strategy` for `StrategyKind::LeveragedOpportunity`.
- Unit tests covering unsafe health-factor config rejection, leverage capping under
  stress testing, negative-carry rejection, and `OpportunityPipeline` integration.

## Safety invariants
- Requires an `audit_verified` `LendingProtocolDescriptor` and allowlisted collateral
  and debt assets.
- Post-trade health factor must remain strictly above `1.00` (`> 10_000` bps).
- Stressed health factor after `stress_collateral_drop_bps` must remain `>= 1.00`
  (`min_stressed_health_factor_bps >= 10_000`).
- Borrow cost uses ceiling division so net carry is never overestimated.
- Strategy proposes `OpportunityCandidate`s only; all execution remains gated by
  `OpportunityPipeline` and `RiskPolicy`.

## Non-goals
No live borrowing/looping transactions, flash-leverage execution adapters, or
autonomous deleveraging bots.

## Acceptance
Run formatting, all workspace tests, and Clippy. Verify health-factor config bounds,
stress-test leverage capping, carry filtering, and pipeline integration.
