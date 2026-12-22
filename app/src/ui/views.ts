import { remember, showForNow, state, type View } from "../state";
import { createTabs } from "./topbar";

const PAGES: Record<Exclude<View, "marches">, string> = {
  bilan: "#vueBilan",
  fiche: "#vueFiche",
  fiscalite: "#vueFiscalite",
  actualites: "#vueActualites",
  projection: "#vueProjection",
  screener: "#vueScreener",
  courtier: "#vueCourtier",
};

/** The pages of a broker of cash accounts (Trade Republic): the whole of Vigie as it was. */
const CASH_VIEWS: readonly View[] = ["marches", "bilan", "fiche", "fiscalite", "actualites", "projection", "screener"];
/** The page of a broker of leveraged accounts: its own space, and nothing else. */
const SPACE_VIEWS: readonly View[] = ["courtier"];

/** Switches between the views. Only Marchés keeps the layout of step 1. */
export function createViews(onShown: (view: View) => void) {
  const app = document.querySelector<HTMLElement>("#app")!;
  const tabs = createTabs((view) => show(view));
  /** The views that can be opened, by the kind of the broker chosen. */
  let open: readonly View[] = CASH_VIEWS;
  /** The page of a cash broker Vigie comes back to when it is chosen again. */
  let lastCash: View = CASH_VIEWS.includes(state.view) && state.view !== "fiche" ? state.view : "marches";
  /** The view the sheet goes back to. */
  let before: View = lastCash;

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
    lastCash = view === "fiche" ? lastCash : view;
    remember("view", view);
    render();
  }

  return {
    render,
    show,
    /**
     * A broker of cash accounts opens Vigie as it was; a broker of leveraged accounts, its own
     * space alone. The page a cash broker was left on is not forgotten.
     */
    forBroker(cash: boolean): void {
      open = cash ? CASH_VIEWS : SPACE_VIEWS;
      const target: View = cash ? lastCash : "courtier";
      if (!cash) showForNow(target);
      else if (!CASH_VIEWS.includes(state.view)) showForNow(target);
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
