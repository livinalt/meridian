use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::capital::{CapitalError, CapitalManager};
use crate::paper_trading::PnlKind;
use crate::risk::ExecutionMode;
use crate::strategy::OpportunityCandidate;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SigningPolicy {
    pub live_signing_enabled: bool,
    pub allowed_networks: BTreeSet<String>,
    pub allowed_contracts: BTreeSet<String>,
    pub max_fee_stroops: u64,
    pub max_retries: u32,
    pub require_simulation: bool,
}

impl Default for SigningPolicy {
    fn default() -> Self {
        Self {
            live_signing_enabled: false,
            allowed_networks: BTreeSet::new(),
            allowed_contracts: BTreeSet::new(),
            max_fee_stroops: 100_000,
            max_retries: 2,
            require_simulation: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionPolicy {
    pub signing: SigningPolicy,
    pub min_simulated_net_profit: i128,
}

impl ExecutionPolicy {
    pub fn validate(&self) -> Result<(), ExecutionError> {
        if self.signing.allowed_networks.is_empty() || self.signing.allowed_contracts.is_empty() {
            return Err(ExecutionError::InvalidPolicy(
                "allowed_networks and allowed_contracts must not be empty".into(),
            ));
        }
        if self.signing.max_fee_stroops == 0 {
            return Err(ExecutionError::InvalidPolicy(
                "max_fee_stroops must be positive".into(),
            ));
        }
        if self.signing.live_signing_enabled && !self.signing.require_simulation {
            return Err(ExecutionError::InvalidPolicy(
                "live_signing_enabled requires require_simulation = true".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecutionRequest {
    pub idempotency_key: String,
    pub reservation_id: String,
    pub candidate: OpportunityCandidate,
    pub network: String,
    pub target_contract: String,
    pub max_fee_stroops: u64,
    pub mode: ExecutionMode,
    pub kill_switch_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulationResult {
    pub success: bool,
    pub estimated_fee_stroops: u64,
    pub simulated_net_profit: i128,
    pub pnl_kind: PnlKind,
    pub diagnostic: Option<String>,
}

/// Signed transaction envelope. Never contains raw private key material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedTransaction {
    pub tx_hash: String,
    pub payload_bytes: Vec<u8>,
    pub signer_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmissionResult {
    pub tx_hash: String,
    pub ledger: u64,
    pub returned_amount: u128,
    pub realized_pnl: i128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionStatus {
    SimulatedOnly,
    Settled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionRecord {
    pub idempotency_key: String,
    pub reservation_id: String,
    pub candidate_id: String,
    pub mode: ExecutionMode,
    pub status: ExecutionStatus,
    pub pnl_kind: PnlKind,
    pub net_profit: i128,
    pub tx_hash: Option<String>,
    pub attempts: u32,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ExecutionError {
    #[error("invalid execution policy: {0}")]
    InvalidPolicy(String),
    #[error("kill switch is active; execution halted")]
    KillSwitchActive,
    #[error("duplicate submission rejected for idempotency key: {0}")]
    DuplicateSubmission(String),
    #[error("network {0} is not allowlisted")]
    NetworkNotAllowed(String),
    #[error("contract {0} is not allowlisted")]
    ContractNotAllowed(String),
    #[error("requested fee {requested} exceeds policy max {max}")]
    FeeTooHigh { requested: u64, max: u64 },
    #[error("live signing is disabled by policy")]
    LiveSigningDisabled,
    #[error("transaction simulation failed: {0}")]
    SimulationFailed(String),
    #[error("transient submission error: {0}")]
    TransientSubmission(String),
    #[error("submission failed after {attempts} attempts: {reason}")]
    SubmissionFailed { attempts: u32, reason: String },
    #[error("signing failed: {0}")]
    SigningFailed(String),
    #[error(transparent)]
    Capital(#[from] CapitalError),
}

/// Isolated transaction signing interface. Implementations must keep private keys
/// outside core logs, structs, and source control.
pub trait TransactionSigner: Send + Sync {
    fn signer_id(&self) -> &str;
    fn sign(&self, network: &str, unsigned_xdr: &[u8])
        -> Result<SignedTransaction, ExecutionError>;
}

/// Stellar / Soroban execution adapter boundary.
pub trait StellarExecutionAdapter: Send + Sync {
    fn simulate(&self, request: &ExecutionRequest) -> Result<SimulationResult, ExecutionError>;
    fn build_unsigned_xdr(
        &self,
        request: &ExecutionRequest,
        simulation: &SimulationResult,
    ) -> Result<Vec<u8>, ExecutionError>;
    fn submit_signed(
        &self,
        network: &str,
        signed: &SignedTransaction,
    ) -> Result<SubmissionResult, ExecutionError>;
}

/// Coordinates simulation, policy gates, bounded retries, signing isolation,
/// idempotency, and capital settlement.
#[derive(Debug, Clone)]
pub struct ExecutionCoordinator {
    policy: ExecutionPolicy,
    submitted_keys: BTreeSet<String>,
    records: BTreeMap<String, ExecutionRecord>,
}

impl ExecutionCoordinator {
    pub fn new(policy: ExecutionPolicy) -> Result<Self, ExecutionError> {
        policy.validate()?;
        Ok(Self {
            policy,
            submitted_keys: BTreeSet::new(),
            records: BTreeMap::new(),
        })
    }

    pub fn policy(&self) -> &ExecutionPolicy {
        &self.policy
    }

    pub fn get_record(&self, idempotency_key: &str) -> Option<&ExecutionRecord> {
        self.records.get(idempotency_key)
    }

    pub fn execute(
        &mut self,
        request: ExecutionRequest,
        adapter: &dyn StellarExecutionAdapter,
        signer: &dyn TransactionSigner,
        capital_manager: &mut CapitalManager,
    ) -> Result<ExecutionRecord, ExecutionError> {
        if request.kill_switch_active {
            let _ = capital_manager.release(&request.reservation_id);
            return Err(ExecutionError::KillSwitchActive);
        }

        if self.submitted_keys.contains(&request.idempotency_key) {
            return Err(ExecutionError::DuplicateSubmission(request.idempotency_key));
        }

        if !self
            .policy
            .signing
            .allowed_networks
            .contains(&request.network)
        {
            let _ = capital_manager.release(&request.reservation_id);
            return Err(ExecutionError::NetworkNotAllowed(request.network));
        }

        if !self
            .policy
            .signing
            .allowed_contracts
            .contains(&request.target_contract)
        {
            let _ = capital_manager.release(&request.reservation_id);
            return Err(ExecutionError::ContractNotAllowed(request.target_contract));
        }

        if request.max_fee_stroops > self.policy.signing.max_fee_stroops {
            let _ = capital_manager.release(&request.reservation_id);
            return Err(ExecutionError::FeeTooHigh {
                requested: request.max_fee_stroops,
                max: self.policy.signing.max_fee_stroops,
            });
        }

        if request.mode == ExecutionMode::Live && !self.policy.signing.live_signing_enabled {
            let _ = capital_manager.release(&request.reservation_id);
            return Err(ExecutionError::LiveSigningDisabled);
        }

        let sim = adapter.simulate(&request)?;
        if !sim.success {
            let _ = capital_manager.release(&request.reservation_id);
            return Err(ExecutionError::SimulationFailed(
                sim.diagnostic
                    .unwrap_or_else(|| "simulation returned success=false".into()),
            ));
        }
        if sim.estimated_fee_stroops > request.max_fee_stroops {
            let _ = capital_manager.release(&request.reservation_id);
            return Err(ExecutionError::SimulationFailed(
                "simulated fee exceeds request max_fee_stroops".into(),
            ));
        }
        if sim.simulated_net_profit < self.policy.min_simulated_net_profit {
            let _ = capital_manager.release(&request.reservation_id);
            return Err(ExecutionError::SimulationFailed(
                "simulated net profit below policy minimum".into(),
            ));
        }

        if request.mode != ExecutionMode::Live {
            capital_manager.release(&request.reservation_id)?;
            self.submitted_keys.insert(request.idempotency_key.clone());
            let record = ExecutionRecord {
                idempotency_key: request.idempotency_key.clone(),
                reservation_id: request.reservation_id,
                candidate_id: request.candidate.id,
                mode: request.mode,
                status: ExecutionStatus::SimulatedOnly,
                pnl_kind: PnlKind::Simulated,
                net_profit: sim.simulated_net_profit,
                tx_hash: None,
                attempts: 0,
            };
            self.records.insert(request.idempotency_key, record.clone());
            return Ok(record);
        }

        let unsigned_xdr = adapter.build_unsigned_xdr(&request, &sim)?;
        let signed = signer.sign(&request.network, &unsigned_xdr)?;

        let max_attempts = self.policy.signing.max_retries.saturating_add(1);
        let mut last_err = String::new();

        for attempt in 1..=max_attempts {
            match adapter.submit_signed(&request.network, &signed) {
                Ok(submission) => {
                    capital_manager.settle(
                        &request.reservation_id,
                        submission.returned_amount,
                        submission.realized_pnl,
                    )?;
                    self.submitted_keys.insert(request.idempotency_key.clone());
                    let record = ExecutionRecord {
                        idempotency_key: request.idempotency_key.clone(),
                        reservation_id: request.reservation_id,
                        candidate_id: request.candidate.id,
                        mode: ExecutionMode::Live,
                        status: ExecutionStatus::Settled,
                        pnl_kind: PnlKind::Realized,
                        net_profit: submission.realized_pnl,
                        tx_hash: Some(submission.tx_hash),
                        attempts: attempt,
                    };
                    self.records.insert(request.idempotency_key, record.clone());
                    return Ok(record);
                }
                Err(ExecutionError::TransientSubmission(msg)) => {
                    last_err = msg;
                }
                Err(other) => {
                    let _ = capital_manager.release(&request.reservation_id);
                    return Err(other);
                }
            }
        }

        let _ = capital_manager.release(&request.reservation_id);
        Err(ExecutionError::SubmissionFailed {
            attempts: max_attempts,
            reason: last_err,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;
    use crate::capital::PortfolioRiskPolicy;
    use crate::model::{AssetId, ExecutionDomain};

    struct MockSigner;

    impl TransactionSigner for MockSigner {
        fn signer_id(&self) -> &str {
            "mock-hsm-signer"
        }

        fn sign(
            &self,
            _network: &str,
            unsigned_xdr: &[u8],
        ) -> Result<SignedTransaction, ExecutionError> {
            Ok(SignedTransaction {
                tx_hash: "tx-hash-001".into(),
                payload_bytes: unsigned_xdr.to_vec(),
                signer_id: self.signer_id().into(),
            })
        }
    }

    struct MockStellarAdapter {
        sim_success: bool,
        sim_net_profit: i128,
        transient_failures_before_ok: u32,
        attempts: AtomicU32,
        returned_amount: u128,
        realized_pnl: i128,
    }

    impl StellarExecutionAdapter for MockStellarAdapter {
        fn simulate(
            &self,
            _request: &ExecutionRequest,
        ) -> Result<SimulationResult, ExecutionError> {
            Ok(SimulationResult {
                success: self.sim_success,
                estimated_fee_stroops: 1_000,
                simulated_net_profit: self.sim_net_profit,
                pnl_kind: PnlKind::Simulated,
                diagnostic: None,
            })
        }

        fn build_unsigned_xdr(
            &self,
            request: &ExecutionRequest,
            _simulation: &SimulationResult,
        ) -> Result<Vec<u8>, ExecutionError> {
            Ok(request.idempotency_key.as_bytes().to_vec())
        }

        fn submit_signed(
            &self,
            _network: &str,
            signed: &SignedTransaction,
        ) -> Result<SubmissionResult, ExecutionError> {
            let current = self.attempts.fetch_add(1, Ordering::SeqCst);
            if current < self.transient_failures_before_ok {
                return Err(ExecutionError::TransientSubmission("rpc timeout".into()));
            }
            Ok(SubmissionResult {
                tx_hash: signed.tx_hash.clone(),
                ledger: 123_456,
                returned_amount: self.returned_amount,
                realized_pnl: self.realized_pnl,
            })
        }
    }

    fn policy(live_signing_enabled: bool) -> ExecutionPolicy {
        ExecutionPolicy {
            signing: SigningPolicy {
                live_signing_enabled,
                allowed_networks: ["stellar-testnet".into()].into_iter().collect(),
                allowed_contracts: ["C_SOROSWAP_ROUTER".into()].into_iter().collect(),
                max_fee_stroops: 10_000,
                max_retries: 2,
                require_simulation: true,
            },
            min_simulated_net_profit: 50,
        }
    }

    fn capital_mgr() -> CapitalManager {
        let cap_policy = PortfolioRiskPolicy {
            max_total_exposure: 50_000,
            default_asset_exposure: Some(50_000),
            max_asset_exposure: BTreeMap::new(),
            max_strategy_exposure: BTreeMap::new(),
            max_concurrent_reservations: 5,
            max_daily_drawdown: 5_000,
            reservation_ttl_secs: 60,
        };
        let mut balances = BTreeMap::new();
        balances.insert(AssetId::new("XLM"), 50_000);
        CapitalManager::new(cap_policy, balances).unwrap()
    }

    fn request(id_key: &str, reservation_id: &str, mode: ExecutionMode) -> ExecutionRequest {
        ExecutionRequest {
            idempotency_key: id_key.into(),
            reservation_id: reservation_id.into(),
            candidate: OpportunityCandidate {
                id: "cand-1".into(),
                strategy_id: "stellar-spot-arb".into(),
                domain: ExecutionDomain::new("stellar-testnet"),
                input_asset: AssetId::new("XLM"),
                output_asset: AssetId::new("USDC"),
                expected_gross_profit: 200,
                estimated_costs: 20,
                observed_at_unix: 1_000,
                confidence: Some(1.0),
            },
            network: "stellar-testnet".into(),
            target_contract: "C_SOROSWAP_ROUTER".into(),
            max_fee_stroops: 5_000,
            mode,
            kill_switch_active: false,
        }
    }

    #[test]
    fn rejects_live_execution_when_live_signing_disabled_and_releases_capital() {
        let mut coord = ExecutionCoordinator::new(policy(false)).unwrap();
        let mut mgr = capital_mgr();
        let res = mgr
            .reserve(
                "cand-1",
                "stellar-spot-arb",
                &AssetId::new("XLM"),
                5_000,
                1_000,
            )
            .unwrap();

        let adapter = MockStellarAdapter {
            sim_success: true,
            sim_net_profit: 180,
            transient_failures_before_ok: 0,
            attempts: AtomicU32::new(0),
            returned_amount: 5_180,
            realized_pnl: 180,
        };

        let err = coord
            .execute(
                request("idem-1", &res.reservation_id, ExecutionMode::Live),
                &adapter,
                &MockSigner,
                &mut mgr,
            )
            .unwrap_err();

        assert_eq!(err, ExecutionError::LiveSigningDisabled);
        assert_eq!(mgr.total_reserved(), 0);
        assert_eq!(mgr.available_balance(&AssetId::new("XLM")), 50_000);
    }

    #[test]
    fn simulation_mode_never_submits_and_releases_reservation() {
        let mut coord = ExecutionCoordinator::new(policy(false)).unwrap();
        let mut mgr = capital_mgr();
        let res = mgr
            .reserve(
                "cand-1",
                "stellar-spot-arb",
                &AssetId::new("XLM"),
                5_000,
                1_000,
            )
            .unwrap();

        let adapter = MockStellarAdapter {
            sim_success: true,
            sim_net_profit: 180,
            transient_failures_before_ok: 0,
            attempts: AtomicU32::new(0),
            returned_amount: 5_180,
            realized_pnl: 180,
        };

        let record = coord
            .execute(
                request("idem-sim", &res.reservation_id, ExecutionMode::Simulation),
                &adapter,
                &MockSigner,
                &mut mgr,
            )
            .unwrap();

        assert_eq!(record.status, ExecutionStatus::SimulatedOnly);
        assert_eq!(record.pnl_kind, PnlKind::Simulated);
        assert_eq!(record.attempts, 0);
        assert_eq!(record.tx_hash, None);
        assert_eq!(mgr.total_reserved(), 0);
    }

    #[test]
    fn live_execution_retries_boundedly_settles_and_prevents_duplicate_submission() {
        let mut coord = ExecutionCoordinator::new(policy(true)).unwrap();
        let mut mgr = capital_mgr();
        let res = mgr
            .reserve(
                "cand-1",
                "stellar-spot-arb",
                &AssetId::new("XLM"),
                5_000,
                1_000,
            )
            .unwrap();

        let adapter = MockStellarAdapter {
            sim_success: true,
            sim_net_profit: 180,
            transient_failures_before_ok: 2, // succeeds on 3rd attempt (1 + 2 retries)
            attempts: AtomicU32::new(0),
            returned_amount: 5_180,
            realized_pnl: 180,
        };

        let record = coord
            .execute(
                request("idem-live", &res.reservation_id, ExecutionMode::Live),
                &adapter,
                &MockSigner,
                &mut mgr,
            )
            .unwrap();

        assert_eq!(record.status, ExecutionStatus::Settled);
        assert_eq!(record.pnl_kind, PnlKind::Realized);
        assert_eq!(record.attempts, 3);
        assert_eq!(record.tx_hash.as_deref(), Some("tx-hash-001"));
        assert_eq!(mgr.available_balance(&AssetId::new("XLM")), 50_180);
        assert_eq!(mgr.realized_daily_pnl(), 180);

        // Duplicate idempotency key rejected
        let err = coord
            .execute(
                request("idem-live", &res.reservation_id, ExecutionMode::Live),
                &adapter,
                &MockSigner,
                &mut mgr,
            )
            .unwrap_err();
        assert_eq!(err, ExecutionError::DuplicateSubmission("idem-live".into()));
    }
}
