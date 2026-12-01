import {
  AreaSeries,
  BaselineSeries,
  CandlestickSeries,
  ColorType,
  createChart,
  createSeriesMarkers,
  CrosshairMode,
  HistogramSeries,
  LineSeries,
  LineStyle,
  type AutoscaleInfo,
  type DeepPartial,
  type ChartOptions,
  type IChartApi,
  type ISeriesApi,
  type Time,
} from "lightweight-charts";
import type { Bar, Line, Performance, Season } from "../api";
import { css, dateFr, MOIS, nombre, parisDay, pct } from "../format";
import type { FicheChart, FicheRange } from "../state";

/** A daily candle, dated by its Paris day. */
export interface DayBar {
  time: string;
  open: number;
  high: number;
  low: number;
  close: number;
}

export function toDays(daily: Bar[]): DayBar[] {
  return daily.map((bar) => ({
    time: parisDay(bar.t),
    open: bar.o,
    high: bar.h,
    low: bar.l,
    close: bar.c,
  }));
}

/** A line of values aligned with the bars, without its holes. */
function points(bars: DayBar[], values: Line): { time: string; value: number }[] {
  const found: { time: string; value: number }[] = [];
  bars.forEach((bar, index) => {
    const value = values[index];
    if (value !== null && value !== undefined) found.push({ time: bar.time, value });
  });
  return found;
}

/** Last `count` items; the lines are cut like the bars. */
const tail = <T>(items: T[], count: number) => items.slice(Math.max(0, items.length - count));

function baseOptions(
  background: string | null = null,
  extra: DeepPartial<ChartOptions> = {},
): DeepPartial<ChartOptions> {
  return {
    autoSize: true,
    layout: {
      background: { type: ColorType.Solid, color: background ?? "transparent" },
      textColor: css("--texte-2"),
      fontFamily: "'Barlow Semi Condensed', Barlow, sans-serif",
      fontSize: 12,
      attributionLogo: false,
    },
    grid: {
      vertLines: { color: css("--grille") },
      horzLines: { color: css("--grille") },
    },
    rightPriceScale: { borderVisible: false, minimumWidth: 66 },
    timeScale: { borderVisible: false, minBarSpacing: 0.01 },
    crosshair: {
      mode: CrosshairMode.Normal,
      vertLine: { color: css("--texte-3"), style: LineStyle.Dashed },
      horzLine: { color: css("--texte-3"), style: LineStyle.Dashed },
    },
    localization: { locale: "fr-FR", priceFormatter: (price: number) => nombre(price) },
    // The wheel scrolls the page: the buttons of the sheet change the range.
    handleScroll: { mouseWheel: false },
    handleScale: { mouseWheel: false },
    ...extra,
  };
}

const quiet = { priceLineVisible: false, lastValueVisible: false, crosshairMarkerVisible: false };

function node<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text = "",
): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

/** One line of a tooltip: a label, with a colour mark when given, and a value. */
export function tipRow(label: string, value: string, colour?: string): HTMLElement {
  const row = node("div", "ligne");
  const left = node("span");
  if (colour) {
    const mark = node("span", "puce");
    mark.style.background = colour;
    left.append(mark);
  }
  left.append(label);
  row.append(left, node("span", "num", value));
  return row;
}

/** Shows a tooltip next to the crosshair; `lines` gives its content for a day, or null. */
/** The tooltip of each chart, removed with it. */
const tips = new WeakMap<IChartApi, HTMLElement>();

function attachTip(
  host: HTMLElement,
  chart: IChartApi,
  lines: (time: string) => HTMLElement[] | null,
): void {
  host.style.position = "relative";
  const tip = node("div", "tip");
  host.appendChild(tip);
  tips.set(chart, tip);
  chart.subscribeCrosshairMove((event) => {
    const content =
      typeof event.time === "string" && event.point ? lines(event.time) : null;
    if (!content || !event.point) {
      tip.style.display = "none";
      return;
    }
    tip.replaceChildren(...content);
    tip.style.display = "block";
    const width = tip.offsetWidth;
    const left =
      event.point.x + 16 + width > host.clientWidth ? event.point.x - 16 - width : event.point.x + 16;
    tip.style.left = `${Math.max(4, left)}px`;
    tip.style.top = "40px";
  });
}

