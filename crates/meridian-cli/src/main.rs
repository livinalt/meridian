mod http_server;
mod notify;
mod signer;
mod stellar_rpc;
mod xdr;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use meridian_core::{
    AdvisoryProvider, AdvisoryRanker, AssetId, BacktestConfig, BacktestRunner, CapitalManager,
    ControlPlaneState, CustomStrategy, CustomStrategySpec, ExecutionCoordinator, ExecutionError,
    ExecutionMode, ExecutionPolicy, ExecutionRequest, FreshnessPolicy, HeuristicAdvisoryProvider,
    LendingProtocolDescriptor, MarketDataSnapshot, OpportunityPipeline, PipelineContext, PoolState,
    PortfolioRiskPolicy, ReplayBuffer, RiskPolicy, SequenceTracker, SignalStrategy,
    SignalStrategyConfig, SignedTransaction, SigningPolicy, SourceHealth, SourceId, SourceStatus,
    SpotArbitrageConfig, SpotArbitrageStrategy, StellarExecutionAdapter, StrategyRegistry,
    TransactionSigner,
};

use crate::http_server::serve_dashboard;
use crate::stellar_rpc::{
    current_unix_secs, HorizonMarketDataClient, SorobanExecutionAdapter, SorobanLendingAdapter,
    StellarTestnetConfig,
};

struct ReadOnlySigner;

impl TransactionSigner for ReadOnlySigner {
    fn signer_id(&self) -> &str {
        "read-only-no-key"
    }

    fn sign(
        &self,
        _network: &str,
        _unsigned_xdr: &[u8],
    ) -> Result<SignedTransaction, ExecutionError> {
        Err(ExecutionError::LiveSigningDisabled)
    }
}

struct CliArgs {
    command: String,
    bind_addr: String,
    cycles: usize,
    interval_secs: u64,
    use_testnet: bool,
    serve_http: bool,
    sync_balances: bool,
    allow_live_testnet: bool,
    account: Option<String>,
    strategies_path: Option<String>,
}

impl CliArgs {
    fn parse() -> Result<Self, String> {
        let mut args = std::env::args().skip(1);
        let command = args.next().unwrap_or_else(|| "help".into());
        let mut bind_addr = "127.0.0.1:8080".to_string();
        let mut cycles: usize = 3;
        let mut interval_secs: u64 = 2;
        let mut use_testnet = false;
        let mut serve_http = false;
        let mut sync_balances = false;
        let mut allow_live_testnet = false;
        let mut account: Option<String> = None;
        let mut strategies_path: Option<String> = None;

        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--bind" => {
                    bind_addr = args.next().ok_or("--bind requires HOST:PORT")?;
                }
                "--cycles" => {
                    let v = args.next().ok_or("--cycles requires a number")?;
                    cycles = v.parse().map_err(|_| "invalid --cycles value")?;
                }
                "--interval" => {
                    let v = args.next().ok_or("--interval requires seconds")?;
                    interval_secs = v.parse().map_err(|_| "invalid --interval value")?;
                }
                "--testnet" => {
                    use_testnet = true;
                }
                "--serve" => {
                    serve_http = true;
                }
                "--sync-balances" => {
                    sync_balances = true;
                }
                "--allow-live-testnet" => {
                    allow_live_testnet = true;
                }
                "--account" => {
                    account = Some(args.next().ok_or("--account requires a G... public key")?);
                }
                "--strategies" => {
                    strategies_path = Some(args.next().ok_or("--strategies requires a JSON path")?);
                }
                other => return Err(format!("unknown argument: {other}")),
            }
        }

        if command == "dashboard" {
            serve_http = true;
        }

        Ok(Self {
            command,
            bind_addr,
            cycles,
            interval_secs,
            use_testnet,
            serve_http,
            sync_balances,
            allow_live_testnet,
            account,
            strategies_path,
        })
    }
}

