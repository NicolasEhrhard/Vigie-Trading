import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

// ---- The broker on screen (PLAN-11 D1) ----

/** The connection whose accounts the pages show; the core is told it with every question. */
let broker = "tr";
export const brokerNow = () => broker;
/** Set by the start of the screen alone, which then asks the pages for their figures again. */
export function setBroker(connection: string): void {
  broker = connection;
}

/** The key of a setting that each broker keeps for itself; Trade Republic has the one it had. */
export const perBroker = (key: string) => (broker === "tr" ? key : `${key}:${broker}`);

/** What changes something, or costs something: asked once, for the broker of that moment. */
const askFor = <T>(command: string, args: Record<string, unknown> = {}) =>
  invoke<T>(command, { ...args, connection: broker });

/**
 * What is only read. An answer that comes after a change of broker is dropped and the question
 * asked again: the figures of one broker never show in the space of another.
 */
async function readOf<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  for (;;) {
    const connection = broker;
    try {
      const answer = await invoke<T>(command, { ...args, connection });
      if (connection === broker) return answer;
    } catch (error) {
      if (connection === broker) throw error;
    }
  }
}

export type ConnectionState =
  | "loggedOut"
  | "waitingConfirmation"
  | "needsAuthenticatorCode"
  | "connected"
  | "reconnecting";

export interface AuthStatus {
  state: ConnectionState;
  secondsLeft?: number;
}

export type AccountKind = "PEA" | "CTO" | "CRYPTO";
export type Scope = "ALL" | AccountKind;
export type Unit = "1m" | "5m" | "15m" | "1h" | "1d" | "1w" | "1mo";
/** Units whose candles are days or longer: they are told apart by their day, not their time. */
export const isDaily = (unit: Unit) => unit === "1d" || unit === "1w" || unit === "1mo";
export type Side = "BUY" | "SELL";

export interface WatchItem {
  isin: string;
  name: string;
  /** An account, what is watched, or the kind of a support of life insurance. */
  group: AccountKind | "WATCH" | InsuranceSupport["kind"];
  exchangeLabel?: string;
  price?: number;
  dayChangePct?: number;
  /** `YYYY-MM-DD` of the move, when it is not today's. */
  session?: string;
}

/** What a connection can do: the screens read this, never the name of the broker. */
export interface Capabilities {
  access: "OFFICIAL_API" | "UNOFFICIAL" | "FILE_IMPORT" | "MANUAL";
  families: ("CASH" | "LEVERAGED" | "INSURANCE" | "BANK")[];
  livePrices: boolean;
  taxDocument: boolean;
  watchlist: boolean;
}

export type ConnectionStatus =
  | "NOT_SET_UP"
  | "UP_TO_DATE"
  | "CONNECTING"
  | "ACTION_NEEDED"
  | "FAILING"
  | "DISCONNECTED";

export interface ConnectionCard {
  id: string;
  /** Code of the catalogue. */
  broker: string;
  brokerName: string;
  country: string;
  label: string;
  environment: "LIVE" | "DEMO";
  colour: string;
  capabilities: Capabilities;
  lastSyncAt?: number;
  dataAsOf?: number;
  status: ConnectionStatus;
  /** What the connection waits for, when `status` is `ACTION_NEEDED`. */
  action?: "CODE" | "CONFIRMATION";
  /** What went wrong lately, and what to try first. Absent once everything was read again. */
  failure?: { at: number; reason: string; remedy: "SYNC" | "RECONNECT" | "WAIT" };
  /** When everything was last read without a failure. */
  wholeAt?: number;
  /** « PEA », « CTO », « Crypto ». */
  accounts: string[];
  /** Absent in discreet mode. */
  value?: number;
  valueIsClose: boolean;
  /** A leveraged connection: the gains in progress, a part of its value. Absent in discreet mode. */
  runningGain?: number;
}

export interface ConnectionsView {
  connections: ConnectionCard[];
  /** A source of prices in real time answers. */
  marketLive: boolean;
  toReview: number;
  /** A service that is not a connection failed in the last ten minutes. */
  serviceFailing: boolean;
  /** Which ones, the latest first; absent when none. */
  services?: { name: string; affects: string; at: number }[];
}

export interface CatalogueEntry {
  code: string;
  name: string;
  country: string;
  colour: string;
  capabilities: Capabilities;
  /** False when a connection of this broker is already set up. */
  available: boolean;
}

export interface SearchHit {
  isin: string;
  name: string;
  exchangeLabel?: string;
  peaEligible?: boolean;
  heldIn?: AccountKind;
  price?: number;
  dayChangePct?: number;
}

export interface ChartSource {
  source: string;
  symbol: string;
}

export interface Instrument {
  isin: string;
  name: string;
  kind: "STOCK" | "ETF" | "CRYPTO" | "OTHER";
  peaEligible?: boolean;
  heldIn?: AccountKind;
  watched: boolean;
  price?: number;
  dayChangePct?: number;
  /** `YYYY-MM-DD` of the move, when it is not today's. */
  session?: string;
  sources: (ChartSource & { label: string; rank: number })[];
  chosen?: ChartSource;
  /** Its sheet was read at least once. */
  sheetRead: boolean;
  /** Set for a market of a leveraged broker: no ISIN, no sheet, no other source of prices.
   * `detail` says the position, `gain` what it gains, already written. */
  market?: { detail: string; gain?: string; tone?: string };
  /** Set for a support of a life insurance. `own`: no exchange gives its candles, the chart is a
   * line. `amount`: its price is an amount of the user. `prices`: where its value comes from. */
  insured?: { detail: string; gain?: string; tone?: string; own: boolean; amount: boolean; prices: string };
}

export interface IndicatorSpec {
  id: string;
  /** The `kind` of an indicator of the catalogue. */
  kind: string;
  /** The first setting of the indicator. */
  period?: number;
  /** The other settings, in the order of the fields of the indicator. */
  params?: number[];
}

/** One indicator of the catalogue of the core. */
export interface IndicatorDefinition {
  kind: string;
  /** Name offered in the list. */
  name: string;
  /** Name on the pill, before the settings. */
  short: string;
  /** Other words the search finds it with. */
  search: string;
  /** A step of 1 asks for a whole number. */
  fields: { label: string; min: number; max: number; step: number; default: number }[];
  /** `fallback` is the theme variable used while the user has not chosen a colour. */
  colours: { label: string; fallback: string }[];
  series: {
    name: string;
    /** Index of its colour in `colours`. */
    slot: number;
    style: "line" | "histogram" | "points" | "broken" | "steps";
    /** In the tooltip: empty for the name of the indicator, null to leave the line out. */
    legend: string | null;
  }[];
  /** Drawn in its own pane under the prices. */
  pane: boolean;
  levels: number[];
  decimals: 0 | 2 | 4;
}

export interface Candle {
  t: number;
  o: number;
  h: number;
  l: number;
  c: number;
  v: number;
}

export interface IndicatorSeries {
  id: string;
  lines: { name: string; values: (number | null)[] }[];
}

export interface Trade {
  t: number;
  side: Side;
  qty: number;
  amount: number;
}

export interface ChartData {
  candles: Candle[];
  indicators: IndicatorSeries[];
  trades: Trade[];
  pru?: number;
  /** The cost was converted from euros to the currency of the chart. */
  pruConverted?: boolean;
  /** Currency of the prices, when known. */
  currency?: string;
  /** There are no candles because they could not be read, not because there are none. */
  loadFailed: boolean;
  /** What keeps the candles from being complete. */
  note?: string;
  /** Levels drawn across the chart: those of a leveraged position. */
  levels?: { price: number; title: string; colour: string }[];
}

/** The series the main chart is compared with. */
export interface CompareData {
  source: string;
  symbol: string;
  currency?: string;
  candles: Candle[];
}

export interface Gain {
  gain: number;
  pct?: number;
}

export interface PortfolioSummary {
  total: number;
  totalIsClose: boolean;
  /** Lines held without a price, counted at what was last paid; absent when there is none. */
  unpriced?: number;
  today: Gain;
  /**
   * The gain of the day by line, the best first; they add up to `today`. `dayChangePct` is
   * the move of the price itself, a figure of the market.
   */
  todayLines: (Gain & { isin: string; name: string; account: string; dayChangePct?: number })[];
  periods: (Gain & { label: string })[];
  curve: { day: string; value: number }[];
  /** `unpriced`: no price is known, `value` is what was last paid. */
  positions: {
    isin: string;
    name: string;
    qty: number;
    /** How much is held, already written, when it is not a number of shares. */
    held?: string;
    value: number;
    unpriced?: boolean;
    gainPct?: number;
  }[];
}

