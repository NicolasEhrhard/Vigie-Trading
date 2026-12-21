// The space of the chosen broker, for the kinds of accounts that have no pages of their own.
import { connectionSync, leverageView } from "../../api";
import { estDiscret, montant, montantSigne, sensPerso } from "../../format";
import { renderLeverage } from "../connexions/levier";
import { chosen } from "./choix";
import { ACCESS, button, connectAction, dataDate, dot, FAMILY, fromFile, node, report, stateBadge } from "./commun";

export function createEspace(dialog: { openAdd: () => void; openForm: (code: string) => void }) {
  const space = document.querySelector<HTMLElement>("#espaceCourtier")!;

  /** What the space last asked for, so that a late answer for another broker is dropped. */
  let spaceFor = "";

  function render(): void {
    const card = chosen();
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
    const connect = connectAction(card, dialog.openForm);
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

  return { render };
}
