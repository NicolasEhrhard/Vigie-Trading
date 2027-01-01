// The row of the broker open: its kind, and for a leveraged one its leverage, its margin, its
// capital and its gain of the day. The figures of the cash brokers come from their portfolio.
import type { BankView, ConnectionCard, InsuranceView, LeverageView } from "../api";
import { montant, nombre } from "../format";
import { clearTotals, showDayCurve, showFigures } from "./topbar";
import { isBank, isInsurance } from "./courtiers/choix";
import { FAMILY } from "./courtiers/commun";
import type { DayOfBroker } from "./courtiers/onglets";

const find = (id: string) => document.querySelector<HTMLElement>(id)!;

/** The kind of the broker and the filters of its accounts: those that exist, and no other. */
export function showBrokerKind(card: ConnectionCard | null): void {
  find("#typeCourtier").textContent = card?.capabilities.families.map((one) => FAMILY[one]).join(" · ") ?? "";
  const insured = card !== null && isInsurance(card);
  const leveraged = card !== null && card.capabilities.families.includes("LEVERAGED");
  for (const id of ["#enteteLevier", "#enteteMarge"]) find(id).hidden = !leveraged;
  find('.vues [data-vue="marches"]').textContent = leveraged || insured ? "Positions" : "Marchés";
  document.body.classList.toggle("courtier-assurance", insured);
  document.body.classList.toggle("courtier-banque", card !== null && isBank(card));
  const root = document.documentElement;
  if (card?.accounts.length) root.dataset.comptes = card.accounts.join(" ");
  else delete root.dataset.comptes;
}

/** The sum over the accounts, when all are in euros and all have the figure: nothing is converted. */
function sum(view: LeverageView, of: "capital" | "margin" | "exposure"): number | undefined {
  let total = 0;
  for (const account of view.accounts) {
    const value = account[of];
    if (value === undefined || (account.currency !== "EUR" && view.accounts.length > 1)) return undefined;
    total += value;
  }
  return view.accounts.length ? total : undefined;
}

export function showLeverage(view: LeverageView, day: DayOfBroker | undefined): void {
  const capital = sum(view, "capital");
  const part = (value: number | undefined, text: (ratio: number) => string) =>
    value === undefined || capital === undefined || capital <= 0 ? "—" : text(value / capital);
  find("#enteteLevier .num").textContent = part(sum(view, "exposure"), (ratio) => `× ${nombre(ratio)}`);
  find("#enteteMarge .num").textContent = part(sum(view, "margin"), (ratio) => `${nombre(ratio * 100, 0)} %`);
  // The bar is in euros; an account in another currency says its capital in its page.
  const euros = view.accounts.every((account) => account.currency === "EUR") ? capital : undefined;
  showFigures(euros, day?.gain === undefined ? undefined : { gain: day.gain, pct: day.pct });
  showDayCurve(day?.curve ?? []);
}

/** A life insurance has no gain of the day: the bar says its gain since it was opened, or, before
 * its statement of situation, that of what it holds. */
export function showInsurance({ value, gain, account, paid }: InsuranceView): void {
  const since = account !== undefined && paid !== undefined;
  const shown = since ? account : gain;
  showFigures(
    value,
    shown && { gain: shown.amount, pct: shown.pct },
    since ? `sur ${montant(paid, 0)} versés` : "sur mes supports",
  );
  find("#totalJour").title = since
    ? "Valeur du contrat, moins ce que tu y as versé : frais et supports vendus compris."
    : "Gain des supports que tu détiens et dont le prix de revient est connu, hors fonds en euros. Ce n'est pas le gain depuis l'ouverture du contrat.";
}

/** Nothing of the broker that was open stays while the figures of the next one are read. */
export function clearHeader(): void {
  for (const id of ["#enteteLevier .num", "#enteteMarge .num"]) find(id).textContent = "";
  clearTotals();
}

/** What the accounts followed at the bank hold together. A bank has no gain of the day. */
export function showBank({ accounts }: BankView): void {
  showFigures(accounts.length ? accounts.reduce((sum, account) => sum + account.balance, 0) : undefined, undefined);
}
