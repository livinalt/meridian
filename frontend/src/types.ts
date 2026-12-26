export interface AssetBalance {
  asset: string;
  available: number;
  reserved: number;
  total: number;
}

export interface PortfolioView {
  id: string;
  label: string;
  account_id: string | null;
  balances: AssetBalance[];
  total_reserved: number;
  active_reservations_count: number;
  realized_daily_pnl: number;
  active: boolean;
}

export interface StrategyDescriptor {
  id: string;
  name: string;
  version: string;
  kind: string;
  enabled: boolean;
}

export interface PortfolioRiskView {
  max_total_exposure: number;
  total_reserved: number;
  active_reservations: number;
  max_concurrent_reservations: number;
  realized_daily_pnl: number;
  max_daily_drawdown: number;
}

export interface FeeSchedule {
  execution_fee_bps: number;
  performance_fee_bps: number;
  treasury_account: string | null;
}

export interface RiskPolicy {
  max_trade_notional: number;
  min_expected_net_profit: number;
  max_data_age_secs: number;
  max_daily_loss: number;
  live_enabled: boolean;
}

export interface SourceHealth {
  source_id: string;
  status: string;
  checked_at_unix: number;
  last_success_at_unix: number | null;
  detail: string | null;
}

export interface CapitalReservation {
  reservation_id: string;
  candidate_id: string;
  strategy_id: string;
  asset: string;
  amount: number;
  created_at_unix: number;
  expires_at_unix: number;
  status: string;
}

export interface ExecutionRecord {
  idempotency_key: string;
  reservation_id: string;
  candidate_id: string;
  mode: string;
  status: string;
  pnl_kind: string;
  net_profit: number;
  tx_hash: string | null;
  attempts: number;
}

export interface PipelineReport {
  source_id: string;
  sequence: number;
  observed_at_unix: number;
  evaluated_at_unix: number;
  mode: string;
  strategies_evaluated: string[];
  approved: Array<{
    candidate: {
      id: string;
      strategy_id: string;
      input_asset: string;
      output_asset: string;
      expected_gross_profit: number;
      estimated_costs: number;
      confidence: number | null;
    };
    expected_net_profit: number;
  }>;
  rejected: Array<{
    candidate: { id: string; strategy_id: string };
    reason: unknown;
  }>;
}

export interface AdvisorySignal {
  candidate_id: string;
  advisory_score: number;
  anomaly_detected: boolean;
  rationale: string;
}

export interface StrategyPnlView {
  strategy_id: string;
  paper_pnl: number;
  realized_pnl: number;
  executions_count: number;
}

export interface MarketPoolView {
  pool_id: string;
  venue: string;
  pair: string;
  asset_a: string;
  asset_b: string;
  reserve_a: number;
  reserve_b: number;
  implied_price: number;
  fee_bps: number;
}

export interface PricePoint {
  sequence: number;
  observed_at_unix: number;
  pair: string;
  venue: string;
  price: number;
}

export interface UserProfile {
  display_name: string;
  email: string;
  auth_provider: string;
  default_network: string;
  preferred_currency: string;
}

export interface NotificationSettingsView {
  in_app_enabled: boolean;
  telegram_enabled: boolean;
  telegram_configured: boolean;
  telegram_chat_id: string | null;
  email_enabled: boolean;
  email_address: string | null;
  email_webhook_configured: boolean;
  whatsapp_enabled: boolean;
  whatsapp_number: string | null;
  whatsapp_webhook_configured: boolean;
  notify_on_opportunity: boolean;
  notify_on_trade: boolean;
  notify_on_kill_switch: boolean;
}

export interface PlatformNotification {
  id: string;
  created_at_unix: number;
  title: string;
  message: string;
  category: string;
  read: boolean;
  delivered_channels: string[];
}

export interface DashboardSnapshot {
  generated_at_unix: number;
  kill_switch_active: boolean;
  execution_mode: string;
  active_portfolio_id: string;
  user_profile: UserProfile;
  notification_settings: NotificationSettingsView;
  notifications: PlatformNotification[];
  unread_notifications: number;
  portfolios: PortfolioView[];
  strategies: StrategyDescriptor[];
  balances: AssetBalance[];
  meridian_deposits: AssetBalance[];
  portfolio_risk: PortfolioRiskView;
  trade_risk_policy: RiskPolicy;
  fee_schedule?: FeeSchedule;
  sources: SourceHealth[];
  active_reservations: CapitalReservation[];
  recent_reports: PipelineReport[];
  recent_executions: ExecutionRecord[];
  recent_advisory: AdvisorySignal[];
  strategy_pnl: StrategyPnlView[];
  market_pools: MarketPoolView[];
  price_history: PricePoint[];
  paper_pnl_total: number;
}
