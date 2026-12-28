import { ChangeEvent, FormEvent, ReactNode, useEffect, useRef, useState } from 'react';
import {
  ArrowUpRight,
  ArrowsLeftRight,
  Bell,
  ChartLineDown,
  CheckCircle,
  CurrencyCircleDollar,
  Gear,
  House,
  Lightning,
  List,
  Plus,
  Power,
  Pulse,
  ShieldCheck,
  Sparkle,
  TrendUp,
  UploadSimple,
  UserCircle,
  Wallet,
  X,
} from '@phosphor-icons/react';
import type { DashboardSnapshot } from './types';
import { fetchStandaloneSnapshot, handleStandalonePost } from './standaloneHorizon';
import { InfoTooltip } from './InfoTooltip';
import {
  isConnected as freighterIsConnected,
  requestAccess as freighterRequestAccess,
} from '@stellar/freighter-api';

type Tab = 'overview' | 'opportunities' | 'strategies' | 'portfolio' | 'safety' | 'profile' | 'alerts';
type Preset = 'conservative' | 'balanced' | 'aggressive';

declare global {
  interface Window {
    freighterApi?: {
      isConnected: () => Promise<{ isConnected: boolean } | boolean>;
      requestAccess: () => Promise<{ address?: string } | string>;
      getAddress?: () => Promise<{ address?: string }>;
    };
    varialApi?: {
      isConnected?: () => Promise<{ isConnected: boolean } | boolean>;
      requestAccess: () => Promise<{ address?: string } | string>;
      getAddress?: () => Promise<{ address?: string }>;
    };
    varial?: {
      requestAccess?: () => Promise<{ address?: string } | string>;
      getAddress?: () => Promise<{ address?: string }>;
    };
    xBullSDK?: {
      connect: () => Promise<{ publicKey?: string }>;
    };
    rabet?: {
      connect: () => Promise<{ publicKey?: string }>;
    };
    albedo?: {
      publicKey: (opts?: Record<string, unknown>) => Promise<{ pubkey?: string }>;
    };
  }
}

const API_BASE = import.meta.env.VITE_API_BASE || '';
const DONUT_COLORS = ['#A4F43D', '#649523', '#7BD92A', '#E2F5C4', '#4B5563'];
const STROOPS_PER_XLM = 10_000_000;

function formatAmount(amount: number, isOnChain: boolean): string {
  if (isOnChain) {
    return (amount / STROOPS_PER_XLM).toLocaleString(undefined, {
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    });
  }
  return amount.toLocaleString();
}

function formatUnitValue(amount: number, asset: string, isOnChain: boolean): string {
  if (isOnChain) {
    return `${(amount / STROOPS_PER_XLM).toFixed(4)} ${asset}`;
  }
  return `${amount.toLocaleString()} units (${asset})`;
}

function plainStrategyType(kind: string): string {
  switch (kind) {
    case 'spot_arbitrage':
      return 'Cross-Venue Arbitrage';
    case 'signal_trading':
      return 'Price Signal';
    case 'flash_loan_arbitrage':
      return 'Flash-Loan Arbitrage';
    case 'liquidation':
      return 'Liquidation Monitor';
    case 'leveraged_opportunity':
      return 'Leveraged Carry';
    default:
      return kind;
  }
}

function plainAiInsight(score: number, anomaly: boolean): string {
  if (anomaly) {
    return `Caution (Score ${score.toFixed(2)}) — Spread looks unusually large compared to fees. Check pool liquidity before trading.`;
  }
  if (score >= 0.8) {
    return `Low risk (Score ${score.toFixed(2)}) — Spread and fees look healthy and passed all safety checks.`;
  }
  return `Moderate (Score ${score.toFixed(2)}) — Passed safety checks; monitor price movement before executing.`;
}

function greetingForHour(): string {
  const hour = new Date().getHours();
  if (hour < 12) return 'Good morning.';
  if (hour < 18) return 'Good afternoon.';
  return 'Good evening.';
}

const PRESETS: Record<
  Preset,
  {
    label: string;
    subtitle: string;
    max_trade_notional: number;
    min_expected_net_profit: number;
    max_data_age_secs: number;
    max_daily_loss: number;
  }
> = {
  conservative: {
    label: 'Conservative',
    subtitle: 'Smaller trade sizes, higher minimum profit buffer, strict daily loss cap.',
    max_trade_notional: 5_000,
    min_expected_net_profit: 50,
    max_data_age_secs: 30,
    max_daily_loss: 500,
  },
  balanced: {
    label: 'Balanced',
    subtitle: 'Moderate trade sizes and profit threshold for steady market scanning.',
    max_trade_notional: 20_000,
    min_expected_net_profit: 10,
    max_data_age_secs: 60,
    max_daily_loss: 2_000,
  },
  aggressive: {
    label: 'Aggressive',
    subtitle: 'Larger position limits and lower profit floor to capture more spreads.',
    max_trade_notional: 50_000,
    min_expected_net_profit: 5,
    max_data_age_secs: 60,
    max_daily_loss: 5_000,
  },
};

