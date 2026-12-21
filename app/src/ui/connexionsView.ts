import {
  catalogueList,
  connectionLogout,
  connectionSync,
  connectionsSyncAll,
  leverageView,
  type CatalogueEntry,
  type Capabilities,
  type ConnectionCard,
} from "../api";
import { dateFr, estDiscret, montant, montantSigne, onDiscret, parisDay, parisParts, sensPerso } from "../format";
import { connectionsNow, onConnectionsView, refreshConnections } from "../marche";
import { createForm, hasForm, type ConnectionForm } from "./connexions/formulaires";
import { renderLeverage } from "./connexions/levier";

const ACCESS: Record<Capabilities["access"], string> = {
  UNOFFICIAL: "Accès non officiel",
  OFFICIAL_API: "API officielle",
  FILE_IMPORT: "Import de relevé",
  MANUAL: "Saisie manuelle",
};
const FAMILY: Record<Capabilities["families"][number], string> = {
  CASH: "Comptant",
  LEVERAGED: "Levier",
};
/** The order of the groups of the list of brokers to add. */
const ACCESS_ORDER: Capabilities["access"][] = ["OFFICIAL_API", "UNOFFICIAL", "FILE_IMPORT", "MANUAL"];

const STATE_TEXT: Record<Exclude<ConnectionCard["status"], "ACTION_NEEDED">, string> = {
  NOT_SET_UP: "",
  UP_TO_DATE: "À jour",
  CONNECTING: "Reconnexion…",
  FAILING: "Ne répond plus",
  DISCONNECTED: "Déconnecté",
};

/** What the connection says of itself, in words. */
function stateText(card: ConnectionCard): string {
  if (card.status !== "ACTION_NEEDED") return STATE_TEXT[card.status];
  return card.action === "CODE" ? "Code demandé" : "Confirmation attendue";
}
const STATE_COLOUR: Record<ConnectionCard["status"], string> = {
  NOT_SET_UP: "gris",
  UP_TO_DATE: "ok",
  CONNECTING: "attente",
  ACTION_NEEDED: "attente",
  FAILING: "erreur",
  DISCONNECTED: "gris",
};

const CONFIRM_LOGOUT = "Vigie garde tes données, mais ne les mettra plus à jour.";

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

function button(label: string, className = "", onClick?: (event: MouseEvent) => void) {
  const created = node("button", className, label);
  created.type = "button";
  if (onClick) created.addEventListener("click", onClick);
  return created;
}

/** The initials of a name, for the dot of a connection. */
function initials(name: string): string {
  const words = name.split(/\s+/).filter(Boolean);
  const letters = words.length > 1 ? words[0][0] + words[1][0] : name.slice(0, 2);
  return letters.toUpperCase();
}

/** Black or white, whichever reads best on this colour (`#rrggbb`). */
function textOn(colour: string): string {
  const value = parseInt(colour.slice(1), 16);
  const light = ((value >> 16) * 299 + ((value >> 8) & 255) * 587 + (value & 255) * 114) / 1000;
  return light > 150 ? "#1b1f27" : "#f4f6f9";
}

/** « Données du 15 déc. 2026 à 18:02 ». */
function dataDate(ts: number): string {
  const { hour, minute } = parisParts(ts);
  const clock = [hour, minute].map((part) => String(part).padStart(2, "0")).join(":");
  return `Données du ${dateFr(parisDay(ts))} à ${clock}`;
}

function report(error: unknown): void {
  console.error(error);
}

