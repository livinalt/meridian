# Omnigne — Build 01: Quantitative Strategy Foundation

This is an **overlay for the existing Omnigne repository**, not a replacement repository.
Extract it at the root of the existing `omnigne` checkout and merge the files, preserving
all existing crates and code. Review the `lib.rs` change before replacing your current file.

## Build 01 objective

Establish chain-independent contracts for:
- modular quantitative strategies;
- opportunity candidates and strategy metadata;
- shared risk-policy checks;
- execution-mode boundaries (replay, paper, simulation, live).

This build does **not** connect to a live DEX, submit transactions, sign keys, promise
returns, or implement an AI model. AI-assisted analysis belongs in a later isolated
intelligence module. Quant calculations and execution authorization remain deterministic.

## Merge

Copy the contents of this folder into the root of your existing repository.
If `crates/omnigne-core/src/lib.rs` already contains exports, merge the `pub mod` and
`pub use` lines instead of blindly overwriting the file.

## Verify

From the repository root:

```bash
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

If the existing workspace does not compile after the overlay, resolve API mismatches
against the current core models before proceeding. Do not mark Build 01 complete until
these checks pass.

## Suggested commit

```bash
git add README_BUILD_01.md docs crates/omnigne-core/src
git commit -m "build 01: establish quant strategy and risk foundations"
```

## Acceptance checklist

- [ ] Strategy modules can be registered without chain-specific dependencies.
- [ ] Strategy descriptors expose stable IDs, names, versions and strategy kinds.
- [ ] Strategies return opportunity candidates; they cannot execute transactions.
- [ ] Risk policy can reject stale, undersized, oversized or below-threshold opportunities.
- [ ] Live mode is explicitly represented but is not enabled by default.
- [ ] Unit tests pass, formatting passes and Clippy passes.
