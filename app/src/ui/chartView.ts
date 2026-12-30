import {
  AreaSeries,
  BarSeries,
  CandlestickSeries,
  createChart,
  createSeriesMarkers,
  CrosshairMode,
  HistogramSeries,
  LineSeries,
  LineStyle,
  type IChartApi,
  type IPriceLine,
  type ISeriesApi,
  type ISeriesMarkersPluginApi,
  type SeriesMarker,
  type SeriesType,
  type Time,
  type UTCTimestamp,
} from "lightweight-charts";
import {
  chartChooseSource,
  chartData,
  chartOtherSource,
  chartEvents,
  chartRefreshSources,
  compareData,
  instrumentGet,
  isDaily,
  watchlistAdd,
  watchlistRemove,
  type Candle,
  type ChartData,
  type ChartEvents,
  type CompareData,
  type IndicatorSpec,
  type IndicatorDefinition,
  type Instrument,
  type PriceUpdate,
  type Unit,
} from "../api";
import { css, dateFr, decimalesNiveau, estDiscret, eur, montant, niveau, nomCompte, nombre, parisDay, parisOffset, parisParts, pct, qte, sens } from "../format";
import { delayedPrices, listCanChange, NEEDS_CONNECTION, priceSource, onMarketChange } from "../marche";
import { definitionOf, indicatorLabel, isComputed, safeColour, safeWidth, specOf } from "../indicatorCatalog";
import { remember, state, type CandleStyle, type CandleType, type Comparison, type Indicator } from "../state";
import { chartColours } from "../theme";
import { CANDLE_NAMES, createCandleEditor } from "./candleEditor";
import { closesAt, performances, rescale, type Performances } from "./comparaison";
import { createCompareMenu } from "./compareMenu";
import { createDrawings } from "./dessins";
import { createEvenements, eventsMargin } from "./evenements";
import { eye } from "./eye";
import { createIndicatorEditor } from "./indicatorEditor";
import { createIndicatorMenu } from "./indicatorMenu";

const REFRESH_SOURCES = "refresh";
/** Read at each drawing: the user's colour, else the theme's. */
const up = () => safeColour(state.candleStyle.up) ?? css("--hausse");
const down = () => safeColour(state.candleStyle.down) ?? css("--baisse");
const curve = () => safeColour(state.candleStyle.line) ?? css("--texte");

/** Smoothed candles: each one starts from the middle of the previous body. */
function heikinAshi(candles: Candle[]): Candle[] {
  const result: Candle[] = [];
  candles.forEach((candle, index) => {
    const close = (candle.o + candle.h + candle.l + candle.c) / 4;
    const previous = result[index - 1];
    const open = previous ? (previous.o + previous.c) / 2 : (candle.o + candle.c) / 2;
    result.push({
      ...candle,
      o: open,
      c: close,
      h: Math.max(candle.h, open, close),
      l: Math.min(candle.l, open, close),
    });
  });
  return result;
}
const SECONDARY_PANE = 0.2;
/** What the panes under the prices take together at most. */
const SECONDARY_SHARE = 0.65;
const COMPACT = new Intl.NumberFormat("fr-FR", { notation: "compact", maximumFractionDigits: 2 });
const SMALL = new Intl.NumberFormat("fr-FR", { maximumSignificantDigits: 3 });
/** Prices and values of indicators, from tiny ratios to cumulated volumes. */
function figure(value: number, decimals: 0 | 2 | 4 = 2): string {
  const size = Math.abs(value);
  const text =
    size >= 1_000_000 ? COMPACT.format(value) : decimals === 4 || (size > 0 && size < 0.1) ? SMALL.format(value) : null;
  return text === null ? nombre(value, decimals === 0 ? 0 : 2) : text.replace("-", "−");
}
/** Candles on screen when a chart opens; zooming out reaches the rest of the history. */
const VISIBLE_CANDLES = 180;
const noChartText = () =>
  `Aucun cours de bourse trouvé pour ce titre.${delayedPrices() ? "" : ` Les gains restent calculés avec les ${priceSource()}.`}`;
/** The unit, as said of the prices. */
const IN_UNIT: Record<Unit, string> = {
  "1m": "en 1 min",
  "5m": "en 5 min",
  "15m": "en 15 min",
  "1h": "en 1 h",
  "1d": "par jour",
  "1w": "par semaine",
  "1mo": "par mois",
};

function addPrices(chart: IChartApi, type: CandleType): ISeriesApi<SeriesType> {
  const [rise, fall] = [up(), down()];
  switch (type) {
    case "barres":
      return chart.addSeries(BarSeries, { upColor: rise, downColor: fall });
    case "ligne":
      return chart.addSeries(LineSeries, { color: curve(), lineWidth: 2 });
    case "aire":
      return chart.addSeries(AreaSeries, {
        lineColor: curve(),
        topColor: `${curve()}59`,
        bottomColor: `${curve()}05`,
        lineWidth: 2,
      });
    case "creuses":
      return chart.addSeries(CandlestickSeries, {
        upColor: "rgba(0, 0, 0, 0)",
        downColor: fall,
        borderVisible: true,
        borderUpColor: rise,
        borderDownColor: fall,
        wickUpColor: rise,
        wickDownColor: fall,
      });
    default:
      return chart.addSeries(CandlestickSeries, {
        upColor: rise,
        downColor: fall,
        borderVisible: false,
        wickUpColor: rise,
        wickDownColor: fall,
      });
  }
}

type LinePlot = IndicatorDefinition["series"][number]["style"];

interface Drawn {
  chart: IChartApi;
  /** The prices, drawn as candles, bars, a line or an area. */
  candles: ISeriesApi<SeriesType>;
  priceType: CandleType;
  markers: ISeriesMarkersPluginApi<Time>;
  volume: ISeriesApi<"Histogram"> | null;
  /** One series per line of each computed indicator, by `id/name`. */
  lines: Map<string, { series: ISeriesApi<"Line"> | ISeriesApi<"Histogram">; style: LinePlot }>;
  /** What the tooltip shows under the prices. */
  legend: { key: string; label: string; colour: string; decimals: 0 | 2 | 4 }[];
  priceLine: IPriceLine | null;
  /** The comparison line, once its prices are there. */
  compare: ISeriesApi<"Line"> | null;
  /** The levels of a leveraged position. */
  levels: IPriceLine[];
}

