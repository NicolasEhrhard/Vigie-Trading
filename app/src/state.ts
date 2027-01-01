import { settingsGet, settingsSet, type Scope, type Unit } from "./api";
import { isKnown, loadCatalog } from "./indicatorCatalog";

export type Mode = "desk" | "focus";
export const VIEWS = ["marches", "bilan", "fiche", "fiscalite", "actualites", "projection", "screener", "courtier", "marge", "historique", "contrat", "operations", "comptes", "depenses"] as const;
export type View = (typeof VIEWS)[number];
export const BILAN_RANGES = ["1M", "3M", "YTD", "1A", "Tout"] as const;
export type BilanRange = (typeof BILAN_RANGES)[number];
export const BILAN_BENCHMARKS = ["NONE", "MSCI_WORLD", "SP500", "CAC40"] as const;
export type BilanBenchmark = (typeof BILAN_BENCHMARKS)[number];
export const BILAN_AXES = ["account", "kind", "sector", "country"] as const;
export type BilanAxis = (typeof BILAN_AXES)[number];
/** The Bilan or the Fiscalité as one long page, or as dashboards made of tiles. */
export const PAGE_MODES = ["page", "tuiles"] as const;
export type PageMode = (typeof PAGE_MODES)[number];

/** One tile of a dashboard; without `widget` it is still empty. */
export interface Tile {
  /** Columns and rows of the grid it covers. */
  w: number;
  h: number;
  widget?: string;
  /** The split of a tile « Répartition » or « Écart à ma cible ». */
  axis?: BilanAxis;
  /** The goal of a tile « Objectif ». */
  goal?: number;
}

export interface Dashboards {
  /** The one shown: a template, or the id of one of `own`. */
  current: string;
  /** The tiles of the dashboards that were changed, by id. */
  layouts: Record<string, Tile[]>;
  /** Those the user created and named. */
  own: { id: string; name: string }[];
}

export const FICHE_RANGES = ["1M", "3M", "6M", "1A", "Max"] as const;
export type FicheRange = (typeof FICHE_RANGES)[number];

export const SORT_KEYS = ["titre", "valeur", "gain"] as const;
export type SortKey = (typeof SORT_KEYS)[number];

/** Order of the positions of « Mes gains ». */
export interface PositionSort {
  key: SortKey;
  desc: boolean;
}

export const LIST_SORT_KEYS = ["ordre", "jour"] as const;
export type ListSortKey = (typeof LIST_SORT_KEYS)[number];

/** Order of « Mes titres », inside each group; « ordre » is the one the list arrives in. */
export interface ListSort {
  key: ListSortKey;
  desc: boolean;
}

/** Choices of the main chart of the sheet, shared by every instrument. */
export interface FicheChart {
  type: "aire" | "bougies";
  sma50: boolean;
  sma200: boolean;
  range: FicheRange;
}

export const CANDLE_TYPES = ["bougies", "creuses", "heikin", "barres", "ligne", "aire"] as const;
export type CandleType = (typeof CANDLE_TYPES)[number];

/** How the prices of the main chart are drawn. A missing colour is the theme's. */
export interface CandleStyle {
  type: CandleType;
  /** Rising candles, bars and volume. */
  up?: string;
  /** Falling candles, bars and volume. */
  down?: string;
  /** Line and area. */
  line?: string;
}

/** What the main chart is compared with: an index or an ISIN; an empty target means nothing. */
export interface Comparison {
  target: string;
  name: string;
}

/**
 * Volume and trades are drawn from the candles, results and dividends over them; the others are
 * computed by the core.
 */
export interface Indicator {
  id: string;
  /** A kind of the catalogue, or "VOLUME", "TRADES" or "EVENTS". */
  kind: string;
  period?: number;
  /** The other settings, see `indicatorCatalog`. */
  params?: number[];
  /** One colour per line (#rrggbb); missing means the colour of the theme. */
  colors?: (string | null)[];
  width?: 1 | 2 | 3;
  /** Kept with its settings but not drawn. */
  hidden?: boolean;
  /** The two boxes of « Résultats et dividendes »; missing means ticked. */
  results?: boolean;
  dividends?: boolean;
}

const EVENTS: Indicator = { id: "events", kind: "EVENTS" };

const FIRST_INDICATORS: Indicator[] = [
  { id: "sma20", kind: "SMA", period: 20 },
  { id: "sma50", kind: "SMA", period: 50 },
  { id: "rsi", kind: "RSI", period: 14 },
  { id: "volume", kind: "VOLUME" },
  { id: "trades", kind: "TRADES" },
  EVENTS,
];

