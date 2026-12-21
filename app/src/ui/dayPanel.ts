import {
  openLink,
  whyMoving,
  type DayCurves,
  type DayPoint,
  type PortfolioSummary,
  type WhyMoving,
} from "../api";
import {
  dateFr,
  estDiscret,
  montant,
  montantSigne,
  nomCompte,
  parisDay,
  pct,
  pctPerso,
  sensPerso,
} from "../format";
import { connectionsNow, onConnectionsView } from "../marche";
import { points as enPoints } from "./outils";
import { clock } from "./topbar";

type DayLine = PortfolioSummary["todayLines"][number];

/** What the panel shows: the whole portfolio, or one connection. */
const ALL = "ALL";

const ACCOUNTS = ["PEA", "CTO", "CRYPTO"] as const;
const SVG = "http://www.w3.org/2000/svg";
/** Box of the curve; it is stretched to the width of the panel. */
const WIDTH = 320;
const HEIGHT = 80;
/** A move of the price above this, either way, gets « Pourquoi ? ». */
const WHY_ABOVE_PCT = 3;
const NO_NEWS = "Active les actualités (onglet Actualités) pour voir les titres de presse.";

/** « Résultats publiés hier », « Assemblée générale demain »… */
function nearEvent({ kind, offset }: WhyMoving["events"][number]): string {
  const when = offset < 0 ? "hier" : offset > 0 ? "demain" : "aujourd'hui";
  if (kind === "EARNINGS") return offset > 0 ? "Résultats attendus demain" : `Résultats publiés ${when}`;
  if (kind === "AGM") return `Assemblée générale ${when}`;
  return offset > 0 ? "Détachement du dividende demain" : `Dividende détaché ${when}`;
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

function shape(tag: string, attributes: Record<string, string>): SVGElement {
  const created = document.createElementNS(SVG, tag);
  for (const [name, value] of Object.entries(attributes)) created.setAttribute(name, value);
  return created;
}

/** The detail of the gain of the day, under the figure of the top bar. */
export function createDayPanel(
  onSelect: (isin: string) => void,
  /** Writes a question to Claude, without sending it. */
  onAsk: (question: string) => void,
  /** Opens the sheet on the dossier of a period. */
  onResults: (isin: string, periodEnd: string) => void,
) {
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
  // One tab per connection, only when there are two or more (PLAN-9 D13).
  const tabs = node("div", "detail-onglets");
  tabs.setAttribute("role", "tablist");
  tabs.hidden = true;
  const total = node("div", "detail-total");
  panel.append(head, tabs, total, zone, list, accounts);
  document.body.appendChild(panel);

  let summary: PortfolioSummary | undefined;
  let curves: DayCurves = { all: [], byConnection: {} };
  /** « Tous », or the identifier of a connection. */
  let selected = ALL;
  let points: DayPoint[] = [];
  /** The curve as drawn: `x` from 0 to 1 across, `y` in pixels from the top. */
  let plotted: { x: number; y: number; t: number; gain: number }[] = [];
  /** Where the mouse is across the curve, from 0 to 1. */
  let hover: number | undefined;
  /** The line unfolded by « Pourquoi ? », and what is known about its instrument. */
  let unfolded: { key: string; isin: string; why?: WhyMoving } | undefined;

  const report = (error: unknown) => console.error(error);

  /** What the connections are called, and whether one is of the kind that has a capital. */
  function card(id: string) {
    return connectionsNow()?.connections.find((one) => one.id === id);
  }
  const isLeveraged = (id: string) =>
    card(id)?.capabilities.families.includes("LEVERAGED") ?? false;
  const keyOf = (found: DayLine) => `${found.isin} ${found.account}`;

  async function load(): Promise<void> {
    const asked = unfolded;
    if (!asked) return;
    const why = await whyMoving(asked.isin);
    if (unfolded !== asked) return;
    asked.why = why;
    draw();
  }

  function unfold(found: DayLine): void {
    unfolded = { key: keyOf(found), isin: found.isin };
    draw();
    load().catch(report);
  }

  /** The headlines, the dates around and the question to Claude, under the line. */
  function why(found: DayLine, known: WhyMoving | undefined): HTMLElement {
    const block = node("div", "detail-pourquoi");
    if (!known) {
      block.appendChild(node("p", "discret", "Recherche…"));
      return block;
    }
    const market = known.market;
    if (market) {
      const own = market.stockPct - market.marketPct;
      block.appendChild(
        node(
          "p",
          "evenement",
          `Marché : ${market.label} ${pct(market.marketPct)}. Le titre ${pct(market.stockPct)}, soit un écart propre de ${enPoints(own)} (clôtures du ${dateFr(market.day)}).`,
        ),
      );
    }
    const result = known.result;
    if (result) {
      const gaps = [
        result.epsSurprisePct === undefined ? "" : `BPA ${pct(result.epsSurprisePct)}`,
        result.revenueSurprisePct === undefined ? "" : `CA ${pct(result.revenueSurprisePct)}`,
      ].filter(Boolean);
      const told = result.published
        ? `Résultats ${result.label} publiés le ${dateFr(result.day)}${gaps.length ? ` : écart à l'attendu, ${gaps.join(", ")}` : ""}.`
        : `Résultats ${result.label} attendus le ${dateFr(result.day)} : pas encore publiés.`;
      const link = node("button", "evenement lien", told);
      link.type = "button";
      link.dataset.cle = `resultats ${keyOf(found)}`;
      link.addEventListener("click", () => {
        close();
        onResults(found.isin, result.periodEnd);
      });
      block.appendChild(link);
    }
    for (const event of known.events) block.appendChild(node("p", "evenement", nearEvent(event)));
    if (!known.newsEnabled) {
      block.appendChild(node("p", "discret", NO_NEWS));
    } else if (!known.news.length) {
      block.appendChild(node("p", "discret", "Aucun titre de presse ces 48 dernières heures."));
    }
    const today = parisDay(Date.now() / 1000);
    for (const item of known.news) {
      const day = parisDay(item.ts);
      const when = day === today ? clock(item.ts) : `${dateFr(day)} à ${clock(item.ts)}`;
      const link = node("button", "actu");
      link.type = "button";
      link.dataset.cle = item.url;
      link.append(
        node("span", "", item.title),
        node("span", "tres-discret", item.source ? `${item.source} · ${when}` : when),
      );
      link.addEventListener("click", () => openLink(item.url).catch(report));
      block.appendChild(link);
    }
    const ask = node("button", "bouton", "Demander à Claude");
    ask.type = "button";
    ask.dataset.cle = `claude ${keyOf(found)}`;
    ask.addEventListener("click", () => {
      const move =
        found.dayChangePct === undefined ? "" : ` de ${pct(found.dayChangePct)}`;
      close();
      onAsk(`Pourquoi ${found.name} bouge-t-il${move} aujourd'hui ?`);
    });
    block.appendChild(ask);
    return block;
  }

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

  /** An account to leverage: its gain of the day, and nothing to open nor to explain. */
  function accountLine(found: DayLine): HTMLLIElement {
    const row = node("div", "ligne-levier");
    row.dataset.cle = keyOf(found);
    row.append(
      node("span", "nom", found.name),
      node("span", "compte", "Levier"),
      node("span", `num ${sensPerso(found.gain)}`, montantSigne(found.gain)),
      node("span", `num ${sensPerso(found.gain)}`, pctPerso(found.pct)),
    );
    const item = node("li", "");
    item.appendChild(row);
    return item;
  }

  function line(found: DayLine): HTMLLIElement {
    if (found.leveraged) return accountLine(found);
    const button = node("button", "");
    button.type = "button";
    button.dataset.cle = keyOf(found);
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
    const open = unfolded?.key === keyOf(found);
    // The frame holds the line, its « Pourquoi ? » and what it unfolded together.
    const item = node("li", open ? "ouverte" : "");
    item.appendChild(button);
    const moved = Math.abs(found.dayChangePct ?? 0) > WHY_ABOVE_PCT;
    if (moved || open) {
      const toggle = node("button", "pourquoi", "Pourquoi ?");
      toggle.type = "button";
      toggle.dataset.cle = `pourquoi ${keyOf(found)}`;
      toggle.setAttribute("aria-expanded", String(open));
      toggle.addEventListener("click", () => {
        if (unfolded?.key !== keyOf(found)) {
          unfold(found);
          return;
        }
        unfolded = undefined;
        draw();
      });
      item.appendChild(toggle);
    }
    if (open) item.appendChild(why(found, unfolded?.why));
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

  /** The tabs: « Tous » and one per connection, named as the connection is. */
  function drawTabs(): void {
    const byConnection = summary?.byConnection ?? [];
    tabs.hidden = byConnection.length < 2;
    if (tabs.hidden) return;
    const choices = [
      { id: ALL, name: "Tous" },
      ...byConnection.map((one) => ({ id: one.connection, name: card(one.connection)?.label ?? one.connection })),
    ];
    tabs.replaceChildren(
      ...choices.map((choice) => {
        const tab = node("button", "onglet", choice.name);
        tab.type = "button";
        tab.dataset.cle = `onglet ${choice.id}`;
        tab.setAttribute("role", "tab");
        tab.setAttribute("aria-selected", String(choice.id === selected));
        tab.addEventListener("click", () => {
          if (selected === choice.id) return;
          selected = choice.id;
          unfolded = undefined;
          hover = undefined;
          draw();
        });
        return tab;
      }),
    );
  }

  function draw(): void {
    if (panel.hidden || !summary) return;
    // A connection that is no longer there leaves the whole.
    const tab = summary.byConnection?.find((one) => one.connection === selected);
    if (!tab) selected = ALL;
    const today = tab ? tab.today : summary.today;
    const todayLines = tab ? tab.todayLines : summary.todayLines;
    points = tab ? (curves.byConnection[selected] ?? []) : curves.all;
    drawTabs();
    // What it is worth: the capital of a connection to leverage, not the value of its lines.
    total.hidden = !tab;
    if (tab) {
      total.replaceChildren(
        node("span", "discret", isLeveraged(selected) ? "Capital" : "Valeur"),
        node("span", "num", montant(tab.total, 0)),
      );
    }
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
    unfolded = undefined;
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
  // The names of the tabs are those of the connections.
  onConnectionsView(() => draw());

  return {
    close,
    /** News or dates of an instrument arrived: the unfolded line reads them again. */
    updated(isin: string): void {
      if (unfolded?.isin === isin) load().catch(report);
    },
    /** Opens on the line of an instrument, unfolded; false when it has none. */
    reveal(isin: string): boolean {
      const found = summary?.todayLines.find((line) => line.isin === isin);
      if (!found) return false;
      open();
      unfold(found);
      list
        .querySelector(`[data-cle="${CSS.escape(keyOf(found))}"]`)
        ?.scrollIntoView({ block: "start" });
      return true;
    },
    show(latest: PortfolioSummary): void {
      summary = latest;
      draw();
    },
    showCurve(latest: DayCurves): void {
      curves = latest;
      draw();
    },
  };
}
