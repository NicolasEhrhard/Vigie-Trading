// A table that is filtered and sorted, in a box that scrolls under its header: for the long lists.
import { sortBy } from "./tri";

export interface Column<T> {
  title: string;
  num?: boolean;
  /** What the column is sorted by. */
  value: (row: T) => string | number | undefined;
  /** What it shows, and the class of its colour. */
  cell: (row: T) => [string, string?];
}

export interface GridOptions<T> {
  columns: Column<T>[];
  rows: T[];
  /** The column sorted at first, and whether from the largest. */
  sort: { column: number; desc: boolean };
  /** The gain or loss of a row: a filter on winners and losers, and the sum of what is shown. */
  result?: { of: (row: T) => number; write: (sum: number) => string };
  /** Another choice to filter by, from the values the rows take. */
  choice?: { label: string; of: (row: T) => string };
}

interface State {
  search: string;
  outcome: string;
  choice: string;
  column: number;
  desc: boolean;
}

/** What each grid was left on, so that a page drawn again keeps it. */
const states = new Map<string, State>();

/** Without accents nor case, as typed in the filter. */
const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

function element<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text = ""): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

function select(label: string, values: [string, string][], chosen: string, onChange: (value: string) => void): HTMLSelectElement {
  const created = element("select");
  created.setAttribute("aria-label", label);
  for (const [value, text] of values) {
    const option = element("option", "", text);
    option.value = value;
    created.append(option);
  }
  created.value = values.some(([value]) => value === chosen) ? chosen : "";
  created.addEventListener("change", () => onChange(created.value));
  return created;
}

export function grid<T>(key: string, options: GridOptions<T>): HTMLElement {
  const { columns, rows, result, choice } = options;
  const state = states.get(key) ?? { search: "", outcome: "", choice: "", ...options.sort };
  states.set(key, state);

  const root = element("div", "grille");
  const tools = element("div", "outils-grille");
  const search = element("input");
  search.type = "search";
  search.placeholder = "Filtrer…";
  search.setAttribute("aria-label", "Filtrer les lignes");
  search.value = state.search;
  search.addEventListener("input", () => {
    state.search = search.value;
    draw();
  });
  tools.append(search);
  if (choice) {
    const values = [...new Set(rows.map(choice.of))].sort((a, b) => a.localeCompare(b, "fr"));
    tools.append(
      select(choice.label, [["", choice.label], ...values.map((value): [string, string] => [value, value])], state.choice, (value) => {
        state.choice = value;
        draw();
      }),
    );
  }
  if (result) {
    tools.append(
      select("Résultat", [["", "Gains et pertes"], ["gains", "Gains seulement"], ["pertes", "Pertes seulement"]], state.outcome, (value) => {
        state.outcome = value;
        draw();
      }),
    );
  }
  const summary = element("span", "discret num");
  tools.append(summary);

  const table = element("table", "donnees");
  const head = element("tr");
  const headers = columns.map((column, rank) => {
    const th = element("th", column.num ? "num" : "texte");
    const button = element("button", "", column.title);
    button.type = "button";
    button.addEventListener("click", () => {
      // A first click shows the largest figure, or the names from A.
      state.desc = state.column === rank ? !state.desc : column.num === true;
      state.column = rank;
      draw();
    });
    th.append(button);
    head.append(th);
    return th;
  });
  const thead = element("thead");
  thead.append(head);
  const body = element("tbody");
  table.append(thead, body);
  const box = element("div", "defile-grille");
  box.append(table);
  root.append(tools, box);

  function draw(): void {
    const words = plain(state.search).split(/\s+/).filter(Boolean);
    const shown = rows.filter((row) => {
      if (choice && state.choice && choice.of(row) !== state.choice) return false;
      if (result && state.outcome && (state.outcome === "gains" ? result.of(row) <= 0 : result.of(row) >= 0)) return false;
      if (words.length === 0) return true;
      const line = plain(columns.map((column) => column.cell(row)[0]).join(" "));
      return words.every((word) => line.includes(word));
    });
    const sorted = sortBy(shown, columns[state.column].value, state.desc);
    body.replaceChildren(
      ...sorted.map((row) => {
        const line = element("tr");
        for (const column of columns) {
          const [text, style] = column.cell(row);
          line.append(element("td", `${column.num ? "num" : "texte"} ${style ?? ""}`, text));
        }
        return line;
      }),
    );
    headers.forEach((th, rank) => {
      if (rank === state.column) th.setAttribute("aria-sort", state.desc ? "descending" : "ascending");
      else th.removeAttribute("aria-sort");
    });
    const count = shown.length === rows.length ? `${rows.length} ligne${rows.length > 1 ? "s" : ""}` : `${shown.length} sur ${rows.length}`;
    const sum = result ? ` · total ${result.write(shown.reduce((total, row) => total + result.of(row), 0))}` : "";
    summary.textContent = `${count}${sum}`;
  }

  draw();
  return root;
}
