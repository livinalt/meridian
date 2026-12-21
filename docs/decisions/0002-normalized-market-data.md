# ADR 0002: Normalized Market Data and Source Freshness

- Status: Proposed
- Date: 2026-12-21

## Decision
Market sources translate network-specific data into a chain-neutral snapshot contract.
Each snapshot carries source identity, a monotonically increasing source sequence,
observation time, network/domain labels and normalized pool states.

The core validates structural integrity and freshness. Strategy modules consume only
validated snapshots. Network adapters remain responsible for validating protocol
addresses, token identity/decimals, ledger consistency and source authenticity.

## Consequences
- Strategies can be tested with deterministic fixtures and replay data.
- Stale, unhealthy and out-of-order data can be rejected centrally.
- Live source adapters remain a separate, security-sensitive implementation task.
