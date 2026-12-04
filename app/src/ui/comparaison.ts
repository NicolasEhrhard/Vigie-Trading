/**
 * The comparison line of the main chart. The axis stays in the price of the instrument: the other
 * series is scaled to start from the same point as the instrument at the left edge of the screen.
 * (The percentage mode of the library would rebase each line on its own first value, and move the
 * averages and the cost price away from the candles.)
 */
import type { Candle, Unit } from "../api";
import { parisDay } from "../format";

/** Past its last candle, a series is held for weekends and holidays, no longer. */
const HELD_SECONDS = 4 * 86_400;

/**
 * For each candle on screen, the last close of the other series known at that time; null before its
 * first candle and long after its last one. Both lists are in time order.
 */
export function closesAt(candles: Candle[], other: Candle[], unit: Unit): (number | null)[] {
  // Daily and weekly candles open at different hours from one exchange to another: days compare.
  const daily = unit === "1d" || unit === "1w";
  const key = (t: number): number | string => (daily ? parisDay(t) : t);
  const keys = other.map((candle) => key(candle.t));
  const end = other.length ? other[other.length - 1].t + HELD_SECONDS : 0;
  let next = 0;
  return candles.map((candle) => {
    const wanted = key(candle.t);
    while (next < other.length && keys[next] <= wanted) next++;
    return next && candle.t <= end ? other[next - 1].c : null;
  });
}

export interface Rescaled {
  /** The other series on the scale of the instrument. */
  values: (number | null)[];
  /** Index of the candle both start from. */
  base: number;
}

/** Starts from the first candle, at or after `from`, that the other series covers. */
export function rescale(candles: Candle[], closes: (number | null)[], from: number): Rescaled | null {
  let base = Math.max(0, Math.ceil(from));
  while (base < candles.length && !closes[base]) base++;
  if (base >= candles.length) return null;
  const factor = candles[base].c / closes[base]!;
  return { values: closes.map((close) => (close === null ? null : close * factor)), base };
}

export interface Performances {
  other: number;
  instrument: number;
}

/** Both changes in percent from the base to the last candle, at or before `to`, they share. */
export function performances(
  candles: Candle[],
  closes: (number | null)[],
  base: number,
  to: number,
): Performances | null {
  let end = Math.min(candles.length - 1, Math.floor(to));
  while (end > base && closes[end] === null) end--;
  const [first, last] = [closes[base], closes[end]];
  if (end < base || !first || last === null || last === undefined) return null;
  return {
    other: (last / first - 1) * 100,
    instrument: (candles[end].c / candles[base].c - 1) * 100,
  };
}