export interface PositionDetail {
  account?: AccountKind;
  qty: number;
  pru: number;
  value: number;
  unpriced?: boolean;
  gain: number;
  gainPct?: number;
  gainToday: number;
  dividends: number;
  trades: { ts: number; side: Side; qty: number; amount: number }[];
}

export interface BilanPoint {
  day: string;
  value: number;
  invested: number;
}

export interface Group {
  label: string;
  value: number;
  pct: number;
}

export interface BilanPosition {
  isin: string;
  name: string;
  account: AccountKind;
  qty: number;
  pru: number;
  price?: number;
  value: number;
  unpriced?: boolean;
  weightPct: number;
  latent: number;
  latentPct?: number;
  dividends: number;
  yearGain: number;
  soldOn?: string;
}

export interface ExpectedDividends {
  total: number;
  /** Twelve months, the current one first; `month` is 1 to 12. */
  months: { month: number; amount: number }[];
}

export interface Exposure {
  name: string;
  direct: number;
  viaFunds: number;
  total: number;
  /** Weight in the portfolio, in %. */
  pct: number;
  /** Lines of the portfolio holding the company, when there are at least two. */
  lines?: number;
}

/** The portfolio seen through its funds. */
export interface Inside {
  companies: Exposure[];
}

export interface RiskStats {
  /** In percent, over a year. */
  volatility?: number;
  /** Absent `recovered`: the summit has not been reached again. */
  drawdown?: { pct: number; peak: string; trough: string; recovered?: string };
  beta?: number;
  correlation?: number;
  worst?: { day: string; pct: number };
  best?: { day: string; pct: number };
}

export interface LineRisk {
  isin: string;
  name: string;
  weightPct: number;
  volatility?: number;
  beta?: number;
  contributionPct?: number;
}

export interface Risk {
  year: RiskStats;
  all: RiskStats;
  lines: LineRisk[];
  correlations: { names: string[]; values: (number | null)[][] };
}

export type CalendarKind = "EARNINGS" | "DIVIDEND_EX" | "DIVIDEND_PAY" | "AGM";

export interface AgendaLine {
  day: string;
  isin: string;
  name: string;
  kind: CalendarKind;
  /** Per share, for a dividend. */
  amount?: number;
  currency?: string;
}

export interface WhyMoving {
  newsEnabled: boolean;
  news: { ts: number; source?: string; title: string; url: string }[];
  /** `offset`: -1 the day before, 0 today, 1 the day after. */
  events: { kind: CalendarKind; offset: number }[];
  /** The day of the stock next to the one of its index, in the same currency. */
  market?: { label: string; day: string; stockPct: number; marketPct: number };
  /** A publication of the last days or of tomorrow. */
  result?: {
    periodEnd: string;
    label: string;
    day: string;
    published: boolean;
    epsSurprisePct?: number;
    revenueSurprisePct?: number;
  };
}

/** The costs of a calendar year, or since the first operation. */
export interface CostColumn {
  orders: number;
  fundFees: number;
  /** Funds held in the period whose yearly fees are not known. */
  unknownFunds: number;
  withheld: number;
  estimatedTax?: number;
  total: number;
}

export interface Costs {
  year: CostColumn;
  all: CostColumn;
  sharePct?: number;
  yearlyFundFees?: number;
}

export interface Bilan {
  expectedDividends: ExpectedDividends;
  total: number;
  totalIsClose: boolean;
  unpriced?: number;
  today: Gain;
  periods: (Gain & { label: string })[];
  irr?: number;
  irrNote?: string;
  curve: BilanPoint[];
  years: number[];
  days: { day: string; gain: number; pct?: number }[];
  months: { month: number; gain: number; pct?: number }[];
  allocation: { account: Group[]; kind: Group[]; sector: Group[]; country: Group[] };
  /** Absent when no fund is held. */
  inside?: Inside;
  /** Funds whose countries are those of another fund of the same index. */
  countriesEstimated: string[];
  /** Absent below sixty days of history. */
  risk?: Risk;
  costs: Costs;
  positions: BilanPosition[];
}

export type BenchmarkKey = "MSCI_WORLD" | "SP500" | "CAC40";

export interface BenchmarkCurve {
  label: string;
  points: { day: string; value: number }[];
}

export interface Figure {
  label: string;
  value: string;
}

export interface Analysts {
  buy: number;
  hold: number;
  sell: number;
  targetAvg?: number;
  targetHigh?: number;
  targetLow?: number;
}

export interface SheetPosition {
  account: AccountKind;
  qty: number;
  pru: number;
  value: number;
  unpriced?: boolean;
  latent: number;
  latentPct?: number;
  weightPct: number;
  realized: number;
  dividends: number;
  firstBuy?: string;
}

export interface HistoryLine {
  ts: number;
  kind: "BUY" | "SELL" | "DIVIDEND";
  account: AccountKind;
  qty?: number;
  price?: number;
  amount: number;
  fee: number;
  pruAfter?: number;
}

export interface Sheet {
  tags: { type: string; name: string }[];
  description?: string;
  keyFigures: Figure[];
  analysts?: Analysts;
  events: { day: string; label: string }[];
  fund?: Figure[];
  high52?: number;
  low52?: number;
  updatedAt?: number;
  position?: SheetPosition;
  history: HistoryLine[];
}

export interface Bar {
  t: number;
  o: number;
  h: number;
  l: number;
  c: number;
}

export type Line = (number | null)[];

export interface Performance {
  label: string;
  startDay?: string;
  startClose?: number;
  pct?: number;
  perYearPct?: number;
  closes: { t: string; c: number }[];
}

export interface Timeframe {
  unit: string;
  vsEma20?: boolean;
  vsSma50?: boolean;
  vsSma200?: boolean;
  macdRising?: boolean;
  rsi?: number;
  stochK?: number;
  score: number;
  reading: string;
  tone: "pos" | "warn" | "neg";
}

export interface Season {
  title: string;
  meanPct: number;
  up: number;
  total: number;
  troughPct: number;
  last10Pct: number;
  last10Up: number;
  last10Total: number;
  path: { k: number; mean: number; p25: number; p75: number }[];
  months: { month: number; pct?: number }[];
  years: { year: number; pct: number }[];
}

export interface Technical {
  sourceLabel?: string;
  currency?: string;
  lastDay?: string;
  mm200Pct?: number;
  atr?: number;
  daily: Bar[];
  sma50: Line;
  sma200: Line;
  macd?: { macd: Line; signal: Line; histogram: Line };
  rsi: Line;
  stoch?: { k: Line; d: Line };
  performances: Performance[];
  timeframes: Timeframe[];
  season?: Season;
}

export interface NewsItem {
  ts: number;
  source?: string;
  title: string;
  url?: string;
}

export interface PositionNews extends NewsItem {
  isin: string;
  name: string;
  dayChangePct?: number;
}

export interface MarketNews extends NewsItem {
  theme: string;
}

export interface NewsFeed {
  /** False until the user turns the headlines on: nothing is then asked to Google. */
  enabled: boolean;
  refreshing: boolean;
  updatedAt?: number;
  positions: PositionNews[];
  market: MarketNews[];
  followed: number;
  leftOut: number;
}

export interface CtoSale {
  day: string;
  name: string;
  isin: string;
  qty: number;
  proceeds: number;
  pmp: number;
  cost: number;
  gain: number;
}

export interface CryptoSale {
  day: string;
  name: string;
  isin: string;
  proceeds: number;
  portfolioValue: number;
  acquisitionBefore: number;
  part: number;
  gain: number;
}

export interface IncomeLine {
  label: string;
  gross: number;
  withheld: number;
  net: number;
}

export interface Loss {
  year: number;
  amount: number;
  used: number;
  left: number;
  usableUntil: number;
}

export interface TaxSummary {
  ctoNet: number;
  ctoSales: number;
  cryptoNet: number;
  cryptoGain: number;
  cryptoProceeds: number;
  cryptoSales: number;
  cryptoExempt: boolean;
  dividendsGross: number;
  interestGross: number;
  withheld: number;
  carryUsed: number;
  base: number;
  taxLeft: number;
}

