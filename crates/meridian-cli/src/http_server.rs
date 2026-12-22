use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use meridian_core::{render_dashboard_html, AssetId, ControlPlaneState};

use crate::stellar_rpc::current_unix_secs;

pub fn serve_dashboard(
    bind_addr: &str,
    state: Arc<Mutex<ControlPlaneState>>,
    tracked_assets: Vec<AssetId>,
) -> std::io::Result<()> {
    let listener = TcpListener::bind(bind_addr)?;
    println!("Meridian dashboard listening on http://{bind_addr}");
    println!("  HTML dashboard: http://{bind_addr}/");
    println!("  JSON status:    http://{bind_addr}/api/status");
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
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf)?;
    if n == 0 {
        return Ok(());
    }
    let request = String::from_utf8_lossy(&buf[..n]);
    let first_line = request.lines().next().unwrap_or("");
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/");

    let response = route_request(method, path, state, tracked_assets);
    stream.write_all(response.as_bytes())?;
    stream.flush()
}

pub fn route_request(
    method: &str,
    path: &str,
    state: &Arc<Mutex<ControlPlaneState>>,
    tracked_assets: &[AssetId],
) -> String {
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
        ("POST", p) if p.starts_with("/api/strategies/") => {
            let rest = p.trim_start_matches("/api/strategies/");
            let (id, enabled) = if let Some(id) = rest.strip_suffix("/enable") {
                (id, true)
            } else if let Some(id) = rest.strip_suffix("/disable") {
                (id, false)
            } else {
                return http_response(
                    404,
                    "Not Found",
                    "application/json",
                    r#"{"error":"not_found"}"#,
                );
            };
            let mut guard = state.lock().expect("control plane lock poisoned");
            match guard.set_strategy_enabled(id, enabled) {
                Ok(desc) => {
                    let json = serde_json::to_string_pretty(&desc).unwrap_or_else(|_| "{}".into());
                    http_response(200, "OK", "application/json", &json)
                }
                Err(err) => http_response(
                    404,
                    "Not Found",
                    "application/json",
                    &format!(r#"{{"error":"{}"}}"#, err),
                ),
            }
        }
        _ => http_response(
            404,
            "Not Found",
            "application/json",
            r#"{"error":"not_found"}"#,
        ),
    }
}

fn http_response(status: u16, reason: &str, content_type: &str, body: &str) -> String {
    format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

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
    fn serves_html_dashboard_and_json_status_endpoints() {
        let state = test_state();
        let assets = vec![AssetId::new("XLM")];

        let html_resp = route_request("GET", "/", &state, &assets);
        assert!(html_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(html_resp.contains("Meridian Control Plane"));

        let json_resp = route_request("GET", "/api/status", &state, &assets);
        assert!(json_resp.starts_with("HTTP/1.1 200 OK"));
        assert!(json_resp.contains("\"execution_mode\": \"paper\""));

        let ks_on = route_request("POST", "/api/kill-switch/on", &state, &assets);
        assert!(ks_on.contains("\"kill_switch_active\": true"));

        let not_found = route_request("GET", "/missing", &state, &assets);
        assert!(not_found.starts_with("HTTP/1.1 404 Not Found"));
    }
}
