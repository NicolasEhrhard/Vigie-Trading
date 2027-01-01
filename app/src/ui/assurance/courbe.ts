// The curve of a contract of life insurance or of what it holds: the closes of the market as a
// line, or the statements as points, at their place in time.
import { createChart, LineSeries, LineStyle, LineType, type IChartApi } from "lightweight-charts";
import type { InsurancePoint } from "../../api";
import { css, nombre } from "../../format";
import { chartColours } from "../../theme";
import { dayText, dayTime } from "../bilanView";
import { node } from "../courtiers/commun";

const DAY_MS = 86_400_000;

export interface Curve {
  points: InsurancePoint[];
  /** Each point is a statement: it is marked, and nothing is said of what is between two. */
  statements: boolean;
  /** From one statement to the next the price is not known: the line waits for it. */
  steps?: boolean;
  /** What was paid for one unit. */
  cost?: number;
  /** What had been paid in by each day, drawn under the value as a second line. */
  paid?: InsurancePoint[];
  /** What it usually is, drawn as a dashed line that may go further. */
  usual?: InsurancePoint[];
  /** What the curve is, for who does not see it. */
  name: string;
}

/** `ground`: the colour of what the curve stands on. */
export function createCurve(ground = "--fond") {
  const element = node("div", "courbe-assurance");
  let chart: IChartApi | null = null;

  function remove(): void {
    chart?.remove();
    chart = null;
    element.replaceChildren();
  }

  /** Draws a curve; `element` must be on the page, so that it has its width. */
  function draw({ points, statements, steps, cost, paid, usual, name }: Curve): void {
    remove();
    if (points.length < 2 && (usual?.length ?? 0) < 2) {
      const text = statements ? "Un seul relevé : la courbe commencera au prochain." : "Un seul cours connu pour l'instant.";
      element.append(node("p", "attente", text));
      return;
    }
    const host = node("div", "zone");
    host.setAttribute("role", "img");
    host.setAttribute("aria-label", name);
    element.append(host);
    const highest = Math.max(...[...points, ...(usual ?? [])].map((point) => point.value));
    chart = createChart(host, {
      autoSize: true,
      layout: { fontFamily: "'Barlow Semi Condensed', Barlow, sans-serif", fontSize: 12, attributionLogo: false },
      rightPriceScale: { borderVisible: false, minimumWidth: 66 },
      timeScale: { borderVisible: false, minBarSpacing: 0.01 },
      localization: { locale: "fr-FR", priceFormatter: (price: number) => nombre(price, highest > 5000 ? 0 : 2) },
      handleScroll: false,
      handleScale: false,
    });
    chart.applyOptions(chartColours(css(ground)));
    const line = chart.addSeries(LineSeries, {
      color: css("--mm1"),
      lineWidth: 2,
      lineType: steps ? LineType.WithSteps : LineType.Simple,
      pointMarkersVisible: statements || points.length < 2,
      pointMarkersRadius: 4,
      priceLineVisible: false,
      // The line of the price paid stays in sight even when it is far from the curve.
      autoscaleInfoProvider: (original: () => { priceRange: { minValue: number; maxValue: number } | null } | null) => {
        const found = original();
        if (!found?.priceRange || cost === undefined) return found;
        const { minValue, maxValue } = found.priceRange;
        return { ...found, priceRange: { minValue: Math.min(minValue, cost), maxValue: Math.max(maxValue, cost) } };
      },
    });
    if (paid) {
      const payments = chart.addSeries(LineSeries, {
        color: css("--laiton"),
        lineWidth: 2,
        lineType: LineType.WithSteps,
        priceLineVisible: false,
        lastValueVisible: false,
      });
      payments.setData(paid.map((point) => ({ time: point.day, value: point.value })));
    }
    if (usual) {
      const before = chart.addSeries(LineSeries, {
        color: css("--texte-2"),
        lineWidth: 2,
        lineStyle: LineStyle.Dashed,
        priceLineVisible: false,
        lastValueVisible: false,
      });
      before.setData(usual.map((point) => ({ time: point.day, value: point.value })));
    }
    const known = new Map(points.map((point) => [point.day, point.value]));
    if (statements) {
      // Every day has its place, so that two statements a year apart do not look like neighbours.
      const last = dayTime(points[points.length - 1].day);
      const days = [];
      for (let time = dayTime(points[0].day); time <= last; time += DAY_MS) {
        const day = dayText(time);
        const value = known.get(day);
        days.push(value === undefined ? { time: day } : { time: day, value });
      }
      line.setData(days);
      // Room for the first and the last point, that the edges would cut.
      const room = days.length * 0.02;
      chart.timeScale().setVisibleLogicalRange({ from: -room, to: days.length - 1 + room });
    } else {
      line.setData(points.map((point) => ({ time: point.day, value: point.value })));
      chart.timeScale().fitContent();
    }
    if (cost !== undefined) {
      line.createPriceLine({ price: cost, color: css("--laiton"), lineWidth: 1, lineStyle: LineStyle.Dashed, axisLabelVisible: true, title: "Prix de revient" });
    }
  }

  /** In discreet mode, a curve of amounts says nothing. */
  function hide(): void {
    remove();
    element.append(node("p", "attente", "Courbe masquée en mode discret."));
  }

  return { element, draw, hide, remove };
}
