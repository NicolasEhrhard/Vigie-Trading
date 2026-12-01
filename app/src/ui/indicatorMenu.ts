import type { Indicator } from "../state";

const MIN_PERIOD = 2;
const MAX_PERIOD = 400;

export function indicatorLabel(indicator: Indicator): string {
  switch (indicator.kind) {
    case "SMA":
      return `MM ${indicator.period}`;
    case "EMA":
      return `MME ${indicator.period}`;
    case "BOLL":
      return "Bollinger 20";
    case "RSI":
      return "RSI 14";
    case "MACD":
      return "MACD 12 26 9";
    case "VOLUME":
      return "Volume";
    case "TRADES":
      return "Mes achats et ventes";
  }
}

const FIXED: Indicator[] = [
  { id: "boll", kind: "BOLL", period: 20 },
  { id: "rsi", kind: "RSI", period: 14 },
  { id: "macd", kind: "MACD" },
  // Offered again once removed.
  { id: "volume", kind: "VOLUME" },
  { id: "trades", kind: "TRADES" },
];

export function createIndicatorMenu(
  current: () => Indicator[],
  add: (indicator: Indicator) => void,
) {
  const menu = document.createElement("div");
  menu.className = "menu-indicateurs";
  menu.hidden = true;
  document.body.appendChild(menu);

  function entry(label: string, choose: () => void): HTMLButtonElement {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = label;
    button.addEventListener("click", () => {
      choose();
    });
    return button;
  }

  function choose(indicator: Indicator): void {
    menu.hidden = true;
    if (!current().some((other) => other.id === indicator.id)) add(indicator);
  }

  function averageRow(kind: "SMA" | "EMA", label: string, suggested: number): HTMLElement {
    const row = document.createElement("form");
    const input = document.createElement("input");
    input.type = "number";
    input.min = String(MIN_PERIOD);
    input.max = String(MAX_PERIOD);
    input.step = "1";
    input.value = String(suggested);
    input.required = true;
    input.setAttribute("aria-label", `Période ${label}`);
    const button = document.createElement("button");
    button.type = "submit";
    button.textContent = label;
    row.append(button, input);
    row.addEventListener("submit", (event) => {
      event.preventDefault();
      const period = Number(input.value);
      choose({ id: `${kind.toLowerCase()}${period}`, kind, period });
    });
    return row;
  }

  function render(): void {
    const present = new Set(current().map((indicator) => indicator.id));
    menu.replaceChildren(
      averageRow("SMA", "MM", 100),
      averageRow("EMA", "MME", 20),
      ...FIXED.filter((indicator) => !present.has(indicator.id)).map((indicator) =>
        entry(indicatorLabel(indicator), () => choose(indicator)),
      ),
    );
  }

  document.addEventListener("click", (event) => {
    if (!menu.contains(event.target as Node)) menu.hidden = true;
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") menu.hidden = true;
  });

  return {
    toggle(anchor: HTMLElement): void {
      if (!menu.hidden) {
        menu.hidden = true;
        return;
      }
      render();
      menu.hidden = false;
      const box = anchor.getBoundingClientRect();
      const left = Math.min(box.left, innerWidth - menu.offsetWidth - 8);
      menu.style.left = `${left}px`;
      menu.style.top = `${box.bottom + 4}px`;
    },
  };
}
