# Meridian Vault Soroban Contract

Self-custodial Soroban smart contract for Meridian on Stellar (`deposit`, `withdraw`, `set_risk_cap`, `record_trade`).

## Build & Test (Ubuntu)

```bash
cd contracts/meridian-vault
cargo test
rustup target add wasm32-unknown-unknown
stellar contract build
```

## Deploy to Stellar Testnet

1. Ensure you have `stellar-cli` installed (`cargo install --locked stellar-cli`) and a funded Testnet key (`meridian-admin`):
   ```bash
   stellar keys generate meridian-admin --network testnet --fund
   ```
2. Deploy the compiled WASM:
   ```bash
   stellar contract deploy \
     --wasm target/wasm32-unknown-unknown/release/meridian_vault.wasm \
     --source meridian-admin \
     --network testnet
   ```
   This prints your Contract ID (`C...`).
3. Initialize the contract once (with `5` bps = `0.05%` execution fee):
   ```bash
   stellar contract invoke \
     --id YOUR_C_CONTRACT_ID \
     --source meridian-admin \
     --network testnet \
     -- initialize \
     --admin $(stellar keys address meridian-admin) \
     --fee_bps 5
   ```
4. Connect the frontend by setting `VITE_MERIDIAN_VAULT_CONTRACT_ID=YOUR_C_CONTRACT_ID` in Vercel / `.env` or pasting it in the Portfolio tab.
