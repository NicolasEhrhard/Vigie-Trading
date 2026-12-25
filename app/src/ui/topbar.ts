import type { PortfolioSummary } from "../api";
import { closeNote, montant, montantSigne, parisParts, pctPerso, sensPerso, UNPRICED_WHY } from "../format";
import type { View } from "../state";

/** The total and the gain of the day of the broker open; « — » for what is not known. `says` when
 * the gain is not that of the day. */
export function showFigures(
  value: number | undefined,
  day: { gain: number; pct?: number } | undefined,
  says = "aujourd'hui",
): void {
  const today = document.querySelector<HTMLElement>("#totalJour")!;
  document.querySelector("#total")!.textContent = value === undefined ? "—" : montant(value, 0);
  today.className = `jour ${day ? sensPerso(day.gain) : "inconnu"}`;
  today.querySelector("#jourIcone")!.innerHTML = !day ? "" : day.gain >= 0 ? ARROW_UP : ARROW_DOWN;
  today.querySelector("#jourMontant")!.textContent = day ? montantSigne(day.gain) : "—";
  today.querySelector("#jourPct")!.textContent =
    day?.pct === undefined ? says : `${pctPerso(day.pct)} ${says}`;
  todayGain = day?.gain ?? 0;
}

/** Empties the bar: another broker opens, and its figures are not read yet. */
export function clearTotals(): void {
  showFigures(undefined, undefined);
  dayPoints = [];
  drawCurve([]);
}

/** Value of the whole portfolio and gain of the day. */
export function showTotals(summary: PortfolioSummary): void {
  const total = document.querySelector<HTMLElement>("#total")!;
  const { gain, pct: change } = summary.today;
  showFigures(summary.total, { gain, pct: change });
  // The note stands under the figure, so that the bar keeps its height in a narrow window.
  if (summary.totalIsClose) {
    const note = document.createElement("small");
    note.textContent = closeNote(summary);
    if (summary.unpriced) note.title = UNPRICED_WHY;
    total.appendChild(note);
  }
  if (dayPoints.length) {
    drawDay();
    return;
  }
  // The recent days stand in until the curve of the day is known; its zero is what the
  // portfolio was worth at the last close.
  zeroValue = summary.total - gain;
  const recent = summary.curve.slice(-CURVE_POINTS);
  drawCurve(recent.map((point, i) => ({ x: i, value: point.value })));
}

/** The curve of the day, in time: the hours without trading leave a flat stretch. */
export function showDayCurve(points: { t: number; gain: number }[]): void {
  // Too few points: a new day has just begun, and the recent days come back.
  dayPoints = points.length < 2 ? [] : points;
  if (dayPoints.length) drawDay();
}

function drawDay(): void {
  zeroValue = 0;
  const last = dayPoints.length - 1;
  // The curve is asked less often than the figure: its end follows the figure.
  drawCurve(
    dayPoints.map((point, i) => ({ x: point.t, value: i === last ? todayGain : point.gain })),
  );
}

let dayPoints: { t: number; gain: number }[] = [];
let todayGain = 0;
/** The dotted line of the curve, where the gain of the day is 0. */
let zeroValue = 0;

const ARROW_UP =
  '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 17l6-6 4 4 8-8"/><path d="M14 7h7v7"/></svg>';
const ARROW_DOWN =
  '<svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7l6 6 4-4 8 8"/><path d="M14 17h7v-7"/></svg>';

/** Days drawn while the curve of the day is not there. */
const CURVE_POINTS = 30;

/** The points of the curve as drawn: place in the 64 × 30 box, and value. */
let plotted: { x: number; y: number; value: number; at: number }[] = [];

/** « 14:35 » in Paris of a unix time in seconds. */
export function clock(ts: number): string {
  const { hour, minute } = parisParts(ts);
  return `${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}`;
}
let tipBound = false;

