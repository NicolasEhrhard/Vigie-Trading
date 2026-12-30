// What a connection of life insurance puts on the screen of the positions, the one of the cash
// brokers: the lines of the list, the chart of each support and the panel of the gains.
import {
  chartData,
  insuranceSparks,
  type Candle,
  type ChartData,
  type InsuranceContract,
  type InsurancePoint,
  type InsuranceSupport,
  type InsuranceView,
  type Instrument,
  type PortfolioSummary,
  type Unit,
  type WatchItem,
} from "../../api";
import { dateFr, estDiscret, MASQUE, montantSigne, parisDay, parts, pctPerso, sensPerso } from "../../format";
import type { ChartFeed } from "../chartView";

export const KINDS: [InsuranceSupport["kind"], string][] = [
  ["FUND", "ETF et fonds"],
  ["REAL_ESTATE", "Immobilier"],
  ["EURO", "Fonds en euros"],
];
const kindName = (kind: InsuranceSupport["kind"]) => KINDS.find(([one]) => one === kind)?.[1] ?? "";

interface Held {
  key: string;
  contract: InsuranceContract;
  support: InsuranceSupport;
}

/** Every line, with a key that stays the same from one statement to the next. */
function lines(view: InsuranceView): Held[] {
  const seen = new Map<string, number>();
  return view.contracts.flatMap((contract) =>
    contract.supports.map((support) => {
      const same = `${contract.id}|${support.isin ?? support.name}`;
      const rank = seen.get(same) ?? 0;
      seen.set(same, rank + 1);
      return { key: `${same}|${rank}`, contract, support };
    }),
  );
}

export const contractName = (contract: InsuranceContract) => `${contract.product} · ${contract.number}`;

/** Midday in Paris, near enough: the time only has to fall on its day. */
const timeOf = (day: string) => Date.parse(`${day}T11:00:00Z`) / 1000;

/** The move of the last price, as for the other brokers: from the close before it. */
function move(support: InsuranceSupport): { dayChangePct?: number; session?: string } {
  if (!support.fromMarket || !support.historyFromMarket) return {};
  const [before, last] = support.history.slice(-2);
  if (!last || !before) return {};
  const today = parisDay(Math.floor(Date.now() / 1000));
  return { dayChangePct: (last.value / before.value - 1) * 100, session: last.day < today ? last.day : undefined };
}

/** The last point of each week or month; every point for the other units. */
function byUnit(points: InsurancePoint[], unit: Unit): Candle[] {
  const last = new Map<string, InsurancePoint>();
  for (const point of points) {
    const day = new Date(`${point.day}T00:00:00Z`);
    if (unit === "1w") day.setUTCDate(day.getUTCDate() - ((day.getUTCDay() + 6) % 7));
    if (unit === "1mo") day.setUTCDate(1);
    last.set(day.toISOString().slice(0, 10), point);
  }
  return [...last].map(([day, { value }]) => ({ t: timeOf(day), o: value, h: value, l: value, c: value, v: 0 }));
}

