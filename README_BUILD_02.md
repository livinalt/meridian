# Omnigne — Build 02: Market Data Foundation

**This is a cumulative Build 01 + Build 02 package.** It includes the Build 01 strategy
and risk foundation as well as the new Build 02 market-data implementation.

It is an overlay for the existing Omnigne repository, not a replacement for the repo.
Extract at the root of the existing checkout and merge files. Preserve existing crates
and code. Review `crates/omnigne-core/src/lib.rs` and merge exports if your current file
contains additional modules.

## Included builds

### Build 01 — Quantitative strategy and risk foundation
- Strategy interface, descriptors, strategy kinds and registry.
- Opportunity candidate model.
- Shared risk policy and execution modes.
- Product plan and architecture decision record.

### Build 02 — Market data foundation
- Normalized market snapshot and pool state models.
- Snapshot validation, including reserves, fee bounds and duplicate pool checks.
- Source-health state and freshness checks.
- Monotonic sequence/cursor tracking to reject out-of-order snapshots.
- Deterministic in-memory replay buffer for testing and paper/replay workflows.

## Merge and verify

```bash
cargo fmt --all
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

The market-data module is deliberately chain-neutral. Network-specific Stellar and EVM
adapters should translate verified external data into these normalized models in later
builds. This build does not fetch live data or connect to a DEX.

If the existing workspace does not compile after merging, resolve API and dependency
mismatches against the current repository. Do not claim the build is complete until
workspace tests and Clippy pass.

## Suggested commit

```bash
git add README_BUILD_01.md README_BUILD_02.md docs crates/omnigne-core/src
git commit -m "build 02: add normalized market data foundation"
git push
```

## Acceptance checklist

- [ ] Build 01 strategy and risk modules are present.
- [ ] Build 02 normalized market-data types are present.
- [ ] Invalid snapshots and out-of-order sequences are rejected.
- [ ] Stale or unhealthy sources are not considered execution-ready.
- [ ] Replay returns snapshots in deterministic sequence order.
- [ ] Full workspace formatting, tests and Clippy pass.
