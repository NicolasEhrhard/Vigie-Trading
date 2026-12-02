import type { PortfolioSummary } from "../api";
import { montant, montantSigne, pctPerso, sensPerso } from "../format";
import type { View } from "../state";

/** Value of the whole portfolio and gain of the day. */
export function showTotals(summary: PortfolioSummary): void {
  const total = document.querySelector<HTMLElement>("#total")!;
  const today = document.querySelector<HTMLElement>("#totalJour")!;
  total.textContent = montant(summary.total, 0);
  // The note stands under the figure, so that the bar keeps its height in a narrow window.
  if (summary.totalIsClose) {
    const note = document.createElement("small");
    note.textContent = "cours de clôture";
    total.appendChild(note);
  }
  const { gain, pct: change } = summary.today;
  today.className = `jour ${sensPerso(gain)}`;
  today.querySelector("#jourIcone")!.innerHTML = gain >= 0 ? ARROW_UP : ARROW_DOWN;
  today.querySelector("#jourMontant")!.textContent = montantSigne(gain);
  today.querySelector("#jourPct")!.textContent = `${pctPerso(change)} aujourd'hui`;
  // The zero of the curve: what the portfolio was worth at the last close.
  closeValue = summary.total - gain;
  // The recent days stand in until the curve of the day is known.
  if (!dayDrawn) {
    const recent = summary.curve.slice(-CURVE_POINTS);
    drawCurve(
      recent.map((point, i) => ({ x: i, value: point.value })),
    );
  }
}

/** The curve of the day, in time: the hours without trading leave a flat stretch. */
export function showDayCurve(points: { t: number; value: number }[]): void {
  if (points.length < 2) return;
  dayDrawn = true;
  drawCurve(points.map((point) => ({ x: point.t, value: point.value })));
}

let dayDrawn = false;
/** Value at the last close: the dotted line of the curve, where the gain of the day is 0. */
let closeValue = 0;

const ARROW_UP =
  '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 17l6-6 4 4 8-8"/><path d="M14 7h7v7"/></svg>';
const ARROW_DOWN =
  '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7l6 6 4-4 8 8"/><path d="M14 17h7v-7"/></svg>';

/** Days drawn while the curve of the day is not there. */
const CURVE_POINTS = 30;

/** Points of any scale as a small line in a 64 × 30 box. */
function drawCurve(points: { x: number; value: number }[]): void {
  const line = document.querySelector<SVGPolylineElement>("#jourCourbe polyline")!;
  const zero = document.querySelector<SVGLineElement>("#jourZero")!;
  if (points.length < 2) {
    line.setAttribute("points", "");
    return;
  }
  const values = points.map((point) => point.value);
  // The scale always holds the zero, so that its place says if the day is up or down.
  const low = Math.min(...values, closeValue);
  const span = Math.max(...values, closeValue) - low || 1;
  const y = (value: number) => (27 - ((value - low) / span) * 24).toFixed(1);
  const first = points[0].x;
  const width = points[points.length - 1].x - first || 1;
  line.setAttribute(
    "points",
    points.map((point) => `${(((point.x - first) / width) * 64).toFixed(1)},${y(point.value)}`).join(" "),
  );
  zero.setAttribute("y1", y(closeValue));
  zero.setAttribute("y2", y(closeValue));
}

/** The tabs of the top bar; the active one carries `aria-current`. */
export function createTabs(onSelect: (view: View) => void) {
  const tabs = [...document.querySelectorAll<HTMLButtonElement>(".vues button")];
  for (const tab of tabs) {
    tab.addEventListener("click", () => onSelect(tab.dataset.vue as View));
  }
  return {
    mark(view: View): void {
      for (const tab of tabs) {
        if (tab.dataset.vue === view) tab.setAttribute("aria-current", "page");
        else tab.removeAttribute("aria-current");
      }
    },
  };
}
