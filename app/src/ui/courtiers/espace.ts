// The space of the chosen broker, for the kinds of accounts that have no other page.
import { leverageView } from "../../api";
import { montantSigne, sensPerso } from "../../format";
import { connectionsNow } from "../../marche";
import { renderLeverage } from "../connexions/levier";
import { chosen } from "./choix";
import { ACCESS, button, dataDate, FAMILY, node, report } from "./commun";

export function createEspace(dialog: { openAdd: () => void }) {
  const space = document.querySelector<HTMLElement>("#espaceCourtier")!;

  /** What the space last asked for, so that a late answer for another broker is dropped. */
  let spaceFor = "";

  function render(): void {
    const card = chosen();
    // Before the first reading, nothing says yet that there is no broker.
    if (card === null && connectionsNow() === null) return;
    if (card === null) {
      const empty = node("section", "vide-courtier");
      const sign = node("span", "logo-courtier plus grand", "+");
      sign.setAttribute("aria-hidden", "true");
      empty.append(
        sign,
        node("h1", "", "Aucun courtier connecté"),
        node("p", "", "Connecte un courtier pour voir ses comptes. Vigie ne fait que lire : jamais d'ordre."),
        button("Connecter un courtier", "principal", dialog.openAdd),
      );
      space.replaceChildren(empty);
      spaceFor = "";
      return;
    }
    const again = spaceFor === card.id;
    spaceFor = card.id;
    const section = node("section", "espace");
    const tags = node("div", "etiquettes");
    tags.append(node("span", "badge", ACCESS[card.capabilities.access]));
    for (const family of card.capabilities.families) tags.append(node("span", "badge", FAMILY[family]));
    if (card.accounts.length > 0) tags.append(node("span", "discret", card.accounts.join(" · ")));

    // The name, the state, the capital and what to do about the connection are above, in its rows.
    const worth = node("div", "valeur-courtier");
    if (card.runningGain !== undefined) {
      const gain = node("span", "discret", "gains en cours : ");
      gain.append(node("span", `num ${sensPerso(card.runningGain)}`, montantSigne(card.runningGain)));
      worth.append(gain);
    }
    const asOf = card.dataAsOf ?? card.lastSyncAt;
    if (asOf !== undefined) worth.append(node("span", "discret", dataDate(asOf)));
    section.append(tags, worth);

    // A leveraged connection holds more than a value: its accounts, margin and positions.
    if (card.capabilities.families.includes("LEVERAGED")) {
      const detail = node("div", "detail-courtier");
      // Read once a minute: what was there stays until the new figures come.
      const before = again ? space.querySelector(".detail-courtier") : null;
      detail.append(...(before ? before.childNodes : [node("p", "discret", "Lecture des comptes…")]));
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

  return { render };
}
