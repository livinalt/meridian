# Meridian — Operational Runbooks

## 1. Emergency Kill Switch Activation
- **Trigger**: Unexpected losses, anomalous market behavior, adapter errors, or suspected key/contract compromise.
- **Action**:
  1. Set `kill_switch_active = true` via `ControlPlaneState::set_kill_switch(true)`.
  2. Confirm `DashboardSnapshot::kill_switch_active == true` and HTML dashboard displays `ACTIVE (HALTED)`.
  3. Set `RiskPolicy::live_enabled = false` and `SigningPolicy::live_signing_enabled = false`.
  4. Verify active `CapitalReservation`s expire or are released cleanly via `CapitalManager::expire_stale`.

## 2. Stale or Unhealthy Market-Data Source
- **Symptom**: `PipelineError::UnhealthySource` or `PipelineError::StaleSnapshot`.
- **Action**:
  1. Inspect `DashboardSnapshot::sources` for `SourceStatus::Degraded` or `Unavailable`.
  2. Do not relax `FreshnessPolicy::max_snapshot_age_secs` to force execution on stale data.
  3. Restore/fail over the upstream Horizon/Soroban RPC feed and verify monotonic `SequenceTracker` progression.

## 3. Daily Loss Limit Circuit Breaker
- **Symptom**: `RiskRejection::DailyLossLimitReached` or `CapitalError::DailyLossLimitReached`.
- **Action**:
  1. Halt live execution (`live_enabled = false`).
  2. Audit `ControlPlaneState::recent_executions` and `recent_reports` to identify root cause.
  3. Require explicit operator review before resetting daily PnL counters for the next session.

## 4. Stuck or Expired Capital Reservations
- **Symptom**: `CapitalError::MaxConcurrentReservationsReached` or `TotalExposureExceeded`.
- **Action**:
  1. Run `CapitalManager::expire_stale(now_unix)` to reclaim TTL-expired reservations.
  2. Inspect pending `ExecutionRecord`s for any unconfirmed `tx_hash` before manually releasing a reservation.

## 5. Deployment Progression
1. **Replay**: Validate strategies against recorded snapshots via `BacktestRunner`.
2. **Paper**: Run `ExecutionMode::Paper` on live/testnet feeds with `PaperLedger`.
3. **Simulation**: Run `ExecutionMode::Simulation` against Stellar testnet RPC simulation.
4. **Live**: Enable only after completing [SECURITY_REVIEW.md](SECURITY_REVIEW.md).
