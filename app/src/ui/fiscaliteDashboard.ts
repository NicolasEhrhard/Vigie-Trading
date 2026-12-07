// The Fiscalité as dashboards: its templates, its year, and what stays above the tiles.
import { montant, onDiscret } from "../format";
import { remember, state } from "../state";
import { node } from "./bilanView";
import { button, createGrid, createModeSwitch, keepDashboards, tile, type Template } from "./dashboardGrid";
import type { createFiscaliteView } from "./fiscaliteView";
import { WIDGETS, type Context, type Data } from "./fiscaliteWidgets";

const TEMPLATES: Record<string, Template> = {
  essentiel: {
    name: "L'essentiel",
    tiles: [
      tile("impot", 1, 1), tile("pvcto", 1, 1), tile("pvcrypto", 1, 1), tile("retenus", 1, 1),
      tile("ventescto", 2, 3), tile("chaquevente", 2, 3), tile("revenus", 2, 2), tile("reports", 2, 2),
    ],
  },
  declaration: {
    name: "Ma déclaration",
    tiles: [
      tile("resume", 4, 1), tile("declaration", 3, 5), tile("taux", 1, 2), tile("bareme", 1, 3),
      tile("ventescto", 2, 3), tile("ventescrypto", 2, 3),
    ],
  },
  vendre: {
    name: "Avant de vendre",
    tiles: [
      tile("toutvendre", 1, 1), tile("pvcto", 1, 1), tile("impot", 1, 1), tile("cinqans", 1, 1),
      tile("simulateur", 2, 5), tile("latent", 2, 3), tile("reports", 2, 2),
      tile("pea", 2, 3), tile("bareme", 2, 3),
    ],
  },
};

const report = (error: unknown) => console.error(error);

type Page = ReturnType<typeof createFiscaliteView>;

export function createFiscaliteDashboard(page: Page, onOpenSheet: (isin: string) => void) {
  const view = document.querySelector<HTMLElement>("#vueFiscalite")!;
  // The elements of the page that serve the dashboards too: moved, so that they stay the same.
  const simulator = view.querySelector<HTMLElement>(".simulateur")!;
  const exportsHome = view.querySelector<HTMLElement>(".tete .droite")!;
  const exportButtons = [...exportsHome.children];
  const years = node("div", "segments");
  const exports = node("div", "tb-exports");
  const deadline = node("p", "echeance");
  // The warning of the page: an estimate is never shown without it.
  const warning = view.querySelector<HTMLElement>(".bandeau")!.cloneNode(true) as HTMLElement;

  let data: Data | null = null;

  function renderFilters(): void {
    const list = !data
      ? []
      : data.result.years.includes(data.year)
        ? data.result.years
        : [...data.result.years, data.year].sort((a, b) => a - b);
    years.replaceChildren(
      ...list.map((value) => {
        const result = button("", String(value), String(value), () => {
          if (value === data?.year) return;
          page.choose(value);
          refresh().catch(report);
        });
        result.setAttribute("aria-pressed", String(value === data?.year));
        return result;
      }),
    );
    years.hidden = !list.length;
    const expiring = data?.result.expiring ?? 0;
    deadline.hidden = expiring <= 0.005;
    deadline.textContent = deadline.hidden
      ? ""
      : `${montant(expiring)} de moins-values ne seront plus utilisables après le 31 décembre ${data!.result.currentYear}.`;
  }

  const grid = createGrid<Data, Context>({
    host: view.querySelector<HTMLElement>("#fiscTableaux")!,
    saved: () => state.fiscDashboards,
    save: keepDashboards("fiscDashboards"),
    templates: TEMPLATES,
    widgets: WIDGETS,
    context: { openSheet: onOpenSheet, simulator },
    data: () => data,
    year: () => data?.year ?? new Date().getFullYear(),
    filters: [years, exports],
    renderFilters,
    notices: [deadline, warning],
    reload: () => void refresh().catch(report),
  });

  async function refresh(): Promise<void> {
    if (!grid.active()) return;
    const found = await page.load();
    if (!found || !grid.active()) return;
    data = found;
    grid.draw();
    if (grid.shows("simulator")) await page.refreshSimulator();
  }

  // At once, so that no amount waits for the next answer of the core.
  onDiscret(() => {
    if (grid.active()) grid.draw();
  });

  return {
    refresh,
    show(): void {
      exports.append(...exportButtons);
      grid.show();
    },
    hide(): void {
      grid.hide();
      exportsHome.append(...exportButtons);
    },
    closeTop: grid.closeTop,
  };
}

/** The switch of the Fiscalité between the long page and the dashboards, seen as one view. */
export function createFiscaliteModes(page: Page, dashboard: ReturnType<typeof createFiscaliteDashboard>) {
  const shown = () => (state.fiscMode === "tuiles" ? dashboard : page);
  createModeSwitch({
    group: document.querySelector<HTMLElement>("#fiscMode")!,
    long: document.querySelector<HTMLElement>("#fiscLongue")!,
    dashboards: document.querySelector<HTMLElement>("#fiscTableaux")!,
    mode: () => state.fiscMode,
    keep: (mode) => remember("fiscMode", mode),
    dashboard,
    switched: () => void shown().refresh().catch(report),
  });
  return { refresh: () => shown().refresh(), closeTop: () => dashboard.closeTop() };
}