fn print_usage() {
    println!("Meridian CLI");
    println!();
    println!("USAGE:");
    println!("  meridian-cli <COMMAND> [OPTIONS]");
    println!();
    println!("COMMANDS:");
    println!("  replay       Run deterministic backtest over ReplayBuffer");
    println!("  paper        Run Paper-mode opportunity pipeline loop");
    println!("  simulation     Run Simulation-mode pipeline + Soroban simulation loop");
    println!("  live-testnet   Run Live-mode soak on Stellar Testnet (requires explicit flags + secret env)");
    println!("  fund-testnet   Fund a Stellar Testnet G... account via Friendbot");
    println!("  dashboard      Serve HTTP HTML dashboard and JSON status endpoints");
    println!();
    println!("OPTIONS:");
    println!("  --testnet              Fetch live Stellar Testnet Horizon / Soroban RPC data");
    println!(
        "  --account <G...>       Stellar public key for Horizon sequence & simulateTransaction"
    );
    println!("  --sync-balances        Initialize CapitalManager from Horizon on-chain balances");
    println!("  --allow-live-testnet   Explicitly authorize Testnet Live submission");
    println!("  --strategies <PATH>    Load user-defined custom strategies from a JSON file");
    println!("  --cycles <N>           Number of loop iterations (default: 3)");
    println!("  --interval <SECS>    Delay between iterations in seconds (default: 2)");
    println!("  --serve              Keep HTTP dashboard server running after/during loop");
    println!("  --bind <HOST:PORT>   HTTP bind address (default: 127.0.0.1:8080)");
}

fn default_registry() -> StrategyRegistry {
    let mut registry = StrategyRegistry::new();

    let spot = SpotArbitrageStrategy::new(SpotArbitrageConfig::stellar_testnet_preset(
        "stellar-spot-arb",
        [
            "soroswap".into(),
            "aquarius".into(),
            "stellar-sdex-amm".into(),
            "stellar-sdex-orderbook".into(),
        ],
        ["XLM".into(), "USDC".into()],
        100,
        25_000,
        10,
    ))
    .expect("valid spot config");
    registry.register(Box::new(spot)).expect("register spot");

    let signal = SignalStrategy::new(SignalStrategyConfig {
        id: "stellar-sma-signal".into(),
        name: "Stellar SMA Signal".into(),
        version: "0.1.0".into(),
        enabled: true,
        allowed_network: "stellar-testnet".into(),
        allowed_venues: ["soroswap".into(), "stellar-sdex-amm".into()]
            .into_iter()
            .collect(),
        base_asset: "XLM".into(),
        quote_asset: "USDC".into(),
        short_window: 2,
        long_window: 3,
        min_divergence_bps: 100,
        trade_notional: 5_000,
        estimated_gas_cost: 5,
    })
    .expect("valid signal config");
    registry
        .register(Box::new(signal))
        .expect("register signal");

    registry
}

fn default_capital_manager() -> CapitalManager {
    let policy = PortfolioRiskPolicy {
        max_total_exposure: 50_000,
        default_asset_exposure: Some(25_000),
        max_asset_exposure: BTreeMap::new(),
        max_strategy_exposure: BTreeMap::new(),
        max_concurrent_reservations: 5,
        max_daily_drawdown: 2_000,
        reservation_ttl_secs: 60,
    };
    let mut balances = BTreeMap::new();
    balances.insert(AssetId::new("XLM"), 40_000);
    balances.insert(AssetId::new("USDC"), 20_000);
    CapitalManager::new(policy, balances).expect("valid capital manager")
}

fn default_risk_policy() -> RiskPolicy {
    RiskPolicy {
        max_trade_notional: 20_000,
        min_expected_net_profit: 10,
        max_data_age_secs: 60,
        max_daily_loss: 2_000,
        live_enabled: false,
    }
}

fn fixture_snapshot(seq: u64, now_unix: u64) -> (MarketDataSnapshot, SourceHealth) {
    let snap = MarketDataSnapshot {
        source_id: SourceId("stellar-fixture".into()),
        sequence: seq,
        observed_at_unix: now_unix,
        network: "stellar-testnet".into(),
        pools: vec![
            PoolState {
                pool_id: "pool-soro".into(),
                venue: "soroswap".into(),
                network: "stellar-testnet".into(),
                asset_a: "XLM".into(),
                asset_b: "USDC".into(),
                reserve_a: 100_000,
                reserve_b: 10_000 + (seq as u128) * 1_000,
                fee_bps: 30,
            },
            PoolState {
                pool_id: "pool-aqua".into(),
                venue: "aquarius".into(),
                network: "stellar-testnet".into(),
                asset_a: "XLM".into(),
                asset_b: "USDC".into(),
                reserve_a: 100_000,
                reserve_b: 15_000,
                fee_bps: 30,
            },
        ],
    };
    let health = SourceHealth {
        source_id: SourceId("stellar-fixture".into()),
        status: SourceStatus::Healthy,
        checked_at_unix: now_unix,
        last_success_at_unix: Some(now_unix),
        detail: Some("deterministic fixture".into()),
    };
    (snap, health)
}