export interface Drawing {
  remove(): void;
}

function removing(...charts: IChartApi[]): Drawing {
  return {
    remove() {
      for (const chart of charts) {
        tips.get(chart)?.remove();
        chart.remove();
      }
    },
  };
}

/** `YYYY-MM-DD` moved by whole days or months. */
function moved(day: string, change: { days?: number; months?: number }): string {
  const date = new Date(`${day}T00:00:00Z`);
  if (change.months) date.setUTCMonth(date.getUTCMonth() + change.months);
  if (change.days) date.setUTCDate(date.getUTCDate() + change.days);
  return date.toISOString().slice(0, 10);
}

const RANGE_MONTHS: Record<Exclude<FicheRange, "Max">, number> = {
  "1M": -1,
  "3M": -3,
  "6M": -6,
  "1A": -12,
};

export interface MainChart extends Drawing {
  apply(choice: FicheChart): void;
}

/** The big chart of the summary: mountain or candles, two averages, last price and cost. */
export function mainChart(
  host: HTMLElement,
  bars: DayBar[],
  sma50: Line,
  sma200: Line,
  choice: FicheChart,
  cost: number | undefined,
): MainChart {
  const chart = createChart(host, baseOptions());
  const blue = css("--mm1");
  const area = chart.addSeries(AreaSeries, {
    ...quiet,
    lineColor: blue,
    topColor: `${blue}40`,
    bottomColor: `${blue}00`,
    lineWidth: 2,
  });
  const candles = chart.addSeries(CandlestickSeries, {
    ...quiet,
    upColor: css("--hausse"),
    downColor: css("--baisse"),
    borderVisible: false,
    wickUpColor: css("--hausse"),
    wickDownColor: css("--baisse"),
  });
  const average50 = chart.addSeries(LineSeries, { ...quiet, color: css("--laiton"), lineWidth: 2 });
  const average200 = chart.addSeries(LineSeries, { ...quiet, color: css("--mm2"), lineWidth: 2 });
  area.setData(bars.map((bar) => ({ time: bar.time, value: bar.close })));
  candles.setData(bars);
  average50.setData(points(bars, sma50));
  average200.setData(points(bars, sma200));

  const last = bars[bars.length - 1];
  const previous = bars[bars.length - 2] ?? last;
  for (const series of [area, candles]) {
    series.createPriceLine({
      price: last.close,
      color: last.close >= previous.close ? css("--hausse") : css("--baisse"),
      lineWidth: 1,
      lineStyle: LineStyle.Dashed,
      axisLabelVisible: true,
      title: "",
    });
    if (cost !== undefined) {
      series.createPriceLine({
        price: cost,
        color: css("--laiton"),
        lineWidth: 1,
        lineStyle: LineStyle.Dashed,
        axisLabelVisible: true,
        title: "Mon prix de revient",
      });
    }
  }

  let current = choice;
  const index = new Map(bars.map((bar, position) => [bar.time, position]));
  attachTip(host, chart, (time) => {
    const position = index.get(time);
    if (position === undefined) return null;
    const rows = [node("div", "titre", dateFr(time)), tipRow("Clôture", nombre(bars[position].close))];
    const first = sma50[position];
    const second = sma200[position];
    if (current.sma50 && first !== null && first !== undefined) {
      rows.push(tipRow("MM50", nombre(first), css("--laiton")));
    }
    if (current.sma200 && second !== null && second !== undefined) {
      rows.push(tipRow("MM200", nombre(second), css("--mm2")));
    }
    return rows;
  });

  function apply(next: FicheChart): void {
    current = next;
    area.applyOptions({ visible: next.type === "aire" });
    candles.applyOptions({ visible: next.type === "bougies" });
    average50.applyOptions({ visible: next.sma50 });
    average200.applyOptions({ visible: next.sma200 });
    const from =
      next.range === "Max" ? null : moved(last.time, { months: RANGE_MONTHS[next.range] });
    if (from === null || from <= bars[0].time) chart.timeScale().fitContent();
    else chart.timeScale().setVisibleRange({ from, to: last.time });
  }
  apply(choice);
  return { ...removing(chart), apply };
}

