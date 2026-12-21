use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::market_data::MarketDataSnapshot;
use crate::pipeline::ApprovedOpportunity;

/// Advisory-only AI / heuristic output for a risk-approved opportunity.
///
/// Advisory signals can rank opportunities or flag anomalies, but they can
/// NEVER bypass `RiskPolicy`, approve rejected candidates, or sign/submit trades.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdvisorySignal {
    pub candidate_id: String,
    /// Normalized advisory score in `[0.0, 1.0]`.
    pub advisory_score: f64,
    pub anomaly_detected: bool,
    pub rationale: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RankedOpportunity {
    pub opportunity: ApprovedOpportunity,
    pub advisory: Option<AdvisorySignal>,
}

/// Advisory intelligence boundary. Implementations may wrap local heuristics or
/// external AI scoring models, strictly limited to read-only ranking & anomaly flags.
pub trait AdvisoryProvider: Send + Sync {
    fn advisor_id(&self) -> &str;
    fn advise(
        &self,
        snapshot: &MarketDataSnapshot,
        approved: &[ApprovedOpportunity],
    ) -> Vec<AdvisorySignal>;
}

/// Built-in deterministic baseline advisor that scores approved opportunities and
/// flags extreme spread/profit anomalies.
#[derive(Debug, Clone)]
pub struct HeuristicAdvisoryProvider {
    pub max_normal_profit_ratio_bps: i128,
}

impl Default for HeuristicAdvisoryProvider {
    fn default() -> Self {
        Self {
            max_normal_profit_ratio_bps: 2_500, // >25% profit vs cost flagged as anomaly
        }
    }
}

impl AdvisoryProvider for HeuristicAdvisoryProvider {
    fn advisor_id(&self) -> &str {
        "heuristic-advisory-v1"
    }

    fn advise(
        &self,
        snapshot: &MarketDataSnapshot,
        approved: &[ApprovedOpportunity],
    ) -> Vec<AdvisorySignal> {
        approved
            .iter()
            .map(|opp| {
                let confidence = opp
                    .candidate
                    .confidence
                    .filter(|c| c.is_finite())
                    .unwrap_or(0.5)
                    .clamp(0.0, 1.0);

                let anomaly = opp.expected_net_profit
                    > opp
                        .candidate
                        .estimated_costs
                        .saturating_mul(self.max_normal_profit_ratio_bps);

                let score = if anomaly {
                    (confidence * 0.5).clamp(0.0, 1.0)
                } else {
                    confidence
                };

                let rationale = if anomaly {
                    format!(
                        "seq {}: unusually high net profit ({}) relative to costs ({}); review for stale/illiquid pool",
                        snapshot.sequence, opp.expected_net_profit, opp.candidate.estimated_costs
                    )
                } else {
                    format!(
                        "seq {}: normal risk-approved opportunity (confidence {:.2})",
                        snapshot.sequence, confidence
                    )
                };

                AdvisorySignal {
                    candidate_id: opp.candidate.id.clone(),
                    advisory_score: score,
                    anomaly_detected: anomaly,
                    rationale,
                }
            })
            .collect()
    }
}

/// Ranks already-approved opportunities using advisory signals without ever
/// altering `RiskPolicy` approval or introducing unapproved candidates.
#[derive(Debug, Default)]
pub struct AdvisoryRanker;

impl AdvisoryRanker {
    pub fn rank(
        approved: &[ApprovedOpportunity],
        signals: &[AdvisorySignal],
    ) -> Vec<RankedOpportunity> {
        let by_id: BTreeMap<&str, AdvisorySignal> = signals
            .iter()
            .map(|s| {
                let mut clean = s.clone();
                clean.advisory_score = if clean.advisory_score.is_finite() {
                    clean.advisory_score.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (s.candidate_id.as_str(), clean)
            })
            .collect();

        let mut ranked: Vec<RankedOpportunity> = approved
            .iter()
            .cloned()
            .map(|opp| {
                let advisory = by_id.get(opp.candidate.id.as_str()).cloned();
                RankedOpportunity {
                    opportunity: opp,
                    advisory,
                }
            })
            .collect();

        ranked.sort_by(|a, b| {
            let a_anom = a.advisory.as_ref().is_some_and(|s| s.anomaly_detected);
            let b_anom = b.advisory.as_ref().is_some_and(|s| s.anomaly_detected);
            let a_score = a.advisory.as_ref().map_or(0.5, |s| s.advisory_score);
            let b_score = b.advisory.as_ref().map_or(0.5, |s| s.advisory_score);

            // Non-anomalous opportunities first, then higher advisory score, then net profit.
            a_anom
                .cmp(&b_anom)
                .then_with(|| b_score.total_cmp(&a_score))
                .then_with(|| {
                    b.opportunity
                        .expected_net_profit
                        .cmp(&a.opportunity.expected_net_profit)
                })
        });

        ranked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::market_data::{PoolState, SourceId};
    use crate::model::{AssetId, ExecutionDomain};
    use crate::strategy::OpportunityCandidate;

    fn snapshot() -> MarketDataSnapshot {
        MarketDataSnapshot {
            source_id: SourceId("fixture".into()),
            sequence: 1,
            observed_at_unix: 100,
            network: "stellar-testnet".into(),
            pools: vec![PoolState {
                pool_id: "p1".into(),
                venue: "soroswap".into(),
                network: "stellar-testnet".into(),
                asset_a: "XLM".into(),
                asset_b: "USDC".into(),
                reserve_a: 10_000,
                reserve_b: 5_000,
                fee_bps: 30,
            }],
        }
    }

    fn approved(id: &str, net: i128, costs: i128, confidence: f64) -> ApprovedOpportunity {
        ApprovedOpportunity {
            candidate: OpportunityCandidate {
                id: id.into(),
                strategy_id: "strat".into(),
                domain: ExecutionDomain::new("stellar-testnet"),
                input_asset: AssetId::new("XLM"),
                output_asset: AssetId::new("USDC"),
                expected_gross_profit: net + costs,
                estimated_costs: costs,
                observed_at_unix: 100,
                confidence: Some(confidence),
            },
            expected_net_profit: net,
        }
    }

    #[test]
    fn advisory_ranks_normal_opportunities_above_anomalies() {
        let advisor = HeuristicAdvisoryProvider::default();
        let items = vec![
            // Anomaly: 100_000 net vs 10 costs
            approved("opp-anomaly", 100_000, 10, 0.9),
            // Normal: 500 net vs 10 costs
            approved("opp-normal", 500, 10, 0.85),
        ];

        let signals = advisor.advise(&snapshot(), &items);
        let ranked = AdvisoryRanker::rank(&items, &signals);

        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].opportunity.candidate.id, "opp-normal");
        assert!(!ranked[0].advisory.as_ref().unwrap().anomaly_detected);
        assert_eq!(ranked[1].opportunity.candidate.id, "opp-anomaly");
        assert!(ranked[1].advisory.as_ref().unwrap().anomaly_detected);
    }
}
