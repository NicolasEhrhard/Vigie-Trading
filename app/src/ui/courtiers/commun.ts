// What the parts of « Mes courtiers » share: the words and the colours of a connection, and small
// pieces of page.
import { connectionLogout, importRemove, type Capabilities, type ConnectionCard } from "../../api";
import { dateFr, parisDay, parisParts } from "../../format";
import { refreshConnections } from "../../marche";

export const ACCESS: Record<Capabilities["access"], string> = {
  UNOFFICIAL: "Accès non officiel",
  OFFICIAL_API: "API officielle",
  FILE_IMPORT: "Import de relevé",
  MANUAL: "Saisie manuelle",
};
export const FAMILY: Record<Capabilities["families"][number], string> = {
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
export const STATE_COLOUR: Record<ConnectionCard["status"], string> = {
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
export const fromFile = (card: ConnectionCard) => card.capabilities.access === "FILE_IMPORT";
export const isOld = (card: ConnectionCard) =>
  card.dataAsOf !== undefined && Date.now() / 1000 - card.dataAsOf > OLD_FILE_DAYS * 86_400;

/** What the connection says of itself, in words. */
export function stateText(card: ConnectionCard): string {
  if (fromFile(card) && card.dataAsOf !== undefined) {
    return `Au ${dateFr(parisDay(card.dataAsOf)).replace(/ \d{4}$/, "")}`;
  }
  if (card.status !== "ACTION_NEEDED") return STATE_TEXT[card.status];
  return card.action === "CODE" ? "Code demandé" : "Confirmation attendue";
}

export function node<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text = "",
): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

export function button(label: string, className = "", onClick?: (event: MouseEvent) => void) {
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

export function dot(name: string, colour: string, big = false): HTMLElement {
  const created = node("span", big ? "logo-courtier grand" : "logo-courtier", initials(name));
  created.style.background = colour;
  created.style.color = textOn(colour);
  created.setAttribute("aria-hidden", "true");
  return created;
}

/** « Données du 15 déc. 2026 à 18:02 ». */
export function dataDate(ts: number): string {
  const { hour, minute } = parisParts(ts);
  const clock = [hour, minute].map((part) => String(part).padStart(2, "0")).join(":");
  return `Données du ${dateFr(parisDay(ts))} à ${clock}`;
}

export function report(error: unknown): void {
  console.error(error);
}

/** The state of a connection: a dot of its colour, and words. */
export function stateBadge(card: ConnectionCard): HTMLElement {
  const badge = node("span", "etat-courtier", stateText(card));
  badge.dataset.etat = fromFile(card) && isOld(card) ? "attente" : STATE_COLOUR[card.status];
  return badge;
}

/** « Connecter »: the button of a connection that waits for the person; null when nothing does. */
export function connectAction(card: ConnectionCard, openForm: (code: string) => void): HTMLButtonElement | null {
  if (card.status === "DISCONNECTED") {
    return button("Se connecter", "action-ligne", () => openForm(card.broker));
  }
  if (card.status === "ACTION_NEEDED" && card.action === "CODE") {
    return button("Saisir le code", "action-ligne", () => openForm(card.broker));
  }
  return null;
}

export const removeName = (card: ConnectionCard) => `${fromFile(card) ? "Retirer" : "Déconnecter"} ${card.label}`;

export const removeText = (card: ConnectionCard) =>
  fromFile(card)
    ? `Vigie efface les comptes et les opérations lus dans tes fichiers ${card.label}. Tes fichiers et tes autres courtiers ne changent pas. Un nouvel import les ramènera.`
    : `Vigie oublie tes identifiants de ${card.label}. Il garde tes données, mais ne les met plus à jour. Tu pourras te reconnecter.`;

/** Forgets the identifiers of a connection, or everything its files brought. */
export async function removeConnection(card: ConnectionCard): Promise<void> {
  try {
    await (fromFile(card) ? importRemove() : connectionLogout(card.id));
  } catch (error) {
    report(error);
  }
  await refreshConnections().catch(report);
}