export interface Level {
  price: number;
  title: string;
  colour: string;
  /** Drawn thicker and without dashes. */
  strong?: boolean;
}

/** Candles of the last sessions with a line for each level. */
export function levelsChart(host: HTMLElement, bars: DayBar[], levels: Level[]): Drawing {
  const chart = createChart(host, baseOptions());
  const series = chart.addSeries(CandlestickSeries, {
    lastValueVisible: false,
    priceLineVisible: false,
    upColor: css("--hausse"),
    downColor: css("--baisse"),
    borderVisible: false,
    wickUpColor: css("--hausse"),
    wickDownColor: css("--baisse"),
    // The lines count in the scale, so that none is out of sight.
    autoscaleInfoProvider: (base: () => AutoscaleInfo | null) => {
      const found = base();
      if (!found?.priceRange) return found;
      const prices = levels.map((level) => level.price);
      return {
        ...found,
        priceRange: {
          minValue: Math.min(found.priceRange.minValue, ...prices),
          maxValue: Math.max(found.priceRange.maxValue, ...prices),
        },
      };
    },
  });
  series.setData(bars);
  for (const level of levels) {
    series.createPriceLine({
      price: level.price,
      color: level.colour,
      lineWidth: level.strong ? 2 : 1,
      lineStyle: level.strong ? LineStyle.Solid : LineStyle.Dashed,
      axisLabelVisible: true,
      title: level.title,
    });
  }
  chart.timeScale().fitContent();
  return removing(chart);
}

/** A year of candles with the two averages. */
export function coursesChart(
  host: HTMLElement,
  bars: DayBar[],
  sma50: Line,
  sma200: Line,
): Drawing {
  const chart = createChart(host, baseOptions());
  const candles = chart.addSeries(CandlestickSeries, {
    lastValueVisible: false,
    priceLineVisible: false,
    upColor: css("--hausse"),
    downColor: css("--baisse"),
    borderVisible: false,
    wickUpColor: css("--hausse"),
    wickDownColor: css("--baisse"),
  });
  const average50 = chart.addSeries(LineSeries, { ...quiet, color: css("--laiton"), lineWidth: 2 });
  const average200 = chart.addSeries(LineSeries, { ...quiet, color: css("--mm2"), lineWidth: 2 });
  candles.setData(bars);
  average50.setData(points(bars, sma50));
  average200.setData(points(bars, sma200));
  const last = bars[bars.length - 1];
  const previous = bars[bars.length - 2] ?? last;
  candles.createPriceLine({
    price: last.close,
    color: last.close >= previous.close ? css("--hausse") : css("--baisse"),
    lineWidth: 1,
    lineStyle: LineStyle.Dashed,
    axisLabelVisible: true,
    title: "",
  });
  const index = new Map(bars.map((bar, position) => [bar.time, position]));
  attachTip(host, chart, (time) => {
    const position = index.get(time);
    if (position === undefined) return null;
    const bar = bars[position];
    const rows = [
      node("div", "titre", dateFr(time)),
      tipRow("Ouverture", nombre(bar.open)),
      tipRow("Plus haut", nombre(bar.high)),
      tipRow("Plus bas", nombre(bar.low)),
      tipRow("Clôture", nombre(bar.close)),
    ];
    const first = sma50[position];
    const second = sma200[position];
    if (first !== null && first !== undefined) rows.push(tipRow("MM50", nombre(first), css("--laiton")));
    if (second !== null && second !== undefined) rows.push(tipRow("MM200", nombre(second), css("--mm2")));
    return rows;
  });
  chart.timeScale().fitContent();
  return removing(chart);
}

