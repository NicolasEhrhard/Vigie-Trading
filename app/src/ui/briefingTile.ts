// The tile « Depuis ta dernière visite » (PLAN-5 § 5.10): at most five dated facts, each with
// its source and a way to its proof. Read from the computer alone; no Claude, no score.
import type { Briefing, BriefingItem } from "../api";
import { dateFr, estDiscret } from "../format";
import type { View } from "../state";
import { node } from "./bilanView";
import { button } from "./outils";

export interface BriefingContext {
  openSheet: (isin: string) => void;
  show: (view: View) => void;
  markRead: (keys: string[]) => void;
}

const KINDS: Record<BriefingItem["kind"], string> = {
  CONTRADICTED: "Critère contredit",
  PUBLICATION: "Publication",
  EXPOSURE: "Exposition",
  MACRO: "Macro",
  DEADLINE: "Échéance",
};

/** The five readings, each in the view that already holds it. */
const ROUTINES: [string, string, View][] = [
  ["Jour", "les mouvements et les événements du jour", "marches"],
  ["Semaine", "les expositions, les sensibilités, l'agenda", "radar"],
  ["Trimestre", "les hypothèses à revoir après publication, sur chaque fiche", "bilan"],
  ["Semestre", "le Miroir : habitudes et décisions", "miroir"],
  ["Année", "la comparaison à la référence passive, dans le Miroir", "miroir"],
];

function line(item: BriefingItem, context: BriefingContext): HTMLElement {
  const row = node("li");
  // What the user wrote, or did, is not told on a screen that hides amounts.
  const title = item.private && estDiscret() ? "Un élément personnel (masqué en mode discret)" : item.title;
  const open = button(
    title,
    () => {
      if (item.isin) context.openSheet(item.isin);
      else context.show(item.kind === "EXPOSURE" ? "bilan" : "radar");
    },
    "lien",
  );
  const origin = [KINDS[item.kind], item.day ? dateFr(item.day) : "", item.source].filter(Boolean).join(" · ");
  row.append(open, node("div", "discret", origin));
  return row;
}

export function briefingParts(briefing: Briefing, context: BriefingContext): Node[] {
  const since = briefing.firstVisit
    ? "Première lecture : les trente derniers jours."
    : `Depuis le ${dateFr(briefing.since)}.`;
  const parts: Node[] = [node("p", "discret", since)];
  if (briefing.items.length) {
    const items = node("ul", "tb-liste tb-briefing");
    items.append(...briefing.items.map((item) => line(item, context)));
    parts.push(items);
    const read = button("Marquer comme lu", () => context.markRead(briefing.items.map((item) => item.key)));
    parts.push(read);
    if (briefing.waiting) parts.push(node("p", "discret", `${briefing.waiting} autre(s) ensuite.`));
  } else {
    parts.push(node("p", "tb-rien", "Rien de nouveau dans ce que Vigie a sur cet ordinateur."));
  }
  parts.push(...briefing.coverage.map((text) => node("p", "discret", text)));
  const routines = node("details");
  routines.append(node("summary", "", "Lire par horizon"));
  const list = node("ul", "tb-liste");
  for (const [name, text, view] of ROUTINES) {
    const row = node("li");
    row.append(button(name, () => context.show(view), "lien"), ` : ${text}.`);
    list.append(row);
  }
  routines.append(list);
  parts.push(routines);
  return parts;
}