/** Where a broker was left. */
export interface Place {
  page: View;
  isin?: string;
}

interface State {
  isin: string | null;
  mode: Mode;
  /** The side panels folded away by the user: the list on the left, « Mes gains » on the right. */
  sansListe: boolean;
  sansGains: boolean;
  unit: Unit;
  scope: Scope;
  positionSort: PositionSort;
  listSort: ListSort;
  indicators: Indicator[];
  candleStyle: CandleStyle;
  compare: Comparison;
  view: View;
  ficheIsin: string | null;
  /** The connection whose space is shown (« Mes courtiers »); null while there is none. */
  courtier: string | null;
  /**
   * The broker of cash accounts the pages show: the one chosen or, in the space of a leveraged
   * one, the last that was. The icon of the notification area reads it too.
   */
  courtierComptant: string | null;
  /** The connections in the order of their tabs, once the person moved one. */
  ordreCourtiers: string[];
  /** The page and the instrument each broker was left on, by connection. */
  placeCourtiers: Record<string, Place>;
  bilanScope: Scope;
  bilanRange: BilanRange;
  bilanBenchmark: BilanBenchmark;
  bilanAxis: BilanAxis;
  bilanMode: PageMode;
  dashboards: Dashboards;
  fiscMode: PageMode;
  fiscDashboards: Dashboards;
  ficheChart: FicheChart;
}

export const state: Readonly<State> = {
  isin: null,
  mode: "desk",
  sansListe: false,
  sansGains: false,
  unit: "1d",
  scope: "ALL",
  positionSort: { key: "valeur", desc: true },
  listSort: { key: "ordre", desc: false },
  indicators: FIRST_INDICATORS,
  candleStyle: { type: "bougies" },
  compare: { target: "", name: "" },
  view: "marches",
  ficheIsin: null,
  courtier: null,
  courtierComptant: null,
  ordreCourtiers: [],
  placeCourtiers: {},
  bilanScope: "ALL",
  bilanRange: "YTD",
  bilanBenchmark: "MSCI_WORLD",
  bilanAxis: "account",
  bilanMode: "page",
  dashboards: { current: "essentiel", layouts: {}, own: [] },
  fiscMode: "page",
  fiscDashboards: { current: "essentiel", layouts: {}, own: [] },
  ficheChart: { type: "aire", sma50: true, sma200: true, range: "6M" },
};

