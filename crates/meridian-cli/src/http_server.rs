use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use meridian_core::{
    render_dashboard_html, AssetId, CapitalManager, ControlPlaneState, CustomStrategy,
    CustomStrategySpec, ExecutionCoordinator, ExecutionError, ExecutionMode, ExecutionPolicy,
    ExecutionRequest, NotificationSettings, PortfolioRiskPolicy, RiskPolicy, SignedTransaction,
    SigningPolicy, TransactionSigner, UserProfile,
};
use serde::Deserialize;

use crate::notify::{dispatch_notification, should_notify};
use crate::stellar_rpc::{
    current_unix_secs, HorizonMarketDataClient, SorobanExecutionAdapter, StellarTestnetConfig,
};

struct UiReadOnlySigner;

impl TransactionSigner for UiReadOnlySigner {
    fn signer_id(&self) -> &str {
        "ui-simulation-readonly"
    }

    fn sign(
        &self,
        _network: &str,
        _unsigned_xdr: &[u8],
    ) -> Result<SignedTransaction, ExecutionError> {
        Err(ExecutionError::LiveSigningDisabled)
    }
}

#[derive(Debug, Deserialize)]
struct SimulateOpportunityRequest {
    candidate_id: String,
    amount: Option<u128>,
}

#[derive(Debug, Deserialize)]
struct DepositRequest {
    asset: String,
    amount: u128,
}

#[derive(Debug, Deserialize)]
struct FundTestnetRequest {
    account_id: String,
}

#[derive(Debug, Deserialize)]
struct InitiateTradeRequest {
    funding_source: String,
    asset: String,
    output_asset: String,
    amount: u128,
    strategy_id: String,
    max_slippage_bps: Option<u32>,
    min_profit: Option<i128>,
    execute_live: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct CreatePortfolioRequest {
    id: String,
    label: String,
    account_id: Option<String>,
    initial_xlm: Option<u128>,
    initial_usdc: Option<u128>,
}

#[derive(Debug, Deserialize)]
struct SelectPortfolioRequest {
    id: String,
}

pub fn serve_dashboard(
    bind_addr: &str,
    state: Arc<Mutex<ControlPlaneState>>,
    tracked_assets: Vec<AssetId>,
) -> std::io::Result<()> {
    let listener = TcpListener::bind(bind_addr)?;
    println!("Meridian API & dashboard listening on http://{bind_addr}");
    println!("  HTML dashboard: http://{bind_addr}/");
    println!("  JSON status:    http://{bind_addr}/api/status");
    println!("  Strategies:     POST http://{bind_addr}/api/strategies");
    println!("  Portfolios:     POST http://{bind_addr}/api/portfolios");
    println!("  Risk policy:    POST http://{bind_addr}/api/risk-policy");
    println!("  Kill switch:    POST http://{bind_addr}/api/kill-switch/on | /off");

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let state_ref = Arc::clone(&state);
                let assets_ref = tracked_assets.clone();
                std::thread::spawn(move || {
                    let _ = handle_connection(stream, &state_ref, &assets_ref);
                });
            }
            Err(err) => {
                eprintln!("HTTP accept error: {err}");
            }
        }
    }
    Ok(())
}

