// Bubbles « E » (results) and « D » (dividend) at the bottom of the prices of the main chart
// (§ 5.3 of PLAN-4). They are an HTML layer over the chart, not markers of the series.
// Figures of companies are not amounts of the user: discreet mode does not hide them.
import type { IChartApi, Logical, Time } from "lightweight-charts";
import { isDaily, type Candle, type ChartEvents, type DividendEvent, type EarningsEvent, type Unit } from "../api";
import { dateFr, nombre, parisDay, signe } from "../format";

export interface EventsScene {
  chart: IChartApi;
  unit: Unit;
  candles: Candle[];
  /** The time of each candle, as given to the chart. */
  times: Time[];
  events: ChartEvents;
  results: boolean;
  dividends: boolean;
}

/** Where a day falls: on a candle, or so many places after the first one. */
type Place = { time: Time } | { logical: number };

interface Bubble {
  key: string;
  place: Place;
  event: { kind: "E"; result: EarningsEvent } | { kind: "D"; dividend: DividendEvent };
}

const SIZE = 18;
const GAP = 20;
/** From the bottom of the prices to the top of a bubble. */
const LIFT = 22;
const DAY_MS = 86_400_000;
/** The margin on the right only makes room for results this close. */
const SOON_DAYS = 60;
const MONTHS = [
  "janvier", "février", "mars", "avril", "mai", "juin",
  "juillet", "août", "septembre", "octobre", "novembre", "décembre",
];

const utc = (day: string) => Date.parse(`${day}T00:00:00Z`);
/** Months counted from the year zero, to subtract two days. */
const month = (day: string) => Number(day.slice(0, 4)) * 12 + Number(day.slice(5, 7));

/** Mondays to Fridays after `from`, up to `to`. */
function weekdays(from: string, to: string): number {
  let count = 0;
  for (let at = utc(from) + DAY_MS; at <= utc(to); at += DAY_MS) {
    const weekday = new Date(at).getUTCDay();
    if (weekday !== 0 && weekday !== 6) count++;
  }
  return count;
}

/** `days` is the Paris day of each candle. Nothing for a day the chart cannot show. */
function placeOf(day: string, unit: Unit, days: string[], times: Time[]): Place | null {
  if (!days.length || day < days[0]) return null;
  if (!isDaily(unit)) {
    const first = days.findIndex((other) => other >= day);
    return first < 0 ? null : { time: times[first] };
  }
  const last = days.length - 1;
  const after =
    unit === "1mo"
      ? month(day) - month(days[last])
      : unit === "1w"
        ? Math.floor((utc(day) - utc(days[last])) / (7 * DAY_MS))
        : weekdays(days[last], day);
  if (after > 0) return { logical: last + after };
  // The candle of the day, or the last one before it.
  let index = last;
  while (index > 0 && days[index] > day) index--;
  return { time: times[index] };
}

/** Empty bars to keep on the right so that the next results show. */
export function eventsMargin(scene: Omit<EventsScene, "chart">): number {
  if (!isDaily(scene.unit) || !scene.results) return 0;
  const today = parisDay(Date.now() / 1000);
  const next = scene.events.earnings.find(
    (event) => event.upcoming && (utc(event.day) - utc(today)) / DAY_MS <= SOON_DAYS,
  );
  if (!next) return 0;
  const days = scene.candles.map((candle) => parisDay(candle.t));
  const place = placeOf(next.day, scene.unit, days, scene.times);
  if (!place) return 0;
  const after = "logical" in place ? place.logical - (days.length - 1) : 0;
  // Two more bars: half a bubble and some air.
  return after + 2;
}

const CURRENCIES: Record<string, string> = { EUR: "€", USD: "$", GBP: "£" };

/** « 0,50 $ », « 25,18 Md$ » or « 3,20 M CHF », in the currency of the company. */
export function money(value: number, currency: string | undefined): string {
  const size = Math.abs(value);
  const [divisor, unit] =
    size >= 1e9 ? [1e9, "Md"] : size >= 1e6 ? [1e6, "M"] : size >= 1e3 ? [1e3, "k"] : [1, ""];
  const symbol = currency === undefined ? "" : (CURRENCIES[currency] ?? currency);
  const suffix = symbol.length > 1 ? [unit, symbol] : [unit + symbol];
  return [nombre(value / divisor), ...suffix].filter(Boolean).join(" ");
}

const ONE_DECIMAL = new Intl.NumberFormat("fr-FR", {
  minimumFractionDigits: 1,
  maximumFractionDigits: 1,
});
const percent = (value: number) => `${signe(value)}${ONE_DECIMAL.format(Math.abs(value))} %`;

