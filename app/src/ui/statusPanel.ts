import {
  errorsRecent,
  settingsGet,
  settingsSet,
  type ConnectionCard,
  type ConnectionsView,
  type ErrorRow,
} from "../api";
import { dateFr, parisDay, parisParts } from "../format";
import { connectionsNow, onConnectionsView, refreshConnections } from "../marche";

const CHECK_EVERY_MS = 15_000;

/** The services that are not a connection; a connection is named by its card. */
const SERVICES: Record<string, string> = {
  YAHOO: "Yahoo",
  BINANCE: "Binance",
  OPENFIGI: "OpenFIGI",
  APP: "Application",
  ANTHROPIC: "Claude",
  GOOGLE_NEWS: "Google Actualités",
};

/** The name of the source of a failure: the broker of a connection, else the service. */
function serviceName(source: string): string {
  const card = connectionsNow()?.connections.find((one) => one.broker === source);
  return card?.brokerName ?? SERVICES[source] ?? source;
}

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

function time(ts: number): string {
  const { hour, minute, second } = parisParts(ts);
  const clock = [hour, minute, second].map((part) => String(part).padStart(2, "0")).join(":");
  const day = parisDay(ts);
  return day === parisDay(Date.now() / 1000) ? clock : `${dateFr(day)} ${clock}`;
}

/** Section « Fenêtre »: whether closing the window leaves Vigie in the notification area. */
function windowSection(): HTMLElement {
  const key = "tray.keep";
  // The same look as the section « Version » above it.
  const section = node("div", "version-app");
  const label = node("label");
  const box = node("input");
  box.type = "checkbox";
  label.append(box, " Garder Vigie dans la zone de notification quand je ferme la fenêtre");
  section.append(node("h3", "", "Fenêtre"), label);
  const report = (error: unknown) => console.error(error);
  settingsGet(key)
    .then((value) => {
      box.checked = value === "1";
    })
    .catch(report);
  box.addEventListener("change", () => {
    settingsSet(key, box.checked ? "1" : "0").catch(report);
  });
  return section;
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
 * State of the connections. It lives in the panel of the alerts (the bell of the top bar): this
 * builds its section, and the indicator of the full screen ribbon opens that panel.
 */
export function createStatusPanel(
  extra: HTMLElement | undefined,
  onManage: () => void,
  onOpen: () => void,
) {
  const indicators = [...document.querySelectorAll<HTMLButtonElement>(".connexion")];
  const bell = document.querySelector<HTMLButtonElement>("#cloche");

  const panel = node("section", "panneau-etat integre");
  const list = node("ul");
  const failures = node("h3", "", "Dernières pannes");
  /** One line per connection, above the failures: dot, name, state. */
  const lines = node("ul", "etat-connexions");
  const manage = node("button", "bascule", "Gérer les connexions");
  manage.type = "button";
  panel.append(node("h2", "", "Courtiers"), lines, manage, failures, list);
  if (extra) panel.append(extra);
  panel.append(windowSection());

  let errors: ErrorRow[] = [];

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
    // The bell tells that a broker needs a look, as it tells a new alert.
    bell?.classList.toggle("a-revoir", shown.etat === "erreur" || shown.etat === "attente");
    if (bell) bell.title = shown.etat === "erreur" || shown.etat === "attente" ? `Alertes · ${shown.text}` : "Alertes";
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

  function renderList(): void {
    failures.hidden = errors.length === 0;
    list.replaceChildren(
      ...errors.map((row) => {
        const line = node("li");
        line.append(
          node("span", "num", time(row.ts)),
          node("span", "", serviceName(row.source)),
          node("span", "discret", row.topic),
          node("div", "message tres-discret", row.message),
        );
        return line;
      }),
    );
  }

  async function readErrors(): Promise<void> {
    errors = await errorsRecent();
    render();
    renderList();
  }

  // Many failures can come together: one read for all of them.
  let planned = false;
  function errorsChanged(): void {
    if (planned) return;
    planned = true;
    setTimeout(() => {
      planned = false;
      readErrors().catch((error) => console.error(error));
    }, 300);
  }

  for (const indicator of indicators) {
    indicator.addEventListener("click", (event) => {
      // The panel closes on a click outside of it: this one opens it.
      event.stopPropagation();
      onOpen();
      errorsChanged();
    });
  }
  manage.addEventListener("click", onManage);
  onConnectionsView(render);
  render();
  renderList();
  // A failure ends by itself ten minutes after the last one, with no event to say so.
  setInterval(() => void refreshConnections().catch((error) => console.error(error)), CHECK_EVERY_MS);

  return { errorsChanged, section: panel };
}
