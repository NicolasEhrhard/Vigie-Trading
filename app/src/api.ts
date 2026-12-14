import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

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
  group: AccountKind | "WATCH";
  exchangeLabel?: string;
  price?: number;
  dayChangePct?: number;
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
  sources: (ChartSource & { label: string; rank: number })[];
  chosen?: ChartSource;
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
  today: Gain;
  /**
   * The gain of the day by line, the best first; they add up to `today`. `dayChangePct` is
   * the move of the price itself, a figure of the market.
   */
  todayLines: (Gain & { isin: string; name: string; account: string; dayChangePct?: number })[];
  periods: (Gain & { label: string })[];
  curve: { day: string; value: number }[];
  positions: { isin: string; name: string; value: number; gainPct?: number }[];
}

export interface PositionDetail {
  account?: AccountKind;
  qty: number;
  pru: number;
  value: number;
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

export interface ErrorRow {
  ts: number;
  source: string;
  topic: string;
  message: string;
}

export interface PriceUpdate {
  isin: string;
  price: number;
  dayChangePct?: number;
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

export const authStatus = () => invoke<AuthStatus>("auth_status");
export const authLogin = (phone: string, pin: string) =>
  invoke<void>("auth_login", { phone, pin });
export const authSubmitCode = (code: string) => invoke<void>("auth_submit_code", { code });
export const authLogout = () => invoke<void>("auth_logout");

export const watchlistGet = () => invoke<WatchItem[]>("watchlist_get");
export const watchlistAdd = (isin: string) => invoke<void>("watchlist_add", { isin });
export const watchlistRemove = (isin: string) => invoke<void>("watchlist_remove", { isin });
export const search = (query: string) => invoke<SearchHit[]>("search", { query });

export const instrumentGet = (isin: string) => invoke<Instrument>("instrument_get", { isin });
export const chartChooseSource = (isin: string, source: string, symbol: string) =>
  invoke<void>("chart_choose_source", { isin, source, symbol });
export const chartRefreshSources = (isin: string) =>
  invoke<Instrument>("chart_refresh_sources", { isin });
export const chartData = (isin: string, unit: Unit, indicators: IndicatorSpec[]) =>
  invoke<ChartData>("chart_data", { isin, unit, indicators });
/** Another exchange with candles in this unit, or `null`. */
export const chartOtherSource = (isin: string, unit: Unit) =>
  invoke<Instrument["sources"][number] | null>("chart_other_source", { isin, unit });

export const indicatorCatalog = () => invoke<IndicatorDefinition[]>("indicator_catalog");

/** `target` is the key of an index, else an ISIN. */
export const compareData = (target: string, unit: Unit) =>
  invoke<CompareData>("compare_data", { target, unit });

export const chartEvents = (isin: string) => invoke<ChartEvents>("chart_events", { isin });

export const portfolioSummary = (scope: Scope) =>
  invoke<PortfolioSummary>("portfolio_summary", { scope });
/** Gain of the day through the day, from the Trade Republic prices every ten minutes. */
export const dayCurve = () => invoke<{ t: number; gain: number }[]>("day_curve");
/** Price of each instrument of the list through the day, from the previous close to now. */
export const daySparks = () => invoke<Record<string, number[]>>("day_sparks");
export const positionDetail = (isin: string) =>
  invoke<PositionDetail | null>("position_detail", { isin });

export const bilanGet = (scope: Scope, year: number) =>
  invoke<Bilan>("bilan_get", { scope, year });
export const benchmarkCurve = (scope: Scope, key: BenchmarkKey) =>
  invoke<BenchmarkCurve>("benchmark_curve", { scope, key });

export const mirrorGet = (scope: Scope) => invoke<Mirror>("mirror_get", { scope });

export const instrumentSheet = (isin: string) => invoke<Sheet>("instrument_sheet", { isin });
export const technicalSheet = (isin: string) => invoke<Technical>("technical_sheet", { isin });
export const newsList = (isin: string) => invoke<NewsItem[]>("news_list", { isin });
export const newsFeed = (force: boolean) => invoke<NewsFeed>("news_feed", { force });
export const openLink = (url: string) => invoke<void>("open_link", { url });
export const agenda = (scope: Scope) => invoke<AgendaLine[]>("agenda", { scope });
export const whyMoving = (isin: string) => invoke<WhyMoving>("why_moving", { isin });

export const taxYear = (year: number) => invoke<TaxScreen>("tax_year", { year });
export const taxSimulate = (request: SimRequest | null) =>
  invoke<Simulator>("tax_simulate", { request });
export const taxExport = (year: number) => invoke<string>("tax_export", { year });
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
  invoke<AnalysisView>("ai_analyze_instrument", { isin });
export const aiAnalysesList = (isin: string) => invoke<AnalysisItem[]>("ai_analyses_list", { isin });
export const aiAnalysisGet = (id: number) => invoke<AnalysisView>("ai_analysis_get", { id });
export const aiBriefToday = () => invoke<AnalysisView | null>("ai_brief_today");
export const aiBriefRun = () => invoke<AnalysisView>("ai_brief_run");

/** With `alone`, a new conversation where only `text` is sent: Claude can read nothing else. */
export const assistantSend = (text: string, alone = false) =>
  invoke<AssistantReply>("assistant_send", { text, alone });
export const assistantReset = () => invoke<void>("assistant_reset");

/** Every alert, or those of one instrument. */
export const alertsList = (isin?: string) =>
  invoke<Alert[]>("alerts_list", { isin: isin ?? null });
export const alertAdd = (isin: string | null, kind: AlertKind, params: AlertParams, rearm: boolean) =>
  invoke<void>("alert_add", { isin, kind, params, rearm });
export const alertRemove = (id: number) => invoke<void>("alert_remove", { id });
export const alertLog = () => invoke<AlertLine[]>("alert_log");

export const errorsRecent = () => invoke<ErrorRow[]>("errors_recent");
export const settingsGet = (key: string) => invoke<string | null>("settings_get", { key });
export const settingsSet = (key: string, value: string) =>
  invoke<void>("settings_set", { key, value });

function on<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  return listen<T>(event, (received) => handler(received.payload));
}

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
export const onErrorsChanged = (handler: () => void) => on("errors-changed", handler);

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

// ---- The mirror of behaviours (PLAN-4 § 5.10) ----

export interface MirrorSale {
  day: string;
  isin: string;
  name: string;
  price: number;
  /** 1, 3, 6 and 12 months later, in percent. */
  changes: (number | null)[];
  kept?: number;
}

/** From `from` included to `to` excluded; one of the two is missing at the ends. */
export interface MirrorBin {
  from?: number;
  to?: number;
  count: number;
}

export interface MirrorCycle {
  account: string;
  isin: string;
  name: string;
  opened: string;
  closed?: string;
  invested: number;
  received: number;
  result?: number;
  income: number;
  days?: number;
  excluded?: string;
}

export interface MirrorCycleStats {
  enough: boolean;
  count: number;
  wins: number;
  losses: number;
  flat: number;
  winRatePct: number | null;
  averageGain: number | null;
  averageLoss: number | null;
  payoff: number | null;
  expectancy: number | null;
  profitFactor: number | null;
  median: number | null;
  medianDays: number | null;
  expectancyWithIncome: number | null;
  invested: number;
  firstClosed: string | null;
  lastClosed: string | null;
  open: number;
  excluded: number;
}

export interface ComparisonHorizon {
  months: number;
  count: number;
  medianPct: number | null;
  excessCount: number;
  medianExcessPct: number | null;
  open: number;
  missing: number;
}

export interface Comparison {
  label: string;
  groups: {
    key: "AFTER_RISE" | "LOWER" | "OTHER_BUYS" | "SALES" | "AGITATED" | "CONVICTION";
    operations: number;
    horizons: ComparisonHorizon[];
  }[];
  passive: {
    contributed: number;
    accountValue: number | null;
    referenceValue: number | null;
    accountRatePct: number | null;
    referenceRatePct: number | null;
    since: string | null;
    missing: string | null;
    categories: { name: string; bought: number; returned: number; value: number | null; ratePct: number | null }[];
  };
}

export const mirrorCompare = (scope: Scope, key: string) => invoke<Comparison>("mirror_compare", { scope, key });

export interface Mirror {
  cycles: { stats: MirrorCycleStats; rows: MirrorCycle[] };
  disposition: {
    enough: boolean;
    realisedGains: number;
    paperGains: number;
    realisedLosses: number;
    paperLosses: number;
    gainsPct?: number;
    lossesPct?: number;
    skippedDays: number;
  };
  afterSales: { enough: boolean; medianPct?: number; rows: MirrorSale[] };
  afterRise: { enough: boolean; purchases: number; sharePct?: number; bins: MirrorBin[] };
  averaging: { enough: boolean; below: number; above: number };
  holdingTime: {
    enough: boolean;
    gains: number;
    losses: number;
    gainDays?: number;
    lossDays?: number;
  };
  pace: {
    enough: boolean;
    perMonth: number;
    months: { year: number; month: number; buys: number; sells: number }[];
    year: number;
    turnoverPct?: number;
    fees: number;
  };
  /** What « Demander à Claude de commenter » sends; absent when there is nothing to say. */
  question?: string;
}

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

// ---- The user's own scenarios (PLAN-5 § 5.3) ----

export interface ScenarioCase {
  price: number | null;
  eps: number | null;
  multiple: number | null;
  /** Basis points: 10 000 is certainty. */
  probabilityBp: number;
  reason: string | null;
}

export interface ScenarioOutcome {
  lines: { code: "LOW" | "MID" | "HIGH"; price: number; changePct: number; impliedMultiple?: number }[];
  value: number;
  expectedPct: number;
  lossProbabilityBp: number;
  standing: "DOWNSIDE" | "FLOOR_AT_PRICE" | "ALL_ABOVE";
  lowChangePct: number;
}

export interface ScenarioQuote {
  source: string;
  symbol: string;
  exchange: string;
  currency: string;
  price: number;
  ts: number;
}

export interface ScenarioVersion {
  id: number;
  revision: number;
  createdAt: number;
  horizon: string;
  currency: string;
  exchange: string;
  price: number;
  priceTs: number;
  quoted: boolean;
  note?: string;
  cases: ScenarioCase[];
  outcomeDay?: string;
  outcomeClose?: number;
  atCreation: ScenarioOutcome;
  today?: ScenarioOutcome;
  blocked?: string;
  outcomeDelay?: number;
}

export interface ScenarioHistory {
  revision: number;
  versions: ScenarioVersion[];
  quote?: ScenarioQuote;
}

export interface ScenarioInput {
  cases: ScenarioCase[];
  horizon: string;
  price: number;
  quoted: boolean;
  currency: string | null;
  note: string | null;
}

export const scenarioPreview = (cases: ScenarioCase[], price: number) =>
  invoke<ScenarioOutcome>("scenario_preview", { cases, price });
export const scenarioHistory = (isin: string) =>
  invoke<ScenarioHistory>("scenario_history", { isin });
export const scenarioSave = (isin: string, input: ScenarioInput, baseRevision: number) =>
  invoke<number>("scenario_save", { isin, input, baseRevision });
export const scenarioDelete = (isin: string) => invoke<number>("scenario_delete", { isin });

// ---- Radar (PLAN-5 § 5.4) ----

export type MacroRange = "1m" | "3m" | "1y";

export interface MacroPoint {
  period: string;
  value: number;
  /** Something is missing before this point. */
  gap?: boolean;
}

export interface MacroSeries {
  id: string;
  label: string;
  source: "TREASURY" | "ECB";
  unit: "PERCENT" | "USD_PER_EUR";
  frequency: "DAILY" | "MONTHLY";
  staleDays: number;
  reading?: {
    last: MacroPoint;
    reference?: MacroPoint;
    change?: { value: number; basisPoints: boolean };
    stale: boolean;
    points: MacroPoint[];
  };
}

export interface MacroCurve {
  day: string;
  points: { label: string; years: number; value: number }[];
}

export interface MacroSpread {
  period: string;
  bp: number;
  points: MacroPoint[];
}

export interface MacroFeed {
  source: string;
  dataset: string;
  setting: string;
  label: string;
  enabled: boolean;
  status?: { lastTry: number; lastSuccess?: number; nextTry: number; code: string };
}

export interface RadarData {
  feeds: MacroFeed[];
  series: MacroSeries[];
  curve?: MacroCurve;
  curveBefore?: MacroCurve;
  slope?: MacroSpread;
  franceGermany?: MacroSpread;
}

export interface MacroEvent {
  uid: string;
  source: string;
  kind: string;
  zone: "US" | "EA" | "OTHER";
  title: string;
  localDate: string;
  timezone?: string;
  instant?: number;
  state: "PLANNED" | "MOVED" | "CANCELLED";
  url?: string;
}

export interface CalendarView {
  from: string;
  to: string;
  events: MacroEvent[];
  /** The last day known of each zone. */
  coverage: Record<string, string>;
}

export interface CalendarReport {
  read: number;
  rejected: string[];
  added: number;
  moved: number;
  cancelled: number;
  unchanged: number;
}

export interface SensitivityView {
  found?: {
    slope: number;
    correlation: number;
    pairs: number;
    from: string;
    to: string;
    recentSlope?: number;
    unstable: boolean;
  };
  pairs?: number;
}

export const macroGet = (range: MacroRange) => invoke<RadarData>("macro_get", { range });
export const macroRefresh = (asked: boolean) => invoke<void>("macro_refresh", { asked });
export const macroSensitivity = () => invoke<SensitivityView>("macro_sensitivity");
export const calendarGet = () => invoke<CalendarView>("calendar_get");
export const calendarImport = (text: string, zone: string, commit: boolean) =>
  invoke<CalendarReport>("calendar_import", { text, zone, commit });
export const calendarClear = () => invoke<number>("calendar_clear");

// ---- Stress tests (PLAN-5 § 5.5 and § 5.6) ----

export type StressClass = "STOCK" | "FUND" | "CRYPTO" | "OTHER" | "CASH";

export type StressTarget =
  | { type: "ALL" }
  | { type: "CASH" }
  | { type: "CLASS" | "SECTOR" | "ISSUER" | "LINE"; key: string };

export interface StressRequest {
  rules: { target: StressTarget; changePct: number }[];
  fx: { changePct: number; isins: string[] }[];
  cash: number | null;
}

export interface StressVia {
  isin: string;
  name: string;
  value: number;
}

export interface StressResult {
  capital: number;
  unvalued: string[];
  delta: number;
  deltaPct?: number;
  after: number;
  lines: { isin: string; name: string; value: number; delta: number; touched: number }[];
  rules: { direct: number; via: StressVia[]; identified: number; replaced: number; delta: number }[];
  unknown: number;
  identifiedOnly: boolean;
}

export interface ExposureView {
  valuedOn: string;
  lines: {
    isin: string;
    name: string;
    class: StressClass;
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

export const exposureGet = (scope: Scope) => invoke<ExposureView>("exposure_get", { scope });
export const stressPreview = (scope: Scope, request: StressRequest) =>
  invoke<StressResult>("stress_preview", { scope, request });
export const stressHistory = (scope: Scope) => invoke<number>("stress_history", { scope });
export const stressReplay = (scope: Scope, from: string, to: string) =>
  invoke<Replay>("stress_replay", { scope, from, to });
export const fundImport = (isin: string, meta: FundMeta, text: string, commit: boolean) =>
  invoke<FundReport>("fund_import", { isin, meta, text, commit });
export const fundList = () => invoke<FundSnapshot[]>("fund_list");
export const fundDelete = (id: number) => invoke<number>("fund_delete", { id });

// ---- « Ma conviction » (PLAN-5 § 5.7) ----

export type ConvictionState = "CONFIRMED" | "WATCH" | "CONTRADICTED" | "INSUFFICIENT";

export interface ConvictionReview {
  id: number;
  createdAt: number;
  state: ConvictionState;
  observedDay: string | null;
  observation: string;
  reason: string | null;
}

export interface ConvictionCheckText {
  key: string;
  text: string;
  metric: "REVENUE" | "EPS" | "GROSS_MARGIN" | "OPERATING_MARGIN" | null;
  threshold: number | null;
  direction: "BELOW" | "ABOVE" | null;
  periods: number | null;
  source: string | null;
}

export interface ConvictionCheck extends ConvictionCheckText {
  id: number;
  reviews: ConvictionReview[];
}

export interface ConvictionText {
  thesis: string;
  horizon: string;
  counter: string;
  falsifier: string;
  notes: string | null;
  changeReason: string | null;
  nextReview: string | null;
  scenarioId: number | null;
  checks: ConvictionCheckText[];
}

export interface ConvictionVersion extends Omit<ConvictionText, "checks"> {
  id: number;
  revision: number;
  createdAt: number;
  /** `null` for a draft. */
  validatedAt: number | null;
  checks: ConvictionCheck[];
}

export interface Conviction {
  kind?: string;
  revision: number;
  versions: ConvictionVersion[];
  observed: Record<string, { state: ConvictionState; values: [string, number][] }>;
  news: { day: string; periodEnd: string }[];
  since?: string;
  scenarios: { id: number; revision: number; createdAt: number }[];
}

export const convictionGet = (isin: string) => invoke<Conviction>("conviction_get", { isin });
export const convictionSave = (isin: string, input: ConvictionText, baseRevision: number, validate: boolean) =>
  invoke<number>("conviction_save", { isin, input, baseRevision, validate });
export const reviewSave = (isin: string, checkId: number, verdict: ConvictionState, reason: string | null) =>
  invoke<void>("review_save", { isin, checkId, verdict, reason });
export const convictionDelete = (isin: string) => invoke<number>("conviction_delete", { isin });

// ---- Contre-analyse (PLAN-5 § 5.9) ----

export interface Observation {
  id: string;
  kind: "FACT" | "CALC" | "PRESS";
  text: string;
  day?: string;
  origin: string;
  limit?: string;
}

export interface Dossier {
  name: string;
  category: string;
  observations: Observation[];
}

export interface CounterArgument {
  text: string;
  refs: string[];
}

export interface CounterAnswer {
  facts: Observation[];
  calculations: Observation[];
  pros: CounterArgument[];
  cons: CounterArgument[];
  assumptions: CounterArgument[];
  invalidation: string[];
  toCheck: string[];
  variants: string[];
  unknownRefs: number;
}

export const counterDossier = (isin: string) => invoke<Dossier>("counter_dossier", { isin });
export const counterRun = (isin: string) => invoke<CounterAnswer>("counter_run", { isin });

// ---- Briefing (PLAN-5 § 5.10) ----

export interface BriefingItem {
  key: string;
  kind: "CONTRADICTED" | "PUBLICATION" | "EXPOSURE" | "MACRO" | "DEADLINE";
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

export const briefingGet = (scope: Scope) => invoke<Briefing>("briefing_get", { scope });
export const briefingMarkRead = (scope: Scope, keys: string[]) => invoke<void>("briefing_mark_read", { scope, keys });