export interface TaxPea {
  opened: string | null;
  fiveYears: string | null;
  beforeFiveYears: boolean;
  deposits: number;
  ceilingLeft: number;
  value: number;
  gain: number;
  withdrawalTax: number;
  planWouldClose: boolean;
  priorDeposits: number;
  openDateSetting: string | null;
}

export interface WhatIfLine {
  name: string;
  isin: string;
  qty: number;
  value: number;
  pmp: number;
  latent: number;
  tax: number;
}

export type SimKind = "CTO" | "CRYPTO" | "PEA";

export type SimRequest =
  | { kind: "CTO" | "CRYPTO"; isin: string; qty: number; price: number }
  | { kind: "PEA"; amount: number };

/** A line that can be sold; `price` is zero when none is known. */
export interface SimLine {
  isin: string;
  name: string;
  qty: number;
  price: number;
}

export interface CtoSimulation {
  kind: "CTO";
  proceeds: number;
  pmp: number;
  cost: number;
  gain: number;
  realized: number;
  againstYear: number;
  /** Below zero when the sale gives carried losses back. */
  againstCarry: number;
  extraTax: number;
  left: TaxYear["carry"];
}

export interface CryptoSimulation {
  kind: "CRYPTO";
  proceeds: number;
  portfolioValue: number;
  acquisition: number;
  part: number;
  gain: number;
  yearProceeds: number;
  totalProceeds: number;
  exempt: boolean;
  crosses: boolean;
  extraTax: number;
}

export interface PeaSimulation {
  kind: "PEA";
  amount: number;
  gainPart: number;
  rate: number;
  tax: number;
  closesPlan: boolean;
}

export interface Simulator {
  year: number;
  rates: TaxYear["rates"];
  cto: SimLine[];
  crypto: SimLine[];
  peaValue: number;
  result?: CtoSimulation | CryptoSimulation | PeaSimulation;
}

export interface TaxYear {
  years: number[];
  summary: TaxSummary;
  ctoSales: CtoSale[];
  cryptoSales: CryptoSale[];
  income: IncomeLine[];
  carry: Loss[];
  pea: TaxPea;
  whatIf: { lines: WhatIfLine[]; latent: number; tax: number };
  rates: { ir: number; ps: number };
}

/** The income of the year under the flat rate and under the progressive scale. */
export interface TaxComparison {
  tmi: number;
  pfu: number;
  scale: number;
  gap: number;
}

/** One box of the 2042 or of the 2042-C; `amount` is null when it is to be read on the IFU. */
export interface BoxLine {
  case: string;
  form: string;
  label: string;
  content: string;
  amount: number | null;
}

/** What a finished year puts in the tax return. */
export interface Declaration {
  year: number;
  intro: string;
  otherYear: string | null;
  boxes: BoxLine[];
  withheld: number | null;
  form2086: {
    sales: { day: string; name: string }[];
    dateLabel: string;
    lines: { number: string; label: string; values: number[] }[];
    totals: { number: string; label: string; amount: number }[];
    note: string | null;
  } | null;
  form2074: {
    lines: { number: string; label: string; year: number | null; amount: number }[];
    note: string;
  } | null;
  reminder: string;
}

/** What the screen receives: the estimate, the comparison and the deadlines. */
export interface TaxScreen extends TaxYear {
  comparison?: TaxComparison;
  currentYear: number;
  expiring: number;
  peaCountdown?: { years: number; months: number; days: number };
  /** Only for a finished year. */
  declaration?: Declaration;
}

export type AlertKind =
  | "PRICE_ABOVE"
  | "PRICE_BELOW"
  | "DAY_MOVE"
  | "VS_PRU"
  | "DRAWDOWN"
  | "RSI"
  | "MA_CROSS"
  | "HIGH_52W"
  | "LOW_52W"
  | "VOLUME"
  | "PORTFOLIO_DAY"
  | "EARNINGS_SOON";

export type AlertParams = Record<string, number | null>;

export interface Alert {
  id: number;
  /** Absent for the alert of the portfolio. */
  isin?: string;
  name?: string;
  kind: AlertKind;
  params: AlertParams;
  rearm: boolean;
  armed: boolean;
  createdAt: number;
  lastTriggeredAt?: number;
}

/** A line of the journal of the alerts that triggered. */
export interface AlertLine {
  ts: number;
  isin?: string;
  name?: string;
  message: string;
}

export interface PriceUpdate {
  isin: string;
  price: number;
  dayChangePct?: number;
  /** `YYYY-MM-DD` of the move, when it is not today's. */
  session?: string | null;
  /** A delayed price of the public market, for the brokers that give none. */
  market: boolean;
}

/** The way Claude is reached: the subscription through Claude Code, or an API key. */
export type AiAccess = "api" | "subscription";

/** What the core knows about Claude Code, installed on this computer. */
export interface AiCode {
  installed: boolean;
  /** Where the program is. */
  program?: string;
  signedIn: boolean;
  plan?: string;
  paidKey: boolean;
}

export interface AiStatus {
  access: AiAccess;
  /** A request can be sent. */
  ready: boolean;
  code: AiCode;
  hasKey: boolean;
  keyHint?: string;
  model: string;
  webSearch: boolean;
  consent: boolean;
  monthCostUsd: number;
  monthRequests: number;
}

export interface AiRunning {
  feature: "INSTRUMENT" | "BRIEF" | "ASSISTANT";
  isin?: string;
}

export interface AiSource {
  title: string;
  url: string;
}

export type AiTone = "positif" | "prudent" | "negatif";
export type AiEffect = "porteur" | "frein" | "neutre";
export type AiLevelType = "objectif" | "plafond" | "plancher" | "invalidation";

/** The analysis published by Claude, after the check of the core (§ 6.3 f). */
export interface Analysis {
  verdict: { texte: string; ton: AiTone };
  these: string;
  contexte: { theme: string; effet: AiEffect; texte: string }[];
  agenda: { quand: string; quoi: string }[];
  sources: { titre: string; url: string }[];
  niveaux: { prix: number; libelle: string; type: AiLevelType }[];
  scenarios: { condition: string; lecture: string }[];
  figure: {
    nom: string;
    lignes: { date1: string; prix1: number; date2: string; prix2: number }[];
    points: { date: string; prix: number }[];
  };
  fibo?: { date1: string; prix1: number; date2: string; prix2: number };
  lectures: {
    niveaux: string;
    cours: string;
    figure: string;
    fibo: string;
    macd: string;
    rsi: string;
    stochastique: string;
    unites: string;
    saisonnalite: string;
  };
}

export interface AnalysisView {
  id: number;
  kind: "INSTRUMENT" | "BRIEF";
  isin?: string;
  createdAt: number;
  model: string;
  text?: string;
  analysis?: Analysis;
  sources: AiSource[];
  truncated: boolean;
  tokens: number;
  webSearches: number;
  costUsd?: number;
}

export interface AnalysisItem {
  id: number;
  createdAt: number;
  model: string;
}

export interface AssistantReply {
  text: string;
  sources: AiSource[];
  model: string;
  tokens: number;
  costUsd?: number;
}

export interface AiRunningEvent {
  feature: "INSTRUMENT" | "BRIEF" | "ASSISTANT";
  isin?: string;
  running: boolean;
}

export type SyncDone = "portfolio" | "transactions" | "closes" | "watchlist";

/** A publication of results, past or announced (§ 5.3 of PLAN-4). */
export interface EarningsEvent {
  /** `YYYY-MM-DD`, Paris calendar. */
  day: string;
  upcoming: boolean;
  /** « T3 2026 ». */
  period?: string;
  periodEnd?: string;
  eps?: number;
  epsEstimate?: number;
  epsSurprisePct?: number;
  revenue?: number;
  revenueEstimate?: number;
  revenueSurprisePct?: number;
  /** Currency of the accounts of the company. */
  currency?: string;
  /** From the close of the day before to the close of the day after. */
  reactionPct?: number;
  /** Where the expected figures come from. */
  estimateOrigin?: Provenance;
}

export interface DividendEvent {
  day: string;
  upcoming: boolean;
  /** Per share. */
  amount?: number;
  currency?: string;
}

