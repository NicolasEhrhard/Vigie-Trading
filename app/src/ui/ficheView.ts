import {
  instrumentGet,
  instrumentSheet,
  newsList,
  openLink,
  technicalSheet,
  watchlistAdd,
  watchlistRemove,
  type AiRunningEvent,
  type Analysis,
  type Figure,
  type HistoryLine,
  type Instrument,
  type NewsItem,
  type PriceUpdate,
  type Sheet,
  type Technical,
  type Timeframe,
} from "../api";
import {
  css,
  dateFr,
  eur,
  ilYa,
  montant,
  montantSigne,
  nomCompte,
  nombre,
  parisDay,
  pct,
  pctPerso,
  qte,
  sens,
  sensPerso,
  signe,
  NO_PRICE,
} from "../format";
import { delayedPrices, listCanChange, marketLive, priceSource, NEEDS_CONNECTION, onMarketChange } from "../marche";
import { FICHE_RANGES, remember, state, type FicheChart, type FicheRange } from "../state";
import { createAttentes } from "./attentesView";
import { AI_SHEET_WARNING, createInstrumentBanner, sourceList } from "./claudeCard";
import { createOutlook } from "./outlookView";
import type { createClaudeDialogs } from "./claudeDialogs";
import {
  coursesChart,
  fiboChart,
  figureChart,
  levelsChart,
  mainChart,
  miniChart,
  momentumCharts,
  seasonCharts,
  toDays,
  type DayBar,
  type Drawing,
  type Level,
  type MainChart,
} from "./ficheCharts";

/** The sheet of an instrument that was never read, while nothing can read it. */
const SHEET_NOT_READ = "Fiche pas encore lue : elle le sera à la prochaine connexion.";
const noChartText = () =>
  `Aucun cours de bourse trouvé pour ce titre.${delayedPrices() ? "" : ` Les gains restent calculés avec les ${priceSource()}.`}`;
const WAITING_CONTEXT =
  "Le contexte est écrit par Claude, à partir de recherches sur le web, quand l'analyse est lancée.";
const WAITING_FIGURE =
  "La figure (lignes et points de contact) est tracée par Claude quand l'analyse est lancée.";
const WAITING_FIBO = "Claude choisit le mouvement en cours ; l'application calcule les retracements.";
const WAITING_SCENARIOS = "Écrits par Claude avec l'analyse.";
const LEVELS_WITHOUT_ANALYSIS =
  "Sans analyse : seulement le cours, la MM200 et ton prix de revient.";
const NO_FIGURE = "Pas de figure nette en ce moment.";
const NO_FIBO = "Pas de mouvement de Fibonacci exploitable en ce moment.";
const LEVEL_COLOURS = {
  objectif: "--hausse",
  plafond: "--laiton",
  plancher: "--mm1",
  invalidation: "--baisse",
} as const;
const EFFECT_COLOURS = { porteur: "--hausse", neutre: "--laiton", frein: "--baisse" } as const;
const LEVEL_BARS = 90;
const COURSE_BARS = 260;
const KINDS: Record<Instrument["kind"], string> = {
  STOCK: "Action",
  ETF: "ETF",
  CRYPTO: "Crypto",
  OTHER: "Autre",
};
const DAY = 86_400;

const find = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;

function node<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text = "",
): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

function dot(colour: string): HTMLElement {
  const mark = node("span", "puce");
  mark.style.background = colour;
  return mark;
}

/** A label followed by a value, side by side in a two column grid. */
function figures(host: HTMLElement, lines: Figure[]): void {
  host.replaceChildren(
    ...lines.flatMap((line) => [node("span", "discret", line.label), node("span", "", line.value)]),
  );
}

/** « Il y a 5 min », « Il y a 3 h », « Hier », or the date. */
/** The window of the seasonality, written like the core does. */
function seasonTitle(): string {
  const today = new Date();
  const end = new Date(today.getTime() + 30 * DAY * 1000);
  const text = (date: Date) =>
    `${String(date.getDate()).padStart(2, "0")}/${String(date.getMonth() + 1).padStart(2, "0")}`;
  return `Du ${text(today)} au ${text(end)}, historiquement`;
}

/** The sheet of an instrument (§ 7.3). */
type Dialogs = ReturnType<typeof createClaudeDialogs>;

