use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use meridian_core::{
    render_dashboard_html, AssetId, BacktestConfig, BacktestRunner, CapitalManager,
    ControlPlaneState, ExecutionCoordinator, ExecutionMode, ExecutionPolicy, ExecutionRequest,
    ExecutionStatus, FlashLoanArbitrageStrategy, FlashLoanConfig, FlashLoanProtocol,
    FreshnessPolicy, InMemoryLendingAdapter, LendingPosition, LendingProtocolDescriptor,
    LendingSnapshot, LeverageConfig, LeveragedStrategy, LiquidationConfig, LiquidationStrategy,
    MarketDataSnapshot, OpportunityPipeline, PipelineContext, PnlKind, PoolState,
    PortfolioRiskPolicy, ReplayBuffer, RiskPolicy, SequenceTracker, SignalStrategy,
    SignalStrategyConfig, SignedTransaction, SigningPolicy, SimulationResult, SourceHealth,
    SourceId, SourceStatus, SpotArbitrageConfig, SpotArbitrageStrategy, StellarExecutionAdapter,
    StrategyRegistry, SubmissionResult, TransactionSigner,
};

struct E2eSigner;

impl TransactionSigner for E2eSigner {
    fn signer_id(&self) -> &str {
        "e2e-kms-signer"
    }

    fn sign(
        &self,
        _network: &str,
        unsigned_xdr: &[u8],
    ) -> Result<SignedTransaction, meridian_core::ExecutionError> {
        Ok(SignedTransaction {
            tx_hash: "stellar-tx-e2e-001".into(),
            payload_bytes: unsigned_xdr.to_vec(),
            signer_id: self.signer_id().into(),
        })
    }
}

struct E2eStellarAdapter {
    attempts: AtomicU32,
}

impl StellarExecutionAdapter for E2eStellarAdapter {
    fn simulate(
        &self,
        _request: &ExecutionRequest,
    ) -> Result<SimulationResult, meridian_core::ExecutionError> {
        Ok(SimulationResult {
            success: true,
            estimated_fee_stroops: 1_000,
            simulated_net_profit: 350,
            pnl_kind: PnlKind::Simulated,
            diagnostic: None,
        })
    }

    fn build_unsigned_xdr(
        &self,
        request: &ExecutionRequest,
        _simulation: &SimulationResult,
    ) -> Result<Vec<u8>, meridian_core::ExecutionError> {
        Ok(format!("xdr:{}", request.idempotency_key).into_bytes())
    }

    fn submit_signed(
        &self,
        _network: &str,
        signed: &SignedTransaction,
    ) -> Result<SubmissionResult, meridian_core::ExecutionError> {
        self.attempts.fetch_add(1, Ordering::SeqCst);
        Ok(SubmissionResult {
            tx_hash: signed.tx_hash.clone(),
            ledger: 999_001,
            returned_amount: 5_350,
            realized_pnl: 350,
        })
    }
}

fn build_lending_protocol() -> LendingProtocolDescriptor {
    LendingProtocolDescriptor {
        protocol_id: "blend-stellar-v1".into(),
        network: "stellar-testnet".into(),
        audit_verified: true,
        allowed_debt_assets: ["USDC".into()].into_iter().collect(),
        allowed_collateral_assets: ["XLM".into()].into_iter().collect(),
        liquidation_bonus_bps: 500,
        close_factor_bps: 5_000,
    }
}

fn build_market_snapshot(sequence: u64, observed_at_unix: u64) -> MarketDataSnapshot {
    MarketDataSnapshot {
        source_id: SourceId("stellar-horizon".into()),
        sequence,
        observed_at_unix,
        network: "stellar-testnet".into(),
        pools: vec![
            PoolState {
                pool_id: "pool-soro".into(),
                venue: "soroswap".into(),
                network: "stellar-testnet".into(),
                asset_a: "XLM".into(),
                asset_b: "USDC".into(),
                reserve_a: 100_000,
                reserve_b: 10_000,
                fee_bps: 30,
            },
            PoolState {
                pool_id: "pool-aqua".into(),
                venue: "aquarius".into(),
                network: "stellar-testnet".into(),
                asset_a: "XLM".into(),
                asset_b: "USDC".into(),
                reserve_a: 100_000,
                reserve_b: 15_000,
                fee_bps: 30,
            },
        ],
    }
}

