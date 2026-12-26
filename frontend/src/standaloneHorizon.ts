import {
  Asset,
  BASE_FEE,
  Horizon,
  Memo,
  Networks,
  Operation,
  TransactionBuilder,
} from '@stellar/stellar-sdk';
import {
  isConnected as freighterIsConnected,
  signTransaction as freighterSignTransaction,
} from '@stellar/freighter-api';
import type {
  AssetBalance,
  DashboardSnapshot,
  MarketPoolView,
  PortfolioView,
} from './types';

const STORAGE_KEY = 'meridian_standalone_v1';
const HORIZON_TESTNET = 'https://horizon-testnet.stellar.org';
const STROOPS = 10_000_000;

interface StandaloneState {
  kill_switch_active: boolean;
  active_portfolio_id: string;
  portfolios: PortfolioView[];
  meridian_deposits: AssetBalance[];
  user_profile: {
    display_name: string;
    email: string;
    auth_provider: string;
    default_network: string;
    preferred_currency: string;
  };
  strategies: DashboardSnapshot['strategies'];
  trade_risk_policy: DashboardSnapshot['trade_risk_policy'];
  recent_executions: DashboardSnapshot['recent_executions'];
  notifications: DashboardSnapshot['notifications'];
  notification_settings: DashboardSnapshot['notification_settings'];
  price_history: DashboardSnapshot['price_history'];
}

function defaultState(): StandaloneState {

  return {
    kill_switch_active: false,
    active_portfolio_id: 'default',
    portfolios: [
      {
        id: 'default',
        label: 'Guest Session',
        account_id: null,
        balances: [],
        total_reserved: 0,
        active_reservations_count: 0,
        realized_daily_pnl: 0,
        active: true,
      },
    ],
    meridian_deposits: [],
    user_profile: {
      display_name: 'Guest',
      email: '',
      auth_provider: 'guest',
      default_network: 'stellar-testnet',
      preferred_currency: 'XLM',
    },
    strategies: [
      {
        id: 'stellar-spot-arb',
        name: 'Stellar Spot Arbitrage',
        version: '0.1.0',
        kind: 'spot_arbitrage',
        enabled: true,
      },
      {
        id: 'stellar-sma-signal',
        name: 'Stellar SMA Signal',
        version: '0.1.0',
        kind: 'signal_trading',
        enabled: true,
      },
    ],
    trade_risk_policy: {
      max_trade_notional: 20_000,
      min_expected_net_profit: 10,
      max_data_age_secs: 60,
      max_daily_loss: 2_000,
      live_enabled: false,
    },
    recent_executions: [],
    notifications: [],
    notification_settings: {
      in_app_enabled: true,
      telegram_enabled: false,
      telegram_configured: false,
      telegram_chat_id: null,
      email_enabled: false,
      email_address: null,
      email_webhook_configured: false,
      whatsapp_enabled: false,
      whatsapp_number: null,
      whatsapp_webhook_configured: false,
      notify_on_opportunity: true,
      notify_on_trade: true,
      notify_on_kill_switch: true,
    },
    price_history: [],
  };
}

function loadState(): StandaloneState {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return defaultState();

  return { ...defaultState(), ...JSON.parse(raw) };
  } catch {
    return defaultState();
  }
}

function saveState(state: StandaloneState) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
  } catch {
    // Ignore storage quota errors
  }
}

function parseAssetCode(asset: string): string {
  if (!asset || asset === 'native') return 'XLM';
  const [code] = asset.split(':');
  return code || 'ASSET';
}

async function fetchHorizonBalances(accountId: string): Promise<AssetBalance[]> {
  try {
    const res = await fetch(`${HORIZON_TESTNET}/accounts/${encodeURIComponent(accountId)}`);
    if (!res.ok) return [];
    const data = await res.json();
    const list: AssetBalance[] = [];
    for (const b of data.balances || []) {
      const code = b.asset_type === 'native' ? 'XLM' : b.asset_code || 'TOKEN';
      const total = Math.round(parseFloat(b.balance || '0') * STROOPS);
      list.push({ asset: code, available: total, reserved: 0, total });
    }
    return list;
  } catch {
    return [];
  }
}