export interface ChartEvents {
  earnings: EarningsEvent[];
  dividends: DividendEvent[];
}

export interface LeveragePosition {
  dealId: string;
  name: string;
  epic: string;
  side: "BUY" | "SELL";
  size: number;
  openLevel: number;
  /** The price the position would be closed at. */
  price?: number;
  /** In the currency of the position. */
  gain?: number;
  currency: string;
  openedAt?: number;
  /** Where the broker closes the position by itself, when set. */
  stopLevel?: number;
  limitLevel?: number;
  /** The move of the day of the market, in percent. */
  dayChange?: number;
  /** The market is not traded at the moment. */
  closed?: boolean;
}

export interface LeverageAccount {
  id: string;
  label: string;
  kind: "CFD" | "SPREADBET";
  currency: string;
  asOf?: number;
  /** The funds plus the gains in progress: what the account is worth. */
  capital?: number;
  runningGain?: number;
  margin?: number;
  available?: number;
  /** What the positions are worth at the market; never added to the capital. */
  exposure?: number;
  leverage?: number;
  /** Whether the gain computed from the positions falls on the broker's. */
  gainsAgree?: boolean;
  positions: LeveragePosition[];
}

export interface LeverageView {
  accounts: LeverageAccount[];
}

/** The accounts of a leveraged connection, worked out from what was last read. */
export const leverageView = (connection: string) =>
  invoke<LeverageView>("leverage_view", { connection });

export type LimitKind = "MARGIN" | "ALL_STOPS" | "ONE_STOP" | "MOVEMENT";

/** Where the risk of an account comes from. Amounts are in its currency, the rest in percent. */
export interface MarginRisk {
  positions: {
    name: string;
    epic: string;
    side: "BUY" | "SELL";
    /** What it weighs in the bad days of the year; negative when it softens the others. */
    share?: number;
    margin?: number;
    stop?: number;
    stopLoss?: number;
    /** The distance of the stop, in ordinary sessions of its market. */
    stopDays?: number;
    /** Where the broker would start closing if this market moved alone. */
    breakLevel?: number;
    breakMove?: number;
  }[];
  withoutStop: number;
  marginAbout: boolean;
  sameBets: [string, string][];
  /** What would be enough to be over no limit; absent when none is. */
  back?: { reduce?: number; closeOne: string[]; closeAll: string[] };
  /** Absent when the history of a market is too short. */
  sessions?: number;
  worstDay?: number;
  /** The chance of reaching the threshold within a month. */
  chance?: number;
}

export interface MarginAccount {
  id: string;
  label: string;
  kind: "CFD" | "SPREADBET";
  currency: string;
  asOf?: number;
  capital?: number;
  margin?: number;
  available?: number;
  exposure?: number;
  leverage?: number;
  /** How many are open. */
  positions: number;
  /** The percent of the margin where the broker starts closing, when it declares one. */
  closeOut?: number;
  /** What can be lost before that. */
  cushion?: number;
  limits: { kind: LimitKind; limit?: number; value?: number; standing?: "UNSET" | "KEPT" | "OVER" | "UNSURE" }[];
  /** Why nothing is calculated. */
  blocked?: "OPTION" | "CURRENCY" | "PRICE" | "GAINS" | "STOP_PASSED" | "CAPITAL";
  /** Absent without a position, or when `blocked` says why. */
  risk?: MarginRisk;
  defence: { tier: number; loss?: number; text: string }[];
  /** The cushion of each day, in percent of the capital. */
  curve: { t: number; share: number }[];
}

/** The margin page of a leveraged connection, from what was last read. */
export const leverageMargin = (connection: string) =>
  invoke<{ accounts: MarginAccount[] }>("leverage_margin", { connection });

/** Sets a limit of an account, in percent; `null` removes it. */
export const leverageLimitSave = (account: string, kind: LimitKind, value: number | null) =>
  invoke<void>("leverage_limit_save", { account, kind, value });

export const leverageDefenceSave = (account: string, tier: number, text: string) =>
  invoke<void>("leverage_defence_save", { account, tier, text });

/** What the person tries: never kept, never sent. */
export interface Trial {
  /** The percent of its size each position keeps, by its code. */
  kept: Record<string, number>;
  /** One more position; only its biggest size is looked for while it is not `included`. */
  added?: { epic: string; side: "BUY" | "SELL"; size?: number; stop?: number; included: boolean };
}

export type LimitStanding = "UNSET" | "KEPT" | "OVER" | "UNSURE";

export interface Stand {
  positions: number;
  withoutStop: number;
  cushion?: number;
  margin: number;
  marginShare: number;
  available: number;
  allStops?: number;
  oneStop?: number;
  movement?: number;
  badDay?: number;
  chance?: number;
  standings: LimitStanding[];
}

export interface Workshop {
  positions: { dealId: string; name: string; side: "BUY" | "SELL"; size: number }[];
  /** The markets already read. */
  markets: { epic: string; name: string }[];
  now: Stand;
  trial: Stand;
  added?: {
    epic: string;
    name: string;
    price?: number;
    asOf?: number;
    minSize?: number;
    currency?: string;
    exposure?: number;
    margin?: number;
    shortHistory: boolean;
    problem?: "OPTION" | "PRICE" | "CURRENCY" | "RULES" | "STOP" | "SIZE" | "SMALL";
    biggest?: number;
    noBiggest?: "NO_LIMIT" | "OVER" | "NONE";
  };
}

export type CrisisFamily = "INDEX" | "SHARE" | "COMMODITY" | "CURRENCY" | "OTHER";

export interface Forecast {
  positions: number;
  capital: number;
  /** The capital where the broker starts closing, for the margin of today. */
  threshold?: number;
  /** Absent when the history of a market is too short, with `replay`. */
  month?: { closing?: number; empty: number; bands: [number, number, number, number, number][] };
  replay?: { days: number[]; edge: number; badDay: number; worstDay: number };
  crises: {
    code: "CRASH" | "OIL" | "CURRENCY" | "REBOUND";
    effect: number;
    capital: number;
    outcome: "HOLDS" | "EMPTY" | "CLOSING" | "RUINED";
    moves: { family: CrisisFamily; percent: number; start: number; real: boolean }[];
  }[];
  families: CrisisFamily[];
  markets: { epic: string; name: string }[];
}

/** The loss and the margin at evenly spaced moves, from none to `max` percent. */
export interface MoveCourse {
  max: number;
  capital: number;
  points: [number, number][];
  empty?: number;
  closing?: number;
}

export const leverageWorkshop = (connection: string, account: string, trial: Trial) =>
  invoke<Workshop>("leverage_workshop", { connection, account, trial });

export const leverageForecast = (connection: string, account: string, trial: Trial) =>
  invoke<Forecast>("leverage_forecast", { connection, account, trial });

export const leverageMoves = (
  connection: string,
  account: string,
  trial: Trial,
  way: { market: string | null; stops: boolean; raised: boolean },
) => invoke<MoveCourse>("leverage_moves", { connection, account, trial, ...way });

/** The percent of each position to keep to be within the limits; `null` when nothing is enough. */
export const leverageLighten = (connection: string, account: string, trial: Trial) =>
  invoke<Record<string, number> | null>("leverage_lighten", { connection, account, trial });

/** `null` gives the move back the one Vigie starts from. */
export const leverageCrisisSave = (crisis: string, family: CrisisFamily, value: number | null) =>
  invoke<void>("leverage_crisis_save", { crisis, family, value });

export const leverageSearch = (connection: string, text: string) =>
  invoke<{ epic: string; name: string; expiry?: string }[]>("leverage_search", { connection, text });

/** Reads a market at the broker before it is tried. */
export const leverageMarketRead = (connection: string, epic: string) =>
  invoke<void>("leverage_market_read", { connection, epic });

/** What a leveraged account gained since the start of the week and of the month; a period that
 * was not read from its start is absent. */
export interface LeveragePeriods {
  accountId: string;
  week?: Gain;
  month?: Gain;
}

export const leveragePeriods = (connection: string) =>
  invoke<LeveragePeriods[]>("leverage_periods", { connection });

/** The candles of a market of a leveraged broker, as it gives them. */
export const leverageChartData = (
  connection: string,
  epic: string,
  unit: Unit,
  indicators: IndicatorSpec[],
) => invoke<ChartData>("leverage_chart_data", { connection, epic, unit, indicators });