fn run_replay(cycles: usize) {
    let registry = default_registry();
    let risk_policy = default_risk_policy();
    let mut replay = ReplayBuffer::new(cycles.max(4)).expect("valid replay buffer");

    let base_ts = current_unix_secs();
    for seq in 1..=(cycles.max(3) as u64) {
        let (snap, _) = fixture_snapshot(seq, base_ts + seq);
        replay.push(snap).expect("push replay snapshot");
    }

    let summary = BacktestRunner::run(
        &registry,
        replay.iter(),
        &risk_policy,
        BacktestConfig {
            trade_notional: 5_000,
            max_snapshot_age_secs: 60,
        },
    );

    println!("Replay Backtest Summary:");
    println!("  snapshots_processed:   {}", summary.snapshots_processed);
    println!("  snapshots_rejected:    {}", summary.snapshots_rejected);
    println!("  total_approved:        {}", summary.total_approved);
    println!("  paper_trades_recorded: {}", summary.paper_trades_recorded);
    println!("  total_paper_pnl:       {}", summary.total_paper_pnl);
    println!("  max_drawdown:          {}", summary.max_drawdown);
}

fn build_registry(strategies_path: Option<&str>) -> StrategyRegistry {
    let mut registry = default_registry();
    if let Some(path) = strategies_path {
        let raw = std::fs::read_to_string(path).unwrap_or_else(|e| {
            eprintln!("Failed to read custom strategies file {path}: {e}");
            std::process::exit(2);
        });
        let specs: Vec<CustomStrategySpec> = serde_json::from_str(&raw).unwrap_or_else(|e| {
            eprintln!("Invalid custom strategies JSON in {path}: {e}");
            std::process::exit(2);
        });
        for spec in specs {
            let id = spec.id.clone();
            let custom = CustomStrategy::new(spec).unwrap_or_else(|e| {
                eprintln!("Invalid custom strategy '{id}': {e}");
                std::process::exit(2);
            });
            registry.register(Box::new(custom)).unwrap_or_else(|e| {
                eprintln!("Failed to register custom strategy '{id}': {e}");
                std::process::exit(2);
            });
            println!("Loaded custom user strategy: {id}");
        }
    }
    registry
}

