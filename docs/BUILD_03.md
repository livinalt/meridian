# Build 03 — Strategy Registry and Opportunity Pipeline

## Goal
Connect validated market-data snapshots to registered strategies and shared risk policy
through a deterministic, auditable opportunity pipeline.

## Deliverables
- `Cargo.toml` and `crates/omnigne-core/Cargo.toml`: workspace and core crate configuration.
- `model.rs`: chain-neutral `AssetId` and `ExecutionDomain` types.
- `strategy.rs`: validated `StrategyRegistry` registration, deterministic ordering, and
  runtime enable/disable overrides.
- `pipeline.rs`: `OpportunityPipeline`, `PipelineContext`, `PipelineReport`, and
  rejection/error audit records.
- Unit tests for registry lifecycle, pipeline gating, risk filtering, error isolation,
  and deterministic replay.

## Safety invariants
- Halts immediately when `kill_switch_active` is true.
- Rejects invalid, stale, unhealthy, or out-of-order market-data snapshots before
  evaluating any strategy.
- Rejects candidates with spoofed `strategy_id` or duplicate candidate IDs.
- Enforces `evaluate_candidate` from `risk.rs` on every candidate; strategies never
  bypass risk policy or execute transactions.
- Ranks approved opportunities deterministically by expected net profit descending.

## Non-goals
No live DEX adapters, Stellar RPC/Horizon clients, flash-loan or lending integrations,
capital reservations, transaction building, or signing.

## Acceptance
Run formatting, all workspace tests, and Clippy. Verify kill-switch halt, market-data
gating, strategy error isolation, candidate deduplication, risk rejections, and replay.
