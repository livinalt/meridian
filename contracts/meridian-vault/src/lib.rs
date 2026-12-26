#![no_std]

use soroban_sdk::{contract, contractimpl, contracttype, token, Address, Env, Symbol};

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Admin,
    FeeBps,
    Balance(Address, Address),
    RiskCap(Address),
    TradeCount(Address),
}

#[contract]
pub struct MeridianVaultContract;

#[contractimpl]
impl MeridianVaultContract {
    /// Initializes the vault with a treasury/admin address and execution fee in basis points (max 1000 bps = 10%).
    pub fn initialize(env: Env, admin: Address, fee_bps: u32) {
        if env.storage().instance().has(&DataKey::Admin) {
            panic!("already initialized");
        }
        if fee_bps > 1_000 {
            panic!("fee_bps exceeds 10% cap");
        }
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::FeeBps, &fee_bps);
    }

    /// Deposits `amount` of `token` from `user` into their self-custodial vault balance.
    pub fn deposit(env: Env, user: Address, token: Address, amount: i128) -> i128 {
        user.require_auth();
        if amount <= 0 {
            panic!("deposit amount must be positive");
        }

        let client = token::Client::new(&env, &token);
        client.transfer(&user, &env.current_contract_address(), &amount);

        let key = DataKey::Balance(user.clone(), token.clone());
        let prev: i128 = env.storage().persistent().get(&key).unwrap_or(0);
        let next = prev.checked_add(amount).expect("balance overflow");
        env.storage().persistent().set(&key, &next);

        env.events()
            .publish((Symbol::new(&env, "deposit"), user, token), amount);
        next
    }

    /// Withdraws `amount` of `token` back to `user`. Only `user` can authorize their own withdrawal.
    pub fn withdraw(env: Env, user: Address, token: Address, amount: i128) -> i128 {
        user.require_auth();
        if amount <= 0 {
            panic!("withdraw amount must be positive");
        }

        let key = DataKey::Balance(user.clone(), token.clone());
        let prev: i128 = env.storage().persistent().get(&key).unwrap_or(0);
        if prev < amount {
            panic!("insufficient vault balance");
        }

        let next = prev - amount;
        env.storage().persistent().set(&key, &next);

        let client = token::Client::new(&env, &token);
        client.transfer(&env.current_contract_address(), &user, &amount);

        env.events()
            .publish((Symbol::new(&env, "withdraw"), user, token), amount);
        next
    }

    /// Sets the user's on-chain maximum single-trade notional cap.
    pub fn set_risk_cap(env: Env, user: Address, max_trade_amount: i128) {
        user.require_auth();
        if max_trade_amount <= 0 {
            panic!("risk cap must be positive");
        }
        env.storage()
            .persistent()
            .set(&DataKey::RiskCap(user.clone()), &max_trade_amount);
        env.events()
            .publish((Symbol::new(&env, "risk_cap"), user), max_trade_amount);
    }

    /// Records a trade against the user's vault balance, enforces their on-chain risk cap,
    /// and settles the Option 1 execution fee to the treasury if configured.
    pub fn record_trade(
        env: Env,
        user: Address,
        token: Address,
        strategy_id: Symbol,
        notional: i128,
        net_profit: i128,
    ) -> i128 {
        user.require_auth();
        if notional <= 0 {
            panic!("notional must be positive");
        }

        let cap: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::RiskCap(user.clone()))
            .unwrap_or(0);
        if cap > 0 && notional > cap {
            panic!("notional exceeds user on-chain risk cap");
        }

        let bal_key = DataKey::Balance(user.clone(), token.clone());
        let bal: i128 = env.storage().persistent().get(&bal_key).unwrap_or(0);
        if bal < notional {
            panic!("insufficient vault balance for trade notional");
        }

        let fee_bps: u32 = env.storage().instance().get(&DataKey::FeeBps).unwrap_or(0);
        let fee = notional
            .checked_mul(i128::from(fee_bps))
            .expect("fee overflow")
            / 10_000;

        let mut remaining = bal;
        if fee > 0 {
            if let Some(admin) = env
                .storage()
                .instance()
                .get::<DataKey, Address>(&DataKey::Admin)
            {
                if fee > remaining {
                    panic!("insufficient balance for fee");
                }
                remaining -= fee;
                env.storage().persistent().set(&bal_key, &remaining);
                let client = token::Client::new(&env, &token);
                client.transfer(&env.current_contract_address(), &admin, &fee);
            }
        }

        let count_key = DataKey::TradeCount(user.clone());
        let count: u64 = env.storage().persistent().get(&count_key).unwrap_or(0);
        env.storage().persistent().set(&count_key, &(count + 1));

        env.events().publish(
            (Symbol::new(&env, "trade"), user, strategy_id),
            (notional, net_profit, fee),
        );
        remaining
    }

    pub fn balance_of(env: Env, user: Address, token: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::Balance(user, token))
            .unwrap_or(0)
    }

    pub fn risk_cap_of(env: Env, user: Address) -> i128 {
        env.storage()
            .persistent()
            .get(&DataKey::RiskCap(user))
            .unwrap_or(0)
    }

    pub fn trade_count_of(env: Env, user: Address) -> u64 {
        env.storage()
            .persistent()
            .get(&DataKey::TradeCount(user))
            .unwrap_or(0)
    }

    pub fn fee_bps(env: Env) -> u32 {
        env.storage().instance().get(&DataKey::FeeBps).unwrap_or(0)
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use soroban_sdk::testutils::Address as _;
    use soroban_sdk::token::{Client as TokenClient, StellarAssetClient};

    #[test]
    fn deposit_cap_record_trade_and_withdraw_work() {
        let env = Env::default();
        env.mock_all_auths();

        let contract_id = env.register(MeridianVaultContract, ());
        let client = MeridianVaultContractClient::new(&env, &contract_id);

        let admin = Address::generate(&env);
        let user = Address::generate(&env);
        let token_admin = Address::generate(&env);
        let sac = env.register_stellar_asset_contract_v2(token_admin);
        let token_id = sac.address();
        let sac_client = StellarAssetClient::new(&env, &token_id);
        let token_client = TokenClient::new(&env, &token_id);

        sac_client.mint(&user, &100_000);
        client.initialize(&admin, &5); // 5 bps = 0.05%

        let bal = client.deposit(&user, &token_id, &50_000);
        assert_eq!(bal, 50_000);
        assert_eq!(client.balance_of(&user, &token_id), 50_000);

        client.set_risk_cap(&user, &25_000);
        assert_eq!(client.risk_cap_of(&user), 25_000);

        let remaining = client.record_trade(
            &user,
            &token_id,
            &Symbol::new(&env, "spot_arb"),
            &20_000,
            &300,
        );
        // 20_000 * 5 / 10_000 = 10 fee
        assert_eq!(remaining, 49_990);
        assert_eq!(token_client.balance(&admin), 10);
        assert_eq!(client.trade_count_of(&user), 1);

        let after_withdraw = client.withdraw(&user, &token_id, &49_990);
        assert_eq!(after_withdraw, 0);
        assert_eq!(token_client.balance(&user), 99_990);
    }

    #[test]
    #[should_panic(expected = "notional exceeds user on-chain risk cap")]
    fn rejects_trade_exceeding_risk_cap() {
        let env = Env::default();
        env.mock_all_auths();

        let contract_id = env.register(MeridianVaultContract, ());
        let client = MeridianVaultContractClient::new(&env, &contract_id);

        let admin = Address::generate(&env);
        let user = Address::generate(&env);
        let token_admin = Address::generate(&env);
        let sac = env.register_stellar_asset_contract_v2(token_admin);
        let token_id = sac.address();
        StellarAssetClient::new(&env, &token_id).mint(&user, &50_000);

        client.initialize(&admin, &5);
        client.deposit(&user, &token_id, &50_000);
        client.set_risk_cap(&user, &10_000);
        client.record_trade(
            &user,
            &token_id,
            &Symbol::new(&env, "spot_arb"),
            &15_000,
            &100,
        );
    }
}
