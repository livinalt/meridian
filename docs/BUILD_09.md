# Build 09 — Shared Capital Manager, Reservations, and Portfolio Risk

## Goal
Provide a shared capital manager that tracks available balances, enforces idempotent
capital reservations with TTL expiry, and applies portfolio-wide exposure and daily
drawdown limits across all strategies.

## Deliverables
- `capital.rs`:
  - `PortfolioRiskPolicy` (total exposure, per-asset exposure, per-strategy exposure,
    max concurrent reservations, max daily drawdown, reservation TTL).
  - `CapitalReservation`, `ReservationStatus`, `CapitalError`, and `CapitalManager`
    (`reserve`, `release`, `settle`, `expire_stale`).
- Unit tests covering reserve/settle/release lifecycles, candidate idempotency,
  exposure/drawdown caps, and TTL expiry.

## Safety invariants
- Duplicate reservations for the same `candidate_id` are rejected.
- Reservations cannot exceed available balance, total portfolio exposure, per-asset
  exposure, per-strategy exposure, or `max_concurrent_reservations`.
- New reservations halt when `realized_daily_pnl <= -max_daily_drawdown`.
- Stale active reservations expire automatically and return capital to available balances.

## Non-goals
No persistent database storage, on-chain balance synchronization, or transaction
submission.

## Acceptance
Run formatting, all workspace tests, and Clippy. Verify idempotency, exposure limits,
drawdown halt, and TTL expiry.
