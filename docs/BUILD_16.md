# Build 16 — Stellar Testnet Soak Testing and Explorer Verification

## Goal
Enable controlled, explicit end-to-end Stellar Testnet `Live` soak testing with
Friendbot funding, Horizon balance sync, Soroban `getTransaction` confirmation, and
Stellar Expert explorer links.

## Deliverables
- `crates/meridian-cli/src/stellar_rpc.rs`:
  - `HorizonMarketDataClient::fund_testnet_account` (Friendbot, restricted to `stellar-testnet`).
  - `SorobanExecutionAdapter::poll_transaction_status` (`getTransaction` polling) and
    `parse_get_transaction_response`.
- `crates/meridian-cli/src/main.rs`:
  - `fund-testnet --account <G...>` CLI subcommand.
  - `live-testnet --testnet --account <G...> --sync-balances --allow-live-testnet` CLI
    subcommand with `MERIDIAN_STELLAR_SECRET_KEY` enforcement and explorer URL logging.

## Safety invariants
- `live-testnet` refuses to start unless `--testnet`, `--account <G...>`,
  `--allow-live-testnet`, and `MERIDIAN_STELLAR_SECRET_KEY` are all explicitly provided.
- `fund_testnet_account` rejects non-testnet networks.

## Testnet Soak Procedure
```bash
# 1. Fund a Testnet G... account via Friendbot
cargo run -p meridian-cli --locked -- fund-testnet --account G...

# 2. Run Simulation soak with real sequence & balance sync
cargo run -p meridian-cli --locked -- simulation --testnet --account G... --sync-balances --cycles 5 --interval 5 --serve --bind 127.0.0.1:8090

# 3. Run explicit Testnet Live soak (prints Stellar Expert URL on settled trades)
export MERIDIAN_STELLAR_SECRET_KEY="S..."
cargo run -p meridian-cli --locked -- live-testnet --testnet --account G... --sync-balances --allow-live-testnet --cycles 5 --interval 5 --serve --bind 127.0.0.1:8090
```
