import { averageId, indicatorLabel, KINDS, OFFERED } from "../indicatorCatalog";
import type { Indicator } from "../state";

const ADDABLE: Indicator[] = [
  ...OFFERED.map((kind): Indicator => ({ id: kind.toLowerCase(), kind })),
  // Offered again once removed.
  { id: "volume", kind: "VOLUME" },
  { id: "trades", kind: "TRADES" },
  { id: "events", kind: "EVENTS" },
];

export function createIndicatorMenu(
  current: () => Indicator[],
  add: (indicator: Indicator) => void,
  /** Whether it makes sense for the instrument on screen. */
  fits: (indicator: Indicator) => boolean,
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
    if (!current().some((other) => other.id === indicator.id && !other.hidden)) add(indicator);
  }

  function averageRow(kind: "SMA" | "EMA", label: string): HTMLElement {
    const field = KINDS[kind].fields[0];
    const row = document.createElement("form");
    const input = document.createElement("input");
    input.type = "number";
    input.min = String(field.min);
    input.max = String(field.max);
    input.step = "1";
    input.value = String(kind === "SMA" ? 100 : 20);
    input.required = true;
    input.setAttribute("aria-label", `Période ${label}`);
    const button = document.createElement("button");
    button.type = "submit";
    button.textContent = label;
    row.append(button, input);
    row.addEventListener("submit", (event) => {
      event.preventDefault();
      const period = Number(input.value);
      choose({ id: averageId(kind, period), kind, period });
    });
    return row;
  }

  function render(): void {
    const present = new Set(current().map((indicator) => indicator.id));
    menu.replaceChildren(
      averageRow("SMA", "MM"),
      averageRow("EMA", "MME"),
      ...ADDABLE.filter((indicator) => !present.has(indicator.id) && fits(indicator)).map((indicator) =>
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
    close(): void {
      menu.hidden = true;
    },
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
