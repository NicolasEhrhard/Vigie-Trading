import { simulationMenu } from "./simulationMenu";
import type { AccountKind, PriceUpdate, WatchItem } from "../api";
import { css, nombre, pct, sens } from "../format";
import { remember, state } from "../state";
import { KINDS } from "./assurance/positions";
import { sortBy } from "./tri";

type Group = WatchItem["group"];

/** Live prices move the lines at this pace, not at every message: a line must stay under the mouse. */
const REORDER_MS = 5000;

const GROUPS: [Group, string][] = [
  ["PEA", "Dans mon PEA"],
  ["CTO", "Dans mon CTO"],
  ["CRYPTO", "Dans mon Crypto"],
  ["WATCH", "Suivis"],
  ...KINDS,
];
/** The groups of the supports of a life insurance: no sheet, no simulation, no alert. */
const INSURED = new Set<Group>(KINDS.map(([kind]) => kind));

const FILTERS: Record<string, Group | null> = {
  Tous: null,
  PEA: "PEA",
  CTO: "CTO",
  Crypto: "CRYPTO",
  Suivi: "WATCH",
};

/**
 * Small curve of the day, from the previous close; green or red as the percentage next to it.
 * The curve is asked less often than the price: its end follows the price.
 */
export function drawSpark(canvas: HTMLCanvasElement, day: number[] = [], price?: number): void {
  const values = day.map((value, i) => (i === day.length - 1 ? (price ?? value) : value));
  const width = canvas.clientWidth;
  const height = canvas.clientHeight;
  const ratio = devicePixelRatio || 1;
  canvas.width = width * ratio;
  canvas.height = height * ratio;
  const context = canvas.getContext("2d");
  if (!context || values.length < 2) return;
  context.setTransform(ratio, 0, 0, ratio, 0, 0);
  const low = Math.min(...values);
  const high = Math.max(...values);
  context.beginPath();
  values.forEach((value, index) => {
    const x = (index / (values.length - 1)) * width;
    const y = 2 + (height - 4) * (1 - (value - low) / (high - low || 1));
    context.lineTo(x, y);
  });
  context.strokeStyle = css(values[values.length - 1] >= values[0] ? "--hausse" : "--baisse");
  context.lineWidth = 1.5;
  context.stroke();
}