fn handle_connection(
    mut stream: TcpStream,
    state: &Arc<Mutex<ControlPlaneState>>,
    tracked_assets: &[AssetId],
) -> std::io::Result<()> {
    let mut raw = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let header_end;

    loop {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        raw.extend_from_slice(&chunk[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if raw.len() > 64 * 1024 {
            return Ok(());
        }
    }

    let headers_str = String::from_utf8_lossy(&raw[..header_end]).into_owned();
    let content_length = headers_str
        .lines()
        .find_map(|line| {
            let (k, v) = line.split_once(':')?;
            if k.trim().eq_ignore_ascii_case("content-length") {
                v.trim().parse::<usize>().ok()
            } else {
                None
            }
        })
        .unwrap_or(0)
        .min(1024 * 1024);

    while raw.len() < header_end + content_length {
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&chunk[..n]);
    }

    let first_line = headers_str.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/");
    let body_end = (header_end + content_length).min(raw.len());
    let body = String::from_utf8_lossy(&raw[header_end..body_end]);

    let response = route_request(method, path, &body, state, tracked_assets);
    stream.write_all(response.as_bytes())?;
    stream.flush()
}

pub fn route_request(
    method: &str,
    path: &str,
    body: &str,
    state: &Arc<Mutex<ControlPlaneState>>,
    tracked_assets: &[AssetId],
) -> String {
    if method == "OPTIONS" {
        return http_response(204, "No Content", "text/plain", "");
    }

    match (method, path) {
        ("GET", "/health") => http_response(200, "OK", "application/json", r#"{"status":"ok"}"#),
        ("GET", "/") => {
            let guard = state.lock().expect("control plane lock poisoned");
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let html = render_dashboard_html(&snap);
            http_response(200, "OK", "text/html; charset=utf-8", &html)
        }
        ("GET", "/api/status") | ("GET", "/api/dashboard") => {
            let guard = state.lock().expect("control plane lock poisoned");
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let json = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".into());
            http_response(200, "OK", "application/json", &json)
        }
        ("POST", "/api/kill-switch/on") => {
            let mut guard = state.lock().expect("control plane lock poisoned");
            guard.set_kill_switch(true);
            if should_notify(guard.notification_settings(), "safety") {
                dispatch_notification(
                    &mut guard,
                    "safety",
                    "Emergency Stop Activated",
                    "All automated trading and opportunity evaluation has been halted.",
                );
            }
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let json = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".into());
            http_response(200, "OK", "application/json", &json)
        }
        ("POST", "/api/kill-switch/off") => {
            let mut guard = state.lock().expect("control plane lock poisoned");
            guard.set_kill_switch(false);
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let json = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".into());
            http_response(200, "OK", "application/json", &json)
        }
        ("POST", "/api/strategies") => {
            let spec: CustomStrategySpec = match serde_json::from_str(body) {
                Ok(s) => s,
                Err(err) => {
                    return json_error(
                        400,
                        "Bad Request",
                        &format!("invalid strategy JSON: {err}"),
                    );
                }
            };
            let custom = match CustomStrategy::new(spec) {
                Ok(c) => c,
                Err(err) => return json_error(400, "Bad Request", &err.to_string()),
            };
            let mut guard = state.lock().expect("control plane lock poisoned");
            match guard.register_strategy(Box::new(custom)) {
                Ok(desc) => {
                    let json = serde_json::to_string_pretty(&desc).unwrap_or_else(|_| "{}".into());
                    http_response(201, "Created", "application/json", &json)
                }
                Err(err) => json_error(400, "Bad Request", &err.to_string()),
            }
        }
        ("POST", "/api/portfolios") => {
            let req: CreatePortfolioRequest = match serde_json::from_str(body) {
                Ok(r) => r,
                Err(err) => {
                    return json_error(
                        400,
                        "Bad Request",
                        &format!("invalid portfolio JSON: {err}"),
                    );
                }
            };

            let mut balances = BTreeMap::new();
            let account_id = req
                .account_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);

            if let Some(acct) = &account_id {
                let horizon = HorizonMarketDataClient::new(StellarTestnetConfig::default());
                match horizon.fetch_account_balances(acct) {
                    Ok(synced) => balances = synced,
                    Err(err) => {
                        return json_error(
                            400,
                            "Bad Request",
                            &format!("Horizon balance sync failed for {acct}: {err}"),
                        );
                    }
                }
            } else {
                balances.insert(AssetId::new("XLM"), req.initial_xlm.unwrap_or(40_000));
                balances.insert(AssetId::new("USDC"), req.initial_usdc.unwrap_or(20_000));
            }

            let policy = PortfolioRiskPolicy {
                max_total_exposure: 100_000_000_000,
                default_asset_exposure: Some(50_000_000_000),
                max_asset_exposure: BTreeMap::new(),
                max_strategy_exposure: BTreeMap::new(),
                max_concurrent_reservations: 10,
                max_daily_drawdown: 10_000_000_000,
                reservation_ttl_secs: 60,
            };
            let cap_mgr = match CapitalManager::new(policy, balances) {
                Ok(m) => m,
                Err(err) => return json_error(400, "Bad Request", &err.to_string()),
            };

            let mut guard = state.lock().expect("control plane lock poisoned");
            if let Err(err) = guard.upsert_portfolio(req.id, req.label, account_id, cap_mgr, true) {
                return json_error(400, "Bad Request", &err.to_string());
            }
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let json = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".into());
            http_response(201, "Created", "application/json", &json)
        }
        ("POST", "/api/portfolios/select") => {
            let req: SelectPortfolioRequest = match serde_json::from_str(body) {
                Ok(r) => r,
                Err(err) => return json_error(400, "Bad Request", &err.to_string()),
            };
            let mut guard = state.lock().expect("control plane lock poisoned");
            if let Err(err) = guard.select_portfolio(&req.id) {
                return json_error(404, "Not Found", &err.to_string());
            }
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let json = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".into());
            http_response(200, "OK", "application/json", &json)
        }
        ("POST", "/api/portfolios/disconnect") => {
            let mut guard = state.lock().expect("control plane lock poisoned");
            guard.disconnect_active_wallet();
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let json = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".into());
            http_response(200, "OK", "application/json", &json)
        }
        ("POST", "/api/portfolios/deposit") => {
            let req: DepositRequest = match serde_json::from_str(body) {
                Ok(r) => r,
                Err(err) => return json_error(400, "Bad Request", &err.to_string()),
            };
            let mut guard = state.lock().expect("control plane lock poisoned");
            if let Err(err) =
                guard.deposit_to_active_portfolio(AssetId::new(req.asset.trim()), req.amount)
            {
                return json_error(400, "Bad Request", &err.to_string());
            }
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let json = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".into());
            http_response(200, "OK", "application/json", &json)
        }
        ("POST", "/api/portfolios/withdraw") => {
            let req: DepositRequest = match serde_json::from_str(body) {
                Ok(r) => r,
                Err(err) => return json_error(400, "Bad Request", &err.to_string()),
            };
            let mut guard = state.lock().expect("control plane lock poisoned");
            if let Err(err) =
                guard.withdraw_from_active_portfolio(AssetId::new(req.asset.trim()), req.amount)
            {
                return json_error(400, "Bad Request", &err.to_string());
            }
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let json = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".into());
            http_response(200, "OK", "application/json", &json)
        }
        ("POST", "/api/wallets/fund-testnet") => {
            let req: FundTestnetRequest = match serde_json::from_str(body) {
                Ok(r) => r,
                Err(err) => return json_error(400, "Bad Request", &err.to_string()),
            };
            let horizon = HorizonMarketDataClient::new(StellarTestnetConfig::default());
            match horizon.fund_testnet_account(req.account_id.trim()) {
                Ok(tx_hash) => {
                    let payload = serde_json::json!({
                        "status": "funded",
                        "account_id": req.account_id.trim(),
                        "tx_hash": tx_hash,
                    });
                    let json =
                        serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into());
                    http_response(200, "OK", "application/json", &json)
                }
                Err(err) => json_error(400, "Bad Request", &err),
            }
        }
        ("POST", "/api/trades/initiate") => {
            let req: InitiateTradeRequest = match serde_json::from_str(body) {
                Ok(r) => r,
                Err(err) => return json_error(400, "Bad Request", &err.to_string()),
            };
            if req.amount == 0 {
                return json_error(400, "Bad Request", "commit amount must be positive");
            }
            let mut guard = state.lock().expect("control plane lock poisoned");
            let now = current_unix_secs();
            let snap = guard.dashboard_snapshot(now, tracked_assets);
            let asset = AssetId::new(req.asset.trim());

            if req.funding_source == "deposit" {
                if let Err(err) = guard.deduct_vault_deposit(&asset, req.amount) {
                    return json_error(400, "Bad Request", &err.to_string());
                }
            }

            let res = match guard.capital_manager_mut().reserve(
                &format!("trade-{now}-{}", req.strategy_id),
                &req.strategy_id,
                &asset,
                req.amount,
                now,
            ) {
                Ok(r) => r,
                Err(err) => return json_error(400, "Bad Request", &err.to_string()),
            };

            let min_profit = req.min_profit.unwrap_or(10).max(1);
            let slippage_note = req.max_slippage_bps.unwrap_or(50);
            let candidate = meridian_core::OpportunityCandidate {
                id: format!("trade-{now}-{}-{}", req.strategy_id, slippage_note),
                strategy_id: req.strategy_id,
                domain: meridian_core::ExecutionDomain::new("stellar-testnet"),
                input_asset: asset,
                output_asset: AssetId::new(req.output_asset.trim()),
                expected_gross_profit: min_profit + 10,
                estimated_costs: 10,
                observed_at_unix: now,
                confidence: Some(0.95),
            };

            let execute_live = req.execute_live.unwrap_or(false);
            if execute_live && std::env::var("MERIDIAN_STELLAR_SECRET_KEY").is_err() {
                let _ = guard.capital_manager_mut().release(&res.reservation_id);
                return json_error(
                    400,
                    "Bad Request",
                    "Set MERIDIAN_STELLAR_SECRET_KEY on the backend before submitting live Testnet transactions.",
                );
            }

            let exec_policy = ExecutionPolicy {
                signing: SigningPolicy {
                    live_signing_enabled: execute_live,
                    allowed_networks: ["stellar-testnet".into()].into_iter().collect(),
                    allowed_contracts: ["SDEX_PATH_PAYMENT".into(), "C_SOROSWAP_ROUTER".into()]
                        .into_iter()
                        .collect(),
                    max_fee_stroops: 50_000,
                    max_retries: 1,
                    require_simulation: true,
                },
                min_simulated_net_profit: 1,
            };
            let mut coordinator = match ExecutionCoordinator::new(exec_policy) {
                Ok(c) => c,
                Err(err) => return json_error(500, "Internal Server Error", &err.to_string()),
            };
            let mut adapter = SorobanExecutionAdapter::new(StellarTestnetConfig::default());
            if let Some(acct) = snap
                .portfolios
                .iter()
                .find(|p| p.active)
                .and_then(|p| p.account_id.clone())
            {
                adapter = adapter.with_source_account(acct);
            }
            if execute_live {
                adapter = adapter.with_live_submit(true);
            }

            let exec_req = ExecutionRequest {
                idempotency_key: format!("ui-trade-{now}"),
                reservation_id: res.reservation_id,
                candidate,
                network: "stellar-testnet".into(),
                target_contract: "SDEX_PATH_PAYMENT".into(),
                max_fee_stroops: 50_000,
                mode: if execute_live {
                    ExecutionMode::Live
                } else {
                    ExecutionMode::Simulation
                },
                kill_switch_active: snap.kill_switch_active,
            };

            let env_signer = crate::signer::EnvSecretSigner::new("MERIDIAN_STELLAR_SECRET_KEY");
            let signer_ref: &dyn TransactionSigner = if execute_live {
                &env_signer
            } else {
                &UiReadOnlySigner
            };

            match coordinator.execute(exec_req, &adapter, signer_ref, guard.capital_manager_mut()) {
                Ok(rec) => {
                    guard.record_execution(rec.clone());
                    if should_notify(guard.notification_settings(), "trade") {
                        let title = if rec.tx_hash.is_some() {
                            "Live Testnet Transaction Settled"
                        } else {
                            "Trade Initiated & Simulated"
                        };
                        let msg = match &rec.tx_hash {
                            Some(hash) => format!(
                                "Candidate {} settled on Stellar Testnet (tx: {}).",
                                rec.candidate_id, hash
                            ),
                            None => format!(
                                "Candidate {} simulated (net profit: +{} units).",
                                rec.candidate_id, rec.net_profit
                            ),
                        };
                        dispatch_notification(&mut guard, "trade", title, &msg);
                    }
                    let json = serde_json::to_string_pretty(&rec).unwrap_or_else(|_| "{}".into());
                    http_response(201, "Created", "application/json", &json)
                }
                Err(err) => json_error(400, "Bad Request", &err.to_string()),
            }
        }
        ("POST", "/api/profile") => {
            let profile: UserProfile = match serde_json::from_str(body) {
                Ok(p) => p,
                Err(err) => return json_error(400, "Bad Request", &err.to_string()),
            };
            let mut guard = state.lock().expect("control plane lock poisoned");
            if let Err(err) = guard.update_user_profile(profile) {
                return json_error(400, "Bad Request", &err.to_string());
            }
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let json = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".into());
            http_response(200, "OK", "application/json", &json)
        }
        ("POST", "/api/profile/signout") => {
            let mut guard = state.lock().expect("control plane lock poisoned");
            guard.sign_out_profile();
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let json = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".into());
            http_response(200, "OK", "application/json", &json)
        }
        ("POST", "/api/notifications/settings") => {
            let settings: NotificationSettings = match serde_json::from_str(body) {
                Ok(s) => s,
                Err(err) => return json_error(400, "Bad Request", &err.to_string()),
            };
            let mut guard = state.lock().expect("control plane lock poisoned");
            guard.update_notification_settings(settings);
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let json = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".into());
            http_response(200, "OK", "application/json", &json)
        }
        ("POST", "/api/notifications/read-all") => {
            let mut guard = state.lock().expect("control plane lock poisoned");
            guard.mark_all_notifications_read();
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let json = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".into());
            http_response(200, "OK", "application/json", &json)
        }
        ("POST", "/api/notifications/test") => {
            let mut guard = state.lock().expect("control plane lock poisoned");
            let delivered = dispatch_notification(
                &mut guard,
                "system",
                "Test Alert from Meridian",
                "Your notification channels are connected and synced.",
            );
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let payload = serde_json::json!({
                "delivered_channels": delivered,
                "snapshot": snap,
            });
            let json = serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".into());
            http_response(200, "OK", "application/json", &json)
        }
        ("POST", "/api/risk-policy") => {
            let policy: RiskPolicy = match serde_json::from_str(body) {
                Ok(p) => p,
                Err(err) => return json_error(400, "Bad Request", &err.to_string()),
            };
            let mut guard = state.lock().expect("control plane lock poisoned");
            if let Err(err) = guard.update_risk_policy(policy) {
                return json_error(400, "Bad Request", &err.to_string());
            }
            let snap = guard.dashboard_snapshot(current_unix_secs(), tracked_assets);
            let json = serde_json::to_string_pretty(&snap).unwrap_or_else(|_| "{}".into());
            http_response(200, "OK", "application/json", &json)
        }
        ("POST", "/api/opportunities/simulate") => {
            let req: SimulateOpportunityRequest = match serde_json::from_str(body) {
                Ok(r) => r,
                Err(err) => return json_error(400, "Bad Request", &err.to_string()),
            };
            let mut guard = state.lock().expect("control plane lock poisoned");
            let now = current_unix_secs();
            let snap = guard.dashboard_snapshot(now, tracked_assets);
            let Some(candidate) = snap
                .recent_reports
                .iter()
                .rev()
                .flat_map(|r| r.approved.iter())
                .map(|a| &a.candidate)
                .find(|c| c.id == req.candidate_id)
                .cloned()
            else {
                return json_error(
                    404,
                    "Not Found",
                    &format!("opportunity not found: {}", req.candidate_id),
                );
            };

            let reserve_amount = req.amount.unwrap_or(5_000);
            let res = match guard.capital_manager_mut().reserve(
                &format!("ui-sim-{now}-{}", candidate.id),
                &candidate.strategy_id,
                &candidate.input_asset,
                reserve_amount,
                now,
            ) {
                Ok(r) => r,
                Err(err) => return json_error(400, "Bad Request", &err.to_string()),
            };

            let exec_policy = ExecutionPolicy {
                signing: SigningPolicy {
                    live_signing_enabled: false,
                    allowed_networks: ["stellar-testnet".into()].into_iter().collect(),
                    allowed_contracts: ["SDEX_PATH_PAYMENT".into(), "C_SOROSWAP_ROUTER".into()]
                        .into_iter()
                        .collect(),
                    max_fee_stroops: 50_000,
                    max_retries: 1,
                    require_simulation: true,
                },
                min_simulated_net_profit: 1,
            };
            let mut coordinator = match ExecutionCoordinator::new(exec_policy) {
                Ok(c) => c,
                Err(err) => return json_error(500, "Internal Server Error", &err.to_string()),
            };
            let mut adapter = SorobanExecutionAdapter::new(StellarTestnetConfig::default());
            if let Some(acct) = snap
                .portfolios
                .iter()
                .find(|p| p.active)
                .and_then(|p| p.account_id.clone())
            {
                adapter = adapter.with_source_account(acct);
            }

            let exec_req = ExecutionRequest {
                idempotency_key: format!("ui-sim-{now}-{}", candidate.id),
                reservation_id: res.reservation_id,
                candidate,
                network: "stellar-testnet".into(),
                target_contract: "SDEX_PATH_PAYMENT".into(),
                max_fee_stroops: 50_000,
                mode: ExecutionMode::Simulation,
                kill_switch_active: snap.kill_switch_active,
            };

            match coordinator.execute(
                exec_req,
                &adapter,
                &UiReadOnlySigner,
                guard.capital_manager_mut(),
            ) {
                Ok(rec) => {
                    guard.record_execution(rec.clone());
                    let json = serde_json::to_string_pretty(&rec).unwrap_or_else(|_| "{}".into());
                    http_response(200, "OK", "application/json", &json)
                }
                Err(err) => json_error(400, "Bad Request", &err.to_string()),
            }
        }
        ("POST", p) if p.starts_with("/api/strategies/") => {
            let rest = p.trim_start_matches("/api/strategies/");
            let (id, enabled) = if let Some(id) = rest.strip_suffix("/enable") {
                (id, true)
            } else if let Some(id) = rest.strip_suffix("/disable") {
                (id, false)
            } else {
                return json_error(404, "Not Found", "not_found");
            };
            let mut guard = state.lock().expect("control plane lock poisoned");
            match guard.set_strategy_enabled(id, enabled) {
                Ok(desc) => {
                    let json = serde_json::to_string_pretty(&desc).unwrap_or_else(|_| "{}".into());
                    http_response(200, "OK", "application/json", &json)
                }
                Err(err) => json_error(404, "Not Found", &err.to_string()),
            }
        }
        _ => json_error(404, "Not Found", "not_found"),
    }
}

