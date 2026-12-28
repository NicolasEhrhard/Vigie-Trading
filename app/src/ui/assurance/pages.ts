// The three pages of a connection of life insurance, and the figures they share.
import { insuranceView, type InsuranceView } from "../../api";
import { node } from "../courtiers/commun";
import { createContractBilan } from "./bilan";
import { createOperations } from "./operations";
import { createPositions } from "./positions";

export function createInsurancePages(onRead: (view: InsuranceView) => void) {
  const find = (id: string) => document.querySelector<HTMLElement>(id)!;
  const positions = createPositions(find("#positionsAssurance"));
  const bilan = createContractBilan(find("#bilanAssurance"));
  const operations = createOperations(find("#operationsAssurance"));
  let connection = "";
  /** What is on the pages, to leave them alone when nothing changed. */
  let drawn = "";

  async function refresh(): Promise<void> {
    const asked = connection;
    if (!asked) return;
    const view = await insuranceView(asked);
    if (asked !== connection || !view) return;
    onRead(view);
    const now = JSON.stringify(view);
    if (now === drawn) return;
    drawn = now;
    positions.show(view);
    bilan.show(view);
    operations.show(view);
  }

  function render(): void {
    positions.render();
    bilan.render();
    operations.render();
  }

  return {
    selected: positions.selected,
    refresh,
    /** Draws again what is on screen: another page, the theme, the discreet mode. */
    render,
    /** One of the pages has just opened. */
    opened(): void {
      render();
    },
    /** Another connection opens, or none: nothing of the last one stays. */
    open(id: string, key?: string): void {
      connection = id;
      drawn = "";
      positions.show(null);
      bilan.show(null);
      operations.show(null);
      positions.choose(key ?? null);
      if (id) find("#positionsAssurance .centre-support").append(node("p", "attente", "Lecture du contrat…"));
    },
  };
}
