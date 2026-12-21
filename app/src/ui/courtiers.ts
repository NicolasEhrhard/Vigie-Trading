import type { ConnectionCard } from "../api";
import { onDiscret } from "../format";
import { connectionsNow, onConnectionsView, refreshConnections } from "../marche";
import { remember, state } from "../state";
import { createBandeau } from "./courtiers/bandeau";
import { chosen, ofPages } from "./courtiers/choix";
import { report } from "./courtiers/commun";
import { createDialogue } from "./courtiers/dialogue";
import { createEspace } from "./courtiers/espace";
import { createOnglets } from "./courtiers/onglets";

/**
 * « Mes courtiers » (PLAN-12): one tab per broker at the top of the window, the dialog of
 * connection, the line that says how fresh a broker is, and the space of the ones that have no
 * pages. Nothing of one broker enters the space of another. `onLeave` is told before another
 * broker opens, `onShown` each time the one open may have changed, `onDays` when the gains of the
 * day were read; all three once Vigie is started.
 */
export function createCourtiers(on: { leave: () => void; shown: () => void; days: () => void }) {
  let started = false;

  const dialog = createDialogue(
    () => tabs.closeMenu(),
    (connection) => {
      leave(connection);
      remember("courtier", connection);
      refreshConnections().catch(report);
    },
  );
  const space = createEspace(dialog);
  const banner = createBandeau(dialog.openForm);
  const tabs = createOnglets(dialog, choose, () => started && on.days());

  function leave(next: string): void {
    if (started && chosen() !== null && chosen()?.id !== next) on.leave();
  }

  function choose(connection: string): void {
    if (chosen()?.id === connection && state.courtier === connection) return;
    leave(connection);
    remember("courtier", connection);
    renderAll();
  }

  function renderAll(): void {
    const card = chosen();
    if (card) document.documentElement.style.setProperty("--m", card.colour);
    tabs.render();
    banner.render();
    space.render();
    if (started) on.shown();
  }

  /** A broker that left Vigie comes back at the end of the row, not at its old place. */
  function forgetGone(): void {
    const known = connectionsNow()?.connections.map((card) => card.id);
    if (!known) return;
    const kept = state.ordreCourtiers.filter((id) => known.includes(id));
    if (kept.length !== state.ordreCourtiers.length) remember("ordreCourtiers", kept);
  }

  onConnectionsView(() => {
    forgetGone();
    renderAll();
    dialog.sync();
    tabs.readSoon();
  });
  // The amounts shown here are masked by the screen, not by the core.
  onDiscret(() => {
    tabs.render();
    space.render();
  });
  // What hangs under the two rows, and the line of freshness, follows their height.
  const frame = document.querySelector<HTMLElement>(".cadre")!;
  new ResizeObserver(() => {
    if (frame.offsetHeight) document.documentElement.style.setProperty("--haut", `${frame.offsetHeight}px`);
  }).observe(frame);
  renderAll();
  started = true;
  refreshConnections().catch(report);

  return {
    /** The broker whose tab is open; null while there is none. */
    current: (): ConnectionCard | null => chosen(),
    /** The connection whose accounts the pages show. */
    ofPages,
    /** Draws again, once the broker chosen last time is read: the connections may come before it. */
    render: renderAll,
    choose,
    step: tabs.step,
    dayOf: tabs.dayOf,
    showGain: tabs.showGain,
    /** Closes the menu of a tab or the dialog; tells whether one was open. */
    closeTop: (): boolean => tabs.closeMenu() || dialog.close(),
    dialogOpen: dialog.isOpen,
    /** The dialog that offers a broker to connect. */
    openAdd: dialog.openAdd,
  };
}
