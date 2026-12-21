# Build 15 — Isolated Ed25519 Signer, `sendTransaction`, and Horizon Balance Sync

## Goal
Implement isolated Ed25519 Stellar transaction signing (`EnvSecretSigner`), Soroban
RPC `sendTransaction` submission with transient retry classification, and Horizon
on-chain balance synchronization for `CapitalManager`.

## Deliverables
- `crates/meridian-cli/src/signer.rs`:
  - `network_passphrase`, `stellar_transaction_hash`, and `EnvSecretSigner`
    implementing `TransactionSigner` using `ed25519-dalek` and `sha2` from an
    environment variable (`MERIDIAN_STELLAR_SECRET_KEY`) without logging or
    serializing secret material.
- `crates/meridian-cli/src/xdr.rs`:
  - `STRKEY_VERSION_SEED`, `extract_tx_v1_body`, and `attach_signature_to_envelope`.
- `crates/meridian-cli/src/stellar_rpc.rs`:
  - `HorizonMarketDataClient::fetch_account_balances` and `parse_account_balances`.
  - `SorobanExecutionAdapter::with_live_submit`, `submit_signed` (`sendTransaction`),
    and `parse_send_transaction_response`.
- `crates/meridian-cli/src/main.rs`: `--sync-balances` CLI flag.

## Safety invariants
- Secret seeds are read only from an environment variable at signing time and never
  stored in `SignedTransaction`, `ExecutionRecord`, or logs.
- `SorobanExecutionAdapter::allow_live_submit` defaults to `false`.
- `TRY_AGAIN_LATER` responses map to `ExecutionError::TransientSubmission` so
  `ExecutionCoordinator` retries boundedly.

## Acceptance
Run `cargo fmt`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, and
`cargo test --workspace --locked`.