/** Where the chart takes what it shows: the instruments of a cash broker, or the markets of a
 * leveraged one. */
export interface ChartFeed {
  instrument(id: string): Promise<Instrument>;
  data(id: string, unit: Unit, indicators: IndicatorSpec[]): Promise<ChartData>;
}
const CASH: ChartFeed = {
  instrument: (id) => instrumentGet(id),
  data: (id, unit, indicators) => chartData(id, unit, indicators),
};

/** Data on screen, aligned: one time per candle kept. */
interface Shown {
  candles: Candle[];
  times: Time[];
  /** Times after the last candle, for the indicators drawn ahead of it. */
  later: Time[];
  values: Map<string, (number | null)[]>;
  trades: Map<number, ChartData["trades"]>;
}

/** The library wants strictly increasing times, shown as Paris time. */
function align(data: ChartData, unit: Unit): Shown {
  const kept: number[] = [];
  const times: Time[] = [];
  let previous: number | string = isDaily(unit) ? "" : 0;
  data.candles.forEach((candle, index) => {
    if (isDaily(unit)) {
      const day = parisDay(candle.t);
      if (day <= (previous as string)) return;
      previous = day;
      times.push(day);
    } else {
      // An hour is repeated when the clocks go back.
      const local = Math.max(candle.t + parisOffset(candle.t), (previous as number) + 1);
      previous = local;
      times.push(local as UTCTimestamp);
    }
    kept.push(index);
  });
  const candles = kept.map((index) => data.candles[index]);
  const values = new Map<string, (number | null)[]>();
  let ahead = 0;
  for (const indicator of data.indicators) {
    for (const line of indicator.lines) {
      const beyond = line.values.slice(data.candles.length);
      ahead = Math.max(ahead, beyond.length);
      values.set(`${indicator.id}/${line.name}`, [...kept.map((index) => line.values[index]), ...beyond]);
    }
  }
  const later = laterTimes(candles, times, unit, ahead);
  const trades = new Map<number, ChartData["trades"]>();
  for (const trade of data.trades) {
    const index = candleOf(candles, trade.t, unit);
    if (index === null) continue;
    trades.set(index, [...(trades.get(index) ?? []), trade]);
  }
  return { candles, times, later, values, trades };
}

/** The times of the `count` candles to come, as far as the unit tells them. */
function laterTimes(candles: Candle[], times: Time[], unit: Unit, count: number): Time[] {
  const last = times[times.length - 1];
  if (last === undefined) return [];
  const later: Time[] = [];
  if (!isDaily(unit)) {
    const step = { "1m": 60, "5m": 300, "15m": 900 }[unit as string] ?? 3600;
    for (let next = 1; next <= count; next++) later.push(((last as number) + next * step) as UTCTimestamp);
    return later;
  }
  // Only what is traded every day has candles on week-ends.
  const weekends = candles.slice(-30).some((candle) => {
    const day = new Date(`${parisDay(candle.t)}T00:00:00Z`).getUTCDay();
    return day === 0 || day === 6;
  });
  const day = new Date(`${last as string}T00:00:00Z`);
  while (later.length < count) {
    if (unit === "1mo") day.setUTCMonth(day.getUTCMonth() + 1, 1);
    else day.setUTCDate(day.getUTCDate() + (unit === "1w" ? 7 : 1));
    if (unit === "1d" && !weekends && (day.getUTCDay() === 0 || day.getUTCDay() === 6)) continue;
    later.push(day.toISOString().slice(0, 10));
  }
  return later;
}

/** The candle during which an operation happened. */
function candleOf(candles: Candle[], ts: number, unit: Unit): number | null {
  const day = parisDay(ts);
  for (let index = candles.length - 1; index >= 0; index--) {
    // A daily candle starts at the opening: an earlier operation belongs to its day.
    const reached = unit === "1d" ? parisDay(candles[index].t) <= day : candles[index].t <= ts;
    if (reached) return index;
  }
  return null;
}

function node<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className: string,
  text = "",
): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

function dot(colour: string): HTMLElement {
  const mark = node("span", "puce");
  mark.style.background = colour;
  return mark;
}