/** The small curve of a card of the Performances section, without axes. */
export function miniChart(host: HTMLElement, card: Performance): Drawing {
  const colour = (card.pct ?? 0) >= 0 ? css("--hausse") : css("--baisse");
  const chart = createChart(host, {
    ...baseOptions(),
    grid: { vertLines: { visible: false }, horzLines: { visible: false } },
    rightPriceScale: { visible: false, scaleMargins: { top: 0.12, bottom: 0.12 } },
    leftPriceScale: { visible: false },
    timeScale: { visible: false },
    crosshair: { mode: CrosshairMode.Hidden },
    handleScroll: false,
    handleScale: false,
  });
  const series = chart.addSeries(AreaSeries, {
    ...quiet,
    lineColor: colour,
    topColor: `${colour}44`,
    bottomColor: `${colour}02`,
    lineWidth: 2,
  });
  series.setData(card.closes.map((point) => ({ time: point.t, value: point.c })));
  if (card.startClose !== undefined) {
    series.createPriceLine({
      price: card.startClose,
      color: css("--texte-3"),
      lineWidth: 1,
      lineStyle: LineStyle.Dashed,
      axisLabelVisible: false,
      title: "",
    });
  }
  chart.timeScale().fitContent();
  return removing(chart);
}

export interface MomentumHosts {
  macd: HTMLElement;
  rsi: HTMLElement;
  stochastic: HTMLElement;
}

export interface MomentumData {
  bars: DayBar[];
  macd: { macd: Line; signal: Line; histogram: Line };
  rsi: Line;
  stoch: { k: Line; d: Line };
}

const MOMENTUM_BARS = 130;

/** Gradient zones beyond two thresholds of an oscillator that goes from 0 to 100. */
function zones(chart: IChartApi, times: string[], high: number, low: number): void {
  const bad = css("--baisse");
  const good = css("--hausse");
  const clear = "rgba(0,0,0,0)";
  const style = { ...quiet, topLineColor: clear, bottomLineColor: clear, lineWidth: 1 as const };
  const over = chart.addSeries(BaselineSeries, {
    ...style,
    baseValue: { type: "price", price: high },
    topFillColor1: `${bad}55`,
    topFillColor2: `${bad}08`,
    bottomFillColor1: clear,
    bottomFillColor2: clear,
  });
  over.setData(times.map((time) => ({ time, value: 100 })));
  const under = chart.addSeries(BaselineSeries, {
    ...style,
    baseValue: { type: "price", price: low },
    topFillColor1: clear,
    topFillColor2: clear,
    bottomFillColor1: `${good}08`,
    bottomFillColor2: `${good}55`,
  });
  under.setData(times.map((time) => ({ time, value: 0 })));
}

function levelLine(series: ISeriesApi<"Line">, price: number, colour: string): void {
  series.createPriceLine({
    price,
    color: colour,
    lineWidth: 1,
    lineStyle: LineStyle.Dashed,
    axisLabelVisible: true,
    title: "",
  });
}

