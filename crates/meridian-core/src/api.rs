use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::capital::{CapitalError, CapitalManager};
use crate::execution::ExecutionRecord;
use crate::market_data::{SourceHealth, SourceId};
use crate::model::AssetId;
use crate::paper_trading::PaperLedger;
use crate::pipeline::PipelineReport;
use crate::risk::{ExecutionMode, RiskPolicy};
use crate::strategy::{StrategyDescriptor, StrategyError, StrategyRegistry};

const MAX_AUDIT_HISTORY: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetBalanceView {
    pub asset: AssetId,
    pub available: u128,
    pub reserved: u128,
    pub total: u128,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortfolioRiskView {
    pub max_total_exposure: u128,
    pub total_reserved: u128,
    pub active_reservations: usize,
    pub max_concurrent_reservations: usize,
    pub realized_daily_pnl: i128,
    pub max_daily_drawdown: i128,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DashboardSnapshot {
    pub generated_at_unix: u64,
    pub kill_switch_active: bool,
    pub execution_mode: ExecutionMode,
    pub strategies: Vec<StrategyDescriptor>,
    pub balances: Vec<AssetBalanceView>,
    pub portfolio_risk: PortfolioRiskView,
    pub trade_risk_policy: RiskPolicy,
    pub sources: Vec<SourceHealth>,
    pub recent_reports: Vec<PipelineReport>,
    pub recent_executions: Vec<ExecutionRecord>,
    pub paper_pnl_total: i128,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ControlPlaneError {
    #[error(transparent)]
    Strategy(#[from] StrategyError),
    #[error(transparent)]
    Capital(#[from] CapitalError),
    #[error("invalid control-plane request: {0}")]
    InvalidRequest(String),
}

/// Control-plane state backing the API and monitoring dashboard for strategy
/// settings, balances, risk controls, and execution/pipeline telemetry.
pub struct ControlPlaneState {
    registry: StrategyRegistry,
    capital_manager: CapitalManager,
    risk_policy: RiskPolicy,
    execution_mode: ExecutionMode,
    kill_switch_active: bool,
    sources: BTreeMap<SourceId, SourceHealth>,
    recent_reports: VecDeque<PipelineReport>,
    recent_executions: VecDeque<ExecutionRecord>,
    paper_ledger: PaperLedger,
}

impl ControlPlaneState {
    pub fn new(
        registry: StrategyRegistry,
        capital_manager: CapitalManager,
        risk_policy: RiskPolicy,
    ) -> Self {
        Self {
            registry,
            capital_manager,
            risk_policy,
            execution_mode: ExecutionMode::Paper,
            kill_switch_active: false,
            sources: BTreeMap::new(),
            recent_reports: VecDeque::with_capacity(MAX_AUDIT_HISTORY),
            recent_executions: VecDeque::with_capacity(MAX_AUDIT_HISTORY),
            paper_ledger: PaperLedger::new(),
        }
    }

    pub fn list_strategies(&self) -> Vec<StrategyDescriptor> {
        self.registry.descriptors()
    }

    pub fn set_strategy_enabled(
        &mut self,
        strategy_id: &str,
        enabled: bool,
    ) -> Result<StrategyDescriptor, ControlPlaneError> {
        self.registry.set_enabled(strategy_id, enabled)?;
        self.registry
            .descriptors()
            .into_iter()
            .find(|d| d.id == strategy_id)
            .ok_or_else(|| StrategyError::NotFound(strategy_id.to_string()).into())
    }

    pub fn get_risk_policy(&self) -> &RiskPolicy {
        &self.risk_policy
    }

    pub fn update_risk_policy(&mut self, policy: RiskPolicy) -> Result<(), ControlPlaneError> {
        if policy.max_trade_notional < 0 || policy.max_daily_loss < 0 {
            return Err(ControlPlaneError::InvalidRequest(
                "max_trade_notional and max_daily_loss must be non-negative".into(),
            ));
        }
        self.risk_policy = policy;
        Ok(())
    }

    pub fn set_kill_switch(&mut self, active: bool) {
        self.kill_switch_active = active;
    }

    pub fn is_kill_switch_active(&self) -> bool {
        self.kill_switch_active
    }

    pub fn set_execution_mode(&mut self, mode: ExecutionMode) {
        self.execution_mode = mode;
    }

    pub fn execution_mode(&self) -> ExecutionMode {
        self.execution_mode
    }

    pub fn list_balances(&self, assets: &[AssetId]) -> Vec<AssetBalanceView> {
        assets
            .iter()
            .map(|asset| {
                let available = self.capital_manager.available_balance(asset);
                let reserved = self.capital_manager.asset_reserved(asset);
                AssetBalanceView {
                    asset: asset.clone(),
                    available,
                    reserved,
                    total: available.saturating_add(reserved),
                }
            })
            .collect()
    }

    pub fn portfolio_risk_summary(&self) -> PortfolioRiskView {
        let policy = self.capital_manager.policy();
        PortfolioRiskView {
            max_total_exposure: policy.max_total_exposure,
            total_reserved: self.capital_manager.total_reserved(),
            active_reservations: self.capital_manager.active_reservations_count(),
            max_concurrent_reservations: policy.max_concurrent_reservations,
            realized_daily_pnl: self.capital_manager.realized_daily_pnl(),
            max_daily_drawdown: policy.max_daily_drawdown,
        }
    }

    pub fn upsert_source_health(&mut self, health: SourceHealth) {
        self.sources.insert(health.source_id.clone(), health);
    }

    pub fn record_pipeline_report(&mut self, report: PipelineReport) {
        if report.mode != ExecutionMode::Live {
            let _ = self
                .paper_ledger
                .record_report(&report, self.risk_policy.max_trade_notional);
        }
        if self.recent_reports.len() == MAX_AUDIT_HISTORY {
            self.recent_reports.pop_front();
        }
        self.recent_reports.push_back(report);
    }

    pub fn record_execution(&mut self, record: ExecutionRecord) {
        if self.recent_executions.len() == MAX_AUDIT_HISTORY {
            self.recent_executions.pop_front();
        }
        self.recent_executions.push_back(record);
    }

    pub fn dashboard_snapshot(
        &self,
        generated_at_unix: u64,
        tracked_assets: &[AssetId],
    ) -> DashboardSnapshot {
        DashboardSnapshot {
            generated_at_unix,
            kill_switch_active: self.kill_switch_active,
            execution_mode: self.execution_mode,
            strategies: self.list_strategies(),
            balances: self.list_balances(tracked_assets),
            portfolio_risk: self.portfolio_risk_summary(),
            trade_risk_policy: self.risk_policy.clone(),
            sources: self.sources.values().cloned().collect(),
            recent_reports: self.recent_reports.iter().cloned().collect(),
            recent_executions: self.recent_executions.iter().cloned().collect(),
            paper_pnl_total: self.paper_ledger.total_paper_pnl(),
        }
    }
}

/// Renders a self-contained HTML monitoring dashboard from a `DashboardSnapshot`.
pub fn render_dashboard_html(snapshot: &DashboardSnapshot) -> String {
    let ks_label = if snapshot.kill_switch_active {
        "ACTIVE (HALTED)"
    } else {
        "DISARMED"
    };

    let strategy_rows: String = snapshot
        .strategies
        .iter()
        .map(|s| {
            format!(
                "<tr><td>{}</td><td>{}</td><td>{:?}</td><td>{}</td></tr>",
                escape_html(&s.id),
                escape_html(&s.name),
                s.kind,
                if s.enabled { "enabled" } else { "disabled" }
            )
        })
        .collect();

    let balance_rows: String = snapshot
        .balances
        .iter()
        .map(|b| {
            format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape_html(b.asset.as_str()),
                b.available,
                b.reserved,
                b.total
            )
        })
        .collect();

    format!(
        "<!DOCTYPE html>
<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<title>Meridian — Monitoring &amp; Risk Dashboard</title>
<style>
body {{ font-family: system-ui, sans-serif; background: #0f172a; color: #e2e8f0; margin: 24px; }}
.grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(320px, 1fr)); gap: 16px; }}
.card {{ background: #1e293b; border-radius: 8px; padding: 16px; }}
table {{ width: 100%; border-collapse: collapse; font-size: 14px; }}
th, td {{ text-align: left; padding: 6px 8px; border-bottom: 1px solid #334155; }}
</style>
</head>
<body>
<h1>Meridian Control Plane</h1>
<p>Mode: <strong>{:?}</strong> | Kill Switch: <strong>{}</strong> | Generated: {}</p>
<div class=\"grid\">
  <div class=\"card\">
    <h2>Strategies</h2>
    <table><thead><tr><th>ID</th><th>Name</th><th>Kind</th><th>State</th></tr></thead><tbody>{}</tbody></table>
  </div>
  <div class=\"card\">
    <h2>Balances</h2>
    <table><thead><tr><th>Asset</th><th>Available</th><th>Reserved</th><th>Total</th></tr></thead><tbody>{}</tbody></table>
  </div>
  <div class=\"card\">
    <h2>Portfolio Risk</h2>
    <p>Exposure: {} / {}</p>
    <p>Active Reservations: {} / {}</p>
    <p>Realized Daily PnL: {} (Max Drawdown: {})</p>
    <p>Paper PnL Total: {}</p>
  </div>
</div>
</body>
</html>",
        snapshot.execution_mode,
        ks_label,
        snapshot.generated_at_unix,
        strategy_rows,
        balance_rows,
        snapshot.portfolio_risk.total_reserved,
        snapshot.portfolio_risk.max_total_exposure,
        snapshot.portfolio_risk.active_reservations,
        snapshot.portfolio_risk.max_concurrent_reservations,
        snapshot.portfolio_risk.realized_daily_pnl,
        snapshot.portfolio_risk.max_daily_drawdown,
        snapshot.paper_pnl_total,
    )
}

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capital::PortfolioRiskPolicy;
    use crate::market_data::{MarketDataSnapshot, SourceStatus};
    use crate::strategy::{OpportunityCandidate, Strategy, StrategyError, StrategyKind};

    struct StubStrategy(&'static str);

    impl Strategy for StubStrategy {
        fn descriptor(&self) -> StrategyDescriptor {
            StrategyDescriptor {
                id: self.0.into(),
                name: "Stub".into(),
                version: "0.1.0".into(),
                kind: StrategyKind::SpotArbitrage,
                enabled: true,
            }
        }

        fn evaluate(
            &self,
            _snapshot: &MarketDataSnapshot,
        ) -> Result<Vec<OpportunityCandidate>, StrategyError> {
            Ok(Vec::new())
        }
    }

    fn setup_state() -> ControlPlaneState {
        let mut registry = StrategyRegistry::new();
        registry
            .register(Box::new(StubStrategy("spot-arb")))
            .unwrap();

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
        balances.insert(AssetId::new("XLM"), 40_000);
        let cap_mgr = CapitalManager::new(cap_policy, balances).unwrap();

        ControlPlaneState::new(registry, cap_mgr, RiskPolicy::default())
    }

    #[test]
    fn manages_strategy_settings_risk_and_dashboard_snapshot() {
        let mut state = setup_state();

        let updated = state.set_strategy_enabled("spot-arb", false).unwrap();
        assert!(!updated.enabled);

        state.set_kill_switch(true);
        assert!(state.is_kill_switch_active());

        state.upsert_source_health(SourceHealth {
            source_id: SourceId("horizon-testnet".into()),
            status: SourceStatus::Healthy,
            checked_at_unix: 100,
            last_success_at_unix: Some(100),
            detail: None,
        });

        let snap = state.dashboard_snapshot(105, &[AssetId::new("XLM")]);
        assert!(snap.kill_switch_active);
        assert_eq!(snap.strategies.len(), 1);
        assert!(!snap.strategies[0].enabled);
        assert_eq!(snap.balances[0].available, 40_000);
        assert_eq!(snap.sources.len(), 1);

        let html = render_dashboard_html(&snap);
        assert!(html.contains("Meridian Control Plane"));
        assert!(html.contains("ACTIVE (HALTED)"));
        assert!(html.contains("spot-arb"));
    }

    #[test]
    fn rejects_negative_risk_policy_limits() {
        let mut state = setup_state();
        let bad = RiskPolicy {
            max_trade_notional: -1,
            ..Default::default()
        };
        assert!(matches!(
            state.update_risk_policy(bad),
            Err(ControlPlaneError::InvalidRequest(_))
        ));
    }
}
