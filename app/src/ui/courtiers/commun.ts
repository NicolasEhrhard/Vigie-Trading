// What the parts of « Mes courtiers » share: the words and the colours of a connection, and small
// pieces of page.
import { connectionLogout, importRemove, type Capabilities, type ConnectionCard } from "../../api";
import { dateFr, parisDay, parisParts } from "../../format";
import { refreshConnections } from "../../marche";
import igLogo from "../../assets/logos/ig.png";
import tradeRepublicLogo from "../../assets/logos/trade_republic.svg";
import xtbLogo from "../../assets/logos/xtb.png";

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
  FAILING: "Synchro en échec",
  DISCONNECTED: "Déconnecté",
};

/** Beyond this, a file no longer says much of what is held. */
const OLD_FILE_DAYS = 30;

/** Whether the accounts come from a file the person gives, rather than from a connection. */
export const fromFile = (card: ConnectionCard) => card.capabilities.access === "FILE_IMPORT";
export const isOld = (card: ConnectionCard) =>
  card.dataAsOf !== undefined && Date.now() / 1000 - card.dataAsOf > OLD_FILE_DAYS * 86_400;

/** What the connection says of itself and how old its data is: « À jour, données du 15 déc. 2026 à 18:02 ». */
export function freshness(card: ConnectionCard): string {
  const asOf = card.dataAsOf ?? card.lastSyncAt;
  if (fromFile(card) && asOf !== undefined) return `Fichier du ${dateFr(parisDay(asOf))}`;
  const says =
    card.status !== "ACTION_NEEDED"
      ? STATE_TEXT[card.status]
      : card.action === "CODE"
        ? "Code demandé"
        : "Confirmation attendue";
  return asOf === undefined ? says : `${says}, ${dataDate(asOf).toLowerCase()}`;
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

/** The icon of each broker that has one, by its code in the catalogue. */
const LOGOS: Record<string, string> = { TRADE_REPUBLIC: tradeRepublicLogo, IG: igLogo, XTB: xtbLogo };

/** The initials of a name, for the dot of a broker that has no icon. */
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

/** The round mark of a broker: its icon, or else its initials on its colour. */
export function dot(code: string, name: string, colour: string, big = false): HTMLElement {
  const created = node("span", big ? "logo-courtier grand" : "logo-courtier");
  created.setAttribute("aria-hidden", "true");
  const logo = LOGOS[code];
  if (logo) {
    const image = node("img");
    image.src = logo;
    image.alt = "";
    created.classList.add("image");
    created.dataset.courtier = code;
    created.append(image);
  } else {
    created.textContent = initials(name);
    created.style.background = colour;
    created.style.color = textOn(colour);
  }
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
