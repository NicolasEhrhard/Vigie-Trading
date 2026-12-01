import type { PortfolioSummary } from "../api";
import { montant, montantSigne, pct, sens } from "../format";
import type { View } from "../state";

/** Value of the whole portfolio and gain of the day. */
export function showTotals(summary: PortfolioSummary): void {
  const total = document.querySelector<HTMLElement>("#total")!;
  const today = document.querySelector<HTMLElement>("#totalJour")!;
  const note = summary.totalIsClose ? " (cours de clôture)" : "";
  total.textContent = montant(summary.total, 0) + note;
  const { gain, pct: change } = summary.today;
  today.className = `num ${sens(gain)}`;
  today.textContent = `${montantSigne(gain)} (${pct(change)}) aujourd'hui`;
}

/** The tabs of the top bar; the active one carries `aria-current`. */
export function createTabs(onSelect: (view: View) => void) {
  const tabs = [...document.querySelectorAll<HTMLButtonElement>(".vues button")];
  for (const tab of tabs) {
    tab.addEventListener("click", () => onSelect(tab.dataset.vue as View));
  }
  return {
    mark(view: View): void {
      for (const tab of tabs) {
        if (tab.dataset.vue === view) tab.setAttribute("aria-current", "page");
        else tab.removeAttribute("aria-current");
      }
    },
  };
}