/** The view of the connections (PLAN-8 § 5.2): what each one gives, and how to add another. */
export function createConnexionsView() {
  const root = document.querySelector<HTMLElement>("#vueConnexions .connexions")!;

  const head = node("div", "entete");
  const title = node("div");
  title.append(
    node("h1", "", "Connexions"),
    node(
      "p",
      "lecture",
      "Vigie démarre même si une connexion est coupée : les chiffres de ce courtier restent ceux de sa dernière synchronisation, datés.",
    ),
  );
  const syncAll = button("Tout synchroniser", "principal", () => {
    connectionsSyncAll().catch(report);
  });
  head.append(title, syncAll);

  const cardsHost = node("div", "cartes");
  const panel = node("div", "panneau-connexion");
  panel.hidden = true;
  const panelBody = node("div");
  const closePanel = button("Fermer", "bascule", () => open(null));
  panel.append(panelBody, closePanel);
  const zone = node("div", "zone-connexions");
  zone.append(cardsHost, panel);

  const addHost = node("section", "ajout");
  const tableHost = node("section", "capacites");
  root.replaceChildren(head, zone, addHost, tableHost);

  let catalogue: CatalogueEntry[] = [];
  /** The broker whose form is offered, by its code of the catalogue. */
  let opened: string | null = null;
  /** The connection that asks for the confirmation of its disconnection. */
  let confirming: string | null = null;
  /** The leveraged connections whose accounts are shown under their card. */
  const detailed = new Set<string>();
  const forms = new Map<string, ConnectionForm>();

  const menu = node("div", "menu-carte");
  menu.hidden = true;
  document.body.appendChild(menu);

  function formOf(code: string): ConnectionForm {
    let form = forms.get(code);
    if (!form) {
      form = createForm(code, { onChange: syncPanel });
      forms.set(code, form);
    }
    return form;
  }

  /** The panel shows the form of the broker while it has a step to show. */
  function syncPanel(): void {
    if (opened === null) {
      panel.hidden = true;
      return;
    }
    const form = formOf(opened);
    if (panelBody.firstChild !== form.element) panelBody.replaceChildren(form.element);
    // A form with nothing left to ask (the connection is made) closes by itself.
    if (!form.hasStep()) {
      const card = connectionsNow()?.connections.find((one) => one.broker === opened);
      if (card?.status === "UP_TO_DATE" || card?.status === "CONNECTING") opened = null;
    }
    panel.hidden = opened === null || !form.hasStep();
  }

  function open(code: string | null): void {
    opened = code;
    if (code !== null) formOf(code).show?.();
    syncPanel();
    if (code !== null) panel.scrollIntoView({ block: "nearest" });
  }

  function showMenu(card: ConnectionCard, anchor: HTMLElement): void {
    menu.replaceChildren();
    if (card.status === "UP_TO_DATE") {
      menu.append(
        button("Synchroniser maintenant", "", () => {
          connectionSync(card.id).catch(report);
          hideMenu();
        }),
      );
    }
    menu.append(
      button("Ce que donne cette connexion", "", () => {
        hideMenu();
        tableHost.scrollIntoView({ block: "start" });
      }),
      button("Se déconnecter et oublier mes identifiants", "", () => {
        hideMenu();
        confirming = card.id;
        renderCards();
      }),
    );
    const box = anchor.getBoundingClientRect();
    menu.hidden = false;
    menu.style.top = `${box.bottom + 4}px`;
    menu.style.left = `${Math.max(8, Math.min(box.right - menu.offsetWidth, innerWidth - menu.offsetWidth - 8))}px`;
  }
  const hideMenu = () => {
    menu.hidden = true;
  };
  document.addEventListener("click", (event) => {
    if (!menu.contains(event.target as Node)) hideMenu();
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") hideMenu();
  });

  function mainButton(card: ConnectionCard): HTMLButtonElement | null {
    if (card.status === "DISCONNECTED") {
      return button("Se connecter", "principal", () => open(card.broker));
    }
    if (card.status === "ACTION_NEEDED" && card.action === "CODE") {
      return button("Saisir le code", "principal", () => open(card.broker));
    }
    return null;
  }

  function cardNode(card: ConnectionCard): HTMLElement {
    const line = node("article", "carte-connexion");
    const dot = node("span", "pastille-courtier", initials(card.brokerName));
    dot.style.background = card.colour;
    dot.style.color = textOn(card.colour);

    const name = node("div", "nom");
    name.append(node("strong", "", card.label));
    if (card.accounts.length > 0) name.append(node("span", "discret", card.accounts.join(" · ")));

    const tags = node("div", "etiquettes");
    tags.append(node("span", "badge", ACCESS[card.capabilities.access]));
    for (const family of card.capabilities.families) tags.append(node("span", "badge", FAMILY[family]));

    const state = node("span", "etat-carte", stateText(card));
    state.dataset.etat = STATE_COLOUR[card.status];

    const worth = node("div", "valeur-carte");
    if (card.value !== undefined || estDiscret()) {
      worth.append(node("span", "num", montant(card.value ?? 0)));
      if (card.valueIsClose) worth.append(node("span", "discret", "cours de clôture"));
    }
    if (card.runningGain !== undefined) {
      const gain = node("span", "discret", "gains en cours : ");
      gain.append(node("span", `num ${sensPerso(card.runningGain)}`, montantSigne(card.runningGain)));
      worth.append(gain);
    }
    const asOf = card.dataAsOf ?? card.lastSyncAt;
    if (asOf !== undefined) worth.append(node("span", "discret", dataDate(asOf)));

    const actions = node("div", "actions-carte");
    const main = mainButton(card);
    if (main) actions.append(main);
    // A leveraged connection holds more than a value: its accounts, margin and positions.
    if (card.capabilities.families.includes("LEVERAGED")) {
      const shown = detailed.has(card.id);
      actions.append(
        button(shown ? "Masquer le détail" : "Voir le détail", "bascule", () => {
          if (detailed.has(card.id)) detailed.delete(card.id);
          else detailed.add(card.id);
          renderCards();
        }),
      );
    }
    const more = button("•••", "bascule", (event) => {
      event.stopPropagation();
      showMenu(card, more);
    });
    more.setAttribute("aria-label", `Actions de ${card.label}`);
    actions.append(more);

    line.append(dot, name, tags, worth, state, actions);

    if (detailed.has(card.id)) {
      const detail = node("div", "detail-carte");
      detail.append(node("p", "discret", "Lecture des comptes…"));
      line.append(detail);
      leverageView(card.id)
        .then((view) => detail.replaceChildren(renderLeverage(view)))
        .catch((error) => {
          report(error);
          detail.replaceChildren(node("p", "erreur", "Impossible de lire le détail de ce courtier."));
        });
    }

    if (confirming === card.id) {
      const sure = node("div", "confirmation");
      sure.append(
        node("p", "", CONFIRM_LOGOUT),
        button("Se déconnecter", "principal", async () => {
          confirming = null;
          try {
            await connectionLogout(card.id);
          } catch (error) {
            report(error);
          }
          await refreshConnections().catch(report);
        }),
        button("Annuler", "bascule", () => {
          confirming = null;
          renderCards();
        }),
      );
      line.append(sure);
    }
    return line;
  }

  function renderCards(): void {
    const view = connectionsNow();
    const cards = view?.connections ?? [];
    cardsHost.hidden = cards.length === 0;
    cardsHost.replaceChildren(...cards.map(cardNode));
    syncAll.disabled = !cards.some((card) => card.status === "UP_TO_DATE");
  }

  function renderAdd(): void {
    const free = catalogue.filter((entry) => entry.available);
    const blocks: HTMLElement[] = [node("h2", "", "Ajouter un courtier")];
    if (free.length === 0) {
      blocks.push(node("p", "discret", "Vigie ne sait lire que ces courtiers pour l'instant."));
    }
    for (const access of ACCESS_ORDER) {
      const group = free.filter((entry) => entry.capabilities.access === access);
      if (group.length === 0) continue;
      const list = node("ul", "liste-ajout");
      for (const entry of group) {
        const row = node("li");
        const dot = node("span", "pastille-courtier", initials(entry.name));
        dot.style.background = entry.colour;
        dot.style.color = textOn(entry.colour);
        const label = node("div", "nom");
        label.append(
          node("strong", "", entry.name),
          node("span", "discret", entry.capabilities.families.map((one) => FAMILY[one]).join(" · ")),
        );
        const add = hasForm(entry.code)
          ? button("Ajouter", "principal", () => open(entry.code))
          : button("Pas encore disponible", "bascule");
        add.disabled = !hasForm(entry.code);
        row.append(dot, label, add);
        list.append(row);
      }
      blocks.push(node("h3", "", ACCESS[access]), list);
    }
    addHost.replaceChildren(...blocks);
  }

  function renderTable(): void {
    const cards = connectionsNow()?.connections ?? [];
    tableHost.hidden = cards.length === 0;
    if (cards.length === 0) return;
    const rows: [string, (card: ConnectionCard) => boolean][] = [
      ["Positions", () => true],
      ["Opérations", () => true],
      ["Cours en direct", (card) => card.capabilities.livePrices],
      ["Liste de suivi", (card) => card.capabilities.watchlist],
      ["Document fiscal", (card) => card.capabilities.taxDocument],
    ];
    const table = node("table", "capacites-table");
    const header = node("tr");
    header.append(node("th"), ...cards.map((card) => node("th", "", card.label)));
    table.append(header);
    for (const [label, has] of rows) {
      const line = node("tr");
      line.append(node("th", "", label), ...cards.map((card) => node("td", "", has(card) ? "oui" : "non")));
      table.append(line);
    }
    tableHost.replaceChildren(
      node("h2", "", "Ce que donne cette connexion"),
      table,
      node("p", "discret", "Les écrans s'adaptent à ces capacités, jamais au nom du courtier."),
    );
  }

  async function render(): Promise<void> {
    renderCards();
    renderTable();
    syncPanel();
    // The catalogue follows the states: a broker is offered while it has no connection.
    catalogue = await catalogueList();
    renderAdd();
  }

  onConnectionsView(() => {
    render().catch(report);
  });
  // The amounts of the accounts shown under a card are masked here, not by the core.
  onDiscret(() => renderCards());
  render().catch(report);

  return {
    /**
     * The view was opened by the person: a connection that waits for something shows its form
     * already on that step. It never opens by itself (PLAN-8 § 5.2).
     */
    reveal(): void {
      const waiting = connectionsNow()?.connections.find((card) => card.status === "ACTION_NEEDED");
      if (waiting) open(waiting.broker);
      refreshConnections().catch(report);
    },
  };
}
