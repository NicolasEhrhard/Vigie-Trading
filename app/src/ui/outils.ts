// What the screens of step 5 share: building elements, reading what is typed and a small dialog.
// Texts are always set with `textContent`, never as HTML.
import { MOIS, nombre, signe } from "../format";

export function node<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text = "",
): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  if (className) created.className = className;
  if (text) created.textContent = text;
  return created;
}

export function button(label: string, onClick: () => void, className = "bouton"): HTMLButtonElement {
  const created = node("button", className, label);
  created.type = "button";
  created.addEventListener("click", onClick);
  return created;
}

/** A number typed with a comma or a point; `undefined` when it is not one, `null` when empty. */
export function lireNombre(text: string): number | null | undefined {
  const cleaned = text.trim().replace(/[\s  ]/g, "").replace("−", "-").replace(",", ".");
  if (!cleaned) return null;
  if (!/^[+-]?(\d+(\.\d*)?|\.\d+)$/.test(cleaned)) return undefined;
  const value = Number(cleaned);
  return Number.isFinite(value) ? value : undefined;
}

/** A label above an input or a list, tied to it for the screen readers. */
export function champ<T extends HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement>(
  label: string,
  input: T,
): { box: HTMLLabelElement; input: T } {
  const box = node("label", "champ");
  box.append(node("span", "lib", label), input);
  return { box, input };
}

export function saisie(type: "text" | "date" | "number" = "text", value = ""): HTMLInputElement {
  const input = node("input");
  input.type = type;
  input.value = value;
  input.autocomplete = "off";
  return input;
}

export function choix<T extends string>(options: readonly (readonly [T, string])[], value?: T): HTMLSelectElement {
  const list = node("select");
  for (const [key, label] of options) {
    const option = node("option", "", label);
    option.value = key;
    list.append(option);
  }
  if (value !== undefined) list.value = value;
  return list;
}

const CURRENCIES: Record<string, string> = { EUR: "€", USD: "$", GBP: "£", CHF: "CHF", JPY: "¥" };
export const devise = (code?: string) => (code ? (CURRENCIES[code] ?? code) : "");

/** « 28,05 Md $ »: the figures of companies are far too long otherwise. */
export function grand(value: number, currency?: string): string {
  const size = Math.abs(value);
  const [divisor, unit] =
    size >= 1e9 ? [1e9, " Md"] : size >= 1e6 ? [1e6, " M"] : size >= 1e3 ? [1e3, " k"] : [1, ""];
  const unitText = devise(currency);
  return `${nombre(value / divisor)}${unit}${unitText ? ` ${unitText}` : ""}`;
}

export const pctSigne = (value: number, unit = "%") => `${signe(value)}${nombre(Math.abs(value))} ${unit}`;
export const points = (value: number) => pctSigne(value, Math.abs(value) >= 2 ? "points" : "point");

/** « 26 nov. » from a `YYYY-MM-DD` day, for the axis of a small curve. */
export function jourCourt(day: string): string {
  const [, month, date] = day.split("-").map(Number);
  return `${date} ${MOIS[month - 1]}`;
}

export interface Dialogue {
  body: HTMLElement;
  close: () => void;
}

/**
 * A dialog over the page, closed by Escape or a click outside. The focus goes into it and comes
 * back to where it was.
 */
export function dialogue(title: string, actions: (close: () => void) => HTMLElement[]): Dialogue {
  const back = node("div", "dialogue-fond");
  back.dataset.ouvert = "true";
  const box = node("div", "dialogue");
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-modal", "true");
  box.setAttribute("aria-label", title);
  const header = node("header");
  header.append(node("h2", "", title));
  const body = node("div", "corps");
  const footer = node("footer");
  const before = document.activeElement as HTMLElement | null;
  const escape = (event: KeyboardEvent) => {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopImmediatePropagation();
    close();
  };
  function close(): void {
    document.removeEventListener("keydown", escape, true);
    back.remove();
    before?.focus();
  }
  footer.append(...actions(close));
  box.append(header, body, footer);
  back.append(box);
  back.addEventListener("mousedown", (event) => {
    if (event.target === back) close();
  });
  // The keys typed here are not the shortcuts of the application.
  box.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") event.stopPropagation();
  });
  document.addEventListener("keydown", escape, true);
  document.body.append(back);
  queueMicrotask(() => box.querySelector<HTMLElement>("input, select, textarea, button")?.focus());
  return { body, close };
}

/** Asks before something that cannot be undone. */
export function confirmer(title: string, text: string, action: string): Promise<boolean> {
  return new Promise((resolve) => {
    let answered = false;
    const answer = (value: boolean, close: () => void) => {
      answered = true;
      close();
      resolve(value);
    };
    const opened = dialogue(title, (close) => [
      button("Annuler", () => answer(false, close)),
      button(action, () => answer(true, close), "bouton principal"),
    ]);
    opened.body.append(node("p", "", text));
    // Closed by Escape or outside: that is a no.
    new MutationObserver((_, observer) => {
      if (opened.body.isConnected) return;
      observer.disconnect();
      if (!answered) resolve(false);
    }).observe(document.body, { childList: true });
  });
}
