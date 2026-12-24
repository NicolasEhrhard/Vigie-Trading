import { MASQUE, dateFr, estDiscret, nombre, parisDay, parisParts, signe } from "../../format";

export const KIND: Record<string, string> = { CFD: "CFD", SPREADBET: "Spread betting" };

export function node<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text = "",
): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

/** « 1 250,50 € » or « 1 250,50 USD »: an amount in the currency it is written in. Hidden when discreet. */
export function money(value: number, currency: string, withSign = false): string {
  if (estDiscret()) return `${MASQUE} ${currency === "EUR" ? "€" : currency}`;
  const unit = currency === "EUR" ? "€" : currency;
  return `${withSign ? signe(value) : value < 0 ? "−" : ""}${nombre(Math.abs(value))} ${unit}`;
}

/** « 15 déc. 2026 à 18:02 ». */
export function moment(ts: number): string {
  const { hour, minute } = parisParts(ts);
  const clock = [hour, minute].map((part) => String(part).padStart(2, "0")).join(":");
  return `${dateFr(parisDay(ts))} à ${clock}`;
}

export function figure(label: string, value: string, hint = "", tone = ""): HTMLElement {
  const tile = node("div", "chiffre-levier");
  tile.append(node("span", "discret", label), node("strong", `num ${tone}`, value));
  if (hint) tile.append(node("span", "discret", hint));
  return tile;
}
