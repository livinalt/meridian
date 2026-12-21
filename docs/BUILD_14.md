# Build 14 — Stellar XDR Transaction Building and Soroban `simulateTransaction`

## Goal
Build real unsigned Stellar `TransactionEnvelope` XDR payloads in pure Rust and wire
Horizon account sequence lookup + Soroban RPC `simulateTransaction` into
`SorobanExecutionAdapter`.

## Deliverables
- `crates/meridian-cli/src/xdr.rs`:
  - `encode_base64` (RFC 4648) and `decode_strkey` (base32 + CRC16-XModem checksum
    verification for `G...` accounts and `C...` contracts).
  - `XdrEncoder` (RFC 4506 big-endian primitives, opaque/string padding, `MuxedAccount`,
    and Stellar `Asset` encoding).
  - `build_unsigned_path_payment_xdr` producing `ENVELOPE_TYPE_TX` V1 `PathPaymentStrictSend`
    unsigned XDR bytes.
- `crates/meridian-cli/src/stellar_rpc.rs`:
  - `HorizonMarketDataClient::fetch_account_sequence` querying `/accounts/{account_id}`.
  - `SorobanExecutionAdapter::with_source_account` and `simulate_transaction_rpc`
    invoking Soroban JSON-RPC `simulateTransaction` and parsing `minResourceFee` / errors.
- `crates/meridian-cli/src/main.rs`: `--account <G...>` CLI option.

## Safety invariants
- Live transaction signing and submission remain disabled (`ReadOnlySigner` + `allow_live_submit = false`).
- StrKey checksum validation prevents malformed addresses from entering XDR payloads.

## Acceptance
Run `cargo fmt`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, and
`cargo test --workspace --locked`.
