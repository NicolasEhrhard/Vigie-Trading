import {
  catalogueList,
  connectionLogout,
  connectionSync,
  importRemove,
  leverageView,
  type CatalogueEntry,
  type Capabilities,
  type ConnectionCard,
} from "../api";
import { dateFr, estDiscret, montant, montantSigne, onDiscret, parisDay, parisParts, sensPerso } from "../format";
import { connectionsNow, onConnectionsView, refreshConnections } from "../marche";
import { remember, state } from "../state";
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

const STATE_TEXT: Record<Exclude<ConnectionCard["status"], "ACTION_NEEDED">, string> = {
  NOT_SET_UP: "",
  UP_TO_DATE: "À jour",
  CONNECTING: "Reconnexion…",
  FAILING: "Ne répond plus",
  DISCONNECTED: "Déconnecté",
};
const STATE_COLOUR: Record<ConnectionCard["status"], string> = {
  NOT_SET_UP: "gris",
  UP_TO_DATE: "ok",
  CONNECTING: "attente",
  ACTION_NEEDED: "attente",
  FAILING: "erreur",
  DISCONNECTED: "gris",
};

/** Beyond this, a file no longer says much of what is held. */
const OLD_FILE_DAYS = 30;

/** Whether the accounts come from a file the person gives, rather than from a connection. */
const fromFile = (card: ConnectionCard) => card.capabilities.access === "FILE_IMPORT";
const isOld = (card: ConnectionCard) =>
  card.dataAsOf !== undefined && Date.now() / 1000 - card.dataAsOf > OLD_FILE_DAYS * 86_400;

