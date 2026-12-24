import type { PriceUpdate, WatchItem } from "../api";
import { nombre, pct, sens } from "../format";
import { drawSpark } from "./watchlist";

function span(className: string, text = ""): HTMLSpanElement {
  const created = document.createElement("span");
  created.className = className;
  created.textContent = text;
  return created;
}

function showQuote(block: Element, price?: number, change?: number, session?: string | null): void {
  const [priceText, changeText] = block.querySelectorAll(".v > span");
  priceText.textContent = price === undefined ? "" : nombre(price);
  changeText.textContent = change === undefined ? "" : pct(change);
  block.classList.toggle("fermee", Boolean(session));
  changeText.className = change === undefined ? "" : session ? "tres-discret" : sens(change);
}

/** One block per instrument of the list, shown in full screen. */
export function createRibbon(onSelect: (isin: string) => void) {
  const ribbon = document.querySelector<HTMLElement>("#ruban")!;
  let items: WatchItem[] = [];
  let days: Record<string, number[]> = {};
  let selected: string | null = null;

  function render(): void {
    const scroll = ribbon.scrollLeft;
    ribbon.querySelectorAll(".tic").forEach((block) => block.remove());
    // Nothing can be measured while the ribbon is not on screen.
    if (!ribbon.offsetParent) return;
    for (const item of items) {
      const block = document.createElement("button");
      block.type = "button";
      block.className = "tic";
      block.dataset.isin = item.isin;
      block.setAttribute("aria-current", String(item.isin === selected));
      const canvas = document.createElement("canvas");
      const quote = span("v num");
      quote.append(span(""), " ", span(""));
      block.append(span("n", item.name), canvas, span("ferme", "Fermé"), quote);
      showQuote(block, item.price, item.dayChangePct, item.session);
      block.addEventListener("click", () => onSelect(item.isin));
      ribbon.appendChild(block);
      drawSpark(canvas, days[item.isin], item.price);
    }
    ribbon.scrollLeft = scroll;
  }

  return {
    /** An instrument held in two accounts appears once. */
    show(next: WatchItem[]): void {
      items = [...new Map(next.map((item) => [item.isin, item])).values()];
      render();
    },
    render,
    sparks(next: Record<string, number[]>): void {
      days = next;
      for (const item of items) {
        const canvas = ribbon.querySelector<HTMLCanvasElement>(
          `.tic[data-isin="${CSS.escape(item.isin)}"] canvas`,
        );
        if (canvas) drawSpark(canvas, days[item.isin], item.price);
      }
    },
    select(isin: string): void {
      selected = isin;
      ribbon.querySelectorAll<HTMLElement>(".tic").forEach((block) => {
        block.setAttribute("aria-current", String(block.dataset.isin === isin));
      });
    },
    prices(updates: PriceUpdate[]): void {
      for (const update of updates) {
        const item = items.find((other) => other.isin === update.isin);
        if (!item) continue;
        item.price = update.price;
        item.dayChangePct = update.dayChangePct;
        item.session = update.session ?? undefined;
        const block = ribbon.querySelector(`.tic[data-isin="${CSS.escape(update.isin)}"]`);
        if (!block) continue;
        showQuote(block, update.price, update.dayChangePct, update.session);
        drawSpark(block.querySelector("canvas")!, days[update.isin], update.price);
      }
    },
  };
}
