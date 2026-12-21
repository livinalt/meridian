# Build 10 — Stellar Execution Adapters, Simulation, Signing Policy, and Settlement

## Goal
Provide the Stellar execution adapter boundary, transaction simulation gate, isolated
signing policy, bounded retry logic, idempotency protection, and capital settlement.

## Deliverables
- `execution.rs`:
  - `SigningPolicy` (`live_signing_enabled = false` by default, network & contract
    allowlists, `max_fee_stroops`, `max_retries`, `require_simulation = true`).
  - `ExecutionPolicy`, `ExecutionRequest`, `SimulationResult`, `SignedTransaction`,
    `SubmissionResult`, `ExecutionRecord`, and `ExecutionStatus`.
  - `TransactionSigner` and `StellarExecutionAdapter` traits.
  - `ExecutionCoordinator::execute` coordinating kill-switch checks, idempotency,
    allowlists, simulation, isolated signing, bounded retries, and `CapitalManager`
    settlement or release.
- Unit tests covering disabled live signing, simulation-only execution, bounded
  retries, realized settlement, and duplicate submission rejection.

## Safety invariants
- `SigningPolicy::default()` keeps `live_signing_enabled = false` and
  `require_simulation = true`.
- Private keys never appear in `SignedTransaction`, `ExecutionRecord`, or logs.
- Only allowlisted networks and contracts are permitted.
- Duplicate `idempotency_key` submissions are rejected.
- Failed, killed, or simulation-only executions release reserved capital cleanly;
  only `ExecutionMode::Live` submissions settle `PnlKind::Realized`.

## Non-goals
No live Stellar RPC/Horizon HTTP client, hardware-wallet/KMS driver, or dashboard UI.

## Acceptance
Run formatting, all workspace tests, and Clippy. Verify live-signing gate, simulation
gate, bounded retries, idempotency, and capital settlement/release.