/** MACD, RSI and stochastic over the last sessions, on one time axis. */
export function momentumCharts(hosts: MomentumHosts, data: MomentumData): Drawing {
  const bars = tail(data.bars, MOMENTUM_BARS);
  const offset = data.bars.length - bars.length;
  const cut = (line: Line): Line => line.slice(offset);
  const times = bars.map((bar) => bar.time);
  const withAxis = (visible: boolean) =>
    baseOptions(null, {
      timeScale: { borderVisible: false, visible },
      rightPriceScale: {
        borderVisible: false,
        minimumWidth: 66,
        scaleMargins: { top: 0.08, bottom: 0.08 },
      },
    });
  const blue = css("--mm1");
  const brass = css("--laiton");

  const macdChart = createChart(hosts.macd, withAxis(false));
  const histogram = macdChart.addSeries(HistogramSeries, { ...quiet });
  const macdArea = macdChart.addSeries(AreaSeries, {
    ...quiet,
    lineColor: blue,
    topColor: `${blue}33`,
    bottomColor: `${blue}00`,
    lineWidth: 2,
  });
  const signal = macdChart.addSeries(LineSeries, { ...quiet, color: brass, lineWidth: 1 });
  histogram.setData(
    points(bars, cut(data.macd.histogram)).map((point) => ({
      ...point,
      color: `${point.value >= 0 ? css("--hausse") : css("--baisse")}aa`,
    })),
  );
  macdArea.setData(points(bars, cut(data.macd.macd)));
  signal.setData(points(bars, cut(data.macd.signal)));
  histogram.createPriceLine({
    price: 0,
    color: css("--texte-3"),
    lineWidth: 1,
    lineStyle: LineStyle.Solid,
    axisLabelVisible: false,
    title: "",
  });

  const fixed = { autoscaleInfoProvider: () => ({ priceRange: { minValue: 0, maxValue: 100 } }) };
  const rsiChart = createChart(hosts.rsi, withAxis(false));
  zones(rsiChart, times, 70, 30);
  const rsi = rsiChart.addSeries(LineSeries, {
    priceLineVisible: false,
    crosshairMarkerVisible: false,
    color: blue,
    lineWidth: 2,
    ...fixed,
  });
  rsi.setData(points(bars, cut(data.rsi)));
  levelLine(rsi, 70, css("--baisse"));
  levelLine(rsi, 30, css("--hausse"));

  const stochasticChart = createChart(hosts.stochastic, withAxis(true));
  zones(stochasticChart, times, 80, 20);
  const k = stochasticChart.addSeries(LineSeries, {
    priceLineVisible: false,
    crosshairMarkerVisible: false,
    color: blue,
    lineWidth: 2,
    ...fixed,
  });
  const d = stochasticChart.addSeries(LineSeries, { ...quiet, color: brass, lineWidth: 1 });
  k.setData(points(bars, cut(data.stoch.k)));
  d.setData(points(bars, cut(data.stoch.d)));
  levelLine(k, 80, css("--baisse"));
  levelLine(k, 20, css("--hausse"));

  // The three charts share the same bars: moving one moves the others.
  const charts = [macdChart, rsiChart, stochasticChart];
  let syncing = false;
  for (const chart of charts) {
    chart.timeScale().subscribeVisibleLogicalRangeChange((range) => {
      if (syncing || !range) return;
      syncing = true;
      for (const other of charts) {
        if (other !== chart) other.timeScale().setVisibleLogicalRange(range);
      }
      syncing = false;
    });
    chart.timeScale().fitContent();
  }
  const index = new Map(bars.map((bar, position) => [bar.time, position]));
  const full = (line: Line, time: string) => {
    const position = index.get(time);
    return position === undefined ? null : (line.slice(offset)[position] ?? null);
  };
  attachTip(hosts.macd, macdChart, (time) => {
    const value = full(data.macd.macd, time);
    const other = full(data.macd.signal, time);
    if (value === null) return null;
    const rows = [node("div", "titre", dateFr(time)), tipRow("MACD", nombre(value), blue)];
    if (other !== null) rows.push(tipRow("Signal", nombre(other), brass));
    return rows;
  });
  attachTip(hosts.rsi, rsiChart, (time) => {
    const value = full(data.rsi, time);
    return value === null
      ? null
      : [node("div", "titre", dateFr(time)), tipRow("RSI", nombre(value, 0), blue)];
  });
  attachTip(hosts.stochastic, stochasticChart, (time) => {
    const fast = full(data.stoch.k, time);
    const slow = full(data.stoch.d, time);
    if (fast === null) return null;
    const rows = [node("div", "titre", dateFr(time)), tipRow("%K", nombre(fast, 0), blue)];
    if (slow !== null) rows.push(tipRow("%D", nombre(slow, 0), brass));
    return rows;
  });
  return removing(...charts);
}

export interface SeasonHosts {
  path: HTMLElement;
  months: HTMLElement;
  years: HTMLElement;
}