export function createChartView(onResults: (isin: string, periodEnd?: string) => void) {
  const find = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
  const title = find("#nom");
  const isinLine = find("#isin");
  const badges = find("#badges");
  const priceLine = find("#prix");
  const changeLine = find("#var");
  const places = find<HTMLSelectElement>("#place");
  const units = find("#unites");
  const pills = find("#indic");
  const sourceLine = find("#source");
  const host = find("#graph");

  const follow = node("button", "bascule suivre");
  follow.type = "button";
  follow.hidden = true;
  badges.parentElement!.appendChild(follow);

  const surface = node("div", "surface");
  const empty = node("div", "sans-graphique");
  const emptyText = node("p", "discret");
  /** About the other exchanges, when the one on screen has no candles. */
  const emptyOther = node("p", "discret");
  const switchPlace = node("button", "bascule");
  switchPlace.type = "button";
  const retry = node("button", "bascule", "Rechercher à nouveau les bourses");
  retry.type = "button";
  empty.append(emptyText, emptyOther, switchPlace, retry);
  /** The exchange the button offers. */
  let offered: { source: string; symbol: string } | null = null;
  /** The empty chart whose other exchanges are on screen. */
  let emptyKey = "";
  const tip = node("div", "tip");
  host.append(surface, empty, tip);
  empty.hidden = true;
  /** Under the chart: what the comparison cannot tell. */
  const note = find("#noteComparaison");
  const drawings = createDrawings(host, surface, find("#barreDessin"));

  // The tooltip of a candle opens on a click only. Any press closes it, and that one opens nothing.
  let closedByPress = false;
  document.addEventListener(
    "mousedown",
    () => {
      closedByPress = tip.style.display === "block";
      tip.style.display = "none";
    },
    true,
  );
  surface.addEventListener("wheel", () => (tip.style.display = "none"), { capture: true, passive: true });
  // Before the other listeners, so that Escape closes the tooltip and nothing else.
  document.addEventListener(
    "keydown",
    (event) => {
      if (event.key !== "Escape" || tip.style.display !== "block" || !host.offsetParent) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      tip.style.display = "none";
    },
    true,
  );

  let instrument: Instrument | null = null;
  let wanted: string | null = null;
  let feed = CASH;
  /** What the instrument on screen was asked with: its candles are asked the same way. */
  let onScreen: { id: string; feed: ChartFeed } | null = null;
  /** What keeps the candles of a market from being complete. */
  let note_: string | undefined;
  /** The chart was emptied on purpose: there is nothing to compare. */
  let bare = false;
  /** A price as written for what is on screen: money, or the level of a market. */
  const price = (value: number) => (instrument?.market ? niveau(value) : nombre(value));
  let drawn: Drawn | null = null;
  let drawnKey = "";
  let shown: Shown | null = null;
  /** Results and dividends of the instrument on screen, once read. */
  let events: ChartEvents | null = null;
  const bubbles = createEvenements(
    host,
    () => {
      tip.style.display = "none";
    },
    (periodEnd) => {
      if (instrument) onResults(instrument.isin, periodEnd);
    },
  );

  /** The indicators to draw: the hidden ones only keep their pill. */
  const visible = () => state.indicators.filter((indicator) => !indicator.hidden);

  /** « Résultats et dividendes », which only companies have. */
  const eventsIndicator = () =>
    instrument?.kind === "STOCK"
      ? visible().find((indicator) => indicator.kind === "EVENTS")
      : undefined;
  const fits = (indicator: Indicator) => indicator.kind !== "EVENTS" || instrument?.kind === "STOCK";

  function eventsScene() {
    const indicator = eventsIndicator();
    if (!indicator || !events || !shown) return null;
    return {
      unit: state.unit,
      candles: shown.candles,
      times: shown.times,
      events,
      results: indicator.results !== false,
      dividends: indicator.dividends !== false,
    };
  }

  function drawEvents(): void {
    const scene = eventsScene();
    if (scene && drawn) bubbles.set({ ...scene, chart: drawn.chart });
    else bubbles.clear();
  }

  async function loadEvents(): Promise<void> {
    const current = instrument;
    if (!current || !eventsIndicator()) return;
    const found = await chartEvents(current.isin);
    if (instrument?.isin !== current.isin) return;
    const first = events === null;
    events = found;
    // Arrived after the chart: its end is shown again, unless the user moved away from it.
    const range = drawn?.chart.timeScale().getVisibleLogicalRange();
    const end = shown ? shown.candles.length - 0.5 + shown.later.length : 0;
    if (first && shown && range && Math.abs(range.to - end) < 1) {
      showRecent();
    }
    drawEvents();
  }
  // Only the answer to the latest request is drawn.
  let request = 0;

  /** Currency of the prices of the instrument on screen. */
  let currency: string | undefined;
  /** The last prices read for the comparison; `data` is null when there are none. */
  let compared: { target: string; unit: Unit; data: CompareData | null } | null = null;
  let compareRequest = 0;
  /** The comparison aligned on the candles on screen, and where its line starts. */
  let closes: (number | null)[] = [];
  let comparedFrom: number | null = null;
  let gap: Performances | null = null;

  const compareMenu = createCompareMenu((comparison) => changeComparison(comparison));

  /** The prices of the chosen comparison in the chosen unit, once read. */
  const comparison = () =>
    !instrument?.market && compared?.target === state.compare.target && compared.unit === state.unit
      ? compared
      : null;

  /** A chart is not compared with itself. */
  function itself(data: CompareData): boolean {
    const source = selectedSource();
    return (
      state.compare.target === instrument?.isin ||
      (data.source === source?.source && data.symbol === source.symbol)
    );
  }

  /** Aligns the comparison on the candles, then adds, updates or removes its line. */
  function drawComparison(): void {
    const data = comparison()?.data;
    comparedFrom = null;
    gap = null;
    closes = data && shown && !itself(data) ? closesAt(shown.candles, data.candles, state.unit) : [];
    if (drawn && !closes.length && drawn.compare) {
      drawn.chart.removeSeries(drawn.compare);
      drawn.compare = null;
    }
    if (drawn && closes.length) {
      drawn.compare ??= drawn.chart.addSeries(LineSeries, {
        color: css("--comparaison"),
        lineWidth: 2,
        crosshairMarkerVisible: false,
        // The axis is in the price of the instrument: the scaled value would mislead.
        lastValueVisible: false,
        priceLineVisible: false,
      });
      scaleComparison();
    }
    showComparison();
  }

  /** Both lines start together at the left edge, wherever the chart is moved. */
  function scaleComparison(): void {
    const series = drawn?.compare;
    const data = shown;
    const range = drawn?.chart.timeScale().getVisibleLogicalRange();
    if (!series || !data || !closes.length) return;
    const scaled = rescale(data.candles, closes, range?.from ?? 0);
    gap = scaled && performances(data.candles, closes, scaled.base, range?.to ?? Infinity);
    const base = scaled?.base ?? -1;
    if (base === comparedFrom) return;
    comparedFrom = base;
    series.setData(
      data.times.map((time, index) => {
        const value = scaled?.values[index];
        return value === null || value === undefined ? { time } : { time, value };
      }),
    );
  }

  /** The pill gives both performances over the candles on screen, or why there is no line. */
  function showComparison(): void {
    showCurrencies();
    const text = pills.querySelector<HTMLElement>(".comparaison .ecart");
    if (!text) return;
    const read = comparison();
    // Nothing to compare with when there are no prices to show.
    if (!empty.hidden) text.textContent = "";
    else if (!read) text.textContent = "…";
    else if (!read.data) text.textContent = "indisponible";
    else if (itself(read.data)) text.textContent = "titre affiché";
    else if (!shown) text.textContent = "…";
    else if (!gap) text.textContent = "pas de cours sur la période";
    else {
      text.replaceChildren(
        node("span", sens(gap.other), pct(gap.other)),
        " · titre ",
        node("span", sens(gap.instrument), pct(gap.instrument)),
      );
    }
  }

  function showCurrencies(): void {
    const data = comparison()?.data;
    const other = data?.currency;
    const differ = !!data && !!other && !!currency && other !== currency && !itself(data);
    note.hidden = !differ;
    note.textContent = differ
      ? `Comparaison : cours en ${other} face à des cours en ${currency}, l'écart ne retire pas l'effet du change.`
      : "";
  }

  /** Reads the comparison after the chart, which does not wait for it. */
  async function loadComparison(): Promise<void> {
    const { target } = state.compare;
    const unit = state.unit;
    const ticket = ++compareRequest;
    if (!target || instrument?.market) return;
    let data: CompareData | null = null;
    try {
      data = await compareData(target, unit);
    } catch (error) {
      // Recorded by the core; an older answer stays on screen.
      console.error(error);
      if (comparison()?.data) return;
    }
    if (ticket !== compareRequest) return;
    compared = { target, unit, data };
    drawComparison();
  }

  function changeComparison(chosen: Comparison): void {
    remember("compare", chosen);
    compared = null;
    compareRequest++;
    renderTools();
    drawComparison();
    void loadComparison();
  }

  const menu = createIndicatorMenu(
    () => state.indicators,
    (indicator) => changeIndicators([...state.indicators, indicator]),
    (id) => toggleHidden(id),
    fits,
  );
  const editor = createIndicatorEditor({
    current: () => state.indicators,
    drawn: (indicator) => indicatorColours(state.indicators).get(indicator.id) ?? [],
    change: (next) =>
      changeIndicators(state.indicators.map((other) => (other.id === next.id ? next : other))),
    remove: (id) => changeIndicators(state.indicators.filter((other) => other.id !== id)),
  });
  const candleEditor = createCandleEditor({
    current: () => state.candleStyle,
    drawn: () => ({ up: up(), down: down(), line: curve() }),
    change: changeCandleStyle,
  });
  const styleButton = () => pills.querySelector<HTMLElement>(".style-bougies");
  const pillOf = (id: string) => pills.querySelector<HTMLElement>(`[data-id="${CSS.escape(id)}"]`);

  function selectedSource() {
    if (!instrument) return undefined;
    const chosen = instrument.chosen;
    const listed = instrument.sources.find(
      (s) => s.source === chosen?.source && s.symbol === chosen.symbol,
    );
    if (listed) return listed;
    return chosen ? { ...chosen, label: chosen.symbol, rank: 0 } : instrument.sources[0];
  }

  function showQuote(value?: number, change?: number, session?: string | null): void {
    priceLine.textContent =
      value === undefined
        ? ""
        : instrument?.market
          ? niveau(value)
          : instrument?.insured?.amount
            ? montant(value)
            : eur(value);
    // Nothing quoted today: the move is that of the last session, and is not said as today's.
    changeLine.textContent = change === undefined ? "" : `${pct(change)} ${session ? "· Fermé" : "aujourd'hui"}`;
    changeLine.className = change === undefined ? "num" : `num ${session ? "tres-discret" : sens(change)}`;
  }

  function renderHeader(): void {
    const current = instrument;
    title.textContent = current?.name ?? "";
    const market = current?.market;
    const insured = current?.insured;
    const told = market ?? insured;
    isinLine.textContent = !current ? "" : told ? told.detail : current.kind === "CRYPTO" ? "Crypto-monnaie" : current.isin;
    badges.replaceChildren();
    if (told?.gain) badges.append(node("span", `badge num ${told.tone ?? ""}`, told.gain));
    if (current?.peaEligible) badges.append(node("span", "badge pea", "Éligible PEA"), " ");
    if (current?.heldIn) {
      badges.append(node("span", "badge", `Dans mon ${nomCompte(current.heldIn)}`));
    }
    showQuote(current?.price, current?.dayChangePct, current?.session);
    follow.hidden = !current || !!told;
    follow.textContent = current?.watched ? "★ Ne plus suivre" : "☆ Suivre";
    // The list belongs to the source of the market: without it, nothing can be changed.
    follow.disabled = !listCanChange();
    follow.title = listCanChange() ? "" : NEEDS_CONNECTION;

    const selected = selectedSource();
    const options = (current?.sources ?? []).map((source) => {
      const option = new Option(source.label, `${source.source}|${source.symbol}`);
      option.selected = source === selected;
      return option;
    });
    if (selected && !current?.sources.includes(selected)) {
      options.push(new Option(selected.label, `${selected.source}|${selected.symbol}`, true, true));
    }
    if (current && !insured) options.push(new Option("Rechercher à nouveau les bourses", REFRESH_SOURCES));
    places.replaceChildren(...options);
    places.parentElement!.hidden = !!insured?.own;
    sourceLine.textContent = market
      ? `Graphique : cours d’IG, entre l’achat et la vente. Gains : cours IG.${note_ ? ` ${note_}` : ""}`
      : selected
        ? `Graphique : ${insured?.own ? "" : "cours "}${selected.label}. Gains : ${insured?.prices ?? priceSource()}.`
        : "";
  }

  function renderTools(): void {
    units.querySelectorAll("button").forEach((button) => {
      button.setAttribute("aria-pressed", String(button.dataset.u === state.unit));
    });
    const colours = indicatorColours(state.indicators);
    const list = state.indicators.filter(fits).map((indicator) => {
      const pill = node("button", "pastille");
      pill.type = "button";
      pill.dataset.id = indicator.id;
      pill.setAttribute("aria-pressed", String(!indicator.hidden));
      const colour = colours.get(indicator.id)?.[0];
      if (colour) pill.appendChild(dot(colour));
      pill.append(indicatorLabel(indicator));
      if (isComputed(indicator) || indicator.kind === "EVENTS") {
        pill.title = isComputed(indicator)
          ? "Modifier les réglages et les couleurs"
          : "Choisir ce qui est affiché";
        pill.setAttribute("aria-haspopup", "dialog");
        pill.addEventListener("click", (event) => {
          event.stopPropagation();
          menu.close();
          candleEditor.close();
          compareMenu.close();
          editor.toggle(indicator.id, pillOf);
        });
      }
      const hide = node("span", "oeil");
      hide.setAttribute("role", "img");
      hide.title = indicator.hidden ? "Afficher" : "Masquer";
      hide.setAttribute("aria-label", hide.title);
      hide.appendChild(eye(!!indicator.hidden));
      hide.addEventListener("click", (event) => {
        event.stopPropagation();
        editor.close();
        toggleHidden(indicator.id);
      });
      const cross = node("span", "croix", "×");
      cross.setAttribute("role", "img");
      cross.setAttribute("aria-label", "Retirer");
      cross.title = "Retirer";
      pill.append(hide, cross);
      cross.addEventListener("click", (event) => {
        event.stopPropagation();
        editor.close();
        changeIndicators(state.indicators.filter((other) => other.id !== indicator.id));
      });
      return pill;
    });
    const add = node("button", "ajout", "Ajouter un indicateur");
    add.type = "button";
    add.setAttribute("aria-haspopup", "dialog");
    add.addEventListener("click", (event) => {
      event.stopPropagation();
      editor.close();
      candleEditor.close();
      compareMenu.close();
      menu.open();
    });
    // The comparison: its pill once chosen, else the button that offers it.
    const compare = node("button", state.compare.target ? "pastille comparaison" : "ajout");
    compare.type = "button";
    compare.setAttribute("aria-haspopup", "dialog");
    compare.addEventListener("click", (event) => {
      event.stopPropagation();
      editor.close();
      candleEditor.close();
      menu.close();
      compareMenu.toggle(compare);
    });
    if (state.compare.target) {
      compare.setAttribute("aria-pressed", "true");
      compare.title = "Performances sur la partie affichée. Cliquer pour changer de comparaison.";
      const cross = node("span", "croix", "×");
      cross.setAttribute("role", "img");
      cross.setAttribute("aria-label", "Retirer la comparaison");
      cross.addEventListener("click", (event) => {
        event.stopPropagation();
        compareMenu.close();
        changeComparison({ target: "", name: "" });
      });
      compare.append(
        dot(css("--comparaison")),
        node("span", "nom", state.compare.name),
        node("span", "ecart num"),
        cross,
      );
    } else {
      compare.textContent = "Comparer";
    }
    const style = node("button", "ajout style-bougies", `Prix : ${CANDLE_NAMES[state.candleStyle.type]}`);
    style.type = "button";
    style.title = "Type de graphique et couleurs des bougies";
    style.setAttribute("aria-haspopup", "dialog");
    style.addEventListener("click", (event) => {
      event.stopPropagation();
      editor.close();
      menu.close();
      compareMenu.close();
      candleEditor.toggle(styleButton);
    });
    // A market is not compared: what it would be compared with belongs to another broker.
    pills.replaceChildren(...list, add, ...(instrument?.market || bare ? [] : [compare]), style);
    showComparison();
  }

  function changeCandleStyle(style: CandleStyle): void {
    remember("candleStyle", style);
    renderTools();
    candleEditor.refresh();
    void load(false);
  }

  /** Colour of each line: the user's choice, else the theme's. Averages take theirs in order. */
  function indicatorColours(indicators: Indicator[]): Map<string, string[]> {
    const averages = [css("--mm1"), css("--laiton"), css("--mm2"), css("--texte-2")];
    const colours = new Map<string, string[]>();
    let next = 0;
    for (const indicator of indicators) {
      const definition = definitionOf(indicator);
      if (!definition) continue;
      // The single averages over the prices would all be alike.
      const alike =
        !definition.pane && definition.colours.length === 1 && definition.colours[0].fallback === "--mm1";
      const automatic = alike
        ? [averages[next++ % averages.length]]
        : definition.colours.map((slot) => css(slot.fallback));
      colours.set(
        indicator.id,
        automatic.map((colour, slot) => safeColour(indicator.colors?.[slot]) ?? colour),
      );
    }
    return colours;
  }

  function changeIndicators(indicators: Indicator[]): void {
    remember("indicators", indicators);
    renderTools();
    editor.refresh();
    void load(false);
    void loadEvents().catch(console.error);
  }

  function toggleHidden(id: string): void {
    changeIndicators(
      state.indicators.map((other) =>
        other.id === id ? { ...other, hidden: other.hidden ? undefined : true } : other,
      ),
    );
  }

  function destroy(): void {
    bubbles.clear();
    drawings.detach();
    drawn?.chart.remove();
    drawn = null;
    drawnKey = "";
    shown = null;
    closes = [];
    gap = null;
    note.hidden = true;
    tip.style.display = "none";
  }

  function build(): Drawn {
    const chart = createChart(surface, {
      autoSize: true,
      layout: {
        fontFamily: "'Barlow Semi Condensed', Barlow, sans-serif",
        fontSize: 12,
        panes: { separatorColor: css("--trait") },
      },
      rightPriceScale: { borderVisible: false, minimumWidth: 66 },
      timeScale: {
        borderVisible: false,
        timeVisible: !isDaily(state.unit),
        secondsVisible: false,
        minBarSpacing: 0.01,
      },
      crosshair: { mode: CrosshairMode.Normal },
      localization: { locale: "fr-FR", priceFormatter: (price: number) => figure(price) },
    });
    chart.applyOptions(chartColours(css("--fond")));
    // A line of what Vigie knows has no opening, no high and no low.
    const priceType = instrument?.insured?.own ? "ligne" : state.candleStyle.type;
    const candles = addPrices(chart, priceType);
    const quiet = { lastValueVisible: false, priceLineVisible: false };
    let volume: ISeriesApi<"Histogram"> | null = null;
    if (visible().some((indicator) => indicator.kind === "VOLUME")) {
      volume = chart.addSeries(HistogramSeries, { priceScaleId: "", ...quiet });
      volume.priceScale().applyOptions({ scaleMargins: { top: 0.84, bottom: 0 } });
    }

    const lines: Drawn["lines"] = new Map();
    const legend: Drawn["legend"] = [];
    const colours = indicatorColours(state.indicators);
    let pane = 1;
    for (const indicator of visible()) {
      const definition = definitionOf(indicator);
      if (!definition) continue;
      const own = colours.get(indicator.id) ?? [];
      const width = safeWidth(indicator);
      const label = indicatorLabel(indicator);
      const paneIndex = definition.pane ? pane++ : 0;
      const format =
        definition.decimals === 4
          ? { priceFormat: { type: "price" as const, precision: 4, minMove: 0.0001 } }
          : {};
      // Bars first, so that the lines pass over them.
      const order = [...definition.series].sort(
        (a, b) => Number(b.style === "histogram") - Number(a.style === "histogram"),
      );
      let main: ISeriesApi<"Line"> | ISeriesApi<"Histogram"> | null = null;
      for (const { name, slot, style } of order) {
        const series =
          style === "histogram"
            ? chart.addSeries(HistogramSeries, { ...quiet, ...format }, paneIndex)
            : chart.addSeries(
                LineSeries,
                {
                  color: own[slot],
                  lineWidth: width,
                  crosshairMarkerVisible: false,
                  lineVisible: style !== "points",
                  pointMarkersVisible: style === "points",
                  pointMarkersRadius: width,
                  ...quiet,
                  ...format,
                },
                paneIndex,
              );
        lines.set(`${indicator.id}/${name}`, { series, style });
        if (!main || main.seriesType() === "Histogram") main = series;
      }
      for (const { name, slot, style, legend: called } of definition.series) {
        if (called === null) continue;
        legend.push({
          key: `${indicator.id}/${name}`,
          label: called === "" ? label : definition.pane ? called : `${label} ${called}`,
          colour: style === "histogram" ? css("--texte-3") : own[slot],
          decimals: definition.decimals,
        });
      }
      if (!definition.pane || !main) continue;
      main.applyOptions({ title: label });
      for (const price of definition.levels) {
        main.createPriceLine({
          price,
          color: css("--texte-3"),
          lineWidth: 1,
          lineStyle: LineStyle.Dashed,
          axisLabelVisible: true,
          title: "",
        });
      }
    }
    const panes = chart.panes();
    const each = Math.min(SECONDARY_PANE, SECONDARY_SHARE / Math.max(1, panes.length - 1));
    panes.forEach((current, index) => {
      current.setStretchFactor(index ? each : 1 - each * (panes.length - 1));
    });

    // The library gives no click after a drag: moving the chart opens nothing.
    chart.subscribeClick((event) => {
      if (!closedByPress && !drawings.unselected()) showTip(event.time, event.point);
    });
    bubbles.watch(chart);
    chart.timeScale().subscribeVisibleLogicalRangeChange(() => {
      if (drawn?.chart !== chart || !drawn.compare) return;
      scaleComparison();
      showComparison();
    });
    const markers = createSeriesMarkers(candles, []);
    drawings.attach(chart, candles);
    return { chart, candles, priceType, markers, volume, lines, legend, priceLine: null, compare: null, levels: [] };
  }

  function showTip(time: Time | undefined, point: { x: number; y: number } | undefined): void {
    const data = shown;
    const index = time === undefined || !data ? -1 : data.times.findIndex((t) => sameTime(t, time));
    if (!data || !drawn || !point || index < 0) {
      tip.style.display = "none";
      return;
    }
    const candle = data.candles[index];
    const previous = data.candles[index - 1] ?? candle;
    const change = (candle.c / previous.c - 1) * 100;
    const line = (label: string | Node, value: string | Node) => {
      const row = node("div", "ligne");
      const left = document.createElement("span");
      left.append(label);
      const right = node("span", "num");
      right.append(value);
      row.append(left, right);
      return row;
    };
    // A monthly candle is dated the first of its month, which need not be said.
    let heading = dateFr(parisDay(candle.t)).slice(state.unit === "1mo" ? "1 ".length : 0);
    if (!isDaily(state.unit)) {
      const { hour, minute } = parisParts(candle.t);
      heading += ` ${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}`;
    }
    const close = document.createElement("span");
    close.append(node("b", "", price(candle.c)), " ", node("span", sens(change), pct(change)));
    tip.replaceChildren(
      node("div", "titre", heading),
      line("Ouverture", price(candle.o)),
      line("Plus haut", price(candle.h)),
      line("Plus bas", price(candle.l)),
      line("Clôture", close),
    );
    const otherClose = closes[index];
    const base = comparedFrom === null ? null : closes[comparedFrom];
    if (otherClose && base && comparedFrom !== null && index >= comparedFrom) {
      // Since the point both lines start from.
      const since = (otherClose / base - 1) * 100;
      const label = document.createElement("span");
      label.append(dot(css("--comparaison")), state.compare.name);
      tip.appendChild(line(label, node("span", sens(since), pct(since))));
    }
    for (const entry of drawn.legend) {
      const value = data.values.get(entry.key)?.[index];
      if (value === null || value === undefined) continue;
      const label = document.createElement("span");
      label.append(dot(entry.colour), entry.label);
      tip.appendChild(line(label, figure(value, entry.decimals)));
    }
    if (visible().some((indicator) => indicator.kind === "TRADES")) {
      for (const trade of data.trades.get(index) ?? []) {
        const bought = trade.side === "BUY";
        const row = line(
          node("span", bought ? "hausse" : "baisse", bought ? "Mon achat" : "Ma vente"),
          `${qte(trade.qty)} à ${price(trade.amount / trade.qty)}`,
        );
        row.style.marginTop = "4px";
        tip.appendChild(row);
      }
    }
    tip.style.display = "block";
    const { offsetWidth: width, offsetHeight: height } = tip;
    const left = point.x + 16 + width > host.clientWidth ? point.x - 16 - width : point.x + 16;
    const top = Math.min(Math.max(4, point.y - height / 2), host.clientHeight - height - 4);
    tip.style.left = `${left}px`;
    tip.style.top = `${top}px`;
  }

  function sameTime(left: Time, right: Time): boolean {
    if (typeof left !== "object") {
      if (typeof right !== "object") return left === right;
      const { year, month, day } = right as { year: number; month: number; day: number };
      return left === `${year}-${String(month).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
    }
    return false;
  }

  function fill(data: ChartData, current: Drawn): void {
    const aligned = align(data, state.unit);
    shown = aligned;
    drawings.setCandles(aligned.candles, state.unit);
    if (current.priceType === "ligne" || current.priceType === "aire") {
      (current.candles as ISeriesApi<"Line">).setData(
        aligned.candles.map((c, i) => ({ time: aligned.times[i], value: c.c })),
      );
    } else {
      const drawing = current.priceType === "heikin" ? heikinAshi(aligned.candles) : aligned.candles;
      // Bars take the same data as candles.
      (current.candles as ISeriesApi<"Candlestick">).setData(
        drawing.map((c, i) => ({
          time: aligned.times[i],
          open: c.o,
          high: c.h,
          low: c.l,
          close: c.c,
        })),
      );
    }
    const [rise, fall] = [up(), down()];
    current.volume?.setData(
      aligned.candles.map((c, i) => ({
        time: aligned.times[i],
        value: c.v,
        color: `${c.c >= c.o ? rise : fall}38`,
      })),
    );
    const everyTime = [...aligned.times, ...aligned.later];
    for (const [key, { series, style }] of current.lines) {
      const values = aligned.values.get(key) ?? [];
      series.setData(
        everyTime.slice(0, Math.max(aligned.times.length, values.length)).map((time, i) => {
          const value = values[i];
          if (value === null || value === undefined) return { time };
          if (style === "histogram") return { time, value, color: value >= 0 ? rise : fall };
          // The colour of a point is that of the line leaving it: nothing joins two stretches.
          const next = values[i + 1];
          const ends =
            (style === "broken" && next === null) || (style === "steps" && next !== undefined && next !== value);
          return ends ? { time, value, color: "transparent" } : { time, value };
        }),
      );
    }
    const trades = visible().some((indicator) => indicator.kind === "TRADES");
    const markers: SeriesMarker<Time>[] = [];
    if (trades) {
      for (const [index, list] of [...aligned.trades].sort(([a], [b]) => a - b)) {
        for (const trade of list) {
          const bought = trade.side === "BUY";
          markers.push({
            time: aligned.times[index],
            position: bought ? "belowBar" : "aboveBar",
            shape: bought ? "arrowUp" : "arrowDown",
            color: bought ? rise : fall,
          });
        }
      }
    }
    current.markers.setMarkers(markers);
    if (current.priceLine) current.candles.removePriceLine(current.priceLine);
    current.priceLine =
      trades && data.pru !== undefined
        ? current.candles.createPriceLine({
            price: data.pru,
            color: css("--laiton"),
            lineStyle: LineStyle.Dashed,
            lineWidth: 1,
            title: data.pruConverted ? "Mon prix de revient (converti)" : "Mon prix de revient",
          })
        : null;
    for (const line of current.levels) current.candles.removePriceLine(line);
    current.levels = (data.levels ?? []).map((level) =>
      current.candles.createPriceLine({
        price: level.price,
        color: css(level.colour),
        lineStyle: LineStyle.Dashed,
        lineWidth: 1,
        title: level.title,
      }),
    );
    const last = aligned.candles[aligned.candles.length - 1];
    if (instrument?.market && last) {
      const precision = decimalesNiveau(last.c);
      current.candles.applyOptions({ priceFormat: { type: "price", precision, minMove: 10 ** -precision } });
    }
    // At once, so that its times never differ from those of the candles.
    drawComparison();
  }

  /** Drawn while another page hid the chart: without a width, its range means nothing. */
  let unseen = false;

  /** The last candles, and room on the right for the results to come. */
  function showRecent(): void {
    const data = shown;
    if (!drawn || !data || !data.candles.length) return;
    unseen = host.clientWidth === 0;
    const scene = eventsScene();
    const margin = Math.max(scene ? eventsMargin(scene) : 0, data.later.length);
    drawn.chart.timeScale().applyOptions({ rightOffset: margin - data.later.length });
    drawn.chart.timeScale().setVisibleLogicalRange({
      from: Math.max(data.candles.length - VISIBLE_CANDLES, 0) - 0.5,
      to: data.candles.length - 0.5 + margin,
    });
  }

  function showEmpty(visible: boolean): void {
    empty.hidden = !visible;
    surface.hidden = visible;
  }

  function showNoSource(): void {
    emptyKey = "";
    emptyText.textContent = noChartText();
    emptyOther.hidden = true;
    switchPlace.hidden = true;
    retry.hidden = false;
    showEmpty(true);
  }

  /** A sentence in place of the chart, with nothing to do about it. */
  function say(text: string): void {
    emptyKey = "";
    emptyText.textContent = text;
    emptyOther.hidden = true;
    switchPlace.hidden = true;
    retry.hidden = true;
    showEmpty(true);
  }

  /** Says that the exchange has nothing in this unit, and offers one that has. */
  async function showNoCandles(unit: Unit, failed: boolean, ticket: number): Promise<void> {
    const current = instrument;
    const source = selectedSource();
    if (!current || !source) return;
    const prices = `cours ${IN_UNIT[unit]}`;
    emptyText.textContent = failed
      ? `Les ${prices} sur ${source.label} n'ont pas pu être chargés.`
      : `Pas de ${prices} sur ${source.label}.`;
    retry.hidden = true;
    showEmpty(true);
    showComparison();
    const others = current.sources.some((s) => s.source !== source.source || s.symbol !== source.symbol);
    // Read again, the same empty chart keeps what it says until the new answer.
    const key = [current.isin, source.source, source.symbol, unit].join("|");
    if (key !== emptyKey || !others) {
      emptyKey = key;
      emptyOther.textContent = "Recherche d'une autre place…";
      emptyOther.hidden = !others;
      switchPlace.hidden = true;
    }
    if (!others) return;
    let found: Awaited<ReturnType<typeof chartOtherSource>>;
    try {
      found = await chartOtherSource(current.isin, unit);
    } catch (error) {
      console.error(error);
      if (ticket === request) emptyOther.hidden = true;
      return;
    }
    if (ticket !== request) return;
    offered = found;
    switchPlace.textContent = found ? `Passer sur ${found.label}` : "";
    switchPlace.hidden = !found;
    emptyOther.textContent = "Aucune autre place n'en a pour le moment.";
    emptyOther.hidden = !!found;
  }

  /** `reset` goes back to the last candles; otherwise the zoom is kept. */
  async function load(reset: boolean): Promise<void> {
    const current = instrument;
    const asked = onScreen;
    if (!current || !asked) return;
    const ticket = ++request;
    const unit = state.unit;
    // An amount of the user, day by day.
    if (current.insured?.amount && estDiscret()) {
      destroy();
      say("Courbe masquée en mode discret.");
      return;
    }
    const specs: IndicatorSpec[] = visible().filter(isComputed).map(specOf);
    // Drawn again from scratch when the indicators change: the zoom is taken from the old chart.
    const keptRange = !reset && drawn ? drawn.chart.timeScale().getVisibleLogicalRange() : null;
    // Looking at the end: what is drawn ahead of the last candle must stay in view.
    const atEnd = !!keptRange && !!shown && keptRange.to >= shown.candles.length - 1;
    const keptLater = shown?.later.length ?? 0;
    // Another chart is asked for: what was said of the previous one goes.
    if (reset) showEmpty(false);
    const data = await asked.feed.data(asked.id, unit, specs);
    if (ticket !== request) return;
    if (note_ !== data.note) {
      note_ = data.note;
      renderHeader();
    }
    if (!selectedSource()) {
      destroy();
      showNoSource();
      return;
    }
    if (!data.candles.length) {
      destroy();
      currency = undefined;
      if (current.market) {
        say(
          data.loadFailed
            ? "Les bougies n'ont pas pu être lues chez IG. Vigie réessaie dans une minute."
            : `Pas de cours ${IN_UNIT[unit]} pour ce marché chez IG.`,
        );
      } else if (current.insured?.own) {
        say(isDaily(unit) ? "Aucun cours connu pour l'instant." : "Ce support n'a pas de cours dans la journée : choisis Jour, Semaine ou Mois.");
      } else await showNoCandles(unit, data.loadFailed, ticket);
      return;
    }
    showEmpty(false);
    const source = selectedSource();
    const key = JSON.stringify([current.isin, unit, source?.source, source?.symbol, state.indicators, state.candleStyle]);
    let rebuilt = false;
    if (key !== drawnKey || !drawn) {
      destroy();
      drawn = build();
      drawnKey = key;
      rebuilt = true;
    }
    currency = data.currency;
    fill(data, drawn);
    if (rebuilt && keptRange) {
      const added = atEnd ? shown!.later.length - keptLater : 0;
      drawn.chart.timeScale().setVisibleLogicalRange({ from: keptRange.from, to: keptRange.to + added });
    }
    else if (reset || rebuilt) showRecent();
    drawEvents();
    void loadComparison();
  }

  async function open(id: string, from: ChartFeed = CASH): Promise<void> {
    bare = false;
    wanted = id;
    feed = from;
    const found = await from.instrument(id);
    if (wanted !== id) return;
    const changed = instrument?.isin !== found.isin;
    // Another position of the same market keeps the candles on screen.
    const reload = changed || onScreen?.id !== id;
    instrument = found;
    onScreen = { id, feed: from };
    if (changed) {
      destroy();
      note_ = undefined;
      void drawings.open(found.isin).catch(console.error);
      events = null;
      // The pill of results and dividends depends on the kind of instrument.
      editor.close();
      menu.close();
      compareMenu.close();
      renderTools();
    }
    renderHeader();
    void loadEvents().catch(console.error);
    await load(reload);
  }

  async function refreshSources(): Promise<void> {
    const current = instrument;
    if (!current) return;
    const found = await chartRefreshSources(current.isin);
    if (wanted !== found.isin) return;
    instrument = found;
    renderHeader();
    await load(true);
  }

  units.addEventListener("click", (event) => {
    const unit = (event.target as Element).closest("button")?.dataset.u as Unit | undefined;
    if (!unit) return;
    remember("unit", unit);
    renderTools();
    void load(true);
  });

  places.addEventListener("change", async () => {
    const current = instrument;
    if (!current) return;
    if (places.value === REFRESH_SOURCES) {
      await refreshSources();
      return;
    }
    const [source, symbol] = places.value.split("|");
    await choosePlace(source, symbol);
  });

  async function choosePlace(source: string, symbol: string): Promise<void> {
    const current = instrument;
    if (!current) return;
    await chartChooseSource(current.isin, source, symbol);
    current.chosen = { source, symbol };
    renderHeader();
    await load(true);
  }

  switchPlace.addEventListener("click", () => {
    if (offered) void choosePlace(offered.source, offered.symbol);
  });
  retry.addEventListener("click", () => void refreshSources());

  follow.addEventListener("click", async () => {
    const current = instrument;
    if (!current) return;
    follow.disabled = true;
    try {
      await (current.watched ? watchlistRemove : watchlistAdd)(current.isin);
      current.watched = !current.watched;
      renderHeader();
    } catch (error) {
      // Recorded by the core, and shown by the status indicator.
      console.error(error);
    } finally {
      follow.disabled = !listCanChange();
    }
  });
  onMarketChange(() => renderHeader());

  renderTools();

  return {
    open,
    /** Nothing to show: `text` says why. */
    clear(text: string): void {
      wanted = null;
      onScreen = null;
      instrument = null;
      note_ = undefined;
      bare = true;
      request++;
      destroy();
      renderHeader();
      renderTools();
      say(text);
    },
    /** Escape, Delete, Ctrl+Z and the Alt shortcuts of the drawing tools. */
    drawingKey: drawings.key,
    /** Keeps the same candles on screen while the chart changes size. */
    fit(): void {
      if (unseen) {
        requestAnimationFrame(() => requestAnimationFrame(showRecent));
        return;
      }
      const range = drawn?.chart.timeScale().getVisibleLogicalRange();
      if (!range) return;
      // The chart takes its new size at the next frames.
      requestAnimationFrame(() =>
        requestAnimationFrame(() => drawn?.chart.timeScale().setVisibleLogicalRange(range)),
      );
    },
    /** The theme changed: the chart is built again with its colours. */
    retheme(): void {
      drawnKey = "";
      renderTools();
      void load(false);
    },
    /** Reads the instrument and its chart again, keeping the zoom. */
    async refresh(): Promise<void> {
      if (wanted) await open(wanted, feed);
    },
    eventsUpdated(isin: string): void {
      if (instrument?.isin === isin) void loadEvents().catch(console.error);
    },
    candlesUpdated(isin: string, unit: Unit): void {
      if (instrument?.isin === isin && state.unit === unit) void load(false);
    },
    prices(updates: PriceUpdate[]): void {
      for (const update of updates) {
        // A support follows the prices its value is made of, read with its contract.
        if (instrument?.isin !== update.isin || instrument.insured) continue;
        instrument.price = update.price;
        instrument.dayChangePct = update.dayChangePct;
        instrument.session = update.session ?? undefined;
        showQuote(update.price, update.dayChangePct, update.session);
      }
    },
  };
}
