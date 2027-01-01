// Asking a broker again: reading everything now, or opening its session again; and how it goes.
import { connectionReconnect, connectionSync, type ConnectionCard } from "../../api";
import { refreshConnections } from "../../marche";
import { isBank } from "./choix";
import { report } from "./commun";

/** A reading that has said nothing for this long did not succeed. */
const PATIENCE_S = 60;
/** Then this is said for as long, and no more. */
const SAID_S = 120;

/** When the reading of each connection was asked, in seconds. */
const asked = new Map<string, number>();
const seconds = () => Date.now() / 1000;

/** The reading asked: in progress, without an answer, or nothing to say of it. */
export function readingOf(card: ConnectionCard): "running" | "silent" | null {
  const since = asked.get(card.id);
  if (since === undefined) return null;
  // The core counts in whole seconds.
  const over = Math.max(card.wholeAt ?? 0, card.failure?.at ?? 0) >= Math.floor(since);
  const lasts = seconds() - since;
  if (over || lasts > SAID_S || (card.status !== "UP_TO_DATE" && card.status !== "FAILING")) {
    asked.delete(card.id);
    return null;
  }
  return lasts > PATIENCE_S ? "silent" : "running";
}

const again = () => refreshConnections().catch(report);

export async function syncNow(card: ConnectionCard): Promise<void> {
  asked.set(card.id, seconds());
  try {
    await connectionSync(card.id);
  } catch (error) {
    asked.delete(card.id);
    report(error);
  }
  await again();
}

/** `openForm` asks for the identifiers, when none are saved to connect with. */
export async function reconnect(card: ConnectionCard, openForm: (code: string) => void): Promise<void> {
  asked.delete(card.id);
  // The password of a bank is not kept: only the form can open its session.
  if (isBank(card)) return openForm(card.broker);
  try {
    await connectionReconnect(card.id);
  } catch (error) {
    report(error);
    openForm(card.broker);
  }
  await again();
}