/** Month names instead of dates on a time axis of twelve bars. */
function labels(format: (time: Time) => string): DeepPartial<ChartOptions> {
  return {
    timeScale: {
      borderVisible: false,
      fixLeftEdge: true,
      fixRightEdge: true,
      tickMarkFormatter: (time: Time) => format(time),
    },
  };
}

const percent = (value: number) => pct(value);

/** The average path of the window, the average of each month and each year. */
export function seasonCharts(hosts: SeasonHosts, season: Season, today: string): Drawing {
  // The cards of the section are on the colour of the panels.
  const panel = css("--panneau");
  const blue = css("--mm1");
  const pathChart = createChart(hosts.path, {
    ...baseOptions(panel, { localization: { locale: "fr-FR", priceFormatter: percent } }),
    grid: { vertLines: { visible: false }, horzLines: { visible: false } },
  });
  const days = season.path.map((point) => ({ ...point, time: moved(today, { days: point.k }) }));
  // The band is the area up to the 75th percentile, with the area up to the 25th above it.
  const upper = pathChart.addSeries(AreaSeries, {
    ...quiet,
    lineVisible: false,
    topColor: `${blue}33`,
    bottomColor: `${blue}33`,
  });
  const lower = pathChart.addSeries(AreaSeries, {
    ...quiet,
    lineVisible: false,
    topColor: panel,
    bottomColor: panel,
  });
  const mean = pathChart.addSeries(LineSeries, { ...quiet, color: css("--texte"), lineWidth: 2 });
  upper.setData(days.map((point) => ({ time: point.time, value: point.p75 })));
  lower.setData(days.map((point) => ({ time: point.time, value: point.p25 })));
  mean.setData(days.map((point) => ({ time: point.time, value: point.mean })));
  mean.createPriceLine({
    price: 0,
    color: css("--texte-3"),
    lineWidth: 1,
    lineStyle: LineStyle.Solid,
    axisLabelVisible: false,
    title: "",
  });
  pathChart.timeScale().fitContent();
  const byDay = new Map(days.map((point) => [point.time, point]));
  attachTip(hosts.path, pathChart, (time) => {
    const point = byDay.get(time);
    if (!point) return null;
    return [
      node("div", "titre", dateFr(time)),
      tipRow("Moyenne", pct(point.mean)),
      tipRow("25e centile", pct(point.p25)),
      tipRow("75e centile", pct(point.p75)),
    ];
  });

  const bar = (value: number, strength = "") =>
    `${value >= 0 ? css("--hausse") : css("--baisse")}${strength}`;
  const monthsChart = createChart(hosts.months, {
    ...baseOptions(panel, {
      ...labels((time) => MOIS[Number(String(time).slice(5, 7)) - 1] ?? ""),
      localization: { locale: "fr-FR", priceFormatter: percent },
    }),
  });
  const monthly = monthsChart.addSeries(HistogramSeries, { ...quiet });
  const known = season.months.filter((month) => month.pct !== undefined);
  monthly.setData(
    known.map((month) => ({
      time: `2025-${String(month.month).padStart(2, "0")}-01`,
      value: month.pct as number,
      color: bar(month.pct as number),
    })),
  );
  monthly.createPriceLine({
    price: 0,
    color: css("--texte-3"),
    lineWidth: 1,
    lineStyle: LineStyle.Solid,
    axisLabelVisible: false,
    title: "",
  });
  monthsChart.timeScale().fitContent();
  const monthNames = new Map(
    known.map((month) => [`2025-${String(month.month).padStart(2, "0")}-01`, month]),
  );
  attachTip(hosts.months, monthsChart, (time) => {
    const month = monthNames.get(time);
    return month?.pct === undefined
      ? null
      : [tipRow(MOIS[month.month - 1], pct(month.pct))];
  });

  const yearsChart = createChart(hosts.years, {
    ...baseOptions(panel, {
      ...labels((time) => String(time).slice(0, 4)),
      localization: { locale: "fr-FR", priceFormatter: percent },
    }),
  });
  const yearly = yearsChart.addSeries(HistogramSeries, { ...quiet });
  const recent = season.years.length - 10;
  yearly.setData(
    season.years.map((year, position) => ({
      time: `${year.year}-01-01`,
      value: year.pct,
      // The ten latest years in full colour, the others at 40 %.
      color: bar(year.pct, position >= recent ? "" : "66"),
    })),
  );
  yearly.createPriceLine({
    price: 0,
    color: css("--texte-3"),
    lineWidth: 1,
    lineStyle: LineStyle.Solid,
    axisLabelVisible: false,
    title: "",
  });
  yearsChart.timeScale().fitContent();
  const byYear = new Map(season.years.map((year) => [`${year.year}-01-01`, year]));
  attachTip(hosts.years, yearsChart, (time) => {
    const year = byYear.get(time);
    return year ? [tipRow(String(year.year), pct(year.pct))] : null;
  });
  return removing(pathChart, monthsChart, yearsChart);
}