export function createHoldings() {
  let connection = "";
  let view: InsuranceView | null = null;
  let selected: string | null = null;
  /** The support whose chart was asked. */
  let asked: string | null = null;

  function heldOf(key: string): Held {
    const found = view && lines(view).find((one) => one.key === key);
    if (!found) throw new Error(`Support absent du relevé : ${key}`);
    return found;
  }

  function instrumentOf({ contract, support }: Held): Instrument {
    // Without an exchange, the chart is the line of what Vigie knows.
    const own = !support.sources?.length;
    const amount = support.units === undefined;
    const source = { source: "LINXEA", symbol: support.isin ?? support.name };
    const { gain } = support;
    return {
      // What the drawings of the chart are kept under.
      isin: support.isin ?? `LINXEA:${support.name}`,
      name: support.name,
      kind: support.isin ? "ETF" : "OTHER",
      watched: false,
      price: support.price ?? support.value,
      ...move(support),
      sources: own
        ? [{ ...source, label: support.historyFromMarket ? "clôtures de Yahoo" : "tes relevés", rank: 0 }]
        : support.sources!,
      chosen: own ? source : support.chosen && { source: support.chosen[0], symbol: support.chosen[1] },
      sheetRead: true,
      insured: {
        detail: support.isin ?? kindName(support.kind),
        gain: gain && `${montantSigne(gain.amount, 0)} · ${pctPerso(gain.pct)}`,
        tone: gain && sensPerso(gain.amount),
        own,
        amount,
        prices: support.fromMarket ? "cours Yahoo, différés" : `relevé du ${dateFr(contract.day)}`,
      },
    };
  }

  /** The operations that bought or sold a support; what the insurer takes is not a sale. */
  function tradesOf({ contract, support }: Held): ChartData["trades"] {
    return (contract.account?.operations ?? [])
      .filter((operation) => operation.kind !== "FEE")
      .flatMap((operation) =>
        operation.movements
          .filter((one) => one.units && (support.isin ? one.isin === support.isin : one.name === support.name))
          .map((one) => ({
            t: timeOf(operation.day),
            side: one.amount < 0 ? ("SELL" as const) : ("BUY" as const),
            qty: Math.abs(one.units!),
            amount: Math.abs(one.amount),
          })),
      )
      .sort((a, b) => a.t - b.t);
  }

  const feed: ChartFeed = {
    async instrument(key) {
      return instrumentOf(heldOf(key));
    },
    async data(key, unit, indicators) {
      const held = heldOf(key);
      const { support } = held;
      const trades = tradesOf(held);
      if (!support.sources?.length) {
        const daily = unit === "1d" || unit === "1w" || unit === "1mo";
        const candles = daily ? byUnit(support.history, unit) : [];
        return { candles, indicators: [], trades, pru: support.cost, loadFailed: false };
      }
      const data = await chartData(support.isin!, unit, indicators, connection);
      const last = data.candles[data.candles.length - 1]?.c;
      // The price paid is in euros; the exchange on screen may not be.
      const converted = !!data.currency && data.currency !== "EUR";
      const rate = !converted ? 1 : last && support.price ? last / support.price : undefined;
      const pru = support.cost === undefined || rate === undefined ? undefined : support.cost * rate;
      return { ...data, trades: converted ? [] : trades, pru, pruConverted: converted };
    },
  };

  return {
    feed,
    /** Another connection opens, or none, on the support it was left on. */
    open(id: string, key?: string): void {
      connection = id;
      view = null;
      selected = key ?? null;
      asked = null;
    },
    /** The contracts just read; returns the support to chart, `null` when there is none. */
    show(next: InsuranceView): string | null {
      view = next;
      const held = lines(next);
      if (!held.some((one) => one.key === selected)) selected = held[0]?.key ?? null;
      return selected;
    },
    select(key: string): void {
      selected = key;
      asked = key;
    },
    selected: () => selected,
    /** Whether the chart of the chosen support was asked. */
    opened: () => asked !== null && asked === selected,
    items(): WatchItem[] {
      if (!view) return [];
      const several = view.contracts.length > 1;
      return lines(view).map(({ key, contract, support }) => ({
        isin: key,
        name: support.name,
        group: support.kind,
        exchangeLabel: several ? contractName(contract) : support.sources?.[0]?.label,
        price: support.price,
        ...move(support),
      }));
    },
    summary(): Pick<PortfolioSummary, "periods" | "curve" | "positions"> {
      if (!view) return { periods: [], curve: [], positions: [] };
      return {
        periods: view.periods ?? [],
        curve: view.curve ?? [],
        positions: lines(view).map(({ key, support }) => ({
          isin: key,
          name: support.name,
          qty: support.units ?? 0,
          held: support.units === undefined ? "" : `${estDiscret() ? MASQUE : parts(support.units)} parts`,
          value: support.value,
          gainPct: support.gain?.pct,
        })),
      };
    },
    /** The small curves of the day, by line of the list. */
    async sparks(): Promise<Record<string, number[]>> {
      const from = connection;
      const days = await insuranceSparks(from);
      if (!view || from !== connection) return {};
      return Object.fromEntries(
        lines(view).flatMap(({ key, support }) => (support.isin && days[support.isin] ? [[key, days[support.isin]]] : [])),
      );
    },
  };
}
