import type { PriceUpdate, WatchItem } from "../api";
import { css, nombre, pct, sens } from "../format";

type Group = WatchItem["group"];

const GROUPS: [Group, string][] = [
  ["PEA", "Dans mon PEA"],
  ["CTO", "Dans mon CTO"],
  ["CRYPTO", "Dans mon Crypto"],
  ["WATCH", "Suivis"],
];

const FILTERS: Record<string, Group | null> = {
  Tous: null,
  PEA: "PEA",
  CTO: "CTO",
  Crypto: "CRYPTO",
  Suivi: "WATCH",
};

/** Small curve of the last daily closes. */
export function drawSpark(canvas: HTMLCanvasElement, values: number[]): void {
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

function showQuote(row: Element, price?: number, change?: number): void {
  const [priceLine, changeLine] = row.querySelectorAll(".droite > div");
  priceLine.textContent = price === undefined ? "" : nombre(price);
  changeLine.textContent = change === undefined ? "" : pct(change);
  changeLine.className = change === undefined ? "" : sens(change);
}

export function createWatchlist(onSelect: (isin: string) => void) {
  const list = document.querySelector<HTMLUListElement>("#liste")!;
  const filters = document.querySelector<HTMLElement>("#filtreListe")!;
  let items: WatchItem[] = [];
  let selected: string | null = null;
  let filter: Group | null = null;

  function row(item: WatchItem): HTMLLIElement {
    const button = element("button", "ligne-titre");
    button.dataset.isin = item.isin;
    button.setAttribute("aria-current", String(item.isin === selected));
    const names = element("span", "noms");
    names.append(element("div", "n", item.name), element("div", "p", item.exchangeLabel ?? ""));
    const quote = element("span", "droite num");
    quote.append(document.createElement("div"), document.createElement("div"));
    button.append(names, document.createElement("canvas"), quote);
    showQuote(button, item.price, item.dayChangePct);
    button.addEventListener("click", () => onSelect(item.isin));
    const line = document.createElement("li");
    line.appendChild(button);
    return line;
  }

  function render(): void {
    const scroll = list.scrollTop;
    list.replaceChildren();
    for (const [group, title] of GROUPS) {
      if (filter !== null && filter !== group) continue;
      const members = items.filter((item) => item.group === group);
      if (!members.length) continue;
      list.appendChild(element("li", "groupe", title));
      for (const item of members) {
        const line = row(item);
        list.appendChild(line);
        drawSpark(line.querySelector("canvas")!, item.spark);
      }
    }
    list.scrollTop = scroll;
  }

  filters.addEventListener("click", (event) => {
    const button = (event.target as Element).closest("button");
    if (!button) return;
    filters.querySelectorAll("button").forEach((other) => {
      other.setAttribute("aria-pressed", String(other === button));
    });
    filter = FILTERS[button.dataset.f ?? "Tous"] ?? null;
    render();
  });

  return {
    show(next: WatchItem[]): void {
      items = next;
      render();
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
        }
        list
          .querySelectorAll(`.ligne-titre[data-isin="${CSS.escape(update.isin)}"]`)
          .forEach((line) => showQuote(line, update.price, update.dayChangePct));
      }
    },
  };
}
