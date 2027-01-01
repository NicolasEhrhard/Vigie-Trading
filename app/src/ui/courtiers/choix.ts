// The broker chosen: the one whose tab is open.
import type { ConnectionCard } from "../../api";
import { connectionsNow } from "../../marche";
import { state } from "../../state";

/** The connections in the order of their tabs; a new one comes last. */
export function cards(): ConnectionCard[] {
  const all = connectionsNow()?.connections ?? [];
  const place = (card: ConnectionCard) => {
    const at = state.ordreCourtiers.indexOf(card.id);
    return at < 0 ? state.ordreCourtiers.length : at;
  };
  return [...all].sort((a, b) => place(a) - place(b));
}

/** The broker whose space is shown: the one chosen, else the first connected. */
export function chosen(): ConnectionCard | null {
  const all = cards();
  return all.find((card) => card.id === state.courtier) ?? all[0] ?? null;
}

export const isCash = (card: ConnectionCard) => card.capabilities.families.includes("CASH");

/** A connection of life insurance: contracts known by their statements. */
export const isInsurance = (card: ConnectionCard) => card.capabilities.families.includes("INSURANCE");

/** A connection of bank accounts: never added to the investments. */
export const isBank = (card: ConnectionCard) => card.capabilities.families.includes("BANK");

/** The broker the pages show; the one of Vigie since its first version while there is none. */
export function ofPages(): string {
  const card = chosen();
  if (card && isCash(card)) return card.id;
  const cash = cards().filter(isCash);
  return (cash.find((one) => one.id === state.courtierComptant) ?? cash[0])?.id ?? "tr";
}
