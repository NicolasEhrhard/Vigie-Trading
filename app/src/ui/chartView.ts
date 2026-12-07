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
  chartEvents,
  chartRefreshSources,
  compareData,
  instrumentGet,
  watchlistAdd,
  watchlistRemove,
  type Candle,
  type ChartData,
  type ChartEvents,
  type CompareData,
  type IndicatorSpec,
  type Instrument,
  type PriceUpdate,
  type Unit,
} from "../api";
import { css, dateFr, eur, nomCompte, nombre, parisDay, parisOffset, parisParts, pct, qte, sens } from "../format";
import { indicatorLabel, isComputed, KINDS, safeColour, safeWidth, specOf } from "../indicatorCatalog";
import { PERIOD_UNIT, remember, state, type CandleStyle, type CandleType, type Comparison, type Indicator, type Period } from "../state";
import { chartColours } from "../theme";
import { CANDLE_NAMES, createCandleEditor } from "./candleEditor";
import { closesAt, performances, rescale, type Performances } from "./comparaison";
import { createCompareMenu } from "./compareMenu";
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
const DAY = 86_400;
/** Periods at which the margin on the right keeps the next results in sight. */
const SHORT_PERIODS: Period[] = ["1J", "5J", "1M", "3M", "6M"];
/** Room for weekends and holidays before calling a history too short. */
const HISTORY_TOLERANCE = 4 * DAY;
const NO_CHART_TEXT =
  "Aucun cours de bourse trouvé pour ce titre. Les gains restent calculés avec les prix Trade Republic.";

const isDaily = (unit: Unit) => unit === "1d" || unit === "1w";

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

interface Drawn {
  chart: IChartApi;
  /** The prices, drawn as candles, bars, a line or an area. */
  candles: ISeriesApi<SeriesType>;
  priceType: CandleType;
  markers: ISeriesMarkersPluginApi<Time>;
  volume: ISeriesApi<"Histogram"> | null;
  /** One series per line of each computed indicator, by `id/name`. */
  lines: Map<string, ISeriesApi<"Line"> | ISeriesApi<"Histogram">>;
  /** What the tooltip shows under the prices. */
  legend: { key: string; label: string; colour: string; decimals: 0 | 2 }[];
  priceLine: IPriceLine | null;
  /** The comparison line, once its prices are there. */
  compare: ISeriesApi<"Line"> | null;
}

