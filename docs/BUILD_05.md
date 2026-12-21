# Build 05 — Flash-Loan Strategy After Protocol Feasibility Verification

## Goal
Implement a deterministic two-leg flash-loan arbitrage strategy that is strictly gated
by explicit protocol feasibility, audit verification, atomic callback verification, and
per-asset borrow caps.

## Deliverables
- `flash_loan.rs`:
  - `FlashLoanProtocol` and `FlashLoanFeasibilityError`: verifies `audit_verified`,
    `atomic_callback_verified`, network match, asset support, and per-asset borrow caps.
  - `flash_loan_fee_ceil`: conservative ceiling-division fee calculation in integer base
    units.
  - `FlashLoanConfig` and `FlashLoanArbitrageStrategy`: `Strategy` implementation that
    rejects unverified protocols at construction and optimizes borrow size over
    `[min_borrow_amount, min(max_borrow_amount, protocol_cap)]`.
- Unit tests covering unverified protocol rejection, ceiling fee math, borrow-cap
  enforcement, high-fee spread rejection, and `OpportunityPipeline` integration.

## Safety invariants
- Flash-loan strategies cannot be constructed or evaluated unless both `audit_verified`
  and `atomic_callback_verified` are `true`.
- Borrow amounts are clamped to the verified protocol's per-asset cap.
- Flash-loan fees use ceiling division so repayment is never underestimated.
- Pools outside `allowed_venues`, `allowed_assets`, or protocol `network` are ignored.
- Strategy proposes `OpportunityCandidate`s only; all execution remains gated by
  `OpportunityPipeline` and `RiskPolicy`.

## Non-goals
No live flash-loan contract calls, Soroban/EVM callback adapters, transaction building,
or signing/submission.

## Acceptance
Run formatting, all workspace tests, and Clippy. Verify unverified protocol rejection,
protocol cap/fee math, spread filtering, and pipeline integration.
