# Build 02 — Normalized Market Data Foundation

## Goal
Provide a chain-neutral, validated market-data contract for later strategy evaluation.

## Deliverables
- `market_data.rs`: normalized pool and snapshot structures.
- Snapshot validation for identifiers, assets, reserves and fee bounds.
- Source-health and freshness evaluation.
- Monotonic sequence/cursor tracker.
- Deterministic in-memory replay buffer and tests.

## Safety invariants
- Never silently accept zero reserves, invalid fees or duplicate pool IDs.
- Reject out-of-order snapshots from a source.
- Treat unhealthy or stale data as unavailable for execution decisions.
- Preserve source identity, sequence and observation time for auditability.
- Replay data is not live data and must not be represented as realized trading results.

## Non-goals
No RPC client, websocket, indexer, DEX integration, oracle integration, live execution,
transaction signing or AI model. These require verified network/protocol adapters later.

## Acceptance
Run formatting, all workspace tests and Clippy. Test stale data, unhealthy source,
invalid pool state, duplicate IDs, out-of-order sequence and replay ordering.
