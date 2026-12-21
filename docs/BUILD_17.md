# Build 17 — User-Defined Custom Strategies and Advisory AI Layer

## Goal
Allow end-users to describe and load custom strategies declaratively via JSON without
recompiling Rust, and introduce an advisory-only AI/heuristic ranking & anomaly
detection boundary.

## Deliverables
- `crates/meridian-core/src/custom_strategy.rs`:
  - `CustomStrategySpec`, `CustomStrategyRule` (`SpotSpread`, `PriceThreshold`,
    `PoolLiquidity`), and `CustomStrategy` implementing `Strategy`.
- `crates/meridian-core/src/advisory.rs`:
  - `AdvisorySignal`, `RankedOpportunity`, `AdvisoryProvider` trait,
    `HeuristicAdvisoryProvider`, and `AdvisoryRanker`.
- `crates/meridian-cli/src/main.rs`:
  - `--strategies <PATH>` CLI flag loading JSON `CustomStrategySpec` arrays.
  - Advisory ranking & anomaly logging on `OpportunityPipeline` approved candidates.
- `examples/custom_strategies.json`: ready-to-use JSON strategy template.

## Safety invariants
- Every custom strategy passes `CustomStrategySpec::validate()` and all `RiskPolicy` /
  `OpportunityPipeline` gates.
- `AdvisoryProvider` only inspects already-approved `ApprovedOpportunity` items;
  AI/advisory output can never inject unapproved candidates, bypass `RiskPolicy`, or
  sign/submit transactions.
