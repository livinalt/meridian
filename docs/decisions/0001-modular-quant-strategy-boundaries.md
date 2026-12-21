# ADR 0001: Modular Quantitative Strategy Boundaries

- Status: Proposed
- Date: 2026-12-21

Strategies implement a chain-independent interface and return opportunity candidates.
A shared risk layer evaluates candidates. Network adapters and execution services are
separate from strategy modules. AI components may produce advisory signals but cannot
authorize execution or bypass risk checks.

Consequences: strategies can be enabled and tested independently; shared risk rules are
consistently applied; network details remain in adapters; live execution requires later
explicit authorization and security work.
