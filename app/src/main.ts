import "@fontsource/barlow/400.css";
import "@fontsource/barlow/500.css";
import "@fontsource/barlow/600.css";
import "@fontsource/barlow-semi-condensed/400.css";
import "@fontsource/barlow-semi-condensed/500.css";
import "@fontsource/barlow-semi-condensed/600.css";
import "./styles/theme.css";
import "./styles/app.css";
import "./styles/etape2.css";
import "./styles/etape3.css";
import "./styles/etape4.css";
import "./styles/dashboard.css";
import "./styles/etape5.css";
import "./styles/dessins.css";
import "./styles/etroit.css";
import "./styles/simulation.css";
import "./styles/etape6.css";
import "./styles/etape8.css";
import "./styles/courtiers.css";
import "./styles/banque.css";
import "./styles/screener.css";
import "./styles/onglets.css";
import "./styles/levier.css";
import "./styles/assurance.css";
import { createSimulation } from "./ui/simulationPanel";
import {
  onAlertTriggered,
  onCandlesUpdated,
  onDiscretChanged,
  onEventsUpdated,
  onNewsUpdated,
  onOpenDay,
  onAiRunning,
  onAssistantStep,
  onPrices,
  onSheetUpdated,
  onSyncDone,
  dayCurve,
  daySparks,
  portfolioSummary,
  watchlistGet,
  brokerNow,
  leveragePeriods,
  leverageView,
  type InsuranceView,
  setBroker,
} from "./api";
import { adaptShortcuts, isMod } from "./platform";
import { parisDay } from "./format";
import { loadState, remember, state, type Mode } from "./state";
import { createActualitesView } from "./ui/actualitesView";
import { createAlertesPanel } from "./ui/alertesPanel";
import { createAssistantPanel } from "./ui/assistantPanel";
import { createBilanView } from "./ui/bilanView";
import { createHistorique } from "./ui/historiqueView";
import "./styles/historique.css";
import { createComptes } from "./ui/banque/comptes";
import { createDepenses } from "./ui/banque/depenses";
import { createMarge } from "./ui/margeView";
import "./styles/marge.css";
import { createChartView } from "./ui/chartView";
import { createClaudeDialogs } from "./ui/claudeDialogs";
import { createBilanModes, createDashboardView } from "./ui/dashboardView";
import { createDayPanel } from "./ui/dayPanel";
import { createDiscret } from "./ui/discret";
import { createFicheView } from "./ui/ficheView";
import { createFiscaliteDashboard, createFiscaliteModes } from "./ui/fiscaliteDashboard";
import { createFiscaliteView } from "./ui/fiscaliteView";
import { createFocusPanel } from "./ui/focusPanel";
import { createGainsPanel } from "./ui/gainsPanel";
import { delayedPrices, onConnectionsView, onMarketChange, pricesCome, startMarket } from "./marche";
import { createEtatVide } from "./ui/etatVide";
import { createCourtiers } from "./ui/courtiers";
import { createInsurancePages } from "./ui/assurance/pages";
import { createHoldings } from "./ui/assurance/positions";
import { isBank, isCash, isInsurance } from "./ui/courtiers/choix";
import { clearHeader, showBrokerKind, showInsurance, showLeverage } from "./ui/entete";
import { createLeverageMarkets } from "./ui/levier/marches";
import { createProjectionView } from "./ui/projectionView";
import { createMiseAJour } from "./ui/miseAJour";
import { createPalette } from "./ui/palette";
import { createRibbon } from "./ui/ribbon";
import { createScreenerView } from "./ui/screenerView";
import { createSommaire } from "./ui/sommaire";
import { createReglagesPanel } from "./ui/reglagesPanel";
import { createStatus } from "./ui/statusPanel";
import { showDayCurve as drawDayCurve, showTotals } from "./ui/topbar";
import { createViews, viewsOf } from "./ui/views";
import { createWatchlist } from "./ui/watchlist";
import { initTheme, onThemeChange } from "./theme";

