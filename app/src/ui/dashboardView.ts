// The Bilan as dashboards: its templates, its choices of account and year, and what it asks the core.
import {
  agenda,
  allocationTarget,
  benchmarkCurve,
  bilanGet,
  briefingGet,
  briefingMarkRead,
  feesProjection,
  projectionRun,
  portfolioSummary,
  type AiRunningEvent,
  type Scope,
  brokerNow,
} from "../api";
import { onDiscret, parisDay } from "../format";
import { BILAN_AXES, remember, state, type View } from "../state";
import { readSettings as readFeeSettings } from "./fraisView";
import { planOf, readProjection } from "./projectionView";
import { node } from "./bilanView";
import { createBriefCard } from "./claudeCard";
import { button, createGrid, createModeSwitch, keepDashboards, tile, type Template } from "./dashboardGrid";
import { WIDGETS, type Context, type Data } from "./dashboardWidgets";

const SCOPES: [Scope, string][] = [["ALL", "Tous"], ["PEA", "PEA"], ["CTO", "CTO"], ["CRYPTO", "Crypto"]];

const TEMPLATES: Record<string, Template> = {
  essentiel: {
    name: "L'essentiel",
    tiles: [
      tile("courbe", 3, 3), tile("repartition", 1, 3), tile("periodes", 4, 1),
      tile("positions", 3, 4), tile("mouvements", 1, 2), tile("avenir", 1, 2),
    ],
  },
  controle: {
    name: "Poste de contrôle",
    tiles: [
      tile("valeur", 1, 1), tile("annee", 1, 1), tile("rendement", 1, 1), tile("dividendes", 1, 1),
      tile("courbe", 2, 3), tile("repartition", 1, 3, "kind"), tile("mouvements", 1, 3),
      tile("mois", 2, 2), tile("jours", 2, 2),
      tile("risque", 2, 3), tile("couts", 1, 3), tile("avenir", 1, 3),
    ],
  },
  revenus: {
    name: "Revenus",
    tiles: [
      tile("dividendes", 3, 3), tile("avenir", 1, 3), tile("annee", 1, 1), tile("rendement", 1, 1),
      tile("valeur", 2, 1), tile("mois", 2, 3), tile("couts", 2, 3), tile("jours", 4, 2),
    ],
  },
  risque: {
    name: "Risque et diversification",
    tiles: [
      tile("repartition", 2, 3, "sector"), tile("repartition", 2, 3, "country"),
      tile("exposition", 2, 3), tile("correlations", 2, 3),
      tile("risque", 4, 3), tile("lignes", 4, 3),
    ],
  },
};

const report = (error: unknown) => console.error(error);

