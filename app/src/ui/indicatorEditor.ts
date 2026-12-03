import {
  averageId,
  indicatorLabel,
  KINDS,
  safeColour,
  safeWidth,
  settings,
  WIDTHS,
  type Computed,
} from "../indicatorCatalog";
import type { Indicator } from "../state";
import { colourChoices } from "./colourChoices";

interface Hooks {
  current: () => Indicator[];
  /** Colour of each line as drawn now, the theme's included. */
  drawn: (indicator: Indicator) => string[];
  /** `previous` is the id before the change: an average changes id with its period. */
  change: (previous: string, next: Indicator) => void;
  remove: (id: string) => void;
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

/** The panel opened from a pill: settings, colours and thickness of one indicator. */
export function createIndicatorEditor(hooks: Hooks) {
  const panel = element("div", "menu-indicateurs editeur-indicateur");
  panel.hidden = true;
  panel.setAttribute("role", "dialog");
  document.body.appendChild(panel);

  let openId: string | null = null;
  let anchorOf: (id: string) => HTMLElement | null = () => null;
  let problem = "";

  const target = () => hooks.current().find((indicator) => indicator.id === openId);

  function close(): void {
    panel.hidden = true;
    openId = null;
    problem = "";
  }

  /** Replaces the indicator; `null` colour or width go back to the theme's. */
  function commit(next: Indicator): void {
    const previous = openId;
    if (previous === null) return;
    const clash = hooks.current().some((other) => other.id === next.id && other.id !== previous);
    if (clash) {
      problem = "Cet indicateur existe déjà avec cette période.";
      render();
      return;
    }
    problem = "";
    openId = next.id;
    hooks.change(previous, next);
  }

  function withSetting(indicator: Indicator & { kind: Computed }, index: number, value: number): Indicator {
    const values = settings(indicator);
    values[index] = value;
    const [period, ...params] = values;
    const next: Indicator = { ...indicator, period, params };
    if (indicator.kind === "SMA" || indicator.kind === "EMA") next.id = averageId(indicator.kind, period);
    return next;
  }

  function checkSettings(indicator: Indicator & { kind: Computed }, index: number, value: number): string {
    const field = KINDS[indicator.kind].fields[index];
    if (!Number.isFinite(value) || value < field.min || value > field.max) {
      return `${field.label} : entre ${field.min} et ${field.max}.`;
    }
    if (field.step === 1 && !Number.isInteger(value)) return `${field.label} : un nombre entier.`;
    if (indicator.kind === "MACD") {
      const [fast, slow] = settings(withSetting(indicator, index, value));
      if (fast >= slow) return "La moyenne rapide doit être plus courte que la lente.";
    }
    return "";
  }

  function colourRow(indicator: Indicator & { kind: Computed }, slot: number): HTMLElement {
    const line = KINDS[indicator.kind].lines[slot];
    const shown = hooks.drawn(indicator)[slot];
    const chosen = safeColour(indicator.colors?.[slot]);
    const row = element("div", "rangee");
    row.append(element("span", "discret", line.label));
    row.appendChild(
      colourChoices(line.label, chosen, shown, (colour) => {
        const colors = KINDS[indicator.kind].lines.map((_, index) => indicator.colors?.[index] ?? null);
        colors[slot] = colour;
        commit({ ...indicator, colors: colors.every((value) => value === null) ? undefined : colors });
      }),
    );
    return row;
  }

  /** « Résultats et dividendes » has no setting but what to show. */
  function renderEvents(indicator: Indicator): void {
    const boxes = (
      [
        ["results", "Résultats"],
        ["dividends", "Dividendes"],
      ] as const
    ).map(([name, label]) => {
      const row = element("label", "rangee");
      const input = element("input");
      input.type = "checkbox";
      input.checked = indicator[name] !== false;
      input.addEventListener("change", () => commit({ ...indicator, [name]: input.checked }));
      row.append(element("span", "discret", label), input);
      return row;
    });
    const actions = element("div", "rangee actions");
    actions.append(removeButton(indicator.id));
    panel.replaceChildren(element("div", "titre", indicatorLabel(indicator)), ...boxes, actions);
    place();
  }

  function removeButton(id: string): HTMLButtonElement {
    const remove = element("button", "retirer", "Retirer");
    remove.type = "button";
    remove.addEventListener("click", () => {
      close();
      hooks.remove(id);
    });
    return remove;
  }

  function render(): void {
    const indicator = target();
    if (indicator?.kind === "EVENTS") {
      renderEvents(indicator);
      return;
    }
    if (!indicator || !(indicator.kind in KINDS)) {
      close();
      return;
    }
    const computed = indicator as Indicator & { kind: Computed };
    const kind = KINDS[computed.kind];
    const children: HTMLElement[] = [element("div", "titre", indicatorLabel(computed))];

    const values = settings(computed);
    kind.fields.forEach((field, index) => {
      const row = element("label", "rangee");
      row.append(element("span", "discret", field.label));
      const input = element("input");
      input.type = "number";
      input.min = String(field.min);
      input.max = String(field.max);
      input.step = String(field.step);
      input.value = String(values[index]);
      input.setAttribute("aria-label", field.label);
      input.addEventListener("change", () => {
        const value = Number(input.value);
        const found = input.value === "" ? "Valeur manquante." : checkSettings(computed, index, value);
        if (found) {
          problem = found;
          render();
          return;
        }
        if (value !== values[index]) commit(withSetting(computed, index, value));
      });
      row.appendChild(input);
      children.push(row);
    });

    for (let slot = 0; slot < kind.lines.length; slot++) children.push(colourRow(computed, slot));

    const thickness = element("div", "rangee");
    thickness.append(element("span", "discret", "Épaisseur"));
    const segments = element("div", "segments");
    for (const width of WIDTHS) {
      const button = element("button", "", String(width));
      button.type = "button";
      button.setAttribute("aria-pressed", String(safeWidth(computed) === width));
      button.addEventListener("click", () => commit({ ...computed, width }));
      segments.appendChild(button);
    }
    thickness.appendChild(segments);
    children.push(thickness);

    if (problem) {
      const alert = element("div", "erreur", problem);
      alert.setAttribute("role", "alert");
      children.push(alert);
    }

    const actions = element("div", "rangee actions");
    const customised = computed.colors !== undefined || computed.width !== undefined;
    const reset = element("button", "discret", "Réglages d'origine");
    reset.type = "button";
    reset.hidden = !customised;
    reset.addEventListener("click", () => commit({ ...computed, colors: undefined, width: undefined }));
    actions.append(reset, removeButton(computed.id));
    children.push(actions);
    panel.replaceChildren(...children);
    place();
  }

  function place(): void {
    const anchor = openId === null ? null : anchorOf(openId);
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
    if (event.key === "Escape" && !panel.hidden) {
      close();
      event.stopPropagation();
    }
  });
  addEventListener("resize", close);

  return {
    toggle(id: string, anchor: (id: string) => HTMLElement | null): void {
      if (!panel.hidden && openId === id) {
        close();
        return;
      }
      openId = id;
      anchorOf = anchor;
      problem = "";
      panel.hidden = false;
      render();
    },
    /** Draws the panel again after the indicators changed, and follows its pill. */
    refresh(): void {
      if (!panel.hidden) render();
    },
    close,
  };
}
