import { simulationMenu } from "./simulationMenu";
import {
  AreaSeries,
  createChart,
  CrosshairMode,
  type Time,
} from "lightweight-charts";
import type { PortfolioSummary, Scope } from "../api";
import { css, dateFr, estDiscret, MASQUE, montant, montantSigne, nombre, onDiscret, pctPerso, qte, sensPerso } from "../format";
import { remember, state, type SortKey } from "../state";
import { chartColours, onThemeChange } from "../theme";
import { sortBy } from "./tri";

const SCOPES: Record<string, Scope> = { Tous: "ALL", PEA: "PEA", CTO: "CTO", Crypto: "CRYPTO" };

function cell<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className: string,
  text: string,
): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

type Position = PortfolioSummary["positions"][number];

const SORTED_ON: Record<SortKey, (position: Position) => string | number | undefined> = {
  titre: (position) => position.name,
  valeur: (position) => position.value,
  gain: (position) => position.gainPct,
};

/** The name, and under it how many shares are held. */
function titleCell(position: Position): HTMLTableCellElement {
  const td = cell("td", "", position.name);
  td.append(cell("span", "qte", position.held ?? `${qte(position.qty)} ${position.qty > 1 ? "titres" : "titre"}`));
  return td;
}

export function createGainsPanel(onSelect: (isin: string) => void, onScope: () => void) {
  const find = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
  const scopes = find("#compte");
  const periods = find("#periodes");
  const host = find("#courbe");
  const positions = find("#positions");

  /** The euro axis: hidden in discreet mode. */
  const axis = (value: number) => (estDiscret() ? MASQUE : nombre(value, 0));
  const chart = createChart(host, {
    autoSize: true,
    layout: {
      fontFamily: "'Barlow Semi Condensed', Barlow, sans-serif",
      fontSize: 12,
      attributionLogo: false,
    },
    grid: { vertLines: { visible: false } },
    rightPriceScale: { borderVisible: false, minimumWidth: 56 },
    timeScale: { borderVisible: false, minBarSpacing: 0.01 },
    crosshair: {
      mode: CrosshairMode.Magnet,
      vertLine: { labelVisible: false },
      horzLine: { visible: false, labelVisible: false },
    },
    handleScroll: false,
    handleScale: false,
    localization: { locale: "fr-FR", priceFormatter: axis },
  });
  const area = chart.addSeries(AreaSeries, {
    lineWidth: 2,
    priceLineVisible: false,
    lastValueVisible: false,
  });
  onDiscret(() => chart.applyOptions({ localization: { locale: "fr-FR", priceFormatter: axis } }));
  function paint(): void {
    chart.applyOptions(chartColours("transparent", "--texte-3"));
    const colour = css("--mm1");
    area.applyOptions({ lineColor: colour, topColor: `${colour}40`, bottomColor: `${colour}00` });
  }
  paint();
  onThemeChange(paint);
  const tip = cell("div", "tip", "");
  host.appendChild(tip);
  let curve: PortfolioSummary["curve"] = [];

  chart.subscribeCrosshairMove((event) => {
    const day = event.time as Time | undefined;
    const point = day === undefined ? undefined : curve.find((p) => p.day === day);
    if (!point || !event.point) {
      tip.style.display = "none";
      return;
    }
    const difference = point.value - curve[0].value;
    const line = (label: string, value: string, tone = "") => {
      const row = cell("div", "ligne", "");
      row.append(cell("span", "", label), cell("span", `num ${tone}`, value));
      return row;
    };
    tip.replaceChildren(
      cell("div", "titre", dateFr(point.day)),
      line("Valeur", montant(point.value, 0)),
      line("Depuis le début", montantSigne(difference, 0), sensPerso(difference)),
    );
    tip.style.display = "block";
    const left = event.point.x + 16 + tip.offsetWidth > host.clientWidth
      ? event.point.x - 16 - tip.offsetWidth
      : event.point.x + 16;
    tip.style.left = `${left}px`;
    tip.style.top = "4px";
  });

  function showScope(): void {
    scopes.querySelectorAll("button").forEach((button) => {
      button.setAttribute("aria-pressed", String(SCOPES[button.dataset.c!] === state.scope));
    });
  }

  scopes.addEventListener("click", (event) => {
    const button = (event.target as Element).closest("button");
    if (!button) return;
    remember("scope", SCOPES[button.dataset.c!]);
    showScope();
    onScope();
  });
  showScope();

  const heads = find("#triPositions");
  let held: Position[] = [];

  function showPositions(): void {
    heads.querySelectorAll("button").forEach((button) => {
      const th = button.parentElement!;
      if (button.dataset.tri !== state.positionSort.key) th.removeAttribute("aria-sort");
      else th.setAttribute("aria-sort", state.positionSort.desc ? "descending" : "ascending");
    });
    // The table is drawn again at every refresh: the row that had the keyboard keeps it.
    const focused = (document.activeElement as HTMLElement | null)?.dataset.isin;
    positions.replaceChildren(
      ...sortBy(held, SORTED_ON[state.positionSort.key], state.positionSort.desc).map((position) => {
        const row = cell("tr", "clic", "");
        const gain = position.gainPct;
        row.append(
          titleCell(position),
          cell("td", "num", position.unpriced ? "—" : montant(position.value, 0)),
          cell("td", gain === undefined ? "num" : `num ${sensPerso(gain)}`, pctPerso(gain)),
        );
        row.tabIndex = 0;
        row.dataset.isin = position.isin;
        if (position.held === undefined) simulationMenu(row, position.isin, true, row.cells[0], state.scope === "ALL" ? undefined : state.scope);
        row.addEventListener("click", () => onSelect(position.isin));
        row.addEventListener("keydown", (event) => {
          if (event.key === "Enter") onSelect(position.isin);
        });
        return row;
      }),
    );
    if (focused) positions.querySelector<HTMLElement>(`tr[data-isin="${CSS.escape(focused)}"]`)?.focus();
  }

  heads.addEventListener("click", (event) => {
    const button = (event.target as Element).closest("button");
    if (!button) return;
    const key = button.dataset.tri as SortKey;
    const current = state.positionSort;
    // First click: names from A to Z, figures from the largest. The next one turns it round.
    remember("positionSort", { key, desc: current.key === key ? !current.desc : key !== "titre" });
    showPositions();
  });

  return {
    /** Another broker opens: nothing of the last one stays, and all its accounts are shown. */
    reset(): void {
      showScope();
      periods.replaceChildren();
      curve = [];
      area.setData([]);
      held = [];
      showPositions();
    },
    show(summary: Pick<PortfolioSummary, "periods" | "curve" | "positions">): void {
      periods.replaceChildren(
        ...summary.periods.map((period) => {
          const row = document.createElement("li");
          row.append(
            cell("span", "", period.label),
            cell("span", `num ${sensPerso(period.gain)}`, montantSigne(period.gain, 0)),
            cell("span", `num ${sensPerso(period.gain)}`, pctPerso(period.pct)),
          );
          return row;
        }),
      );
      curve = summary.curve;
      host.style.display = curve.length ? "" : "none";
      area.setData(curve.map((point) => ({ time: point.day, value: point.value })));
      chart.timeScale().fitContent();
      held = summary.positions;
      showPositions();
    },
  };
}
