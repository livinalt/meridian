# Build 01 — Quantitative Strategy and Risk Foundation

## Goal
Create stable, chain-independent interfaces that future strategy modules must use.

## Deliverables
- `strategy.rs`: strategy metadata, strategy kinds, opportunity candidate, strategy
  interface and registry.
- `risk.rs`: execution modes, risk policy, evaluation context and deterministic checks.
- Unit tests for registry and risk-policy behaviour.

## Non-goals
No live market-data integration, DEX/lending adapter, key handling, signing, transaction
submission, AI model or autonomous live trading.

## Safety invariants
1. A strategy proposes candidates; it never executes transactions.
2. Every candidate must pass shared risk evaluation before later execution stages.
3. Live mode is never the default.
4. Missing or stale data is rejected.
5. Net expected profit must exceed the configured minimum after estimated costs.
6. Risk checks are deterministic and cannot be overridden by AI output.