fn run_loop(mode: ExecutionMode, args: &CliArgs) {
    if mode == ExecutionMode::Live {
        if !args.use_testnet || !args.allow_live_testnet || args.account.is_none() {
            eprintln!(
                "live-testnet requires --testnet, --account <G...>, and --allow-live-testnet"
            );
            std::process::exit(2);
        }
        if std::env::var("MERIDIAN_STELLAR_SECRET_KEY").is_err() {
            eprintln!(
                "MERIDIAN_STELLAR_SECRET_KEY environment variable must be set for live-testnet"
            );
            std::process::exit(2);
        }
    }

    let advisor = HeuristicAdvisoryProvider::default();
    let mut risk_policy = default_risk_policy();
    if mode == ExecutionMode::Live {
        risk_policy.live_enabled = true;
    }
    let stellar_cfg = StellarTestnetConfig::default();
    let horizon = HorizonMarketDataClient::new(stellar_cfg.clone());

    let mut initial_balances = None;
    if args.use_testnet && args.sync_balances {
        if let Some(acct) = &args.account {
            match horizon.fetch_account_balances(acct) {
                Ok(balances) => {
                    println!("Synced on-chain balances from Horizon for {acct}");
                    initial_balances = Some(balances);
                }
                Err(e) => eprintln!("Horizon balance sync failed (using defaults): {e}"),
            }
        }
    }

    let make_cap_mgr = || match &initial_balances {
        Some(balances) => {
            let policy = default_capital_manager().policy().clone();
            CapitalManager::new(policy, balances.clone()).expect("valid synced capital manager")
        }
        None => default_capital_manager(),
    };

    let control = Arc::new(Mutex::new(ControlPlaneState::new(
        build_registry(args.strategies_path.as_deref()),
        make_cap_mgr(),
        risk_policy,
    )));

    {
        let mut guard = control.lock().expect("lock control plane");
        guard.set_execution_mode(mode);
        if args.use_testnet && args.sync_balances {
            if let Some(acct) = &args.account {
                let _ = guard.upsert_portfolio(
                    "default",
                    "Testnet Wallet",
                    Some(acct.clone()),
                    make_cap_mgr(),
                    true,
                );
            }
        }
    }

    if args.serve_http {
        let server_state = Arc::clone(&control);
        let bind = args.bind_addr.clone();
        thread::spawn(move || {
            let assets = vec![AssetId::new("XLM"), AssetId::new("USDC")];
            if let Err(err) = serve_dashboard(&bind, server_state, assets) {
                eprintln!("HTTP server error: {err}");
            }
        });
        thread::sleep(Duration::from_millis(150));
    }

    let mut soroban_exec = SorobanExecutionAdapter::new(stellar_cfg.clone());
    if let Some(acct) = &args.account {
        soroban_exec = soroban_exec.with_source_account(acct.clone());
    }
    if mode == ExecutionMode::Live {
        soroban_exec = soroban_exec.with_live_submit(true);
    }
    let env_signer = crate::signer::EnvSecretSigner::new("MERIDIAN_STELLAR_SECRET_KEY");

    // Verify Soroban LendingAdapter connectivity when --testnet is enabled.
    if args.use_testnet {
        let lending_protocol = LendingProtocolDescriptor {
            protocol_id: "stellar-testnet-lending".into(),
            network: "stellar-testnet".into(),
            audit_verified: true,
            allowed_debt_assets: ["USDC".into()].into_iter().collect(),
            allowed_collateral_assets: ["XLM".into()].into_iter().collect(),
            liquidation_bonus_bps: 500,
            close_factor_bps: 5_000,
        };
        if let Ok(lending_adapter) = SorobanLendingAdapter::new(stellar_cfg, lending_protocol) {
            match meridian_core::LendingAdapter::snapshot_positions(&lending_adapter) {
                Ok(l_snap) => println!(
                    "Soroban LendingAdapter connected (ledger seq {})",
                    l_snap.sequence
                ),
                Err(e) => eprintln!("Soroban LendingAdapter check failed: {e}"),
            }
        }
    }

    let exec_policy = ExecutionPolicy {
        signing: SigningPolicy {
            live_signing_enabled: mode == ExecutionMode::Live,
            allowed_networks: ["stellar-testnet".into()].into_iter().collect(),
            allowed_contracts: ["C_SOROSWAP_ROUTER".into(), "SDEX_PATH_PAYMENT".into()]
                .into_iter()
                .collect(),
            max_fee_stroops: 50_000,
            max_retries: 2,
            require_simulation: true,
        },
        min_simulated_net_profit: 10,
    };
    let mut coordinator = ExecutionCoordinator::new(exec_policy).expect("valid exec policy");
    let mut tracker = SequenceTracker::default();

    let mut cycle: usize = 0;
    loop {
        cycle += 1;
        if args.cycles > 0 && cycle > args.cycles {
            break;
        }
        let has_more = args.cycles == 0 || cycle < args.cycles;

        let kill_switch_active = {
            control
                .lock()
                .expect("lock control plane")
                .is_kill_switch_active()
        };

        let (snap, health) = if args.use_testnet {
            match horizon.fetch_snapshot() {
                Ok(pair) => pair,
                Err(err) => {
                    eprintln!("[cycle {cycle}] Horizon fetch error: {err}");
                    if has_more {
                        thread::sleep(Duration::from_secs(args.interval_secs));
                    }
                    continue;
                }
            }
        } else {
            fixture_snapshot(cycle as u64, current_unix_secs())
        };

        // Capture evaluation timestamp after the network fetch so it is never earlier
        // than `snap.observed_at_unix` / `health.last_success_at_unix`.
        let now = current_unix_secs().max(snap.observed_at_unix);

        {
            let mut guard = control.lock().expect("lock control plane");
            guard.upsert_source_health(health.clone());
            guard.record_market_snapshot(&snap);
        }

        if tracker.last_sequence(&snap.source_id) == Some(snap.sequence) {
            println!(
                "[cycle {cycle}] ledger seq {} unchanged; waiting for next ledger",
                snap.sequence
            );
            if has_more {
                thread::sleep(Duration::from_secs(args.interval_secs));
            }
            continue;
        }

        let realized_daily_pnl = {
            control
                .lock()
                .expect("lock control plane")
                .portfolio_risk_summary()
                .realized_daily_pnl
        };

        let ctx = PipelineContext {
            now_unix: now,
            mode,
            trade_notional: 5_000,
            realized_daily_pnl,
            kill_switch_active,
        };

        let eval_result = {
            let guard = control.lock().expect("lock control plane");
            OpportunityPipeline::evaluate(
                guard.registry(),
                &snap,
                &health,
                FreshnessPolicy {
                    max_snapshot_age_secs: 60,
                },
                guard.get_risk_policy(),
                ctx,
                Some(&mut tracker),
            )
        };

        match eval_result {
            Ok(report) => {
                let advisory_signals = advisor.advise(&snap, &report.approved);
                let ranked = AdvisoryRanker::rank(&report.approved, &advisory_signals);

                println!(
                    "[cycle {cycle}] mode={:?} seq={} approved={} rejected={}",
                    mode,
                    report.sequence,
                    report.approved.len(),
                    report.rejected.len()
                );
                for item in &ranked {
                    if let Some(sig) = &item.advisory {
                        println!(
                            "  advisory candidate={} score={:.2} anomaly={} ({})",
                            sig.candidate_id,
                            sig.advisory_score,
                            sig.anomaly_detected,
                            sig.rationale
                        );
                    }
                }
                {
                    let mut guard = control.lock().expect("lock control plane");
                    guard.record_advisory_signals(advisory_signals);
                }

                if mode == ExecutionMode::Simulation || mode == ExecutionMode::Live {
                    if let Some(top) = ranked.first().map(|r| &r.opportunity) {
                        let reserve_res = {
                            let mut guard = control.lock().expect("lock control plane");
                            guard.capital_manager_mut().reserve(
                                &top.candidate.id,
                                &top.candidate.strategy_id,
                                &AssetId::new("XLM"),
                                5_000,
                                now,
                            )
                        };
                        match reserve_res {
                            Ok(res) => {
                                let req = ExecutionRequest {
                                    idempotency_key: format!(
                                        "{}-{}-{}",
                                        if mode == ExecutionMode::Live {
                                            "live"
                                        } else {
                                            "sim"
                                        },
                                        cycle,
                                        top.candidate.id
                                    ),
                                    reservation_id: res.reservation_id,
                                    candidate: top.candidate.clone(),
                                    network: "stellar-testnet".into(),
                                    target_contract: "SDEX_PATH_PAYMENT".into(),
                                    max_fee_stroops: 50_000,
                                    mode,
                                    kill_switch_active,
                                };
                                let exec_res = {
                                    let mut guard = control.lock().expect("lock control plane");
                                    if mode == ExecutionMode::Live {
                                        coordinator.execute(
                                            req,
                                            &soroban_exec,
                                            &env_signer,
                                            guard.capital_manager_mut(),
                                        )
                                    } else if args.use_testnet {
                                        coordinator.execute(
                                            req,
                                            &soroban_exec,
                                            &ReadOnlySigner,
                                            guard.capital_manager_mut(),
                                        )
                                    } else {
                                        coordinator.execute(
                                            req,
                                            &FixtureSimAdapter,
                                            &ReadOnlySigner,
                                            guard.capital_manager_mut(),
                                        )
                                    }
                                };
                                match exec_res {
                                    Ok(rec) => {
                                        if let Some(hash) = &rec.tx_hash {
                                            println!(
                                                "  settled candidate={} tx_hash={} explorer=https://stellar.expert/explorer/testnet/tx/{}",
                                                rec.candidate_id, hash, hash
                                            );
                                        } else {
                                            println!(
                                                "  simulated candidate={} net_profit={}",
                                                rec.candidate_id, rec.net_profit
                                            );
                                        }
                                        let mut guard = control.lock().expect("lock control plane");
                                        if crate::notify::should_notify(
                                            guard.notification_settings(),
                                            "trade",
                                        ) {
                                            crate::notify::dispatch_notification(
                                                &mut guard,
                                                "trade",
                                                "Automated Trade Update",
                                                &format!(
                                                    "Candidate {} ({:?}) net profit: +{} units.",
                                                    rec.candidate_id, rec.status, rec.net_profit
                                                ),
                                            );
                                        }
                                        guard.record_execution(rec);
                                    }
                                    Err(err) => eprintln!("  execution/simulation failed: {err}"),
                                }
                            }
                            Err(err) => eprintln!("  capital reserve skipped: {err}"),
                        }
                    }
                }

                {
                    let mut guard = control.lock().expect("lock control plane");
                    if !report.approved.is_empty()
                        && crate::notify::should_notify(
                            guard.notification_settings(),
                            "opportunity",
                        )
                    {
                        crate::notify::dispatch_notification(
                            &mut guard,
                            "opportunity",
                            "Market Opportunity Found",
                            &format!(
                                "Ledger {} found {} opportunity(ies); top net profit: +{} units.",
                                report.sequence,
                                report.approved.len(),
                                report.approved[0].expected_net_profit
                            ),
                        );
                    }
                    guard.record_pipeline_report(report);
                }
            }
            Err(err) => {
                eprintln!("[cycle {cycle}] pipeline halted/rejected: {err}");
            }
        }

        if has_more {
            thread::sleep(Duration::from_secs(args.interval_secs));
        }
    }

    if args.serve_http {
        println!("Loop complete. Dashboard server remains active; press Ctrl+C to exit.");
        loop {
            thread::sleep(Duration::from_secs(60));
        }
    }
}

