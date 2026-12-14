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
  PUBLICATION: "Publication",
  EXPOSURE: "Exposition",
  MACRO: "Macro",
  DEADLINE: "Échéance",
};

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
    ? "Les 30 derniers jours."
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
    parts.push(node("p", "tb-rien", "Rien de nouveau."));
  }
  parts.push(...briefing.coverage.map((text) => node("p", "discret", text)));
  return parts;
}
