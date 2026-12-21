# ADR 0001: Modular Quantitative Strategy Boundaries

- Status: Proposed
- Date: 2026-12-21

## Context

Omnigne will support multiple quantitative DeFi strategies and potentially an AI
intelligence module. Strategy implementations must remain independently configurable
without duplicating risk controls or gaining direct access to transaction signing.

## Decision

Strategies implement a chain-independent interface and return opportunity candidates.
A shared risk layer evaluates candidates. Network adapters and execution services are
separate from strategy modules. AI components may produce advisory signals but cannot
authorize execution or bypass risk checks.

## Consequences

- Strategies can be enabled, disabled, tested and versioned independently.
- Shared risk rules are consistently applied.
- Network-specific details remain in adapters.
- Live execution requires later explicit authorization and security work.
- More interfaces are required, but the system is easier to test and extend.
