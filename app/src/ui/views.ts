import type { ConnectionCard } from "../api";
import { remember, showForNow, state, type View } from "../state";
import { isBank, isCash, isInsurance } from "./courtiers/choix";
import { createTabs } from "./topbar";

const PAGES: Record<Exclude<View, "marches">, string> = {
  bilan: "#vueBilan",
  fiche: "#vueFiche",
  fiscalite: "#vueFiscalite",
  actualites: "#vueActualites",
  projection: "#vueProjection",
  screener: "#vueScreener",
  courtier: "#vueCourtier",
  marge: "#vueMarge",
  historique: "#vueHistorique",
  contrat: "#vueContrat",
  operations: "#vueOperations",
  comptes: "#vueComptes",
  depenses: "#vueDepenses",
};

/** The pages of the other kinds of brokers: Vigie does not open on them for a cash one. */
const ELSEWHERE: readonly View[] = ["courtier", "marge", "historique", "contrat", "operations", "comptes", "depenses"];

/** The pages of a broker, from what its connection can do. */
export function viewsOf(card: ConnectionCard | null): readonly View[] {
  if (card === null) return ["courtier"];
  // Its third page comes with the lot 182 of PLAN-19.
  if (isBank(card)) return ["comptes", "depenses"];
  // A life insurance has what it holds, on the screen of Marchés, then its Bilan and its
  // operations, on pages of its own (PLAN-15 D10).
  if (isInsurance(card)) return ["marches", "contrat", "operations"];
  // A broker of leveraged accounts has its positions, on the screen of Marchés, its margin and
  // what it closed; nothing of the others.
  if (!isCash(card)) return ["marches", "marge", "historique"];
  const views: View[] = ["marches", "bilan", "fiche", "fiscalite", "actualites"];
  // XTB has no projection.
  if (card.broker !== "XTB") views.push("projection");
  // The screener looks for a title to follow or to look up at the source of the market.
  return card.capabilities.livePrices ? [...views, "screener"] : views;
}

/** Switches between the views. Only Marchés keeps the layout of step 1. */
export function createViews(onShown: (view: View) => void) {
  const app = document.querySelector<HTMLElement>("#app")!;
  const tabs = createTabs((view) => show(view));
  /** The views that can be opened, by the broker chosen. */
  let open: readonly View[] = viewsOf(null);
  /** The view the sheet goes back to. */
  let before: View = "marches";

  function render(): void {
    const view = state.view;
    app.classList.toggle("vue-page", view !== "marches");
    for (const [name, selector] of Object.entries(PAGES)) {
      document.querySelector<HTMLElement>(selector)!.hidden = name !== view;
    }
    tabs.mark(view);
    // The pages share one scrolling box: each one opens from its top.
    document.querySelector<HTMLElement>(".page-vue")!.scrollTop = 0;
    onShown(view);
  }

  function show(view: View): void {
    if (!open.includes(view)) return;
    if (view === "fiche" && !state.ficheIsin) return;
    if (view === state.view) return;
    if (view !== "fiche") before = view;
    remember("view", view);
    render();
  }

  return {
    render,
    show,
    offers: (view: View) => open.includes(view),
    /** The page of the nth tab on screen, from 1. */
    showNth(rank: number): void {
      const view = tabs.nth(rank);
      if (view) show(view);
    },
    /** The page to come back to; the sheet of an instrument is not one. */
    place: (): View => (state.view === "fiche" ? before : state.view),
    /** Another broker opens: its pages, on the one it was left on. */
    forBroker(views: readonly View[], page?: View): void {
      open = views;
      tabs.offer(views);
      const target = page && page !== "fiche" && views.includes(page) ? page : views.includes(state.view) ? state.view : views[0];
      // The page of a cash broker is the one Vigie opens on; the space of another is not kept.
      if (ELSEWHERE.includes(target)) showForNow(target);
      else if (target !== state.view) remember("view", target);
      if (target !== "fiche") before = target;
      render();
    },
    /** Opens the sheet of an instrument, from any view. */
    openSheet(isin: string): void {
      if (!open.includes("fiche")) return;
      if (state.view !== "fiche") before = state.view;
      remember("ficheIsin", isin);
      remember("view", "fiche");
      render();
    },
    /** Leaves the sheet for the view it was opened from. */
    back(): void {
      if (state.view !== "fiche") return;
      remember("view", before);
      render();
    },
  };
}
