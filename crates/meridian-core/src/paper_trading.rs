use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::market_data::{
    FreshnessPolicy, MarketDataSnapshot, SequenceTracker, SourceHealth, SourceStatus,
};
use crate::pipeline::{OpportunityPipeline, PipelineContext, PipelineReport};
use crate::risk::{ExecutionMode, RiskPolicy};
use crate::strategy::{StrategyId, StrategyRegistry};

/// Explicit PnL classification so paper/backtest results are never conflated with realized PnL.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PnlKind {
    Estimated,
    Paper,
    Simulated,
    Realized,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaperTrade {
    pub trade_id: String,
    pub candidate_id: String,
    pub strategy_id: StrategyId,
    pub mode: ExecutionMode,
    pub pnl_kind: PnlKind,
    pub expected_net_profit: i128,
    pub trade_notional: i128,
    pub executed_at_unix: u64,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PaperTradingError {
    #[error("live execution mode cannot be recorded in paper ledger")]
    LiveModeNotAllowed,
    #[error("duplicate paper trade for candidate: {0}")]
    DuplicateCandidate(String),
}

/// In-memory ledger for hypothetical paper/replay trades.
#[derive(Debug, Default, Clone)]
pub struct PaperLedger {
    trades: Vec<PaperTrade>,
}

impl PaperLedger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_report(
        &mut self,
        report: &PipelineReport,
        trade_notional: i128,
    ) -> Result<usize, PaperTradingError> {
        if report.mode == ExecutionMode::Live {
            return Err(PaperTradingError::LiveModeNotAllowed);
        }

        let mut recorded = 0;
        for approved in &report.approved {
            if self
                .trades
                .iter()
                .any(|t| t.candidate_id == approved.candidate.id)
            {
                return Err(PaperTradingError::DuplicateCandidate(
                    approved.candidate.id.clone(),
                ));
            }

            let trade_id = format!("paper:{}:{}", report.sequence, approved.candidate.id);
            self.trades.push(PaperTrade {
                trade_id,
                candidate_id: approved.candidate.id.clone(),
                strategy_id: approved.candidate.strategy_id.clone(),
                mode: report.mode,
                pnl_kind: PnlKind::Paper,
                expected_net_profit: approved.expected_net_profit,
                trade_notional,
                executed_at_unix: report.evaluated_at_unix,
            });
            recorded += 1;
        }
        Ok(recorded)
    }

    pub fn trades(&self) -> &[PaperTrade] {
        &self.trades
    }

    pub fn trade_count(&self) -> usize {
        self.trades.len()
    }

    pub fn total_paper_pnl(&self) -> i128 {
        self.trades.iter().map(|t| t.expected_net_profit).sum()
    }

    /// Computes peak-to-trough drawdown across recorded paper trades.
    pub fn max_drawdown(&self) -> i128 {
        let mut cumulative: i128 = 0;
        let mut peak: i128 = 0;
        let mut max_dd: i128 = 0;

        for trade in &self.trades {
            cumulative = cumulative.saturating_add(trade.expected_net_profit);
            if cumulative > peak {
                peak = cumulative;
            }
            let dd = peak.saturating_sub(cumulative);
            if dd > max_dd {
                max_dd = dd;
            }
        }
        max_dd
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BacktestConfig {
    pub trade_notional: i128,
    pub max_snapshot_age_secs: u64,
}

#[derive(Debug, Clone)]
pub struct BacktestSummary {
    pub snapshots_processed: usize,
    pub snapshots_rejected: usize,
    pub total_approved: usize,
    pub total_rejected: usize,
    pub paper_trades_recorded: usize,
    pub total_paper_pnl: i128,
    pub max_drawdown: i128,
    pub pnl_kind: PnlKind,
    pub ledger: PaperLedger,
}

/// Deterministic historical replay and paper-trading backtest runner.
#[derive(Debug, Default)]
pub struct BacktestRunner;

impl BacktestRunner {
    pub fn run<'a>(
        registry: &StrategyRegistry,
        snapshots: impl IntoIterator<Item = &'a MarketDataSnapshot>,
        risk_policy: &RiskPolicy,
        config: BacktestConfig,
    ) -> BacktestSummary {
        let mut tracker = SequenceTracker::default();
        let mut ledger = PaperLedger::new();
        let freshness = FreshnessPolicy {
            max_snapshot_age_secs: config.max_snapshot_age_secs,
        };

        let mut snapshots_processed = 0;
        let mut snapshots_rejected = 0;
        let mut total_approved = 0;
        let mut total_rejected = 0;

        for snap in snapshots {
            snapshots_processed += 1;

            let health = SourceHealth {
                source_id: snap.source_id.clone(),
                status: SourceStatus::Healthy,
                checked_at_unix: snap.observed_at_unix,
                last_success_at_unix: Some(snap.observed_at_unix),
                detail: None,
            };

            let ctx = PipelineContext {
                now_unix: snap.observed_at_unix,
                mode: ExecutionMode::Replay,
                trade_notional: config.trade_notional,
                realized_daily_pnl: ledger.total_paper_pnl(),
                kill_switch_active: false,
            };

            match OpportunityPipeline::evaluate(
                registry,
                snap,
                &health,
                freshness,
                risk_policy,
                ctx,
                Some(&mut tracker),
            ) {
                Ok(report) => {
                    total_approved += report.approved.len();
                    total_rejected += report.rejected.len();
                    let _ = ledger.record_report(&report, config.trade_notional);
                }
                Err(_) => {
                    snapshots_rejected += 1;
                }
            }
        }

        BacktestSummary {
            snapshots_processed,
            snapshots_rejected,
            total_approved,
            total_rejected,
            paper_trades_recorded: ledger.trade_count(),
            total_paper_pnl: ledger.total_paper_pnl(),
            max_drawdown: ledger.max_drawdown(),
            pnl_kind: PnlKind::Paper,
            ledger,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market_data::{PoolState, ReplayBuffer, SourceId};
    use crate::signal::{SignalStrategy, SignalStrategyConfig};

    fn snap(seq: u64, reserve_xlm: u128, reserve_usdc: u128) -> MarketDataSnapshot {
        MarketDataSnapshot {
            source_id: SourceId("stellar-replay".into()),
            sequence: seq,
            observed_at_unix: 1_000 + seq,
            network: "stellar-testnet".into(),
            pools: vec![PoolState {
                pool_id: "p-1".into(),
                venue: "soroswap".into(),
                network: "stellar-testnet".into(),
                asset_a: "XLM".into(),
                asset_b: "USDC".into(),
                reserve_a: reserve_xlm,
                reserve_b: reserve_usdc,
                fee_bps: 30,
            }],
        }
    }

    #[test]
    fn backtests_signal_strategy_over_replay_buffer_into_paper_ledger() {
        let sig_cfg = SignalStrategyConfig {
            id: "stellar-sma-signal".into(),
            name: "Stellar SMA Signal".into(),
            version: "0.1.0".into(),
            enabled: true,
            allowed_network: "stellar-testnet".into(),
            allowed_venues: ["soroswap".into()].into_iter().collect(),
            base_asset: "XLM".into(),
            quote_asset: "USDC".into(),
            short_window: 2,
            long_window: 4,
            min_divergence_bps: 200,
            trade_notional: 10_000,
            estimated_gas_cost: 10,
        };

        let mut registry = StrategyRegistry::new();
        registry
            .register(Box::new(SignalStrategy::new(sig_cfg).unwrap()))
            .unwrap();

        let mut replay = ReplayBuffer::new(8).unwrap();
        replay.push(snap(1, 100_000, 10_000)).unwrap();
        replay.push(snap(2, 100_000, 10_000)).unwrap();
        replay.push(snap(3, 100_000, 10_000)).unwrap();
        replay.push(snap(4, 100_000, 14_000)).unwrap();
        replay.push(snap(5, 100_000, 15_000)).unwrap();

        let policy = RiskPolicy {
            max_trade_notional: 20_000,
            min_expected_net_profit: 50,
            max_data_age_secs: 30,
            max_daily_loss: 1_000,
            live_enabled: false,
        };

        let summary = BacktestRunner::run(
            &registry,
            replay.iter(),
            &policy,
            BacktestConfig {
                trade_notional: 10_000,
                max_snapshot_age_secs: 30,
            },
        );

        assert_eq!(summary.snapshots_processed, 5);
        assert_eq!(summary.snapshots_rejected, 0);
        assert_eq!(summary.pnl_kind, PnlKind::Paper);
        assert!(summary.paper_trades_recorded >= 1);
        assert!(summary.total_paper_pnl > 0);
        assert!(summary
            .ledger
            .trades()
            .iter()
            .all(|t| t.mode == ExecutionMode::Replay && t.pnl_kind == PnlKind::Paper));
    }

    #[test]
    fn paper_ledger_rejects_live_mode_reports() {
        let mut ledger = PaperLedger::new();
        let report = PipelineReport {
            source_id: SourceId("s".into()),
            sequence: 1,
            observed_at_unix: 100,
            evaluated_at_unix: 100,
            mode: ExecutionMode::Live,
            strategies_evaluated: vec![],
            strategy_errors: vec![],
            approved: vec![],
            rejected: vec![],
        };
        assert_eq!(
            ledger.record_report(&report, 1_000),
            Err(PaperTradingError::LiveModeNotAllowed)
        );
    }
}