/** Gains follow the live prices, but not at every message. */
const PRICE_REFRESH_MS = 2000;
const SYNC_REFRESH_MS = 300;
const DAY_CURVE_MS = 60_000;
const DAY_CURVE_RETRY_MS = 10_000;
/** The longest the chart stays hidden while the instrument of another broker is read. */
const ARRIVAL_MS = 4000;
const report = (error: unknown) => console.error(error);

/** Runs `task` once after `delay`, however many times it is asked meanwhile. */
function throttled(task: () => Promise<void>, delay: number): () => void {
  let planned = false;
  return () => {
    if (planned) return;
    planned = true;
    setTimeout(() => {
      planned = false;
      task().catch(report);
    }, delay);
  };
}

async function start(): Promise<void> {
  adaptShortcuts();
  const updates = createMiseAJour();
  // The tabs of the brokers and the dialog of connection. The pages are built below: a change of
  // broker is followed only once they are.
  let pagesReady = false;
  const courtiers = createCourtiers({
    leave: () => pagesReady && keepPlace(),
    shown: () => pagesReady && followBroker(),
    days: () => pagesReady && !onCash() && void showGains().catch(report),
  });
  /** Whether the broker open has the pages of cash accounts. */
  const onCash = () => {
    const card = courtiers.current();
    return card !== null && isCash(card);
  };
  /** Whether the broker open has leveraged accounts: the screen of Marchés then shows its
   * positions. */
  const onLeverage = () => {
    const card = courtiers.current();
    return card !== null && card.capabilities.families.includes("LEVERAGED");
  };
  /** Whether the broker open is a life insurance: it has pages of its own. */
  const onInsurance = () => {
    const card = courtiers.current();
    return card !== null && isInsurance(card);
  };
  /** Whether the broker open is a bank. */
  const onBank = () => {
    const card = courtiers.current();
    return card !== null && isBank(card);
  };
  /** Whether the pages of the cash broker are left for those of another kind. */
  const away = () => courtiers.current() !== null && !onCash();
  // Full screen hides the tabs, where each broker says its state.
  createStatus(() => {
    if (state.mode === "focus") toggleMode();
  });
  updates.start().catch(report);
  // Before anything is drawn: the screens ask it what the source of the market allows.
  await startMarket();

  // The charts measure their labels with these fonts.
  await Promise.all(
    [400, 600].map((weight) => document.fonts.load(`${weight} 12px "Barlow Semi Condensed"`)),
  );
  await loadState();
  // Before anything is drawn, so that no amount shows for an instant.
  const discret = createDiscret(() => refreshAll());
  await discret.load();
  await onDiscretChanged(({ on }) => discret.apply(on));
  // `views` and `fiche` are built below; a click only comes once they are.
  const openResults = (isin: string, periodEnd?: string) => {
    views.openSheet(isin);
    fiche.results(periodEnd);
  };
  const chart = createChartView(openResults);
  const markets = createLeverageMarkets((key) => openMarket(key));
  const holdings = createHoldings();
  const insurance = createInsurancePages(showContracts);
  const watchlist = createWatchlist(pick);
  const gains = createGainsPanel(pick, () => void showGains().catch(report));
  const ribbon = createRibbon(open);
  const focus = createFocusPanel();
  const dialogs = createClaudeDialogs();
  const assistant = createAssistantPanel(dialogs);
  const dayPanel = createDayPanel(
    (isin) => {
      if (state.view === "marches") open(isin);
      else views.openSheet(isin);
    },
    (question) => assistant.prefill(question),
    (isin, periodEnd) => openResults(isin, periodEnd),
  );
  // The long page and the dashboards, one at a time.
  const historique = createHistorique(() => courtiers.current());
  const marge = createMarge(() => courtiers.current());
  const comptes = createComptes(() => onBank());
  const depenses = createDepenses(() => onBank());
  const bilan = createBilanModes(
    createBilanView((isin) => views.openSheet(isin), dialogs, openResults),
    createDashboardView((isin) => views.openSheet(isin), dialogs, (view) => views.show(view)),
  );
  const fiscalitePage = createFiscaliteView();
  for (const id of ["#vueBilan", "#vueFiscalite"]) {
    createSommaire(document.querySelector<HTMLElement>(id)!);
  }
  // After the contents of the page: a dashboard may take a section of it away.
  const fiscalite = createFiscaliteModes(
    fiscalitePage,
    createFiscaliteDashboard(fiscalitePage, (isin) => views.openSheet(isin)),
  );
  const actualites = createActualitesView((isin) => views.openSheet(isin));
  const fiche = createFicheView({
    onOpenChart: (isin) => {
      open(isin);
      views.show("marches");
    },
    onBack: () => views.back(),
    dialogs,
  });
  const showInstrument = (isin: string) => {
    // An alert may be about a title of the cash broker, seen from another one.
    if (!onCash()) courtiers.choose(courtiers.ofPages());
    if (state.view === "marches") open(isin);
    else views.openSheet(isin);
  };
  const alertes = createAlertesPanel(showInstrument)
  const reglages = createReglagesPanel(discret.toggle);
  const simulation = createSimulation(dialogs, {
    sheet: (isin) => views.openSheet(isin),
    chart: (isin) => {
      open(isin);
      views.show("marches");
    },
    ask: (isin) => assistant.prefill(`Que dois-je surveiller sur ${isin} dans mon portefeuille ?`),
    alert: (isin) => {
      open(isin);
      views.show("marches");
      if (state.mode !== "focus") toggleMode();
      document.querySelector<HTMLElement>("#alertes select")?.focus();
    },
  });
  function simulateCurrent() {
    if (!onCash()) return;
    const isin = state.view === "fiche" ? state.ficheIsin : state.view === "marches" ? state.isin : null;
    if (isin) simulation.open(isin);
  }
  const projection = createProjectionView();
  const palette = createPalette(
    showInstrument,
    () => alertes.open(),
    () => views.show("projection"),
    () => courtiers.openAdd(),
    () => views.show("screener"),
    (page) => views.offers(page),
  );
  const screener = createScreenerView({
    sheet: (isin) => views.openSheet(isin),
    search: (name) => palette.open(name),
  });
  const views = createViews((view) => {
    dayPanel.close();
    alertes.close();
    reglages.close();
    bilan.closeTop();
    fiscalite.closeTop();
    // Full screen belongs to Marchés alone; the mode is kept for the way back.
    if (view === "marches") showMode(state.mode);
    else document.querySelector("#app")!.classList.remove("focus");
    if (view === "bilan") {
      bilan.refresh().catch(report);
      bilan.loadBrief().catch(report);
    }
    if (view === "fiche") fiche.show().catch(report);
    if (view === "comptes") comptes.refresh().catch(report);
    if (view === "depenses") depenses.refresh().catch(report);
    if (view === "marge") marge.refresh().catch(report);
    if (view === "historique") historique.refresh().catch(report);
    if (view === "contrat" || view === "operations") insurance.opened();
    if (view === "fiscalite") fiscalite.refresh().catch(report);
    if (view === "actualites") actualites.load().catch(report);
    if (view === "projection") projection.refresh().catch(report);
    if (view === "screener") screener.refresh().catch(report);
  });

  /** The page and the instrument a broker is left on, for when its tab is opened again. */
  function keepPlace(): void {
    const card = courtiers.current();
    if (!card) return;
    const isin = (onCash() ? state.isin : onInsurance() ? holdings.selected() : markets.selected()) ?? undefined;
    remember("placeCourtiers", { ...state.placeCourtiers, [card.id]: { page: views.place(), isin } });
  }

  /** The broker the screen shows; undefined before the first one. */
  let shown: string | null | undefined;
  /** A broker has just opened: its list says whether it still has the instrument it was left on. */
  let arriving = false;

  /** The instrument of the last broker is hidden until the one of the next broker is read. */
  let uncover: number | undefined;
  function hideCentre(): void {
    document.body.classList.add("courtier-arrive");
    window.clearTimeout(uncover);
    // Whatever happens, the page comes back.
    uncover = window.setTimeout(showCentre, ARRIVAL_MS);
  }
  function showCentre(): void {
    window.clearTimeout(uncover);
    document.body.classList.remove("courtier-arrive");
  }

  /** Whether the screen shows a broker of another kind than the cash ones. */
  let shownAway = false;
  /** Whether the list and the panel of the gains hold those of a life insurance. */
  let shownInsured = false;

  /** Another broker is open: its row, its pages, and nothing of the previous one. */
  function followBroker(): void {
    const card = courtiers.current();
    const next = courtiers.ofPages();
    // Its accounts may be read after it is set up.
    showBrokerKind(card);
    if (state.courtierComptant !== next) remember("courtierComptant", next);
    const first = shown === undefined;
    const pages = next !== brokerNow();
    if (!first && !pages && shown === (card?.id ?? null)) return;
    shown = card?.id ?? null;
    const leveraged = onLeverage();
    const back = shownAway && !away();
    shownAway = away();
    const place = !card || (first && !away()) ? undefined : state.placeCourtiers[card.id];
    document.body.classList.toggle("courtier-levier", onLeverage());
    clearHeader();
    dayPanel.enable(onCash());
    // The two share the list and the panel of the gains: nothing of one stays for the other.
    if (shownInsured || onInsurance()) {
      gains.reset();
      watchlist.reset();
      daySparksAt = 0;
    }
    shownInsured = onInsurance();
    holdings.open(card && onInsurance() ? card.id : "", place?.isin);
    if (pages) {
      setBroker(next);
      dayPanel.close();
      assistant.reset();
      dayPanel.showCurve([]);
      daySparksAt = 0;
      if (!first) {
        remember("scope", "ALL");
        remember("bilanScope", "ALL");
        gains.reset();
        watchlist.reset();
        ribbon.show([]);
        arriving = true;
        hideCentre();
        const isin = place?.isin ?? state.isin;
        if (!away() && isin) open(isin);
        showList().catch(report);
        alertes.refresh().catch(report);
        void showDaySparks();
      }
    }
    if (leveraged) {
      markets.reset(place?.isin);
      chart.clear("Lecture des positions…");
      showCentre();
    } else if (onInsurance()) {
      chart.clear("Lecture du contrat…");
      showCentre();
    } else if (back) {
      const isin = place?.isin ?? state.isin;
      if (!isin) chart.clear("");
      // The pages of the cash broker were kept: only the chart and the list come back.
      if (!pages) {
        if (isin) {
          hideCentre();
          open(isin);
        }
        showList().catch(report);
      }
    }
    insurance.open(card && onInsurance() ? card.id : "");
    views.forBroker(viewsOf(card), place?.page);
    if (!first) {
      showGains().catch(report);
      if (onInsurance()) void showDaySparks();
    }
  }

  // Light, dark or as the system (chosen in the settings); the charts draw their colours themselves.
  onThemeChange(() => {
    chart.retheme();
    bilan.retheme();
    fiche.retheme();
    insurance.render();
    listAfterSync();
  });

  /** Draws again everything that shows amounts, after a change of the discreet mode. */
  function refreshAll(): void {
    insurance.render();
    showGains().catch(report);
    showList().catch(report);
    chart.refresh().catch(report);
    focus.refresh().catch(report);
    alertes.refresh().catch(report);
    if (state.view === "bilan") bilan.refresh(false).catch(report);
    if (state.view === "fiscalite") fiscalite.refresh().catch(report);
    if (state.view === "projection") projection.refresh().catch(report);
    if (state.view === "fiche" && state.ficheIsin) fiche.updated(state.ficheIsin);
  }

  /** The chart of one position of the leveraged broker. */
  function openMarket(key: string): void {
    markets.select(key);
    chart.open(key, markets.feed).catch(report);
  }

  /** The chart of one support of a life insurance. */
  function openSupport(key: string): void {
    holdings.select(key);
    watchlist.select(key);
    chart.open(key, holdings.feed).catch(report);
  }

  /** A line of the list or of the positions was chosen. */
  function pick(key: string): void {
    if (onInsurance()) openSupport(key);
    else open(key);
  }

  /** The contracts were read: the bar, the list, the gains and the chart follow them. */
  function showContracts(view: InsuranceView): void {
    showInsurance(view);
    const before = holdings.selected();
    const key = holdings.show(view);
    watchlist.show(holdings.items());
    gains.show(holdings.summary());
    if (key === null) chart.clear("Aucun support dans ce contrat.");
    else if (key !== before || !holdings.opened()) openSupport(key);
    else if (!document.hidden && state.view === "marches") chart.refresh().catch(report);
  }

  function open(isin: string): void {
    // The chart is that of the leveraged broker: a list read meanwhile does not take it.
    if (away()) return;
    remember("isin", isin);
    watchlist.select(isin);
    ribbon.select(isin);
    chart
      .open(isin)
      .catch(report)
      .finally(() => {
        if (isin === state.isin) showCentre();
      });
    focus.open(isin).catch(report);
  }

  /** Workstation or full screen; the instrument and the chart settings stay. */
  function showMode(mode: Mode): void {
    // Full screen has no top bar to hang the detail of the day from.
    dayPanel.close();
    const full = mode === "focus";
    document.querySelector("#app")!.classList.toggle("focus", full);
    const key = document.createElement("kbd");
    key.textContent = "F";
    document
      .querySelector("#basculer")!
      .replaceChildren(full ? "Quitter le plein écran " : "Plein écran ", key);
    ribbon.render();
    if (full) focus.refresh().catch(report);
    chart.fit();
  }

  // The list and « Mes gains » can be folded away at any width.
  const wide = window.matchMedia("(min-width: 1301px)");
  function showPanels(): void {
    const app = document.querySelector("#app")!;
    app.classList.toggle("sans-liste", state.sansListe);
    app.classList.toggle("sans-gains", state.sansGains);
  }
  function toggleList(): void {
    remember("sansListe", !state.sansListe);
    showPanels();
  }
  /** A column that is folded in a wide window; a panel over the chart in a narrow one. */
  function toggleGains(): void {
    if (wide.matches) {
      remember("sansGains", !state.sansGains);
      showPanels();
    } else {
      document.querySelector("#app")!.classList.toggle("gains-ouverts");
    }
  }
  showPanels();

  /** In a narrow window « Mes gains » slides over the chart; false when it is not out. */
  function closeGains(): boolean {
    const app = document.querySelector("#app")!;
    const wasOpen = app.classList.contains("gains-ouverts");
    app.classList.remove("gains-ouverts");
    return wasOpen;
  }

  /** Closes the panel of Claude; tells whether it was open. */
  function closePanel(): boolean {
    const wasOpen = assistant.isOpen();
    assistant.close();
    return wasOpen;
  }

  function toggleMode(): void {
    const mode: Mode = state.mode === "focus" ? "desk" : "focus";
    remember("mode", mode);
    showMode(mode);
  }

  document.addEventListener("click", (event) => {
    const action = (event.target as Element).closest<HTMLElement>("[data-action]")?.dataset.action;
    if (action === "focus") toggleMode();
    if (action === "chercher") palette.open();
    if (action === "assistant") assistant.toggle();
    if (action === "liste") toggleList();
    if (action === "gains") toggleGains();
    // A click on the chart or on the list puts the panel away again.
    else if (!(event.target as Element).closest("#perf")) closeGains();
    if (action === "fiche" && state.isin) views.openSheet(state.isin);
    if (action === "simuler") simulateCurrent();
  });
  // Before the other listeners, so that a menu closed by Escape does not also leave full screen.
  document.addEventListener(
    "keydown",
    (event) => {
      const key = event.key.toLowerCase();
      if (simulation.active()) {
        if (dialogs.isOpen()) {
          if (key === "escape") dialogs.closeTop();
        } else if (key === "d" && !(event.target as Element).closest("input, select, textarea") && !isMod(event)) {
          discret.toggle();
        } else simulation.key(event);
        return;
      }
      if (isMod(event) && key === "k") {
        event.preventDefault();
        if (onCash()) palette.open();
        return;
      }
      if (palette.isOpen()) {
        palette.key(event);
        return;
      }
      // From one broker to the next: Ctrl Tab, or Ctrl Page down where the window keeps Ctrl Tab.
      if (event.ctrlKey && ["tab", "pagedown", "pageup"].includes(key) && !dialogs.isOpen() && !courtiers.dialogOpen()) {
        event.preventDefault();
        courtiers.step(key === "pageup" || event.shiftKey ? -1 : 1);
        return;
      }
      // In every view, also from the box of the panel; not while the search is open.
      if (isMod(event) && key === "j") {
        event.preventDefault();
        assistant.toggle();
        return;
      }
      const target = event.target;
      const typing = target instanceof Element && target.closest("input, select, textarea");
      // The panel of an indicator carries the class of the menu.
      const menu = document.querySelector(".menu-indicateurs:not([hidden])");
      const plain = !typing && !event.ctrlKey && !event.altKey && !event.metaKey;
      // The dialogs and the panel of Claude come first.
      if (key === "escape" && (updates.closeTop() || courtiers.closeTop() || dialogs.closeTop() || bilan.closeTop() || fiscalite.closeTop() || alertes.close() || reglages.close() || dayPanel.close() || closePanel() || closeGains())) {
        event.preventDefault();
        return;
      }
      // The drawing tools of the chart: Escape, Delete, Ctrl+Z, Alt+T…
      if (state.view === "marches" && !menu && chart.drawingKey(event)) {
        event.preventDefault();
        return;
      }
      if (key === "escape" && !menu) {
        if (state.view === "fiche") views.back();
        else if (state.view === "marches" && state.mode === "focus") toggleMode();
      }
      // In every view, but not while typing; the search box is handled above.
      if (key === "d" && plain) {
        event.preventDefault();
        discret.toggle();
        return;
      }
      if (key === "f" && plain && state.view === "marches") {
        event.preventDefault();
        toggleMode();
      }
      if (key === "l" && plain && state.view === "marches" && state.mode === "desk") {
        event.preventDefault();
        toggleList();
      }
      if (key === "g" && plain && state.view === "marches" && state.mode === "desk") {
        event.preventDefault();
        toggleGains();
      }
      if (key === "i" && plain && state.view === "marches" && state.isin && onCash()) {
        event.preventDefault();
        views.openSheet(state.isin);
      }
      // Ctrl 1, 2… (Cmd on a Mac): the pages of the broker, in the order of its row.
      if (isMod(event) && !typing && /^[1-9]$/.test(key)) {
        event.preventDefault();
        views.showNth(Number(key));
      }
      if (key === "s" && plain && !menu && !dialogs.isOpen() && !document.querySelector('.dialogue-fond[data-ouvert="true"]')) {
        simulateCurrent();
      }
    },
    true,
  );

  async function showGains(): Promise<void> {
    const card = courtiers.current();
    if (onInsurance()) return insurance.refresh();
    if (onBank()) {
      await Promise.all([comptes.refresh(), depenses.refresh()]);
      return;
    }
    if (card && !isCash(card)) {
      const [view, periods] = await Promise.all([leverageView(card.id), leveragePeriods(card.id)]);
      if (courtiers.current()?.id !== card.id) return;
      const day = courtiers.dayOf(card.id);
      showLeverage(view, day);
      courtiers.showGain(card.id, day?.gain);
      const before = markets.selected();
      const key = markets.show(card.id, view, periods);
      if (key === null) chart.clear("Aucune position ouverte chez IG.");
      else if (key !== before || !markets.opened()) openMarket(key);
      else if (!document.hidden && state.view === "marches") chart.refresh().catch(report);
      return;
    }
    const scope = state.scope;
    const all = await portfolioSummary("ALL");
    // The tab of another kind of broker was opened meanwhile.
    if (!onCash()) return;
    courtiers.showGain(brokerNow(), all.today.gain);
    showTotals(all);
    dayPanel.show(all);
    void showDayCurve();
    const shown = scope === "ALL" ? all : await portfolioSummary(scope);
    if (scope === state.scope && onCash()) gains.show(shown);
  }

  /** The curve of the day moves slowly: asked once a minute at most, for each broker. */
  const dayCurves = new Map<string, { at: number; points: { t: number; gain: number }[] }>();
  async function showDayCurve(): Promise<void> {
    const id = brokerNow();
    const kept = dayCurves.get(id);
    // Back on a broker seen a moment ago: its curve is still good.
    const fresh = kept !== undefined && Date.now() - kept.at < DAY_CURVE_MS;
    if (fresh && kept.points.length) {
      drawDayCurve(kept.points);
      dayPanel.showCurve(kept.points);
    }
    // Nothing is asked without a source of the market: it is asked again when one answers.
    if (fresh || !pricesCome()) return;
    dayCurves.set(id, { at: Date.now(), points: [] });
    try {
      const points = await dayCurve();
      if (brokerNow() !== id) {
        dayCurves.delete(id);
        return;
      }
      dayCurves.set(id, { at: Date.now(), points });
      if (!onCash()) return;
      drawDayCurve(points);
      dayPanel.showCurve(points);
    } catch (error) {
      // Not connected yet, or no answer: asked again sooner.
      dayCurves.set(id, { at: Date.now() - DAY_CURVE_MS + DAY_CURVE_RETRY_MS, points: [] });
      report(error);
    }
  }

  /** The curves of the list move slowly too; asked again sooner while there is none. */
  let daySparksAt = 0;
  async function showDaySparks(): Promise<void> {
    if (!onInsurance() && !pricesCome()) return;
    if (Date.now() - daySparksAt < DAY_CURVE_MS) return;
    daySparksAt = Date.now();
    const sooner = DAY_CURVE_MS - DAY_CURVE_RETRY_MS;
    try {
      const from = courtiers.current()?.id;
      const days = await (onInsurance() ? holdings.sparks() : daySparks());
      // Another tab was opened meanwhile: its own curves are asked.
      if (from !== courtiers.current()?.id) return;
      watchlist.sparks(days);
      ribbon.sparks(days);
      // No price has arrived yet.
      if (!Object.keys(days).length) daySparksAt -= sooner;
    } catch (error) {
      // Not connected yet.
      daySparksAt -= sooner;
      report(error);
    }
  }

  async function showList(): Promise<void> {
    if (onInsurance()) return;
    const items = await watchlistGet();
    if (onInsurance()) return;
    if (state.isin) {
      watchlist.select(state.isin);
      ribbon.select(state.isin);
    }
    watchlist.show(items);
    ribbon.show(items);
    // First start: nothing was open yet. Another broker: what it was left on may be gone.
    const lost = arriving && !items.some((item) => item.isin === state.isin);
    arriving = false;
    if ((!state.isin || lost) && items.length) open(items[0].isin);
  }

  const gainsAfterPrices = throttled(showGains, PRICE_REFRESH_MS);
  const listAfterSync = throttled(showList, SYNC_REFRESH_MS);
  const gainsAfterSync = throttled(showGains, SYNC_REFRESH_MS);
  const chartAfterSync = throttled(() => chart.refresh(), SYNC_REFRESH_MS);
  const panelAfterPrices = throttled(() => focus.refresh(), PRICE_REFRESH_MS);
  const panelAfterSync = throttled(() => focus.refresh(), SYNC_REFRESH_MS);
  const bilanAfterPrices = throttled(() => bilan.refresh(false), PRICE_REFRESH_MS);
  const bilanAfterSync = throttled(() => bilan.refresh(), SYNC_REFRESH_MS);
  const fiscaliteAfterPrices = throttled(() => fiscalite.refresh(), PRICE_REFRESH_MS);
  const fiscaliteAfterSync = throttled(() => fiscalite.refresh(), SYNC_REFRESH_MS);
  const ficheAfterSync = throttled(async () => {
    if (state.ficheIsin) fiche.updated(state.ficheIsin);
  }, SYNC_REFRESH_MS);

  const actualitesAfterNews = throttled(() => actualites.load(), SYNC_REFRESH_MS);

  // What a broker without prices holds follows the delayed ones: a price in real time of the same
  // title would not be the one its figures are made of.
  const delayed = new Set<string>();
  await onPrices((received) => {
    for (const { isin, market } of received) if (market) delayed.add(isin);
    const updates = received.filter(({ isin, market }) =>
      delayedPrices() ? market || !delayed.has(isin) : !market,
    );
    if (!updates.length) return;
    actualites.prices(updates);
    watchlist.prices(updates);
    chart.prices(updates);
    ribbon.prices(updates);
    palette.prices(updates);
    fiche.prices(updates);
    // Live prices are those of a cash broker: the figures of the others are read again with their
    // connection, not at each of them.
    if (!away()) gainsAfterPrices();
    if (state.view === "bilan") bilanAfterPrices();
    if (state.view === "fiscalite") fiscaliteAfterPrices();
    if (state.mode === "focus" && updates.some((update) => update.isin === state.isin)) {
      panelAfterPrices();
    }
  });
  await onSyncDone(() => {
    listAfterSync();
    gainsAfterSync();
    chartAfterSync();
    panelAfterSync();
    if (state.view === "bilan") bilanAfterSync();
    if (state.view === "fiscalite") fiscaliteAfterSync();
    if (state.view === "fiche") ficheAfterSync();
    if (state.view === "actualites") actualitesAfterNews();
  });
  // The accounts to leverage are read and priced by their own connection, once a minute, and
  // tell it only by the state of the connections: the figures of the bar follow it.
  onConnectionsView(() => {
    gainsAfterSync();
    if (state.view === "marge") marge.refresh().catch(report);
    if (state.view === "historique") historique.refresh().catch(report);
  });
  await onNewsUpdated(({ key }) => {
    if (state.view === "actualites") actualitesAfterNews();
    fiche.updated(key);
    dayPanel.updated(key);
  });
  await onSheetUpdated(({ isin }) => fiche.updated(isin));
  await onAssistantStep(({ label }) => assistant.step(label));
  await onAiRunning((event) => {
    fiche.aiRunning(event);
    bilan.aiRunning(event);
  });
  await onAlertTriggered(() => {
    panelAfterSync();
    alertes.refresh().catch(report);
  });
  alertes.refresh().catch(report);
  await onCandlesUpdated(({ isin, unit }) => chart.candlesUpdated(isin, unit));
  const agendaAfterEvents = throttled(async () => void bilan.agendaUpdated(), SYNC_REFRESH_MS);
  await onEventsUpdated(({ isin }) => {
    chart.eventsUpdated(isin);
    dayPanel.updated(isin);
    if (state.view === "bilan") agendaAfterEvents();
  });
  await onOpenDay(({ isin }) => {
    // The day panel hangs from the top bar, which full screen does not have.
    if (state.view === "marches" && state.mode === "focus") toggleMode();
    // A title that is not held has no line there: it is opened instead.
    if (!dayPanel.reveal(isin)) showInstrument(isin);
  });

  createEtatVide(() => courtiers.openAdd());
  // Vigie opens on the broker chosen: its pages as they were (cash), or its own space.
  // Everything shows at once from the cache.
  pagesReady = true;
  courtiers.render();
  if (state.isin) open(state.isin);
  await Promise.all([showList(), showGains()]);
  // On a clock: with the market closed, no price change would ask for the curves.
  void showDaySparks();
  setInterval(() => void showDaySparks(), DAY_CURVE_RETRY_MS);
  // Past midnight no price comes to say that the list is that of the day before: read again.
  const todayInParis = () => parisDay(Math.floor(Date.now() / 1000));
  let listDay = todayInParis();
  setInterval(() => {
    if (todayInParis() === listDay) return;
    listDay = todayInParis();
    showList().catch(report);
    chart.refresh().catch(report);
  }, DAY_CURVE_MS);
  // The curves wait for a source of the market: they are asked as soon as one answers.
  onMarketChange((live) => {
    if (!live) return;
    dayCurves.clear();
    daySparksAt = 0;
    void showDayCurve();
    void showDaySparks();
  });
}

// Before anything is drawn, so that the first paint has the right colours.
initTheme().catch(report);
start().catch(report);