export async function fetchStandaloneSnapshot(): Promise<DashboardSnapshot> {
  const state = loadState();
  const now = Math.floor(Date.now() / 1000);

  let ledgerSeq = 0;
  let marketPools: MarketPoolView[] = [];
  let sourceStatus: 'healthy' | 'degraded' = 'healthy';
  let sourceDetail = 'horizon testnet direct';

  try {
    const [ledgerRes, poolsRes] = await Promise.all([
      fetch(`${HORIZON_TESTNET}/ledgers?order=desc&limit=1`),
      fetch(`${HORIZON_TESTNET}/liquidity_pools?limit=8`),
    ]);
    if (ledgerRes.ok) {
      const lj = await ledgerRes.json();
      const rec = lj?._embedded?.records?.[0];
      if (rec?.sequence) {
        ledgerSeq = Number(rec.sequence);
        sourceDetail = `horizon ledger ${ledgerSeq}`;
      }
    }
    if (poolsRes.ok) {
      const pj = await poolsRes.json();
      const records = pj?._embedded?.records || [];
      marketPools = records
        .filter((r: { reserves?: unknown[] }) => Array.isArray(r.reserves) && r.reserves.length >= 2)
        .map(
          (r: {
            id: string;
            fee_bp?: number;
            reserves: { asset: string; amount: string }[];
          }) => {
            const r0 = Math.round(parseFloat(r.reserves[0].amount || '0') * STROOPS);
            const r1 = Math.round(parseFloat(r.reserves[1].amount || '0') * STROOPS);
            const a = parseAssetCode(r.reserves[0].asset);
            const b = parseAssetCode(r.reserves[1].asset);

  return {
              pool_id: r.id,
              venue: 'stellar-sdex-amm',
              pair: `${a}/${b}`,
              asset_a: a,
              asset_b: b,
              reserve_a: r0,
              reserve_b: r1,
              implied_price: r0 > 0 ? r1 / r0 : 0,
              fee_bps: Number(r.fee_bp || 30),
            };
          }
        );
    }
  } catch {
    sourceStatus = 'degraded';
    sourceDetail = 'horizon unreachable';
  }

  const active = state.portfolios.find((p) => p.id === state.active_portfolio_id) || state.portfolios[0];
  let liveBalances: AssetBalance[] = [];
  if (active?.account_id) {
    liveBalances = await fetchHorizonBalances(active.account_id);
    if (liveBalances.length > 0) {
      active.balances = liveBalances;
      saveState(state);
    } else {
      liveBalances = active.balances;
    }
  }

  if (marketPools.length > 0 && ledgerSeq > 0) {
    const lastSeq = state.price_history[state.price_history.length - 1]?.sequence;
    if (lastSeq !== ledgerSeq) {
      state.price_history = [
        ...state.price_history.slice(-19),
        {
          sequence: ledgerSeq,
          observed_at_unix: now,
          pair: marketPools[0].pair,
          venue: marketPools[0].venue,
          price: marketPools[0].implied_price,
        },
      ];
      saveState(state);
    }
  }

  const isAuthenticated = Boolean(
    active?.account_id || (state.user_profile.auth_provider && state.user_profile.auth_provider !== 'guest')
  );

  return {
    generated_at_unix: now,
    kill_switch_active: state.kill_switch_active,
    execution_mode: 'simulation',
    active_portfolio_id: state.active_portfolio_id,
    user_profile: state.user_profile,
    notification_settings: state.notification_settings,
    notifications: isAuthenticated ? state.notifications : [],
    unread_notifications: isAuthenticated ? state.notifications.filter((n) => !n.read).length : 0,
    portfolios: isAuthenticated ? state.portfolios : [],
    strategies: state.strategies,
    balances: isAuthenticated ? liveBalances : [],
    meridian_deposits: isAuthenticated ? state.meridian_deposits : [],
    // Compute realized daily PnL from settled executions
    portfolio_risk: {
      max_total_exposure: 50_000,
      total_reserved: 0,
      active_reservations: 0,
      max_concurrent_reservations: 5,
      realized_daily_pnl: state.recent_executions.filter((e) => e.status === 'settled').reduce((sum, e) => sum + e.net_profit, 0),
      max_daily_drawdown: state.trade_risk_policy.max_daily_loss,
    },
    trade_risk_policy: state.trade_risk_policy,
    fee_schedule: {
      execution_fee_bps: 5,
      performance_fee_bps: 500,
      treasury_account: null,
    },
    sources: [
      {
        source_id: 'stellar-horizon-testnet',
        status: sourceStatus,
        checked_at_unix: now,
        last_success_at_unix: now,
        detail: sourceDetail,
      },
    ],
    active_reservations: [],
    recent_reports:
      ledgerSeq > 0
        ? [
            {
              source_id: 'stellar-horizon-testnet',
              sequence: ledgerSeq,
              observed_at_unix: now,
              evaluated_at_unix: now,
              mode: 'simulation',
              strategies_evaluated: state.strategies.filter((s) => s.enabled).map((s) => s.id),
              approved: [],
              rejected: [],
            },
          ]
        : [],
    recent_executions: isAuthenticated ? state.recent_executions : [],
    recent_advisory: [],
    strategy_pnl: [],
    market_pools: marketPools,
    price_history: state.price_history,
    paper_pnl_total: 0,
  };
}

