import type { ConnectionCard, ConnectionsView } from "../api";
import { connectionsNow, onConnectionsView, refreshConnections } from "../marche";

const CHECK_EVERY_MS = 15_000;

function node<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text = "",
): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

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
      return "ne répond plus";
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
 * State of the connections. It lives in the panel of the settings (the cog of the top bar): this
 * builds its section, and the indicator of the full screen ribbon opens that panel.
 */
export function createStatusPanel(
  onManage: () => void,
  onOpen: () => void,
) {
  const indicators = [...document.querySelectorAll<HTMLButtonElement>(".connexion")];
  const cog = document.querySelector<HTMLButtonElement>("#reglagesApp");

  const panel = node("section", "panneau-etat integre");
  /** One line per connection: dot, name, state. */
  const lines = node("ul", "etat-connexions");
  const manage = node("button", "bascule", "Gérer les connexions");
  manage.type = "button";
  panel.append(node("h2", "", "Courtiers"), lines, manage);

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
    // The cog tells that a broker needs a look.
    const toReview = shown.etat === "erreur" || shown.etat === "attente";
    cog?.classList.toggle("a-revoir", toReview);
    if (cog) cog.title = toReview ? `Réglages · ${shown.text}` : "Réglages";
    lines.replaceChildren(
      ...(view?.connections ?? []).map((card) => {
        const line = node("li");
        const dot = node("i", "rond");
        dot.style.background = card.colour;
        line.append(dot, node("span", "", card.label), node("span", "discret", shortState(card)));
        return line;
      }),
    );
  }

  for (const indicator of indicators) {
    indicator.addEventListener("click", (event) => {
      // The panel closes on a click outside of it: this one opens it.
      event.stopPropagation();
      onOpen();
    });
  }
  manage.addEventListener("click", onManage);
  onConnectionsView(render);
  render();
  // A failure ends by itself ten minutes after the last one, with no event to say so.
  setInterval(() => void refreshConnections().catch((error) => console.error(error)), CHECK_EVERY_MS);

  return { section: panel };
}