export default function App() {
  const [data, setData] = useState<DashboardSnapshot | null>(null);
  const [standaloneMode, setStandaloneMode] = useState(false);
  const standaloneRef = useRef<boolean>(
    !API_BASE &&
      typeof window !== 'undefined' &&
      window.location.hostname !== 'localhost' &&
      window.location.hostname !== '127.0.0.1'
  );
  const [varialDetected, setVarialDetected] = useState(false);
  const lastProfileJsonRef = useRef<string>('');
  const [tab, setTab] = useState<Tab>('overview');
  const [chartMode, setChartMode] = useState<'price' | 'scans'>('price');
  const [selectedPoolId, setSelectedPoolId] = useState<string>('');
  const [notice, setNotice] = useState<{ kind: 'ok' | 'error'; text: string } | null>(null);

  // Modals
  const [strategyModalOpen, setStrategyModalOpen] = useState(false);
  const [strategyModalTab, setStrategyModalTab] = useState<'form' | 'json'>('form');
  const [tradeModalOpen, setTradeModalOpen] = useState(false);
  const [depositModalOpen, setDepositModalOpen] = useState(false);
  const [killSwitchModalOpen, setKillSwitchModalOpen] = useState(false);
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);
  const [notifModalOpen, setNotifModalOpen] = useState(false);
  const [walletModalOpen, setWalletModalOpen] = useState(false);

  // Connect & Sign In Wallet Modal state
  const [connectPublicKey, setConnectPublicKey] = useState('');
  const [connectLabel, setConnectLabel] = useState('My Testnet Wallet');
  const [showManualKey, setShowManualKey] = useState(false);
  const [fundingBusy, setFundingBusy] = useState(false);
  const [walletNotice, setWalletNotice] = useState<{ kind: 'ok' | 'error'; text: string } | null>(null);
  const [vaultContractId, setVaultContractId] = useState<string>(
    () =>
      import.meta.env.VITE_MERIDIAN_VAULT_CONTRACT_ID ||
      (typeof window !== 'undefined' ? localStorage.getItem('meridian_vault_contract_id') || '' : '') ||
      'CAJRP2U5MIEAAKF4V64O5LPODAPGFJQYVZKXRL43Q533QLNTEQ65DNND'
  );
  const [vaultBusy, setVaultBusy] = useState<'deposit' | 'withdraw' | null>(null);
  const [txProgress, setTxProgress] = useState<{ title: string; detail: string } | null>(null);

  // Advanced custom strategy form state
  const [stratId, setStratId] = useState('');
  const [stratName, setStratName] = useState('');
  const [ruleType, setRuleType] = useState<'spot_spread' | 'price_threshold' | 'pool_liquidity'>('spot_spread');
  const [venues, setVenues] = useState('soroswap,aquarius,stellar-sdex-amm,stellar-sdex-orderbook');
  const [baseAsset, setBaseAsset] = useState('XLM');
  const [quoteAsset, setQuoteAsset] = useState('USDC');
  const [minSpreadBps, setMinSpreadBps] = useState('150');
  const [tradeAmount, setTradeAmount] = useState('5000');
  const [minPriceScaled, setMinPriceScaled] = useState('80000');
  const [maxPriceScaled, setMaxPriceScaled] = useState('180000');
  const [edgeBps, setEdgeBps] = useState('50');
  const [minReserveBase, setMinReserveBase] = useState('50000');
  const [maxFeeBps, setMaxFeeBps] = useState('50');
  const [jsonStrategyInput, setJsonStrategyInput] = useState('');

  // Portfolio & deposit state
  const [portId, setPortId] = useState('');
  const [portLabel, setPortLabel] = useState('');
  const [portAccount, setPortAccount] = useState('');
  const [initXlm, setInitXlm] = useState('40000');
  const [initUsdc, setInitUsdc] = useState('20000');
  const [depositAsset, setDepositAsset] = useState('XLM');
  const [depositAmount, setDepositAmount] = useState('5000');

  // Initiate trade modal state
  const [fundingSource, setFundingSource] = useState<'wallet' | 'deposit'>('wallet');
  const [commitAsset, setCommitAsset] = useState('XLM');
  const [commitOutputAsset, setCommitOutputAsset] = useState('USDC');
  const [commitAmount, setCommitAmount] = useState('5000');
  const [selectedStrategyId, setSelectedStrategyId] = useState('');
  const [maxSlippagePct, setMaxSlippagePct] = useState('0.5');
  const [minTradeProfit, setMinTradeProfit] = useState('15');
  const [tradeExecuteLive, setTradeExecuteLive] = useState(false);
  const [tradeBusy, setTradeBusy] = useState(false);
  const [tradeNotice, setTradeNotice] = useState<{ kind: 'ok' | 'error'; text: string } | null>(null);

  // Risk Policy form state
  const [maxTrade, setMaxTrade] = useState('');
  const [minProfit, setMinProfit] = useState('');
  const [maxAge, setMaxAge] = useState('');
  const [maxDailyLoss, setMaxDailyLoss] = useState('');

  // Profile & Notification Settings state
  const [profName, setProfName] = useState('');
  const [profEmail, setProfEmail] = useState('');
  const [profAuth, setProfAuth] = useState('stellar_wallet');
  const [profNetwork, setProfNetwork] = useState('stellar-testnet');
  const [inAppEnabled, setInAppEnabled] = useState(true);
  const [tgEnabled, setTgEnabled] = useState(false);
  const [tgToken, setTgToken] = useState('');
  const [tgChatId, setTgChatId] = useState('');
  const [waEnabled, setWaEnabled] = useState(false);
  const [waNumber, setWaNumber] = useState('');
  const [waWebhook, setWaWebhook] = useState('');
  const [emailEnabled, setEmailEnabled] = useState(false);
  const [emailAddr, setEmailAddr] = useState('');
  const [emailWebhook, setEmailWebhook] = useState('');
  const [notifyOpp, setNotifyOpp] = useState(true);
  const [notifyTrade, setNotifyTrade] = useState(true);
  const [notifyKill, setNotifyKill] = useState(true);

  async function fetchStatus() {
    let snap: DashboardSnapshot | null = null;
    if (!standaloneRef.current) {
      try {
        const res = await fetch(`${API_BASE}/api/status`);
        if (res.ok) {
          const contentType = res.headers.get('content-type') || '';
          if (contentType.includes('application/json')) {
            snap = await res.json();
            setStandaloneMode(false);
          }
        } else if (res.status === 404) {
          standaloneRef.current = true;
        }
      } catch {
        // Backend not reachable (e.g. Vercel frontend-only deployment)
        standaloneRef.current = true;
      }
    }

    if (!snap) {
      snap = await fetchStandaloneSnapshot();
      standaloneRef.current = true;
      setStandaloneMode(true);
    }

    setData(snap);
    if (snap.strategies.length > 0) {
      setSelectedStrategyId((prev) => prev || snap.strategies[0].id);
    }
    if (snap.user_profile) {
      const pj = JSON.stringify(snap.user_profile);
      if (pj !== lastProfileJsonRef.current) {
        lastProfileJsonRef.current = pj;
        setProfName(snap.user_profile.display_name);
        setProfEmail(snap.user_profile.email);
        setProfAuth(snap.user_profile.auth_provider);
        setProfNetwork(snap.user_profile.default_network);
      }
    }
    if (snap.notification_settings) {
      setTgChatId((prev) => prev || snap.notification_settings.telegram_chat_id || '');
      setWaNumber((prev) => prev || snap.notification_settings.whatsapp_number || '');
      setEmailAddr((prev) => prev || snap.notification_settings.email_address || '');
    }
    setMaxTrade((prev) => prev || String(snap.trade_risk_policy.max_trade_notional));
    setMinProfit((prev) => prev || String(snap.trade_risk_policy.min_expected_net_profit));
    setMaxAge((prev) => prev || String(snap.trade_risk_policy.max_data_age_secs));
    setMaxDailyLoss((prev) => prev || String(snap.trade_risk_policy.max_daily_loss));
  }

  useEffect(() => {
    fetchStatus();
    const timer = setInterval(fetchStatus, 2500);
    freighterIsConnected()
      .then((res) => {
        if (res?.isConnected) setVarialDetected(true);
      })
      .catch(() => {});
    return () => clearInterval(timer);
  }, []);

  async function postJson(path: string, body?: unknown) {
    if (standaloneMode) {
      return handleStandalonePost(path, body as Record<string, unknown> | undefined);
    }
    try {
      const res = await fetch(`${API_BASE}${path}`, {
        method: 'POST',
        headers: body ? { 'Content-Type': 'application/json' } : undefined,
        body: body ? JSON.stringify(body) : undefined,
      });
      const contentType = res.headers.get('content-type') || '';
      if (!contentType.includes('application/json')) {
        setStandaloneMode(true);
        return handleStandalonePost(path, body as Record<string, unknown> | undefined);
      }
      const payload = await res.json().catch(() => ({}));
      if (!res.ok) {
        throw new Error(payload.error || `Request failed (${res.status})`);
      }
      return payload;
    } catch (err) {
      if (err instanceof TypeError) {
        setStandaloneMode(true);
        return handleStandalonePost(path, body as Record<string, unknown> | undefined);
      }
      throw err;
    }
  }

  async function handleConnectNamedWallet(wallet: 'freighter' | 'xbull' | 'albedo' | 'rabet') {
    setWalletNotice(null);
    try {
      let addr: string | undefined;
      let label = 'Stellar Wallet';

      if (wallet === 'freighter') {
        label = 'Varial (Freighter)';
        const res = await freighterRequestAccess().catch(() => null);
        if (res?.address) {
          addr = res.address;
          setVarialDetected(true);
        } else if (res?.error) {
          throw new Error(res.error.message || 'Varial access was rejected.');
        } else {
          const api = window.varialApi || window.freighterApi;
          if (api) {
            const legacy = await api.requestAccess();
            addr = typeof legacy === 'string' ? legacy : legacy?.address;
          } else if (window.varial?.requestAccess) {
            const legacy = await window.varial.requestAccess();
            addr = typeof legacy === 'string' ? legacy : legacy?.address;
          } else {
            setShowManualKey(true);
            throw new Error(
              'Varial / Freighter extension not detected. Unlock Varial in your browser or enter your Stellar G... key below.'
            );
          }
        }
      } else if (wallet === 'xbull') {
        label = 'xBull Wallet';
        if (!window.xBullSDK) {
          setShowManualKey(true);
          throw new Error('xBull extension not detected. Install xBull or enter your Stellar G... key below.');
        }
        const res = await window.xBullSDK.connect();
        addr = res?.publicKey;
      } else if (wallet === 'albedo') {
        label = 'Albedo Wallet';
        if (!window.albedo) {
          setShowManualKey(true);
          throw new Error('Albedo signer not loaded. Enter your Stellar G... key below to connect directly.');
        }
        const res = await window.albedo.publicKey({});
        addr = res?.pubkey;
      } else if (wallet === 'rabet') {
        label = 'Rabet Wallet';
        if (!window.rabet) {
          setShowManualKey(true);
          throw new Error('Rabet extension not detected. Install Rabet or enter your Stellar G... key below.');
        }
        const res = await window.rabet.connect();
        addr = res?.publicKey;
      }

      if (!addr) {
        throw new Error(`Could not read public key from ${label}.`);
      }

      await postJson('/api/portfolios', {
        id: `${wallet}-${addr.slice(-6).toLowerCase()}`,
        label,
        account_id: addr,
      });
      setWalletModalOpen(false);
      setNotice({ kind: 'ok', text: `Signed in with ${label} (${addr.slice(0, 6)}...${addr.slice(-4)}).` });
      await fetchStatus();
    } catch (err) {
      setWalletNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  async function handleFundAndConnectTestnet(fundFirst: boolean) {
    setWalletNotice(null);
    const key = connectPublicKey.trim();
    if (!key.startsWith('G') || key.length < 50) {
      setWalletNotice({ kind: 'error', text: 'Enter a valid Stellar public key starting with G...' });
      return;
    }
    try {
      setFundingBusy(true);
      if (fundFirst) {
        await postJson('/api/wallets/fund-testnet', { account_id: key });
      }
      await postJson('/api/portfolios', {
        id: `testnet-${key.slice(-6).toLowerCase()}`,
        label: connectLabel.trim() || 'Testnet Wallet',
        account_id: key,
      });
      setWalletModalOpen(false);
      setConnectPublicKey('');
      setNotice({
        kind: 'ok',
        text: fundFirst
          ? `Funded & connected Stellar Testnet wallet (${key.slice(0, 6)}...${key.slice(-4)}).`
          : `Connected Stellar Testnet wallet (${key.slice(0, 6)}...${key.slice(-4)}).`,
      });
      await fetchStatus();
    } catch (err) {
      setWalletNotice({ kind: 'error', text: (err as Error).message });
    } finally {
      setFundingBusy(false);
    }
  }

  async function handleDisconnectWallet() {
    setWalletNotice(null);
    try {
      await postJson('/api/portfolios/disconnect');
      setWalletModalOpen(false);
      setNotice({ kind: 'ok', text: 'Wallet disconnected.' });
      await fetchStatus();
    } catch (err) {
      setWalletNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  async function handleSignOut() {
    setWalletNotice(null);
    try {
      await postJson('/api/profile/signout');
      await postJson('/api/portfolios/disconnect');
      setProfAuth('guest');
      setProfName('Guest');
      setProfEmail('');
      setWalletModalOpen(false);
      setNotice({ kind: 'ok', text: 'Signed out and wallet disconnected.' });
      await fetchStatus();
    } catch (err) {
      setWalletNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  async function handleKillSwitch() {
    if (!data) return;
    try {
      await postJson(data.kill_switch_active ? '/api/kill-switch/off' : '/api/kill-switch/on');
      await fetchStatus();
      setNotice({
        kind: 'ok',
        text: data.kill_switch_active
          ? 'Emergency Stop disarmed. Monitoring resumed.'
          : 'Emergency Stop ARMED. All trading is halted.',
      });
    } catch (e) {
      setNotice({ kind: 'error', text: (e as Error).message });
    }
  }

  async function handleToggleStrategy(id: string, enabled: boolean) {
    try {
      await postJson(`/api/strategies/${encodeURIComponent(id)}/${enabled ? 'disable' : 'enable'}`);
      await fetchStatus();
    } catch (e) {
      setNotice({ kind: 'error', text: (e as Error).message });
    }
  }

  async function handleApplyPreset(presetKey: Preset) {
    if (!data) return;
    const p = PRESETS[presetKey];
    try {
      await postJson('/api/risk-policy', {
        max_trade_notional: p.max_trade_notional,
        min_expected_net_profit: p.min_expected_net_profit,
        max_data_age_secs: p.max_data_age_secs,
        max_daily_loss: p.max_daily_loss,
        live_enabled: data.trade_risk_policy.live_enabled,
      });
      setMaxTrade(String(p.max_trade_notional));
      setMinProfit(String(p.min_expected_net_profit));
      setMaxAge(String(p.max_data_age_secs));
      setMaxDailyLoss(String(p.max_daily_loss));
      setNotice({ kind: 'ok', text: `Applied ${p.label} trading preference.` });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  async function handleCreateStrategy(e: FormEvent) {
    e.preventDefault();
    try {
      const rule =
        ruleType === 'spot_spread'
          ? {
              type: 'spot_spread',
              min_spread_bps: Number(minSpreadBps),
              trade_amount: Number(tradeAmount),
            }
          : ruleType === 'price_threshold'
          ? {
              type: 'price_threshold',
              min_price_scaled: minPriceScaled ? Number(minPriceScaled) : null,
              max_price_scaled: maxPriceScaled ? Number(maxPriceScaled) : null,
              trade_notional: Number(tradeAmount),
              expected_edge_bps: Number(edgeBps),
            }
          : {
              type: 'pool_liquidity',
              min_reserve_base: Number(minReserveBase),
              max_fee_bps: Number(maxFeeBps),
              trade_notional: Number(tradeAmount),
              expected_edge_bps: Number(edgeBps),
            };

      const createdId = stratId.trim();
      await postJson('/api/strategies', {
        id: createdId,
        name: stratName.trim(),
        version: '0.1.0',
        enabled: true,
        allowed_network: 'stellar-testnet',
        allowed_venues: venues
          .split(',')
          .map((v) => v.trim())
          .filter(Boolean),
        base_asset: baseAsset.trim(),
        quote_asset: quoteAsset.trim(),
        estimated_gas_cost: 10,
        rule,
      });

      setStratId('');
      setStratName('');
      setStrategyModalOpen(false);
      setNotice({ kind: 'ok', text: `Added strategy "${createdId}" and started monitoring.` });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  async function handleCreateStrategyFromJson(e: FormEvent) {
    e.preventDefault();
    try {
      const parsed = JSON.parse(jsonStrategyInput);
      const list = Array.isArray(parsed) ? parsed : [parsed];
      for (const item of list) {
        await postJson('/api/strategies', item);
      }
      setJsonStrategyInput('');
      setStrategyModalOpen(false);
      setNotice({ kind: 'ok', text: `Imported ${list.length} custom strategy definition(s).` });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  function handleJsonFileUpload(e: ChangeEvent<HTMLInputElement>) {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      setJsonStrategyInput(String(reader.result || ''));
    };
    reader.readAsText(file);
  }

  async function handleCreatePortfolio(e: FormEvent) {
    e.preventDefault();
    try {
      await postJson('/api/portfolios', {
        id: portId.trim(),
        label: portLabel.trim(),
        account_id: portAccount.trim() || null,
        initial_xlm: Number(initXlm),
        initial_usdc: Number(initUsdc),
      });
      setPortId('');
      setPortLabel('');
      setPortAccount('');
      setNotice({ kind: 'ok', text: 'Wallet connected and balances synced.' });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  useEffect(() => {
    if (!notice || notice.kind !== 'ok') return;
    const t = setTimeout(() => setNotice(null), 7000);
    return () => clearTimeout(t);
  }, [notice]);

  async function handleDepositToMeridian(e: FormEvent) {
    e.preventDefault();
    setVaultBusy('deposit');
    setTxProgress({
      title: 'Processing Vault Deposit',
      detail: `Transferring ${Number(depositAmount).toLocaleString()} base units of ${depositAsset} into Meridian Vault...`,
    });
    try {
      await postJson('/api/portfolios/deposit', {
        asset: depositAsset,
        amount: Number(depositAmount),
      });
      setDepositModalOpen(false);
      setNotice({
        kind: 'ok',
        text: `Deposited ${Number(depositAmount).toLocaleString()} base units of ${depositAsset} into Meridian Vault.`,
      });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    } finally {
      setVaultBusy(null);
      setTxProgress(null);
    }
  }

  async function handleWithdrawFromMeridian() {
    setVaultBusy('withdraw');
    setTxProgress({
      title: 'Processing Vault Withdrawal',
      detail: `Returning ${Number(depositAmount).toLocaleString()} base units of ${depositAsset} to your Stellar wallet...`,
    });
    try {
      await postJson('/api/portfolios/withdraw', {
        asset: depositAsset,
        amount: Number(depositAmount),
      });
      setDepositModalOpen(false);
      setNotice({
        kind: 'ok',
        text: `Withdrew ${Number(depositAmount).toLocaleString()} base units of ${depositAsset} back to your Stellar wallet.`,
      });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    } finally {
      setVaultBusy(null);
      setTxProgress(null);
    }
  }

  async function handleInitiateTrade(e: FormEvent) {
    e.preventDefault();
    setTradeNotice(null);
    setTradeBusy(true);
    setTxProgress({
      title: tradeExecuteLive ? 'Submitting Live Stellar Transaction' : 'Simulating Trade Strategy',
      detail: tradeExecuteLive
        ? `Awaiting signature & submitting ${Number(commitAmount).toLocaleString()} ${commitAsset} to Stellar Testnet...`
        : `Evaluating ${selectedStrategyId || 'strategy'} against live Stellar Testnet pools & risk checks...`,
    });
    try {
      const rec = await postJson('/api/trades/initiate', {
        funding_source: fundingSource,
        asset: commitAsset,
        output_asset: commitOutputAsset,
        amount: Number(commitAmount),
        strategy_id: selectedStrategyId || data?.strategies[0]?.id || 'manual-entry',
        max_slippage_bps: Math.round(Number(maxSlippagePct) * 100),
        min_profit: Number(minTradeProfit),
        execute_live: tradeExecuteLive,
      });
      setTradeModalOpen(false);
      setNotice({
        kind: 'ok',
        text: rec.tx_hash
          ? `Settled on Stellar Testnet! Tx Hash: ${rec.tx_hash}`
          : `Trade simulated (${rec.candidate_id || 'ok'}). Monitoring live in Portfolio & Activity.`,
      });
      await fetchStatus();
    } catch (err) {
      setTradeNotice({ kind: 'error', text: (err as Error).message });
    } finally {
      setTradeBusy(false);
      setTxProgress(null);
    }
  }

  async function handleSelectPortfolio(id: string) {
    try {
      await postJson('/api/portfolios/select', { id });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  async function handleSaveProfile(e: FormEvent) {
    e.preventDefault();
    try {
      await postJson('/api/profile', {
        display_name: profName.trim(),
        email: profEmail.trim(),
        auth_provider: profAuth,
        default_network: profNetwork,
        preferred_currency: 'XLM',
      });
      setNotice({ kind: 'ok', text: 'Profile saved.' });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  async function handleSaveNotifications(e: FormEvent) {
    e.preventDefault();
    try {
      await postJson('/api/notifications/settings', {
        in_app_enabled: inAppEnabled,
        telegram_enabled: tgEnabled,
        telegram_bot_token: tgToken.trim() || null,
        telegram_chat_id: tgChatId.trim() || null,
        email_enabled: emailEnabled,
        email_address: emailAddr.trim() || null,
        email_webhook_url: emailWebhook.trim() || null,
        whatsapp_enabled: waEnabled,
        whatsapp_number: waNumber.trim() || null,
        whatsapp_webhook_url: waWebhook.trim() || null,
        notify_on_opportunity: notifyOpp,
        notify_on_trade: notifyTrade,
        notify_on_kill_switch: notifyKill,
      });
      setNotice({ kind: 'ok', text: 'Alert channels saved and synced.' });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  async function handleSendTestAlert() {
    try {
      const res = await postJson('/api/notifications/test');
      const channels: string[] = res.delivered_channels || [];
      setNotice({
        kind: 'ok',
        text: `Test alert sent (${channels.length ? channels.join(', ') : 'in_app'}).`,
      });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  async function handleMarkAllRead() {
    try {
      await postJson('/api/notifications/read-all');
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  async function handleSimulateOpportunity(candidateId: string) {
    try {
      const rec = await postJson('/api/opportunities/simulate', {
        candidate_id: candidateId,
        amount: 5000,
      });
      setNotice({
        kind: 'ok',
        text: `Simulated "${candidateId}" via Soroban RPC (estimated net profit: +${rec.net_profit}).`,
      });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  async function handleUpdateRiskPolicy(e: FormEvent) {
    e.preventDefault();
    if (!data) return;
    try {
      await postJson('/api/risk-policy', {
        max_trade_notional: Number(maxTrade),
        min_expected_net_profit: Number(minProfit),
        max_data_age_secs: Number(maxAge),
        max_daily_loss: Number(maxDailyLoss),
        live_enabled: data.trade_risk_policy.live_enabled,
      });
      setNotice({ kind: 'ok', text: 'Safety limits updated.' });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  if (!data) {
    return (
      <div className="shell">
        <div className="card">
          <div className="empty-state">
            <Pulse size={28} weight="bold" />
            <strong>Connecting to Stellar Testnet...</strong>
            <p>Loading live Horizon market pools and ledger state.</p>
          </div>
        </div>
      </div>
    );
  }

  const activePortfolio = data.portfolios.find((p) => p.id === data.active_portfolio_id);
  const isOnChain = Boolean(activePortfolio?.account_id);
  const xlmBalance = data.balances.find((b) => b.asset === 'XLM')?.total ?? 0;
  const totalAvailable = data.balances.reduce((acc, b) => acc + b.available, 0);
  const totalDeposit = (data.meridian_deposits || []).reduce((acc, b) => acc + b.total, 0);

  const exposurePct = data.portfolio_risk.max_total_exposure
    ? Math.min(
        100,
        Math.round((data.portfolio_risk.total_reserved / data.portfolio_risk.max_total_exposure) * 100)
      )
    : 0;
  const drawdownUsed = Math.max(0, -data.portfolio_risk.realized_daily_pnl);
  const drawdownPct = data.portfolio_risk.max_daily_drawdown
    ? Math.min(100, Math.round((drawdownUsed / data.portfolio_risk.max_daily_drawdown) * 100))
    : 0;

  const activePreset: Preset =
    data.trade_risk_policy.max_daily_loss <= 600
      ? 'conservative'
      : data.trade_risk_policy.max_daily_loss >= 4_000
      ? 'aggressive'
      : 'balanced';

  const liveOpportunities = data.recent_reports
    .slice()
    .reverse()
    .flatMap((rep) =>
      rep.approved.map((opp) => ({
        sequence: rep.sequence,
        mode: rep.mode,
        ...opp,
        advisory: data.recent_advisory.find((a) => a.candidate_id === opp.candidate.id) || null,
      }))
    );
  const featuredOpportunity = liveOpportunities[0] || null;

  const pools = data.market_pools || [];
  const selectedPool = pools.find((p) => p.pool_id === selectedPoolId) || pools[0] || null;
  const matchingPriceSlice = (data.price_history || [])
    .filter((p) => !selectedPool || p.pair === selectedPool.pair)
    .slice(-10);
  const priceSlice =
    matchingPriceSlice.length > 0
      ? matchingPriceSlice
      : selectedPool
      ? [
          {
            sequence: data.recent_reports[data.recent_reports.length - 1]?.sequence || 0,
            observed_at_unix: data.generated_at_unix,
            pair: selectedPool.pair,
            venue: selectedPool.venue,
            price: selectedPool.implied_price,
          },
        ]
      : [];
  const reportSlice = data.recent_reports.slice(-10);
  const hasChartData =
    (chartMode === 'price' && priceSlice.length > 0) ||
    (chartMode === 'scans' && reportSlice.length > 0);
  const barPoints =
    chartMode === 'price'
      ? priceSlice.map((p, idx) => ({
          label: p.sequence ? `#${String(p.sequence).slice(-4)}` : `T-${priceSlice.length - idx}`,
          val: p.price,
          display: `${p.price.toFixed(4)} ${selectedPool?.asset_b || ''}`.trim(),
        }))
      : reportSlice.map((rep) => ({
          label: `#${String(rep.sequence).slice(-4)}`,
          val: rep.approved.length + rep.strategies_evaluated.length,
          display: `${rep.approved.length + rep.strategies_evaluated.length} checks`,
        }));
  const maxBar = Math.max(0.0001, ...barPoints.map((p) => p.val));

  function poolRiskTier(pool: (typeof pools)[number]): Preset {
    if (pool.fee_bps <= 30 && pool.reserve_a >= 1_000_000_000) return 'conservative';
    if (pool.fee_bps <= 50) return 'balanced';
    return 'aggressive';
  }

  function openTradeForPool(pool: (typeof pools)[number]) {
    setCommitAsset(pool.asset_a);
    setCommitOutputAsset(pool.asset_b);
    setTradeNotice(null);
    setTradeModalOpen(true);
  }

  const stratItems = data.strategy_pnl.length
    ? data.strategy_pnl.map((s) => ({
        label: s.strategy_id,
        value: Math.max(1, Math.abs(s.paper_pnl) + Math.abs(s.realized_pnl) + s.executions_count * 10 + 10),
      }))
    : data.strategies.map((s) => ({ label: s.id, value: 1 }));
  const totalWeight = Math.max(1, stratItems.reduce((a, b) => a + b.value, 0));

  let cumulativePct = 0;
  const donutSegments = stratItems.slice(0, 5).map((item, i) => {
    const pct = (item.value / totalWeight) * 100;
    const dashArray = `${pct} ${100 - pct}`;
    const dashOffset = 25 - cumulativePct;
    cumulativePct += pct;
    return {
      ...item,
      pct: Math.round(pct),
      color: DONUT_COLORS[i % DONUT_COLORS.length],
      dashArray,
      dashOffset,
    };
  });

  // Top Header Navigation: strictly the 5 core sections (no Profile & Alerts in top nav)
  const topNavItems: Array<{ id: Tab; label: string; icon: ReactNode }> = [
    { id: 'overview', label: 'Overview', icon: <House size={18} weight="bold" /> },
    { id: 'opportunities', label: 'Opportunities', icon: <Sparkle size={18} weight="bold" /> },
    { id: 'strategies', label: 'Strategies', icon: <Lightning size={18} weight="bold" /> },
    { id: 'portfolio', label: 'Portfolio', icon: <Wallet size={18} weight="bold" /> },
    { id: 'safety', label: 'Risk & Safety', icon: <ShieldCheck size={18} weight="bold" /> },
  ];

  const pageHeading =
    tab === 'overview'
      ? greetingForHour()
      : tab === 'profile'
      ? 'User Profile'
      : tab === 'alerts'
      ? 'Alert Channels & Settings'
      : topNavItems.find((n) => n.id === tab)?.label || 'Meridian';

  return (
    <div className="shell">
      <header className="topbar">
        <div className="brand">
          <div className="brand-mark">
            <img src="/meridian-favicon.png" alt="Meridian" className="brand-logo-img" />
          </div>
          <span>Meridian</span>
          <span className="badge badge-ok" style={{ marginLeft: 4 }}>
            Testnet
          </span>
          {standaloneMode && (
            <span
              className="badge badge-muted desktop-only"
              style={{ marginLeft: 4 }}
              title="Connected directly to Stellar Horizon Testnet"
            >
              Horizon Direct
            </span>
          )}
        </div>

        <nav className="nav-pills desktop-only" aria-label="Primary Navigation">
          {topNavItems.map((item) => (
            <button
              key={item.id}
              className={`nav-pill ${tab === item.id ? 'active' : ''}`}
              onClick={() => setTab(item.id)}
            >
              {item.label}
            </button>
          ))}
        </nav>

        <div className="topbar-right">
          <button
            className="btn btn-sm desktop-only"
            onClick={() => setWalletModalOpen(true)}
            title="Connect or Switch Stellar Wallet"
          >
            <Wallet size={15} weight="bold" />
            {activePortfolio?.account_id
              ? `${activePortfolio.account_id.slice(0, 4)}...${activePortfolio.account_id.slice(-4)}`
              : 'Connect Wallet'}
          </button>

          <button
            className="icon-btn"
            onClick={() => setNotifModalOpen(true)}
            aria-label="Alerts"
            title="Alerts"
          >
            <Bell size={18} weight="bold" />
            {data.unread_notifications > 0 && (
              <span className="notif-dot">{data.unread_notifications}</span>
            )}
          </button>

          <button
            className="icon-btn desktop-only"
            onClick={() => setTab('alerts')}
            aria-label="Alert Settings"
            title="Alert Channel Settings (Telegram, WhatsApp, Email)"
          >
            <Gear size={18} weight="bold" />
          </button>

          <button
            className="icon-btn desktop-only"
            onClick={() => setTab('profile')}
            aria-label="User Profile"
            title={data.user_profile?.display_name || 'User Profile'}
          >
            <UserCircle size={20} weight="bold" />
          </button>

          <button
            className={`btn btn-sm desktop-only ${data.kill_switch_active ? 'btn-danger' : ''}`}
            onClick={() => setTab('safety')}
            title="View Risk & Safety / Emergency Stop"
          >
            <span className={`live-dot ${data.kill_switch_active ? 'halted' : ''}`} />
            {data.kill_switch_active ? 'Halted' : 'Active'}
          </button>

          <button
            type="button"
            className="icon-btn mobile-only"
            onClick={() => setMobileMenuOpen((v) => !v)}
            aria-label="Open menu"
            aria-expanded={mobileMenuOpen}
          >
            {mobileMenuOpen ? <X size={20} weight="bold" /> : <List size={20} weight="bold" />}
          </button>
        </div>
      </header>

      {mobileMenuOpen && (
        <div className="mobile-drawer-backdrop" onClick={() => setMobileMenuOpen(false)}>
          <div className="mobile-drawer" onClick={(e) => e.stopPropagation()}>
            <div className="mobile-drawer-head">
              <div className="brand">
                <div className="brand-mark">
                  <Pulse size={18} weight="bold" />
                </div>
                <span>Meridian</span>
              </div>
              <button
                type="button"
                className="icon-btn"
                onClick={() => setMobileMenuOpen(false)}
                aria-label="Close menu"
              >
                <X size={18} weight="bold" />
              </button>
            </div>

            <div className="mobile-drawer-status">
              <span className="badge badge-ok">Testnet</span>
              {standaloneMode && <span className="badge badge-muted">Horizon Direct</span>}
              <button
                type="button"
                className={`btn btn-sm ${data.kill_switch_active ? 'btn-danger' : ''}`}
                style={{ marginLeft: 'auto' }}
                onClick={() => {
                  setMobileMenuOpen(false);
                  setTab('safety');
                }}
              >
                <span className={`live-dot ${data.kill_switch_active ? 'halted' : ''}`} />
                {data.kill_switch_active ? 'Halted' : 'Active'}
              </button>
            </div>

            <button
              type="button"
              className="btn btn-lime"
              style={{ width: '100%', justifyContent: 'center', marginBottom: 16 }}
              onClick={() => {
                setMobileMenuOpen(false);
                setWalletModalOpen(true);
              }}
            >
              <Wallet size={16} weight="bold" />
              {activePortfolio?.account_id
                ? `${activePortfolio.account_id.slice(0, 6)}...${activePortfolio.account_id.slice(-4)}`
                : 'Connect Wallet'}
            </button>

            <div className="mobile-nav-label">Navigation</div>
            <div className="mobile-nav-list">
              {topNavItems.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  className={`mobile-nav-item ${tab === item.id ? 'active' : ''}`}
                  onClick={() => {
                    setTab(item.id);
                    setMobileMenuOpen(false);
                  }}
                >
                  {item.icon}
                  <span>{item.label}</span>
                </button>
              ))}
            </div>

            <div className="mobile-nav-label" style={{ marginTop: 16 }}>
              Account
            </div>
            <div className="mobile-nav-list">
              <button
                type="button"
                className={`mobile-nav-item ${tab === 'profile' ? 'active' : ''}`}
                onClick={() => {
                  setTab('profile');
                  setMobileMenuOpen(false);
                }}
              >
                <UserCircle size={18} weight="bold" />
                <span>{data.user_profile?.display_name || 'Profile'}</span>
              </button>
              <button
                type="button"
                className={`mobile-nav-item ${tab === 'alerts' ? 'active' : ''}`}
                onClick={() => {
                  setTab('alerts');
                  setMobileMenuOpen(false);
                }}
              >
                <Gear size={18} weight="bold" />
                <span>Alert Settings</span>
              </button>
              {(activePortfolio?.account_id || (profAuth && profAuth !== 'guest')) && (
                <button
                  type="button"
                  className="mobile-nav-item danger"
                  onClick={async () => {
                    setMobileMenuOpen(false);
                    await handleSignOut();
                  }}
                >
                  <Power size={18} weight="bold" />
                  <span>Disconnect &amp; Sign Out</span>
                </button>
              )}
            </div>
          </div>
        </div>
      )}

      <div className="workspace">
        <aside className="rail" aria-label="Quick Switch">
          {topNavItems.map((item) => (
            <button
              key={item.id}
              className={`rail-btn ${tab === item.id ? 'active' : ''}`}
              onClick={() => setTab(item.id)}
              title={item.label}
              aria-label={item.label}
            >
              {item.icon}
            </button>
          ))}
        </aside>

        <main>
          <div className="page-header">
            <div className="page-title">
              <h1>{pageHeading}</h1>
              <p>
                {tab === 'overview'
                  ? 'Your trading activity, live Stellar market prices, and opportunities at a glance.'
                  : `Mode: ${data.execution_mode} · ${data.sources[0]?.detail || 'Waiting for Stellar Testnet sync'}`}
              </p>
            </div>
            <div className="chip-group">
              {tab === 'overview' && (
                isOnChain ? (
                  <>
                    <button className="btn" onClick={() => setDepositModalOpen(true)}>
                      <Plus size={15} weight="bold" />
                      Deposit
                    </button>
                    <button className="btn btn-lime" onClick={() => setTradeModalOpen(true)}>
                      <ArrowsLeftRight size={15} weight="bold" />
                      Start Trade
                    </button>
                  </>
                ) : (
                  <button className="btn btn-lime" onClick={() => setWalletModalOpen(true)}>
                    <Wallet size={15} weight="bold" />
                    Connect Wallet
                  </button>
                )
              )}
              {tab === 'opportunities' && (
                <button className="btn btn-lime" onClick={() => setTradeModalOpen(true)}>
                  <ArrowsLeftRight size={15} weight="bold" />
                  Start Trade
                </button>
              )}
              {tab === 'strategies' && (
                <button className="btn btn-lime" onClick={() => setStrategyModalOpen(true)}>
                  <Plus size={15} weight="bold" />
                  Advanced Custom Strategy
                </button>
              )}
            </div>
          </div>

          {data.kill_switch_active && (
            <div className="halted-banner">
              <span>
                <strong>Emergency Stop Active</strong> — All automated scanning and trade execution is halted.
              </span>
              <button className="btn btn-safe btn-sm" onClick={() => setKillSwitchModalOpen(true)}>
                <Power size={14} weight="bold" />
                Resume Trading
              </button>
            </div>
          )}

          {notice && (
            <div className={`alert ${notice.kind === 'error' ? 'alert-error' : 'alert-ok'}`}>
              <span>{notice.text}</span>
              <button
                type="button"
                className="alert-close"
                onClick={() => setNotice(null)}
                aria-label="Dismiss notification"
                title="Dismiss"
              >
                <X size={15} weight="bold" />
              </button>
            </div>
          )}

          {tab === 'overview' && (
            <>
              {(data.market_pools || []).length > 0 && (
                <div className="ticker-wrap" aria-label="Live Market Ticker">
                  <div className="ticker-track">
                    {[...data.market_pools, ...data.market_pools].map((pool, i) => (
                      <span key={`${pool.pool_id}-${i}`} className="ticker-item">
                        <span className="live-dot" />
                        <strong>{pool.pair}</strong>
                        <span className="muted">{pool.venue}</span>
                        <span style={{ color: 'var(--lime)' }}>{pool.implied_price.toFixed(6)}</span>
                      </span>
                    ))}
                  </div>
                </div>
              )}
              <div className="kpi-grid">
                <div className="card kpi-card">
                  <div className="kpi-top">
                    <span className="kpi-label">Wallet Balance</span>
                    <button className="arrow-badge" onClick={() => setTab('portfolio')} aria-label="Open portfolio">
                      <ArrowUpRight size={15} weight="bold" />
                    </button>
                  </div>
                  <div className="kpi-value">
                    {isOnChain ? `${formatAmount(xlmBalance, true)} XLM` : 'Not Connected'}
                  </div>
                  <div className="kpi-delta">
                    <TrendUp size={14} weight="bold" />
                    {isOnChain ? 'Live Horizon balance' : 'Connect a Stellar wallet to sync'}
                  </div>
                </div>

                <div className="card kpi-card">
                  <div className="kpi-top">
                    <span className="kpi-label with-tip">
                      Meridian Vault Deposit
                      <InfoTooltip text="Funds allocated inside your Meridian Vault for fast, risk-capped strategy execution. You can deposit or withdraw back to your Stellar wallet anytime." />
                    </span>
                    <button className="arrow-badge" onClick={() => setTab('portfolio')} aria-label="Deposit funds">
                      <ArrowUpRight size={15} weight="bold" />
                    </button>
                  </div>
                  <div className="kpi-value">
                    {formatAmount(totalDeposit, isOnChain)} {isOnChain ? 'XLM' : 'units'}
                  </div>
                  <div className="kpi-delta">
                    <TrendUp size={14} weight="bold" />
                    Available: {formatAmount(totalAvailable, isOnChain)}
                  </div>
                </div>

                <div className="card kpi-card">
                  <div className="kpi-top">
                    <span className="kpi-label with-tip">
                      Today&apos;s Realized PnL
                      <InfoTooltip text="Net profit or loss from settled live transactions today. Simulated dry-runs are tracked separately and never counted as realized profit." />
                    </span>
                    <button className="arrow-badge" onClick={() => setTab('portfolio')} aria-label="View trade history">
                      <ArrowUpRight size={15} weight="bold" />
                    </button>
                  </div>
                  <div className="kpi-value">
                    {formatAmount(data.portfolio_risk.realized_daily_pnl, isOnChain)}
                  </div>
                  <div className="kpi-delta">
                    <TrendUp size={14} weight="bold" />
                    {data.recent_executions.length} simulated/settled trades
                  </div>
                </div>

                <div className="card kpi-card">
                  <div className="kpi-top">
                    <span className="kpi-label with-tip">
                      Market Opportunities
                      <InfoTooltip text="Active spreads or signals that passed fee, slippage, and freshness safety checks under your current risk preset." />
                    </span>
                    <button className="arrow-badge" onClick={() => setTab('opportunities')} aria-label="View opportunities">
                      <ArrowUpRight size={15} weight="bold" />
                    </button>
                  </div>
                  <div className="kpi-value">{liveOpportunities.length}</div>
                  <div className="kpi-delta">
                    <TrendUp size={14} weight="bold" />
                    {data.strategies.filter((s) => s.enabled).length} active monitors
                  </div>
                </div>
              </div>

              <div className="charts-grid">
                <div className="card">
                  <div className="card-head">
                    <div>
                      <h2 className="card-title with-tip">
                        {chartMode === 'price'
                          ? `Market Price — ${selectedPool?.pair || priceSlice[0]?.pair || 'XLM/USDC'}`
                          : 'Ledger Scan Activity'}
                        <InfoTooltip text="Select any Stellar pool chip below to view its exchange rate over recent ledgers, or switch to Ledger Scans to see how many safety checks ran per ledger." />
                      </h2>
                      <p className="tx-sub" style={{ margin: '4px 0 0' }}>
                        {chartMode === 'price' && selectedPool
                          ? `1 ${selectedPool.asset_a} = ${selectedPool.implied_price.toFixed(4)} ${selectedPool.asset_b} · Pool Fee ${(selectedPool.fee_bps / 100).toFixed(2)}%`
                          : 'Strategies & risk checks evaluated per Stellar ledger'}
                      </p>
                    </div>
                    <div className="chip-group">
                      <button
                        className={`chip ${chartMode === 'price' ? 'active' : ''}`}
                        onClick={() => setChartMode('price')}
                      >
                        Price Action
                      </button>
                      <button
                        className={`chip ${chartMode === 'scans' ? 'active' : ''}`}
                        onClick={() => setChartMode('scans')}
                      >
                        Ledger Scans
                      </button>
                    </div>
                  </div>
                  {pools.length > 0 && chartMode === 'price' && (
                    <div
                      style={{
                        display: 'flex',
                        gap: 8,
                        flexWrap: 'wrap',
                        marginBottom: 14,
                      }}
                    >
                      {pools.slice(0, 6).map((pool) => (
                        <button
                          key={pool.pool_id}
                          type="button"
                          className={`chip ${selectedPool?.pool_id === pool.pool_id ? 'active' : ''}`}
                          onClick={() => setSelectedPoolId(pool.pool_id)}
                        >
                          {pool.pair}
                        </button>
                      ))}
                    </div>
                  )}
                  {!hasChartData ? (
                    <div className="empty-state">
                      <TrendUp size={24} weight="bold" />
                      <strong>No Market Session Data Yet</strong>
                      <p>Waiting for live Stellar Testnet Horizon pool or order book updates.</p>
                    </div>
                  ) : (
                    <>
                      <div className="bar-chart">
                        {barPoints.map((pt, i) => {
                          const heightPct = Math.max(12, Math.round((pt.val / maxBar) * 100));
                          return (
                            <div key={`${pt.label}-${i}`} className="bar-col">
                              <span
                                style={{
                                  fontSize: 10,
                                  color: 'var(--muted)',
                                  marginBottom: 4,
                                  whiteSpace: 'nowrap',
                                }}
                              >
                                {pt.val.toFixed(chartMode === 'price' ? 2 : 0)}
                              </span>
                              <div
                                className="bar-fill"
                                style={{ height: `${heightPct}%` }}
                                title={`${pt.label}: ${pt.display}`}
                              />
                              <span className="bar-label">{pt.label}</span>
                            </div>
                          );
                        })}
                      </div>
                      <div
                        className="tx-sub"
                        style={{
                          marginTop: 8,
                          display: 'flex',
                          justifyContent: 'space-between',
                        }}
                      >
                        <span>X-Axis: Stellar Ledger (#)</span>
                        <span>
                          Y-Axis:{' '}
                          {chartMode === 'price'
                            ? `Rate (${selectedPool?.asset_b || 'Quote'} per ${selectedPool?.asset_a || 'Base'})`
                            : 'Checks per Ledger'}
                        </span>
                      </div>
                    </>
                  )}
                </div>

                <div className="card">
                  <div className="card-head">
                    <div>
                      <h2 className="card-title with-tip">
                        Available Stellar Pools &amp; Opportunities
                        <InfoTooltip text="Live liquidity pools from Stellar Testnet Horizon. Each row shows its exchange rate, pool fee, risk tier alignment (Conservative, Balanced, or Aggressive), and a quick Trade button." />
                      </h2>
                      <p className="tx-sub" style={{ margin: '4px 0 0' }}>
                        Risk profile: <strong>{PRESETS[activePreset].label}</strong> · Click any pool to trade
                      </p>
                    </div>
                    <span className="badge badge-ok">
                      {pools.length} Live {pools.length === 1 ? 'Pool' : 'Pools'}
                    </span>
                  </div>

                  {featuredOpportunity && (
                    <div
                      className="tx-item"
                      style={{
                        marginBottom: 12,
                        padding: '12px 14px',
                        background: 'rgba(164, 244, 61, 0.08)',
                        borderRadius: 12,
                      }}
                    >
                      <div>
                        <strong>
                          Arbitrage Spread: {featuredOpportunity.candidate.input_asset} /{' '}
                          {featuredOpportunity.candidate.output_asset}
                        </strong>
                        <div className="tx-sub">
                          Est. Net +{formatUnitValue(
                            featuredOpportunity.expected_net_profit,
                            featuredOpportunity.candidate.input_asset,
                            isOnChain
                          )}
                        </div>
                      </div>
                      <button
                        className="btn btn-lime btn-sm"
                        onClick={() => handleSimulateOpportunity(featuredOpportunity.candidate.id)}
                      >
                        Simulate Spread
                      </button>
                    </div>
                  )}

                  {pools.length === 0 ? (
                    <div className="empty-state">
                      <Sparkle size={24} weight="bold" />
                      <strong>Connecting to Stellar Pools...</strong>
                      <p>Fetching live SDEX liquidity pools from Stellar Horizon Testnet.</p>
                    </div>
                  ) : (
                    <div className="tx-list">
                      {pools.slice(0, 6).map((pool) => {
                        const tier = poolRiskTier(pool);
                        const aligned = tier === activePreset;
                        return (
                          <div
                            key={pool.pool_id}
                            className="tx-item"
                            style={{ cursor: 'pointer' }}
                            onClick={() => setSelectedPoolId(pool.pool_id)}
                          >
                            <div>
                              <div className="tx-title" style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                                <span>{pool.pair}</span>
                                <span className={`badge ${aligned ? 'badge-ok' : 'badge-muted'}`}>
                                  {PRESETS[tier].label}
                                  {aligned ? ' · Match' : ''}
                                </span>
                              </div>
                              <div className="tx-sub">
                                1 {pool.asset_a} = {pool.implied_price.toFixed(4)} {pool.asset_b} · Fee{' '}
                                {(pool.fee_bps / 100).toFixed(2)}%
                              </div>
                            </div>
                            <button
                              type="button"
                              className="btn btn-lime btn-sm"
                              onClick={(e) => {
                                e.stopPropagation();
                                openTradeForPool(pool);
                              }}
                            >
                              Trade
                            </button>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              </div>

              <div className="bottom-grid">
                <div className="goal-stack">
                  <div className="goal-card">
                    <div className="goal-head">
                      <div className="icon-pill">
                        <ShieldCheck size={18} weight="bold" />
                      </div>
                      <div>
                        <div className="with-tip" style={{ fontWeight: 600, fontSize: 14 }}>
                          Exposure Guardrail
                          <InfoTooltip text="Tracks how much capital is currently reserved in active, in-flight trades compared to your max exposure cap. It returns to 0% once trades settle or release." />
                        </div>
                        <div className="tx-sub tabular">
                          {data.portfolio_risk.total_reserved.toLocaleString()} /{' '}
                          {data.portfolio_risk.max_total_exposure.toLocaleString()} units
                        </div>
                      </div>
                    </div>
                    <div className="progress-track">
                      <div className="progress-fill" style={{ width: `${exposurePct}%` }} />
                    </div>
                    <div className="legend-row" style={{ fontSize: 12 }}>
                      <span className="muted">Active trades: {data.portfolio_risk.active_reservations}</span>
                      <span className="tabular" style={{ color: 'var(--ok)' }}>
                        {exposurePct}% used
                      </span>
                    </div>
                  </div>

                  <div className="goal-card">
                    <div className="goal-head">
                      <div className="icon-pill">
                        <ChartLineDown size={18} weight="bold" />
                      </div>
                      <div>
                        <div className="with-tip" style={{ fontWeight: 600, fontSize: 14 }}>
                          Daily Loss Limit
                          <InfoTooltip text="Automatically halts new trades if today's realized losses reach your configured cap. Adjust this limit anytime in Risk & Safety." />
                        </div>
                        <div className="tx-sub tabular">
                          {drawdownUsed.toLocaleString()} /{' '}
                          {data.portfolio_risk.max_daily_drawdown.toLocaleString()} units
                        </div>
                      </div>
                    </div>
                    <div className="progress-track">
                      <div className="progress-fill" style={{ width: `${drawdownPct}%` }} />
                    </div>
                    <div className="legend-row" style={{ fontSize: 12 }}>
                      <span className="muted">
                        Emergency Stop: {data.kill_switch_active ? 'ARMED' : 'Ready'}
                      </span>
                      <span style={{ color: 'var(--ok)' }}>Protected</span>
                    </div>
                  </div>
                </div>

                <div className="card">
                  <div className="card-head">
                    <h2 className="card-title with-tip">
                      Recent Trade &amp; Scan Activity
                      <InfoTooltip text="Shows your latest simulated and settled trades. Settled live transactions include a direct Stellar Expert explorer link for verification." />
                    </h2>
                    <button className="chip" onClick={() => setTab('portfolio')}>
                      Full History
                    </button>
                  </div>
                  {data.recent_executions.length === 0 && data.recent_reports.length === 0 ? (
                    <div className="empty-state">
                      <ArrowsLeftRight size={24} weight="bold" />
                      <strong>No Activity Yet</strong>
                      <p>Connect a wallet or start a simulated trade to see live execution activity.</p>
                    </div>
                  ) : (
                    <div className="tx-list">
                      {data.recent_executions.length === 0
                        ? data.recent_reports
                            .slice(-4)
                            .reverse()
                            .map((r) => (
                              <div key={`${r.source_id}-${r.sequence}`} className="tx-item">
                                <div className="tx-left">
                                  <div className="icon-pill">
                                    <CheckCircle size={16} weight="bold" />
                                  </div>
                                  <div>
                                    <div className="tx-title tabular">Ledger {r.sequence}</div>
                                    <div className="tx-sub">
                                      Scanned {r.strategies_evaluated.length} strategies · {r.approved.length} found
                                    </div>
                                  </div>
                                </div>
                                <span className="badge badge-muted">{r.mode}</span>
                              </div>
                            ))
                        : data.recent_executions
                            .slice(-5)
                            .reverse()
                            .map((e) => (
                              <div key={e.idempotency_key} className="tx-item">
                                <div className="tx-left">
                                  <div className="icon-pill">
                                    <ArrowsLeftRight size={16} weight="bold" />
                                  </div>
                                  <div>
                                    <div className="tx-title">{e.candidate_id}</div>
                                    <div className="tx-sub">
                                      {e.status} · {e.pnl_kind}
                                    </div>
                                  </div>
                                </div>
                                <div style={{ textAlign: 'right' }}>
                                  <div className="tabular" style={{ fontWeight: 600, color: 'var(--ok)', fontSize: 13 }}>
                                    +{e.net_profit} units
                                  </div>
                                  {e.tx_hash && (
                                    <a
                                      style={{ fontSize: 11 }}
                                      href={`https://stellar.expert/explorer/testnet/tx/${e.tx_hash}`}
                                      target="_blank"
                                      rel="noopener noreferrer"
                                    >
                                      Explorer
                                    </a>
                                  )}
                                </div>
                              </div>
                            ))}
                    </div>
                  )}
                </div>

                <div className="card">
                  <div className="card-head">
                    <h2 className="card-title with-tip">
                      Active Strategy Mix
                      <InfoTooltip text="Visual breakdown of your active trading strategies by execution activity and PnL weight. Click Manage to pause, enable, or add custom strategies." />
                    </h2>
                    <button className="chip" onClick={() => setTab('strategies')}>
                      Manage
                    </button>
                  </div>
                  {data.strategies.length === 0 ? (
                    <div className="empty-state">
                      <Lightning size={24} weight="bold" />
                      <strong>No Active Strategies</strong>
                      <p>Add or enable a strategy to start scanning markets.</p>
                    </div>
                  ) : (
                    <div className="donut-wrap">
                      <div className="donut-svg-box">
                        <svg viewBox="0 0 42 42" width="144" height="144">
                          <circle cx="21" cy="21" r="15.915" fill="transparent" stroke="#242832" strokeWidth="5.2" />
                          {donutSegments.map((seg) => (
                            <circle
                              key={seg.label}
                              cx="21"
                              cy="21"
                              r="15.915"
                              fill="transparent"
                              stroke={seg.color}
                              strokeWidth="5.2"
                              strokeDasharray={seg.dashArray}
                              strokeDashoffset={seg.dashOffset}
                            />
                          ))}
                        </svg>
                        <div className="donut-center">
                          <span>Top</span>
                          <strong>{donutSegments[0]?.label || 'None'}</strong>
                        </div>
                      </div>
                      <div className="legend">
                        {donutSegments.map((seg) => (
                          <div key={seg.label} className="legend-row">
                            <div className="legend-left">
                              <span className="dot" style={{ background: seg.color }} />
                              <span>{seg.label}</span>
                            </div>
                            <strong className="tabular">{seg.pct}%</strong>
                          </div>
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              </div>
            </>
          )}

          {tab === 'opportunities' && (
            <div className="page-stack">
              <div className="card">
                <div className="card-head">
                  <h2 className="card-title">Explainable Opportunities &amp; Plain-English AI Insights</h2>
                  <span className="badge badge-ok">{liveOpportunities.length} Ready</span>
                </div>
                {liveOpportunities.length === 0 ? (
                  <div className="empty-state">
                    <Sparkle size={26} weight="bold" />
                    <strong>No Profitable Opportunities Right Now</strong>
                    <p>
                      Meridian is scanning Stellar Testnet markets. Any spread that clears your fees and
                      safety limits will appear here with plain-English risk analysis.
                    </p>
                  </div>
                ) : (
                  <div className="table-scroll">
                    <table>
                      <thead>
                        <tr>
                          <th>Market Pair</th>
                          <th>Estimated Net Profit</th>
                          <th>Estimated Fees</th>
                          <th>AI Risk Explanation</th>
                          <th>Action</th>
                        </tr>
                      </thead>
                      <tbody>
                        {liveOpportunities.map((opp, idx) => {
                          const returnPct =
                            opp.candidate.estimated_costs > 0
                              ? ((opp.expected_net_profit / (opp.candidate.estimated_costs * 100)) * 100).toFixed(2)
                              : '0.00';
                          return (
                            <tr key={`${opp.candidate.id}-${idx}`}>
                              <td>
                                <strong>
                                  {opp.candidate.input_asset} → {opp.candidate.output_asset}
                                </strong>
                                <div className="tx-sub">Strategy: {opp.candidate.strategy_id}</div>
                              </td>
                              <td>
                                <strong style={{ color: 'var(--ok)' }}>
                                  +{formatUnitValue(opp.expected_net_profit, opp.candidate.input_asset, isOnChain)}
                                </strong>
                                <div className="tx-sub">Est. return ~{returnPct}% after fees</div>
                              </td>
                              <td>
                                {formatUnitValue(opp.candidate.estimated_costs, opp.candidate.input_asset, isOnChain)}
                              </td>
                              <td className="wrap-cell">
                                {opp.advisory
                                  ? plainAiInsight(
                                      opp.advisory.advisory_score,
                                      opp.advisory.anomaly_detected
                                    )
                                  : 'Low risk — Passed all deterministic safety and liquidity checks.'}
                              </td>
                              <td>
                                <button
                                  className="btn btn-lime btn-sm"
                                  onClick={() => handleSimulateOpportunity(opp.candidate.id)}
                                >
                                  Simulate
                                </button>
                              </td>
                            </tr>
                          );
                        })}
                      </tbody>
                    </table>
                  </div>
                )}
              </div>

              <div className="card">
                <div className="card-head">
                  <h2 className="card-title">Live Stellar Market Pools &amp; SDEX Order Book</h2>
                  <span className="chip">{(data.market_pools || []).length} Venues</span>
                </div>
                {(data.market_pools || []).length === 0 ? (
                  <div className="empty-state">
                    <Pulse size={26} weight="bold" />
                    <strong>No Live Pool Data Loaded</strong>
                    <p>Start the backend with <code>--testnet</code> to stream Horizon AMM pools and SDEX order books.</p>
                  </div>
                ) : (
                  <div className="table-scroll">
                    <table>
                      <thead>
                        <tr>
                          <th>Pair</th>
                          <th>Venue</th>
                          <th>Implied Price</th>
                          <th>Base Reserve</th>
                          <th>Quote Reserve</th>
                          <th>Pool Fee</th>
                        </tr>
                      </thead>
                      <tbody>
                        {data.market_pools.slice(0, 12).map((pool) => (
                          <tr key={pool.pool_id}>
                            <td>
                              <strong>{pool.pair}</strong>
                            </td>
                            <td>
                              <span className="badge badge-muted">{pool.venue}</span>
                            </td>
                            <td className="tabular">{pool.implied_price.toFixed(6)}</td>
                            <td className="tabular">
                              {formatAmount(pool.reserve_a, isOnChain)} {pool.asset_a}
                            </td>
                            <td className="tabular">
                              {formatAmount(pool.reserve_b, isOnChain)} {pool.asset_b}
                            </td>
                            <td>{(pool.fee_bps / 100).toFixed(2)}%</td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </div>
            </div>
          )}

          {tab === 'strategies' && (
            <div className="page-stack">
              <div className="card">
                <div className="card-head">
                  <h2 className="card-title">Choose How Meridian Works (Risk Preference)</h2>
                </div>
                <div className="page-grid" style={{ gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))' }}>
                  {(Object.keys(PRESETS) as Preset[]).map((key) => {
                    const p = PRESETS[key];
                    const selected = activePreset === key;
                    return (
                      <div
                        key={key}
                        className={`mini-card ${selected ? 'active-card' : ''}`}
                        onClick={() => handleApplyPreset(key)}
                      >
                        <div className="kpi-top">
                          <strong style={{ fontSize: 15 }}>{p.label}</strong>
                          {selected && <span className="badge badge-ok">Active</span>}
                        </div>
                        <p className="muted" style={{ fontSize: 12, margin: '8px 0' }}>
                          {p.subtitle}
                        </p>
                        <div className="tx-sub tabular">
                          Max Trade: {p.max_trade_notional.toLocaleString()} · Daily Loss Cap:{' '}
                          {p.max_daily_loss.toLocaleString()}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>

              <div className="card">
                <div className="card-head">
                  <h2 className="card-title">Active Strategies</h2>
                </div>
                {data.strategies.length === 0 ? (
                  <div className="empty-state">
                    <Lightning size={26} weight="bold" />
                    <strong>No Strategies Registered</strong>
                    <p>Click &ldquo;Advanced Custom Strategy&rdquo; to create or upload your first strategy.</p>
                  </div>
                ) : (
                  <div className="table-scroll">
                    <table>
                      <thead>
                        <tr>
                          <th>Name</th>
                          <th>Strategy Type</th>
                          <th>Status</th>
                          <th>Action</th>
                        </tr>
                      </thead>
                      <tbody>
                        {data.strategies.map((s) => (
                          <tr key={s.id}>
                            <td>
                              <strong>{s.name}</strong>
                              <div className="tx-sub">{s.id}</div>
                            </td>
                            <td>{plainStrategyType(s.kind)}</td>
                            <td>
                              <span className={`badge ${s.enabled ? 'badge-ok' : 'badge-muted'}`}>
                                {s.enabled ? 'active' : 'paused'}
                              </span>
                            </td>
                            <td>
                              <button
                                className="btn btn-sm"
                                onClick={() => handleToggleStrategy(s.id, s.enabled)}
                              >
                                {s.enabled ? 'Pause' : 'Enable'}
                              </button>
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </div>
            </div>
          )}

          {tab === 'portfolio' && (
            <div className="page-stack">
              <div className="card">
                <div className="card-head">
                  <div>
                    <h2 className="card-title with-tip">
                      Meridian Soroban Vault Contract
                      <InfoTooltip text="Public self-custodial Soroban smart contract deployed on Stellar Testnet. Handles user deposits, withdrawals, per-user risk caps, and transparent trade fee records." />
                    </h2>
                    <p className="tx-sub" style={{ margin: '4px 0 0' }}>
                      Shared on-chain contract (<code>deposit</code>, <code>withdraw</code>, <code>set_risk_cap</code>, <code>record_trade</code>)
                    </p>
                  </div>
                  {vaultContractId.startsWith('C') && vaultContractId.length >= 50 ? (
                    <a
                      className="badge badge-ok"
                      href={`https://stellar.expert/explorer/testnet/contract/${vaultContractId}`}
                      target="_blank"
                      rel="noopener noreferrer"
                    >
                      Verify on Stellar Expert
                    </a>
                  ) : (
                    <span className="badge badge-muted">Not Configured</span>
                  )}
                </div>
                <div style={{ display: 'flex', gap: 10, alignItems: 'center' }}>
                  <input
                    value={vaultContractId}
                    onChange={(e) => {
                      const val = e.target.value.trim();
                      setVaultContractId(val);
                      try {
                        localStorage.setItem('meridian_vault_contract_id', val);
                      } catch {
                        // ignore storage errors
                      }
                    }}
                    placeholder="Paste deployed Soroban Contract ID (C...)"
                  />
                </div>
              </div>

              <div className="page-grid">
                <div className="card">
                  <div className="card-head">
                    <h2 className="card-title">Connected Stellar Wallets</h2>
                  </div>
                  {data.portfolios.length === 0 ? (
                    <div className="empty-state">
                      <Wallet size={26} weight="bold" />
                      <strong>No Wallets Connected</strong>
                      <p>Use &ldquo;Connect Wallet&rdquo; at the top right to link Freighter or a Testnet wallet.</p>
                    </div>
                  ) : (
                    <div className="mini-accounts">
                      {data.portfolios.map((p) => {
                        const onChain = Boolean(p.account_id);
                        const xlm = p.balances.find((b) => b.asset === 'XLM')?.available ?? 0;
                        return (
                          <div
                            key={p.id}
                            className={`mini-card ${p.active ? 'active-card' : ''}`}
                            onClick={() => handleSelectPortfolio(p.id)}
                          >
                            <div className="kpi-top">
                              <span style={{ fontWeight: 600, fontSize: 13 }}>{p.label}</span>
                              <div className="icon-pill" style={{ width: 32, height: 32 }}>
                                <CurrencyCircleDollar size={16} weight="bold" />
                              </div>
                            </div>
                            <div className="mini-foot">
                              <strong className="tabular" style={{ fontSize: 16 }}>
                                {formatAmount(xlm, onChain)} {onChain ? 'XLM' : ''}
                              </strong>
                              <span className="acct-tag">
                                {p.account_id ? `··· ${p.account_id.slice(-4)}` : p.id}
                              </span>
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>

                <div className="card">
                  <div className="card-head">
                    <h2 className="card-title with-tip">
                      Deposit into Meridian Vault
                      <InfoTooltip text="Move assets between your connected Stellar wallet and your Meridian Vault allocation. Withdrawals return funds directly to your wallet." />
                    </h2>
                  </div>
                  <form onSubmit={handleDepositToMeridian}>
                    <div className="form-grid">
                      <label>
                        Asset
                        <select value={depositAsset} onChange={(e) => setDepositAsset(e.target.value)}>
                          <option value="XLM">XLM</option>
                          <option value="USDC">USDC</option>
                        </select>
                      </label>
                      <label>
                        Deposit Amount (base units)
                        <input
                          type="number"
                          value={depositAmount}
                          onChange={(e) => setDepositAmount(e.target.value)}
                          required
                        />
                      </label>
                    </div>
                    <div className="form-actions">
                      <button className="btn btn-lime" type="submit" disabled={vaultBusy !== null}>
                        <Plus size={15} weight="bold" />
                        {vaultBusy === 'deposit' ? 'Depositing...' : 'Deposit to Meridian'}
                      </button>
                      <button
                        type="button"
                        className="btn"
                        disabled={vaultBusy !== null}
                        onClick={handleWithdrawFromMeridian}
                      >
                        <ArrowsLeftRight size={15} weight="bold" />
                        {vaultBusy === 'withdraw' ? 'Withdrawing...' : 'Withdraw to Wallet'}
                      </button>
                    </div>
                  </form>
                </div>
              </div>

              <div className="card">
                <div className="card-head">
                  <h2 className="card-title with-tip">
                    Trade History &amp; Active Monitoring
                    <InfoTooltip text="Complete audit log of every simulated dry-run and settled on-chain trade, including status, PnL type, and clickable Stellar Expert transaction hashes." />
                  </h2>
                  <button className="btn btn-lime btn-sm" onClick={() => setTradeModalOpen(true)}>
                    <ArrowsLeftRight size={14} weight="bold" />
                    Initiate New Trade
                  </button>
                </div>
                {data.recent_executions.length === 0 ? (
                  <div className="empty-state">
                    <ArrowsLeftRight size={26} weight="bold" />
                    <strong>No Trades Executed Yet</strong>
                    <p>Click &ldquo;Initiate New Trade&rdquo; to simulate or execute your first Stellar Testnet trade.</p>
                  </div>
                ) : (
                  <div className="table-scroll">
                    <table>
                      <thead>
                        <tr>
                          <th>Trade / Opportunity</th>
                          <th>Status</th>
                          <th>Result Type</th>
                          <th>Net Profit</th>
                          <th>Stellar Explorer</th>
                        </tr>
                      </thead>
                      <tbody>
                        {[...data.recent_executions].reverse().map((e) => (
                          <tr key={e.idempotency_key}>
                            <td>{e.candidate_id}</td>
                            <td>{e.status}</td>
                            <td>{e.pnl_kind}</td>
                            <td style={{ color: 'var(--ok)' }}>+{e.net_profit} units</td>
                            <td>
                              {e.tx_hash ? (
                                <a
                                  href={`https://stellar.expert/explorer/testnet/tx/${e.tx_hash}`}
                                  target="_blank"
                                  rel="noopener noreferrer"
                                >
                                  {e.tx_hash.slice(0, 14)}
                                </a>
                              ) : (
                                <span className="muted">Simulated only</span>
                              )}
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </div>
            </div>
          )}

          {tab === 'safety' && (
            <div className="page-grid">
              <div className="card">
                <div className="card-head">
                  <h2 className="card-title with-tip">
                    Safety Limits &amp; Loss Protection
                    <InfoTooltip text="Hard guardrails enforced on every trade before simulation or signing. Strategies and AI insights can never override these limits." />
                  </h2>
                </div>
                <form onSubmit={handleUpdateRiskPolicy}>
                  <div className="form-grid">
                    <label>
                      Max Trade Size (base units)
                      <input type="number" value={maxTrade} onChange={(e) => setMaxTrade(e.target.value)} required />
                    </label>
                    <label>
                      Minimum Net Profit (base units)
                      <input type="number" value={minProfit} onChange={(e) => setMinProfit(e.target.value)} required />
                    </label>
                    <label>
                      Max Market Data Age (seconds)
                      <input type="number" value={maxAge} onChange={(e) => setMaxAge(e.target.value)} required />
                    </label>
                    <label>
                      Daily Loss Limit (base units)
                      <input type="number" value={maxDailyLoss} onChange={(e) => setMaxDailyLoss(e.target.value)} required />
                    </label>
                  </div>
                  <div className="form-actions">
                    <button className="btn btn-lime" type="submit">
                      <ShieldCheck size={15} weight="bold" />
                      Save Safety Limits
                    </button>
                  </div>
                </form>
              </div>

              <div className="card">
                <div className="card-head">
                  <h2 className="card-title">Emergency Stop &amp; Honest Risk Disclosure</h2>
                </div>
                <p className="muted" style={{ marginTop: 0 }}>
                  Returns are uncertain and never guaranteed. Meridian validates market freshness,
                  simulates transactions before signing, and enforces your daily loss limit. You can
                  halt all trading immediately below.
                </p>
                <div className="form-actions">
                  <button
                    className={`btn ${data.kill_switch_active ? 'btn-safe' : 'btn-danger'}`}
                    onClick={() => setKillSwitchModalOpen(true)}
                  >
                    <Power size={15} weight="bold" />
                    {data.kill_switch_active ? 'Disarm Emergency Stop' : 'Activate Emergency Stop'}
                  </button>
                </div>
              </div>
            </div>
          )}

          {/* Separate Page: User Profile + Linked Stellar Account */}
          {tab === 'profile' && (
            <div className="page-grid">
              <div className="card">
                <div className="card-head">
                  <h2 className="card-title">User Profile &amp; Sign-In Method</h2>
                  <span className="badge badge-ok">{profAuth}</span>
                </div>
                <form onSubmit={handleSaveProfile}>
                  <div className="form-grid">
                    <label>
                      Display Name
                      <input value={profName} onChange={(e) => setProfName(e.target.value)} required />
                    </label>
                    <label>
                      Email Address
                      <input type="email" value={profEmail} onChange={(e) => setProfEmail(e.target.value)} placeholder="you@example.com" />
                    </label>
                    <label>
                      Primary Sign-In Method
                      <select value={profAuth} onChange={(e) => setProfAuth(e.target.value)}>
                        <option value="stellar_wallet">Stellar Wallet (Varial / xBull / Albedo / Rabet)</option>
                        <option value="stellar_public_key">Stellar Testnet G... Key</option>
                      </select>
                    </label>
                    <label>
                      Default Network
                      <select value={profNetwork} onChange={(e) => setProfNetwork(e.target.value)}>
                        <option value="stellar-testnet">Stellar Testnet</option>
                        <option value="stellar-mainnet">Stellar Mainnet</option>
                      </select>
                    </label>
                  </div>
                  <div className="form-actions">
                    <button className="btn btn-lime" type="submit">
                      <CheckCircle size={15} weight="bold" />
                      Save Profile
                    </button>
                    <button type="button" className="btn" onClick={() => setTab('alerts')}>
                      <Gear size={15} weight="bold" />
                      Alert Settings
                    </button>
                    <button type="button" className="btn btn-danger" onClick={handleSignOut}>
                      Sign Out
                    </button>
                  </div>
                </form>
              </div>

              <div className="card">
                <div className="card-head">
                  <h2 className="card-title">Linked Stellar Account</h2>
                  <span className={`badge ${isOnChain ? 'badge-ok' : 'badge-muted'}`}>
                    {isOnChain ? 'Linked' : 'Not Linked'}
                  </span>
                </div>
                {isOnChain && activePortfolio?.account_id ? (
                  <div className="tx-list">
                    <div className="tx-item">
                      <span className="muted">Active Wallet</span>
                      <strong>{activePortfolio.label}</strong>
                    </div>
                    <div className="tx-item">
                      <span className="muted">Stellar Public Key</span>
                      <span className="tabular">{activePortfolio.account_id}</span>
                    </div>
                    <div className="tx-item">
                      <span className="muted">XLM Balance</span>
                      <strong>{formatAmount(xlmBalance, true)} XLM</strong>
                    </div>
                    <div className="form-actions">
                      <button type="button" className="btn" onClick={() => setWalletModalOpen(true)}>
                        <Wallet size={15} weight="bold" />
                        Switch or Link Another Wallet
                      </button>
                      <button type="button" className="btn btn-danger" onClick={handleDisconnectWallet}>
                        Disconnect Wallet
                      </button>
                    </div>
                  </div>
                ) : (
                  <div className="empty-state">
                    <Wallet size={26} weight="bold" />
                    <strong>No Stellar Account Linked Yet</strong>
                    <p>
                      Signed in with Email or Passkey? Link a Freighter, xBull, Albedo, or Testnet{' '}
                      <code>G...</code> account so Meridian can sync balances and simulate trades.
                    </p>
                    <button
                      type="button"
                      className="btn btn-lime btn-sm"
                      onClick={() => setWalletModalOpen(true)}
                    >
                      Link Stellar Wallet
                    </button>
                  </div>
                )}
              </div>
            </div>
          )}

          {/* Separate Page: Alert Channel Settings */}
          {tab === 'alerts' && (
            <div className="page-stack">
              <div className="card" style={{ maxWidth: 760 }}>
                <div className="card-head">
                  <h2 className="card-title">Alert Channels (In-App, Telegram, WhatsApp, Email)</h2>
                  <button type="button" className="btn btn-sm" onClick={handleSendTestAlert}>
                    <Bell size={14} weight="bold" />
                    Send Test Alert
                  </button>
                </div>
                <form onSubmit={handleSaveNotifications}>
                  <div className="toggle-row">
                    <span>In-App Platform Notifications</span>
                    <input type="checkbox" checked={inAppEnabled} onChange={(e) => setInAppEnabled(e.target.checked)} />
                  </div>
                  <div className="toggle-row">
                    <span>Telegram Bot Alerts {data.notification_settings?.telegram_configured ? '(Token saved)' : ''}</span>
                    <input type="checkbox" checked={tgEnabled} onChange={(e) => setTgEnabled(e.target.checked)} />
                  </div>
                  {tgEnabled && (
                    <div className="form-grid" style={{ margin: '12px 0' }}>
                      <label>
                        Telegram Bot Token
                        <input type="password" value={tgToken} onChange={(e) => setTgToken(e.target.value)} placeholder="123456:ABC..." />
                      </label>
                      <label>
                        Telegram Chat ID
                        <input value={tgChatId} onChange={(e) => setTgChatId(e.target.value)} placeholder="987654321" />
                      </label>
                    </div>
                  )}

                  <div className="toggle-row">
                    <span>WhatsApp Webhook Alerts {data.notification_settings?.whatsapp_webhook_configured ? '(Configured)' : ''}</span>
                    <input type="checkbox" checked={waEnabled} onChange={(e) => setWaEnabled(e.target.checked)} />
                  </div>
                  {waEnabled && (
                    <div className="form-grid" style={{ margin: '12px 0' }}>
                      <label>
                        WhatsApp Number
                        <input value={waNumber} onChange={(e) => setWaNumber(e.target.value)} placeholder="+15551234567" />
                      </label>
                      <label>
                        WhatsApp Webhook URL (e.g. Twilio / Meta relay)
                        <input value={waWebhook} onChange={(e) => setWaWebhook(e.target.value)} placeholder="https://..." />
                      </label>
                    </div>
                  )}

                  <div className="toggle-row">
                    <span>Email Webhook Alerts {data.notification_settings?.email_webhook_configured ? '(Configured)' : ''}</span>
                    <input type="checkbox" checked={emailEnabled} onChange={(e) => setEmailEnabled(e.target.checked)} />
                  </div>
                  {emailEnabled && (
                    <div className="form-grid" style={{ margin: '12px 0' }}>
                      <label>
                        Recipient Email
                        <input type="email" value={emailAddr} onChange={(e) => setEmailAddr(e.target.value)} placeholder="alerts@example.com" />
                      </label>
                      <label>
                        Email Relay Webhook URL
                        <input value={emailWebhook} onChange={(e) => setEmailWebhook(e.target.value)} placeholder="https://..." />
                      </label>
                    </div>
                  )}

                  <div className="toggle-row">
                    <span>Alert on New Market Opportunities</span>
                    <input type="checkbox" checked={notifyOpp} onChange={(e) => setNotifyOpp(e.target.checked)} />
                  </div>
                  <div className="toggle-row">
                    <span>Alert on Trade Execution / Simulation</span>
                    <input type="checkbox" checked={notifyTrade} onChange={(e) => setNotifyTrade(e.target.checked)} />
                  </div>
                  <div className="toggle-row">
                    <span>Alert on Emergency Stop Trigger</span>
                    <input type="checkbox" checked={notifyKill} onChange={(e) => setNotifyKill(e.target.checked)} />
                  </div>

                  <div className="form-actions">
                    <button className="btn btn-lime" type="submit">
                      Save Alert Settings
                    </button>
                  </div>
                </form>
              </div>
            </div>
          )}
        </main>
      </div>

      {/* Modal: On-Chain Stellar Wallet Authentication */}
      {walletModalOpen && (
        <div className="modal-backdrop" onClick={() => setWalletModalOpen(false)}>
          <div className="modal-card" style={{ maxWidth: 460 }} onClick={(e) => e.stopPropagation()}>
            <div className="card-head">
              <div>
                <h2 className="card-title">Connect Stellar Wallet</h2>
                <p className="tx-sub" style={{ margin: '4px 0 0' }}>
                  On-chain authentication via Varial (Freighter), xBull, Albedo, Rabet, or Testnet G... key
                </p>
              </div>
              <button className="arrow-badge" onClick={() => setWalletModalOpen(false)} aria-label="Close">
                <X size={16} weight="bold" />
              </button>
            </div>

            {walletNotice && (
              <div
                className={`alert ${walletNotice.kind === 'error' ? 'alert-error' : 'alert-ok'}`}
                style={{ marginBottom: 16 }}
              >
                {walletNotice.text}
              </div>
            )}

            {(activePortfolio?.account_id || (profAuth && profAuth !== 'guest')) && (
              <div
                className="tx-item"
                style={{
                  marginBottom: 16,
                  padding: '12px 14px',
                  background: 'rgba(255,255,255,0.03)',
                  borderRadius: 12,
                }}
              >
                <div>
                  <strong>
                    {activePortfolio?.account_id
                      ? `${activePortfolio.label} (${activePortfolio.account_id.slice(0, 4)}...${activePortfolio.account_id.slice(-4)})`
                      : `Signed in as ${profName}`}
                  </strong>
                  <div className="tx-sub">
                    {profEmail ? `${profEmail} · ${profAuth}` : `Auth: ${profAuth}`}
                  </div>
                </div>
                <div style={{ display: 'flex', gap: 8 }}>
                  {activePortfolio?.account_id && (
                    <button
                      type="button"
                      className="btn btn-sm"
                      onClick={handleDisconnectWallet}
                    >
                      Disconnect
                    </button>
                  )}
                  <button
                    type="button"
                    className="btn btn-danger btn-sm"
                    onClick={handleSignOut}
                  >
                    Sign Out
                  </button>
                </div>
              </div>
            )}

            <div className="wallet-list">
              <button
                type="button"
                className="wallet-option"
                onClick={() => handleConnectNamedWallet('freighter')}
              >
                <span className="wallet-option-left">
                  <Wallet size={18} weight="bold" style={{ color: 'var(--lime)' }} />
                  Varial (Freighter)
                </span>
                <span className="badge badge-ok">
                  {varialDetected ||
                  (typeof window !== 'undefined' &&
                    (window.varialApi || window.varial || window.freighterApi))
                    ? 'Detected'
                    : 'Extension'}
                </span>
              </button>

              <button
                type="button"
                className="wallet-option"
                onClick={() => handleConnectNamedWallet('xbull')}
              >
                <span className="wallet-option-left">
                  <Wallet size={18} weight="bold" />
                  xBull Wallet
                </span>
                <span className="badge badge-muted">
                  {typeof window !== 'undefined' && window.xBullSDK ? 'Detected' : 'Stellar'}
                </span>
              </button>

              <button
                type="button"
                className="wallet-option"
                onClick={() => handleConnectNamedWallet('albedo')}
              >
                <span className="wallet-option-left">
                  <Wallet size={18} weight="bold" />
                  Albedo
                </span>
                <span className="badge badge-muted">Web Signer</span>
              </button>

              <button
                type="button"
                className="wallet-option"
                onClick={() => handleConnectNamedWallet('rabet')}
              >
                <span className="wallet-option-left">
                  <Wallet size={18} weight="bold" />
                  Rabet
                </span>
                <span className="badge badge-muted">
                  {typeof window !== 'undefined' && window.rabet ? 'Detected' : 'Extension'}
                </span>
              </button>

              <button
                type="button"
                className="wallet-option"
                onClick={() => setShowManualKey((v) => !v)}
              >
                <span className="wallet-option-left">
                  <Plus size={18} weight="bold" style={{ color: 'var(--lime)' }} />
                  Lobstr / Public Key (G...) &amp; Friendbot
                </span>
                <span className="badge badge-muted">{showManualKey ? 'Hide' : 'Testnet'}</span>
              </button>
            </div>

            {showManualKey && (
              <div style={{ marginTop: 16 }}>
                <div className="form-grid">
                  <label style={{ gridColumn: '1 / -1' }}>
                    Stellar Testnet Public Key (G...)
                    <input
                      value={connectPublicKey}
                      onChange={(e) => setConnectPublicKey(e.target.value)}
                      placeholder="G..."
                    />
                  </label>
                  <label style={{ gridColumn: '1 / -1' }}>
                    Wallet Label
                    <input
                      value={connectLabel}
                      onChange={(e) => setConnectLabel(e.target.value)}
                      placeholder="My Testnet Wallet"
                    />
                  </label>
                </div>

                <div className="form-actions">
                  <button
                    type="button"
                    className="btn btn-lime"
                    disabled={fundingBusy}
                    onClick={() => handleFundAndConnectTestnet(false)}
                  >
                    Connect &amp; Sync
                  </button>
                  <button
                    type="button"
                    className="btn"
                    disabled={fundingBusy}
                    onClick={() => handleFundAndConnectTestnet(true)}
                  >
                    {fundingBusy ? 'Funding...' : 'Fund with Friendbot'}
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      )}

      {/* Modal: Advanced Custom Strategy */}
      {strategyModalOpen && (
        <div className="modal-backdrop" onClick={() => setStrategyModalOpen(false)}>
          <div className="modal-card" onClick={(e) => e.stopPropagation()}>
            <div className="card-head">
              <h2 className="card-title">Create or Upload Custom Strategy</h2>
              <button className="arrow-badge" onClick={() => setStrategyModalOpen(false)} aria-label="Close">
                <X size={16} weight="bold" />
              </button>
            </div>

            <div className="chip-group" style={{ marginBottom: 20 }}>
              <button
                className={`chip ${strategyModalTab === 'form' ? 'active' : ''}`}
                onClick={() => setStrategyModalTab('form')}
              >
                Guided Builder
              </button>
              <button
                className={`chip ${strategyModalTab === 'json' ? 'active' : ''}`}
                onClick={() => setStrategyModalTab('json')}
              >
                Upload / Paste JSON
              </button>
            </div>

            {strategyModalTab === 'form' ? (
              <form onSubmit={handleCreateStrategy}>
                <div className="form-grid">
                  <label>
                    Strategy ID
                    <input value={stratId} onChange={(e) => setStratId(e.target.value)} placeholder="my-xlm-arb" required />
                  </label>
                  <label>
                    Display Name
                    <input value={stratName} onChange={(e) => setStratName(e.target.value)} placeholder="My XLM Arb" required />
                  </label>
                  <label>
                    Rule Type
                    <select value={ruleType} onChange={(e) => setRuleType(e.target.value as typeof ruleType)}>
                      <option value="spot_spread">Cross-Venue Spot Spread</option>
                      <option value="price_threshold">Price Threshold Band</option>
                      <option value="pool_liquidity">Pool Liquidity Trigger</option>
                    </select>
                  </label>
                  <label>
                    Allowed Venues
                    <input value={venues} onChange={(e) => setVenues(e.target.value)} required />
                  </label>
                  <label>
                    Base Asset
                    <input value={baseAsset} onChange={(e) => setBaseAsset(e.target.value)} required />
                  </label>
                  <label>
                    Quote Asset
                    <input value={quoteAsset} onChange={(e) => setQuoteAsset(e.target.value)} required />
                  </label>
                  <label>
                    Commit Amount (base units)
                    <input type="number" value={tradeAmount} onChange={(e) => setTradeAmount(e.target.value)} required />
                  </label>

                  {ruleType === 'spot_spread' && (
                    <label>
                      Minimum Spread (bps, 100 = 1%)
                      <input type="number" value={minSpreadBps} onChange={(e) => setMinSpreadBps(e.target.value)} required />
                    </label>
                  )}

                  {ruleType === 'price_threshold' && (
                    <>
                      <label>
                        Min Price (scaled 1e6)
                        <input type="number" value={minPriceScaled} onChange={(e) => setMinPriceScaled(e.target.value)} />
                      </label>
                      <label>
                        Max Price (scaled 1e6)
                        <input type="number" value={maxPriceScaled} onChange={(e) => setMaxPriceScaled(e.target.value)} />
                      </label>
                      <label>
                        Expected Edge (bps)
                        <input type="number" value={edgeBps} onChange={(e) => setEdgeBps(e.target.value)} required />
                      </label>
                    </>
                  )}

                  {ruleType === 'pool_liquidity' && (
                    <>
                      <label>
                        Min Reserve Base
                        <input type="number" value={minReserveBase} onChange={(e) => setMinReserveBase(e.target.value)} required />
                      </label>
                      <label>
                        Max Fee (bps)
                        <input type="number" value={maxFeeBps} onChange={(e) => setMaxFeeBps(e.target.value)} required />
                      </label>
                      <label>
                        Expected Edge (bps)
                        <input type="number" value={edgeBps} onChange={(e) => setEdgeBps(e.target.value)} required />
                      </label>
                    </>
                  )}
                </div>
                <div className="form-actions">
                  <button className="btn btn-lime" type="submit">
                    <Plus size={15} weight="bold" />
                    Register &amp; Activate
                  </button>
                </div>
              </form>
            ) : (
              <form onSubmit={handleCreateStrategyFromJson}>
                <label style={{ marginBottom: 12 }}>
                  Upload Strategy JSON File
                  <input type="file" accept=".json,application/json" onChange={handleJsonFileUpload} />
                </label>
                <label>
                  Or Paste Strategy JSON
                  <textarea
                    rows={10}
                    value={jsonStrategyInput}
                    onChange={(e) => setJsonStrategyInput(e.target.value)}
                    placeholder='{"id":"my-strat","name":"My Strat","version":"0.1.0","enabled":true,...}'
                    required
                  />
                </label>
                <div className="form-actions">
                  <button className="btn btn-lime" type="submit">
                    <UploadSimple size={15} weight="bold" />
                    Import &amp; Activate JSON
                  </button>
                </div>
              </form>
            )}
          </div>
        </div>
      )}

      {/* Modal: Start / Initiate Trade */}
      {tradeModalOpen && (
        <div className="modal-backdrop" onClick={() => setTradeModalOpen(false)}>
          <div className="modal-card" onClick={(e) => e.stopPropagation()}>
            <div className="card-head">
              <h2 className="card-title">Start a Trade Entry</h2>
              <button className="arrow-badge" onClick={() => setTradeModalOpen(false)} aria-label="Close">
                <X size={16} weight="bold" />
              </button>
            </div>

            {tradeNotice && (
              <div
                className={`alert ${tradeNotice.kind === 'error' ? 'alert-error' : 'alert-ok'}`}
                style={{ marginBottom: 16 }}
              >
                {tradeNotice.text}
              </div>
            )}

            <form onSubmit={handleInitiateTrade}>
              <div className="form-grid">
                <label>
                  Funding Source
                  <select
                    value={fundingSource}
                    onChange={(e) => setFundingSource(e.target.value as 'wallet' | 'deposit')}
                  >
                    <option value="wallet">Pay Directly from Connected Wallet</option>
                    <option value="deposit">Pay from Meridian Vault Deposit</option>
                  </select>
                </label>
                <label>
                  Strategy
                  <select
                    value={selectedStrategyId}
                    onChange={(e) => setSelectedStrategyId(e.target.value)}
                  >
                    {data.strategies.map((s) => (
                      <option key={s.id} value={s.id}>
                        {s.name} ({s.id})
                      </option>
                    ))}
                  </select>
                </label>
                <label>
                  Input Asset
                  <select value={commitAsset} onChange={(e) => setCommitAsset(e.target.value)}>
                    <option value="XLM">XLM</option>
                    <option value="USDC">USDC</option>
                  </select>
                </label>
                <label>
                  Target Asset
                  <select value={commitOutputAsset} onChange={(e) => setCommitOutputAsset(e.target.value)}>
                    <option value="USDC">USDC</option>
                    <option value="XLM">XLM</option>
                  </select>
                </label>
                <label>
                  Amount to Commit (base units)
                  <input
                    type="number"
                    value={commitAmount}
                    onChange={(e) => setCommitAmount(e.target.value)}
                    required
                  />
                </label>
                <label>
                  Max Slippage Tolerance (%)
                  <input
                    type="number"
                    step="0.1"
                    value={maxSlippagePct}
                    onChange={(e) => setMaxSlippagePct(e.target.value)}
                    required
                  />
                </label>
                <label>
                  Minimum Expected Net Profit (base units)
                  <input
                    type="number"
                    value={minTradeProfit}
                    onChange={(e) => setMinTradeProfit(e.target.value)}
                    required
                  />
                </label>
                <label>
                  Execution Mode
                  <select
                    value={tradeExecuteLive ? 'live' : 'sim'}
                    onChange={(e) => setTradeExecuteLive(e.target.value === 'live')}
                  >
                    <option value="sim">Simulate Only (Safe Dry-Run)</option>
                    <option value="live">Submit Live to Stellar Testnet</option>
                  </select>
                </label>
              </div>
              <p className="tx-sub" style={{ marginTop: 12 }}>
                Fee Schedule: {((data.fee_schedule?.execution_fee_bps ?? 5) / 100).toFixed(2)}% execution +{' '}
                {((data.fee_schedule?.performance_fee_bps ?? 500) / 100).toFixed(1)}% on positive net profit
                {data.fee_schedule?.treasury_account ? '' : ' (waived on Testnet)'}
              </p>
              <div className="form-actions">
                <button className="btn btn-lime" type="submit" disabled={tradeBusy}>
                  <ArrowsLeftRight size={15} weight="bold" />
                  {tradeBusy
                    ? tradeExecuteLive
                      ? 'Submitting to Stellar Testnet...'
                      : 'Simulating...'
                    : tradeExecuteLive
                    ? 'Simulate & Submit Live'
                    : 'Simulate & Initiate Trade'}
                </button>
                <button
                  type="button"
                  className="btn"
                  onClick={() => {
                    setTradeModalOpen(false);
                    setStrategyModalOpen(true);
                  }}
                >
                  + New Custom Strategy
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* Modal: Deposit to Meridian */}
      {depositModalOpen && (
        <div className="modal-backdrop" onClick={() => setDepositModalOpen(false)}>
          <div className="modal-card" style={{ maxWidth: 440 }} onClick={(e) => e.stopPropagation()}>
            <div className="card-head">
              <h2 className="card-title">Deposit to Meridian</h2>
              <button className="arrow-badge" onClick={() => setDepositModalOpen(false)} aria-label="Close">
                <X size={16} weight="bold" />
              </button>
            </div>
            <form onSubmit={handleDepositToMeridian}>
              <div className="form-grid">
                <label>
                  Asset
                  <select value={depositAsset} onChange={(e) => setDepositAsset(e.target.value)}>
                    <option value="XLM">XLM</option>
                    <option value="USDC">USDC</option>
                  </select>
                </label>
                <label>
                  Amount (base units)
                  <input
                    type="number"
                    min="1"
                    value={depositAmount}
                    onChange={(e) => setDepositAmount(e.target.value)}
                    required
                  />
                </label>
              </div>
              <div className="form-actions">
                <button className="btn btn-lime" type="submit" disabled={vaultBusy !== null}>
                  <Plus size={15} weight="bold" />
                  {vaultBusy === 'deposit' ? 'Depositing...' : 'Deposit to Vault'}
                </button>
                <button
                  type="button"
                  className="btn"
                  disabled={vaultBusy !== null}
                  onClick={handleWithdrawFromMeridian}
                >
                  <ArrowsLeftRight size={15} weight="bold" />
                  {vaultBusy === 'withdraw' ? 'Withdrawing...' : 'Withdraw to Wallet'}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* Confirmation Modal: Emergency Stop */}
      {killSwitchModalOpen && (
        <div className="modal-backdrop" onClick={() => setKillSwitchModalOpen(false)}>
          <div className="modal-card" style={{ maxWidth: 440 }} onClick={(e) => e.stopPropagation()}>
            <div className="card-head">
              <h2 className="card-title">
                {data.kill_switch_active ? 'Disarm Emergency Stop?' : 'Activate Emergency Stop?'}
              </h2>
              <button
                className="arrow-badge"
                onClick={() => setKillSwitchModalOpen(false)}
                aria-label="Close"
              >
                <X size={16} weight="bold" />
              </button>
            </div>
            <p className="tx-sub" style={{ marginTop: 0, lineHeight: 1.6 }}>
              {data.kill_switch_active
                ? 'Resuming will re-enable automated opportunity scanning and allow trade initiation under your configured Risk & Safety limits.'
                : 'Activating the Emergency Stop will immediately halt all automated strategy scanning and block any new simulated or live trade executions until you disarm it.'}
            </p>
            <div className="form-actions">
              <button
                type="button"
                className="btn"
                onClick={() => setKillSwitchModalOpen(false)}
              >
                Cancel
              </button>
              <button
                type="button"
                className={`btn ${data.kill_switch_active ? 'btn-safe' : 'btn-danger'}`}
                onClick={async () => {
                  setKillSwitchModalOpen(false);
                  await handleKillSwitch();
                }}
              >
                <Power size={15} weight="bold" />
                {data.kill_switch_active ? 'Yes, Resume Trading' : 'Yes, Halt All Trading'}
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Processing Transaction Loader Modal */}
      {txProgress && (
        <div className="modal-backdrop" style={{ zIndex: 1200 }}>
          <div className="modal-card" style={{ maxWidth: 400, textAlign: 'center', padding: 28 }}>
            <div className="spinner" aria-hidden="true" />
            <h2 className="card-title" style={{ marginBottom: 8 }}>
              {txProgress.title}
            </h2>
            <p className="tx-sub" style={{ margin: 0 }}>
              {txProgress.detail}
            </p>
          </div>
        </div>
      )}

      {/* Modal: Notifications (Alerts Only + Empty State) */}
      {notifModalOpen && (
        <div className="modal-backdrop" onClick={() => setNotifModalOpen(false)}>
          <div className="modal-card" onClick={(e) => e.stopPropagation()}>
            <div className="card-head">
              <h2 className="card-title">Alerts</h2>
              <div className="chip-group">
                {(data.notifications || []).length > 0 && (
                  <button className="chip" onClick={handleMarkAllRead}>
                    Mark all read
                  </button>
                )}
                <button className="arrow-badge" onClick={() => setNotifModalOpen(false)} aria-label="Close">
                  <X size={16} weight="bold" />
                </button>
              </div>
            </div>
            {(data.notifications || []).length === 0 ? (
              <div className="empty-state">
                <Bell size={28} weight="bold" />
                <strong>No Alerts Yet</strong>
                <p>
                  You will see real-time alerts here when opportunities are found, trades are simulated or
                  executed, or the Emergency Stop is triggered.
                </p>
              </div>
            ) : (
              <div className="tx-list">
                {[...data.notifications].reverse().map((n) => (
                  <div key={n.id} className="tx-item">
                    <div>
                      <div className="tx-title">
                        {n.title}{' '}
                        {!n.read && (
                          <span className="badge badge-ok" style={{ marginLeft: 6 }}>
                            new
                          </span>
                        )}
                      </div>
                      <div className="tx-sub wrap-cell">{n.message}</div>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
