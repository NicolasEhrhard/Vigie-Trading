// The line under the row of a broker: how old its figures are and what to do about it.
import type { ConnectionCard } from "../../api";
import { dateFr, parisDay } from "../../format";
import { chosen, isCash } from "./choix";
import { button, fromFile, isOld, node } from "./commun";

interface Notice {
  tone: "" | "attente" | "gris" | "panne";
  strong: string;
  text: string;
  action?: string;
}

function notice(card: ConnectionCard): Notice | null {
  const asOf = card.dataAsOf ?? card.lastSyncAt;
  const day = asOf === undefined ? null : dateFr(parisDay(asOf));
  if (fromFile(card)) {
    if (day === null) return null;
    const action = "Importer la suite";
    return isOld(card)
      ? {
          tone: "attente",
          strong: `Ton fichier ${card.label} date du ${day}.`,
          text: " Si tu as acheté ou vendu depuis, importe la suite.",
          action,
        }
      : { tone: "", strong: `Opérations jusqu'au ${day}`, text: `, lues dans ton fichier ${card.label}`, action };
  }
  const meanwhile = isCash(card)
    ? " En attendant, tu vois les derniers cours de clôture."
    : day
      ? ` En attendant, tu vois tes données du ${day}.`
      : "";
  if (card.status === "ACTION_NEEDED") {
    return card.action === "CODE"
      ? { tone: "attente", strong: `${card.label} demande un code.`, text: meanwhile, action: "Saisir le code" }
      : { tone: "attente", strong: `${card.label} attend ta confirmation sur ton téléphone.`, text: meanwhile };
  }
  if (card.status === "DISCONNECTED") {
    const text = day ? ` Tu vois tes données du ${day}.` : "";
    return { tone: "gris", strong: `${card.label} est déconnecté.`, text, action: "Se connecter" };
  }
  if (card.status === "FAILING") {
    return { tone: "panne", strong: `${card.label} ne répond plus.`, text: day ? ` Tu vois tes données du ${day}.` : "" };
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
      if (found.action) {
        banner.append(button(found.action, `bascule${found.tone ? " fort" : ""}`, () => openForm(card.broker)));
      }
    },
  };
}