export async function loadState(): Promise<void> {
  // The saved indicators are checked against it.
  await loadCatalog();
  const read = async <K extends keyof State>(key: K, parse: (text: string) => State[K] | null) => {
    const text = await settingsGet(`ui.${key}`);
    const value = text === null ? null : parse(text);
    if (value !== null) (state as State)[key] = value;
  };
  const oneOf =
    <T extends string>(...values: readonly T[]) =>
    (text: string) =>
      values.find((value) => value === text) ?? null;

  await Promise.all([
    read("isin", (text) => text),
    read("mode", oneOf<Mode>("desk", "focus")),
    read("sansListe", (text) => (text === "true" ? true : text === "false" ? false : null)),
    read("sansGains", (text) => (text === "true" ? true : text === "false" ? false : null)),
    read("unit", oneOf<Unit>("1m", "5m", "15m", "1h", "1d", "1w", "1mo")),
    read("scope", oneOf<Scope>("ALL", "PEA", "CTO", "CRYPTO")),
    read("positionSort", (text) => {
      try {
        const saved = JSON.parse(text) as Partial<PositionSort>;
        const key = SORT_KEYS.find((value) => value === saved.key);
        return key ? { key, desc: saved.desc === true } : null;
      } catch {
        return null;
      }
    }),
    read("listSort", (text) => {
      try {
        const saved = JSON.parse(text) as Partial<ListSort>;
        const key = LIST_SORT_KEYS.find((value) => value === saved.key);
        return key ? { key, desc: saved.desc === true } : null;
      } catch {
        return null;
      }
    }),
    read("view", oneOf(...VIEWS)),
    read("courtier", (text) => text),
    read("courtierComptant", (text) => text),
    read("ordreCourtiers", (text) => {
      try {
        const saved: unknown = JSON.parse(text);
        return Array.isArray(saved) ? saved.filter((id) => typeof id === "string") : null;
      } catch {
        return null;
      }
    }),
    read("placeCourtiers", (text) => {
      try {
        const saved = JSON.parse(text) as Record<string, Partial<Place>>;
        const places: Record<string, Place> = {};
        for (const [id, place] of Object.entries(saved)) {
          const page = VIEWS.find((view) => view === place?.page);
          if (page) places[id] = { page, isin: typeof place.isin === "string" ? place.isin : undefined };
        }
        return places;
      } catch {
        return null;
      }
    }),
    read("ficheIsin", (text) => text),
    read("bilanScope", oneOf<Scope>("ALL", "PEA", "CTO", "CRYPTO")),
    read("bilanRange", oneOf(...BILAN_RANGES)),
    read("bilanBenchmark", oneOf(...BILAN_BENCHMARKS)),
    read("bilanAxis", oneOf(...BILAN_AXES)),
    read("bilanMode", oneOf(...PAGE_MODES)),
    read("dashboards", parseDashboards),
    read("fiscMode", oneOf(...PAGE_MODES)),
    read("fiscDashboards", parseDashboards),
    read("ficheChart", (text) => {
      try {
        const saved = JSON.parse(text) as Partial<FicheChart>;
        const range = FICHE_RANGES.find((value) => value === saved.range);
        if (!range || (saved.type !== "aire" && saved.type !== "bougies")) return null;
        return { type: saved.type, sma50: saved.sma50 !== false, sma200: saved.sma200 !== false, range };
      } catch {
        return null;
      }
    }),
    read("compare", (text) => {
      try {
        const { target, name } = JSON.parse(text) as Partial<Comparison>;
        return typeof target === "string" && typeof name === "string" ? { target, name } : null;
      } catch {
        return null;
      }
    }),
    read("candleStyle", (text) => {
      try {
        const saved = JSON.parse(text) as Partial<CandleStyle>;
        const type = CANDLE_TYPES.find((value) => value === saved.type);
        if (!type) return null;
        const colour = (value: unknown) =>
          typeof value === "string" && /^#[0-9a-f]{6}$/i.test(value) ? value : undefined;
        return { type, up: colour(saved.up), down: colour(saved.down), line: colour(saved.line) };
      } catch {
        return null;
      }
    }),
    read("indicators", (text) => {
      try {
        const list: unknown = JSON.parse(text);
        if (!Array.isArray(list)) return null;
        // What an older or damaged setting holds is dropped, not drawn.
        return (list as Indicator[]).filter(
          (item) => typeof item?.id === "string" && isKnown(item.kind),
        );
      } catch {
        return null;
      }
    }),
  ]);
  // Results and dividends join, once, the indicators chosen before them.
  if ((await settingsGet("ui.evenements")) === null) {
    if (!state.indicators.some((indicator) => indicator.kind === "EVENTS")) {
      remember("indicators", [...state.indicators, EVENTS]);
    }
    await writing;
    await settingsSet("ui.evenements", "1");
  }
  // A sheet needs an instrument.
  if (state.view === "fiche" && !state.ficheIsin) (state as State).view = "marches";
}

/** What a damaged setting holds is dropped, not drawn. */
function parseDashboards(text: string): Dashboards | null {
  try {
    const saved = JSON.parse(text) as Partial<Dashboards>;
    const size = (value: unknown, most: number) =>
      Number.isInteger(value) ? Math.min(most, Math.max(1, value as number)) : 1;
    const layouts: Dashboards["layouts"] = {};
    for (const [id, tiles] of Object.entries(saved.layouts ?? {})) {
      if (!Array.isArray(tiles)) continue;
      layouts[id] = tiles.filter(Boolean).map((tile: Tile) => ({
        w: size(tile.w, 4),
        h: size(tile.h, 5),
        widget: typeof tile.widget === "string" ? tile.widget : undefined,
        axis: BILAN_AXES.find((value) => value === tile.axis),
      }));
    }
    const own = (Array.isArray(saved.own) ? saved.own : []).filter(
      (item) => typeof item?.id === "string" && typeof item.name === "string",
    );
    return { current: typeof saved.current === "string" ? saved.current : "essentiel", layouts, own };
  } catch {
    return null;
  }
}

// One write at a time, so that the last change is the one kept.
let writing: Promise<void> = Promise.resolve();

/** Changes the state and remembers it for the next start. */
/**
 * Shows a view for now, without keeping it as the one Vigie opens on.
 */
export function showForNow(view: View): void {
  (state as State).view = view;
}

export function remember<K extends keyof State>(key: K, value: NonNullable<State[K]>): void {
  (state as State)[key] = value;
  const text = typeof value === "string" ? value : JSON.stringify(value);
  writing = writing
    .then(() => settingsSet(`ui.${key}`, text))
    .catch((error) => console.error(error));
}