export interface ClosedPosition {
  id: string;
  name: string;
  side?: "BUY" | "SELL";
  size?: number;
  openLevel?: number;
  closeLevel?: number;
  openedAt?: number;
  closedAt: number;
  /** « 2026-12 », the month of the close. */
  month: string;
  gain: number;
}

/** The sums of a period: the closed positions, then what is told apart from them. */
export interface LeverageSums {
  gain: number;
  trades: number;
  wins: number;
  losses: number;
  /** The premiums of the barrier options: those received less those paid. */
  options: number;
  fees: number;
  dividends: number;
  deposits: number;
  /** Negative: what left IG. */
  withdrawals: number;
  /** Moved from the other accounts, less what was moved to them. */
  transfers: number;
}

export interface LeverageHistoryAccount {
  id: string;
  label: string;
  kind: string;
  currency: string;
  since?: number;
  asOf?: number;
  totals: LeverageSums;
  averageWin?: number;
  averageLoss?: number;
  /** The latest month first. */
  months: (LeverageSums & { month: string })[];
  markets: { name: string; gain: number; trades: number }[];
  /** The latest close first. */
  closed: ClosedPosition[];
  /** The premiums of each barrier option, the latest first. */
  options: { name: string; paid: number; received: number; ts: number }[];
  /** Every other line, the latest first. */
  movements: { ts: number; label: string; kind: "FEE" | "DIVIDEND" | "CASH" | "TRANSFER"; amount: number }[];
}

export const leverageHistory = (connection: string) =>
  invoke<{ accounts: LeverageHistoryAccount[] }>("leverage_history", { connection });

export interface LeverageCurve {
  /** `index`: the same money on the index, without leverage. */
  points: { day: string; value: number; invested: number; index?: number }[];
  label?: string;
  problem?: string;
}

export const leverageCurve = (connection: string, account: string, key: BenchmarkKey | "NONE") =>
  invoke<LeverageCurve>("leverage_curve", { connection, account, key });

/** The day of one connection, from its own accounts; no gain while nothing tells it. */
export interface BrokerDay {
  connection: string;
  gain?: number;
  pct?: number;
  /** Leveraged connections only. */
  curve: { t: number; gain: number }[];
}
export const brokersDay = () => invoke<BrokerDay[]>("brokers_day");

export const authStatus = () => invoke<AuthStatus>("auth_status");
export const authLogin = (phone: string, pin: string) =>
  invoke<void>("auth_login", { phone, pin });
export const authSubmitCode = (code: string) => invoke<void>("auth_submit_code", { code });
/** Disconnects the connection and erases its identifiers; what it read stays. */
export const connectionLogout = (id: string) => invoke<void>("connection_logout", { id });
/** Connects IG; the error is a sentence for the form. */
export const igLogin = (
  apiKey: string,
  identifier: string,
  password: string,
  environment: "demo" | "live",
  account: string,
) => invoke<void>("ig_login", { apiKey, identifier, password, environment, account });

/** An account of the bank, to follow or not. */
export interface BankChoice {
  id: string;
  /** As the bank names it. */
  name: string;
  kind: string;
  balance?: number;
  followed: boolean;
}
/** What a login at the bank asks for next. */
export type BankStep = { step: "phone"; secondsLeft: number } | { step: "choose"; accounts: BankChoice[] } | { step: "done" };
/** Why the bank was not reached: `INPUT` is said in the form, `STOP` on a page of its own. */
export interface BankStop {
  kind: "INPUT" | "STOP" | "CANCELLED";
  title: string;
  text: string;
  retry: boolean;
}
export interface BankKnown {
  /** « ••••5678 »; absent while no number is kept. */
  number?: string;
  connected: boolean;
  /** The accounts followed. */
  accounts: string[];
}
export interface BankOperation {
  id: string;
  day: string;
  amount: number;
  label: string;
  /** Of a spending, the one that counts; else the one of the bank. */
  category?: string;
  /** What came in, was spent, was found at a broker or on another account, or is not a spending. */
  kind: "IN" | "SPENT" | "ASIDE" | "INNER" | "LEFT";
  /** The person chose its category. */
  chosen: boolean;
  /** Authorised, not booked yet. */
  pending: boolean;
}
/** What was read of a bank account followed. */
export interface BankAccountView {
  id: string;
  label: string;
  balance: number;
  /** The day it was read. */
  day: string;
  /** The balance at the end of each day, for three months at most. */
  curve: { day: string; value: number }[];
  /** During the month of `day`, booked. */
  cameIn: number;
  spent: number;
  /** The latest first. */
  operations: BankOperation[];
}
export interface BankView {
  /** Those already read. */
  accounts: BankAccountView[];
  /** To choose from. */
  categories: string[];
  reading: boolean;
}
/** A month of spending, over every account followed. */
export interface BankSpending {
  /** Its first day. */
  month: string;
  /** The last day counted. */
  until: number;
  /** Whether the month is not over. */
  running: boolean;
  previous?: string;
  next?: string;
  total: number;
  /** The mean of the three months before by the same day; absent when one is not known whole. */
  usual?: number;
  /** By the end of each day, from the first. */
  curve: number[];
  usualCurve: number[];
  /** The largest first. */
  shares: { category: string; amount: number; usual?: number }[];
  operations: BankOperation[];
  categories: string[];
}
/** What the person says of a merchant; `AUTOMATIC` comes back to the bank and the brokers. */
export type BankSaid = { as: "CATEGORY"; name: string } | { as: "NOT_SPENT" } | { as: "AUTOMATIC" };
export const bankView = () => invoke<BankView>("bank_view");
/** `null` before the first reading. Without a month, the latest one. */
export const bankSpending = (month: string | null) => invoke<BankSpending | null>("bank_spending", { month });
export const bankCategorise = (label: string, said: BankSaid) => invoke<void>("bank_categorise", { label, said });
export const bankKnown = () => invoke<BankKnown>("bank_known");
/** Sends the password once; `null` uses the number kept. Fails with a `BankStop`, like the next ones. */
export const bankLogin = (number: string | null, password: string) => invoke<BankStep>("bank_login", { number, password });
/** Answers once the phone confirmed, or the delay is over. */
export const bankConfirm = () => invoke<BankStep>("bank_confirm");
export const bankCancel = () => invoke<void>("bank_cancel");
export const bankAccounts = () => invoke<BankChoice[]>("bank_accounts");
export const bankChoose = (ids: string[]) => invoke<void>("bank_choose", { ids });

/** An instrument proposed for a symbol of XTB. */
export interface ImportCandidate {
  isin: string;
  name: string;
}

export type ImportMatch =
  | { state: "KNOWN" | "PROPOSED"; candidate: ImportCandidate }
  | { state: "TO_CHOOSE"; candidates: ImportCandidate[] };

export interface ImportTitle {
  code: string;
  name: string;
  held: boolean;
  found: ImportMatch;
}

/** What a file of XTB would add; nothing is written yet. Days are `YYYY-MM-DD`. */
export interface ImportPreview {
  account: string;
  accountKind: string | null;
  currency: string | null;
  firstDay: string | null;
  lastDay: string;
  counts: { buys: number; sells: number; dividends: number; transfers: number; others: number };
  newCount: number;
  knownCount: number;
  newLines: {
    ts: number;
    kind: string;
    flow: string;
    name: string | null;
    quantity: number | null;
    amount: number;
    brokerType: string;
  }[];
  titles: ImportTitle[];
  cfdLines: number;
  cfdResult: number;
  unknownTypes: string[];
  problems: string[];
  gaps: { code: string; name: string; held: number; computed: number }[];
}

export type ImportChecked = { isin: string } & (
  | { verdict: "MATCHES"; name: string }
  | { verdict: "DIFFERS"; name: string; symbols: string[] }
  | { verdict: "UNKNOWN" }
);

/** `content` is the file, in base 64: it is sent again at each step, and kept nowhere. */
export const importPreview = (content: string) => invoke<ImportPreview>("import_preview", { content });
export const importTitles = (titles: { code: string; name: string }[]) =>
  invoke<{ found: ImportMatch[]; partial: boolean }>("import_titles", { titles });
export const importCheck = (code: string, isin: string) =>
  invoke<ImportChecked>("import_check", { code, isin });
