# Omnigne — Build 01: Quantitative Strategy Foundation

This build establishes chain-independent contracts for modular quantitative strategies,
opportunity candidates, shared risk-policy checks and execution-mode boundaries.

It does not connect to a live DEX, submit transactions, sign keys, implement an AI model
or guarantee returns. AI-assisted analysis is an optional later module. Quant calculations
and execution authorization remain deterministic.

## Verify

```bash
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

## Suggested commit (if committing Build 01 separately)

```bash
git add README_BUILD_01.md docs crates/omnigne-core/src
git commit -m "build 01: establish quant strategy and risk foundations"
```