#[test]
fn end_to_end_pipeline_capital_execution_and_dashboard_flow() {
    let mut registry = StrategyRegistry::new();

    // 1. Spot arbitrage
    let spot = SpotArbitrageStrategy::new(SpotArbitrageConfig::stellar_testnet_preset(
        "spot-arb",
        ["soroswap".into(), "aquarius".into()],
        ["XLM".into(), "USDC".into()],
        100,
        20_000,
        10,
    ))
    .unwrap();
    registry.register(Box::new(spot)).unwrap();

    // 2. Flash-loan arbitrage
    let mut max_borrow = BTreeMap::new();
    max_borrow.insert("XLM".into(), 20_000);
    let flash = FlashLoanArbitrageStrategy::new(FlashLoanConfig {
        id: "flash-arb".into(),
        name: "Flash Arbitrage".into(),
        version: "0.1.0".into(),
        enabled: true,
        protocol: FlashLoanProtocol {
            protocol_id: "verified-flash".into(),
            network: "stellar-testnet".into(),
            supported_assets: ["XLM".into()].into_iter().collect(),
            max_borrow_by_asset: max_borrow,
            fee_bps: 9,
            atomic_callback_verified: true,
            audit_verified: true,
        },
        allowed_venues: ["soroswap".into(), "aquarius".into()].into_iter().collect(),
        allowed_assets: ["XLM".into(), "USDC".into()].into_iter().collect(),
        min_borrow_amount: 100,
        max_borrow_amount: 20_000,
        estimated_gas_cost: 20,
        allow_same_venue: false,
    })
    .unwrap();
    registry.register(Box::new(flash)).unwrap();

    // 3. Liquidation strategy
    let lending_protocol = build_lending_protocol();
    let lending_snap = LendingSnapshot {
        protocol_id: "blend-stellar-v1".into(),
        network: "stellar-testnet".into(),
        sequence: 1,
        observed_at_unix: 1_000,
        positions: vec![LendingPosition {
            position_id: "pos-1".into(),
            protocol_id: "blend-stellar-v1".into(),
            network: "stellar-testnet".into(),
            borrower: "GABC".into(),
            debt_asset: "USDC".into(),
            collateral_asset: "XLM".into(),
            debt_amount: 10_000,
            collateral_amount: 11_000,
            debt_value_quote: 10_000,
            collateral_value_quote: 11_000,
            liquidation_threshold_bps: 8_000,
            observed_at_unix: 1_000,
        }],
    };
    let adapter =
        Arc::new(InMemoryLendingAdapter::new(lending_protocol.clone(), lending_snap).unwrap());
    let liq = LiquidationStrategy::new(
        LiquidationConfig {
            id: "liq-strat".into(),
            name: "Liquidation".into(),
            version: "0.1.0".into(),
            enabled: true,
            protocol: lending_protocol.clone(),
            max_position_age_secs: 60,
            min_repay_value_quote: 100,
            max_repay_value_quote: 10_000,
            estimated_gas_cost: 15,
        },
        adapter,
    )
    .unwrap();
    registry.register(Box::new(liq)).unwrap();

    // 4. Leveraged carry strategy
    let lev = LeveragedStrategy::new(LeverageConfig {
        id: "lev-carry".into(),
        name: "Leveraged Carry".into(),
        version: "0.1.0".into(),
        enabled: true,
        protocol: lending_protocol,
        collateral_asset: "XLM".into(),
        debt_asset: "USDC".into(),
        liquidation_threshold_bps: 8_000,
        max_leverage_bps: 25_000,
        min_post_trade_health_factor_bps: 15_000,
        stress_collateral_drop_bps: 1_500,
        min_stressed_health_factor_bps: 12_000,
        base_collateral_quote: 10_000,
        collateral_yield_bps: 800,
        borrow_cost_bps: 300,
        estimated_gas_cost: 20,
    })
    .unwrap();
    registry.register(Box::new(lev)).unwrap();

    // 5. Evaluate pipeline
    let snap = build_market_snapshot(1, 1_000);
    let health = SourceHealth {
        source_id: SourceId("stellar-horizon".into()),
        status: SourceStatus::Healthy,
        checked_at_unix: 1_002,
        last_success_at_unix: Some(1_000),
        detail: None,
    };
    let risk_policy = RiskPolicy {
        max_trade_notional: 20_000,
        min_expected_net_profit: 50,
        max_data_age_secs: 30,
        max_daily_loss: 2_000,
        live_enabled: true,
    };
    let mut tracker = SequenceTracker::default();
    let report = OpportunityPipeline::evaluate(
        &registry,
        &snap,
        &health,
        FreshnessPolicy {
            max_snapshot_age_secs: 30,
        },
        &risk_policy,
        PipelineContext {
            now_unix: 1_005,
            mode: ExecutionMode::Live,
            trade_notional: 5_000,
            realized_daily_pnl: 0,
            kill_switch_active: false,
        },
        Some(&mut tracker),
    )
    .unwrap();

    assert_eq!(report.strategies_evaluated.len(), 4);
    assert!(report.strategy_errors.is_empty());
    assert!(!report.approved.is_empty());

    // 6. Reserve capital and execute top opportunity
    let top = report.approved[0].clone();
    let cap_policy = PortfolioRiskPolicy {
        max_total_exposure: 50_000,
        default_asset_exposure: Some(30_000),
        max_asset_exposure: BTreeMap::new(),
        max_strategy_exposure: BTreeMap::new(),
        max_concurrent_reservations: 5,
        max_daily_drawdown: 2_000,
        reservation_ttl_secs: 60,
    };
    let mut balances = BTreeMap::new();
    balances.insert(AssetId::new("XLM"), 40_000);
    let mut cap_mgr = CapitalManager::new(cap_policy, balances).unwrap();

    let reservation = cap_mgr
        .reserve(
            &top.candidate.id,
            &top.candidate.strategy_id,
            &AssetId::new("XLM"),
            5_000,
            1_005,
        )
        .unwrap();

    let exec_policy = ExecutionPolicy {
        signing: SigningPolicy {
            live_signing_enabled: true,
            allowed_networks: ["stellar-testnet".into()].into_iter().collect(),
            allowed_contracts: ["C_SOROSWAP_ROUTER".into()].into_iter().collect(),
            max_fee_stroops: 10_000,
            max_retries: 2,
            require_simulation: true,
        },
        min_simulated_net_profit: 50,
    };
    let mut coordinator = ExecutionCoordinator::new(exec_policy).unwrap();
    let exec_adapter = E2eStellarAdapter {
        attempts: AtomicU32::new(0),
    };

    let exec_record = coordinator
        .execute(
            ExecutionRequest {
                idempotency_key: "e2e-exec-001".into(),
                reservation_id: reservation.reservation_id,
                candidate: top.candidate,
                network: "stellar-testnet".into(),
                target_contract: "C_SOROSWAP_ROUTER".into(),
                max_fee_stroops: 5_000,
                mode: ExecutionMode::Live,
                kill_switch_active: false,
            },
            &exec_adapter,
            &E2eSigner,
            &mut cap_mgr,
        )
        .unwrap();

    assert_eq!(exec_record.status, ExecutionStatus::Settled);
    assert_eq!(exec_record.pnl_kind, PnlKind::Realized);
    assert_eq!(cap_mgr.realized_daily_pnl(), 350);

    // 7. Control plane & dashboard telemetry
    let mut control = ControlPlaneState::new(registry, cap_mgr, risk_policy);
    control.upsert_source_health(health);
    control.record_pipeline_report(report);
    control.record_execution(exec_record);

    let dash = control.dashboard_snapshot(1_006, &[AssetId::new("XLM")]);
    assert_eq!(dash.recent_reports.len(), 1);
    assert_eq!(dash.recent_executions.len(), 1);
    assert_eq!(dash.portfolio_risk.realized_daily_pnl, 350);

    let html = render_dashboard_html(&dash);
    assert!(html.contains("Meridian Control Plane"));
}