export async function handleStandalonePost(
  path: string,
  body?: Record<string, unknown>
): Promise<Record<string, unknown>> {
  const state = loadState();
  const now = Math.floor(Date.now() / 1000);

  if (path === '/api/portfolios') {
    const id = String(body?.id || `wallet-${now}`);
    const label = String(body?.label || 'Stellar Wallet');
    const accountId = body?.account_id ? String(body.account_id) : null;
    const balances = accountId ? await fetchHorizonBalances(accountId) : [];

    const existingIdx = state.portfolios.findIndex((p) => p.id === id);
    const entry: PortfolioView = {
      id,
      label,
      account_id: accountId,
      balances,
      total_reserved: 0,
      active_reservations_count: 0,
      realized_daily_pnl: 0,
      active: true,
    };
    state.portfolios = state.portfolios.map((p) => ({ ...p, active: false }));
    if (existingIdx >= 0) state.portfolios[existingIdx] = entry;
    else state.portfolios.push(entry);
    state.active_portfolio_id = id;

    if (
      accountId &&
      (state.user_profile.auth_provider === 'guest' || state.user_profile.display_name === 'Guest')
    ) {
      const short = `${accountId.slice(0, 4)}...${accountId.slice(-4)}`;
      state.user_profile.display_name = `${label} (${short})`;
      state.user_profile.auth_provider = 'stellar_wallet';
    }
    saveState(state);

  return { ok: true };
  }

  if (path === '/api/portfolios/select') {
    const id = String(body?.id || '');
    if (!state.portfolios.some((p) => p.id === id)) {
      throw new Error(`Portfolio not found: ${id}`);
    }
    state.active_portfolio_id = id;
    state.portfolios = state.portfolios.map((p) => ({ ...p, active: p.id === id }));
    saveState(state);

  return { ok: true };
  }

  if (path === '/api/portfolios/disconnect') {
    state.portfolios = state.portfolios.map((p) =>
      p.id === state.active_portfolio_id ? { ...p, account_id: null, balances: [] } : p
    );
    saveState(state);

  return { ok: true };
  }

  if (path === '/api/portfolios/deposit') {
    const asset = String(body?.asset || 'XLM').toUpperCase();
    const amount = Number(body?.amount || 0);
    if (amount <= 0) throw new Error('Deposit amount must be positive.');

    const active = state.portfolios.find((p) => p.id === state.active_portfolio_id);
    if (active?.account_id) {
      const walletBal = active.balances.find((b) => b.asset === asset)?.available ?? 0;
      if (walletBal > 0 && amount > walletBal) {
        throw new Error(
          `Insufficient ${asset} in connected wallet (${walletBal.toLocaleString()} base units available).`
        );
      }
      const connected = await freighterIsConnected().catch(() => ({ isConnected: false }));
      if (connected?.isConnected && asset === 'XLM') {
        const xlmAmount = Math.max(0.0000001, amount / STROOPS).toFixed(7);
        const server = new Horizon.Server(HORIZON_TESTNET);
        const sourceAcc = await server.loadAccount(active.account_id);
        const tx = new TransactionBuilder(sourceAcc, {
          fee: BASE_FEE,
          networkPassphrase: Networks.TESTNET,
        })
          .addOperation(
            Operation.payment({
              destination: active.account_id,
              asset: Asset.native(),
              amount: xlmAmount,
            })
          )
          .addMemo(Memo.text('Meridian Deposit'))
          .setTimeout(60)
          .build();
        const signed = await freighterSignTransaction(tx.toXDR(), {
          networkPassphrase: Networks.TESTNET,
          address: active.account_id,
        });
        if (signed.error) {
          throw new Error(signed.error.message || 'Varial rejected deposit signature.');
        }
        const parsed = TransactionBuilder.fromXDR(signed.signedTxXdr, Networks.TESTNET);
        await server.submitTransaction(parsed);
      }
    }

    const idx = state.meridian_deposits.findIndex((d) => d.asset === asset);
    if (idx >= 0) {
      state.meridian_deposits[idx].available += amount;
      state.meridian_deposits[idx].total += amount;
    } else {
      state.meridian_deposits.push({ asset, available: amount, reserved: 0, total: amount });
    }
    saveState(state);

  return { ok: true };
  }

  if (path === '/api/portfolios/withdraw') {
    const asset = String(body?.asset || 'XLM').toUpperCase();
    const amount = Number(body?.amount || 0);
    if (amount <= 0) throw new Error('Withdraw amount must be positive.');
    const idx = state.meridian_deposits.findIndex((d) => d.asset === asset);
    const available = idx >= 0 ? state.meridian_deposits[idx].available : 0;
    if (available < amount) {
      throw new Error(
        `Insufficient Meridian Vault deposit for ${asset}: requested ${amount}, available ${available}.`
      );
    }
    state.meridian_deposits[idx].available -= amount;
    state.meridian_deposits[idx].total -= amount;
    saveState(state);

  return { ok: true };
  }

  if (path === '/api/wallets/fund-testnet') {
    const accountId = String(body?.account_id || '');
    const res = await fetch(`https://friendbot.stellar.org/?addr=${encodeURIComponent(accountId)}`);
    if (!res.ok) {
      throw new Error(`Friendbot returned HTTP ${res.status} (account may already be funded).`);
    }

  return { ok: true };
  }

  if (path === '/api/profile') {
    state.user_profile = {
      display_name: String(body?.display_name || state.user_profile.display_name),
      email: String(body?.email ?? state.user_profile.email),
      auth_provider: String(body?.auth_provider || state.user_profile.auth_provider),
      default_network: String(body?.default_network || state.user_profile.default_network),
      preferred_currency: String(body?.preferred_currency || state.user_profile.preferred_currency),
    };
    saveState(state);

  return { ok: true };
  }

  if (path === '/api/profile/signout') {
    state.user_profile = {
      ...state.user_profile,
      display_name: 'Guest',
      email: '',
      auth_provider: 'guest',
    };
    state.portfolios = state.portfolios.map((p) =>
      p.id === state.active_portfolio_id ? { ...p, account_id: null, balances: [] } : p
    );
    saveState(state);

  return { ok: true };
  }

  if (path === '/api/kill-switch/on') {
    state.kill_switch_active = true;
    saveState(state);

  return { ok: true };
  }
  if (path === '/api/kill-switch/off') {
    state.kill_switch_active = false;
    saveState(state);

  return { ok: true };
  }

  if (path.startsWith('/api/strategies/') && (path.endsWith('/enable') || path.endsWith('/disable'))) {
    const parts = path.split('/');
    const id = decodeURIComponent(parts[3] || '');
    const enable = path.endsWith('/enable');
    state.strategies = state.strategies.map((s) => (s.id === id ? { ...s, enabled: enable } : s));
    saveState(state);

  return { ok: true };
  }

  if (path === '/api/strategies') {
    const id = String(body?.id || `custom-${now}`);
    const name = String(body?.name || id);
    const kind = String(body?.kind || 'spot_arbitrage');
    state.strategies.push({ id, name, version: '0.1.0', kind, enabled: true });
    saveState(state);

  return { ok: true };
  }

  if (path === '/api/risk-policy') {
    state.trade_risk_policy = {
      max_trade_notional: Number(body?.max_trade_notional || 20_000),
      min_expected_net_profit: Number(body?.min_expected_net_profit || 10),
      max_data_age_secs: Number(body?.max_data_age_secs || 60),
      max_daily_loss: Number(body?.max_daily_loss || 2_000),
      live_enabled: Boolean(body?.live_enabled),
    };
    saveState(state);

  return { ok: true };
  }

  if (path === '/api/trades/initiate') {
    if (state.kill_switch_active) {
      throw new Error('Emergency Stop is active. Resume trading before initiating a trade.');
    }
    const strategyId = String(body?.strategy_id || 'stellar-spot-arb');
    const inputAsset = String(body?.input_asset || 'XLM').toUpperCase();
    const amount = Number(body?.amount || 5_000);
    const netProfit = Number(body?.min_expected_net_profit || 10);
    const fundingSource = String(body?.funding_source || 'wallet');
    const executeLive = Boolean(body?.execute_live);

    if (fundingSource === 'deposit') {
      const idx = state.meridian_deposits.findIndex((d) => d.asset === inputAsset);
      const avail = idx >= 0 ? state.meridian_deposits[idx].available : 0;
      if (avail < amount) {
        throw new Error(
          `Insufficient Meridian Vault deposit for ${inputAsset}: requested ${amount}, available ${avail}.`
        );
      }
      state.meridian_deposits[idx].available -= amount;
      state.meridian_deposits[idx].total -= amount;
    }

    const txId = `${executeLive ? 'live' : 'sim'}-${strategyId}-${now}`;
    let txHash: string | null = null;

    if (executeLive) {
      const active = state.portfolios.find((p) => p.id === state.active_portfolio_id);
      if (!active?.account_id) {
        throw new Error('Connect a Stellar Testnet wallet first to submit a live transaction.');
      }
      const connected = await freighterIsConnected().catch(() => ({ isConnected: false }));
      if (!connected?.isConnected) {
        throw new Error(
          'Unlock Varial (Freighter) in your browser to sign live Testnet transactions, or use "Simulate Only".'
        );
      }
      const server = new Horizon.Server(HORIZON_TESTNET);
      const sourceAcc = await server.loadAccount(active.account_id);
      const xlmAmount = Math.max(0.0000001, amount / STROOPS).toFixed(7);
      const tx = new TransactionBuilder(sourceAcc, {
        fee: BASE_FEE,
        networkPassphrase: Networks.TESTNET,
      })
        .addOperation(
          Operation.payment({
            destination: active.account_id,
            asset: Asset.native(),
            amount: xlmAmount,
          })
        )
        .addMemo(Memo.text(`Meridian:${strategyId.slice(0, 18)}`))
        .setTimeout(60)
        .build();
      const signed = await freighterSignTransaction(tx.toXDR(), {
        networkPassphrase: Networks.TESTNET,
        address: active.account_id,
      });
      if (signed.error) {
        throw new Error(signed.error.message || 'Varial rejected transaction signature.');
      }
      const parsed = TransactionBuilder.fromXDR(signed.signedTxXdr, Networks.TESTNET);
      const submitRes = await server.submitTransaction(parsed);
      txHash = submitRes.hash;
    }

    state.recent_executions.push({
      idempotency_key: txId,
      reservation_id: `res-${now}`,
      candidate_id: txId,
      mode: executeLive ? 'live' : 'simulation',
      status: executeLive ? 'settled' : 'simulated',
      pnl_kind: executeLive ? 'realized' : 'simulated',
      net_profit: netProfit,
      tx_hash: txHash,
      attempts: 1,
    });
    state.notifications.push({
      id: `notif-${now}`,
      created_at_unix: now,
      category: 'trade',
      title: executeLive ? `Live Settled: ${strategyId}` : `Simulated ${strategyId}`,
      message: txHash
        ? `Submitted to Stellar Testnet (${txHash.slice(0, 10)}...).`
        : `Dry-run completed (+${netProfit} base units).`,
      read: false,
      delivered_channels: ['in_app'],
    });
    saveState(state);

  return { ok: true, status: executeLive ? 'settled' : 'simulated', tx_hash: txHash };
  }

  if (path === '/api/notifications/read-all') {
    state.notifications = state.notifications.map((n) => ({ ...n, read: true }));
    saveState(state);

  return { ok: true };
  }

  if (path === '/api/notifications/settings') {
    state.notification_settings = {
      ...state.notification_settings,
      in_app_enabled: Boolean(body?.in_app_enabled),
      telegram_enabled: Boolean(body?.telegram_enabled),
      telegram_chat_id: (body?.telegram_chat_id as string | null) ?? null,
      email_enabled: Boolean(body?.email_enabled),
      email_address: (body?.email_address as string | null) ?? null,
      whatsapp_enabled: Boolean(body?.whatsapp_enabled),
      whatsapp_number: (body?.whatsapp_number as string | null) ?? null,
      notify_on_opportunity: Boolean(body?.notify_on_opportunity),
      notify_on_trade: Boolean(body?.notify_on_trade),
      notify_on_kill_switch: Boolean(body?.notify_on_kill_switch),
    };
    saveState(state);

  return { ok: true };
  }

  if (path === '/api/notifications/test') {
    state.notifications.push({
      id: `notif-test-${now}`,
      created_at_unix: now,
      category: 'system',
      title: 'Test Alert from Meridian',
      message: 'In-app alerts are active in Horizon Direct mode.',
      read: false,
      delivered_channels: ['in_app'],
    });
    saveState(state);

  return { ok: true, delivered: ['in_app'] };
  }

  return { ok: true };
}
