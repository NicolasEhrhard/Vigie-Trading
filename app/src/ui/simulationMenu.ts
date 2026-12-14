import type { AccountKind } from "../api";
import type { Operation } from "../simulation";
import { button, node } from "./outils";

export function simulationMenu(row: HTMLElement, isin: string, held: boolean, host: HTMLElement, account?: AccountKind) {
  row.dataset.simulate = isin;
  row.dataset.held = String(held);
  if (account) row.dataset.account = account;
  host.classList.add("sim-host");
  const more = node("button", "sim-more", "•••");
  more.type = "button";
  more.setAttribute("aria-label", "Actions du titre");
  more.title = "Actions du titre";
  more.addEventListener("keydown", (e) => e.stopPropagation());
  host.append(more);
}

export type Actions = Record<"chart" | "sheet" | "ask" | "alert", (isin: string) => void>;

export function bindMenus(actions: Actions, open: (isin: string, account?: AccountKind, op?: Operation) => void) {
  const menu = node("div", "sim-menu");
  menu.hidden = true;
  document.body.append(menu);
  let origin: HTMLElement | null = null;
  function close() {
    if (menu.hidden) return;
    menu.hidden = true;
    origin?.focus({ preventScroll: true });
  }
  function show(e: MouseEvent) {
    const target = e.target as HTMLElement;
    const row = target.closest<HTMLElement>("[data-simulate]");
    if (!row || (e.type === "click" && !target.closest(".sim-more"))) return;
    e.preventDefault();
    e.stopPropagation();
    origin = row.querySelector<HTMLElement>(".sim-more");
    const isin = row.dataset.simulate!;
    const account = row.dataset.account as AccountKind | undefined;
    function item(label: string, run: () => void, accent = false) {
      menu.append(button(label, () => { close(); run(); }, accent ? "sim-accent" : ""));
    }
    menu.replaceChildren();
    item("Ouvrir la fiche", () => actions.sheet(isin));
    item("Ouvrir le graphique", () => actions.chart(isin));
    menu.append(node("strong", "", "◇ Simuler une opération"));
    if (row.dataset.held === "true") {
      item("Renforcer", () => open(isin, account, "add"), true);
      item("Réduire", () => open(isin, account, "reduce"), true);
      item("Clôturer", () => open(isin, account, "close"), true);
    } else item("Ouvrir une position", () => open(isin, account, "open"), true);
    menu.append(node("hr"));
    item("Créer une alerte", () => actions.alert(isin));
    item("Demander à Claude", () => actions.ask(isin));
    const rect = origin!.getBoundingClientRect();
    menu.hidden = false;
    menu.style.left = Math.max(0, Math.min(e.clientX || rect.left, innerWidth - menu.offsetWidth - 6)) + "px";
    menu.style.top = Math.max(0, Math.min(e.clientY || rect.bottom, innerHeight - menu.offsetHeight - 6)) + "px";
    menu.querySelector<HTMLElement>("button")?.focus();
  }
  document.addEventListener("contextmenu", show, true);
  document.addEventListener("click", show, true);
  document.addEventListener("pointerdown", (e) => {
    if (!menu.contains(e.target as Node)) close();
  }, true);
  window.addEventListener("resize", close);
  return { menu, close };
}