struct FixtureSimAdapter;

impl StellarExecutionAdapter for FixtureSimAdapter {
    fn simulate(
        &self,
        request: &ExecutionRequest,
    ) -> Result<meridian_core::SimulationResult, ExecutionError> {
        Ok(meridian_core::SimulationResult {
            success: true,
            estimated_fee_stroops: 1_000,
            simulated_net_profit: request.candidate.expected_net_profit(),
            pnl_kind: meridian_core::PnlKind::Simulated,
            diagnostic: Some("fixture simulation".into()),
        })
    }

    fn build_unsigned_xdr(
        &self,
        _request: &ExecutionRequest,
        _simulation: &meridian_core::SimulationResult,
    ) -> Result<Vec<u8>, ExecutionError> {
        Ok(Vec::new())
    }

    fn submit_signed(
        &self,
        _network: &str,
        _signed: &SignedTransaction,
    ) -> Result<meridian_core::SubmissionResult, ExecutionError> {
        Err(ExecutionError::LiveSigningDisabled)
    }
}

fn main() {
    let args = match CliArgs::parse() {
        Ok(args) => args,
        Err(err) => {
            eprintln!("Error: {err}");
            print_usage();
            std::process::exit(2);
        }
    };

    match args.command.as_str() {
        "replay" => run_replay(args.cycles),
        "paper" => run_loop(ExecutionMode::Paper, &args),
        "simulation" => run_loop(ExecutionMode::Simulation, &args),
        "live-testnet" => run_loop(ExecutionMode::Live, &args),
        "fund-testnet" => {
            let Some(acct) = &args.account else {
                eprintln!("fund-testnet requires --account <G...>");
                std::process::exit(2);
            };
            let horizon = HorizonMarketDataClient::new(StellarTestnetConfig::default());
            match horizon.fund_testnet_account(acct) {
                Ok(hash) => println!("Funded Testnet account {acct} (tx: {hash})"),
                Err(err) => {
                    eprintln!("Friendbot funding failed: {err}");
                    std::process::exit(1);
                }
            }
        }
        "dashboard" => {
            let control = Arc::new(Mutex::new(ControlPlaneState::new(
                default_registry(),
                default_capital_manager(),
                default_risk_policy(),
            )));
            let assets = vec![AssetId::new("XLM"), AssetId::new("USDC")];
            if let Err(err) = serve_dashboard(&args.bind_addr, control, assets) {
                eprintln!("Failed to bind dashboard HTTP server: {err}");
                std::process::exit(1);
            }
        }
        "help" | "--help" | "-h" => print_usage(),
        other => {
            eprintln!("Unknown command: {other}");
            print_usage();
            std::process::exit(2);
        }
    }
}