function node(className: string, text = ""): HTMLElement {
  const created = document.createElement("div");
  created.className = className;
  created.textContent = text;
  return created;
}

function resultTip(result: EarningsEvent): HTMLElement[] {
  if (result.upcoming) {
    const lines = [node("titre", `Prochains résultats le ${dateFr(result.day)}`)];
    if (result.epsEstimate !== undefined) {
      lines.push(node("", `BPA attendu ${money(result.epsEstimate, result.currency)}`));
    }
    return lines;
  }
  const title = node("titre fort", result.period ? `Résultats ${result.period}` : "Résultats");
  let published = `Publiés le ${dateFr(result.day)}`;
  if (result.periodEnd) {
    const [year, month] = result.periodEnd.split("-").map(Number);
    published += ` · trimestre clos fin ${MONTHS[month - 1]} ${year}`;
  }
  const figures = node("chiffres num");
  const row = (
    label: string,
    value: number | undefined,
    expected: number | undefined,
    surprise: number | undefined,
  ) => {
    if (value === undefined && expected === undefined) return;
    figures.append(
      node("discret", label),
      node("", value === undefined ? "—" : money(value, result.currency)),
      node("discret", expected === undefined ? "" : `attendu ${money(expected, result.currency)}`),
      node("", surprise === undefined ? "" : percent(surprise)),
    );
  };
  row("BPA", result.eps, result.epsEstimate, result.epsSurprisePct);
  row("Chiffre d'affaires", result.revenue, result.revenueEstimate, result.revenueSurprisePct);
  if (result.reactionPct !== undefined) {
    figures.append(
      node("discret", "Réaction du cours"),
      node("large", `${percent(result.reactionPct)} (de la veille au lendemain)`),
    );
  }
  return [title, node("discret", published), figures];
}

function dividendTip(dividend: DividendEvent): HTMLElement[] {
  const parts = [
    "Dividende",
    `${dividend.upcoming ? "détachement le" : "détaché le"} ${dateFr(dividend.day)}`,
  ];
  if (dividend.amount !== undefined) {
    parts.push(`${money(dividend.amount, dividend.currency)} par action`);
  }
  return [node("", parts.join(" · "))];
}

function look(bubble: Bubble): { tone: string; letter: string; label: string } {
  if (bubble.event.kind === "D") {
    const { day } = bubble.event.dividend;
    return { tone: "dividende", letter: "D", label: `Dividende du ${dateFr(day)}` };
  }
  const { result } = bubble.event;
  const { eps, epsEstimate } = result;
  const tone = result.upcoming
    ? "a-venir"
    : eps === undefined || epsEstimate === undefined || eps === epsEstimate
      ? "neutre"
      : eps > epsEstimate
        ? "dessus"
        : "dessous";
  return { tone, letter: "E", label: `Résultats du ${dateFr(result.day)}` };
}