function element(tag: string, className: string, text = ""): HTMLElement {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

function showQuote(row: Element, price?: number, change?: number, session?: string | null): void {
  const [priceLine, changeLine] = row.querySelectorAll(".droite > div");
  priceLine.textContent = price === undefined ? "" : nombre(price);
  changeLine.textContent = change === undefined ? "" : pct(change);
  // Nothing quoted today: « Fermé » takes the place of the curve, and the move, that of the last
  // session, loses its colour.
  row.classList.toggle("fermee", Boolean(session));
  changeLine.className = change === undefined ? "" : session ? "tres-discret" : sens(change);
}

export function createWatchlist(onSelect: (isin: string) => void) {
  const list = document.querySelector<HTMLUListElement>("#liste")!;
  const filters = document.querySelector<HTMLElement>("#filtreListe")!;
  const sorts = document.querySelector<HTMLElement>("#triListe")!;
  let items: WatchItem[] = [];
  let days: Record<string, number[]> = {};
  let selected: string | null = null;
  let filter: Group | null = null;

  function row(item: WatchItem): HTMLLIElement {
    const button = element("button", "ligne-titre");
    button.dataset.isin = item.isin;
    // The whole name, for the one that two lines cannot hold.
    button.title = item.name;
    button.setAttribute("aria-current", String(item.isin === selected));
    const names = element("span", "noms");
    names.append(element("div", "n", item.name), element("div", "p", item.exchangeLabel ?? ""));
    const quote = element("span", "droite num");
    quote.append(document.createElement("div"), document.createElement("div"));
    button.append(names, document.createElement("canvas"), element("span", "ferme", "Fermé"), quote);
    showQuote(button, item.price, item.dayChangePct, item.session);
    button.addEventListener("click", () => onSelect(item.isin));
    const line = document.createElement("li");
    line.appendChild(button);
    if (!INSURED.has(item.group)) {
      const account = item.group === "WATCH" ? undefined : (item.group as AccountKind);
      simulationMenu(line, item.isin, item.group !== "WATCH", line, account);
    }
    return line;
  }

  /** The groups on screen, each in the chosen order. */
  function shownGroups(): { title: string; members: WatchItem[] }[] {
    const { key, desc } = state.listSort;
    return GROUPS.filter(([group]) => filter === null || filter === group)
      .map(([group, title]) => {
        const members = items.filter((item) => item.group === group);
        return { title, members: key === "ordre" ? members : sortBy(members, (item) => item.dayChangePct, desc) };
      })
      .filter(({ members }) => members.length);
  }

  const order = () => shownGroups().flatMap(({ members }) => members.map((item) => item.isin)).join();
  let drawn = "";
  let reorder: number | undefined;

  function render(): void {
    const scroll = list.scrollTop;
    // The line that had the keyboard keeps it.
    const lines = () => [...list.querySelectorAll<HTMLElement>(".ligne-titre")];
    const held = lines().find((line) => line === document.activeElement)?.dataset.isin;
    list.replaceChildren();
    for (const { title, members } of shownGroups()) {
      list.appendChild(element("li", "groupe", title));
      for (const item of members) {
        const line = row(item);
        list.appendChild(line);
        drawSpark(line.querySelector("canvas")!, days[item.isin], item.price);
      }
    }
    drawn = order();
    list.scrollTop = scroll;
    if (held) lines().find((line) => line.dataset.isin === held)?.focus({ preventScroll: true });
  }

  function showSort(): void {
    const { key, desc } = state.listSort;
    sorts.querySelectorAll("button").forEach((button) => {
      const chosen = button.dataset.tri === key;
      button.setAttribute("aria-pressed", String(chosen));
      if (chosen) button.dataset.sens = desc ? "descending" : "ascending";
      else delete button.dataset.sens;
    });
  }

  sorts.addEventListener("click", (event) => {
    if (!(event.target as Element).closest("button")) return;
    const { key, desc } = state.listSort;
    // The largest rise first, then the largest fall first, then the list as it was.
    if (key === "ordre") remember("listSort", { key: "jour", desc: true });
    else if (desc) remember("listSort", { key, desc: false });
    else remember("listSort", { key: "ordre", desc: false });
    showSort();
    render();
  });
  showSort();

  function choose(button: HTMLButtonElement): void {
    filters.querySelectorAll("button").forEach((other) => {
      other.setAttribute("aria-pressed", String(other === button));
    });
    filter = FILTERS[button.dataset.f ?? "Tous"] ?? null;
    render();
  }
  filters.addEventListener("click", (event) => {
    const button = (event.target as Element).closest("button");
    if (button) choose(button);
  });

  return {
    /** Another broker opens: its whole list, and nothing of the last one. */
    reset(): void {
      items = [];
      days = {};
      choose(filters.querySelector("button")!);
    },
    show(next: WatchItem[]): void {
      items = next;
      render();
    },
    sparks(next: Record<string, number[]>): void {
      days = next;
      for (const item of items) {
        list
          .querySelectorAll(`.ligne-titre[data-isin="${CSS.escape(item.isin)}"] canvas`)
          .forEach((canvas) => drawSpark(canvas as HTMLCanvasElement, days[item.isin], item.price));
      }
    },
    select(isin: string): void {
      selected = isin;
      list.querySelectorAll<HTMLElement>(".ligne-titre").forEach((button) => {
        button.setAttribute("aria-current", String(button.dataset.isin === isin));
      });
    },
    prices(updates: PriceUpdate[]): void {
      for (const update of updates) {
        for (const item of items) {
          if (item.isin !== update.isin) continue;
          item.price = update.price;
          item.dayChangePct = update.dayChangePct;
          item.session = update.session ?? undefined;
        }
        list
          .querySelectorAll(`.ligne-titre[data-isin="${CSS.escape(update.isin)}"]`)
          .forEach((line) => {
            showQuote(line, update.price, update.dayChangePct, update.session);
            drawSpark(line.querySelector("canvas")!, days[update.isin], update.price);
          });
      }
      reorder ??= window.setTimeout(() => {
        reorder = undefined;
        if (order() !== drawn) render();
      }, REORDER_MS);
    },
  };
}
