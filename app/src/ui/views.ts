import { remember, showForNow, state, type View } from "../state";
import { createTabs } from "./topbar";

const PAGES: Record<Exclude<View, "marches">, string> = {
  bilan: "#vueBilan",
  fiche: "#vueFiche",
  fiscalite: "#vueFiscalite",
  actualites: "#vueActualites",
  miroir: "#vueMiroir",
  projection: "#vueProjection",
  connexions: "#vueConnexions",
};

/** Switches between the views. Only Marchés keeps the layout of step 1. */
export function createViews(onShown: (view: View) => void) {
  const app = document.querySelector<HTMLElement>("#app")!;
  const tabs = createTabs((view) => show(view));
  /** The view the sheet goes back to. */
  let before: View = state.view === "fiche" ? "marches" : state.view;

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
    if (view === "fiche" && !state.ficheIsin) return;
    if (view === state.view) return;
    if (view !== "fiche") before = view;
    // « Connexions » is not remembered: Vigie does not open on it next time, only when no account is set up.
    if (view === "connexions") showForNow(view);
    else remember("view", view);
    render();
  }

  return {
    render,
    show,
    /** Opens the sheet of an instrument, from any view. */
    openSheet(isin: string): void {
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
