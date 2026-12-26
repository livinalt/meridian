use crate::strategy::OpportunityCandidate;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    Replay,
    Paper,
    Simulation,
    Live,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeeSchedule {
    /// Execution fee in basis points on trade notional (e.g. 5 = 0.05%).
    pub execution_fee_bps: u32,
    /// Performance fee in basis points on positive realized net profit (e.g. 500 = 5%).
    pub performance_fee_bps: u32,
    /// Optional Stellar treasury account (`G...`) for on-chain fee settlement.
    pub treasury_account: Option<String>,
}

impl Default for FeeSchedule {
    fn default() -> Self {
        Self {
            execution_fee_bps: 5,
            performance_fee_bps: 500,
            treasury_account: None,
        }
    }
}

impl FeeSchedule {
    /// Computes the combined platform fee (execution + positive-profit performance fee).
    pub fn compute_platform_fee(&self, notional: i128, net_profit: i128) -> i128 {
        let exec_fee = if notional > 0 {
            notional.saturating_mul(i128::from(self.execution_fee_bps)) / 10_000
        } else {
            0
        };
        let perf_fee = if net_profit > 0 {
            net_profit.saturating_mul(i128::from(self.performance_fee_bps)) / 10_000
        } else {
            0
        };
        exec_fee.saturating_add(perf_fee)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RiskPolicy {
    pub max_trade_notional: i128,
    pub min_expected_net_profit: i128,
    pub max_data_age_secs: u64,
    pub max_daily_loss: i128,
    pub live_enabled: bool,
}

impl Default for RiskPolicy {
    fn default() -> Self {
        Self {
            max_trade_notional: 0,
            min_expected_net_profit: 0,
            max_data_age_secs: 30,
            max_daily_loss: 0,
            live_enabled: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RiskContext {
    pub now_unix: u64,
    pub trade_notional: i128,
    pub realized_daily_pnl: i128,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskRejection {
    LiveModeDisabled,
    InvalidCandidate,
    StaleMarketData,
    TradeNotionalTooLarge,
    TradeNotionalLimitNotConfigured,
    BelowMinimumNetProfit,
    DailyLossLimitReached,
}

pub fn evaluate_candidate(
    candidate: &OpportunityCandidate,
    policy: &RiskPolicy,
    context: RiskContext,
    mode: ExecutionMode,
) -> Result<(), RiskRejection> {
    if candidate.id.trim().is_empty()
        || candidate.strategy_id.trim().is_empty()
        || candidate.expected_gross_profit < 0
        || candidate.estimated_costs < 0
        || candidate
            .confidence
            .is_some_and(|v| !v.is_finite() || !(0.0..=1.0).contains(&v))
    {
        return Err(RiskRejection::InvalidCandidate);
    }
    if mode == ExecutionMode::Live && !policy.live_enabled {
        return Err(RiskRejection::LiveModeDisabled);
    }
    if context.now_unix.saturating_sub(candidate.observed_at_unix) > policy.max_data_age_secs {
        return Err(RiskRejection::StaleMarketData);
    }
    if policy.max_trade_notional <= 0 {
        return Err(RiskRejection::TradeNotionalLimitNotConfigured);
    }
    if context.trade_notional <= 0 || context.trade_notional > policy.max_trade_notional {
        return Err(RiskRejection::TradeNotionalTooLarge);
    }
    if candidate.expected_net_profit() < policy.min_expected_net_profit {
        return Err(RiskRejection::BelowMinimumNetProfit);
    }
    if policy.max_daily_loss > 0 && context.realized_daily_pnl <= -policy.max_daily_loss {
        return Err(RiskRejection::DailyLossLimitReached);
    }
    Ok(())
}
