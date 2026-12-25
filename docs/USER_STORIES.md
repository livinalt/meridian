# Meridian — User Stories & Product Journey

## Positioning

**Find better DeFi opportunities. Understand the risk. Execute with confidence.**

Meridian is an intelligent DeFi trading assistant that scans Stellar markets, identifies
potential trading opportunities, calculates costs and risks, and lets users simulate or
execute approved trades with transparent risk controls.

> Returns are uncertain and never guaranteed. Meridian enforces explicit loss limits,
> simulation checks, and an emergency stop at all times.

---

## Primary User Story

> **As a Stellar DeFi user**, I want Meridian to monitor supported markets and identify
> potentially profitable trading opportunities, **so that** I can make informed trading
> decisions without manually checking multiple platforms.

---

## End-to-End User Journey

1. **Connect my wallet**
   I connect my Stellar wallet (`G...`) and see my available assets and balances in plain
   units (`XLM`, `USDC`).
2. **Choose how I want Meridian to work**
   I select a simple trading preference — **Conservative**, **Balanced**, or **Aggressive**
   — and Meridian explains the associated risk limits.
3. **Let Meridian scan the market**
   Meridian monitors supported Stellar markets and searches for opportunities.
4. **Review an opportunity**
   I see the opportunity, potential net profit, estimated fees, liquidity, risk checks, and
   an inline AI risk/anomaly check explaining *why* it passed or was flagged.
5. **Simulate the trade**
   Meridian dry-runs the proposed transaction against Stellar network state before anything
   is authorized.
6. **Execute or keep monitoring**
   I can authorize execution on Testnet or let Meridian continue monitoring. I can also
   stop all trading immediately with the **Emergency Stop** button.
7. **Track my results**
   I see completed trades, verifiable Stellar Expert transaction links, actual profit or
   loss, and portfolio performance.

---

## Five-Section Interface Architecture

| Section | What users do |
|---|---|
| **Overview** | See portfolio value, today's realized PnL, market opportunities at a glance, and trading status. |
| **Opportunities** | Discover, inspect plain-English cost/risk breakdowns, read inline AI insights, and simulate trades. |
| **Strategies** | Pick a trading preference preset (`Conservative`, `Balanced`, `Aggressive`), enable/disable strategies, or create custom rules in Advanced mode. |
| **Portfolio** | Connect or switch Stellar wallets, view human-readable balances, and inspect trade history with Explorer links. |
| **Risk & Safety** | Set daily loss and max-trade limits, monitor exposure/drawdown budgets, and trigger the Emergency Stop. |
