import type { Indicator } from "./state";

/** What the chart knows about each indicator: settings, lines and default colours. */
export interface Field {
  label: string;
  min: number;
  max: number;
  step: number;
  default: number;
}

export interface LineSlot {
  label: string;
  /** Theme variable used while the user has not chosen a colour. */
  fallback: string;
}

export interface Kind {
  /** Name offered in the menu. */
  name: string;
  /** The first field is the `period` of the indicator, the others are its `params`. */
  fields: Field[];
  lines: LineSlot[];
  width: 1 | 2 | 3;
  /** Drawn in its own pane under the prices. */
  pane: boolean;
}

const PERIOD: Field = { label: "Période", min: 2, max: 400, step: 1, default: 20 };
const period = (value: number): Field => ({ ...PERIOD, default: value });

export type Computed = Exclude<Indicator["kind"], "VOLUME" | "TRADES" | "EVENTS">;

export const KINDS: Record<Computed, Kind> = {
  SMA: {
    name: "Moyenne mobile",
    fields: [period(20)],
    lines: [{ label: "Courbe", fallback: "--mm1" }],
    width: 2,
    pane: false,
  },
  EMA: {
    name: "Moyenne mobile exponentielle",
    fields: [period(20)],
    lines: [{ label: "Courbe", fallback: "--mm1" }],
    width: 2,
    pane: false,
  },
  BOLL: {
    name: "Bollinger",
    fields: [period(20), { label: "Écart-type", min: 0.5, max: 5, step: 0.5, default: 2 }],
    lines: [{ label: "Bandes", fallback: "--texte-3" }],
    width: 1,
    pane: false,
  },
  RSI: {
    name: "RSI",
    fields: [period(14)],
    lines: [{ label: "Courbe", fallback: "--mm2" }],
    width: 2,
    pane: true,
  },
  MACD: {
    name: "MACD",
    fields: [
      period(12),
      { label: "Moyenne lente", min: 2, max: 400, step: 1, default: 26 },
      { label: "Signal", min: 2, max: 400, step: 1, default: 9 },
    ],
    lines: [
      { label: "MACD", fallback: "--mm1" },
      { label: "Signal", fallback: "--laiton" },
    ],
    width: 2,
    pane: true,
  },
  STOCH: {
    name: "Stochastique",
    fields: [
      period(14),
      { label: "Lissage %K", min: 1, max: 100, step: 1, default: 3 },
      { label: "Lissage %D", min: 1, max: 100, step: 1, default: 3 },
    ],
    lines: [
      { label: "%K", fallback: "--mm1" },
      { label: "%D", fallback: "--laiton" },
    ],
    width: 2,
    pane: true,
  },
  ATR: {
    name: "ATR (amplitude moyenne)",
    fields: [period(14)],
    lines: [{ label: "Courbe", fallback: "--mm2" }],
    width: 2,
    pane: true,
  },
};

/** Kinds that need only a click in the menu; the moving averages ask for a period. */
export const OFFERED: Computed[] = ["BOLL", "RSI", "MACD", "STOCH", "ATR"];

export function isComputed(indicator: Indicator): indicator is Indicator & { kind: Computed } {
  return indicator.kind in KINDS;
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
  return width === 1 || width === 2 || width === 3 ? width : KINDS[indicator.kind as Computed].width;
}

/** The value of field `index`, or its default. */
export function setting(indicator: Indicator, index: number): number {
  const kind = KINDS[indicator.kind as Computed];
  const field = kind.fields[index];
  const value = index === 0 ? indicator.period : indicator.params?.[index - 1];
  return typeof value === "number" && Number.isFinite(value) ? value : field.default;
}

export function settings(indicator: Indicator): number[] {
  return KINDS[indicator.kind as Computed].fields.map((_, index) => setting(indicator, index));
}

const number = (value: number) => String(value).replace(".", ",");

export function indicatorLabel(indicator: Indicator): string {
  switch (indicator.kind) {
    case "VOLUME":
      return "Volume";
    case "TRADES":
      return "Mes achats et ventes";
    case "EVENTS":
      return "Résultats et dividendes";
    case "SMA":
      return `MM ${setting(indicator, 0)}`;
    case "EMA":
      return `MME ${setting(indicator, 0)}`;
    case "BOLL": {
      const width = setting(indicator, 1);
      return width === 2 ? `Bollinger ${setting(indicator, 0)}` : `Bollinger ${setting(indicator, 0)} ×${number(width)}`;
    }
    case "RSI":
      return `RSI ${setting(indicator, 0)}`;
    case "MACD":
      return `MACD ${settings(indicator).join(" ")}`;
    case "STOCH":
      return `Stochastique ${settings(indicator).join(" ")}`;
    case "ATR":
      return `ATR ${setting(indicator, 0)}`;
  }
}

/** Id of a moving average: one per kind and period. */
export const averageId = (kind: "SMA" | "EMA", length: number) => `${kind.toLowerCase()}${length}`;

/** What the core is asked to compute. */
export function specOf(indicator: Indicator & { kind: Computed }) {
  const [first, ...others] = settings(indicator);
  return { id: indicator.id, kind: indicator.kind, period: first, params: others };
}
