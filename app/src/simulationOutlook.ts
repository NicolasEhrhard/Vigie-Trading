import type { PriceOutlook } from "./api";

export interface Projection {
  label: string;
  price: number;
  change: number;
  gain: number;
  value: number;
}

/** Only the shares involved in this trade, never the existing position's gain. */
export function project(amount: number, price: number, outlook: PriceOutlook | null) {
  const sources: { title: string; cases: Projection[]; note: string }[] = [];
  function scenario(label: string, change: number): Projection {
    const gain = amount * change / 100;
    return { label, price: price * (1 + change / 100), change, gain, value: amount + gain };
  }
  const { past, analysts } = outlook ?? {};
  if (past) {
    sources.push({
      title: `Historique sur ${past.years} ans`,
      cases: [scenario("Bas", past.low.changePct), scenario("Médian", past.mid.changePct), scenario("Haut", past.high.changePct)],
      note: `Sur les périodes de 12 mois étudiées, le cours a baissé environ ${past.downInTen} fois sur 10. Dans 10 % des cas, le résultat était inférieur au scénario bas.`,
    });
  }
  if (analysts && outlook?.currency === "EUR") {
    // Targets are absolute prices. The simulated entry price can differ from the sheet.
    sources.push({
      title: analysts.count > 0 ? `Objectifs de ${analysts.count} analyste${analysts.count > 1 ? "s" : ""}` : "Objectifs des analystes",
      cases: [scenario("Bas", (analysts.low.price / price - 1) * 100),
        scenario("Moyen", (analysts.mid.price / price - 1) * 100),
        scenario("Haut", (analysts.high.price / price - 1) * 100)],
      note: "Le cours peut descendre sous l’objectif le plus bas des analystes.",
    });
  }
  return sources;
}

/** Keep the same starting budget across choices. Cash is assumed to earn nothing. */
export function compareAmounts(amount: number, buy: boolean, change: number) {
  return [0, .5, 1].map((fraction) => {
    const traded = amount * fraction;
    const exposed = buy ? traded : amount - traded;
    const gain = exposed * change / 100;
    return { traded, cash: amount - exposed, shares: exposed + gain, gain, value: amount + gain };
  });
}
