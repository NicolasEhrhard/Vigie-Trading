// The small builders the contents of the tiles are made of, shared by every page of dashboards.
import type { Tile } from "../state";
import { node } from "./bilanView";
import type { Mounted } from "./dashboardGrid";

// ---- The tooltip shared by every tile ----

let tip: HTMLElement | null = null;

export function hideTip(): void {
  if (tip) tip.style.display = "none";
}

/** Shows next to the pointer what `content` gives. */
export function hover(target: Element, content: (event: MouseEvent) => (Node | string)[]): void {
  target.addEventListener("mousemove", (event) => {
    const at = event as MouseEvent;
    if (!tip) {
      tip = node("div", "tip tb-tip");
      document.body.appendChild(tip);
    }
    tip.replaceChildren(...content(at));
    tip.style.display = "block";
    const width = tip.offsetWidth;
    const left = at.clientX + 14 + width > window.innerWidth ? at.clientX - 14 - width : at.clientX + 14;
    tip.style.left = `${left}px`;
    tip.style.top = `${Math.min(at.clientY + 12, window.innerHeight - tip.offsetHeight - 8)}px`;
  });
  target.addEventListener("mouseleave", hideTip);
}

export const title = (text: string) => node("div", "titre", text);

// ---- Small builders ----

/** A content that is simply rebuilt at every refresh. */
export function simple<D, C>(build: (data: D, tile: Tile, context: C) => Node[]) {
  return (body: HTMLElement, tile: Tile, context: C): Mounted<D> => ({
    draw: (data) => body.replaceChildren(...build(data, tile, context)),
  });
}

export const empty = (text: string) => node("p", "tb-rien", text);

export function table(head: string[], rows: HTMLTableRowElement[]): HTMLTableElement {
  const result = node("table", "donnees");
  const heading = node("tr");
  // A column of text has its title on the left too.
  heading.append(...head.map((text, at) => node("th", rows[0]?.cells[at]?.classList.contains("g") ? "g" : "", text)));
  const top = node("thead");
  top.appendChild(heading);
  const body = node("tbody");
  body.append(...rows);
  result.append(top, body);
  return result;
}

export function tr(...cells: HTMLTableCellElement[]): HTMLTableRowElement {
  const line = node("tr");
  line.append(...cells);
  return line;
}

export const td = (text: string, className = "num") => node("td", className, text);

/** A row that opens the sheet of its instrument. */
export function opens(line: HTMLElement, isin: string, context: { openSheet: (isin: string) => void }): void {
  line.classList.add("clic");
  line.tabIndex = 0;
  line.addEventListener("click", () => context.openSheet(isin));
  line.addEventListener("keydown", (event) => {
    if (event.key === "Enter") context.openSheet(isin);
  });
}

export function list(items: HTMLElement[]): HTMLUListElement {
  const result = node("ul", "tb-liste");
  result.append(...items);
  return result;
}

export function figure(value: string, detail: Node | string, tone = ""): HTMLElement[] {
  const line = node("div", "tb-detail");
  line.append(detail);
  return [node("div", `tb-chiffre num ${tone}`, value), line];
}

/** Columns of one value each, above and below zero. */
export function bars(
  values: { label: string; value: number; lines: () => Node[] }[],
  onlyPositive: boolean,
): HTMLElement {
  const biggest = Math.max(0, ...values.map((entry) => Math.abs(entry.value)));
  const negative = !onlyPositive && values.some((entry) => entry.value < 0);
  const chart = node("div", `tb-barres${onlyPositive ? " calmes" : ""}`);
  chart.append(
    ...values.map((entry) => {
      const column = node("div", "col");
      const up = node("div", "plus");
      const down = node("div", "moins");
      down.hidden = !negative;
      const fill = node("i");
      fill.style.height = `${biggest > 0 ? (Math.abs(entry.value) / biggest) * 100 : 0}%`;
      (entry.value >= 0 ? up : down).appendChild(fill);
      column.append(up, down, node("span", "", entry.label));
      hover(column, entry.lines);
      return column;
    }),
  );
  const zone = node("div", "tb-zone");
  zone.appendChild(chart);
  return zone;
}
