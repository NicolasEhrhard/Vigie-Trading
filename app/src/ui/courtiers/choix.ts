// The broker chosen: the one whose tab is open.
import type { ConnectionCard } from "../../api";
import { connectionsNow } from "../../marche";
import { state } from "../../state";

export const cards = (): ConnectionCard[] => connectionsNow()?.connections ?? [];

/** The broker whose space is shown: the one chosen, else the first connected. */
export function chosen(): ConnectionCard | null {
  const all = cards();
  return all.find((card) => card.id === state.courtier) ?? all[0] ?? null;
}

export const isCash = (card: ConnectionCard) => card.capabilities.families.includes("CASH");

/** The broker the pages show; the one of Vigie since its first version while there is none. */
export function ofPages(): string {
  const card = chosen();
  if (card && isCash(card)) return card.id;
  const cash = cards().filter(isCash);
  return (cash.find((one) => one.id === state.courtierComptant) ?? cash[0])?.id ?? "tr";
}