export const importCommit = (
  content: string,
  kind: string | null,
  choices: { code: string; isin: string; name: string }[],
) => invoke<number>("import_commit", { content, kind, choices });
/** Erases what the files of a connection gave; the ISINs confirmed stay. */
export const importRemove = (connection: string) => invoke<void>("import_remove", { connection });

/** What a statement of Linxea says of its contract; nothing is written yet. Days are `YYYY-MM-DD`. */
export interface InsurancePreview {
  product: string;
  /** Its last figures only. */
  number: string;
  day: string;
  openedOn: string;
  /** How many operations it lists. */
  operations: number;
  paid: number;
  fees: number;
  /** The latest statement Vigie has, when it is later than this one. */
  later: string | null;
  lines: { name: string; isin: string | null; units: number | null; price: number | null; amount: number }[];
  total: number;
}
export const insurancePreview = (content: string) =>
  invoke<InsurancePreview>("insurance_preview", { content });
export const insuranceCommit = (content: string) => invoke<void>("insurance_commit", { content });

/** A figure of a day, `YYYY-MM-DD`. */
export interface InsurancePoint {
  day: string;
  value: number;
}
export interface InsuranceGain {
  amount: number;
  pct?: number;
}
export interface InsuranceSupport {
  name: string;
  isin?: string;
  kind: "FUND" | "REAL_ESTATE" | "EURO";
  units?: number;
  price?: number;
  priceDay: string;
  /** The price is one of the market, not that of the statement. */
  fromMarket: boolean;
  /** What was paid for one unit. */
  cost?: number;
  value: number;
  gain?: InsuranceGain;
  /** The price of one unit, or the amount of a support without units. */
  history: InsurancePoint[];
  historyFromMarket: boolean;
  /** The exchanges its candles can be read at; `[source, symbol]` of the one chosen. */
  sources?: Instrument["sources"];
  chosen?: [string, string];
}
export interface InsuranceContract {
  id: number;
  product: string;
  /** Its last figures only. */
  number: string;
  /** The day of the last statement. */
  day: string;
  openedOn?: string;
  eightYears?: string;
  value: number;
  /** That of what it holds now and whose price paid is known; not since it was opened. */
  gain?: InsuranceGain;
  supports: InsuranceSupport[];
  /** What it was worth at each statement. */
  statements: InsurancePoint[];
  /** Absent until a statement of situation was given. */
  account?: InsuranceAccount;
}
export interface InsuranceOperation {
  day: string;
  kind: "DEPOSIT" | "SWITCH" | "FEE";
  label: string;
  gross: number;
  movements: { name: string; isin: string | null; amount: number; price: number | null; units: number | null }[];
}
/** What the operations of a contract say since it was opened. */
export interface InsuranceAccount {
  paid: number;
  withdrawn: number;
  /** Against what was paid in. */
  gain: InsuranceGain;
  /** The latest year first. */
  fees: { year: number; amount: number }[];
  /** The latest first. */
  operations: InsuranceOperation[];
  /** Day by day since the first operation. */
  value: InsurancePoint[];
  payments: InsurancePoint[];
}
export interface InsuranceView {
  value: number;
  gain?: InsuranceGain;
  /** Against what was paid in, only when the operations of every contract are known. */
  account?: InsuranceGain;
  paid?: number;
  contracts: InsuranceContract[];
  /** All contracts together; absent as `account`. */
  periods?: PortfolioSummary["periods"];
  curve?: InsurancePoint[];
}
export const insuranceView = (connection: string) =>
  invoke<InsuranceView | null>("insurance_view", { connection });
/** Prices of the day of what it holds, by ISIN. */
export const insuranceSparks = (connection: string) =>
  invoke<Record<string, number[]>>("insurance_sparks", { connection });

export const watchlistGet = () => readOf<WatchItem[]>("watchlist_get");
export const watchlistAdd = (isin: string) => askFor<void>("watchlist_add", { isin });
export const watchlistRemove = (isin: string) => askFor<void>("watchlist_remove", { isin });
/** `limited`: nothing answered for the market, so only the instruments already known were searched. */
export const search = (query: string) =>
  readOf<{ hits: SearchHit[]; limited: boolean }>("search", { query });

export const connectionsList = () => invoke<ConnectionsView>("connections_list");
export const catalogueList = () => invoke<CatalogueEntry[]>("catalogue_list");
export const connectionSync = (id: string) => invoke<void>("connection_sync", { id });
/** Opens the session again with the identifiers saved; fails when there are none. */
export const connectionReconnect = (id: string) => invoke<void>("connection_reconnect", { id });
export const connectionsSyncAll = () => invoke<void>("connections_sync_all");

export const instrumentGet = (isin: string, cached = false) => readOf<Instrument>("instrument_get", { isin, cached });
export const chartChooseSource = (isin: string, source: string, symbol: string) =>
  invoke<void>("chart_choose_source", { isin, source, symbol });
export const chartRefreshSources = (isin: string) =>
  readOf<Instrument>("chart_refresh_sources", { isin });
export const chartData = (isin: string, unit: Unit, indicators: IndicatorSpec[], connection = broker) =>
  invoke<ChartData>("chart_data", { connection, isin, unit, indicators });
/** Another exchange with candles in this unit, or `null`. */
export const chartOtherSource = (isin: string, unit: Unit) =>
  invoke<Instrument["sources"][number] | null>("chart_other_source", { isin, unit });

export const indicatorCatalog = () => invoke<IndicatorDefinition[]>("indicator_catalog");

/** `target` is the key of an index, else an ISIN. */
export const compareData = (target: string, unit: Unit) =>
  invoke<CompareData>("compare_data", { target, unit });

export const chartEvents = (isin: string) => invoke<ChartEvents>("chart_events", { isin });

export const portfolioSummary = (scope: Scope) =>
  readOf<PortfolioSummary>("portfolio_summary", { scope });
/** Gain of the day through the day, from the Trade Republic prices every ten minutes. */
export const dayCurve = () => readOf<{ t: number; gain: number }[]>("day_curve");
/** Price of each instrument of the list through the day, from the previous close to now. */
export const daySparks = () => readOf<Record<string, number[]>>("day_sparks");
export const positionDetail = (isin: string) =>
  readOf<PositionDetail | null>("position_detail", { isin });

export const bilanGet = (scope: Scope, year: number) =>
  readOf<Bilan>("bilan_get", { scope, year });
export const benchmarkCurve = (scope: Scope, key: BenchmarkKey) =>
  readOf<BenchmarkCurve>("benchmark_curve", { scope, key });

export const instrumentSheet = (isin: string) => readOf<Sheet>("instrument_sheet", { isin });
export const technicalSheet = (isin: string) => invoke<Technical>("technical_sheet", { isin });
export const newsList = (isin: string) => invoke<NewsItem[]>("news_list", { isin });
export const newsFeed = (force: boolean) => readOf<NewsFeed>("news_feed", { force });
export const openLink = (url: string) => invoke<void>("open_link", { url });
export const agenda = (scope: Scope) => readOf<AgendaLine[]>("agenda", { scope });
export const whyMoving = (isin: string) => invoke<WhyMoving>("why_moving", { isin });

export const taxYear = (year: number) => readOf<TaxScreen>("tax_year", { year });
export const taxSimulate = (request: SimRequest | null) =>
  readOf<Simulator>("tax_simulate", { request });
export const taxExport = (year: number) => askFor<string>("tax_export", { year });
export const openFolder = (path: string) => invoke<void>("open_folder", { path });
/** Mac only: under Windows the screen calls `window.print()`. */
export const printPage = () => invoke<void>("print_page");

export const aiStatus = (refresh = false) => invoke<AiStatus>("ai_status", { refresh });
export const aiSetAccess = (access: AiAccess) => invoke<void>("ai_set_access", { access });
export const aiSetKey = (key: string) => invoke<void>("ai_set_key", { key });
export const aiRemoveKey = () => invoke<void>("ai_remove_key");
export const aiSetOptions = (model: string, webSearch: boolean) =>
  invoke<void>("ai_set_options", { model, webSearch });
export const aiConsent = () => invoke<void>("ai_consent");
export const aiTest = () => invoke<string>("ai_test");
export const aiRunning = () => invoke<AiRunning[]>("ai_running");

