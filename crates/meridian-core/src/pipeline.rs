use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::market_data::{
    FreshnessPolicy, MarketDataError, MarketDataSnapshot, SequenceTracker, SourceHealth, SourceId,
};
use crate::risk::{evaluate_candidate, ExecutionMode, RiskContext, RiskPolicy, RiskRejection};
use crate::strategy::{OpportunityCandidate, StrategyId, StrategyRegistry};

/// Runtime context supplied to a single opportunity-pipeline evaluation pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineContext {
    pub now_unix: u64,
    pub mode: ExecutionMode,
    pub trade_notional: i128,
    pub realized_daily_pnl: i128,
    pub kill_switch_active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovedOpportunity {
    pub candidate: OpportunityCandidate,
    pub expected_net_profit: i128,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PipelineRejectionReason {
    Risk(RiskRejection),
    StrategyIdMismatch {
        expected: StrategyId,
        actual: StrategyId,
    },
    DuplicateCandidateId(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RejectedCandidate {
    pub candidate: OpportunityCandidate,
    pub reason: PipelineRejectionReason,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrategyEvaluationError {
    pub strategy_id: StrategyId,
    pub error: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PipelineReport {
    pub source_id: SourceId,
    pub sequence: u64,
    pub observed_at_unix: u64,
    pub evaluated_at_unix: u64,
    pub mode: ExecutionMode,
    pub strategies_evaluated: Vec<StrategyId>,
    pub strategy_errors: Vec<StrategyEvaluationError>,
    pub approved: Vec<ApprovedOpportunity>,
    pub rejected: Vec<RejectedCandidate>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PipelineError {
    #[error("kill switch is active; new opportunity evaluation is halted")]
    KillSwitchActive,
    #[error("source health does not match snapshot source: expected {expected}, got {actual}")]
    SourceMismatch { expected: String, actual: String },
    #[error("market-data source is unhealthy or stale: {0}")]
    UnhealthySource(String),
    #[error("market-data snapshot is stale or has a future timestamp")]
    StaleSnapshot,
    #[error(transparent)]
    MarketData(#[from] MarketDataError),
}

/// Deterministic opportunity evaluation pipeline.
///
/// Validates market-data health, freshness, and sequence monotonicity, runs all enabled
/// strategies in the registry, enforces shared risk policy on every candidate, and returns
/// an auditable report with approved opportunities ranked by expected net profit.
#[derive(Debug, Default)]
pub struct OpportunityPipeline;

impl OpportunityPipeline {
    pub fn evaluate(
        registry: &StrategyRegistry,
        snapshot: &MarketDataSnapshot,
        source_health: &SourceHealth,
        freshness: FreshnessPolicy,
        risk_policy: &RiskPolicy,
        context: PipelineContext,
        sequence_tracker: Option<&mut SequenceTracker>,
    ) -> Result<PipelineReport, PipelineError> {
        if context.kill_switch_active {
            return Err(PipelineError::KillSwitchActive);
        }

        snapshot.validate()?;

        if source_health.source_id != snapshot.source_id {
            return Err(PipelineError::SourceMismatch {
                expected: snapshot.source_id.0.clone(),
                actual: source_health.source_id.0.clone(),
            });
        }

        if !source_health.is_usable(context.now_unix, freshness.max_snapshot_age_secs) {
            return Err(PipelineError::UnhealthySource(snapshot.source_id.0.clone()));
        }

        if !freshness.accepts(snapshot, context.now_unix) {
            return Err(PipelineError::StaleSnapshot);
        }

        if let Some(tracker) = sequence_tracker {
            tracker.accept(snapshot)?;
        }

        let risk_context = RiskContext {
            now_unix: context.now_unix,
            trade_notional: context.trade_notional,
            realized_daily_pnl: context.realized_daily_pnl,
        };

        let mut strategies_evaluated = Vec::new();
        let mut strategy_errors = Vec::new();
        let mut approved = Vec::new();
        let mut rejected = Vec::new();
        let mut seen_candidate_ids = BTreeSet::new();

        for strategy in registry.enabled_strategies() {
            let descriptor = strategy.descriptor();
            strategies_evaluated.push(descriptor.id.clone());

            let candidates = match strategy.evaluate(snapshot) {
                Ok(candidates) => candidates,
                Err(err) => {
                    strategy_errors.push(StrategyEvaluationError {
                        strategy_id: descriptor.id,
                        error: err.to_string(),
                    });
                    continue;
                }
            };

            for candidate in candidates {
                if candidate.strategy_id != descriptor.id {
                    rejected.push(RejectedCandidate {
                        reason: PipelineRejectionReason::StrategyIdMismatch {
                            expected: descriptor.id.clone(),
                            actual: candidate.strategy_id.clone(),
                        },
                        candidate,
                    });
                    continue;
                }

                if !seen_candidate_ids.insert(candidate.id.clone()) {
                    rejected.push(RejectedCandidate {
                        reason: PipelineRejectionReason::DuplicateCandidateId(candidate.id.clone()),
                        candidate,
                    });
                    continue;
                }

                match evaluate_candidate(&candidate, risk_policy, risk_context, context.mode) {
                    Ok(()) => {
                        let expected_net_profit = candidate.expected_net_profit();
                        approved.push(ApprovedOpportunity {
                            candidate,
                            expected_net_profit,
                        });
                    }
                    Err(reason) => {
                        rejected.push(RejectedCandidate {
                            candidate,
                            reason: PipelineRejectionReason::Risk(reason),
                        });
                    }
                }
            }
        }

        approved.sort_by(|a, b| {
            b.expected_net_profit
                .cmp(&a.expected_net_profit)
                .then_with(|| a.candidate.id.cmp(&b.candidate.id))
        });

        Ok(PipelineReport {
            source_id: snapshot.source_id.clone(),
            sequence: snapshot.sequence,
            observed_at_unix: snapshot.observed_at_unix,
            evaluated_at_unix: context.now_unix,
            mode: context.mode,
            strategies_evaluated,
            strategy_errors,
            approved,
            rejected,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market_data::{PoolState, ReplayBuffer, SourceStatus};
    use crate::model::{AssetId, ExecutionDomain};
    use crate::strategy::{Strategy, StrategyDescriptor, StrategyError, StrategyKind};

    struct MockStrategy {
        id: String,
        enabled: bool,
        result: Result<Vec<OpportunityCandidate>, StrategyError>,
    }

    impl Strategy for MockStrategy {
        fn descriptor(&self) -> StrategyDescriptor {
            StrategyDescriptor {
                id: self.id.clone(),
                name: format!("Mock {}", self.id),
                version: "0.1.0".into(),
                kind: StrategyKind::SpotArbitrage,
                enabled: self.enabled,
            }
        }

        fn evaluate(
            &self,
            _snapshot: &MarketDataSnapshot,
        ) -> Result<Vec<OpportunityCandidate>, StrategyError> {
            match &self.result {
                Ok(items) => Ok(items.clone()),
                Err(StrategyError::Evaluation(msg)) => Err(StrategyError::Evaluation(msg.clone())),
                Err(other) => Err(StrategyError::Evaluation(other.to_string())),
            }
        }
    }

    fn candidate(
        id: &str,
        strategy_id: &str,
        gross: i128,
        costs: i128,
        observed_at: u64,
    ) -> OpportunityCandidate {
        OpportunityCandidate {
            id: id.into(),
            strategy_id: strategy_id.into(),
            domain: ExecutionDomain::new("stellar-testnet"),
            input_asset: AssetId::new("XLM"),
            output_asset: AssetId::new("USDC"),
            expected_gross_profit: gross,
            estimated_costs: costs,
            observed_at_unix: observed_at,
            confidence: Some(0.85),
        }
    }

    fn snapshot(sequence: u64, observed_at_unix: u64) -> MarketDataSnapshot {
        MarketDataSnapshot {
            source_id: SourceId("fixture-source".into()),
            sequence,
            observed_at_unix,
            network: "stellar-testnet".into(),
            pools: vec![PoolState {
                pool_id: "pool-1".into(),
                venue: "fixture-dex".into(),
                network: "stellar-testnet".into(),
                asset_a: "XLM".into(),
                asset_b: "USDC".into(),
                reserve_a: 10_000,
                reserve_b: 5_000,
                fee_bps: 30,
            }],
        }
    }

    fn healthy_source(last_success_at_unix: u64) -> SourceHealth {
        SourceHealth {
            source_id: SourceId("fixture-source".into()),
            status: SourceStatus::Healthy,
            checked_at_unix: last_success_at_unix,
            last_success_at_unix: Some(last_success_at_unix),
            detail: None,
        }
    }

    fn default_risk_policy() -> RiskPolicy {
        RiskPolicy {
            max_trade_notional: 1_000,
            min_expected_net_profit: 10,
            max_data_age_secs: 30,
            max_daily_loss: 500,
            live_enabled: false,
        }
    }

    fn default_context(now_unix: u64) -> PipelineContext {
        PipelineContext {
            now_unix,
            mode: ExecutionMode::Paper,
            trade_notional: 250,
            realized_daily_pnl: 0,
            kill_switch_active: false,
        }
    }

    #[test]
    fn evaluates_ranks_and_filters_candidates_deterministically() {
        let mut registry = StrategyRegistry::new();
        registry
            .register(Box::new(MockStrategy {
                id: "strat-a".into(),
                enabled: true,
                result: Ok(vec![
                    candidate("opp-low", "strat-a", 30, 10, 100), // net 20
                    candidate("opp-unprofitable", "strat-a", 15, 10, 100), // net 5 < min 10
                ]),
            }))
            .unwrap();
        registry
            .register(Box::new(MockStrategy {
                id: "strat-b".into(),
                enabled: true,
                result: Ok(vec![
                    candidate("opp-high", "strat-b", 100, 20, 100), // net 80
                ]),
            }))
            .unwrap();
        registry
            .register(Box::new(MockStrategy {
                id: "strat-disabled".into(),
                enabled: false,
                result: Ok(vec![candidate(
                    "opp-ignored",
                    "strat-disabled",
                    999,
                    0,
                    100,
                )]),
            }))
            .unwrap();

        let snap = snapshot(1, 100);
        let health = healthy_source(100);
        let freshness = FreshnessPolicy {
            max_snapshot_age_secs: 30,
        };
        let mut tracker = SequenceTracker::default();

        let report = OpportunityPipeline::evaluate(
            &registry,
            &snap,
            &health,
            freshness,
            &default_risk_policy(),
            default_context(105),
            Some(&mut tracker),
        )
        .unwrap();

        assert_eq!(report.strategies_evaluated, vec!["strat-a", "strat-b"]);
        assert!(report.strategy_errors.is_empty());
        assert_eq!(report.approved.len(), 2);
        assert_eq!(report.approved[0].candidate.id, "opp-high");
        assert_eq!(report.approved[0].expected_net_profit, 80);
        assert_eq!(report.approved[1].candidate.id, "opp-low");
        assert_eq!(report.approved[1].expected_net_profit, 20);

        assert_eq!(report.rejected.len(), 1);
        assert_eq!(report.rejected[0].candidate.id, "opp-unprofitable");
        assert_eq!(
            report.rejected[0].reason,
            PipelineRejectionReason::Risk(RiskRejection::BelowMinimumNetProfit)
        );
    }

    #[test]
    fn halts_when_kill_switch_is_active() {
        let registry = StrategyRegistry::new();
        let mut ctx = default_context(105);
        ctx.kill_switch_active = true;

        let err = OpportunityPipeline::evaluate(
            &registry,
            &snapshot(1, 100),
            &healthy_source(100),
            FreshnessPolicy {
                max_snapshot_age_secs: 30,
            },
            &default_risk_policy(),
            ctx,
            None,
        )
        .unwrap_err();

        assert_eq!(err, PipelineError::KillSwitchActive);
    }

    #[test]
    fn rejects_unhealthy_stale_or_out_of_order_market_data() {
        let registry = StrategyRegistry::new();
        let freshness = FreshnessPolicy {
            max_snapshot_age_secs: 10,
        };

        // Unhealthy source
        let mut degraded = healthy_source(100);
        degraded.status = SourceStatus::Degraded;
        let err = OpportunityPipeline::evaluate(
            &registry,
            &snapshot(1, 100),
            &degraded,
            freshness,
            &default_risk_policy(),
            default_context(105),
            None,
        )
        .unwrap_err();
        assert!(matches!(err, PipelineError::UnhealthySource(_)));

        // Stale snapshot
        let err = OpportunityPipeline::evaluate(
            &registry,
            &snapshot(1, 100),
            &healthy_source(115),
            freshness,
            &default_risk_policy(),
            default_context(115),
            None,
        )
        .unwrap_err();
        assert_eq!(err, PipelineError::StaleSnapshot);

        // Out-of-order sequence
        let mut tracker = SequenceTracker::default();
        assert!(OpportunityPipeline::evaluate(
            &registry,
            &snapshot(2, 100),
            &healthy_source(100),
            freshness,
            &default_risk_policy(),
            default_context(105),
            Some(&mut tracker),
        )
        .is_ok());

        let err = OpportunityPipeline::evaluate(
            &registry,
            &snapshot(2, 101),
            &healthy_source(101),
            freshness,
            &default_risk_policy(),
            default_context(105),
            Some(&mut tracker),
        )
        .unwrap_err();
        assert!(matches!(
            err,
            PipelineError::MarketData(MarketDataError::OutOfOrder { .. })
        ));
    }

    #[test]
    fn isolates_strategy_errors_and_rejects_spoofed_or_duplicate_candidates() {
        let mut registry = StrategyRegistry::new();
        registry
            .register(Box::new(MockStrategy {
                id: "strat-failing".into(),
                enabled: true,
                result: Err(StrategyError::Evaluation("boom".into())),
            }))
            .unwrap();
        registry
            .register(Box::new(MockStrategy {
                id: "strat-ok".into(),
                enabled: true,
                result: Ok(vec![
                    candidate("dup-id", "strat-ok", 50, 10, 100),
                    candidate("dup-id", "strat-ok", 60, 10, 100),
                    candidate("spoofed", "other-strat", 80, 10, 100),
                ]),
            }))
            .unwrap();

        let report = OpportunityPipeline::evaluate(
            &registry,
            &snapshot(1, 100),
            &healthy_source(100),
            FreshnessPolicy {
                max_snapshot_age_secs: 30,
            },
            &default_risk_policy(),
            default_context(105),
            None,
        )
        .unwrap();

        assert_eq!(report.strategy_errors.len(), 1);
        assert_eq!(report.strategy_errors[0].strategy_id, "strat-failing");
        assert_eq!(report.approved.len(), 1);
        assert_eq!(report.approved[0].candidate.id, "dup-id");
        assert_eq!(report.rejected.len(), 2);
        assert!(matches!(
            report.rejected[0].reason,
            PipelineRejectionReason::DuplicateCandidateId(_)
        ));
        assert!(matches!(
            report.rejected[1].reason,
            PipelineRejectionReason::StrategyIdMismatch { .. }
        ));
    }

    #[test]
    fn replays_snapshots_through_pipeline_in_replay_mode() {
        let mut registry = StrategyRegistry::new();
        registry
            .register(Box::new(MockStrategy {
                id: "strat-replay".into(),
                enabled: true,
                result: Ok(vec![candidate("opp-1", "strat-replay", 50, 5, 100)]),
            }))
            .unwrap();

        let mut replay = ReplayBuffer::new(4).unwrap();
        replay.push(snapshot(1, 100)).unwrap();
        replay.push(snapshot(2, 101)).unwrap();

        let mut tracker = SequenceTracker::default();
        let mut reports = Vec::new();

        for snap in replay.iter() {
            let mut ctx = default_context(snap.observed_at_unix + 1);
            ctx.mode = ExecutionMode::Replay;
            let report = OpportunityPipeline::evaluate(
                &registry,
                snap,
                &healthy_source(snap.observed_at_unix),
                FreshnessPolicy {
                    max_snapshot_age_secs: 30,
                },
                &default_risk_policy(),
                ctx,
                Some(&mut tracker),
            )
            .unwrap();
            reports.push(report);
        }

        assert_eq!(reports.len(), 2);
        assert_eq!(reports[0].sequence, 1);
        assert_eq!(reports[1].sequence, 2);
        assert!(reports.iter().all(|r| r.mode == ExecutionMode::Replay));
        assert!(reports.iter().all(|r| r.approved.len() == 1));
    }
}
