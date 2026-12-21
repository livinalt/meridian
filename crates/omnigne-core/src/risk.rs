use serde::{Deserialize, Serialize};

use crate::strategy::OpportunityCandidate;

/// Operating mode. Live execution is explicit and must remain disabled by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    Replay,
    Paper,
    Simulation,
    Live,
}

/// Shared deterministic limits. Amounts use the smallest unit of the configured
/// accounting asset; callers must ensure all values use the same denomination.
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

/// Inputs supplied by trusted market/accounting services at evaluation time.
#[derive(Debug, Clone, Copy)]
pub struct RiskContext {
    pub now_unix: u64,
    pub trade_notional: i128,
    pub realized_daily_pnl: i128,
}

/// Reasons a candidate is rejected by shared risk policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RiskRejection {
    LiveModeDisabled,
    InvalidCandidate,
    StaleMarketData,
    TradeNotionalTooLarge,
    TradeNotionalLimitNotConfigured,
    BelowMinimumNetProfit,
    DailyLossLimitReached,
}

/// Evaluate a candidate against shared policy. This function does not execute it.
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
        || candidate.confidence.is_some_and(|value| !value.is_finite() || !(0.0..=1.0).contains(&value))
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
