# Build 01 — Quantitative Strategy and Risk Foundation

## Goal

Create stable, chain-independent interfaces that future strategy modules must use.
This build establishes contracts and guardrails; it does not implement live trading.

## Deliverables

- `strategy.rs`: strategy metadata, strategy kinds, opportunity candidate, strategy
  interface and registry.
- `risk.rs`: execution modes, risk policy, evaluation context and deterministic checks.
- Unit tests for registry and risk-policy behaviour.
- Product plan and architecture decision record.

## Explicit non-goals

- No live market-data integration.
- No DEX, lending, flash-loan or oracle adapter.
- No private-key handling, transaction signing or submission.
- No AI model or autonomous live trading.
- No yield or profit guarantees.

## Safety invariants

1. A strategy proposes candidates; it never executes transactions.
2. Every candidate must pass shared risk evaluation before later execution stages.
3. Live mode is never the default.
4. Missing or stale data is rejected, not silently accepted.
5. Net expected profit must exceed the configured minimum after estimated costs.
6. Risk checks are deterministic and cannot be overridden by AI output.

## Acceptance criteria

See `README_BUILD_01.md`. Complete all verification commands against the full workspace
before committing this build.