/** `host` holds the chart; `onShow` is called when a tooltip of a bubble appears. */
export function createEvenements(
  host: HTMLElement,
  onShow: () => void,
  onDetail: (periodEnd?: string) => void,
) {
  const layer = node("bulles");
  const tip = node("tip tip-evenement");
  host.append(layer, tip);

  let scene: EventsScene | null = null;
  let bubbles: Bubble[] = [];
  // Kept from one drawing to the next, so that a tooltip stays while prices move.
  const buttons = new Map<string, HTMLButtonElement>();
  let pinned: string | null = null;
  let hovered: string | null = null;
  let planned = false;
  // The pane of the prices changes height without telling the time scale: it is watched itself.
  const resizes = new ResizeObserver(() => schedule());
  let watched: HTMLElement | null = null;

  function hideTip(): void {
    tip.style.display = "none";
  }

  function showTip(): void {
    const key = pinned ?? hovered;
    const bubble = bubbles.find((other) => other.key === key);
    const button = key === null ? undefined : buttons.get(key);
    if (!bubble || !button || button.hidden) {
      hideTip();
      return;
    }
    const parts =
      bubble.event.kind === "E" ? resultTip(bubble.event.result) : dividendTip(bubble.event.dividend);
    // The tooltip pinned by a click may be used: it leads to the dossier of the period.
    tip.classList.toggle("epinglee", pinned !== null);
    if (bubble.event.kind === "E" && pinned !== null) {
      const periodEnd = bubble.event.result.periodEnd;
      const link = document.createElement("button");
      link.type = "button";
      link.className = "lien";
      link.textContent = "Attentes et résultats";
      link.addEventListener("click", () => {
        unpin();
        onDetail(periodEnd);
      });
      parts.push(link);
    }
    tip.replaceChildren(...parts);
    onShow();
    tip.style.display = "block";
    // Above the bubble, and inside the chart near its edges.
    const { offsetWidth: width, offsetHeight: height } = tip;
    const left = Math.max(4, Math.min(button.offsetLeft - width / 2, host.clientWidth - width - 4));
    const above = button.offsetTop - height - 8;
    const top = above >= 4 ? above : Math.min(button.offsetTop + SIZE + 8, host.clientHeight - height - 4);
    tip.style.left = `${left}px`;
    tip.style.top = `${Math.max(4, top)}px`;
  }

  function buttonOf(key: string): HTMLButtonElement {
    let button = buttons.get(key);
    if (button) return button;
    button = document.createElement("button");
    button.type = "button";
    button.addEventListener("mouseenter", () => {
      hovered = key;
      showTip();
    });
    button.addEventListener("mouseleave", () => {
      hovered = null;
      showTip();
    });
    button.addEventListener("click", () => {
      pinned = key;
      showTip();
    });
    buttons.set(key, button);
    layer.appendChild(button);
    return button;
  }

  function draw(): void {
    if (!scene) return;
    const scale = scene.chart.timeScale();
    const width = scale.width();
    const prices = scene.chart.panes()[0];
    const height = prices.getHeight();
    const element = prices.getHTMLElement();
    if (element && element !== watched) {
      resizes.disconnect();
      resizes.observe(element);
      watched = element;
    }
    const found = bubbles
      .map((bubble) => ({
        bubble,
        x:
          "time" in bubble.place
            ? scale.timeToCoordinate(bubble.place.time)
            : scale.logicalToCoordinate(bubble.place.logical as Logical),
      }))
      .sort((a, b) => (a.x ?? 0) - (b.x ?? 0));
    // Where the bubbles of each floor already are.
    const floors: number[] = [];
    for (const { bubble, x } of found) {
      const button = buttonOf(bubble.key);
      button.hidden = x === null || x < 0 || x > width;
      if (button.hidden || x === null) continue;
      let floor = 0;
      while (floors[floor] !== undefined && x - floors[floor] < GAP) floor++;
      floors[floor] = x;
      button.style.left = `${x}px`;
      button.style.top = `${height - LIFT - floor * GAP}px`;
    }
    showTip();
  }

  /** Draws at the next frame, when the chart has taken its new coordinates. */
  function schedule(): void {
    if (planned) return;
    planned = true;
    requestAnimationFrame(() => {
      planned = false;
      draw();
    });
  }

  function clear(): void {
    scene = null;
    bubbles = [];
    buttons.clear();
    resizes.disconnect();
    watched = null;
    layer.replaceChildren();
    pinned = hovered = null;
    hideTip();
  }

  function unpin(): void {
    pinned = null;
    showTip();
  }

  document.addEventListener("click", (event) => {
    if (pinned !== null && !(event.target as Element).closest(".bulle-evt, .tip-evenement")) unpin();
  });
  // Before the other listeners, so that Escape closes the tooltip and nothing else.
  document.addEventListener(
    "keydown",
    (event) => {
      if (event.key !== "Escape" || pinned === null || !host.offsetParent) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      unpin();
    },
    true,
  );

  return {
    /** Follows the scrolling, the zoom and the size of a chart just built. */
    watch(chart: IChartApi): void {
      chart.timeScale().subscribeVisibleLogicalRangeChange(schedule);
      chart.timeScale().subscribeSizeChange(schedule);
    },
    set(next: EventsScene): void {
      scene = next;
      const days = next.candles.map((candle) => parisDay(candle.t));
      const list: Bubble[] = [];
      const add = (key: string, day: string, event: Bubble["event"]) => {
        const place = placeOf(day, next.unit, days, next.times);
        if (place) list.push({ key, place, event });
      };
      if (next.results) {
        for (const result of next.events.earnings) {
          if (result.upcoming && !isDaily(next.unit)) continue;
          add(`E ${result.day}`, result.day, { kind: "E", result });
        }
      }
      if (next.dividends) {
        for (const dividend of next.events.dividends) {
          if (dividend.upcoming && !isDaily(next.unit)) continue;
          add(`D ${dividend.day} ${dividend.amount}`, dividend.day, { kind: "D", dividend });
        }
      }
      bubbles = list;
      const keys = new Set(list.map((bubble) => bubble.key));
      for (const [key, button] of buttons) {
        if (keys.has(key)) continue;
        button.remove();
        buttons.delete(key);
      }
      for (const bubble of list) {
        const button = buttonOf(bubble.key);
        const { tone, letter, label } = look(bubble);
        button.className = `bulle-evt ${tone}`;
        button.textContent = letter;
        button.setAttribute("aria-label", label);
      }
      schedule();
    },
    clear,
  };
}