export function createDashboardView(
  onOpenSheet: (isin: string) => void,
  dialogs: Parameters<typeof createBriefCard>[0]["dialogs"],
  onShow: (view: View) => void,
) {
  const briefHost = node("div", "tb-brief");
  const brief = createBriefCard({ host: briefHost, dialogs });
  const scopes = node("div", "segments");
  const years = node("div", "segments");

  let year: number | null = null;
  let data: Data | null = null;
  /** The scope and index of what `data` holds beyond the Bilan. */
  let extraKey = "";
  /** The index that did not answer: not asked again at every price. */
  let failedKey = "";
  // Only the answer to the latest request is drawn.
  let ticket = 0;

  function renderFilters(): void {
    scopes.replaceChildren(
      ...SCOPES.map(([scope, label]) => {
        const result = button("", label, label, () => {
          remember("bilanScope", scope);
          renderFilters();
          refresh(true).catch(report);
        });
        result.dataset.c = scope;
        result.setAttribute("aria-pressed", String(scope === state.bilanScope));
        return result;
      }),
    );
    years.replaceChildren(
      ...(data?.bilan.years ?? []).map((value) => {
        const result = button("", String(value), String(value), () => {
          year = value;
          refresh(false).catch(report);
        });
        result.setAttribute("aria-pressed", String(value === year));
        return result;
      }),
    );
    years.hidden = !data?.bilan.years.length;
  }

  const grid = createGrid<Data, Context>({
    host: document.querySelector<HTMLElement>("#bilanTableaux")!,
    saved: () => state.dashboards,
    save: keepDashboards("dashboards"),
    templates: TEMPLATES,
    widgets: WIDGETS,
    context: {
      openSheet: onOpenSheet,
      brief: briefHost,
      show: onShow,
      markRead: (keys) => {
        const scope = state.bilanScope;
        briefingMarkRead(scope, keys)
          .then(() => briefingGet(scope))
          .then((value) => {
            if (!data || scope !== state.bilanScope) return;
            data.briefing = value;
            grid.draw();
          })
          .catch(report);
      },
    },
    data: () => data,
    year: () => data?.year ?? new Date().getFullYear(),
    filters: [scopes, years],
    renderFilters,
    reload: () => void refresh(true).catch(report),
    rendered: () => {
      if (grid.shows("brief")) brief.load().catch(report);
    },
  });

  /** Asks the core again. What changes less often is asked again only when `full`. */
  async function refresh(full = true): Promise<void> {
    if (!grid.active()) return;
    const request = ++ticket;
    const scope = state.bilanScope;
    let wanted = year ?? Number(parisDay(Date.now() / 1000).slice(0, 4));
    let bilan = await bilanGet(scope, wanted);
    if (request !== ticket) return;
    // The current year may hold no operation yet: show the latest year that does.
    if (bilan.years.length && !bilan.years.includes(wanted)) {
      wanted = bilan.years[bilan.years.length - 1];
      bilan = await bilanGet(scope, wanted);
      if (request !== ticket) return;
    }
    year = wanted;
    const key = `${brokerNow()}|${scope}|${state.bilanBenchmark}`;
    const kept = data && key === extraKey ? data : null;
    const next: Data = {
      bilan,
      year: wanted,
      agenda: kept?.agenda,
      summary: kept?.summary,
      benchmark: kept?.benchmark,
      briefing: kept?.briefing,
      fees: kept?.fees,
      projection: kept?.projection,
      targets: kept?.targets,
    };
    data = next;
    extraKey = key;
    grid.draw();

    // Kept even when a newer price asked again meanwhile: it is the same agenda and index.
    const extras: Promise<void>[] = [];
    const ask = <T>(promise: Promise<T>, keep: (into: Data, value: T) => void) =>
      extras.push(
        promise.then((value) => {
          if (data && extraKey === key) keep(data, value);
        }),
      );
    // The prices do not change the dates, nor the index.
    if (grid.shows("agenda") && (full || !next.agenda)) ask(agenda(scope), (into, value) => (into.agenda = value));
    if (grid.shows("summary")) ask(portfolioSummary(scope), (into, value) => (into.summary = value));
    if (grid.shows("briefing") && (full || !next.briefing)) ask(briefingGet(scope), (into, value) => (into.briefing = value));
    // Step 6 (PLAN-6): read again only at a full refresh, not at every price.
    if (grid.shows("fees") && (full || !next.fees)) {
      const hypotheses = readFeeSettings();
      ask(feesProjection(scope, 30, hypotheses.rate, hypotheses.monthly, false), (into, value) => (into.fees = value));
    }
    if (grid.shows("projection") && (full || !next.projection)) {
      const saved = readProjection();
      ask(projectionRun(saved.scope, planOf(saved)), (into, value) => (into.projection = value));
    }
    if (grid.shows("targets") && (full || !next.targets)) {
      ask(
        Promise.all(BILAN_AXES.map((axis) => allocationTarget(scope, axis).then((view) => [axis, view] as const))),
        (into, value) => (into.targets = Object.fromEntries(value)),
      );
    }
    if (state.bilanBenchmark === "NONE") next.benchmark = undefined;
    else if (grid.shows("benchmark") && (full || (!next.benchmark && failedKey !== key))) {
      ask(benchmarkCurve(scope, state.bilanBenchmark), (into, value) => (into.benchmark = value));
      extras[extras.length - 1] = extras[extras.length - 1].catch((error: unknown) => {
        failedKey = key;
        report(error);
      });
    }
    if (!extras.length) return;
    await Promise.all(extras.map((extra) => extra.catch(report)));
    if (grid.active() && extraKey === key) grid.draw();
  }

  // At once, so that no amount waits for the next answer of the core.
  onDiscret(() => {
    if (grid.active()) grid.draw();
  });

  return {
    refresh,
    show: grid.show,
    /** Left for the long page: the charts are let go. */
    hide(): void {
      ticket += 1;
      grid.hide();
    },
    agendaUpdated(): void {
      if (!grid.shows("agenda") || !data) return;
      const next = data;
      agenda(state.bilanScope)
        .then((value) => {
          next.agenda = value;
          if (next === data) grid.draw();
        })
        .catch(report);
    },
    /** The theme changed: the tiles are built again with its colours. */
    retheme: grid.render,
    loadBrief: () => brief.load(),
    aiRunning: (event: AiRunningEvent) => brief.running(event),
    closeTop: grid.closeTop,
  };
}

/** The switch of the Bilan between the long page and the dashboards, seen as one view. */
export function createBilanModes(
  page: {
    refresh: (full?: boolean) => Promise<void>;
    agendaUpdated: () => unknown;
    retheme: () => void;
    loadBrief: () => Promise<void>;
    aiRunning: (event: AiRunningEvent) => void;
  },
  dashboard: ReturnType<typeof createDashboardView>,
) {
  const shown = () => (state.bilanMode === "tuiles" ? dashboard : page);
  createModeSwitch({
    group: document.querySelector<HTMLElement>("#bilanMode")!,
    long: document.querySelector<HTMLElement>("#bilanLongue")!,
    dashboards: document.querySelector<HTMLElement>("#bilanTableaux")!,
    mode: () => state.bilanMode,
    keep: (mode) => remember("bilanMode", mode),
    dashboard,
    switched: () => {
      shown().refresh(true).catch(report);
      shown().loadBrief().catch(report);
    },
  });

  return {
    refresh: (full?: boolean) => shown().refresh(full),
    agendaUpdated: () => shown().agendaUpdated(),
    retheme(): void {
      page.retheme();
      dashboard.retheme();
    },
    loadBrief: () => shown().loadBrief(),
    aiRunning(event: AiRunningEvent): void {
      page.aiRunning(event);
      dashboard.aiRunning(event);
    },
    closeTop: () => dashboard.closeTop(),
  };
}
