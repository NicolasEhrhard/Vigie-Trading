import { hasAccounts, onConnectionsView } from "../marche";

/** The views that show nothing worth reading without an account. */
const HOSTS = [".centre", "#vueBilan", "#vueFiscalite", "#vueMiroir", "#vueProjection"];

/**
 * The common empty state (PLAN-8 D7): a base without any account says so, and offers to add a
 * broker. It knows no broker by name: the screen of the connections lists the ones Vigie reads.
 */
export function createEtatVide(onAdd: () => void) {
  const banners: HTMLElement[] = [];
  for (const selector of HOSTS) {
    const host = document.querySelector<HTMLElement>(selector);
    if (!host) continue;
    const banner = document.createElement("div");
    banner.className = "etat-vide";
    banner.hidden = true;
    const text = document.createElement("p");
    text.textContent = "Aucun compte pour l'instant.";
    const add = document.createElement("button");
    add.type = "button";
    add.className = "principal";
    add.textContent = "Ajouter un courtier";
    add.addEventListener("click", onAdd);
    banner.append(text, add);
    host.prepend(banner);
    banners.push(banner);
  }

  function show(): void {
    const empty = !hasAccounts();
    for (const banner of banners) {
      banner.hidden = !empty;
      // What the view would show is only zeros.
      banner.parentElement!.classList.toggle("sans-compte", empty);
    }
  }

  onConnectionsView(show);
  show();
}
