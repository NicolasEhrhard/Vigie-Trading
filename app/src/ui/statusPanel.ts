import type { ConnectionCard, ConnectionsView } from "../api";
import { connectionsNow, onConnectionsView, refreshConnections } from "../marche";

const CHECK_EVERY_MS = 15_000;

/** What a connection says of itself in a few words. */
function shortState(card: ConnectionCard): string {
  switch (card.status) {
    case "UP_TO_DATE":
      return "à jour";
    case "CONNECTING":
      return "reconnexion…";
    case "ACTION_NEEDED":
      return card.action === "CODE" ? "code demandé" : "confirme sur ton téléphone";
    case "FAILING":
      return "synchro en échec";
    default:
      return "déconnecté";
  }
}

/** The worst state sets the colour: red, amber, grey, then green. */
const WORST: Record<ConnectionCard["status"], number> = {
  NOT_SET_UP: 0,
  UP_TO_DATE: 1,
  DISCONNECTED: 2,
  CONNECTING: 3,
  ACTION_NEEDED: 3,
  FAILING: 4,
};
const COLOUR_OF = ["gris", "ok", "gris", "attente", "erreur"];

/** The summary of the connections for the top bar and the ribbon (PLAN-8 § 5.3). */
export function summary(view: ConnectionsView | null): { etat: string; text: string } {
  const cards = view?.connections ?? [];
  const failing = view?.serviceFailing === true;
  let text: string;
  if (cards.length === 0) text = "Aucun courtier";
  else if (cards.length === 1) text = `${cards[0].brokerName} · ${shortState(cards[0])}`;
  else text = `${cards.length} courtiers · ${view!.toReview ? `${view!.toReview} à revoir` : "à jour"}`;
  const worst = Math.max(0, ...cards.map((card) => WORST[card.status]));
  if (failing) text += " · un service ne répond plus";
  return { etat: failing ? "erreur" : COLOUR_OF[worst], text };
}

/**
 * The state of the connections in the ribbon of full screen, which hides the tabs of the brokers: a
 * click (`onOpen`) brings them back. The cog tells the failure of a service that is not a broker.
 */
export function createStatus(onOpen: () => void): void {
  const indicators = [...document.querySelectorAll<HTMLButtonElement>(".connexion")];
  const cog = document.querySelector<HTMLButtonElement>("#reglagesApp");

  function render(): void {
    const view = connectionsNow();
    const shown = summary(view);
    for (const indicator of indicators) {
      indicator.hidden = false;
      indicator.dataset.etat = shown.etat;
      indicator.textContent = shown.text;
      // In a narrow window only the dot stays; the title says what it means.
      indicator.title = shown.text;
    }
    // A broker says its state in its own tab.
    const failing = view?.serviceFailing === true;
    cog?.classList.toggle("a-revoir", failing);
    if (cog) cog.title = failing ? "Réglages · un service ne répond plus" : "Réglages";
  }

  for (const indicator of indicators) indicator.addEventListener("click", onOpen);
  onConnectionsView(render);
  render();
  // A failure ends by itself ten minutes after the last one, with no event to say so.
  setInterval(() => void refreshConnections().catch((error) => console.error(error)), CHECK_EVERY_MS);
}
