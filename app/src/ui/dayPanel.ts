import type { PortfolioSummary } from "../api";
import { estDiscret, montantSigne, nomCompte, pctPerso, sensPerso } from "../format";
import { clock } from "./topbar";

type DayLine = PortfolioSummary["todayLines"][number];

const ACCOUNTS = ["PEA", "CTO", "CRYPTO"] as const;
const SVG = "http://www.w3.org/2000/svg";
/** Box of the curve; it is stretched to the width of the panel. */
const WIDTH = 320;
const HEIGHT = 80;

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

function shape(tag: string, attributes: Record<string, string>): SVGElement {
  const created = document.createElementNS(SVG, tag);
  for (const [name, value] of Object.entries(attributes)) created.setAttribute(name, value);
  return created;
}

/** The detail of the gain of the day, under the figure of the top bar. */
export function createDayPanel(onSelect: (isin: string) => void) {
  const trigger = document.querySelector<HTMLElement>("#totalJour")!;
  const panel = node("div", "detail-jour");
  panel.id = "detailJour";
  panel.hidden = true;
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-label", "Détail du gain du jour");
  const head = node("div", "detail-tete");
  const curve = shape("svg", {
    class: "detail-courbe",
    viewBox: `0 0 ${WIDTH} ${HEIGHT}`,
    preserveAspectRatio: "none",
    "aria-hidden": "true",
  });
  // The dot and the tooltip are not in the SVG, which is stretched and would deform them.
  const zone = node("div", "detail-zone");
  const dot = node("span", "detail-point");
  const tip = node("div", "tip detail-tip num");
  zone.append(curve, dot, tip);
  const list = node("ul", "detail-lignes");
  const accounts = node("div", "detail-comptes");
  panel.append(head, zone, list, accounts);
  document.body.appendChild(panel);

  let summary: PortfolioSummary | undefined;
  let points: { t: number; gain: number }[] = [];
  /** The curve as drawn: `x` from 0 to 1 across, `y` in pixels from the top. */
  let plotted: { x: number; y: number; t: number; gain: number }[] = [];
  /** Where the mouse is across the curve, from 0 to 1. */
  let hover: number | undefined;

  /** The time and the gain of the day at the point of the curve under the mouse. */
  function showTip(): void {
    const shown = hover !== undefined && plotted.length >= 2 && !estDiscret();
    dot.style.display = tip.style.display = shown ? "block" : "none";
    if (hover === undefined || !shown) return;
    let near = plotted[0];
    for (const point of plotted) {
      if (Math.abs(point.x - hover) < Math.abs(near.x - hover)) near = point;
    }
    const tone = sensPerso(near.gain);
    tip.className = `tip detail-tip num ${tone}`;
    tip.replaceChildren(node("span", "discret", clock(near.t)), montantSigne(near.gain));
    dot.className = `detail-point ${tone}`;
    dot.style.left = `${near.x * 100}%`;
    dot.style.top = `${near.y}px`;
    const at = near.x * zone.clientWidth;
    const right = at + 10 + tip.offsetWidth <= zone.clientWidth;
    tip.style.left = `${right ? at + 10 : at - 10 - tip.offsetWidth}px`;
  }

  zone.addEventListener("mousemove", (event) => {
    const box = zone.getBoundingClientRect();
    hover = (event.clientX - box.left) / box.width;
    showTip();
  });
  zone.addEventListener("mouseleave", () => {
    hover = undefined;
    showTip();
  });

  function line(found: DayLine): HTMLLIElement {
    const button = node("button", "");
    button.type = "button";
    button.dataset.cle = `${found.isin} ${found.account}`;
    button.append(
      node("span", "nom", found.name),
      node("span", "compte", nomCompte(found.account as (typeof ACCOUNTS)[number])),
      node("span", `num ${sensPerso(found.gain)}`, montantSigne(found.gain)),
      node("span", `num ${sensPerso(found.gain)}`, pctPerso(found.pct)),
    );
    button.addEventListener("click", () => {
      close();
      onSelect(found.isin);
    });
    const item = node("li", "");
    item.appendChild(button);
    return item;
  }

  /** The gain through the day; the dotted line is the close of the day before. */
  function drawCurve(gain: number): void {
    zone.hidden = points.length < 2;
    plotted = [];
    if (points.length < 2) return;
    // The curve is asked less often than the figure: its end follows the figure.
    const values = points.map((point, i) => (i === points.length - 1 ? gain : point.gain));
    const low = Math.min(...values, 0);
    const span = Math.max(...values, 0) - low || 1;
    const y = (value: number) => HEIGHT - 3 - ((value - low) / span) * (HEIGHT - 6);
    const first = points[0].t;
    const width = points[points.length - 1].t - first || 1;
    plotted = points.map((point, i) => ({
      x: (point.t - first) / width,
      y: y(values[i]),
      t: point.t,
      gain: values[i],
    }));
    const path = plotted
      .map((point) => `${(point.x * WIDTH).toFixed(1)},${point.y.toFixed(1)}`)
      .join(" ");
    const zero = y(0).toFixed(1);
    curve.setAttribute("class", `detail-courbe ${sensPerso(gain)}`);
    curve.replaceChildren(
      shape("line", { x1: "0", x2: String(WIDTH), y1: zero, y2: zero }),
      shape("polyline", { points: path }),
    );
  }

  function draw(): void {
    if (panel.hidden || !summary) return;
    const { today, todayLines } = summary;
    head.replaceChildren(
      node("h2", "", "Gain du jour"),
      node("span", `num montant ${sensPerso(today.gain)}`, montantSigne(today.gain)),
      node("span", `num ${sensPerso(today.gain)}`, pctPerso(today.pct)),
    );
    drawCurve(today.gain);
    // The prices redraw the curve under a mouse that does not move.
    showTip();
    // In discreet mode the order by gain would give the figures away: by name then.
    const shown = estDiscret()
      ? [...todayLines].sort((a, b) => a.name.localeCompare(b.name, "fr"))
      : todayLines;
    // The prices redraw the list often: the line under the keyboard stays under it.
    const focused = (document.activeElement as HTMLElement | null)?.dataset.cle;
    const scrolled = list.scrollTop;
    list.replaceChildren(
      ...(shown.length ? shown.map(line) : [node("li", "discret aucune", "Aucun titre.")]),
    );
    list.scrollTop = scrolled;
    if (focused) {
      list.querySelector<HTMLElement>(`[data-cle="${CSS.escape(focused)}"]`)?.focus();
    }
    accounts.replaceChildren(
      ...ACCOUNTS.filter((kind) => todayLines.some((found) => found.account === kind)).map((kind) => {
        const gain = todayLines
          .filter((found) => found.account === kind)
          .reduce((total, found) => total + found.gain, 0);
        const total = node("span", "", `${nomCompte(kind)} `);
        total.appendChild(node("b", `num ${sensPerso(gain)}`, montantSigne(gain)));
        return total;
      }),
    );
  }

  /** Under the figure, its right edge on the right edge of the figure. */
  function place(): void {
    const box = trigger.getBoundingClientRect();
    panel.style.top = `${box.bottom + 6}px`;
    panel.style.right = `${Math.max(8, document.documentElement.clientWidth - box.right)}px`;
  }

  function open(): void {
    panel.hidden = false;
    trigger.setAttribute("aria-expanded", "true");
    document.body.classList.add("jour-ouvert");
    place();
    draw();
  }

  /** Tells whether it was open. */
  function close(): boolean {
    if (panel.hidden) return false;
    // The keyboard goes back to the figure it came from.
    if (panel.contains(document.activeElement)) trigger.focus();
    panel.hidden = true;
    hover = undefined;
    showTip();
    trigger.setAttribute("aria-expanded", "false");
    document.body.classList.remove("jour-ouvert");
    return true;
  }

  const toggle = () => {
    if (!close()) open();
  };
  trigger.addEventListener("click", toggle);
  trigger.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    toggle();
  });
  // A click elsewhere puts it away; capture, as a redrawn line has already left the page later.
  document.addEventListener(
    "click",
    (event) => {
      const target = event.target as Node;
      if (!panel.contains(target) && !trigger.contains(target)) close();
    },
    true,
  );
  window.addEventListener("resize", () => {
    if (!panel.hidden) place();
  });

  return {
    close,
    show(latest: PortfolioSummary): void {
      summary = latest;
      draw();
    },
    showCurve(latest: { t: number; gain: number }[]): void {
      points = latest;
      draw();
    },
  };
}