export const aiAnalyzeInstrument = (isin: string) =>
  askFor<AnalysisView>("ai_analyze_instrument", { isin });
export const aiAnalysesList = (isin: string) => readOf<AnalysisItem[]>("ai_analyses_list", { isin });
export const aiAnalysisGet = (id: number) => invoke<AnalysisView>("ai_analysis_get", { id });
export const aiBriefToday = () => readOf<AnalysisView | null>("ai_brief_today");
export const aiBriefRun = () => askFor<AnalysisView>("ai_brief_run");

/** With `alone`, a new conversation where only `text` is sent: Claude can read nothing else. */
export const assistantSend = (text: string, alone = false) =>
  askFor<AssistantReply>("assistant_send", { text, alone });
export const assistantReset = () => invoke<void>("assistant_reset");
export const analyzeSimulation = (text: string) =>
  askFor<AssistantReply>("assistant_send", { text, isolated: true });

/** Every alert, or those of one instrument. */
export const alertsList = (isin?: string) =>
  invoke<Alert[]>("alerts_list", { isin: isin ?? null });
export const alertAdd = (isin: string | null, kind: AlertKind, params: AlertParams, rearm: boolean) =>
  askFor<void>("alert_add", { isin, kind, params, rearm });
export const alertRemove = (id: number) => invoke<void>("alert_remove", { id });
export const alertLog = () => invoke<AlertLine[]>("alert_log");

export const settingsGet = (key: string) => invoke<string | null>("settings_get", { key });
export const settingsSet = (key: string, value: string) =>
  invoke<void>("settings_set", { key, value });

function on<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(event, (received) => handler(received.payload));
}

/** The state of a connection changed: read `connectionsList` again. */
export const onConnectionsChanged = (handler: () => void) =>
  on("connections-changed", () => handler());
export const onStatus = (handler: (status: AuthStatus) => void) => on("status", handler);
export const onPrices = (handler: (prices: PriceUpdate[]) => void) => on("prices", handler);
export const onSyncDone = (handler: (done: { what: SyncDone }) => void) =>
  on("sync-done", handler);
export const onCandlesUpdated = (handler: (series: { isin: string; unit: Unit }) => void) =>
  on("candles-updated", handler);
export const onEventsUpdated = (handler: (event: { isin: string }) => void) =>
  on("events-updated", handler);
/** The box « Mode discret » of the menu of the tray was clicked. */
export const onDiscretChanged = (handler: (event: { on: boolean }) => void) =>
  on("discret-changed", handler);

export const onAlertTriggered = (
  handler: (alert: { isin: string | null; name: string; kind: AlertKind; message: string }) => void,
) => on("alert-triggered", handler);
export const onSheetUpdated = (handler: (sheet: { isin: string }) => void) =>
  on("sheet-updated", handler);
export const onNewsUpdated = (handler: (news: { key: string }) => void) =>
  on("news-updated", handler);
export const onAiRunning = (handler: (event: AiRunningEvent) => void) => on("ai-running", handler);
export const onAssistantStep = (handler: (step: { label: string }) => void) =>
  on("assistant-step", handler);

/** A newer version found on the release server (§ 5.3 of PLAN-3). */
export interface UpdateInfo {
  version: string;
  notes: string;
  date?: string;
}
export const updateCheck = () => invoke<UpdateInfo | null>("update_check");
/** Downloads, installs and restarts: it does not come back when it works. */
export const updateInstall = () => invoke<void>("update_install");
export const appVersion = () => invoke<string>("app_version");
export const onUpdateProgress = (handler: (progress: { received: number; total?: number }) => void) =>
  on("update-progress", handler);

/** Errors of the calls to Claude that the screen recognises (§ 7.10). */
export const AI_NO_KEY = "AI_NO_KEY";
export const AI_NO_CODE = "AI_NO_CODE";
export const AI_NO_CONSENT = "AI_NO_CONSENT";
export const AI_BUSY = "AI_BUSY";

/** The text of an error returned by a call of the core. */
export const errorText = (error: unknown): string =>
  typeof error === "string" ? error : error instanceof Error ? error.message : String(error);

/** A « the price moved today » notification was clicked. */
export const onOpenDay = (handler: (event: { isin: string }) => void) => on("open-day", handler);

// ---- What was expected and what was published (PLAN-5 § 5.1) ----

export type Provenance =
  | "OBSERVED"
  | "IMPORTED"
  | "MANUAL"
  | "HISTORY"
  | "PERSONAL"
  | "PUBLISHED";
export type Metric = "EPS" | "REVENUE" | "GROSS_MARGIN" | "OPERATING_MARGIN";
export type PeriodKind = "QUARTER" | "HALF" | "YEAR";
export type Basis = "adjusted" | "gaap" | "unknown";

export interface KnownFigure {
  value: number;
  provenance: Provenance;
  source: string;
  basis: Basis;
  currency?: string;
  day?: string;
  url?: string;
}

export interface DossierRow {
  metric: Metric;
  expected?: KnownFigure;
  others?: KnownFigure[];
  published?: KnownFigure;
  restatements?: KnownFigure[];
  gap?: number;
  surprisePct?: number;
  reason?: string;
}

export interface RevisionPoint {
  day: string;
  eps?: number;
  revenue?: number;
}

export interface Moved {
  day: string;
  pct: number;
  comparatorPct?: number;
  relativePoints?: number;
}

export interface DossierPeriod {
  periodEnd: string;
  periodKind: PeriodKind;
  label: string;
  status: "UPCOMING" | "PUBLISHED" | "AWAITING";
  announcementDay?: string;
  dateIsEstimate: boolean;
  chronologyVerified: boolean;
  rows: DossierRow[];
  revisions: { points: RevisionPoint[]; back: { days: number; known?: RevisionPoint }[] };
  yearly?: { against: string; epsPct?: number; revenuePct?: number };
  freeCashFlow?: number;
  reaction?: { before: string; first: Moved; fifth?: Moved; twentieth?: Moved };
}

export interface Outlook {
  id: number;
  periodEnd: string;
  periodKind: PeriodKind;
  label: string;
  metric: Metric;
  low: number;
  high: number;
  currency?: string;
  basis: Basis;
  publishedDay: string;
  url?: string;
  consensus?: KnownFigure;
  position?: "BELOW" | "INSIDE" | "ABOVE";
}

export interface Dossier {
  applicable: boolean;
  periods: DossierPeriod[];
  outlooks: Outlook[];
  comparator?: { symbol: string; label: string };
  archiveEnabled: boolean;
  followedSince?: string;
  receivedAt?: number;
  symbol?: string;
}

export interface FigureEntry {
  kind: "estimate" | "personal" | "actual";
  periodEnd: string;
  periodKind: PeriodKind;
  eventDay: string | null;
  knownOn: string;
  currency: string | null;
  basis: Basis;
  eps: number | null;
  revenue: number | null;
  grossMargin: number | null;
  operatingMargin: number | null;
  freeCashFlow: number | null;
  url: string | null;
  source: string;
}

export interface OutlookEntry {
  periodEnd: string;
  periodKind: PeriodKind;
  metric: Metric;
  low: number;
  high: number;
  currency: string | null;
  basis: Basis;
  publishedDay: string;
  url: string | null;
}

export interface ImportReport {
  rows: { line: number; state: "NEW" | "DUPLICATE" | "ERROR"; isin?: string; message: string }[];
  added: number;
  duplicates: number;
  errors: number;
  committed: boolean;
}

export const expectationsGet = (isin: string) => invoke<Dossier>("expectations_get", { isin });
export const expectationsAdd = (isin: string, entry: FigureEntry) =>
  invoke<boolean>("expectations_add", { isin, entry });
export const guidanceAdd = (isin: string, outlook: OutlookEntry) =>
  invoke<void>("guidance_add", { isin, outlook });
export const guidanceRemove = (id: number) => invoke<void>("guidance_remove", { id });
export const expectationsImport = (text: string, commit: boolean) =>
  invoke<ImportReport>("expectations_import", { text, commit });
export const expectationsDelete = (isin: string) =>
  invoke<number>("expectations_delete", { isin });
export const expectationsArchive = (enabled: boolean) =>
  invoke<{ enabled: boolean; added: number; excluded: number }>("expectations_archive", { enabled });
export const expectationsArchiveState = () => invoke<boolean>("expectations_archive_state");