/** What the connection says of itself, in words. */
function stateText(card: ConnectionCard): string {
  if (fromFile(card) && card.dataAsOf !== undefined) {
    return `Au ${dateFr(parisDay(card.dataAsOf)).replace(/ \d{4}$/, "")}`;
  }
  if (card.status !== "ACTION_NEEDED") return STATE_TEXT[card.status];
  return card.action === "CODE" ? "Code demandé" : "Confirmation attendue";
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

function button(label: string, className = "", onClick?: (event: MouseEvent) => void) {
  const created = node("button", className, label);
  created.type = "button";
  if (onClick) created.addEventListener("click", onClick);
  return created;
}

/** The initials of a name, for the dot of a broker (until its logo is drawn). */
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

function dot(name: string, colour: string, big = false): HTMLElement {
  const created = node("span", big ? "logo-courtier grand" : "logo-courtier", initials(name));
  created.style.background = colour;
  created.style.color = textOn(colour);
  created.setAttribute("aria-hidden", "true");
  return created;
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

const CHEVRON =
  '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>';

/** What a dialog of connection shows: the list of the brokers, or the form of one. */
type Dialog = { step: "list" } | { step: "form"; code: string; fromList: boolean };

/**
 * « Mes courtiers » (PLAN-10): the broker chosen at the top right, the tile of the connected ones
 * with its « + », the dialog of connection, and the space of the chosen broker. Nothing of one
 * broker enters the space of another. A broker of cash accounts (Trade Republic) opens the pages
 * of Vigie as they were; a broker of leveraged accounts (IG) opens its own space, drawn here.
 * `onPages` is told each time the broker of the pages may have changed, before `onKind`, which is
 * told when the kind of the broker chosen changes; both once Vigie is started.
 */
export function createCourtiers(onPages: () => void, onKind: (cash: boolean) => void) {
  const trigger = document.querySelector<HTMLButtonElement>("#courtierBouton")!;
  const tile = document.querySelector<HTMLElement>("#tuileCourtiers")!;
  const space = document.querySelector<HTMLElement>("#espaceCourtier")!;
  const veil = document.querySelector<HTMLElement>("#voileCourtiers")!;
  const dialogBox = document.querySelector<HTMLElement>("#dialogueCourtiers")!;
  const wrapper = document.querySelector<HTMLElement>("#courtier")!;

  let tileOpen = false;
  /** Whether the chosen broker keeps cash accounts; null before the first draw. */
  let kind: boolean | null = null;
  let started = false;
  /** The connection that asks for the confirmation of its disconnection, in the tile. */
  let confirming: string | null = null;
  let dialog: Dialog | null = null;
  let catalogue: CatalogueEntry[] = [];
  const forms = new Map<string, ConnectionForm>();

  const cards = (): ConnectionCard[] => connectionsNow()?.connections ?? [];
  /** The broker whose space is shown: the one chosen, else the first connected. */
  function chosen(): ConnectionCard | null {
    const all = cards();
    return all.find((card) => card.id === state.courtier) ?? all[0] ?? null;
  }
  const brokerCode = (card: ConnectionCard) => card.broker;

  function formOf(code: string): ConnectionForm {
    let form = forms.get(code);
    if (!form) {
      form = createForm(code, { onChange: syncDialog, onDone: opened });
      forms.set(code, form);
    }
    return form;
  }

  // ---- The button at the top right ----

  function renderTrigger(): void {
    const card = chosen();
    trigger.setAttribute("aria-expanded", String(tileOpen));
    trigger.classList.toggle("aucun", card === null);
    if (card === null) {
      trigger.innerHTML = `Choisir un courtier${CHEVRON}`;
      return;
    }
    const name = node("span", "nom", card.label);
    trigger.replaceChildren(dot(card.brokerName, card.colour), name);
    trigger.insertAdjacentHTML("beforeend", CHEVRON);
  }

  // ---- The tile of the connected brokers ----

  function stateBadge(card: ConnectionCard): HTMLElement {
    const badge = node("span", "etat-courtier", stateText(card));
    badge.dataset.etat = fromFile(card) && isOld(card) ? "attente" : STATE_COLOUR[card.status];
    return badge;
  }

  /** The button of a line that is not connected: what the person can do about it. */
  function lineAction(card: ConnectionCard): HTMLButtonElement | null {
    if (card.status === "DISCONNECTED") {
      return button("Se connecter", "action-ligne", () => openForm(brokerCode(card), false));
    }
    if (card.status === "ACTION_NEEDED" && card.action === "CODE") {
      return button("Saisir le code", "action-ligne", () => openForm(brokerCode(card), false));
    }
    return null;
  }

  const actionName = (card: ConnectionCard) => `${fromFile(card) ? "Retirer" : "Déconnecter"} ${card.label}`;

  function lineNode(card: ConnectionCard): HTMLElement {
    const row = node("div", "rang");
    if (confirming === card.id) {
      row.classList.add("confirme");
      const who = node("div", "qui");
      who.append(dot(card.brokerName, card.colour), node("strong", "", card.label));
      const actions = node("div", "actions-dialogue");
      actions.append(
        button("Annuler", "secondaire petit", () => {
          confirming = null;
          renderTile();
        }),
        button(actionName(card), "danger", async () => {
          confirming = null;
          try {
            await (fromFile(card) ? importRemove() : connectionLogout(card.id));
          } catch (error) {
            report(error);
          }
          await refreshConnections().catch(report);
        }),
      );
      row.append(
        who,
        node(
          "p",
          "",
          fromFile(card)
            ? `Vigie efface les comptes et les opérations lus dans tes fichiers ${card.label}. Tes fichiers et tes autres courtiers ne changent pas. Un nouvel import les ramènera.`
            : `Vigie oublie tes identifiants de ${card.label}. Il garde tes données, mais ne les met plus à jour. Tu pourras te reconnecter.`,
        ),
        actions,
      );
      return row;
    }
    const pick = node("button", "ligne");
    pick.type = "button";
    if (card.id === chosen()?.id) pick.setAttribute("aria-current", "true");
    const action = lineAction(card);
    const text = node("span", "texte");
    text.append(node("span", "titre", card.label));
    // A line with a button of its own says its state in words under the name, not on its right.
    const under = [...(action ? [stateText(card)] : []), ...card.accounts].join(" · ");
    if (under) text.append(node("span", "sous", under));
    pick.append(dot(card.brokerName, card.colour), text);
    if (!action) pick.append(stateBadge(card));
    pick.addEventListener("click", () => {
      remember("courtier", card.id);
      closeTile();
      renderAll();
    });
    row.append(pick);
    if (action) {
      row.classList.add("deconnecte");
      row.append(action);
    } else {
      const more = button("⋯", "plus-actions", () => {
        confirming = card.id;
        renderTile();
      });
      more.title = actionName(card);
      more.setAttribute("aria-label", actionName(card));
      row.append(more);
    }
    return row;
  }

  function renderTile(): void {
    tile.hidden = !tileOpen;
    if (!tileOpen) return;
    const list = cards();
    const plus = node("button", "ligne ajout");
    plus.type = "button";
    const sign = node("span", "logo-courtier plus", "+");
    sign.setAttribute("aria-hidden", "true");
    const label = node("span", "texte");
    label.append(node("span", "titre", "Connecter un courtier"));
    plus.append(sign, label);
    plus.addEventListener("click", () => {
      closeTile();
      openAdd();
    });
    tile.replaceChildren(
      node("h3", "", "Mes courtiers"),
      ...(list.length > 0 ? list.map(lineNode) : [node("p", "vide-tuile", "Aucun courtier connecté.")]),
      plus,
    );
  }

  function openTile(): void {
    tileOpen = true;
    confirming = null;
    renderTrigger();
    renderTile();
    refreshConnections().catch(report);
  }

  function closeTile(): void {
    tileOpen = false;
    confirming = null;
    renderTile();
    renderTrigger();
  }

  trigger.addEventListener("click", (event) => {
    event.stopPropagation();
    if (tileOpen) closeTile();
    else openTile();
  });
  document.addEventListener("click", (event) => {
    // The path is read now: the line that was clicked may already be drawn again, and detached.
    if (tileOpen && !event.composedPath().includes(wrapper)) closeTile();
  });

  // ---- The dialog of connection ----

  function openAdd(): void {
    dialog = { step: "list" };
    catalogueList()
      .then((list) => {
        catalogue = list;
        renderDialog();
      })
      .catch(report);
    renderDialog();
  }

  function openForm(code: string, fromList: boolean): void {
    closeTile();
    dialog = { step: "form", code, fromList };
    formOf(code).show?.();
    renderDialog();
  }

  /** A form did its work: the space of its connection opens. */
  function opened(connection: string): void {
    dialog = null;
    renderDialog();
    remember("courtier", connection);
    refreshConnections().catch(report);
  }

  function closeDialog(): void {
    dialog = null;
    renderDialog();
  }

  /** The form shows another step, or none: a form with nothing left to ask closes by itself. */
  function syncDialog(): void {
    if (dialog?.step !== "form") return;
    const { code } = dialog;
    if (formOf(code).hasStep()) return;
    const connected = cards().find((one) => brokerCode(one) === code);
    if (connected?.status === "UP_TO_DATE" || connected?.status === "CONNECTING") {
      closeDialog();
      refreshConnections().catch(report);
    }
  }

  function dialogHeader(title: string): HTMLElement {
    const head = node("header");
    const heading = node("h2", "", title);
    heading.id = "dialogueCourtiersTitre";
    const close = button("×", "fermer", closeDialog);
    close.setAttribute("aria-label", "Fermer");
    head.append(heading, close);
    return head;
  }

  function entryCard(entry: CatalogueEntry): HTMLElement {
    const usable = entry.available && hasForm(entry.code);
    const card = node("button", "carte-choix");
    card.type = "button";
    card.disabled = !usable;
    const families = entry.capabilities.families.map((one) => FAMILY[one]).join(" · ");
    card.append(
      dot(entry.name, entry.colour, true),
      node("span", "titre", entry.name),
      node("span", "sous", families),
      node(
        "span",
        "etiquette",
        !entry.available
          ? "Déjà connecté"
          : !hasForm(entry.code)
            ? "Pas encore disponible"
            : ACCESS[entry.capabilities.access],
      ),
    );
    if (usable) card.addEventListener("click", () => openForm(entry.code, true));
    return card;
  }

  function renderDialog(): void {
    veil.hidden = dialog === null;
    if (dialog === null) return;
    if (dialog.step === "list") {
      const body = node("div", "corps");
      body.append(
        node("p", "", "Choisis le courtier à ajouter. Chacun garde son espace : rien ne se mélange."),
      );
      const choices = node("div", "choix");
      choices.append(...catalogue.map(entryCard));
      body.append(choices);
      dialogBox.replaceChildren(dialogHeader("Connecter un courtier"), body);
      return;
    }
    const { code, fromList } = dialog;
    const name =
      catalogue.find((entry) => entry.code === code)?.name ??
      cards().find((card) => brokerCode(card) === code)?.brokerName ??
      "";
    const body = node("div", "corps");
    body.append(formOf(code).element);
    if (fromList) {
      body.append(
        button("‹ Retour", "retour", () => {
          dialog = { step: "list" };
          renderDialog();
        }),
      );
    }
    const setUp = cards().some((card) => brokerCode(card) === code);
    const title = formOf(code).title?.(setUp) ?? (name ? `Connexion à ${name}` : "Connexion");
    dialogBox.replaceChildren(dialogHeader(title), body);
  }

  // A file dropped beside the zone of a form must not replace the page of Vigie by its content.
  for (const type of ["dragover", "drop"] as const) {
    document.addEventListener(type, (event) => {
      if (event.dataTransfer?.types.includes("Files")) event.preventDefault();
    });
  }
  veil.addEventListener("click", (event) => {
    if (event.target === veil) closeDialog();
  });
  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    if (dialog !== null) closeDialog();
    else if (tileOpen) closeTile();
  });

  // ---- The space of the chosen broker ----

  /** What the space last asked for, so that a late answer for another broker is dropped. */
  let spaceFor = "";

  function renderSpace(): void {
    const card = chosen();
    if (card === null) {
      const empty = node("section", "vide-courtier");
      const sign = node("span", "logo-courtier plus grand", "+");
      sign.setAttribute("aria-hidden", "true");
      empty.append(
        sign,
        node("h1", "", "Aucun courtier connecté"),
        node("p", "", "Connecte un courtier pour voir ses comptes. Vigie ne fait que lire : jamais d'ordre."),
        button("Connecter un courtier", "principal", () => openAdd()),
      );
      space.replaceChildren(empty);
      spaceFor = "";
      return;
    }
    spaceFor = card.id;
    const section = node("section", "espace");
    const head = node("div", "espace-tete");
    head.append(dot(card.brokerName, card.colour, true), node("h1", "", card.label));
    const badge = stateBadge(card);
    badge.classList.add("a-droite");
    head.append(badge);
    const tags = node("div", "etiquettes");
    tags.append(node("span", "badge", ACCESS[card.capabilities.access]));
    for (const family of card.capabilities.families) tags.append(node("span", "badge", FAMILY[family]));
    if (card.accounts.length > 0) tags.append(node("span", "discret", card.accounts.join(" · ")));

    const worth = node("div", "valeur-courtier");
    if (card.value !== undefined || estDiscret()) {
      worth.append(node("span", "num grand-chiffre", montant(card.value ?? 0)));
      if (card.valueIsClose) worth.append(node("span", "discret", "cours de clôture"));
    }
    if (card.runningGain !== undefined) {
      const gain = node("span", "discret", "gains en cours : ");
      gain.append(node("span", `num ${sensPerso(card.runningGain)}`, montantSigne(card.runningGain)));
      worth.append(gain);
    }
    const asOf = card.dataAsOf ?? card.lastSyncAt;
    if (asOf !== undefined) worth.append(node("span", "discret", dataDate(asOf)));

    const actions = node("div", "actions-courtier");
    const connect = lineAction(card);
    if (connect) actions.append(connect);
    if (card.status === "UP_TO_DATE" && !fromFile(card)) {
      actions.append(
        button("Synchroniser maintenant", "secondaire", () => {
          connectionSync(card.id).catch(report);
        }),
      );
    }
    section.append(head, tags, worth, actions);

    // A leveraged connection holds more than a value: its accounts, margin and positions.
    if (card.capabilities.families.includes("LEVERAGED")) {
      const detail = node("div", "detail-courtier");
      detail.append(node("p", "discret", "Lecture des comptes…"));
      section.append(detail);
      leverageView(card.id)
        .then((view) => {
          if (spaceFor === card.id) detail.replaceChildren(renderLeverage(view));
        })
        .catch((error) => {
          report(error);
          detail.replaceChildren(node("p", "erreur", "Impossible de lire le détail de ce courtier."));
        });
    }
    space.replaceChildren(section);
  }

  /** Tells the pages when the kind of broker changes: cash accounts, or an account to leverage. */
  function notifyKind(): void {
    const card = chosen();
    const cash = card !== null && isCash(card);
    if (cash === kind) return;
    kind = cash;
    if (started) onKind(cash);
  }

  const isCash = (card: ConnectionCard) => card.capabilities.families.includes("CASH");

  /** The broker the pages show; the one of Vigie since its first version while there is none. */
  function ofPages(): string {
    const card = chosen();
    if (card && isCash(card)) return card.id;
    const cash = cards().filter(isCash);
    return (cash.find((one) => one.id === state.courtierComptant) ?? cash[0])?.id ?? "tr";
  }

  /** How old the pages are, when they come from a file, and the way to bring the rest (D9). */
  const banner = node("div", "bandeau-import");
  document.querySelector(".barre")!.after(banner);

  function renderBanner(): void {
    const card = chosen();
    banner.hidden = card === null || !fromFile(card) || card.dataAsOf === undefined;
    if (banner.hidden || card?.dataAsOf === undefined) return;
    const old = isOld(card);
    const day = dateFr(parisDay(card.dataAsOf));
    banner.classList.toggle("vieux", old);
    const text = node("span");
    text.append(
      node("strong", "", old ? `Ton fichier ${card.label} date du ${day}.` : `Opérations jusqu'au ${day}`),
      old ? " Si tu as acheté ou vendu depuis, importe la suite." : "",
    );
    banner.replaceChildren(
      text,
      button("Importer la suite", old ? "principal" : "secondaire petit", () => openForm(brokerCode(card), false)),
    );
  }

  function renderAll(): void {
    renderTrigger();
    renderBanner();
    renderTile();
    renderSpace();
    if (started) onPages();
    notifyKind();
  }

  onConnectionsView(() => {
    renderAll();
    syncDialog();
  });
  // The amounts shown in the space are masked here, not by the core.
  onDiscret(() => renderSpace());
  renderAll();
  started = true;
  refreshConnections().catch(report);

  return {
    /** Whether the broker chosen keeps cash accounts: the pages of Vigie as they were. */
    cashChosen: (): boolean => chosen()?.capabilities.families.includes("CASH") ?? false,
    /** The connection whose accounts the pages show. */
    ofPages,
    /** Draws again, once the broker chosen last time is read: the connections may come before it. */
    render: renderAll,
    /** The tile of the brokers, from anywhere (a connection that fails, the state of the bar). */
    openTile,
    /** The dialog that offers a broker to connect. */
    openAdd,
  };
}
