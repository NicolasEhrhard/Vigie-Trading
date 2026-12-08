import { indicatorCatalog, type IndicatorDefinition, type IndicatorSpec } from "./api";
import type { Indicator } from "./state";

/** The indicators the core computes, by kind; read once at start. */
const definitions = new Map<string, IndicatorDefinition>();

export async function loadCatalog(): Promise<void> {
  for (const definition of await indicatorCatalog()) definitions.set(definition.kind, definition);
}

/** What the screen draws itself, from the candles and the operations. */
const OWN: Record<string, string> = {
  VOLUME: "Volume",
  TRADES: "Mes achats et ventes",
  EVENTS: "Résultats et dividendes",
};

/** Everything the list offers, by name. */
export function offered(): { kind: string; name: string; words: string }[] {
  const computed = [...definitions.values()].map(({ kind, name, short, search }) => ({
    kind,
    name,
    words: `${name} ${short} ${kind} ${search}`,
  }));
  const own = Object.entries(OWN).map(([kind, name]) => ({ kind, name, words: name }));
  return [...computed, ...own].sort((a, b) => a.name.localeCompare(b.name, "fr"));
}

export const definitionOf = (indicator: Indicator) => definitions.get(indicator.kind);
export const isComputed = (indicator: Indicator) => definitions.has(indicator.kind);
export const isKnown = (kind: string) => definitions.has(kind) || Object.keys(OWN).includes(kind);

/** A new indicator of this kind, with an id none of the `others` has. */
export function newIndicator(kind: string, others: Indicator[]): Indicator {
  const base = kind.toLowerCase();
  let id = base;
  for (let next = 2; others.some((other) => other.id === id); next++) id = `${base}-${next}`;
  return { id, kind };
}

/** Colours the user can pick from, besides the free choice. */
export const SWATCHES = [
  "#3987e5",
  "#9085e9",
  "#d4ae5a",
  "#2fb67c",
  "#e5484d",
  "#f08c3a",
  "#e255a1",
  "#2bb3c0",
];

export const WIDTHS = [1, 2, 3] as const;

const HEX = /^#[0-9a-f]{6}$/i;

/** A stored colour is only used when it really is one. */
export function safeColour(value: unknown): string | undefined {
  return typeof value === "string" && HEX.test(value) ? value : undefined;
}

export function safeWidth(indicator: Indicator): 1 | 2 | 3 {
  const width = indicator.width;
  if (width === 1 || width === 2 || width === 3) return width;
  // Bands and bundles of lines stay thin.
  const definition = definitionOf(indicator);
  const thin = definition?.colours[0]?.fallback === "--texte-3" || (definition?.series.length ?? 0) > 5;
  return thin ? 1 : 2;
}

/** The values of every field of a computed indicator, defaults included. */
export function settings(indicator: Indicator): number[] {
  return (definitionOf(indicator)?.fields ?? []).map((field, index) => {
    const value = index === 0 ? indicator.period : indicator.params?.[index - 1];
    return typeof value === "number" && Number.isFinite(value) ? value : field.default;
  });
}

const number = (value: number) => String(value).replace(".", ",");

/** The short name, then the whole settings and the others that were changed. */
export function indicatorLabel(indicator: Indicator): string {
  const definition = definitionOf(indicator);
  if (!definition) return OWN[indicator.kind] ?? indicator.kind;
  const values = settings(indicator);
  const parts = definition.fields.flatMap((field, index) => {
    const value = values[index];
    if (field.step === 1) return [number(value)];
    if (value === field.default) return [];
    const times = field.label === "Multiplicateur" || field.label === "Écart-type";
    return [`${times ? "×" : ""}${number(value)}`];
  });
  return [definition.short, ...parts].join(" ");
}

/** What the core is asked to compute. */
export function specOf(indicator: Indicator): IndicatorSpec {
  const [period, ...params] = settings(indicator);
  return { id: indicator.id, kind: indicator.kind, period, params };
}