/** A line of the figure or the movement of Fibonacci published by Claude. */
export interface Segment {
  date1: string;
  prix1: number;
  date2: string;
  prix2: number;
}

const FIGURE_BARS = 150;
const FIGURE_EXTENSION = 8;
const FIBO_LEAD_BARS = 12;
const FIBO_LEVELS = [0, 23.6, 38.2, 50, 61.8, 78.6, 100];
const FIBO_BOLD = [38.2, 50, 61.8];

const isSession = (day: string) => new Date(`${day}T00:00:00Z`).getUTCDay() % 6 !== 0;

/** Number of sessions (weekdays) from `from` to `to`; negative when `to` is before. */
function weekdays(from: string, to: string): number {
  if (from === to) return 0;
  const forward = to > from;
  const [low, high] = forward ? [from, to] : [to, from];
  let count = 0;
  for (let day = moved(low, { days: 1 }); day <= high; day = moved(day, { days: 1 })) {
    if (isSession(day)) count += 1;
  }
  return forward ? count : -count;
}

/** The day `count` sessions after `from`. */
function sessionsAfter(from: string, count: number): string {
  let day = from;
  let left = count;
  while (left > 0) {
    day = moved(day, { days: 1 });
    if (isSession(day)) left -= 1;
  }
  return day;
}

/** Round marks on a hidden line of points, without any text. */
function contactMarks(chart: IChartApi, points: { time: string; price: number }[], colour: string): void {
  const sorted = [...new Map(points.map((point) => [point.time, point])).values()].sort((a, b) =>
    a.time < b.time ? -1 : 1,
  );
  if (!sorted.length) return;
  const series = chart.addSeries(LineSeries, {
    ...quiet,
    lineVisible: false,
    pointMarkersVisible: false,
  });
  series.setData(sorted.map((point) => ({ time: point.time, value: point.price })));
  createSeriesMarkers(
    series,
    sorted.map((point) => ({
      time: point.time,
      position: "inBar" as const,
      shape: "circle" as const,
      color: colour,
      size: 1,
    })),
  );
}

