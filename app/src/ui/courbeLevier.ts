// The curve of one leveraged account, as in the Bilan: what it was worth, the money put in, and
// what that same money would be worth on an index, without leverage.
import {
  AreaSeries,
  createChart,
  LineSeries,
  LineStyle,
  LineType,
  type IChartApi,
  type ISeriesApi,
} from "lightweight-charts";
import { leverageCurve, type LeverageCurve, type LeverageHistoryAccount } from "../api";
import { dateFr, nombre, sensPerso } from "../format";
import { BILAN_BENCHMARKS, BILAN_RANGES, remember, state, type BilanBenchmark, type BilanRange } from "../state";
import { chartColours } from "../theme";
import { dayText, dayTime, dot } from "./bilanView";
import { money, node } from "./connexions/levier";

const DAY_MS = 86_400_000;
const RANGE_DAYS: Record<string, number> = { "1M": 31, "3M": 92, "1A": 365 };
const INDEX_NAMES: Record<BilanBenchmark, string> = { NONE: "Aucun", MSCI_WORLD: "MSCI World", SP500: "S&P 500", CAC40: "CAC 40" };
const css = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

export function createCourbe() {
  const element = node("div", "courbe-levier");
  const controls = node("div", "reglages");
  const ranges = node("div", "segments");
  const compare = node("select");
  const legend = node("div", "legende");
  const host = node("div", "zone-courbe");
  let chart: IChartApi | null = null;
  let series: { value: ISeriesApi<"Area">; invested: ISeriesApi<"Line">; index: ISeriesApi<"Line"> };
  let data: LeverageCurve | null = null;
  let currency = "EUR";
  /** What is drawn, or asked for: a late answer for another is dropped. */
  let asked = "";
  let wanted: { connection: string; account: LeverageHistoryAccount } | null = null;

  for (const range of BILAN_RANGES) {
    const button = node("button", "", range);
    button.type = "button";
    button.dataset.d = range;
    button.addEventListener("click", () => {
      remember("bilanRange", range as BilanRange);
      applyRange();
    });
    ranges.append(button);
  }
  for (const key of BILAN_BENCHMARKS) {
    const option = node("option", "", INDEX_NAMES[key]);
    option.value = key;
    compare.append(option);
  }
  compare.addEventListener("change", () => {
    remember("bilanBenchmark", compare.value as BilanBenchmark);
    if (wanted) show(wanted.connection, wanted.account);
  });
  const label = node("label", "", "Comparer avec");
  label.append(compare);
  controls.append(ranges, label);
  element.append(controls, legend, host);

  /** The axis of the amounts; the whole chart is hidden in discreet mode. */
  const axis = (price: number) => `${nombre(price, 0)} ${currency === "EUR" ? "€" : currency}`;

  function build(): void {
    chart = createChart(host, {
      autoSize: true,
      layout: { fontFamily: "'Barlow Semi Condensed', Barlow, sans-serif", fontSize: 12, attributionLogo: false },
      rightPriceScale: { borderVisible: false, minimumWidth: 66 },
      timeScale: { borderVisible: false, minBarSpacing: 0.01 },
      localization: { locale: "fr-FR", priceFormatter: axis },
    });
    chart.applyOptions(chartColours(css("--fond")));
    const quiet = { priceLineVisible: false, lastValueVisible: false };
    const colour = css("--mm1");
    series = {
      value: chart.addSeries(AreaSeries, { ...quiet, lineColor: colour, topColor: `${colour}40`, bottomColor: `${colour}00`, lineWidth: 2 }),
      invested: chart.addSeries(LineSeries, { ...quiet, color: css("--texte-3"), lineWidth: 1, lineType: LineType.WithSteps }),
      index: chart.addSeries(LineSeries, { ...quiet, color: css("--laiton"), lineWidth: 1, lineStyle: LineStyle.Dashed }),
    };
    chart.subscribeCrosshairMove((event) => {
      const day = typeof event.time === "string" ? event.time : undefined;
      writeLegend(data?.points.find((point) => point.day === day));
    });
  }

  function applyRange(): void {
    for (const button of ranges.querySelectorAll("button")) {
      button.setAttribute("aria-pressed", String(button.dataset.d === state.bilanRange));
    }
    const points = data?.points ?? [];
    if (!chart || points.length < 2) return;
    const last = points[points.length - 1].day;
    const range = state.bilanRange;
    const from = range === "Tout" ? null : range === "YTD" ? `${last.slice(0, 4)}-01-01` : dayText(dayTime(last) - RANGE_DAYS[range] * DAY_MS);
    if (from === null || from <= points[0].day) chart.timeScale().fitContent();
    else chart.timeScale().setVisibleRange({ from, to: last });
  }

  /** The figures of the day under the pointer, else of the last one. */
  function writeLegend(at = data?.points[data.points.length - 1]): void {
    if (!at) {
      legend.replaceChildren();
      return;
    }
    const entry = (colour: string, name: string, value: number) => {
      const item = node("span");
      item.append(dot(colour), `${name} `, node("b", "num", money(value, currency)));
      return item;
    };
    const items: HTMLElement[] = [
      node("span", "", dateFr(at.day)),
      entry(css("--mm1"), "Ton compte", at.value),
      entry(css("--texte-3"), "Argent versé", at.invested),
    ];
    if (data?.label && at.index !== undefined) {
      const item = entry(css("--laiton"), `Même argent sur ${data.label}`, at.index);
      const gap = at.value - at.index;
      item.append(" ", node("span", `num ${sensPerso(gap)}`, `(${money(gap, currency, true)} pour toi)`));
      items.push(item);
    }
    if (data?.problem) items.push(node("span", "discret", data.problem));
    legend.replaceChildren(...items);
  }

  function draw(): void {
    if (!data) return;
    if (!chart) build();
    const points = data.points;
    series.value.setData(points.map((point) => ({ time: point.day, value: point.value })));
    series.invested.setData(points.map((point) => ({ time: point.day, value: point.invested })));
    series.index.setData(points.flatMap((point) => (point.index === undefined ? [] : [{ time: point.day, value: point.index }])));
    writeLegend();
    applyRange();
  }

  function show(connection: string, account: LeverageHistoryAccount): void {
    wanted = { connection, account };
    currency = account.currency;
    compare.value = state.bilanBenchmark;
    const key = `${connection} ${account.id} ${state.bilanBenchmark}`;
    if (asked !== key) {
      data = null;
      legend.replaceChildren(node("span", "discret", "Lecture de la courbe…"));
      series?.value.setData([]);
      series?.invested.setData([]);
      series?.index.setData([]);
    }
    asked = key;
    leverageCurve(connection, account.id, state.bilanBenchmark)
      .then((read) => {
        if (asked !== key) return;
        data = read;
        // Once the element is on the page, so that the chart has its width.
        requestAnimationFrame(draw);
      })
      .catch((error: unknown) => {
        console.error(error);
        legend.replaceChildren(node("span", "erreur", "Impossible de lire la courbe."));
      });
  }

  return { element, show };
}
