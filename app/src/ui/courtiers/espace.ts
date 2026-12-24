// The page of Vigie while no broker is connected: every broker has its pages.
import { connectionsNow } from "../../marche";
import { chosen } from "./choix";
import { button, node } from "./commun";

export function createEspace(dialog: { openAdd: () => void }) {
  const space = document.querySelector<HTMLElement>("#espaceCourtier")!;

  function render(): void {
    // Before the first reading, nothing says yet that there is no broker.
    if (chosen() !== null || connectionsNow() === null) {
      space.replaceChildren();
      return;
    }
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
  }

  return { render };
}