/** The mountain of the last sessions, the lines of the figure extended and the contacts. */
export function figureChart(
  host: HTMLElement,
  allBars: DayBar[],
  lines: Segment[],
  contacts: { date: string; prix: number }[],
  last: number | undefined,
): Drawing {
  const bars = tail(allBars, FIGURE_BARS);
  const chart = createChart(host, baseOptions());
  const blue = css("--mm1");
  const area = chart.addSeries(AreaSeries, {
    ...quiet,
    lineColor: blue,
    topColor: `${blue}40`,
    bottomColor: `${blue}00`,
    lineWidth: 2,
  });
  area.setData(bars.map((bar) => ({ time: bar.time, value: bar.close })));
  if (last !== undefined) {
    area.createPriceLine({
      price: last,
      color: css("--hausse"),
      lineWidth: 1,
      lineStyle: LineStyle.Dashed,
      axisLabelVisible: true,
      title: "",
    });
  }
  const first = bars[0].time;
  const end = sessionsAfter(bars[bars.length - 1].time, FIGURE_EXTENSION);
  for (const line of lines) {
    const [from, to] =
      line.date1 <= line.date2
        ? [
            { day: line.date1, price: line.prix1 },
            { day: line.date2, price: line.prix2 },
          ]
        : [
            { day: line.date2, price: line.prix2 },
            { day: line.date1, price: line.prix1 },
          ];
    const gap = weekdays(from.day, to.day);
    if (gap === 0) continue;
    const slope = (to.price - from.price) / gap;
    // A line that starts before the chart starts on its first bar.
    const start = from.day < first ? first : from.day;
    const startPrice = from.price + slope * weekdays(from.day, start);
    const series = chart.addSeries(LineSeries, { ...quiet, color: css("--laiton"), lineWidth: 2 });
    series.setData([
      { time: start, value: startPrice },
      { time: end, value: from.price + slope * weekdays(from.day, end) },
    ]);
  }
  contactMarks(
    chart,
    contacts.filter((point) => point.date >= first).map((point) => ({ time: point.date, price: point.prix })),
    css("--laiton"),
  );
  chart.timeScale().fitContent();
  return removing(chart);
}

/** The retracements of a movement, with the zone 50 to 61.8 % shaded. */
export function fiboChart(host: HTMLElement, allBars: DayBar[], move: Segment): Drawing {
  const startDay = move.date1 <= move.date2 ? move.date1 : move.date2;
  const found = allBars.findIndex((bar) => bar.time >= startDay);
  const bars = allBars.slice(Math.max(0, (found < 0 ? allBars.length - 1 : found) - FIBO_LEAD_BARS));
  const levelPrice = (percent: number) => move.prix2 + (move.prix1 - move.prix2) * (percent / 100);
  const prices = FIBO_LEVELS.map(levelPrice);
  const chart = createChart(host, baseOptions());
  const blue = css("--mm1");
  const brass = css("--laiton");
  const area = chart.addSeries(AreaSeries, {
    ...quiet,
    lineColor: blue,
    topColor: `${blue}40`,
    bottomColor: `${blue}00`,
    lineWidth: 2,
    // The levels count in the scale, so that none is out of sight.
    autoscaleInfoProvider: (base: () => AutoscaleInfo | null) => {
      const range = base();
      if (!range?.priceRange) return range;
      return {
        ...range,
        priceRange: {
          minValue: Math.min(range.priceRange.minValue, ...prices),
          maxValue: Math.max(range.priceRange.maxValue, ...prices),
        },
      };
    },
  });
  area.setData(bars.map((bar) => ({ time: bar.time, value: bar.close })));

  const clear = "rgba(0,0,0,0)";
  const zone = chart.addSeries(BaselineSeries, {
    ...quiet,
    baseValue: { type: "price", price: levelPrice(50) },
    topFillColor1: `${brass}33`,
    topFillColor2: `${brass}33`,
    bottomFillColor1: `${brass}33`,
    bottomFillColor2: `${brass}33`,
    topLineColor: clear,
    bottomLineColor: clear,
    lineWidth: 1,
  });
  zone.setData(bars.map((bar) => ({ time: bar.time, value: levelPrice(61.8) })));

  FIBO_LEVELS.forEach((percent, index) => {
    const bold = FIBO_BOLD.includes(percent);
    area.createPriceLine({
      price: prices[index],
      color: bold ? brass : css("--texte-3"),
      lineWidth: bold ? 2 : 1,
      lineStyle: LineStyle.Solid,
      axisLabelVisible: true,
      title: `${String(percent).replace(".", ",")} %`,
    });
  });
  contactMarks(
    chart,
    [
      { time: move.date1, price: move.prix1 },
      { time: move.date2, price: move.prix2 },
    ].filter((point) => point.time >= bars[0].time),
    blue,
  );
  chart.timeScale().fitContent();
  return removing(chart);
}
