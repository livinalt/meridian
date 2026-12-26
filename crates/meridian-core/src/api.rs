use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::advisory::AdvisorySignal;
use crate::capital::{CapitalError, CapitalManager, CapitalReservation};
use crate::execution::{ExecutionRecord, ExecutionStatus};
use crate::market_data::{MarketDataSnapshot, SourceHealth, SourceId};
use crate::model::AssetId;
use crate::paper_trading::PaperLedger;
use crate::pipeline::PipelineReport;
use crate::risk::{ExecutionMode, FeeSchedule, RiskPolicy};
use crate::strategy::{Strategy, StrategyDescriptor, StrategyError, StrategyId, StrategyRegistry};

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrategyPnlView {
    pub strategy_id: StrategyId,
    pub paper_pnl: i128,
    pub realized_pnl: i128,
    pub executions_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortfolioView {
    pub id: String,
    pub label: String,
    pub account_id: Option<String>,
    pub balances: Vec<AssetBalanceView>,
    pub total_reserved: u128,
    pub active_reservations_count: usize,
    pub realized_daily_pnl: i128,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarketPoolView {
    pub pool_id: String,
    pub venue: String,
    pub pair: String,
    pub asset_a: String,
    pub asset_b: String,
    pub reserve_a: u128,
    pub reserve_b: u128,
    pub implied_price: f64,
    pub fee_bps: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PricePoint {
    pub sequence: u64,
    pub observed_at_unix: u64,
    pub pair: String,
    pub venue: String,
    pub price: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserProfile {
    pub display_name: String,
    pub email: String,
    pub auth_provider: String,
    pub default_network: String,
    pub preferred_currency: String,
}

impl Default for UserProfile {
    fn default() -> Self {
        Self {
            display_name: "Stellar Trader".into(),
            email: String::new(),
            auth_provider: "stellar_wallet".into(),
            default_network: "stellar-testnet".into(),
            preferred_currency: "XLM".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationSettings {
    pub in_app_enabled: bool,
    pub telegram_enabled: bool,
    pub telegram_bot_token: Option<String>,
    pub telegram_chat_id: Option<String>,
    pub email_enabled: bool,
    pub email_address: Option<String>,
    pub email_webhook_url: Option<String>,
    pub whatsapp_enabled: bool,
    pub whatsapp_number: Option<String>,
    pub whatsapp_webhook_url: Option<String>,
    pub notify_on_opportunity: bool,
    pub notify_on_trade: bool,
    pub notify_on_kill_switch: bool,
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            in_app_enabled: true,
            telegram_enabled: false,
            telegram_bot_token: None,
            telegram_chat_id: None,
            email_enabled: false,
            email_address: None,
            email_webhook_url: None,
            whatsapp_enabled: false,
            whatsapp_number: None,
            whatsapp_webhook_url: None,
            notify_on_opportunity: true,
            notify_on_trade: true,
            notify_on_kill_switch: true,
        }
    }
}

/// Safe UI view of `NotificationSettings` that masks secret bot tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationSettingsView {
    pub in_app_enabled: bool,
    pub telegram_enabled: bool,
    pub telegram_configured: bool,
    pub telegram_chat_id: Option<String>,
    pub email_enabled: bool,
    pub email_address: Option<String>,
    pub email_webhook_configured: bool,
    pub whatsapp_enabled: bool,
    pub whatsapp_number: Option<String>,
    pub whatsapp_webhook_configured: bool,
    pub notify_on_opportunity: bool,
    pub notify_on_trade: bool,
    pub notify_on_kill_switch: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformNotification {
    pub id: String,
    pub created_at_unix: u64,
    pub title: String,
    pub message: String,
    pub category: String,
    pub read: bool,
    pub delivered_channels: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DashboardSnapshot {
    pub generated_at_unix: u64,
    pub kill_switch_active: bool,
    pub execution_mode: ExecutionMode,
    pub active_portfolio_id: String,
    pub user_profile: UserProfile,
    pub notification_settings: NotificationSettingsView,
    pub notifications: Vec<PlatformNotification>,
    pub unread_notifications: usize,
    pub portfolios: Vec<PortfolioView>,
    pub strategies: Vec<StrategyDescriptor>,
    pub balances: Vec<AssetBalanceView>,
    pub meridian_deposits: Vec<AssetBalanceView>,
    pub portfolio_risk: PortfolioRiskView,
    pub trade_risk_policy: RiskPolicy,
    pub fee_schedule: FeeSchedule,
    pub sources: Vec<SourceHealth>,
    pub active_reservations: Vec<CapitalReservation>,
    pub recent_reports: Vec<PipelineReport>,
    pub recent_executions: Vec<ExecutionRecord>,
    pub recent_advisory: Vec<AdvisorySignal>,
    pub strategy_pnl: Vec<StrategyPnlView>,
    pub market_pools: Vec<MarketPoolView>,
    pub price_history: Vec<PricePoint>,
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

struct PortfolioSlot {
    label: String,
    account_id: Option<String>,
    capital_manager: CapitalManager,
    vault_deposits: BTreeMap<AssetId, u128>,
}

/// Control-plane state backing the API and monitoring dashboard for strategy
/// settings, balances, risk controls, and execution/pipeline telemetry.
pub struct ControlPlaneState {
    registry: StrategyRegistry,
    active_portfolio_id: String,
    portfolios: BTreeMap<String, PortfolioSlot>,
    user_profile: UserProfile,
    notification_settings: NotificationSettings,
    notifications: VecDeque<PlatformNotification>,
    next_notification_seq: u64,
    risk_policy: RiskPolicy,
    fee_schedule: FeeSchedule,
    execution_mode: ExecutionMode,
    kill_switch_active: bool,
    sources: BTreeMap<SourceId, SourceHealth>,
    recent_reports: VecDeque<PipelineReport>,
    recent_executions: VecDeque<ExecutionRecord>,
    recent_advisory: VecDeque<AdvisorySignal>,
    market_pools: Vec<MarketPoolView>,
    price_history: VecDeque<PricePoint>,
    paper_ledger: PaperLedger,
}

impl ControlPlaneState {
    pub fn new(
        registry: StrategyRegistry,
        capital_manager: CapitalManager,
        risk_policy: RiskPolicy,
    ) -> Self {
        let mut portfolios = BTreeMap::new();
        portfolios.insert(
            "default".into(),
            PortfolioSlot {
                label: "Primary Portfolio".into(),
                account_id: None,
                capital_manager,
                vault_deposits: BTreeMap::new(),
            },
        );
        Self {
            registry,
            active_portfolio_id: "default".into(),
            portfolios,
            user_profile: UserProfile::default(),
            notification_settings: NotificationSettings::default(),
            notifications: VecDeque::with_capacity(MAX_AUDIT_HISTORY),
            next_notification_seq: 1,
            risk_policy,
            fee_schedule: FeeSchedule::default(),
            execution_mode: ExecutionMode::Paper,
            kill_switch_active: false,
            sources: BTreeMap::new(),
            recent_reports: VecDeque::with_capacity(MAX_AUDIT_HISTORY),
            recent_executions: VecDeque::with_capacity(MAX_AUDIT_HISTORY),
            recent_advisory: VecDeque::with_capacity(MAX_AUDIT_HISTORY),
            market_pools: Vec::new(),
            price_history: VecDeque::with_capacity(MAX_AUDIT_HISTORY),
            paper_ledger: PaperLedger::new(),
        }
    }

    pub fn update_user_profile(&mut self, profile: UserProfile) -> Result<(), ControlPlaneError> {
        if profile.display_name.trim().is_empty() {
            return Err(ControlPlaneError::InvalidRequest(
                "display_name must be non-empty".into(),
            ));
        }
        self.user_profile = profile;
        Ok(())
    }

    pub fn notification_settings(&self) -> &NotificationSettings {
        &self.notification_settings
    }

    pub fn update_notification_settings(&mut self, mut settings: NotificationSettings) {
        // Preserve existing bot token if caller omitted it while keeping telegram enabled.
        if settings
            .telegram_bot_token
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
        {
            settings.telegram_bot_token = self.notification_settings.telegram_bot_token.clone();
        }
        if settings
            .email_webhook_url
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
        {
            settings.email_webhook_url = self.notification_settings.email_webhook_url.clone();
        }
        if settings
            .whatsapp_webhook_url
            .as_deref()
            .is_none_or(|s| s.trim().is_empty())
        {
            settings.whatsapp_webhook_url = self.notification_settings.whatsapp_webhook_url.clone();
        }
        self.notification_settings = settings;
    }

    pub fn push_notification(
        &mut self,
        created_at_unix: u64,
        title: impl Into<String>,
        message: impl Into<String>,
        category: impl Into<String>,
        delivered_channels: Vec<String>,
    ) -> PlatformNotification {
        let id = format!("notif-{}", self.next_notification_seq);
        self.next_notification_seq += 1;
        let notif = PlatformNotification {
            id,
            created_at_unix,
            title: title.into(),
            message: message.into(),
            category: category.into(),
            read: false,
            delivered_channels,
        };
        if self.notifications.len() == MAX_AUDIT_HISTORY {
            self.notifications.pop_front();
        }
        self.notifications.push_back(notif.clone());
        notif
    }

    pub fn mark_all_notifications_read(&mut self) {
        for n in &mut self.notifications {
            n.read = true;
        }
    }

    pub fn registry(&self) -> &StrategyRegistry {
        &self.registry
    }

    pub fn register_strategy(
        &mut self,
        strategy: Box<dyn Strategy>,
    ) -> Result<StrategyDescriptor, ControlPlaneError> {
        let desc = strategy.descriptor();
        self.registry.register(strategy)?;
        Ok(desc)
    }

    pub fn active_portfolio_id(&self) -> &str {
        &self.active_portfolio_id
    }

    pub fn upsert_portfolio(
        &mut self,
        id: impl Into<String>,
        label: impl Into<String>,
        account_id: Option<String>,
        capital_manager: CapitalManager,
        make_active: bool,
    ) -> Result<(), ControlPlaneError> {
        let id = id.into();
        let label = label.into();
        if id.trim().is_empty() || label.trim().is_empty() {
            return Err(ControlPlaneError::InvalidRequest(
                "portfolio id and label must be non-empty".into(),
            ));
        }
        self.portfolios.insert(
            id.clone(),
            PortfolioSlot {
                label: label.clone(),
                account_id: account_id.clone(),
                capital_manager,
                vault_deposits: BTreeMap::new(),
            },
        );
        if make_active {
            self.active_portfolio_id = id;
            if let Some(ref acct) = account_id {
                if self.user_profile.auth_provider == "guest"
                    || self.user_profile.display_name == "Guest"
                    || self.user_profile.display_name == "Stellar Trader"
                {
                    let short = if acct.len() >= 8 {
                        format!("{}...{}", &acct[..4], &acct[acct.len() - 4..])
                    } else {
                        acct.clone()
                    };
                    self.user_profile.display_name = format!("{label} ({short})");
                    if self.user_profile.auth_provider == "guest" {
                        self.user_profile.auth_provider = "stellar_wallet".into();
                    }
                }
            }
        }
        Ok(())
    }

    pub fn deposit_to_active_portfolio(
        &mut self,
        asset: AssetId,
        amount: u128,
    ) -> Result<u128, ControlPlaneError> {
        if amount == 0 {
            return Err(ControlPlaneError::InvalidRequest(
                "deposit amount must be positive".into(),
            ));
        }
        let id = self.active_portfolio_id.clone();
        let slot = self
            .portfolios
            .get_mut(&id)
            .expect("active portfolio must exist");
        let entry = slot.vault_deposits.entry(asset).or_insert(0);
        *entry = entry.saturating_add(amount);
        Ok(*entry)
    }

    pub fn withdraw_from_active_portfolio(
        &mut self,
        asset: AssetId,
        amount: u128,
    ) -> Result<u128, ControlPlaneError> {
        if amount == 0 {
            return Err(ControlPlaneError::InvalidRequest(
                "withdraw amount must be positive".into(),
            ));
        }
        let id = self.active_portfolio_id.clone();
        let slot = self
            .portfolios
            .get_mut(&id)
            .expect("active portfolio must exist");
        let available = slot.vault_deposits.get(&asset).copied().unwrap_or(0);
        if available < amount {
            return Err(ControlPlaneError::InvalidRequest(format!(
                "insufficient Meridian vault deposit for {}: requested {}, available {}",
                asset.0, amount, available
            )));
        }
        let remaining = available - amount;
        slot.vault_deposits.insert(asset, remaining);
        Ok(remaining)
    }

    pub fn deduct_vault_deposit(
        &mut self,
        asset: &AssetId,
        amount: u128,
    ) -> Result<(), ControlPlaneError> {
        let id = self.active_portfolio_id.clone();
        let slot = self
            .portfolios
            .get_mut(&id)
            .expect("active portfolio must exist");
        let available = slot.vault_deposits.get(asset).copied().unwrap_or(0);
        if available < amount {
            return Err(ControlPlaneError::InvalidRequest(format!(
                "insufficient Meridian deposit for {}: requested {}, available {}",
                asset.0, amount, available
            )));
        }
        slot.vault_deposits
            .insert(asset.clone(), available - amount);
        Ok(())
    }

    pub fn select_portfolio(&mut self, id: &str) -> Result<(), ControlPlaneError> {
        if !self.portfolios.contains_key(id) {
            return Err(ControlPlaneError::InvalidRequest(format!(
                "portfolio not found: {id}"
            )));
        }
        self.active_portfolio_id = id.to_string();
        Ok(())
    }

    pub fn disconnect_active_wallet(&mut self) {
        if self.active_portfolio_id != "default" && self.portfolios.contains_key("default") {
            let old = self.active_portfolio_id.clone();
            self.portfolios.remove(&old);
            self.active_portfolio_id = "default".into();
        }
        if let Some(slot) = self.portfolios.get_mut(&self.active_portfolio_id) {
            slot.account_id = None;
        }
    }

    pub fn sign_out_profile(&mut self) {
        self.user_profile = UserProfile {
            display_name: "Guest".into(),
            email: String::new(),
            auth_provider: "guest".into(),
            ..UserProfile::default()
        };
    }

    fn active_capital_manager(&self) -> &CapitalManager {
        &self
            .portfolios
            .get(&self.active_portfolio_id)
            .expect("active portfolio must exist")
            .capital_manager
    }

    pub fn capital_manager_mut(&mut self) -> &mut CapitalManager {
        let id = self.active_portfolio_id.clone();
        &mut self
            .portfolios
            .get_mut(&id)
            .expect("active portfolio must exist")
            .capital_manager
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
        let mgr = self.active_capital_manager();
        Self::balances_for(mgr, assets)
    }

    fn balances_for(mgr: &CapitalManager, assets: &[AssetId]) -> Vec<AssetBalanceView> {
        assets
            .iter()
            .map(|asset| {
                let available = mgr.available_balance(asset);
                let reserved = mgr.asset_reserved(asset);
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
        let mgr = self.active_capital_manager();
        let policy = mgr.policy();
        PortfolioRiskView {
            max_total_exposure: policy.max_total_exposure,
            total_reserved: mgr.total_reserved(),
            active_reservations: mgr.active_reservations_count(),
            max_concurrent_reservations: policy.max_concurrent_reservations,
            realized_daily_pnl: mgr.realized_daily_pnl(),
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

    pub fn record_advisory_signals(&mut self, signals: Vec<AdvisorySignal>) {
        for sig in signals {
            if self.recent_advisory.len() == MAX_AUDIT_HISTORY {
                self.recent_advisory.pop_front();
            }
            self.recent_advisory.push_back(sig);
        }
    }

    pub fn record_market_snapshot(&mut self, snapshot: &MarketDataSnapshot) {
        self.market_pools = snapshot
            .pools
            .iter()
            .map(|p| {
                let implied_price = if p.reserve_a > 0 {
                    (p.reserve_b as f64) / (p.reserve_a as f64)
                } else {
                    0.0
                };
                MarketPoolView {
                    pool_id: p.pool_id.clone(),
                    venue: p.venue.clone(),
                    pair: format!("{}/{}", p.asset_a, p.asset_b),
                    asset_a: p.asset_a.clone(),
                    asset_b: p.asset_b.clone(),
                    reserve_a: p.reserve_a,
                    reserve_b: p.reserve_b,
                    implied_price,
                    fee_bps: p.fee_bps,
                }
            })
            .collect();

        if let Some(first) = self.market_pools.first() {
            if self.price_history.len() == MAX_AUDIT_HISTORY {
                self.price_history.pop_front();
            }
            self.price_history.push_back(PricePoint {
                sequence: snapshot.sequence,
                observed_at_unix: snapshot.observed_at_unix,
                pair: first.pair.clone(),
                venue: first.venue.clone(),
                price: first.implied_price,
            });
        }
    }

    fn compute_strategy_pnl(&self) -> Vec<StrategyPnlView> {
        let mut by_strategy: BTreeMap<StrategyId, StrategyPnlView> = self
            .registry
            .descriptors()
            .into_iter()
            .map(|d| {
                (
                    d.id.clone(),
                    StrategyPnlView {
                        strategy_id: d.id,
                        paper_pnl: 0,
                        realized_pnl: 0,
                        executions_count: 0,
                    },
                )
            })
            .collect();

        for trade in self.paper_ledger.trades() {
            let entry = by_strategy
                .entry(trade.strategy_id.clone())
                .or_insert_with(|| StrategyPnlView {
                    strategy_id: trade.strategy_id.clone(),
                    paper_pnl: 0,
                    realized_pnl: 0,
                    executions_count: 0,
                });
            entry.paper_pnl = entry.paper_pnl.saturating_add(trade.expected_net_profit);
        }

        // Map candidate_id -> strategy_id from recent reports for execution attribution.
        let mut cand_to_strat: BTreeMap<&str, &str> = BTreeMap::new();
        for report in &self.recent_reports {
            for opp in &report.approved {
                cand_to_strat.insert(
                    opp.candidate.id.as_str(),
                    opp.candidate.strategy_id.as_str(),
                );
            }
        }

        for exec in &self.recent_executions {
            if let Some(&strat_id) = cand_to_strat.get(exec.candidate_id.as_str()) {
                let entry =
                    by_strategy
                        .entry(strat_id.to_string())
                        .or_insert_with(|| StrategyPnlView {
                            strategy_id: strat_id.to_string(),
                            paper_pnl: 0,
                            realized_pnl: 0,
                            executions_count: 0,
                        });
                entry.executions_count += 1;
                if exec.status == ExecutionStatus::Settled {
                    entry.realized_pnl = entry.realized_pnl.saturating_add(exec.net_profit);
                }
            }
        }

        by_strategy.into_values().collect()
    }

    pub fn dashboard_snapshot(
        &self,
        generated_at_unix: u64,
        tracked_assets: &[AssetId],
    ) -> DashboardSnapshot {
        let portfolios = self
            .portfolios
            .iter()
            .map(|(id, slot)| PortfolioView {
                id: id.clone(),
                label: slot.label.clone(),
                account_id: slot.account_id.clone(),
                balances: Self::balances_for(&slot.capital_manager, tracked_assets),
                total_reserved: slot.capital_manager.total_reserved(),
                active_reservations_count: slot.capital_manager.active_reservations_count(),
                realized_daily_pnl: slot.capital_manager.realized_daily_pnl(),
                active: id == &self.active_portfolio_id,
            })
            .collect();

        let active_slot = self
            .portfolios
            .get(&self.active_portfolio_id)
            .expect("active portfolio must exist");
        let is_authenticated =
            active_slot.account_id.is_some() || self.user_profile.auth_provider != "guest";
        let meridian_deposits = if is_authenticated {
            tracked_assets
                .iter()
                .map(|asset| {
                    let amt = active_slot.vault_deposits.get(asset).copied().unwrap_or(0);
                    AssetBalanceView {
                        asset: asset.clone(),
                        available: amt,
                        reserved: 0,
                        total: amt,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };

        let notification_settings = NotificationSettingsView {
            in_app_enabled: self.notification_settings.in_app_enabled,
            telegram_enabled: self.notification_settings.telegram_enabled,
            telegram_configured: self
                .notification_settings
                .telegram_bot_token
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            telegram_chat_id: self.notification_settings.telegram_chat_id.clone(),
            email_enabled: self.notification_settings.email_enabled,
            email_address: self.notification_settings.email_address.clone(),
            email_webhook_configured: self
                .notification_settings
                .email_webhook_url
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            whatsapp_enabled: self.notification_settings.whatsapp_enabled,
            whatsapp_number: self.notification_settings.whatsapp_number.clone(),
            whatsapp_webhook_configured: self
                .notification_settings
                .whatsapp_webhook_url
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            notify_on_opportunity: self.notification_settings.notify_on_opportunity,
            notify_on_trade: self.notification_settings.notify_on_trade,
            notify_on_kill_switch: self.notification_settings.notify_on_kill_switch,
        };
        let unread_notifications = if is_authenticated {
            self.notifications.iter().filter(|n| !n.read).count()
        } else {
            0
        };

        DashboardSnapshot {
            generated_at_unix,
            kill_switch_active: self.kill_switch_active,
            execution_mode: self.execution_mode,
            active_portfolio_id: self.active_portfolio_id.clone(),
            user_profile: self.user_profile.clone(),
            notification_settings,
            notifications: if is_authenticated {
                self.notifications.iter().cloned().collect()
            } else {
                Vec::new()
            },
            unread_notifications,
            portfolios: if is_authenticated {
                portfolios
            } else {
                Vec::new()
            },
            strategies: self.list_strategies(),
            balances: if is_authenticated {
                self.list_balances(tracked_assets)
            } else {
                Vec::new()
            },
            meridian_deposits,
            portfolio_risk: self.portfolio_risk_summary(),
            trade_risk_policy: self.risk_policy.clone(),
            fee_schedule: self.fee_schedule.clone(),
            sources: self.sources.values().cloned().collect(),
            active_reservations: if is_authenticated {
                self.active_capital_manager().active_reservations()
            } else {
                Vec::new()
            },
            recent_reports: self.recent_reports.iter().cloned().collect(),
            recent_executions: if is_authenticated {
                self.recent_executions.iter().cloned().collect()
            } else {
                Vec::new()
            },
            recent_advisory: self.recent_advisory.iter().cloned().collect(),
            strategy_pnl: if is_authenticated {
                self.compute_strategy_pnl()
            } else {
                Vec::new()
            },
            market_pools: self.market_pools.clone(),
            price_history: self.price_history.iter().cloned().collect(),
            paper_pnl_total: self.paper_ledger.total_paper_pnl(),
        }
    }
}

/// Renders a self-contained, live-polling HTML monitoring & control dashboard from a `DashboardSnapshot`.
pub fn render_dashboard_html(snapshot: &DashboardSnapshot) -> String {
    let ks_label = if snapshot.kill_switch_active {
        "ACTIVE (HALTED)"
    } else {
        "DISARMED"
    };
    let ks_btn_label = if snapshot.kill_switch_active {
        "Disarm Kill Switch"
    } else {
        "Arm Kill Switch"
    };
    let ks_btn_class = if snapshot.kill_switch_active {
        "btn btn-safe"
    } else {
        "btn btn-danger"
    };

    let strategy_rows: String = snapshot
        .strategies
        .iter()
        .map(|s| {
            let toggle_action = if s.enabled { "disable" } else { "enable" };
            let toggle_label = if s.enabled { "Disable" } else { "Enable" };
            format!(
                "<tr><td>{}</td><td>{}</td><td>{:?}</td><td><span class=\"badge {}\">{}</span></td><td><button class=\"btn btn-sm\" onclick=\"toggleStrategy('{}','{}')\">{}</button></td></tr>",
                escape_html(&s.id),
                escape_html(&s.name),
                s.kind,
                if s.enabled { "badge-ok" } else { "badge-muted" },
                if s.enabled { "enabled" } else { "disabled" },
                escape_html(&s.id),
                toggle_action,
                toggle_label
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

    let pnl_rows: String = snapshot
        .strategy_pnl
        .iter()
        .map(|p| {
            format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                escape_html(&p.strategy_id),
                p.paper_pnl,
                p.realized_pnl,
                p.executions_count
            )
        })
        .collect();

    let reservation_rows: String = if snapshot.active_reservations.is_empty() {
        "<tr><td colspan=\"5\" class=\"muted\">No active capital reservations</td></tr>".into()
    } else {
        snapshot
            .active_reservations
            .iter()
            .map(|r| {
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    escape_html(&r.reservation_id),
                    escape_html(&r.strategy_id),
                    escape_html(r.asset.as_str()),
                    r.amount,
                    r.expires_at_unix
                )
            })
            .collect()
    };

    let execution_rows: String = if snapshot.recent_executions.is_empty() {
        "<tr><td colspan=\"6\" class=\"muted\">No executions recorded yet</td></tr>".into()
    } else {
        snapshot
            .recent_executions
            .iter()
            .rev()
            .map(|e| {
                let tx_cell = match &e.tx_hash {
                    Some(h) => format!(
                        "<a href=\"https://stellar.expert/explorer/testnet/tx/{}\" target=\"_blank\" rel=\"noopener\">{}</a>",
                        escape_html(h),
                        escape_html(&h[..h.len().min(12)])
                    ),
                    None => "<span class=\"muted\">sim-only</span>".into(),
                };
                format!(
                    "<tr><td>{}</td><td>{:?}</td><td>{:?}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    escape_html(&e.candidate_id),
                    e.status,
                    e.pnl_kind,
                    e.net_profit,
                    e.attempts,
                    tx_cell
                )
            })
            .collect()
    };

    let report_rows: String = if snapshot.recent_reports.is_empty() {
        "<tr><td colspan=\"5\" class=\"muted\">Waiting for pipeline evaluations...</td></tr>".into()
    } else {
        snapshot
            .recent_reports
            .iter()
            .rev()
            .take(15)
            .map(|r| {
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    r.sequence,
                    escape_html(&r.source_id.0),
                    r.strategies_evaluated.len(),
                    r.approved.len(),
                    r.rejected.len()
                )
            })
            .collect()
    };

    let advisory_rows: String = if snapshot.recent_advisory.is_empty() {
        "<tr><td colspan=\"4\" class=\"muted\">No advisory signals yet</td></tr>".into()
    } else {
        snapshot
            .recent_advisory
            .iter()
            .rev()
            .take(15)
            .map(|a| {
                format!(
                    "<tr><td>{}</td><td>{:.2}</td><td>{}</td><td>{}</td></tr>",
                    escape_html(&a.candidate_id),
                    a.advisory_score,
                    if a.anomaly_detected { "YES" } else { "no" },
                    escape_html(&a.rationale)
                )
            })
            .collect()
    };

    format!(
        "<!DOCTYPE html>
<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<title>Meridian — Monitoring &amp; Risk Dashboard</title>
<style>
:root {{ --bg: #0b1120; --card: #131c31; --border: #23304c; --text: #e2e8f0; --muted: #94a3b8; --accent: #38bdf8; --ok: #22c55e; --danger: #ef4444; }}
* {{ box-sizing: border-box; }}
body {{ font-family: system-ui, -apple-system, sans-serif; background: var(--bg); color: var(--text); margin: 0; padding: 24px; }}
header {{ display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 20px; padding-bottom: 16px; border-bottom: 1px solid var(--border); }}
h1 {{ margin: 0; font-size: 24px; letter-spacing: -0.02em; }}
h2 {{ margin: 0 0 12px 0; font-size: 16px; color: var(--accent); }}
.meta {{ color: var(--muted); font-size: 14px; margin-top: 4px; }}
.grid {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(340px, 1fr)); gap: 16px; margin-bottom: 16px; }}
.card {{ background: var(--card); border: 1px solid var(--border); border-radius: 10px; padding: 16px; overflow-x: auto; }}
table {{ width: 100%; border-collapse: collapse; font-size: 13px; }}
th, td {{ text-align: left; padding: 8px; border-bottom: 1px solid var(--border); white-space: nowrap; }}
th {{ color: var(--muted); font-weight: 600; }}
a {{ color: var(--accent); text-decoration: none; }}
a:hover {{ text-decoration: underline; }}
.muted {{ color: var(--muted); }}
.badge {{ padding: 2px 8px; border-radius: 999px; font-size: 12px; font-weight: 600; }}
.badge-ok {{ background: rgba(34,197,94,0.15); color: var(--ok); }}
.badge-muted {{ background: rgba(148,163,184,0.15); color: var(--muted); }}
.btn {{ border: 1px solid var(--border); background: #1e293b; color: var(--text); padding: 8px 14px; border-radius: 6px; cursor: pointer; font-weight: 600; }}
.btn:hover {{ filter: brightness(1.15); }}
.btn-sm {{ padding: 4px 10px; font-size: 12px; }}
.btn-danger {{ background: rgba(239,68,68,0.2); border-color: var(--danger); color: #fca5a5; }}
.btn-safe {{ background: rgba(34,197,94,0.2); border-color: var(--ok); color: #86efac; }}
</style>
</head>
<body>
<header>
  <div>
    <h1>Meridian Control Plane</h1>
    <div class=\"meta\" id=\"status-meta\">Mode: <strong>{:?}</strong> | Kill Switch: <strong>{}</strong> | Updated: {} | Auto-refresh: 3s</div>
  </div>
  <div>
    <button id=\"ks-btn\" class=\"{}\" onclick=\"toggleKillSwitch({})\">{}</button>
  </div>
</header>

<div class=\"grid\">
  <div class=\"card\">
    <h2>Strategies</h2>
    <table><thead><tr><th>ID</th><th>Name</th><th>Kind</th><th>State</th><th>Action</th></tr></thead><tbody id=\"strategies-body\">{}</tbody></table>
  </div>
  <div class=\"card\">
    <h2>Balances (Stroops / Base Units)</h2>
    <table><thead><tr><th>Asset</th><th>Available</th><th>Reserved</th><th>Total</th></tr></thead><tbody id=\"balances-body\">{}</tbody></table>
  </div>
  <div class=\"card\">
    <h2>Portfolio Risk &amp; Totals</h2>
    <div id=\"risk-summary\">
      <p>Exposure: <strong>{}</strong> / {}</p>
      <p>Active Reservations: <strong>{}</strong> / {}</p>
      <p>Realized Daily PnL: <strong>{}</strong> (Max Drawdown: {})</p>
      <p>Paper PnL Total: <strong>{}</strong></p>
    </div>
  </div>
</div>

<div class=\"grid\">
  <div class=\"card\">
    <h2>Per-Strategy Profit Breakdown</h2>
    <table><thead><tr><th>Strategy</th><th>Paper PnL</th><th>Realized PnL</th><th>Executions</th></tr></thead><tbody id=\"pnl-body\">{}</tbody></table>
  </div>
  <div class=\"card\">
    <h2>Active Capital Reservations</h2>
    <table><thead><tr><th>ID</th><th>Strategy</th><th>Asset</th><th>Amount</th><th>Expires</th></tr></thead><tbody id=\"reservations-body\">{}</tbody></table>
  </div>
</div>

<div class=\"grid\">
  <div class=\"card\">
    <h2>Execution History</h2>
    <table><thead><tr><th>Candidate</th><th>Status</th><th>PnL Kind</th><th>Net Profit</th><th>Attempts</th><th>Tx</th></tr></thead><tbody id=\"executions-body\">{}</tbody></table>
  </div>
  <div class=\"card\">
    <h2>Recent Pipeline Activity</h2>
    <table><thead><tr><th>Ledger Seq</th><th>Source</th><th>Strategies</th><th>Approved</th><th>Rejected</th></tr></thead><tbody id=\"reports-body\">{}</tbody></table>
  </div>
</div>

<div class=\"card\">
  <h2>Advisory AI Signals (Read-Only Ranking &amp; Anomaly Detection)</h2>
  <table><thead><tr><th>Candidate</th><th>Score</th><th>Anomaly</th><th>Rationale</th></tr></thead><tbody id=\"advisory-body\">{}</tbody></table>
</div>

<script>
let ksActive = {};
function esc(s) {{
  return String(s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/\"/g,'&quot;');
}}
async function toggleKillSwitch(currentlyActive) {{
  const endpoint = currentlyActive ? '/api/kill-switch/off' : '/api/kill-switch/on';
  await fetch(endpoint, {{ method: 'POST' }});
  await refreshDashboard();
}}
async function toggleStrategy(id, action) {{
  await fetch('/api/strategies/' + encodeURIComponent(id) + '/' + action, {{ method: 'POST' }});
  await refreshDashboard();
}}
async function refreshDashboard() {{
  try {{
    const res = await fetch('/api/status');
    if (!res.ok) return;
    const d = await res.json();
    ksActive = !!d.kill_switch_active;
    document.getElementById('status-meta').innerHTML =
      'Mode: <strong>' + esc(d.execution_mode) + '</strong> | Kill Switch: <strong>' +
      (ksActive ? 'ACTIVE (HALTED)' : 'DISARMED') + '</strong> | Updated: ' + esc(d.generated_at_unix) + ' | Auto-refresh: 3s';
    const ksBtn = document.getElementById('ks-btn');
    ksBtn.textContent = ksActive ? 'Disarm Kill Switch' : 'Arm Kill Switch';
    ksBtn.className = ksActive ? 'btn btn-safe' : 'btn btn-danger';
    ksBtn.onclick = () => toggleKillSwitch(ksActive);

    document.getElementById('strategies-body').innerHTML = (d.strategies || []).map(s =>
      '<tr><td>' + esc(s.id) + '</td><td>' + esc(s.name) + '</td><td>' + esc(s.kind) +
      '</td><td><span class=\"badge ' + (s.enabled ? 'badge-ok' : 'badge-muted') + '\">' +
      (s.enabled ? 'enabled' : 'disabled') + '</span></td><td><button class=\"btn btn-sm\" onclick=\"toggleStrategy(\'' +
      esc(s.id) + '\',\'' + (s.enabled ? 'disable' : 'enable') + '\')\">' + (s.enabled ? 'Disable' : 'Enable') + '</button></td></tr>'
    ).join('');

    document.getElementById('balances-body').innerHTML = (d.balances || []).map(b =>
      '<tr><td>' + esc(b.asset) + '</td><td>' + b.available + '</td><td>' + b.reserved + '</td><td>' + b.total + '</td></tr>'
    ).join('');

    const r = d.portfolio_risk || {{}};
    document.getElementById('risk-summary').innerHTML =
      '<p>Exposure: <strong>' + r.total_reserved + '</strong> / ' + r.max_total_exposure + '</p>' +
      '<p>Active Reservations: <strong>' + r.active_reservations + '</strong> / ' + r.max_concurrent_reservations + '</p>' +
      '<p>Realized Daily PnL: <strong>' + r.realized_daily_pnl + '</strong> (Max Drawdown: ' + r.max_daily_drawdown + ')</p>' +
      '<p>Paper PnL Total: <strong>' + d.paper_pnl_total + '</strong></p>';

    document.getElementById('pnl-body').innerHTML = (d.strategy_pnl || []).map(p =>
      '<tr><td>' + esc(p.strategy_id) + '</td><td>' + p.paper_pnl + '</td><td>' + p.realized_pnl + '</td><td>' + p.executions_count + '</td></tr>'
    ).join('');

    const resRows = d.active_reservations || [];
    document.getElementById('reservations-body').innerHTML = resRows.length ? resRows.map(x =>
      '<tr><td>' + esc(x.reservation_id) + '</td><td>' + esc(x.strategy_id) + '</td><td>' + esc(x.asset) + '</td><td>' + x.amount + '</td><td>' + x.expires_at_unix + '</td></tr>'
    ).join('') : '<tr><td colspan=\"5\" class=\"muted\">No active capital reservations</td></tr>';

    const execs = (d.recent_executions || []).slice().reverse();
    document.getElementById('executions-body').innerHTML = execs.length ? execs.map(e => {{
      const tx = e.tx_hash ? '<a href=\"https://stellar.expert/explorer/testnet/tx/' + esc(e.tx_hash) + '\" target=\"_blank\" rel=\"noopener\">' + esc(e.tx_hash.slice(0,12)) + '</a>' : '<span class=\"muted\">sim-only</span>';
      return '<tr><td>' + esc(e.candidate_id) + '</td><td>' + esc(e.status) + '</td><td>' + esc(e.pnl_kind) + '</td><td>' + e.net_profit + '</td><td>' + e.attempts + '</td><td>' + tx + '</td></tr>';
    }}).join('') : '<tr><td colspan=\"6\" class=\"muted\">No executions recorded yet</td></tr>';

    const reps = (d.recent_reports || []).slice().reverse().slice(0, 15);
    document.getElementById('reports-body').innerHTML = reps.length ? reps.map(rep =>
      '<tr><td>' + rep.sequence + '</td><td>' + esc(rep.source_id) + '</td><td>' + (rep.strategies_evaluated || []).length + '</td><td>' + (rep.approved || []).length + '</td><td>' + (rep.rejected || []).length + '</td></tr>'
    ).join('') : '<tr><td colspan=\"5\" class=\"muted\">Waiting for pipeline evaluations...</td></tr>';

    const adv = (d.recent_advisory || []).slice().reverse().slice(0, 15);
    document.getElementById('advisory-body').innerHTML = adv.length ? adv.map(a =>
      '<tr><td>' + esc(a.candidate_id) + '</td><td>' + Number(a.advisory_score).toFixed(2) + '</td><td>' + (a.anomaly_detected ? 'YES' : 'no') + '</td><td>' + esc(a.rationale) + '</td></tr>'
    ).join('') : '<tr><td colspan=\"4\" class=\"muted\">No advisory signals yet</td></tr>';
  }} catch (_) {{}}
}}
setInterval(refreshDashboard, 3000);
</script>
</body>
</html>",
        snapshot.execution_mode,
        ks_label,
        snapshot.generated_at_unix,
        ks_btn_class,
        snapshot.kill_switch_active,
        ks_btn_label,
        strategy_rows,
        balance_rows,
        snapshot.portfolio_risk.total_reserved,
        snapshot.portfolio_risk.max_total_exposure,
        snapshot.portfolio_risk.active_reservations,
        snapshot.portfolio_risk.max_concurrent_reservations,
        snapshot.portfolio_risk.realized_daily_pnl,
        snapshot.portfolio_risk.max_daily_drawdown,
        snapshot.paper_pnl_total,
        pnl_rows,
        reservation_rows,
        execution_rows,
        report_rows,
        advisory_rows,
        snapshot.kill_switch_active,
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