// ---- What the portfolio is exposed to ----

export type StressClass = "STOCK" | "FUND" | "CRYPTO" | "OTHER" | "CASH";

export interface StressVia {
  isin: string;
  name: string;
  value: number;
}

export interface ExposureView {
  issuerKeys: Record<string, string>;
  valuedOn: string;
  lines: {
    isin: string;
    name: string;
    class: StressClass;
    sector?: string;
    value?: number;
    content?: {
      state: "VERIFIED" | "APPROXIMATE" | "INDICATIVE" | "ESTIMATED" | "COLLATERAL" | "UNKNOWN";
      asOf?: string;
      ageDays?: number;
      coveragePct?: number;
      source?: string;
    };
  }[];
  inside: {
    capital: number;
    issuers: { key: string; name: string; direct: number; via: StressVia[]; total: number }[];
    sectors: [string, number][];
    issuerCoverage: number;
    sectorCoverage: number;
  };
  sectorsChoices: string[];
}

export interface Replay {
  from: string;
  to: string;
  coveredPct: number;
  contribution: number;
  lines: { isin: string; name: string; weightPct: number; returnPct?: number; contribution?: number; reason?: string }[];
  livedPct?: number;
}

export interface FundMeta {
  source: string;
  asOf: string | null;
  exposure: "PHYSICAL" | "INDEX" | "COLLATERAL";
}

export interface FundReport {
  errors: string[];
  warnings: string[];
  lines: number;
  coveragePct: number;
  duplicate: boolean;
}

export interface FundSnapshot {
  id: number;
  fundIsin: string;
  source: string;
  asOf?: string;
  importedAt: number;
  exposure: string;
  coverage: number;
  lines: number;
}

export const exposureGet = (scope: Scope) => readOf<ExposureView>("exposure_get", { scope });
// ---- Briefing (PLAN-5 § 5.10) ----

export interface BriefingItem {
  key: string;
  kind: "PUBLICATION" | "EXPOSURE" | "DEADLINE";
  day?: string;
  title: string;
  source: string;
  isin?: string;
  private: boolean;
}

export interface Briefing {
  since: string;
  firstVisit: boolean;
  items: BriefingItem[];
  waiting: number;
  coverage: string[];
}

export const briefingGet = (scope: Scope) => readOf<Briefing>("briefing_get", { scope });
export const briefingMarkRead = (scope: Scope, keys: string[]) => askFor<void>("briefing_mark_read", { scope, keys });

// ---- « Dans 12 mois » ----

export interface OutlookCase {
  price: number;
  changePct: number;
  gain?: number;
}

export interface OutlookCases {
  low: OutlookCase;
  mid: OutlookCase;
  high: OutlookCase;
}

export interface PriceOutlook {
  currency: string;
  price: number;
  past?: OutlookCases & { downInTen: number; years: number };
  analysts?: OutlookCases & { count: number };
}

export const outlookGet = (isin: string) => readOf<PriceOutlook | null>("outlook_get", { isin });

// ---- « Le dollar, sur un an » ----

export interface Dollar {
  effect: number;
  rateNow: number;
  rateThen: number;
}

export const dollarEffect = (scope: Scope) => readOf<Dollar | null>("dollar_effect", { scope });

// ---- Step 6 (PLAN-6) ----

/** A scope of the Bilan, or kinds of accounts joined by commas, such as "PEA,CTO". */
export type ScopeSet = string;

export interface FeeRow {
  isin: string;
  name: string;
  account: AccountKind;
  ter?: number;
  value: number;
  latent: number;
  /** Absent when the fees are not known. */
  cost?: number;
  equivalents: number;
  index?: string;
}

export interface FeesView {
  years: number;
  ratePct: number;
  monthly: number;
  rows: FeeRow[];
  without: number;
  with: number;
  cost: number;
  coverage: { known: number; funds: number; knownValue: number; fundsValue: number };
  yearlyOrders: number;
  ordersCost?: number;
}

export interface EquivalentRow {
  isin: string;
  name: string;
  ter: number;
  cost: number;
  replication?: string;
  distribution?: string;
  currency?: string;
  pea?: boolean;
  checked?: string;
  url?: string;
  stale: boolean;
  held: boolean;
  personalId?: number;
  note?: string;
}

export interface EquivalentsView {
  index?: string;
  rows: EquivalentRow[];
  change: { account: AccountKind; orderFee?: number; latent: number; tax?: number; taxRate: number };
}

export interface UserFund {
  id?: number;
  isin: string;
  otherIsin: string;
  name: string;
  ter: number;
  asOf?: string | null;
  note?: string | null;
}

export const feesProjection = (scope: ScopeSet, years: number, ratePct: number, monthly: number, withOrders: boolean) =>
  readOf<FeesView>("fees_projection", { scope, years, ratePct, monthly, withOrders });
export const fundEquivalents = (asked: {
  isin: string;
  account: AccountKind;
  value: number;
  latent: number;
  ter?: number;
  years: number;
  ratePct: number;
}) => readOf<EquivalentsView>("fund_equivalents", { asked });
export const fundEquivalentSave = (fund: UserFund) => invoke<void>("fund_equivalent_save", { fund });
export const fundEquivalentDelete = (id: number) => invoke<void>("fund_equivalent_delete", { id });

export interface ProjectionPlan {
  monthly: number;
  payUntil: number;
  yearlyWithdrawal: number;
  withdrawFrom: number;
  rate: number;
  horizon: number;
  objective?: number | null;
}

export interface ProjectionYear {
  year: number;
  months: number;
  start: number;
  paid: number;
  withdrawn: number;
  gains: number;
  end: number;
  paidNet: number;
}

export interface ProjectionRun {
  rate: number;
  years: ProjectionYear[];
  exhausted?: number;
}

export interface Projection {
  start: number;
  today: string;
  main: ProjectionRun;
  withoutWithdrawals: ProjectionRun;
  coveredFrom?: number;
  sustainable: number;
  reachedIn?: number;
}

export interface PastRate {
  rate: number;
  from: string;
  to: string;
  label: string;
}

export interface PastRates {
  portfolio?: PastRate;
  portfolioNote?: string;
  passive: PastRate[];
}

export const projectionRun = (scope: ScopeSet, plan: ProjectionPlan) => readOf<Projection>("projection_run", { scope, plan });
export const pastRates = (scope: ScopeSet) => readOf<PastRates>("past_rates", { scope });

export type AllocationAxis = "account" | "kind" | "sector" | "country";

export interface TargetRow {
  label: string;
  value: number;
  pct: number;
  target?: number;
  gapPts?: number;
  gapEur?: number;
  outside: boolean;
}

export interface TargetView {
  comparison: { total: number; coverage: number; rows: TargetRow[] };
  saved?: { revision: number; savedAt: number; rows: { label: string; pct: number }[] };
}

export const allocationTarget = (scope: Scope, axis: AllocationAxis) =>
  readOf<TargetView>("allocation_target", { scope, axis });
export const allocationTargetSave = (
  scope: Scope,
  axis: AllocationAxis,
  rows: { label: string; pct: number }[],
  baseRevision: number | null,
) => askFor<number>("allocation_target_save", { scope, axis, rows, baseRevision });

/** From 1 (weak) to 3 (strong); 0 when the figure is not known. */
export interface ScreenerMarks {
  profit: number;
  growth: number;
  solid: number;
  price: number;
  dividend: number;
}

/** A company and its figures of the last twelve months. */
export interface ScreenerCompany {
  symbol: string;
  name: string;
  sector: string;
  place: string;
  zone: "FRANCE" | "EURO" | "EUROPE" | "US";
  margin?: number;
  growth?: number;
  profitGrowth?: number;
  debtYears?: number;
  /** The operating profit is a loss: a negative `debtYears` then means debts. */
  operatingLoss: boolean;
  per?: number;
  dividend?: number;
  dividendYears?: number;
  marks: ScreenerMarks;
  /** Set when the user holds it. */
  isin?: string;
}

export interface Screener {
  companies: ScreenerCompany[];
  asOf?: number;
  /** The exchanges to read again, or for the first time. */
  due: { code: string; label: string }[];
}

export const screenerGet = () => readOf<Screener>("screener_get");
export const screenerUpdate = (code: string) => invoke<void>("screener_update", { code });
