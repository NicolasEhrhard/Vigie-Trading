import { dateFr, onDiscret, parisDay } from "../format";
import { onConnectionsView, refreshConnections } from "../marche";
import { remember } from "../state";
import { chosen, isCash, ofPages } from "./courtiers/choix";
import { button, fromFile, isOld, node, report } from "./courtiers/commun";
import { createDialogue } from "./courtiers/dialogue";
import { createEspace } from "./courtiers/espace";
import { createSelecteur } from "./courtiers/selecteur";

/**
 * « Mes courtiers » (PLAN-10): the broker chosen at the top right, the tile of the connected ones
 * with its « + », the dialog of connection, and the space of the chosen broker. Nothing of one
 * broker enters the space of another. A broker of cash accounts (Trade Republic) opens the pages
 * of Vigie as they were; a broker of leveraged accounts (IG) opens its own space, drawn here.
 * `onPages` is told each time the broker of the pages may have changed, before `onKind`, which is
 * told when the kind of the broker chosen changes; both once Vigie is started.
 */
export function createCourtiers(onPages: () => void, onKind: (cash: boolean) => void) {
  /** Whether the chosen broker keeps cash accounts; null before the first draw. */
  let kind: boolean | null = null;
  let started = false;

  const dialog = createDialogue(
    () => selector.close(),
    (connection) => {
      remember("courtier", connection);
      refreshConnections().catch(report);
    },
  );
  const space = createEspace(dialog);
  const selector = createSelecteur(dialog, (connection) => {
    remember("courtier", connection);
    renderAll();
  });

  /** Tells the pages when the kind of broker changes: cash accounts, or an account to leverage. */
  function notifyKind(): void {
    const card = chosen();
    const cash = card !== null && isCash(card);
    if (cash === kind) return;
    kind = cash;
    if (started) onKind(cash);
  }

  /** How old the pages are, when they come from a file, and the way to bring the rest (D9). */
  const banner = node("div", "bandeau-import");
  document.querySelector(".barre")!.after(banner);

  function renderBanner(): void {
    const card = chosen();
    banner.hidden = card === null || !fromFile(card) || card.dataAsOf === undefined;
    if (banner.hidden || card?.dataAsOf === undefined) return;
    const old = isOld(card);
    const day = dateFr(parisDay(card.dataAsOf));
    banner.classList.toggle("vieux", old);
    const text = node("span");
    text.append(
      node("strong", "", old ? `Ton fichier ${card.label} date du ${day}.` : `Opérations jusqu'au ${day}`),
      old ? " Si tu as acheté ou vendu depuis, importe la suite." : "",
    );
    banner.replaceChildren(
      text,
      button("Importer la suite", old ? "principal" : "secondaire petit", () => dialog.openForm(card.broker)),
    );
  }

  function renderAll(): void {
    selector.render();
    renderBanner();
    space.render();
    if (started) onPages();
    notifyKind();
  }

  onConnectionsView(() => {
    renderAll();
    dialog.sync();
  });
  // The amounts shown in the space are masked here, not by the core.
  onDiscret(() => space.render());
  renderAll();
  started = true;
  refreshConnections().catch(report);

  return {
    /** Whether the broker chosen keeps cash accounts: the pages of Vigie as they were. */
    cashChosen(): boolean {
      const card = chosen();
      return card !== null && isCash(card);
    },
    /** The connection whose accounts the pages show. */
    ofPages,
    /** Draws again, once the broker chosen last time is read: the connections may come before it. */
    render: renderAll,
    /** The tile of the brokers, from anywhere (a connection that fails, the state of the bar). */
    openTile: selector.open,
    /** The dialog that offers a broker to connect. */
    openAdd: dialog.openAdd,
  };
}
