export type Operation = "open" | "add" | "reduce" | "close";

export interface Snapshot {
  price: number;
  qty: number;
  pru: number;
  // Across accounts, including this position.
  direct: number;
  invested: number;
  cash?: number;
  limit?: number;
}

export const weight = (value: number, capital: number) => capital > 0 ? 100 * value / capital : 0;

/** When cash is omitted, buying also raises the denominator of the weight. */
export function purchaseRoom(s: Snapshot): number | undefined {
  let room = s.cash;
  if (s.limit !== undefined && s.limit < 100) {
    const ratio = s.limit / 100;
    const cap = s.cash === undefined
      ? (s.invested * ratio - s.direct) / (1 - ratio)
      : (s.invested + s.cash) * ratio - s.direct;
    room = Math.min(room ?? Infinity, cap);
  }
  return room === undefined ? undefined : Math.max(0, Math.floor(room * 100 + 1e-8) / 100);
}

export function simulate(s: Snapshot, op: Operation, input: number, unit: "eur" | "qty") {
  const { price, qty, pru, invested, direct, cash, limit } = s;
  if (!(price > 0 && Number.isFinite(price))) throw Error("Cours indisponible.");
  if ((op === "open") !== (qty === 0)) throw Error("Vérifie le compte sélectionné.");
  if (cash !== undefined && (!Number.isFinite(cash) || cash < 0)) throw Error("Liquidités invalides.");
  if (limit !== undefined && !(limit > 0 && limit <= 100)) throw Error("Indique une limite entre 0 et 100 %.");
  const buy = op === "open" || op === "add";
  const units = op === "close" ? qty : unit === "qty" ? input : input / price;
  const amount = units * price;
  if (!(units > 0 && amount > 0 && Number.isFinite(amount) && Number.isFinite(units)))
    throw Error("Saisis un montant ou une quantité positive.");
  if (op === "reduce" && units >= qty * (1 - 1e-12))
    throw Error("Pour vendre toute la ligne, choisis « Clôturer ». Sinon, réduis la quantité.");
  const delta = buy ? amount : -amount;
  const afterQty = qty + (buy ? units : -units);
  const afterDirect = Math.max(0, direct + delta);
  const capital = invested + (cash ?? 0);
  const afterCapital = cash === undefined ? Math.max(0, invested + delta) : capital;
  const before = weight(direct, capital);
  const after = weight(afterDirect, afterCapital);
  const afterCash = cash === undefined ? undefined : cash - delta;
  const shortage = afterCash !== undefined && afterCash < -1e-8;
  const over = limit !== undefined && after > limit + 1e-9;
  const afterPru = afterQty === 0 || (qty > 0 && pru <= 0) ? undefined
    : buy ? (qty * pru + amount) / afterQty : pru;
  const realized = !buy && pru > 0 ? amount - units * pru : undefined;
  return { buy, units, amount, delta, afterQty, afterPru, realized, before, after, capital,
    afterCapital, afterDirect, afterCash, shortage, over };
}
