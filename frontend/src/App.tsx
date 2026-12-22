import { FormEvent, useEffect, useState } from 'react';
import type { DashboardSnapshot } from './types';

type Tab = 'overview' | 'strategies' | 'portfolios' | 'advisory';

const API_BASE = import.meta.env.VITE_API_BASE || '';

export default function App() {
  const [data, setData] = useState<DashboardSnapshot | null>(null);
  const [tab, setTab] = useState<Tab>('overview');
  const [notice, setNotice] = useState<{ kind: 'ok' | 'error'; text: string } | null>(null);

  // Create Strategy form state
  const [stratId, setStratId] = useState('');
  const [stratName, setStratName] = useState('');
  const [ruleType, setRuleType] = useState<'spot_spread' | 'price_threshold' | 'pool_liquidity'>('spot_spread');
  const [venues, setVenues] = useState('soroswap,aquarius,stellar-sdex-amm');
  const [baseAsset, setBaseAsset] = useState('XLM');
  const [quoteAsset, setQuoteAsset] = useState('USDC');
  const [minSpreadBps, setMinSpreadBps] = useState('150');
  const [tradeAmount, setTradeAmount] = useState('5000');
  const [minPriceScaled, setMinPriceScaled] = useState('80000');
  const [maxPriceScaled, setMaxPriceScaled] = useState('180000');
  const [edgeBps, setEdgeBps] = useState('50');
  const [minReserveBase, setMinReserveBase] = useState('50000');
  const [maxFeeBps, setMaxFeeBps] = useState('50');

  // Create Portfolio form state
  const [portId, setPortId] = useState('');
  const [portLabel, setPortLabel] = useState('');
  const [portAccount, setPortAccount] = useState('');
  const [initXlm, setInitXlm] = useState('40000');
  const [initUsdc, setInitUsdc] = useState('20000');

  // Risk Policy form state
  const [maxTrade, setMaxTrade] = useState('');
  const [minProfit, setMinProfit] = useState('');
  const [maxAge, setMaxAge] = useState('');
  const [maxDailyLoss, setMaxDailyLoss] = useState('');

  async function fetchStatus() {
    try {
      const res = await fetch(`${API_BASE}/api/status`);
      if (!res.ok) return;
      const snap: DashboardSnapshot = await res.json();
      setData(snap);
      if (!maxTrade) {
        setMaxTrade(String(snap.trade_risk_policy.max_trade_notional));
        setMinProfit(String(snap.trade_risk_policy.min_expected_net_profit));
        setMaxAge(String(snap.trade_risk_policy.max_data_age_secs));
        setMaxDailyLoss(String(snap.trade_risk_policy.max_daily_loss));
      }
    } catch {
      // Backend may be starting up
    }
  }

  useEffect(() => {
    fetchStatus();
    const timer = setInterval(fetchStatus, 2500);
    return () => clearInterval(timer);
  }, []);

  async function postJson(path: string, body?: unknown) {
    const res = await fetch(`${API_BASE}${path}`, {
      method: 'POST',
      headers: body ? { 'Content-Type': 'application/json' } : undefined,
      body: body ? JSON.stringify(body) : undefined,
    });
    const payload = await res.json().catch(() => ({}));
    if (!res.ok) {
      throw new Error(payload.error || `Request failed (${res.status})`);
    }
    return payload;
  }

  async function handleKillSwitch() {
    if (!data) return;
    try {
      await postJson(data.kill_switch_active ? '/api/kill-switch/off' : '/api/kill-switch/on');
      await fetchStatus();
      setNotice({
        kind: 'ok',
        text: data.kill_switch_active ? 'Kill switch disarmed.' : 'Kill switch ARMED — execution halted.',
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

      await postJson('/api/strategies', {
        id: stratId.trim(),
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
      setNotice({ kind: 'ok', text: `Created and activated strategy "${stratId.trim()}".` });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    }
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
      setNotice({ kind: 'ok', text: 'Portfolio added and activated.' });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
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
      setNotice({ kind: 'ok', text: 'Risk policy updated.' });
      await fetchStatus();
    } catch (err) {
      setNotice({ kind: 'error', text: (err as Error).message });
    }
  }

  if (!data) {
    return (
      <div className="app">
        <div className="card">
          <h2>Connecting to Meridian API...</h2>
          <p className="muted">
            Ensure <code>meridian-cli</code> is running with <code>--serve --bind 127.0.0.1:8090</code>.
          </p>
        </div>
      </div>
    );
  }

  return (
    <div className="app">
      <header className="topbar">
        <div className="brand">
          <h1>Meridian Control Plane</h1>
          <p>
            Mode: <strong>{data.execution_mode}</strong> · Active Portfolio:{' '}
            <strong>{data.active_portfolio_id}</strong> · Ledger Sync:{' '}
            {data.sources[0]?.detail || 'fixture'}
          </p>
        </div>
        <div className="topbar-actions">
          <select
            value={data.active_portfolio_id}
            onChange={(e) => handleSelectPortfolio(e.target.value)}
            aria-label="Active Portfolio"
          >
            {data.portfolios.map((p) => (
              <option key={p.id} value={p.id}>
                {p.label} ({p.id})
              </option>
            ))}
          </select>
          <button
            className={`btn ${data.kill_switch_active ? 'btn-safe' : 'btn-danger'}`}
            onClick={handleKillSwitch}
          >
            {data.kill_switch_active ? 'Disarm Kill Switch' : 'Arm Kill Switch'}
          </button>
        </div>
      </header>

      {notice && (
        <div className={`alert ${notice.kind === 'error' ? 'alert-error' : 'alert-ok'}`}>
          {notice.text}
        </div>
      )}

      <div className="kpis">
        <div className="kpi">
          <div className="kpi-label">Active Strategies</div>
          <div className="kpi-value">
            {data.strategies.filter((s) => s.enabled).length} / {data.strategies.length}
          </div>
        </div>
        <div className="kpi">
          <div className="kpi-label">Total Reserved</div>
          <div className="kpi-value">
            {data.portfolio_risk.total_reserved.toLocaleString()}
          </div>
        </div>
        <div className="kpi">
          <div className="kpi-label">Realized Daily PnL</div>
          <div className="kpi-value">{data.portfolio_risk.realized_daily_pnl.toLocaleString()}</div>
        </div>
        <div className="kpi">
          <div className="kpi-label">Paper PnL Total</div>
          <div className="kpi-value">{data.paper_pnl_total.toLocaleString()}</div>
        </div>
        <div className="kpi">
          <div className="kpi-label">Executions</div>
          <div className="kpi-value">{data.recent_executions.length}</div>
        </div>
      </div>

      <nav className="tabs">
        <button className={`tab ${tab === 'overview' ? 'active' : ''}`} onClick={() => setTab('overview')}>
          Overview &amp; Live Activity
        </button>
        <button className={`tab ${tab === 'strategies' ? 'active' : ''}`} onClick={() => setTab('strategies')}>
          Strategies &amp; Builder
        </button>
        <button className={`tab ${tab === 'portfolios' ? 'active' : ''}`} onClick={() => setTab('portfolios')}>
          Portfolios &amp; Stellar Wallets
        </button>
        <button className={`tab ${tab === 'advisory' ? 'active' : ''}`} onClick={() => setTab('advisory')}>
          Advisory AI &amp; Risk Policy
        </button>
      </nav>

      {tab === 'overview' && (
        <>
          <div className="grid">
            <div className="card">
              <h2>Active Portfolio Balances</h2>
              <table>
                <thead>
                  <tr>
                    <th>Asset</th>
                    <th>Available</th>
                    <th>Reserved</th>
                    <th>Total</th>
                  </tr>
                </thead>
                <tbody>
                  {data.balances.map((b) => (
                    <tr key={b.asset}>
                      <td>{b.asset}</td>
                      <td>{b.available.toLocaleString()}</td>
                      <td>{b.reserved.toLocaleString()}</td>
                      <td>{b.total.toLocaleString()}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>

            <div className="card">
              <h2>Per-Strategy Profit Breakdown</h2>
              <table>
                <thead>
                  <tr>
                    <th>Strategy</th>
                    <th>Paper PnL</th>
                    <th>Realized PnL</th>
                    <th>Executions</th>
                  </tr>
                </thead>
                <tbody>
                  {data.strategy_pnl.map((p) => (
                    <tr key={p.strategy_id}>
                      <td>{p.strategy_id}</td>
                      <td>{p.paper_pnl}</td>
                      <td>{p.realized_pnl}</td>
                      <td>{p.executions_count}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>

          <div className="grid">
            <div className="card">
              <h2>Active Capital Reservations</h2>
              <table>
                <thead>
                  <tr>
                    <th>ID</th>
                    <th>Strategy</th>
                    <th>Asset</th>
                    <th>Amount</th>
                    <th>Expires</th>
                  </tr>
                </thead>
                <tbody>
                  {data.active_reservations.length === 0 ? (
                    <tr>
                      <td colSpan={5} className="muted">
                        No active capital reservations
                      </td>
                    </tr>
                  ) : (
                    data.active_reservations.map((r) => (
                      <tr key={r.reservation_id}>
                        <td>{r.reservation_id}</td>
                        <td>{r.strategy_id}</td>
                        <td>{r.asset}</td>
                        <td>{r.amount}</td>
                        <td>{r.expires_at_unix}</td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>

            <div className="card">
              <h2>Execution History</h2>
              <table>
                <thead>
                  <tr>
                    <th>Candidate</th>
                    <th>Status</th>
                    <th>PnL Kind</th>
                    <th>Net Profit</th>
                    <th>Tx</th>
                  </tr>
                </thead>
                <tbody>
                  {data.recent_executions.length === 0 ? (
                    <tr>
                      <td colSpan={5} className="muted">
                        No executions recorded yet
                      </td>
                    </tr>
                  ) : (
                    [...data.recent_executions].reverse().map((e) => (
                      <tr key={e.idempotency_key}>
                        <td>{e.candidate_id}</td>
                        <td>{e.status}</td>
                        <td>{e.pnl_kind}</td>
                        <td>{e.net_profit}</td>
                        <td>
                          {e.tx_hash ? (
                            <a
                              href={`https://stellar.expert/explorer/testnet/tx/${e.tx_hash}`}
                              target="_blank"
                              rel="noopener noreferrer"
                            >
                              {e.tx_hash.slice(0, 12)}
                            </a>
                          ) : (
                            <span className="muted">sim-only</span>
                          )}
                        </td>
                      </tr>
                    ))
                  )}
                </tbody>
              </table>
            </div>
          </div>

          <div className="card">
            <h2>Recent Pipeline Evaluations</h2>
            <table>
              <thead>
                <tr>
                  <th>Ledger Seq</th>
                  <th>Source</th>
                  <th>Strategies</th>
                  <th>Approved</th>
                  <th>Rejected</th>
                </tr>
              </thead>
              <tbody>
                {[...data.recent_reports].reverse().slice(0, 12).map((r) => (
                  <tr key={`${r.source_id}-${r.sequence}`}>
                    <td>{r.sequence}</td>
                    <td>{r.source_id}</td>
                    <td>{r.strategies_evaluated.length}</td>
                    <td>{r.approved.length}</td>
                    <td>{r.rejected.length}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </>
      )}

      {tab === 'strategies' && (
        <div className="grid">
          <div className="card">
            <h2>Registered Strategies</h2>
            <table>
              <thead>
                <tr>
                  <th>ID</th>
                  <th>Name</th>
                  <th>Kind</th>
                  <th>State</th>
                  <th>Action</th>
                </tr>
              </thead>
              <tbody>
                {data.strategies.map((s) => (
                  <tr key={s.id}>
                    <td>{s.id}</td>
                    <td>{s.name}</td>
                    <td>{s.kind}</td>
                    <td>
                      <span className={`badge ${s.enabled ? 'badge-ok' : 'badge-muted'}`}>
                        {s.enabled ? 'enabled' : 'disabled'}
                      </span>
                    </td>
                    <td>
                      <button
                        className="btn btn-sm"
                        onClick={() => handleToggleStrategy(s.id, s.enabled)}
                      >
                        {s.enabled ? 'Disable' : 'Enable'}
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          <div className="card">
            <h2>Create Custom Strategy (Live)</h2>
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
                    <option value="spot_spread">Spot Spread</option>
                    <option value="price_threshold">Price Threshold</option>
                    <option value="pool_liquidity">Pool Liquidity</option>
                  </select>
                </label>
                <label>
                  Allowed Venues (comma-sep)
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
                  Trade Amount / Notional
                  <input type="number" value={tradeAmount} onChange={(e) => setTradeAmount(e.target.value)} required />
                </label>

                {ruleType === 'spot_spread' && (
                  <label>
                    Min Spread (bps)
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
              <div style={{ marginTop: 14 }}>
                <button className="btn btn-primary" type="submit">
                  Register &amp; Activate Strategy
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {tab === 'portfolios' && (
        <div className="grid">
          <div className="card">
            <h2>Portfolios</h2>
            <table>
              <thead>
                <tr>
                  <th>ID</th>
                  <th>Label</th>
                  <th>Stellar Account</th>
                  <th>Reserved</th>
                  <th>Daily PnL</th>
                  <th>Action</th>
                </tr>
              </thead>
              <tbody>
                {data.portfolios.map((p) => (
                  <tr key={p.id}>
                    <td>{p.id}</td>
                    <td>{p.label}</td>
                    <td>{p.account_id ? `${p.account_id.slice(0, 8)}...` : 'local-sim'}</td>
                    <td>{p.total_reserved}</td>
                    <td>{p.realized_daily_pnl}</td>
                    <td>
                      {p.active ? (
                        <span className="badge badge-ok">active</span>
                      ) : (
                        <button className="btn btn-sm" onClick={() => handleSelectPortfolio(p.id)}>
                          Switch
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>

          <div className="card">
            <h2>Add / Sync Stellar Testnet Portfolio</h2>
            <form onSubmit={handleCreatePortfolio}>
              <div className="form-grid">
                <label>
                  Portfolio ID
                  <input value={portId} onChange={(e) => setPortId(e.target.value)} placeholder="testnet-desk" required />
                </label>
                <label>
                  Label
                  <input value={portLabel} onChange={(e) => setPortLabel(e.target.value)} placeholder="Testnet Desk" required />
                </label>
                <label>
                  Stellar Public Key (optional, syncs Horizon)
                  <input value={portAccount} onChange={(e) => setPortAccount(e.target.value)} placeholder="G..." />
                </label>
                <label>
                  Initial XLM (if no G... key)
                  <input type="number" value={initXlm} onChange={(e) => setInitXlm(e.target.value)} />
                </label>
                <label>
                  Initial USDC (if no G... key)
                  <input type="number" value={initUsdc} onChange={(e) => setInitUsdc(e.target.value)} />
                </label>
              </div>
              <div style={{ marginTop: 14 }}>
                <button className="btn btn-primary" type="submit">
                  Create / Sync Portfolio
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {tab === 'advisory' && (
        <div className="grid">
          <div className="card">
            <h2>Advisory AI Signals (Read-Only)</h2>
            <table>
              <thead>
                <tr>
                  <th>Candidate</th>
                  <th>Score</th>
                  <th>Anomaly</th>
                  <th>Rationale</th>
                </tr>
              </thead>
              <tbody>
                {data.recent_advisory.length === 0 ? (
                  <tr>
                    <td colSpan={4} className="muted">
                      No advisory signals yet
                    </td>
                  </tr>
                ) : (
                  [...data.recent_advisory].reverse().map((a, idx) => (
                    <tr key={`${a.candidate_id}-${idx}`}>
                      <td>{a.candidate_id}</td>
                      <td>{a.advisory_score.toFixed(2)}</td>
                      <td>
                        <span className={`badge ${a.anomaly_detected ? 'badge-danger' : 'badge-ok'}`}>
                          {a.anomaly_detected ? 'ANOMALY' : 'normal'}
                        </span>
                      </td>
                      <td>{a.rationale}</td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>

          <div className="card">
            <h2>Shared Risk Policy Controls</h2>
            <form onSubmit={handleUpdateRiskPolicy}>
              <div className="form-grid">
                <label>
                  Max Trade Notional
                  <input type="number" value={maxTrade} onChange={(e) => setMaxTrade(e.target.value)} required />
                </label>
                <label>
                  Min Expected Net Profit
                  <input type="number" value={minProfit} onChange={(e) => setMinProfit(e.target.value)} required />
                </label>
                <label>
                  Max Data Age (secs)
                  <input type="number" value={maxAge} onChange={(e) => setMaxAge(e.target.value)} required />
                </label>
                <label>
                  Max Daily Loss
                  <input type="number" value={maxDailyLoss} onChange={(e) => setMaxDailyLoss(e.target.value)} required />
                </label>
              </div>
              <div style={{ marginTop: 14 }}>
                <button className="btn btn-primary" type="submit">
                  Update Risk Policy
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
}