/** Under the mouse, the gain of the day at that moment of the curve. */
function bindCurveTip(): void {
  tipBound = true;
  const svg = document.querySelector<SVGSVGElement>("#jourCourbe")!;
  const dot = svg.querySelector<SVGCircleElement>("#jourPoint")!;
  const tip = document.createElement("div");
  tip.className = "tip tip-jour num";
  document.body.appendChild(tip);
  const hide = () => {
    tip.style.display = "none";
    dot.setAttribute("visibility", "hidden");
  };
  svg.addEventListener("mouseleave", hide);
  svg.addEventListener("mousemove", (event) => {
    // The days drawn before the curve of the day is there are not a gain of the day.
    if (!dayPoints.length || plotted.length < 2) return hide();
    const box = svg.getBoundingClientRect();
    const x = ((event.clientX - box.left) / box.width) * 64;
    let near = plotted[0];
    for (const point of plotted) {
      if (Math.abs(point.x - x) < Math.abs(near.x - x)) near = point;
    }
    const gain = near.value - zeroValue;
    tip.className = `tip tip-jour num ${sensPerso(gain)}`;
    const time = document.createElement("span");
    time.className = "discret";
    time.textContent = clock(near.at);
    tip.replaceChildren(time, montantSigne(gain));
    tip.style.display = "block";
    const left = box.left + (near.x / 64) * box.width - tip.offsetWidth / 2;
    tip.style.left = `${Math.max(4, Math.min(left, window.innerWidth - tip.offsetWidth - 4))}px`;
    tip.style.top = `${box.bottom + 8}px`;
    dot.setAttribute("cx", near.x.toFixed(1));
    dot.setAttribute("cy", near.y.toFixed(1));
    dot.setAttribute("visibility", "visible");
  });
}

/** Points of any scale as a small line in a 64 × 30 box. */
function drawCurve(points: { x: number; value: number }[]): void {
  if (!tipBound) bindCurveTip();
  const line = document.querySelector<SVGPolylineElement>("#jourCourbe polyline")!;
  const zero = document.querySelector<SVGLineElement>("#jourZero")!;
  if (points.length < 2) {
    line.setAttribute("points", "");
    plotted = [];
    return;
  }
  const values = points.map((point) => point.value);
  // The scale always holds the zero, so that its place says if the day is up or down.
  const low = Math.min(...values, zeroValue);
  const span = Math.max(...values, zeroValue) - low || 1;
  const y = (value: number) => (27 - ((value - low) / span) * 24).toFixed(1);
  const first = points[0].x;
  const width = points[points.length - 1].x - first || 1;
  plotted = points.map((point) => ({
    x: ((point.x - first) / width) * 64,
    y: Number(y(point.value)),
    value: point.value,
    at: point.x,
  }));
  line.setAttribute(
    "points",
    plotted.map((point) => `${point.x.toFixed(1)},${point.y.toFixed(1)}`).join(" "),
  );
  zero.setAttribute("y1", y(zeroValue));
  zero.setAttribute("y2", y(zeroValue));
}

/** The pages of the broker open, in its row; the active one carries `aria-current`. */
export function createTabs(onSelect: (view: View) => void) {
  const tabs = [...document.querySelectorAll<HTMLButtonElement>(".vues button")];
  for (const tab of tabs) {
    tab.addEventListener("click", () => onSelect(tab.dataset.vue as View));
  }
  return {
    /** Only the pages of the broker open have their tab. */
    offer(views: readonly View[]): void {
      for (const tab of tabs) tab.hidden = !views.includes(tab.dataset.vue as View);
    },
    /** The page of the nth tab on screen, from 1. */
    nth: (rank: number): View | undefined =>
      tabs.filter((tab) => !tab.hidden)[rank - 1]?.dataset.vue as View | undefined,
    mark(view: View): void {
      for (const tab of tabs) {
        if (tab.dataset.vue === view) tab.setAttribute("aria-current", "page");
        else tab.removeAttribute("aria-current");
      }
    },
  };
}
