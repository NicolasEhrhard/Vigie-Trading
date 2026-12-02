import { CANDLE_TYPES, type CandleStyle, type CandleType } from "../state";
import { colourChoices } from "./colourChoices";

export const CANDLE_NAMES: Record<CandleType, string> = {
  bougies: "Bougies",
  creuses: "Bougies creuses",
  heikin: "Heikin-Ashi",
  barres: "Barres",
  ligne: "Ligne",
  aire: "Aire",
};

const NOTES: Partial<Record<CandleType, string>> = {
  heikin: "Bougies lissées, calculées à partir des cours. L'info-bulle garde les vrais prix.",
  creuses: "Creuse quand la clôture dépasse l'ouverture.",
};

interface Hooks {
  current: () => CandleStyle;
  /** Colours as drawn now, the theme's included. */
  drawn: () => { up: string; down: string; line: string };
  change: (style: CandleStyle) => void;
}

function element<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text = "",
): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

/** The panel opened by the "Bougies" button: kind of chart and its colours. */
export function createCandleEditor(hooks: Hooks) {
  const panel = element("div", "menu-indicateurs editeur-indicateur editeur-bougies");
  panel.hidden = true;
  panel.setAttribute("role", "dialog");
  document.body.appendChild(panel);
  let anchorOf: () => HTMLElement | null = () => null;

  function close(): void {
    panel.hidden = true;
  }

  function render(): void {
    const style = hooks.current();
    const shown = hooks.drawn();
    const children: HTMLElement[] = [];

    const types = element("div", "types");
    for (const type of CANDLE_TYPES) {
      const button = element("button", "", CANDLE_NAMES[type]);
      button.type = "button";
      button.setAttribute("aria-pressed", String(style.type === type));
      button.addEventListener("click", () => hooks.change({ ...style, type }));
      types.appendChild(button);
    }
    children.push(types);
    const note = NOTES[style.type];
    if (note) children.push(element("div", "discret note", note));

    const curve = style.type === "ligne" || style.type === "aire";
    const slots = curve
      ? ([["Courbe", "line"]] as const)
      : ([
          ["Hausse", "up"],
          ["Baisse", "down"],
        ] as const);
    for (const [label, key] of slots) {
      const row = element("div", "rangee");
      row.append(element("span", "discret", label));
      row.appendChild(
        colourChoices(label, style[key], shown[key], (colour) => {
          const next = { ...style };
          if (colour === null) delete next[key];
          else next[key] = colour;
          hooks.change(next);
        }),
      );
      children.push(row);
    }

    const actions = element("div", "rangee actions");
    const reset = element("button", "discret", "Réglages d'origine");
    reset.type = "button";
    reset.hidden = style.type === "bougies" && !style.up && !style.down && !style.line;
    reset.addEventListener("click", () => hooks.change({ type: "bougies" }));
    actions.appendChild(reset);
    children.push(actions);

    panel.replaceChildren(...children);
    place();
  }

  function place(): void {
    const anchor = anchorOf();
    if (!anchor) return;
    const box = anchor.getBoundingClientRect();
    const left = Math.max(8, Math.min(box.left, innerWidth - panel.offsetWidth - 8));
    const top =
      box.bottom + 4 + panel.offsetHeight > innerHeight
        ? Math.max(8, box.top - 4 - panel.offsetHeight)
        : box.bottom + 4;
    panel.style.left = `${left}px`;
    panel.style.top = `${top}px`;
  }

  // The path is read when the click is dispatched, so a panel redrawn by the click still counts.
  document.addEventListener("click", (event) => {
    if (!event.composedPath().includes(panel)) close();
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !panel.hidden) close();
  });
  addEventListener("resize", close);

  return {
    /** `from` finds the button again after the toolbar was drawn anew. */
    toggle(from: () => HTMLElement | null): void {
      if (!panel.hidden) {
        close();
        return;
      }
      anchorOf = from;
      panel.hidden = false;
      render();
    },
    /** Draws the panel again after the style changed. */
    refresh(): void {
      if (!panel.hidden) render();
    },
    close,
  };
}