export function createFicheView(deps: {
  onOpenChart: (isin: string) => void;
  onBack: () => void;
  dialogs: Dialogs;
}) {
  const root = find("#vueFiche");
  const scroller = find(".page-vue");
  const sections = [...root.querySelectorAll<HTMLElement>(".fiche-centre > section")];
  const outlook = createOutlook(find("#projection"), find('#ficheMenu a[data-s="projection"]'));
  const attentes = createAttentes(find("#attentes"), find('#ficheMenu a[data-s="attentes"]'));

  let isin: string | null = null;
  let instrument: Instrument | null = null;
  let sheet: Sheet | null = null;
  let technical: Technical | null = null;
  let bars: DayBar[] = [];
  let news: NewsItem[] = [];
  let livePrice: number | undefined;
  let liveChange: number | undefined;
  // Only the answers to the latest request are shown.
  let ticket = 0;
  const seen = new Set<string>();
  const drawings = new Map<string, Drawing>();
  let main: MainChart | null = null;

  const report = (error: unknown) => console.error(error);

  // ---- Choices of the main chart ----

  function renderControls(): void {
    const choice = state.ficheChart;
    const mark = (group: HTMLElement, attribute: string, current: string) => {
      group.querySelectorAll("button").forEach((button) => {
        button.setAttribute("aria-pressed", String(button.getAttribute(attribute) === current));
      });
    };
    mark(find("#ficheType"), "data-t", choice.type);
    mark(find("#ficheDuree"), "data-d", choice.range);
    for (const button of find("#ficheMoyennes").querySelectorAll("button")) {
      const key = button.dataset.m as "sma50" | "sma200";
      button.setAttribute("aria-pressed", String(choice[key]));
    }
  }

  function choose(change: Partial<FicheChart>): void {
    const next: FicheChart = { ...state.ficheChart, ...change };
    remember("ficheChart", next);
    renderControls();
    main?.apply(next);
  }

  find("#ficheType").addEventListener("click", (event) => {
    const type = (event.target as Element).closest("button")?.dataset.t;
    if (type === "aire" || type === "bougies") choose({ type });
  });
  find("#ficheDuree").addEventListener("click", (event) => {
    const button = (event.target as Element).closest("button");
    const range = FICHE_RANGES.find((value) => value === button?.dataset.d);
    if (range) choose({ range: range as FicheRange });
  });
  find("#ficheMoyennes").addEventListener("click", (event) => {
    const key = (event.target as Element).closest("button")?.dataset.m;
    if (key === "sma50") choose({ sma50: !state.ficheChart.sma50 });
    if (key === "sma200") choose({ sma200: !state.ficheChart.sma200 });
  });

  // ---- Header and banner ----

  function price(): number | undefined {
    return livePrice ?? bars[bars.length - 1]?.close;
  }

  /** The price to set against the averages: the live one only when the chart is in euros too. */
  function chartPrice(): number | undefined {
    const closed = bars[bars.length - 1]?.close;
    return technical?.currency === "EUR" || closed === undefined ? price() : closed;
  }

  function renderHeader(): void {
    const tag = (type: string) => sheet?.tags.find((entry) => entry.type === type)?.name;
    const kind = instrument ? KINDS[instrument.kind] : undefined;
    const description = [
      technical?.sourceLabel,
      kind,
      instrument?.kind === "STOCK" ? tag("sector") : undefined,
      instrument?.kind === "STOCK" ? tag("country") : undefined,
    ].filter(Boolean);
    find("#ficheDesc").textContent = description.join(" · ");
    find("#ficheLPerf").textContent = `Ce qu'a fait ${instrument?.name ?? "ce titre"} sur chaque période, de clôture à clôture.`;

    const title = find("#ficheNom");
    title.replaceChildren(instrument?.name ?? "");
    if (instrument) {
      title.append(" ", node("span", "", `(${instrument.kind === "CRYPTO" ? "Crypto-monnaie" : instrument.isin})`));
    }
    const badges: HTMLElement[] = [];
    if (instrument?.peaEligible) badges.push(node("span", "badge pea", "Éligible PEA"));
    if (instrument?.heldIn) badges.push(node("span", "badge", `Dans mon ${nomCompte(instrument.heldIn)}`));
    find("#ficheBadges").replaceChildren(...badges);

    const current = price();
    find("#fichePrix").textContent = current === undefined ? "" : nombre(current);
    const change = find("#ficheVar");
    const previous = bars[bars.length - 2]?.close;
    let amount: number | undefined;
    let percent: number | undefined;
    if (current !== undefined && liveChange !== undefined) {
      percent = liveChange;
      amount = current - current / (1 + liveChange / 100);
    } else if (current !== undefined && previous) {
      amount = current - previous;
      percent = (current / previous - 1) * 100;
    }
    change.className = `var num ${amount === undefined ? "" : sens(amount)}`;
    change.textContent =
      amount === undefined ? "" : `${signe(amount)}${nombre(Math.abs(amount))} (${pct(percent)})`;

    const technicalLine = find("#ficheTech");
    const parts: (string | Node)[] = [];
    if (technical?.mm200Pct !== undefined) {
      parts.push("MM200 ", node("span", sens(technical.mm200Pct), pct(technical.mm200Pct)));
    }
    if (technical?.atr !== undefined) {
      if (parts.length) parts.push(" · ");
      parts.push(`ATR ${nombre(technical.atr)}`);
    }
    technicalLine.replaceChildren(...parts);

    find("#ficheSousPrix").textContent = technical?.lastDay
      ? `Clôture du ${dateFr(technical.lastDay)} · graphique : cours ${technical.sourceLabel ?? ""} · gains : ${priceSource()}`
      : instrument && !instrument.sheetRead && !marketLive()
        ? SHEET_NOT_READ
        : "";
    const follow = find<HTMLButtonElement>("#ficheSuivre");
    follow.hidden = !instrument;
    follow.textContent = instrument?.watched ? "★ Ne plus suivre" : "☆ Suivre";
    // The list belongs to the source of the market: without it, nothing can be changed.
    follow.disabled = !listCanChange();
    follow.title = listCanChange() ? "" : NEEDS_CONNECTION;
  }

  find("#ficheSuivre").addEventListener("click", async (event) => {
    const button = event.currentTarget as HTMLButtonElement;
    if (!instrument) return;
    button.disabled = true;
    try {
      await (instrument.watched ? watchlistRemove : watchlistAdd)(instrument.isin);
      instrument.watched = !instrument.watched;
      renderHeader();
    } catch (error) {
      // Recorded by the core, and shown by the status indicator.
      report(error);
    } finally {
      button.disabled = !listCanChange();
    }
  });
  onMarketChange(() => renderHeader());
  find("#ficheOuvrir").addEventListener("click", () => {
    if (isin) deps.onOpenChart(isin);
  });
  find("#ficheRetour").addEventListener("click", (event) => {
    event.preventDefault();
    deps.onBack();
  });

  // ---- Content written by Claude ----

  const banner = createInstrumentBanner({
    host: find("#ficheVerdict"),
    dialogs: deps.dialogs,
    name: () => instrument?.name ?? "ce titre",
    onChange: () => renderClaude(),
  });

  /** The analysis shown, when there is one. */
  const analysis = (): Analysis | undefined => banner.current()?.analysis;

  function reading(selector: string, text: string | undefined): void {
    const element = find(selector);
    element.textContent = text ?? "";
    element.hidden = !text;
  }

  function renderContextLine(): void {
    find("#ficheLContexte").textContent = `Ce qui pousse ou freine ${instrument?.name ?? "ce titre"} en dehors du graphique.`;
  }

  function renderContext(found: Analysis | undefined): void {
    const host = find("#ficheContexte");
    if (!found) {
      host.replaceChildren(node("div", "attente-ia", WAITING_CONTEXT));
      return;
    }
    const themes = node("div", "carte themes");
    for (const theme of found.contexte) {
      const name = node("b", "", theme.theme);
      name.style.setProperty("--ton", css(EFFECT_COLOURS[theme.effet] ?? "--laiton"));
      const title = node("div");
      title.append(name, node("small", "", theme.effet));
      const line = node("div");
      line.append(title, node("p", "", theme.texte));
      themes.append(line);
    }
    const side = node("div", "carte");
    side.append(node("div", "sur", "À surveiller"));
    const agenda = node("div", "agenda-ia");
    for (const item of found.agenda) {
      const line = node("div");
      line.append(node("b", "", item.quand), node("p", "", item.quoi));
      agenda.append(line);
    }
    side.append(agenda);
    if (found.sources.length) {
      const title = node("div", "sur", "Sources");
      title.style.marginTop = "6px";
      const list = sourceList(
        found.sources.map((source) => ({ title: source.titre, url: source.url })),
        report,
      );
      list.style.paddingLeft = "18px";
      list.style.fontSize = "12px";
      side.append(title, list);
    }
    const grid = node("div", "contexte");
    grid.append(themes, side);
    host.replaceChildren(grid);
  }

  function renderFigure(found: Analysis | undefined): void {
    const host = find("#ficheFigure");
    const title = find("#ficheTFigure");
    title.textContent = found?.figure.nom ? `La figure : ${found.figure.nom}` : "La figure";
    if (!found) {
      host.replaceChildren(node("div", "attente-ia", WAITING_FIGURE));
    } else if (!found.figure.nom) {
      host.replaceChildren(node("div", "attente-ia", NO_FIGURE));
    } else {
      const chart = node("div", "graphe");
      chart.id = "ficheGFigure";
      host.replaceChildren(chart);
    }
  }

  function renderFibo(found: Analysis | undefined): void {
    const host = find("#ficheFibo");
    const move = found?.fibo;
    find("#ficheTFibo").textContent = move
      ? `Fibonacci, mouvement ${nombre(move.prix1)} → ${nombre(move.prix2)}`
      : "Fibonacci";
    if (!found) {
      host.replaceChildren(node("div", "attente-ia", WAITING_FIBO));
    } else if (!move) {
      host.replaceChildren(node("div", "attente-ia", NO_FIBO));
    } else {
      const legend = node("div", "legende-g");
      const retracements = node("span");
      retracements.append(dot(css("--laiton")), "Retracements (38,2 %, 50 % et 61,8 % en gras)");
      const zone = node("span");
      const mark = dot(css("--laiton"));
      mark.style.opacity = "0.4";
      mark.style.height = "8px";
      zone.append(mark, "Zone 50 à 61,8 %");
      legend.append(retracements, zone);
      const chart = node("div", "graphe");
      chart.id = "ficheGFibo";
      host.replaceChildren(legend, chart);
    }
  }

  function renderLevelsLegend(found: Analysis | undefined): void {
    const legend = find("#ficheLegNiveaux");
    if (!found) {
      legend.replaceChildren(node("span", "tres-discret", LEVELS_WITHOUT_ANALYSIS));
      return;
    }
    legend.replaceChildren(
      ...(
        [
          ["--hausse", "Objectif"],
          ["--laiton", "Plafond"],
          ["--mm1", "Plancher"],
          ["--baisse", "Invalidation"],
        ] as const
      ).map(([colour, label]) => {
        const item = node("span");
        item.append(dot(css(colour)), label);
        return item;
      }),
    );
  }

  function renderScenarios(): void {
    const found = analysis();
    const body = found
      ? node("div", "scen")
      : (() => {
          const empty = node("p", "vide", WAITING_SCENARIOS);
          empty.style.padding = "4px 0 0";
          return empty;
        })();
    if (found) {
      for (const scenario of found.scenarios) {
        const line = node("div");
        line.append(node("b", "num", scenario.condition), node("p", "", scenario.lecture));
        body.append(line);
      }
    }
    find("#ficheScenarios").replaceChildren(
      node("h2", "", "Les scénarios"),
      node("div", "sous", "En clôture journalière. Ce sont des lectures du graphique, pas des conseils."),
      body,
    );
  }

  /** Everything that Claude writes, from the analysis shown (or the waiting texts). */
  function renderClaude(): void {
    const found = analysis();
    renderContextLine();
    renderContext(found);
    const lectures = found?.lectures;
    reading("#ficheLNiveaux", lectures?.niveaux);
    reading("#ficheLCours", lectures?.cours);
    reading("#ficheLFigure", lectures?.figure);
    reading("#ficheLFibo", lectures?.fibo);
    reading("#ficheLMacd", lectures?.macd);
    reading("#ficheLRsi", lectures?.rsi);
    reading("#ficheLSto", lectures?.stochastique);
    reading("#ficheLUt", lectures?.unites);
    reading("#ficheLSaison", lectures?.saisonnalite);
    // The charts of the two sections are replaced with their host.
    for (const section of ["figure", "fibo"]) {
      drawings.get(section)?.remove();
      drawings.delete(section);
    }
    renderFigure(found);
    renderFibo(found);
    renderLevelsLegend(found);
    renderScenarios();
    renderScale();
    const warning = find("#ficheAvertissement");
    warning.hidden = !found;
    warning.textContent = found ? AI_SHEET_WARNING : "";
    for (const section of ["niveaux", "figure", "fibo"]) if (seen.has(section)) build(section);
  }

  // ---- Right column ----

  function renderPosition(): void {
    const host = find("#fichePosition");
    host.replaceChildren(node("h2", "", "Ma position"));
    const position = sheet?.position;
    if (!sheet) return;
    if (!position) {
      const empty = node("p", "vide", "Tu ne détiens pas ce titre.");
      empty.style.padding = "6px 0 0";
      host.append(empty);
      return;
    }
    // The shares are worth the live price when there is one.
    const current = position.unpriced ? undefined : price();
    const value = current === undefined ? position.value : position.qty * current;
    const latent = value - position.qty * position.pru;
    const latentPct = position.pru > 0 ? (value / (position.qty * position.pru) - 1) * 100 : undefined;
    const gain = position.unpriced
      ? node("div", "discret", NO_PRICE)
      : node("div", `num ${sensPerso(latent)}`, `${montantSigne(latent)} (${pctPerso(latentPct)}) de gain latent`);
    gain.style.margin = "2px 0 8px";
    const lines: Figure[] = [
      { label: "Quantité", value: qte(position.qty) },
      { label: "Prix de revient", value: nombre(position.pru) },
      { label: "Poids du portefeuille", value: `${nombre(position.weightPct)} %` },
      { label: "Dividendes reçus", value: position.account === "CRYPTO" ? "—" : montant(position.dividends) },
    ];
    if (position.firstBuy) lines.push({ label: "Premier achat", value: dateFr(position.firstBuy) });
    const table = node("div", "chiffres num");
    figures(table, lines);
    host.append(
      node("div", "sous", `Dans mon ${nomCompte(position.account)}`),
      node("div", "gros num", position.unpriced ? "—" : montant(value)),
      gain,
      table,
    );
  }

  function renderScale(): void {
    const host = find("#ficheEchelle");
    const entries: { price: number; label: string; colour: string; here?: boolean }[] = [];
    const current = chartPrice();
    if (current !== undefined) {
      entries.push({ price: current, label: "Cours", colour: css("--texte"), here: true });
    }
    const last = (line: (number | null)[] | undefined) =>
      line && line.length ? (line[line.length - 1] ?? undefined) : undefined;
    const fifty = last(technical?.sma50);
    const twoHundred = last(technical?.sma200);
    if (fifty !== undefined) entries.push({ price: fifty, label: "MM50", colour: css("--laiton") });
    if (twoHundred !== undefined) entries.push({ price: twoHundred, label: "MM200", colour: css("--mm2") });
    const owned = cost();
    if (owned !== undefined) {
      entries.push({ price: owned, label: "Mon prix de revient", colour: css("--laiton") });
    }
    for (const level of analysis()?.niveaux ?? []) {
      entries.push({
        price: level.prix,
        label: level.libelle.charAt(0).toUpperCase() + level.libelle.slice(1),
        colour: css(LEVEL_COLOURS[level.type] ?? "--texte-2"),
      });
    }
    entries.sort((a, b) => b.price - a.price);
    const rows = node("div", "echelle");
    for (const entry of entries) {
      const row = node("div", entry.here ? "ici" : "");
      const mark = node("i");
      mark.style.setProperty("--ton", entry.colour);
      row.append(mark, node("span", "", entry.label), node("span", "num", nombre(entry.price)));
      rows.append(row);
    }
    host.replaceChildren(
      node("h2", "", "Niveaux clés"),
      node("div", "sous", "Du plus haut au plus bas."),
      rows,
    );
  }

  // ---- Charts, built when their section first comes into view ----

  /** Cost of the shares, only when the chart is in the same currency. */
  function cost(): number | undefined {
    return sheet?.position && technical?.currency === "EUR" ? sheet.position.pru : undefined;
  }

  function noChart(host: HTMLElement): boolean {
    if (bars.length) return false;
    host.replaceChildren(node("p", "vide", noChartText()));
    return true;
  }

  function legendEntry(colour: string, label: string, value: string): HTMLElement {
    const item = node("span");
    item.append(dot(colour), `${label} `, node("b", "num", value));
    return item;
  }

  const builders: Record<string, () => Drawing | null> = {
    resume() {
      const host = find("#ficheGPrincipal");
      main = null;
      if (noChart(host) || !technical) return null;
      main = mainChart(host, bars, technical.sma50, technical.sma200, state.ficheChart, cost());
      return main;
    },
    niveaux() {
      const host = find("#ficheGNiveaux");
      if (noChart(host) || !technical) return null;
      const levels: Level[] = [];
      const current = chartPrice();
      if (current !== undefined) {
        levels.push({ price: current, title: "cours", colour: css("--texte-2"), strong: true });
      }
      const average = technical.sma200[technical.sma200.length - 1];
      if (average !== null && average !== undefined) {
        levels.push({ price: average, title: "MM200", colour: css("--mm2") });
      }
      const owned = cost();
      if (owned !== undefined) {
        levels.push({ price: owned, title: "mon prix de revient", colour: css("--laiton") });
      }
      for (const level of analysis()?.niveaux ?? []) {
        levels.push({
          price: level.prix,
          title: level.libelle,
          colour: css(LEVEL_COLOURS[level.type] ?? "--texte-2"),
        });
      }
      return levelsChart(host, bars.slice(-LEVEL_BARS), levels);
    },
    cours() {
      const host = find("#ficheGCours");
      const legend = find("#ficheLegCours");
      if (noChart(host) || !technical) {
        legend.replaceChildren();
        return null;
      }
      const last = (line: (number | null)[]) => line[line.length - 1];
      const fifty = last(technical.sma50);
      const twoHundred = last(technical.sma200);
      legend.replaceChildren(
        ...(fifty !== null && fifty !== undefined ? [legendEntry(css("--laiton"), "MM50", nombre(fifty))] : []),
        ...(twoHundred !== null && twoHundred !== undefined
          ? [legendEntry(css("--mm2"), "MM200", nombre(twoHundred))]
          : []),
      );
      const from = Math.max(0, bars.length - COURSE_BARS);
      return coursesChart(
        host,
        bars.slice(from),
        technical.sma50.slice(from),
        technical.sma200.slice(from),
      );
    },
    figure() {
      const found = analysis();
      const host = root.querySelector<HTMLElement>("#ficheGFigure");
      if (!found?.figure.nom || !host || !bars.length) return null;
      return figureChart(host, bars, found.figure.lignes, found.figure.points, chartPrice());
    },
    fibo() {
      const move = analysis()?.fibo;
      const host = root.querySelector<HTMLElement>("#ficheGFibo");
      if (!move || !host || !bars.length) return null;
      return fiboChart(host, bars, move);
    },
    performances() {
      const host = find("#fichePerfs");
      const minis: Drawing[] = [];
      const cards = technical?.performances ?? [];
      if (!cards.length) {
        host.replaceChildren(node("p", "vide", noChartText()));
        find("#fichePiedPerf").textContent = "";
        return null;
      }
      const starts: string[] = [];
      host.replaceChildren(
        ...cards.map((card) => {
          const element = node("div", "fiche-perf");
          const tone = card.pct === undefined ? null : card.pct >= 0 ? css("--hausse") : css("--baisse");
          element.style.setProperty("--bord", tone ? `${tone}66` : css("--trait"));
          element.style.setProperty("--fondc", tone ? `${tone}14` : css("--panneau"));
          const since =
            card.pct === undefined
              ? "historique insuffisant"
              : card.perYearPct !== undefined
                ? `soit ${pct(card.perYearPct)} par an`
                : `depuis ${nombre(card.startClose ?? 0)}`;
          const mini = node("div", "mini");
          element.append(
            node("div", "lib", card.label),
            node("div", "v num", pct(card.pct)),
            node("div", "dep num", since),
            mini,
          );
          if (card.startDay) starts.push(`${card.label.toLowerCase()} ${dateFr(card.startDay)}`);
          if (card.closes.length > 1) queueMicrotask(() => minis.push(miniChart(mini, card)));
          return element;
        }),
      );
      find("#fichePiedPerf").textContent = `Clôture de départ (dernière séance à la date ou avant) : ${starts.join(" · ")}. Cours ${technical?.sourceLabel ?? ""}, sans les dividendes.`;
      return {
        remove() {
          for (const mini of minis) mini.remove();
        },
      };
    },
    momentum() {
      const hosts = {
        macd: find("#ficheGMacd"),
        rsi: find("#ficheGRsi"),
        stochastic: find("#ficheGSto"),
      };
      if (!technical || !technical.macd || !technical.stoch || !bars.length) {
        for (const host of Object.values(hosts)) noChart(host);
        return null;
      }
      const last = (line: (number | null)[]) => line[line.length - 1];
      const value = (label: string, colour: string, line: (number | null)[], decimals: 0 | 2) => {
        const number = last(line);
        const fragment = document.createDocumentFragment();
        fragment.append(dot(colour), `${label} `);
        fragment.append(node("b", "num", number === null || number === undefined ? "—" : nombre(number, decimals)), " ");
        return fragment;
      };
      find("#ficheVMacd").replaceChildren(
        value("MACD", css("--mm1"), technical.macd.macd, 2),
        value("Signal", css("--laiton"), technical.macd.signal, 2),
      );
      find("#ficheVRsi").replaceChildren(
        value("RSI", css("--mm1"), technical.rsi, 0),
        "· zones au-dessus de 70 et sous 30",
      );
      find("#ficheVSto").replaceChildren(
        value("%K", css("--mm1"), technical.stoch.k, 0),
        value("%D", css("--laiton"), technical.stoch.d, 0),
        "· zones au-dessus de 80 et sous 20",
      );
      return momentumCharts(hosts, {
        bars,
        macd: technical.macd,
        rsi: technical.rsi,
        stoch: technical.stoch,
      });
    },
    saison() {
      const season = technical?.season;
      const title = find("#ficheTSaison");
      find("#ficheSaisonVide").hidden = season !== undefined;
      find("#ficheSaisonCorps").hidden = season === undefined;
      if (!season) {
        title.textContent = technical ? seasonTitle() : "Saisonnalité";
        return null;
      }
      title.textContent = season.title;
      const [start, end] = season.title.match(/\d\d\/\d\d/g) ?? ["", ""];
      const cells: [string, string, string][] = [
        [pct(season.meanPct), `Moyenne du ${start} au ${end}`, sens(season.meanPct)],
        [`${season.up} sur ${season.total}`, "Années en hausse", ""],
        [pct(season.troughPct), "Creux moyen en route", sens(season.troughPct)],
        [
          pct(season.last10Pct),
          `${season.last10Total} dernières années (${season.last10Up} sur ${season.last10Total})`,
          sens(season.last10Pct),
        ],
      ];
      find("#ficheStats").replaceChildren(
        ...cells.map(([value, label, tone]) => {
          const cell = node("div");
          cell.append(node("div", `v num ${tone}`, value), node("div", "lib", label));
          return cell;
        }),
      );
      return seasonCharts(
        { path: find("#ficheGChemin"), months: find("#ficheGMois"), years: find("#ficheGAnnees") },
        season,
        parisDay(Math.floor(Date.now() / 1000)),
      );
    },
  };

  function build(section: string): void {
    drawings.get(section)?.remove();
    drawings.delete(section);
    for (const host of root.querySelectorAll<HTMLElement>(`#${section} .vide`)) {
      if (host.parentElement?.classList.contains("graphe") || host.parentElement?.classList.contains("g")) {
        host.remove();
      }
    }
    const drawing = builders[section]?.();
    if (drawing) drawings.set(section, drawing);
  }

  function rebuildSeen(): void {
    for (const section of seen) build(section);
  }

  const lazy = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      const section = entry.target.id;
      if (!entry.isIntersecting || seen.has(section) || !(section in builders)) continue;
      seen.add(section);
      if (isin && (bars.length || technical)) build(section);
    }
  });

  // The menu follows the section on screen.
  const links = [...root.querySelectorAll<HTMLAnchorElement>("#ficheMenu a[data-s]")];
  const follow = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        for (const link of links) {
          link.setAttribute("aria-current", String(link.dataset.s === entry.target.id));
        }
      }
    },
    { rootMargin: "-20% 0px -70% 0px" },
  );
  for (const link of links) {
    link.addEventListener("click", (event) => {
      event.preventDefault();
      root.querySelector(`#${link.dataset.s}`)?.scrollIntoView({ behavior: "smooth", block: "start" });
    });
  }
  function observe(): void {
    lazy.disconnect();
    follow.disconnect();
    for (const section of sections) {
      lazy.observe(section);
      follow.observe(section);
    }
  }

  // ---- Tables and lists ----

  function renderTimeframes(): void {
    const body = find("#ficheTUt");
    const rows = technical?.timeframes ?? [];
    const above = (value: boolean | undefined, word: [string, string]) => {
      const cell = node("td", value === undefined ? "" : value ? "haussier" : "baissier");
      cell.textContent = value === undefined ? "—" : value ? word[0] : word[1];
      return cell;
    };
    body.replaceChildren(
      ...rows.map((row: Timeframe) => {
        const line = node("tr");
        line.append(node("td", "", row.unit));
        for (const value of [row.vsEma20, row.vsSma50, row.vsSma200]) {
          line.append(above(value, ["au-dessus", "en dessous"]));
        }
        line.append(above(row.macdRising, ["▲ monte", "▼ baisse"]));
        line.append(
          node("td", "num", row.rsi === undefined ? "—" : String(row.rsi)),
          node("td", "num", row.stochK === undefined ? "—" : String(row.stochK)),
        );
        const reading = node("td");
        const badge = node("span", "pastille", row.reading);
        badge.style.setProperty(
          "--ton",
          row.tone === "pos" ? css("--hausse") : row.tone === "neg" ? css("--baisse") : css("--laiton"),
        );
        reading.append(badge);
        line.append(reading);
        return line;
      }),
    );
  }

  function renderCompany(): void {
    const description = sheet?.description;
    const text = find("#ficheSocieteDesc");
    text.hidden = !description;
    text.textContent = description ?? "";

    const lines: Figure[] = [...(sheet?.fund ?? sheet?.keyFigures ?? [])];
    if (sheet?.high52 !== undefined) lines.push({ label: "Plus haut 52 semaines", value: nombre(sheet.high52) });
    if (sheet?.low52 !== undefined) lines.push({ label: "Plus bas 52 semaines", value: nombre(sheet.low52) });
    figures(find("#ficheChiffres"), lines);

    const host = find("#ficheAnalystes");
    host.replaceChildren(node("h3", "sur", "Avis des analystes"));
    const analysts = sheet?.analysts;
    if (!analysts) {
      host.append(node("p", "vide", "Pas d'avis d'analystes pour ce titre."));
    } else {
      const bar = node("div", "avis");
      for (const [count, colour] of [
        [analysts.buy, css("--hausse")],
        [analysts.hold, css("--texte-3")],
        [analysts.sell, css("--baisse")],
      ] as const) {
        const part = node("i");
        part.style.flex = String(count);
        part.style.background = colour;
        bar.append(part);
      }
      const legend = node("div", "avis-leg");
      legend.append(
        node("span", "", `Achat ${analysts.buy}`),
        node("span", "", `Conserver ${analysts.hold}`),
        node("span", "", `Vente ${analysts.sell}`),
      );
      host.append(bar, legend);
      if (analysts.targetAvg !== undefined) {
        let target = `Objectif moyen ${eur(analysts.targetAvg)}`;
        if (analysts.targetLow !== undefined && analysts.targetHigh !== undefined) {
          target += `, entre ${eur(analysts.targetLow)} et ${eur(analysts.targetHigh)}`;
        }
        const note = node("p", "aide", `${target}.`);
        note.style.marginTop = "10px";
        host.append(note);
      }
    }

    const agenda = find("#ficheAgendaTr");
    const events = sheet?.events ?? [];
    agenda.replaceChildren(
      ...(events.length
        ? events.map((event) => {
            const line = node("li");
            line.append(node("span", "num discret", dateFr(event.day)), node("span", "", event.label));
            return line;
          })
        : [(() => {
            const line = node("li");
            line.append(node("span", "num discret", "—"), node("span", "", "Aucun événement prévu."));
            return line;
          })()]),
    );
    find("#ficheSocietePied").textContent = sheet?.updatedAt
      ? `Chiffres fournis par Trade Republic, mis à jour le ${dateFr(parisDay(sheet.updatedAt))}.`
      : marketLive()
        ? "Chiffres fournis par Trade Republic."
        : "";
  }

  function renderHistory(): void {
    const body = find("#ficheHistorique");
    const lines: HistoryLine[] = sheet?.history ?? [];
    if (!lines.length) {
      const empty = node("td", "vide", "Aucune opération.");
      empty.colSpan = 8;
      const row = node("tr");
      row.append(empty);
      body.replaceChildren(row);
      return;
    }
    body.replaceChildren(
      ...lines.map((line) => {
        const row = node("tr");
        const kind = node("td", "g");
        if (line.kind === "DIVIDEND") {
          kind.append(node("i", "rond"), "Dividende");
        } else {
          kind.append(
            node("i", `fiche-tri ${line.kind === "BUY" ? "achat" : "vente"}`),
            line.kind === "BUY" ? "Achat" : "Vente",
          );
        }
        const number = (text: string) => node("td", "num", text);
        row.append(
          number(dateFr(parisDay(line.ts))),
          kind,
          node("td", "g", nomCompte(line.account)),
          number(line.qty === undefined ? "" : qte(line.qty)),
          number(line.price === undefined ? "" : nombre(line.price)),
          number(montant(line.amount)),
          number(line.kind === "DIVIDEND" ? "" : montant(line.fee)),
          number(line.pruAfter === undefined ? "" : nombre(line.pruAfter)),
        );
        return row;
      }),
    );
  }

  function renderNews(): void {
    const section = find("#actualites");
    section.hidden = news.length === 0;
    find('#ficheMenu a[data-s="actualites"]').hidden = news.length === 0;
    const now = Math.floor(Date.now() / 1000);
    find("#ficheActus").replaceChildren(
      ...news.slice(0, 10).map((item) => {
        const line = node("li");
        const url = item.url;
        let title: HTMLElement;
        if (url) {
          const link = node("a", "", item.title);
          link.href = url;
          link.addEventListener("click", (event) => {
            event.preventDefault();
            openLink(url).catch(report);
          });
          title = link;
        } else {
          title = node("span", "", item.title);
        }
        const date = ilYa(item.ts, now);
        line.append(title, node("div", "meta", item.source ? `${item.source} · ${date}` : date));
        return line;
      }),
    );
  }

  // ---- Loading ----

  function renderAll(): void {
    renderHeader();
    renderClaude();
    renderPosition();
    renderScale();
    renderTimeframes();
    renderCompany();
    renderHistory();
    renderNews();
    rebuildSeen();
  }

  function reset(target: string): void {
    ticket += 1;
    isin = target;
    instrument = null;
    sheet = null;
    technical = null;
    bars = [];
    news = [];
    livePrice = undefined;
    liveChange = undefined;
    for (const drawing of drawings.values()) drawing.remove();
    drawings.clear();
    seen.clear();
    main = null;
    scroller.scrollTo(0, 0);
    renderControls();
    // Forgets the analysis of the previous instrument before anything is drawn.
    banner.load(target).catch(report);
    renderAll();
    observe();
  }

  /** Asks again for the four parts; each one is shown as soon as it arrives. */
  function load(target: string, withInstrument: boolean): void {
    const mine = ticket;
    const current = (value: unknown, use: () => void) => {
      if (mine === ticket && target === isin && value !== undefined) use();
    };
    if (withInstrument) {
      instrumentGet(target)
        .then((value) =>
          current(value, () => {
            instrument = value;
            livePrice = value.price;
            liveChange = value.dayChangePct;
            renderHeader();
            renderContextLine();
          }),
        )
        .catch(report);
    }
    instrumentSheet(target)
      .then((value) =>
        current(value, () => {
          sheet = value;
          renderHeader();
          renderPosition();
          renderScale();
          renderCompany();
          renderHistory();
          // The cost line and the position follow the sheet.
          for (const section of ["resume", "niveaux"]) if (seen.has(section)) build(section);
        }),
      )
      .catch(report);
    technicalSheet(target)
      .then((value) =>
        current(value, () => {
          technical = value;
          bars = toDays(value.daily);
          renderHeader();
          renderScale();
          renderTimeframes();
          rebuildSeen();
        }),
      )
      .catch(report);
    attentes.show(target);
    outlook.show(target);
    newsList(target)
      .then((value) => current(value, () => {
        news = value;
        renderNews();
      }))
      .catch(report);
  }

  async function show(): Promise<void> {
    const target = state.ficheIsin;
    if (!target) return;
    if (target !== isin) reset(target);
    else banner.load(target, true).catch(report);
    load(target, true);
  }

  return {
    show,
    /** Brings « Attentes et résultats » of a period on screen. */
    results(periodEnd?: string): void {
      attentes.focus(periodEnd);
    },
    /** The theme changed: what holds colours of its own is drawn again. */
    retheme(): void {
      if (!isin) return;
      renderAll();
      rebuildSeen();
    },
    /** A request to Claude started or ended. */
    aiRunning(event: AiRunningEvent): void {
      banner.running(event);
    },
    /** The detailed sheet, the news or the candles of an instrument were updated. */
    updated(updated: string): void {
      if (state.view === "fiche" && updated === isin) load(updated, false);
    },
    /** Live prices: only the header, the position and the scale follow them. */
    prices(updates: PriceUpdate[]): void {
      if (state.view !== "fiche") return;
      const update = updates.find((entry) => entry.isin === isin);
      if (!update) return;
      livePrice = update.price;
      liveChange = update.dayChangePct;
      renderHeader();
      renderPosition();
      renderScale();
    },
  };
}
