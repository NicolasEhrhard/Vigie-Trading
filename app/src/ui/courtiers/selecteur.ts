// The broker chosen at the top right, and the tile of the connected ones.
import type { ConnectionCard } from "../../api";
import { refreshConnections } from "../../marche";
import { cards, chosen } from "./choix";
import { button, connectAction, dot, node, removeConnection, removeName, removeText, report, stateBadge, stateText } from "./commun";

const CHEVRON =
  '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>';

export function createSelecteur(
  dialog: { openAdd: () => void; openForm: (code: string) => void },
  onChoose: (connection: string) => void,
) {
  const trigger = document.querySelector<HTMLButtonElement>("#courtierBouton")!;
  const tile = document.querySelector<HTMLElement>("#tuileCourtiers")!;
  const wrapper = document.querySelector<HTMLElement>("#courtier")!;
  let tileOpen = false;
  /** The connection that asks for the confirmation of its disconnection, in the tile. */
  let confirming: string | null = null;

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
        button(removeName(card), "danger", () => {
          confirming = null;
          void removeConnection(card);
        }),
      );
      row.append(
        who,
        node("p", "", removeText(card)),
        actions,
      );
      return row;
    }
    const pick = node("button", "ligne");
    pick.type = "button";
    if (card.id === chosen()?.id) pick.setAttribute("aria-current", "true");
    const action = connectAction(card, dialog.openForm);
    const text = node("span", "texte");
    text.append(node("span", "titre", card.label));
    // A line with a button of its own says its state in words under the name, not on its right.
    const under = [...(action ? [stateText(card)] : []), ...card.accounts].join(" · ");
    if (under) text.append(node("span", "sous", under));
    pick.append(dot(card.brokerName, card.colour), text);
    if (!action) pick.append(stateBadge(card));
    pick.addEventListener("click", () => {
      closeTile();
      onChoose(card.id);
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
      more.title = removeName(card);
      more.setAttribute("aria-label", removeName(card));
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
      dialog.openAdd();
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
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && tileOpen) closeTile();
  });

  return {
    render(): void {
      renderTrigger();
      renderTile();
    },
    open: openTile,
    close: closeTile,
  };
}
