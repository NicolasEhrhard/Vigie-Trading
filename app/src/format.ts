import type { AccountKind } from "./api";

const TWO = new Intl.NumberFormat("fr-FR", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
const NONE = new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 0 });
const QUANTITY = new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 4 });
const PARIS = new Intl.DateTimeFormat("en-GB", {
  timeZone: "Europe/Paris",
  hourCycle: "h23",
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
});

export const MOIS = [
  "janv.", "févr.", "mars", "avr.", "mai", "juin",
  "juil.", "août", "sept.", "oct.", "nov.", "déc.",
];

const minus = (text: string) => text.replace("-", "−");

export const nombre = (value: number, decimals: 0 | 2 = 2) =>
  minus((decimals ? TWO : NONE).format(value));
/** The units of a fund, as the insurers round them. */
export const parts = (value: number) => minus(value.toLocaleString("fr-FR", { minimumFractionDigits: 2, maximumFractionDigits: 5 }));
export const quantite = (value: number) => minus(QUANTITY.format(value));

/** The decimals a level of a market is written with: a currency pair needs more than an index. */
export const decimalesNiveau = (value: number) => (Math.abs(value) < 10 ? 5 : Math.abs(value) < 50 ? 3 : 2);
/** « 8 164,50 », « 1,17420 »: a level of a market, which is not an amount of money. */
export const niveau = (value: number) => {
  const decimals = decimalesNiveau(value);
  return minus(
    value.toLocaleString("fr-FR", { minimumFractionDigits: decimals, maximumFractionDigits: decimals }),
  );
};
export const eur = (value: number, decimals: 0 | 2 = 2) => `${nombre(value, decimals)} €`;
export const signe = (value: number) => (value > 0 ? "+" : value < 0 ? "−" : "");
export const eurSigne = (value: number, decimals: 0 | 2 = 2) =>
  signe(value) + eur(Math.abs(value), decimals);
export const pct = (value: number | undefined) =>
  value === undefined ? "—" : `${signe(value)}${nombre(Math.abs(value))} %`;
export const sens = (value: number) => (value >= 0 ? "hausse" : "baisse");

// Discreet mode (§ 5.1 of PLAN-3): the amounts and quantities of the user are hidden.
let discret = false;
const subscribers: (() => void)[] = [];
export const estDiscret = () => discret;
export function setDiscret(on: boolean): void {
  discret = on;
  subscribers.forEach((subscriber) => subscriber());
}
/** Called after each change of the discreet mode. */
export function onDiscret(subscriber: () => void): void {
  subscribers.push(subscriber);
}
/** What a hidden amount shows: neither its sign nor its size. */
export const MASQUE = "••••";
export const montant = (value: number, decimals: 0 | 2 = 2) =>
  discret ? `${MASQUE} €` : eur(value, decimals);
export const montantSigne = (value: number, decimals: 0 | 2 = 2) =>
  discret ? `${MASQUE} €` : eurSigne(value, decimals);
export const qte = (value: number) => (discret ? MASQUE : quantite(value));
/** Colour class of a gain or loss of the user: none in discreet mode, the colour would give the sign away. */
export const sensPerso = (value: number) => (discret ? "" : sens(value));
/** A performance of the user in %: hidden in discreet mode, as it would give the amounts away. */
export const pctPerso = (value: number | undefined) =>
  discret && value !== undefined ? `${MASQUE} %` : pct(value);

export const nomCompte = (kind: AccountKind) => (kind === "CRYPTO" ? "Crypto" : kind);

/** Wall clock time in Paris of a unix time in seconds. */
export function parisParts(ts: number) {
  const found: Record<string, number> = {};
  for (const part of PARIS.formatToParts(ts * 1000)) {
    if (part.type !== "literal") found[part.type] = Number(part.value);
  }
  return {
    year: found.year,
    month: found.month,
    day: found.day,
    hour: found.hour,
    minute: found.minute,
    second: found.second,
  };
}

const offsets = new Map<number, number>();

/** Seconds to add to UTC to get the time in Paris. */
export function parisOffset(ts: number): number {
  const hour = Math.floor(ts / 3600);
  let offset = offsets.get(hour);
  if (offset === undefined) {
    const p = parisParts(hour * 3600);
    offset = Date.UTC(p.year, p.month - 1, p.day, p.hour) / 1000 - hour * 3600;
    offsets.set(hour, offset);
  }
  return offset;
}

/** `YYYY-MM-DD` in Paris. */
export function parisDay(ts: number): string {
  return new Date((ts + parisOffset(ts)) * 1000).toISOString().slice(0, 10);
}

/** « 26 nov. », for a day of the last weeks. */
export const jourCourt = (day: string): string => dateFr(day).replace(/ \d{4}$/, "");

/** « 26 nov. 2026 » from a `YYYY-MM-DD` day. */
export function dateFr(day: string): string {
  const [year, month, date] = day.split("-").map(Number);
  return `${date} ${MOIS[month - 1]} ${year}`;
}

/** « Il y a 5 min », « Il y a 3 h », « Hier » or the date, from two unix times in seconds. */
export function ilYa(ts: number, now: number): string {
  const elapsed = now - ts;
  if (elapsed < 3600) return `Il y a ${Math.max(1, Math.floor(elapsed / 60))} min`;
  if (elapsed < 86_400) return `Il y a ${Math.floor(elapsed / 3600)} h`;
  const day = parisDay(ts);
  return day === parisDay(now - 86_400) ? "Hier" : dateFr(day);
}

/** Value of a colour variable of the theme. */
export function css(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

/** Said where a position has no price. */
export const NO_PRICE = "Aucun cours connu";
export const UNPRICED_WHY =
  "Aucun cours n'a été trouvé pour ces titres : ils comptent au dernier prix payé.";

/** Under a total that is not made of prices of now only. */
export function closeNote({ unpriced = 0 }: { unpriced?: number }): string {
  if (!unpriced) return "cours de clôture";
  return `${unpriced} ${unpriced > 1 ? "titres" : "titre"} sans cours`;
}