/** Data on screen, aligned: one time per candle kept. */
interface Shown {
  candles: Candle[];
  times: Time[];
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
  for (const indicator of data.indicators) {
    for (const line of indicator.lines) {
      values.set(`${indicator.id}/${line.name}`, kept.map((index) => line.values[index]));
    }
  }
  const trades = new Map<number, ChartData["trades"]>();
  for (const trade of data.trades) {
    const index = candleOf(candles, trade.t, unit);
    if (index === null) continue;
    trades.set(index, [...(trades.get(index) ?? []), trade]);
  }
  return { candles, times, values, trades };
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

/** Oldest unix time of a period that ends with the last candle. */
function periodStart(period: Period, candles: Candle[]): number {
  const last = candles[candles.length - 1].t;
  const monthsBack = (months: number) => {
    const date = new Date(last * 1000);
    date.setUTCMonth(date.getUTCMonth() - months);
    return date.getTime() / 1000;
  };
  /** First candle of the n-th trading day counted from the end. */
  const daysBack = (count: number) => {
    const days = new Set<string>();
    let start = last;
    for (let index = candles.length - 1; index >= 0; index--) {
      days.add(parisDay(candles[index].t));
      if (days.size > count) break;
      start = candles[index].t;
    }
    return start;
  };
  switch (period) {
    case "1J":
      return daysBack(1);
    case "5J":
      return daysBack(5);
    case "1M":
      return monthsBack(1);
    case "3M":
      return monthsBack(3);
    case "6M":
      return monthsBack(6);
    case "YTD":
      return Date.UTC(parisParts(last).year, 0, 1) / 1000;
    case "1A":
      return monthsBack(12);
    case "2A":
      return monthsBack(24);
    case "5A":
      return monthsBack(60);
    case "Max":
      return 0;
  }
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

export function createChartView() {
  const find = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
  const title = find("#nom");
  const isinLine = find("#isin");
  const badges = find("#badges");
  const priceLine = find("#prix");
  const changeLine = find("#var");
  const places = find<HTMLSelectElement>("#place");
  const periods = find("#durees");
  const units = find("#unites");
  const pills = find("#indic");
  const sourceLine = find("#source");
  const host = find("#graph");
  const availability = find("#disponible");

  const follow = node("button", "bascule suivre");
  follow.type = "button";
  follow.hidden = true;
  badges.parentElement!.appendChild(follow);

  const surface = node("div", "surface");
  const empty = node("div", "sans-graphique");
  const retry = node("button", "bascule", "Rechercher à nouveau les bourses");
  retry.type = "button";
  empty.append(node("p", "discret", NO_CHART_TEXT), retry);
  const tip = node("div", "tip");
  host.append(surface, empty, tip);
  empty.hidden = true;
  // Under the availability of the history: what the comparison cannot tell.
  const note = node("div", "source");
  note.hidden = true;
  availability.after(note);

  let instrument: Instrument | null = null;
  let wanted: string | null = null;
  let drawn: Drawn | null = null;
  let drawnKey = "";
  let shown: Shown | null = null;
  /** Results and dividends of the instrument on screen, once read. */
  let events: ChartEvents | null = null;
  const bubbles = createEvenements(host, () => {
    tip.style.display = "none";
  });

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
    // Arrived after the chart: the period is shown again, unless the user moved away from it.
    const range = drawn?.chart.timeScale().getVisibleLogicalRange();
    if (first && shown && range && Math.abs(range.to - (shown.candles.length - 0.5)) < 1) {
      showPeriod();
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
    compared?.target === state.compare.target && compared.unit === state.unit ? compared : null;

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
    if (!read) text.textContent = "…";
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
    if (!target) return;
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
    // Asked again while hidden (a moving average of the same period): shown, settings kept.
    (indicator) =>
      state.indicators.some((other) => other.id === indicator.id)
        ? toggleHidden(indicator.id)
        : changeIndicators([...state.indicators, indicator]),
    fits,
  );
  const editor = createIndicatorEditor({
    current: () => state.indicators,
    drawn: (indicator) => indicatorColours(state.indicators).get(indicator.id) ?? [],
    change: (previous, next) =>
      changeIndicators(state.indicators.map((other) => (other.id === previous ? next : other))),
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

  function showQuote(price?: number, change?: number): void {
    priceLine.textContent = price === undefined ? "" : eur(price);
    changeLine.textContent = change === undefined ? "" : `${pct(change)} aujourd'hui`;
    changeLine.className = change === undefined ? "num" : `num ${sens(change)}`;
  }

  function renderHeader(): void {
    const current = instrument;
    title.textContent = current?.name ?? "";
    isinLine.textContent = !current ? "" : current.kind === "CRYPTO" ? "Crypto-monnaie" : current.isin;
    badges.replaceChildren();
    if (current?.peaEligible) badges.append(node("span", "badge pea", "Éligible PEA"), " ");
    if (current?.heldIn) {
      badges.append(node("span", "badge", `Dans mon ${nomCompte(current.heldIn)}`));
    }
    showQuote(current?.price, current?.dayChangePct);
    follow.hidden = !current;
    follow.textContent = current?.watched ? "★ Ne plus suivre" : "☆ Suivre";

    const selected = selectedSource();
    const options = (current?.sources ?? []).map((source) => {
      const option = new Option(source.label, `${source.source}|${source.symbol}`);
      option.selected = source === selected;
      return option;
    });
    if (selected && !current?.sources.includes(selected)) {
      options.push(new Option(selected.label, `${selected.source}|${selected.symbol}`, true, true));
    }
    if (current) options.push(new Option("Rechercher à nouveau les bourses", REFRESH_SOURCES));
    places.replaceChildren(...options);
    sourceLine.textContent = selected
      ? `Graphique : cours ${selected.label}. Gains : prix Trade Republic.`
      : "";
  }

  function renderTools(): void {
    periods.querySelectorAll("button").forEach((button) => {
      button.setAttribute("aria-pressed", String(button.dataset.p === state.period));
    });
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
    add.addEventListener("click", (event) => {
      event.stopPropagation();
      editor.close();
      candleEditor.close();
      compareMenu.close();
      menu.toggle(add);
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
    pills.replaceChildren(...list, add, compare, style);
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
      if (!isComputed(indicator)) continue;
      const automatic =
        indicator.kind === "SMA" || indicator.kind === "EMA"
          ? [averages[next++ % averages.length]]
          : KINDS[indicator.kind].lines.map((line) => css(line.fallback));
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
      localization: { locale: "fr-FR", priceFormatter: (price: number) => nombre(price) },
    });
    chart.applyOptions(chartColours(css("--fond")));
    const priceType = state.candleStyle.type;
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
    const levels = (series: ISeriesApi<"Line">, prices: number[]) => {
      for (const price of prices) {
        series.createPriceLine({
          price,
          color: css("--texte-3"),
          lineWidth: 1,
          lineStyle: LineStyle.Dashed,
          axisLabelVisible: true,
          title: "",
        });
      }
    };
    for (const indicator of visible()) {
      if (!isComputed(indicator)) continue;
      const [colour, other = colour] = colours.get(indicator.id) ?? [];
      const width = safeWidth(indicator);
      const add = (name: string, color: string, paneIndex = 0) => {
        const series = chart.addSeries(
          LineSeries,
          { color, lineWidth: width, crosshairMarkerVisible: false, ...quiet },
          paneIndex,
        );
        lines.set(`${indicator.id}/${name}`, series);
        return series;
      };
      const label = indicatorLabel(indicator);
      if (indicator.kind === "SMA" || indicator.kind === "EMA") {
        add("value", colour);
        legend.push({ key: `${indicator.id}/value`, label, colour, decimals: 2 });
      } else if (indicator.kind === "BOLL") {
        for (const name of ["upper", "middle", "lower"]) add(name, colour);
        legend.push({ key: `${indicator.id}/upper`, label: `${label} haut`, colour, decimals: 2 });
        legend.push({ key: `${indicator.id}/lower`, label: `${label} bas`, colour, decimals: 2 });
      } else if (indicator.kind === "RSI") {
        const series = add("value", colour, pane++);
        series.applyOptions({ title: label });
        levels(series, [30, 70]);
        legend.push({ key: `${indicator.id}/value`, label, colour, decimals: 0 });
      } else if (indicator.kind === "MACD") {
        const index = pane++;
        const histogram = chart.addSeries(HistogramSeries, quiet, index);
        lines.set(`${indicator.id}/histogram`, histogram);
        add("macd", colour, index).applyOptions({ title: "MACD" });
        add("signal", other, index);
        legend.push({ key: `${indicator.id}/macd`, label: "MACD", colour, decimals: 2 });
        legend.push({ key: `${indicator.id}/signal`, label: "Signal", colour: other, decimals: 2 });
      } else if (indicator.kind === "STOCH") {
        const index = pane++;
        const fast = add("k", colour, index);
        fast.applyOptions({ title: label });
        add("d", other, index);
        levels(fast, [20, 80]);
        legend.push({ key: `${indicator.id}/k`, label: "%K", colour, decimals: 0 });
        legend.push({ key: `${indicator.id}/d`, label: "%D", colour: other, decimals: 0 });
      } else if (indicator.kind === "ATR") {
        add("value", colour, pane++).applyOptions({ title: label });
        legend.push({ key: `${indicator.id}/value`, label, colour, decimals: 2 });
      }
    }
    const panes = chart.panes();
    panes.forEach((current, index) => {
      current.setStretchFactor(index ? SECONDARY_PANE : 1 - SECONDARY_PANE * (panes.length - 1));
    });

    chart.subscribeCrosshairMove((event) => {
      showTip(event.time, event.point);
    });
    bubbles.watch(chart);
    chart.timeScale().subscribeVisibleLogicalRangeChange(() => {
      if (drawn?.chart !== chart || !drawn.compare) return;
      scaleComparison();
      showComparison();
    });
    const markers = createSeriesMarkers(candles, []);
    return { chart, candles, priceType, markers, volume, lines, legend, priceLine: null, compare: null };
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
    let heading = dateFr(parisDay(candle.t));
    if (!isDaily(state.unit)) {
      const { hour, minute } = parisParts(candle.t);
      heading += ` ${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}`;
    }
    const close = document.createElement("span");
    close.append(node("b", "", nombre(candle.c)), " ", node("span", sens(change), pct(change)));
    tip.replaceChildren(
      node("div", "titre", heading),
      line("Ouverture", nombre(candle.o)),
      line("Plus haut", nombre(candle.h)),
      line("Plus bas", nombre(candle.l)),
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
      tip.appendChild(line(label, nombre(value, entry.decimals)));
    }
    if (visible().some((indicator) => indicator.kind === "TRADES")) {
      for (const trade of data.trades.get(index) ?? []) {
        const bought = trade.side === "BUY";
        const row = line(
          node("span", bought ? "hausse" : "baisse", bought ? "Mon achat" : "Ma vente"),
          `${qte(trade.qty)} à ${nombre(trade.amount / trade.qty)}`,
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
    for (const [key, series] of current.lines) {
      const values = aligned.values.get(key) ?? [];
      series.setData(
        aligned.times.map((time, i) => {
          const value = values[i];
          if (value === null || value === undefined) return { time };
          if (!key.endsWith("/histogram")) return { time, value };
          return { time, value, color: value >= 0 ? rise : fall };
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
    // At once, so that its times never differ from those of the candles.
    drawComparison();
  }

  function showPeriod(): void {
    const data = shown;
    availability.textContent = "";
    if (!drawn || !data || !data.candles.length) return;
    const start = periodStart(state.period, data.candles);
    const first = data.candles.findIndex((candle) => candle.t >= start - (isDaily(state.unit) ? DAY : 0));
    const scene = SHORT_PERIODS.includes(state.period) ? eventsScene() : null;
    const margin = scene ? eventsMargin(scene) : 0;
    drawn.chart.timeScale().applyOptions({ rightOffset: margin });
    if (state.period === "Max") {
      drawn.chart.timeScale().fitContent();
    } else {
      drawn.chart.timeScale().setVisibleLogicalRange({
        from: Math.max(first, 0) - 0.5,
        to: data.candles.length - 0.5 + margin,
      });
    }
  }

  /** Only the intraday units keep a limited history. */
  function showAvailability(data: ChartData): void {
    availability.textContent = "";
    if (isDaily(state.unit) || !data.candles.length) return;
    const start = periodStart(state.period, data.candles);
    if (data.candles[0].t > start + HISTORY_TOLERANCE) {
      availability.textContent = `Historique disponible : ${data.availableDays} jours`;
    }
  }

  function showEmpty(visible: boolean): void {
    empty.hidden = !visible;
    surface.hidden = visible;
  }

  /** `reset` shows the chosen period again; otherwise the zoom is kept. */
  async function load(reset: boolean): Promise<void> {
    const current = instrument;
    if (!current) return;
    const ticket = ++request;
    const unit = state.unit;
    const specs: IndicatorSpec[] = visible().filter(isComputed).map(specOf);
    // Drawn again from scratch when the indicators change: the zoom is taken from the old chart.
    const keptRange = !reset && drawn ? drawn.chart.timeScale().getVisibleLogicalRange() : null;
    const data = await chartData(current.isin, unit, specs);
    if (ticket !== request) return;
    if (!selectedSource()) {
      destroy();
      availability.textContent = "";
      showEmpty(true);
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
    const wasEmpty = !shown?.candles.length;
    currency = data.currency;
    fill(data, drawn);
    if (rebuilt && keptRange) drawn.chart.timeScale().setVisibleLogicalRange(keptRange);
    else if (reset || rebuilt || wasEmpty) showPeriod();
    drawEvents();
    showAvailability(data);
    void loadComparison();
  }

  async function open(isin: string): Promise<void> {
    wanted = isin;
    const found = await instrumentGet(isin);
    if (wanted !== isin) return;
    const changed = instrument?.isin !== isin;
    instrument = found;
    if (changed) {
      destroy();
      events = null;
      // The pill of results and dividends depends on the kind of instrument.
      editor.close();
      menu.close();
      compareMenu.close();
      renderTools();
    }
    renderHeader();
    void loadEvents().catch(console.error);
    await load(changed);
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

  periods.addEventListener("click", (event) => {
    const period = (event.target as Element).closest("button")?.dataset.p as Period | undefined;
    if (!period) return;
    remember("period", period);
    const sameUnit = state.unit === PERIOD_UNIT[period];
    remember("unit", PERIOD_UNIT[period]);
    renderTools();
    if (sameUnit && drawn && shown) {
      showPeriod();
      void load(false);
    } else {
      void load(true);
    }
  });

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
    await chartChooseSource(current.isin, source, symbol);
    current.chosen = { source, symbol };
    renderHeader();
    await load(true);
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
      follow.disabled = false;
    }
  });

  renderTools();

  return {
    open,
    /** Shows the chosen period again, after the chart changed size. */
    fit(): void {
      // The chart takes its new size at the next frames.
      requestAnimationFrame(() => requestAnimationFrame(showPeriod));
    },
    /** The theme changed: the chart is built again with its colours. */
    retheme(): void {
      drawnKey = "";
      renderTools();
      void load(false);
    },
    /** Reads the instrument and its chart again, keeping the zoom. */
    async refresh(): Promise<void> {
      if (wanted) await open(wanted);
    },
    eventsUpdated(isin: string): void {
      if (instrument?.isin === isin) void loadEvents().catch(console.error);
    },
    candlesUpdated(isin: string, unit: Unit): void {
      if (instrument?.isin === isin && state.unit === unit) void load(false);
    },
    prices(updates: PriceUpdate[]): void {
      for (const update of updates) {
        if (instrument?.isin !== update.isin) continue;
        instrument.price = update.price;
        instrument.dayChangePct = update.dayChangePct;
        showQuote(update.price, update.dayChangePct);
      }
    },
  };
}