#[test]
fn end_to_end_backtest_over_replay_buffer() {
    let mut registry = StrategyRegistry::new();
    let sig = SignalStrategy::new(SignalStrategyConfig {
        id: "sma-sig".into(),
        name: "SMA Signal".into(),
        version: "0.1.0".into(),
        enabled: true,
        allowed_network: "stellar-testnet".into(),
        allowed_venues: ["soroswap".into()].into_iter().collect(),
        base_asset: "XLM".into(),
        quote_asset: "USDC".into(),
        short_window: 2,
        long_window: 3,
        min_divergence_bps: 100,
        trade_notional: 5_000,
        estimated_gas_cost: 5,
    })
    .unwrap();
    registry.register(Box::new(sig)).unwrap();

    let mut replay = ReplayBuffer::new(4).unwrap();
    replay.push(build_market_snapshot(1, 1_000)).unwrap();
    replay.push(build_market_snapshot(2, 1_001)).unwrap();
    let mut jump = build_market_snapshot(3, 1_002);
    jump.pools[0].reserve_b = 13_000;
    replay.push(jump).unwrap();

    let summary = BacktestRunner::run(
        &registry,
        replay.iter(),
        &RiskPolicy {
            max_trade_notional: 10_000,
            min_expected_net_profit: 10,
            max_data_age_secs: 30,
            max_daily_loss: 1_000,
            live_enabled: false,
        },
        BacktestConfig {
            trade_notional: 5_000,
            max_snapshot_age_secs: 30,
        },
    );

    assert_eq!(summary.snapshots_processed, 3);
    assert_eq!(summary.pnl_kind, PnlKind::Paper);
    assert!(summary.paper_trades_recorded >= 1);
}
