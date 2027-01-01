// The line under the row of a broker: how old its figures are and what to do about it.
import type { ConnectionCard } from "../../api";
import { dateFr, parisDay } from "../../format";
import { chosen, isBank, isCash, isInsurance } from "./choix";
import { button, fromFile, isOld, moreName, node } from "./commun";
import { readingOf, reconnect, syncNow } from "./relance";

/** A connection opened again within this time is not worth a line. */
const SLOW_MS = 12_000;
/** The connection being opened, and since when. */
let opening: { id: string; since: number } | null = null;

type Action = "form" | "sync" | "reconnect";

interface Notice {
  tone: "" | "attente" | "gris" | "panne";
  strong: string;
  text: string;
  /** The first button is the one to try. */
  actions?: { label: string; run: Action }[];
}

const SYNC = { label: "Synchroniser", run: "sync" } as const;
const RECONNECT = { label: "Se reconnecter", run: "reconnect" } as const;

/** Whether this connection has been trying to open for a while. */
function isSlow(card: ConnectionCard): boolean {
  if (card.status !== "CONNECTING") {
    if (opening?.id === card.id) opening = null;
    return false;
  }
  if (opening?.id !== card.id) opening = { id: card.id, since: Date.now() };
  return Date.now() - opening.since > SLOW_MS;
}

function notice(card: ConnectionCard): Notice | null {
  const asOf = card.dataAsOf ?? card.lastSyncAt;
  const day = asOf === undefined ? null : dateFr(parisDay(asOf));
  if (fromFile(card)) {
    if (day === null) return null;
    const actions = [{ label: moreName(card), run: "form" as const }];
    if (isInsurance(card)) {
      return isOld(card)
        ? { tone: "attente", strong: `Relevé du ${day}.`, text: " Tes parts ont pu changer depuis.", actions }
        : { tone: "", strong: `Relevé du ${day}`, text: " · cours Yahoo, différés", actions };
    }
    return isOld(card)
      ? {
          tone: "attente",
          strong: `Ton fichier ${card.label} date du ${day}.`,
          text: " Si tu as acheté ou vendu depuis, importe la suite.",
          actions,
        }
      : { tone: "", strong: `Opérations jusqu'au ${day}`, text: " · cours Yahoo, différés", actions };
  }
  const meanwhile = isCash(card)
    ? " En attendant, tu vois les derniers cours de clôture."
    : day
      ? ` En attendant, tu vois tes données du ${day}.`
      : "";
  const asked = readingOf(card);
  if (asked === "running") return { tone: "attente", strong: `Synchronisation de ${card.label}…`, text: "" };
  if (card.status === "ACTION_NEEDED") {
    return card.action === "CODE"
      ? {
          tone: "attente",
          strong: `${card.label} demande un code.`,
          text: meanwhile,
          actions: [{ label: "Saisir le code", run: "form" }],
        }
      : {
          tone: "attente",
          strong: `${card.label} attend ta confirmation sur ton téléphone.`,
          text: meanwhile,
          actions: [{ label: "Renvoyer la demande", run: "reconnect" }],
        };
  }
  if (isSlow(card)) {
    return {
      tone: "attente",
      strong: `${card.label} est injoignable pour l'instant.`,
      text: ` Vigie réessaie tout seul. Si cela dure, vérifie ta connexion Internet.${meanwhile}`,
      actions: [RECONNECT],
    };
  }
  const why = card.failure ? ` ${card.failure.reason}` : "";
  if (card.status === "DISCONNECTED" && isBank(card)) {
    const text = why || " Retape ton mot de passe pour mettre tes comptes à jour.";
    return { tone: "gris", strong: `Ta session ${card.label} est finie.`, text, actions: [{ label: "Se reconnecter", run: "form" }] };
  }
  if (card.status === "DISCONNECTED") {
    const text = day ? ` Tu vois tes données du ${day}.` : "";
    return { tone: "gris", strong: `${card.label} est déconnecté.`, text: why + text, actions: [{ label: "Se connecter", run: "form" }] };
  }
  if (card.status === "FAILING") {
    return {
      tone: "panne",
      strong: `La synchronisation de ${card.label} a échoué.`,
      text: why + (day ? ` Tu vois tes données du ${day}.` : ""),
      actions: card.failure?.remedy === "RECONNECT" ? [RECONNECT, SYNC] : [SYNC, RECONNECT],
    };
  }
  if (asked === "silent") {
    return {
      tone: "attente",
      strong: `${card.label} n'a pas répondu à la synchronisation.`,
      text: day ? ` Tu vois tes données du ${day}.` : "",
      actions: [SYNC, RECONNECT],
    };
  }
  return null;
}

export function createBandeau(openForm: (code: string) => void) {
  const banner = node("div", "bandeau-courtier");
  document.querySelector(".cadre")!.append(banner);
  let drawn = "";

  return {
    render(): void {
      const card = chosen();
      const found = card && notice(card);
      banner.hidden = !found;
      // Drawn again only when it changes: its button may have the keyboard.
      const key = JSON.stringify([card?.id, found]);
      if (key === drawn || !card || !found) return;
      drawn = key;
      const text = node("span");
      text.append(node("strong", "", found.strong), found.text);
      banner.dataset.etat = found.tone;
      banner.replaceChildren(text);
      const run: Record<Action, () => void> = {
        form: () => openForm(card.broker),
        sync: () => void syncNow(card),
        reconnect: () => void reconnect(card, openForm),
      };
      found.actions?.forEach((action, i) => {
        banner.append(button(action.label, `bascule${found.tone && i === 0 ? " fort" : ""}`, run[action.run]));
      });
    },
  };
}
