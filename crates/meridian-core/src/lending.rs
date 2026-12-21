use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

const BPS_DENOMINATOR: u128 = 10_000;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LendingError {
    #[error("lending protocol {0} has not passed audit verification")]
    UnverifiedProtocol(String),
    #[error("invalid lending snapshot: {0}")]
    InvalidSnapshot(String),
    #[error("lending adapter unavailable: {0}")]
    Unavailable(String),
}

/// Verified lending protocol metadata and liquidation parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LendingProtocolDescriptor {
    pub protocol_id: String,
    pub network: String,
    pub audit_verified: bool,
    pub allowed_debt_assets: BTreeSet<String>,
    pub allowed_collateral_assets: BTreeSet<String>,
    pub liquidation_bonus_bps: u32,
    pub close_factor_bps: u32,
}

impl LendingProtocolDescriptor {
    pub fn validate(&self) -> Result<(), LendingError> {
        if self.protocol_id.trim().is_empty() || self.network.trim().is_empty() {
            return Err(LendingError::InvalidSnapshot(
                "protocol_id and network must be non-empty".into(),
            ));
        }
        if !self.audit_verified {
            return Err(LendingError::UnverifiedProtocol(self.protocol_id.clone()));
        }
        if self.allowed_debt_assets.is_empty() || self.allowed_collateral_assets.is_empty() {
            return Err(LendingError::InvalidSnapshot(
                "allowed_debt_assets and allowed_collateral_assets must not be empty".into(),
            ));
        }
        if self.liquidation_bonus_bps >= BPS_DENOMINATOR as u32 {
            return Err(LendingError::InvalidSnapshot(
                "liquidation_bonus_bps must be below 10000".into(),
            ));
        }
        if self.close_factor_bps == 0 || self.close_factor_bps > BPS_DENOMINATOR as u32 {
            return Err(LendingError::InvalidSnapshot(
                "close_factor_bps must be in 1..=10000".into(),
            ));
        }
        Ok(())
    }
}

/// Normalized lending position with integer base amounts and quote valuations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LendingPosition {
    pub position_id: String,
    pub protocol_id: String,
    pub network: String,
    pub borrower: String,
    pub debt_asset: String,
    pub collateral_asset: String,
    pub debt_amount: u128,
    pub collateral_amount: u128,
    pub debt_value_quote: u128,
    pub collateral_value_quote: u128,
    pub liquidation_threshold_bps: u32,
    pub observed_at_unix: u64,
}

impl LendingPosition {
    /// Computes health factor in basis points (`10_000` == 1.00).
    /// Returns `None` if `debt_value_quote == 0` or arithmetic overflows.
    pub fn health_factor_bps(&self) -> Option<u128> {
        if self.debt_value_quote == 0 {
            return None;
        }
        let weighted_collateral = self
            .collateral_value_quote
            .checked_mul(u128::from(self.liquidation_threshold_bps))?;
        Some(weighted_collateral / self.debt_value_quote)
    }

    pub fn is_liquidatable(&self) -> bool {
        self.debt_amount > 0
            && self.collateral_amount > 0
            && self
                .health_factor_bps()
                .is_some_and(|hf| hf < BPS_DENOMINATOR)
    }
}

/// Validated snapshot of lending positions from a verified lending adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LendingSnapshot {
    pub protocol_id: String,
    pub network: String,
    pub sequence: u64,
    pub observed_at_unix: u64,
    pub positions: Vec<LendingPosition>,
}

impl LendingSnapshot {
    pub fn validate(&self, protocol: &LendingProtocolDescriptor) -> Result<(), LendingError> {
        protocol.validate()?;

        if self.protocol_id != protocol.protocol_id || self.network != protocol.network {
            return Err(LendingError::InvalidSnapshot(
                "lending snapshot protocol or network mismatch".into(),
            ));
        }
        if self.sequence == 0 {
            return Err(LendingError::InvalidSnapshot(
                "lending snapshot sequence must be positive".into(),
            ));
        }

        let mut seen = BTreeSet::new();
        for pos in &self.positions {
            if pos.position_id.trim().is_empty()
                || pos.borrower.trim().is_empty()
                || pos.debt_asset.trim().is_empty()
                || pos.collateral_asset.trim().is_empty()
            {
                return Err(LendingError::InvalidSnapshot(
                    "position identifiers and assets must be non-empty".into(),
                ));
            }
            if pos.protocol_id != self.protocol_id || pos.network != self.network {
                return Err(LendingError::InvalidSnapshot(
                    "position protocol or network differs from snapshot".into(),
                ));
            }
            if pos.liquidation_threshold_bps == 0
                || pos.liquidation_threshold_bps > BPS_DENOMINATOR as u32
            {
                return Err(LendingError::InvalidSnapshot(
                    "liquidation_threshold_bps must be in 1..=10000".into(),
                ));
            }
            if !seen.insert(&pos.position_id) {
                return Err(LendingError::InvalidSnapshot(
                    "duplicate position_id in lending snapshot".into(),
                ));
            }
        }
        Ok(())
    }
}

/// Verified lending adapter boundary. Live network adapters must validate protocol
/// addresses, oracle prices, and ledger state before returning a `LendingSnapshot`.
pub trait LendingAdapter: Send + Sync {
    fn protocol(&self) -> &LendingProtocolDescriptor;
    fn snapshot_positions(&self) -> Result<LendingSnapshot, LendingError>;
}

/// Deterministic in-memory lending adapter for testing, replay, and paper workflows.
#[derive(Debug, Clone)]
pub struct InMemoryLendingAdapter {
    protocol: LendingProtocolDescriptor,
    snapshot: LendingSnapshot,
}

impl InMemoryLendingAdapter {
    pub fn new(
        protocol: LendingProtocolDescriptor,
        snapshot: LendingSnapshot,
    ) -> Result<Self, LendingError> {
        snapshot.validate(&protocol)?;
        Ok(Self { protocol, snapshot })
    }
}

impl LendingAdapter for InMemoryLendingAdapter {
    fn protocol(&self) -> &LendingProtocolDescriptor {
        &self.protocol
    }

    fn snapshot_positions(&self) -> Result<LendingSnapshot, LendingError> {
        Ok(self.snapshot.clone())
    }
}
