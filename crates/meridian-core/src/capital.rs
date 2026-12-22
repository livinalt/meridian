use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::model::AssetId;
use crate::strategy::StrategyId;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortfolioRiskPolicy {
    pub max_total_exposure: u128,
    pub default_asset_exposure: Option<u128>,
    pub max_asset_exposure: BTreeMap<AssetId, u128>,
    pub max_strategy_exposure: BTreeMap<StrategyId, u128>,
    pub max_concurrent_reservations: usize,
    pub max_daily_drawdown: i128,
    pub reservation_ttl_secs: u64,
}

impl PortfolioRiskPolicy {
    pub fn validate(&self) -> Result<(), CapitalError> {
        if self.max_total_exposure == 0 {
            return Err(CapitalError::InvalidPolicy(
                "max_total_exposure must be positive".into(),
            ));
        }
        if self.max_concurrent_reservations == 0 {
            return Err(CapitalError::InvalidPolicy(
                "max_concurrent_reservations must be positive".into(),
            ));
        }
        if self.max_daily_drawdown <= 0 {
            return Err(CapitalError::InvalidPolicy(
                "max_daily_drawdown must be positive".into(),
            ));
        }
        if self.reservation_ttl_secs == 0 {
            return Err(CapitalError::InvalidPolicy(
                "reservation_ttl_secs must be positive".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReservationStatus {
    Active,
    Settled,
    Released,
    Expired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapitalReservation {
    pub reservation_id: String,
    pub candidate_id: String,
    pub strategy_id: StrategyId,
    pub asset: AssetId,
    pub amount: u128,
    pub created_at_unix: u64,
    pub expires_at_unix: u64,
    pub status: ReservationStatus,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CapitalError {
    #[error("invalid portfolio risk policy: {0}")]
    InvalidPolicy(String),
    #[error("invalid reservation amount")]
    InvalidAmount,
    #[error("duplicate reservation for candidate: {0}")]
    DuplicateReservation(String),
    #[error("daily portfolio drawdown limit reached")]
    DailyLossLimitReached,
    #[error("maximum concurrent reservations reached")]
    MaxConcurrentReservationsReached,
    #[error("total portfolio exposure limit exceeded")]
    TotalExposureExceeded,
    #[error("asset exposure limit exceeded for {0}")]
    AssetExposureExceeded(String),
    #[error("strategy exposure limit exceeded for {0}")]
    StrategyExposureExceeded(String),
    #[error(
        "insufficient available balance for {asset}: requested {requested}, available {available}"
    )]
    InsufficientBalance {
        asset: String,
        requested: u128,
        available: u128,
    },
    #[error("reservation not found: {0}")]
    ReservationNotFound(String),
    #[error("reservation {0} is not active")]
    ReservationNotActive(String),
}

/// Shared capital manager enforcing reservations, idempotency, and portfolio-wide
/// exposure and drawdown limits across all strategies.
#[derive(Debug, Clone)]
pub struct CapitalManager {
    policy: PortfolioRiskPolicy,
    balances: BTreeMap<AssetId, u128>,
    reservations: BTreeMap<String, CapitalReservation>,
    candidate_index: BTreeMap<String, String>,
    realized_daily_pnl: i128,
    next_seq: u64,
}

impl CapitalManager {
    pub fn new(
        policy: PortfolioRiskPolicy,
        initial_balances: BTreeMap<AssetId, u128>,
    ) -> Result<Self, CapitalError> {
        policy.validate()?;
        Ok(Self {
            policy,
            balances: initial_balances,
            reservations: BTreeMap::new(),
            candidate_index: BTreeMap::new(),
            realized_daily_pnl: 0,
            next_seq: 1,
        })
    }

    pub fn policy(&self) -> &PortfolioRiskPolicy {
        &self.policy
    }

    pub fn realized_daily_pnl(&self) -> i128 {
        self.realized_daily_pnl
    }

    pub fn available_balance(&self, asset: &AssetId) -> u128 {
        self.balances.get(asset).copied().unwrap_or(0)
    }

    pub fn total_reserved(&self) -> u128 {
        self.reservations
            .values()
            .filter(|r| r.status == ReservationStatus::Active)
            .map(|r| r.amount)
            .sum()
    }

    pub fn asset_reserved(&self, asset: &AssetId) -> u128 {
        self.reservations
            .values()
            .filter(|r| r.status == ReservationStatus::Active && &r.asset == asset)
            .map(|r| r.amount)
            .sum()
    }

    pub fn strategy_reserved(&self, strategy_id: &str) -> u128 {
        self.reservations
            .values()
            .filter(|r| r.status == ReservationStatus::Active && r.strategy_id == strategy_id)
            .map(|r| r.amount)
            .sum()
    }

    pub fn active_reservations_count(&self) -> usize {
        self.reservations
            .values()
            .filter(|r| r.status == ReservationStatus::Active)
            .count()
    }

    /// Expires any active reservations whose `expires_at_unix <= now_unix` and
    /// returns their reserved capital to available balances.
    pub fn expire_stale(&mut self, now_unix: u64) -> usize {
        let expired_ids: Vec<String> = self
            .reservations
            .values()
            .filter(|r| r.status == ReservationStatus::Active && r.expires_at_unix <= now_unix)
            .map(|r| r.reservation_id.clone())
            .collect();

        for id in &expired_ids {
            if let Some(res) = self.reservations.get_mut(id) {
                res.status = ReservationStatus::Expired;
                let entry = self.balances.entry(res.asset.clone()).or_insert(0);
                *entry = entry.saturating_add(res.amount);
            }
        }
        expired_ids.len()
    }

    pub fn reserve(
        &mut self,
        candidate_id: &str,
        strategy_id: &str,
        asset: &AssetId,
        amount: u128,
        now_unix: u64,
    ) -> Result<CapitalReservation, CapitalError> {
        self.expire_stale(now_unix);

        if amount == 0 {
            return Err(CapitalError::InvalidAmount);
        }
        if self.realized_daily_pnl <= -self.policy.max_daily_drawdown {
            return Err(CapitalError::DailyLossLimitReached);
        }
        if self.candidate_index.contains_key(candidate_id) {
            return Err(CapitalError::DuplicateReservation(candidate_id.to_string()));
        }
        if self.active_reservations_count() >= self.policy.max_concurrent_reservations {
            return Err(CapitalError::MaxConcurrentReservationsReached);
        }

        let new_total = self
            .total_reserved()
            .checked_add(amount)
            .ok_or(CapitalError::TotalExposureExceeded)?;
        if new_total > self.policy.max_total_exposure {
            return Err(CapitalError::TotalExposureExceeded);
        }

        if let Some(asset_cap) = self
            .policy
            .max_asset_exposure
            .get(asset)
            .copied()
            .or(self.policy.default_asset_exposure)
        {
            let new_asset = self
                .asset_reserved(asset)
                .checked_add(amount)
                .ok_or_else(|| CapitalError::AssetExposureExceeded(asset.0.clone()))?;
            if new_asset > asset_cap {
                return Err(CapitalError::AssetExposureExceeded(asset.0.clone()));
            }
        }

        if let Some(strategy_cap) = self.policy.max_strategy_exposure.get(strategy_id).copied() {
            let new_strat = self
                .strategy_reserved(strategy_id)
                .checked_add(amount)
                .ok_or_else(|| CapitalError::StrategyExposureExceeded(strategy_id.to_string()))?;
            if new_strat > strategy_cap {
                return Err(CapitalError::StrategyExposureExceeded(
                    strategy_id.to_string(),
                ));
            }
        }

        let available = self.available_balance(asset);
        if available < amount {
            return Err(CapitalError::InsufficientBalance {
                asset: asset.0.clone(),
                requested: amount,
                available,
            });
        }

        self.balances.insert(asset.clone(), available - amount);

        let reservation_id = format!("res-{}", self.next_seq);
        self.next_seq += 1;

        let reservation = CapitalReservation {
            reservation_id: reservation_id.clone(),
            candidate_id: candidate_id.to_string(),
            strategy_id: strategy_id.to_string(),
            asset: asset.clone(),
            amount,
            created_at_unix: now_unix,
            expires_at_unix: now_unix.saturating_add(self.policy.reservation_ttl_secs),
            status: ReservationStatus::Active,
        };

        self.candidate_index
            .insert(candidate_id.to_string(), reservation_id.clone());
        self.reservations
            .insert(reservation_id, reservation.clone());

        Ok(reservation)
    }

    pub fn release(&mut self, reservation_id: &str) -> Result<(), CapitalError> {
        let res = self
            .reservations
            .get_mut(reservation_id)
            .ok_or_else(|| CapitalError::ReservationNotFound(reservation_id.to_string()))?;

        if res.status != ReservationStatus::Active {
            return Err(CapitalError::ReservationNotActive(
                reservation_id.to_string(),
            ));
        }

        res.status = ReservationStatus::Released;
        let entry = self.balances.entry(res.asset.clone()).or_insert(0);
        *entry = entry.saturating_add(res.amount);
        Ok(())
    }

    pub fn settle(
        &mut self,
        reservation_id: &str,
        returned_amount: u128,
        realized_pnl: i128,
    ) -> Result<(), CapitalError> {
        let res = self
            .reservations
            .get_mut(reservation_id)
            .ok_or_else(|| CapitalError::ReservationNotFound(reservation_id.to_string()))?;

        if res.status != ReservationStatus::Active {
            return Err(CapitalError::ReservationNotActive(
                reservation_id.to_string(),
            ));
        }

        res.status = ReservationStatus::Settled;
        let entry = self.balances.entry(res.asset.clone()).or_insert(0);
        *entry = entry.saturating_add(returned_amount);
        self.realized_daily_pnl = self.realized_daily_pnl.saturating_add(realized_pnl);
        Ok(())
    }

    pub fn get_reservation(&self, reservation_id: &str) -> Option<&CapitalReservation> {
        self.reservations.get(reservation_id)
    }

    pub fn active_reservations(&self) -> Vec<CapitalReservation> {
        self.reservations
            .values()
            .filter(|r| r.status == ReservationStatus::Active)
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_policy() -> PortfolioRiskPolicy {
        let mut max_asset_exposure = BTreeMap::new();
        max_asset_exposure.insert(AssetId::new("XLM"), 8_000);

        let mut max_strategy_exposure = BTreeMap::new();
        max_strategy_exposure.insert("strat-a".into(), 6_000);

        PortfolioRiskPolicy {
            max_total_exposure: 10_000,
            default_asset_exposure: Some(5_000),
            max_asset_exposure,
            max_strategy_exposure,
            max_concurrent_reservations: 3,
            max_daily_drawdown: 1_000,
            reservation_ttl_secs: 60,
        }
    }

    fn initial_balances() -> BTreeMap<AssetId, u128> {
        let mut map = BTreeMap::new();
        map.insert(AssetId::new("XLM"), 20_000);
        map.insert(AssetId::new("USDC"), 15_000);
        map
    }

    #[test]
    fn reserves_settles_and_releases_capital_cleanly() {
        let mut mgr = CapitalManager::new(default_policy(), initial_balances()).unwrap();
        let xlm = AssetId::new("XLM");

        let res = mgr.reserve("cand-1", "strat-a", &xlm, 4_000, 100).unwrap();
        assert_eq!(mgr.available_balance(&xlm), 16_000);
        assert_eq!(mgr.total_reserved(), 4_000);
        assert_eq!(mgr.active_reservations_count(), 1);

        // Settle with +150 profit
        mgr.settle(&res.reservation_id, 4_150, 150).unwrap();
        assert_eq!(mgr.available_balance(&xlm), 20_150);
        assert_eq!(mgr.total_reserved(), 0);
        assert_eq!(mgr.realized_daily_pnl(), 150);

        // Reserve and release
        let res2 = mgr.reserve("cand-2", "strat-a", &xlm, 2_000, 110).unwrap();
        mgr.release(&res2.reservation_id).unwrap();
        assert_eq!(mgr.available_balance(&xlm), 20_150);
        assert_eq!(mgr.total_reserved(), 0);
    }

    #[test]
    fn enforces_idempotency_exposure_and_drawdown_limits() {
        let mut mgr = CapitalManager::new(default_policy(), initial_balances()).unwrap();
        let xlm = AssetId::new("XLM");
        let usdc = AssetId::new("USDC");

        let r1 = mgr.reserve("cand-1", "strat-a", &xlm, 4_500, 100).unwrap();

        // Duplicate candidate_id rejected
        assert!(matches!(
            mgr.reserve("cand-1", "strat-a", &xlm, 500, 101),
            Err(CapitalError::DuplicateReservation(_))
        ));

        // Strategy cap (6_000) exceeded (4_500 + 1_501 = 6_001 > 6_000)
        assert!(matches!(
            mgr.reserve("cand-2", "strat-a", &xlm, 1_501, 101),
            Err(CapitalError::StrategyExposureExceeded(_))
        ));

        // Asset cap (default 5_000 for USDC) exceeded (total 4_500 + 5_001 = 9_501 <= 10_000)
        assert!(matches!(
            mgr.reserve("cand-3", "strat-b", &usdc, 5_001, 101),
            Err(CapitalError::AssetExposureExceeded(_))
        ));

        // Total exposure cap (10_000) exceeded (4_500 + 5_000 = 9_500, then +501 = 10_001)
        assert!(mgr.reserve("cand-4", "strat-b", &usdc, 5_000, 101).is_ok());
        assert!(matches!(
            mgr.reserve("cand-5", "strat-b", &xlm, 501, 101),
            Err(CapitalError::TotalExposureExceeded)
        ));

        // Settle r1 with loss >= max_daily_drawdown (1_000)
        mgr.settle(&r1.reservation_id, 4_000, -1_000).unwrap();
        assert!(matches!(
            mgr.reserve("cand-6", "strat-a", &xlm, 100, 102),
            Err(CapitalError::DailyLossLimitReached)
        ));
    }

    #[test]
    fn expires_stale_reservations_and_restores_balance() {
        let mut mgr = CapitalManager::new(default_policy(), initial_balances()).unwrap();
        let xlm = AssetId::new("XLM");

        let r1 = mgr.reserve("cand-1", "strat-a", &xlm, 4_000, 100).unwrap();
        assert_eq!(mgr.available_balance(&xlm), 16_000);

        // At t=160 (100 + 60 ttl), r1 expires automatically on next reserve/expire_stale
        let expired = mgr.expire_stale(160);
        assert_eq!(expired, 1);
        assert_eq!(mgr.available_balance(&xlm), 20_000);
        assert_eq!(
            mgr.get_reservation(&r1.reservation_id).unwrap().status,
            ReservationStatus::Expired
        );
    }
}