fn json_error(status: u16, reason: &str, msg: &str) -> String {
    let body = serde_json::json!({ "error": msg }).to_string();
    http_response(status, reason, "application/json", &body)
}

fn http_response(status: u16, reason: &str, content_type: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[cfg(test)]
mod tests {
    use meridian_core::{CapitalManager, PortfolioRiskPolicy, RiskPolicy, StrategyRegistry};

    use super::*;

    fn test_state() -> Arc<Mutex<ControlPlaneState>> {
        let registry = StrategyRegistry::new();
        let cap_policy = PortfolioRiskPolicy {
            max_total_exposure: 50_000,
            default_asset_exposure: Some(25_000),
            max_asset_exposure: BTreeMap::new(),
            max_strategy_exposure: BTreeMap::new(),
            max_concurrent_reservations: 4,
            max_daily_drawdown: 2_000,
            reservation_ttl_secs: 60,
        };
        let mut balances = BTreeMap::new();
        balances.insert(AssetId::new("XLM"), 10_000);
        let cap_mgr = CapitalManager::new(cap_policy, balances).unwrap();

        Arc::new(Mutex::new(ControlPlaneState::new(
            registry,
            cap_mgr,
            RiskPolicy::default(),
        )))
    }

    #[test]
    fn serves_html_dashboard_json_status_and_post_mutations() {
        let state = test_state();
        let assets = vec![AssetId::new("XLM")];

        let html_resp = route_request("GET", "/", "", &state, &assets);
        assert!(html_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(html_resp.contains("Meridian Control Plane"));

        let json_resp = route_request("GET", "/api/status", "", &state, &assets);
        assert!(json_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(json_resp.contains("\"execution_mode\": \"paper\""));

        let create_strat = route_request(
            "POST",
            "/api/strategies",
            r#"{"id":"ui-strat","name":"UI Strat","version":"0.1.0","enabled":true,"allowed_network":"stellar-testnet","allowed_venues":["soroswap"],"base_asset":"XLM","quote_asset":"USDC","estimated_gas_cost":5,"rule":{"type":"price_threshold","min_price_scaled":80000,"max_price_scaled":200000,"trade_notional":5000,"expected_edge_bps":50}}"#,
            &state,
            &assets,
        );
        assert!(create_strat.starts_with("HTTP/1.1 201 Created"));

        let create_port = route_request(
            "POST",
            "/api/portfolios",
            r#"{"id":"desk-2","label":"Desk 2","initial_xlm":90000,"initial_usdc":10000}"#,
            &state,
            &assets,
        );
        assert!(create_port.starts_with("HTTP/1.1 201 Created"));
        assert!(create_port.contains("\"active_portfolio_id\": \"desk-2\""));

        let ks_on = route_request("POST", "/api/kill-switch/on", "", &state, &assets);
        assert!(ks_on.contains("\"kill_switch_active\": true"));

        let not_found = route_request("GET", "/missing", "", &state, &assets);
        assert!(not_found.starts_with("HTTP/1.1 404 Not Found"));
    }
}
