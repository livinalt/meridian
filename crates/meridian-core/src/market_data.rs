use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Chain-neutral identity for a market-data source.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SourceId(pub String);

/// Normalized pool state. Reserves are integer base units; never use floating point
/// for token amounts. Token addresses/symbols must be verified by the adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoolState {
    pub pool_id: String,
    pub venue: String,
    pub network: String,
    pub asset_a: String,
    pub asset_b: String,
    pub reserve_a: u128,
    pub reserve_b: u128,
    pub fee_bps: u32,
}

/// A complete normalized observation emitted by one source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarketDataSnapshot {
    pub source_id: SourceId,
    pub sequence: u64,
    pub observed_at_unix: u64,
    pub network: String,
    pub pools: Vec<PoolState>,
}

impl MarketDataSnapshot {
    pub fn validate(&self) -> Result<(), MarketDataError> {
        if self.source_id.0.trim().is_empty()
            || self.network.trim().is_empty()
            || self.sequence == 0
            || self.pools.is_empty()
        {
            return Err(MarketDataError::InvalidSnapshot(
                "missing source, network, sequence or pools".into(),
            ));
        }

        let mut ids = std::collections::BTreeSet::new();
        for pool in &self.pools {
            if pool.pool_id.trim().is_empty()
                || pool.venue.trim().is_empty()
                || pool.asset_a.trim().is_empty()
                || pool.asset_b.trim().is_empty()
                || pool.asset_a == pool.asset_b
            {
                return Err(MarketDataError::InvalidSnapshot(
                    "invalid pool identity or assets".into(),
                ));
            }
            if pool.network != self.network {
                return Err(MarketDataError::InvalidSnapshot(
                    "pool network differs from snapshot network".into(),
                ));
            }
            if pool.reserve_a == 0 || pool.reserve_b == 0 {
                return Err(MarketDataError::InvalidSnapshot(
                    "pool reserves must be non-zero".into(),
                ));
            }
            if pool.fee_bps >= 10_000 {
                return Err(MarketDataError::InvalidSnapshot(
                    "pool fee must be below 10000 bps".into(),
                ));
            }
            if !ids.insert(&pool.pool_id) {
                return Err(MarketDataError::InvalidSnapshot(
                    "duplicate pool identifier".into(),
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceStatus {
    Healthy,
    Degraded,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceHealth {
    pub source_id: SourceId,
    pub status: SourceStatus,
    pub checked_at_unix: u64,
    pub last_success_at_unix: Option<u64>,
    pub detail: Option<String>,
}

impl SourceHealth {
    pub fn is_usable(&self, now_unix: u64, max_age_secs: u64) -> bool {
        self.status == SourceStatus::Healthy
            && self
                .last_success_at_unix
                .is_some_and(|t| now_unix >= t && now_unix - t <= max_age_secs)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreshnessPolicy {
    pub max_snapshot_age_secs: u64,
}

impl FreshnessPolicy {
    pub fn accepts(&self, snapshot: &MarketDataSnapshot, now_unix: u64) -> bool {
        now_unix >= snapshot.observed_at_unix
            && now_unix - snapshot.observed_at_unix <= self.max_snapshot_age_secs
    }
}

/// Per-source monotonic sequence tracker. Persist its state in the storage layer
/// before production use; this in-memory implementation is for the core contract.
#[derive(Debug, Default)]
pub struct SequenceTracker {
    last_sequence: BTreeMap<SourceId, u64>,
}

impl SequenceTracker {
    pub fn accept(&mut self, snapshot: &MarketDataSnapshot) -> Result<(), MarketDataError> {
        snapshot.validate()?;
        if let Some(last) = self.last_sequence.get(&snapshot.source_id) {
            if snapshot.sequence <= *last {
                return Err(MarketDataError::OutOfOrder {
                    source_id: snapshot.source_id.0.clone(),
                    received: snapshot.sequence,
                    last: *last,
                });
            }
        }
        self.last_sequence
            .insert(snapshot.source_id.clone(), snapshot.sequence);
        Ok(())
    }

    pub fn last_sequence(&self, source: &SourceId) -> Option<u64> {
        self.last_sequence.get(source).copied()
    }
}

/// Bounded deterministic replay buffer. It is not a durable production store.
#[derive(Debug)]
pub struct ReplayBuffer {
    capacity: usize,
    snapshots: VecDeque<MarketDataSnapshot>,
}

impl ReplayBuffer {
    pub fn new(capacity: usize) -> Result<Self, MarketDataError> {
        if capacity == 0 {
            return Err(MarketDataError::InvalidConfiguration(
                "replay capacity must be positive".into(),
            ));
        }
        Ok(Self {
            capacity,
            snapshots: VecDeque::with_capacity(capacity),
        })
    }

    pub fn push(&mut self, snapshot: MarketDataSnapshot) -> Result<(), MarketDataError> {
        snapshot.validate()?;
        if self.snapshots.len() == self.capacity {
            self.snapshots.pop_front();
        }
        self.snapshots.push_back(snapshot);
        Ok(())
    }

    pub fn iter(&self) -> impl Iterator<Item = &MarketDataSnapshot> {
        self.snapshots.iter()
    }

    pub fn len(&self) -> usize {
        self.snapshots.len()
    }
    pub fn is_empty(&self) -> bool {
        self.snapshots.is_empty()
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum MarketDataError {
    #[error("invalid market-data snapshot: {0}")]
    InvalidSnapshot(String),
    #[error("invalid market-data configuration: {0}")]
    InvalidConfiguration(String),
    #[error("out-of-order snapshot from {source_id}: received {received}, last accepted {last}")]
    OutOfOrder {
        source_id: String,
        received: u64,
        last: u64,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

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
                asset_a: "asset-a".into(),
                asset_b: "asset-b".into(),
                reserve_a: 1_000,
                reserve_b: 2_000,
                fee_bps: 30,
            }],
        }
    }

    #[test]
    fn validates_normalized_snapshot() {
        assert!(snapshot(1, 100).validate().is_ok());
    }

    #[test]
    fn rejects_zero_reserve() {
        let mut value = snapshot(1, 100);
        value.pools[0].reserve_a = 0;
        assert!(matches!(
            value.validate(),
            Err(MarketDataError::InvalidSnapshot(_))
        ));
    }

    #[test]
    fn rejects_duplicate_pool_ids() {
        let mut value = snapshot(1, 100);
        value.pools.push(value.pools[0].clone());
        assert!(matches!(
            value.validate(),
            Err(MarketDataError::InvalidSnapshot(_))
        ));
    }

    #[test]
    fn rejects_out_of_order_sequence() {
        let mut tracker = SequenceTracker::default();
        assert!(tracker.accept(&snapshot(2, 100)).is_ok());
        assert!(matches!(
            tracker.accept(&snapshot(2, 101)),
            Err(MarketDataError::OutOfOrder { .. })
        ));
        assert!(matches!(
            tracker.accept(&snapshot(1, 102)),
            Err(MarketDataError::OutOfOrder { .. })
        ));
    }

    #[test]
    fn freshness_rejects_old_or_future_snapshots() {
        let policy = FreshnessPolicy {
            max_snapshot_age_secs: 10,
        };
        assert!(policy.accepts(&snapshot(1, 100), 110));
        assert!(!policy.accepts(&snapshot(1, 100), 111));
        assert!(!policy.accepts(&snapshot(1, 111), 110));
    }

    #[test]
    fn source_health_requires_healthy_recent_success() {
        let health = SourceHealth {
            source_id: SourceId("fixture-source".into()),
            status: SourceStatus::Healthy,
            checked_at_unix: 105,
            last_success_at_unix: Some(100),
            detail: None,
        };
        assert!(health.is_usable(110, 10));
        assert!(!health.is_usable(111, 10));
    }

    #[test]
    fn replay_buffer_is_bounded_and_ordered() {
        let mut replay = ReplayBuffer::new(2).unwrap();
        replay.push(snapshot(1, 100)).unwrap();
        replay.push(snapshot(2, 101)).unwrap();
        replay.push(snapshot(3, 102)).unwrap();
        let sequences: Vec<u64> = replay.iter().map(|s| s.sequence).collect();
        assert_eq!(sequences, vec![2, 3]);
    }
}
