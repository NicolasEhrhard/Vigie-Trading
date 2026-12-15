import { simulationMenu } from "./simulationMenu";
// What a tile of a dashboard can show. The figures are those of the Bilan page; each content is
// mounted once in the body of its tile, then drawn again at every refresh.
import {
  AreaSeries,
  createChart,
  CrosshairMode,
  LineSeries,
  LineStyle,
  LineType,
  type IChartApi,
  type ISeriesApi,
} from "lightweight-charts";
import type {
  AgendaLine,
  BenchmarkCurve,
  Bilan,
  BilanPoint,
  Briefing,
  FeesView,
  GoalView,
  Group,
  PortfolioSummary,
  RiskStats,
  TargetView,
} from "../api";
import {
  css,
  dateFr,
  estDiscret,
  MASQUE,
  MOIS,
  montant,
  montantSigne,
  nomCompte,
  nombre,
  pct,
  pctPerso,
  qte,
  sensPerso,
} from "../format";
import {
  BILAN_AXES,
  BILAN_BENCHMARKS,
  BILAN_RANGES,
  remember,
  state,
  type BilanAxis,
  type Tile,
} from "../state";
import { chartColours } from "../theme";
import {
  AGENDA_KINDS,
  correlationColour,
  dayText,
  dayTime,
  dot,
  IRR_TIP,
  node,
  row,
  tint,
  weekdayIndex,
} from "./bilanView";
import { briefingParts, type BriefingContext } from "./briefingTile";
import { drawPie, share } from "./camembert";
import type { GridContext, GridWidget, Mounted } from "./dashboardGrid";
import { bars, empty, figure, hideTip, hover, list, opens, simple, table, td, title, tr } from "./dashboardParts";
import { money } from "./evenements";
import { costRows } from "./rapport";
import { points, side } from "./repartitionView";

/** Everything the contents are drawn from. */
export interface Data {
  bilan: Bilan;
  year: number;
  /** Absent until it arrives, or when no tile asks for it. */
  agenda?: AgendaLine[];
  summary?: PortfolioSummary;
  benchmark?: BenchmarkCurve;
  briefing?: Briefing;
  fees?: FeesView;
  goals?: GoalView[];
  targets?: Partial<Record<BilanAxis, TargetView>>;
}

export interface Context extends GridContext, BriefingContext {
  /** The one card of the brief of Claude. */
  brief: HTMLElement;
}

export interface Widget extends GridWidget<Data, Context> {
  /** What it needs beyond the Bilan itself. */
  needs?: "agenda" | "summary" | "benchmark" | "brief" | "briefing" | "fees" | "goals" | "targets";
}

function todayLine(bilan: Bilan): Node {
  const { gain, pct: change } = bilan.today;
  const line = document.createDocumentFragment();
  line.append(
    node("span", `num ${sensPerso(gain)}`, `${montantSigne(gain)} (${pctPerso(change)})`),
    " ",
    node("span", "tres-discret", bilan.totalIsClose ? "aujourd'hui · cours de clôture" : "aujourd'hui"),
  );
  return line;
}

function segments<T extends string>(
  choices: readonly (readonly [T, string])[],
  current: T,
  pick: (value: T) => void,
): HTMLElement {
  const group = node("div", "segments");
  group.append(
    ...choices.map(([value, label]) => {
      const choice = node("button", "", label);
      choice.type = "button";
      choice.setAttribute("aria-pressed", String(value === current));
      choice.addEventListener("click", () => pick(value));
      return choice;
    }),
  );
  return group;
}

// ---- The curve ----

const RANGE_DAYS: Record<string, number> = { "1M": 31, "3M": 92, "1A": 365 };
const BENCHMARK_NAMES = { NONE: "Aucun", MSCI_WORLD: "MSCI World", SP500: "S&P 500", CAC40: "CAC 40" };

function curve(body: HTMLElement, tile: Tile, context: Context): Mounted<Data> {
  const head = node("div", "tb-courbe-tete");
  const value = node("div");
  const controls = node("div", "tb-courbe-reglages");
  const ranges = node("div");
  const compare = node("select");
  compare.setAttribute("aria-label", "Comparer avec");
  for (const key of BILAN_BENCHMARKS) compare.add(new Option(BENCHMARK_NAMES[key], key));
  const host = node("div", "tb-zone");
  const legend = node("div", "tb-legende");
  controls.append(ranges, compare);
  head.append(value, controls);
  body.append(head, host, legend);
  head.hidden = tile.h < 2;
  legend.hidden = tile.h < 2;

  let drawn: {
    chart: IChartApi;
    value: ISeriesApi<"Area">;
    invested: ISeriesApi<"Line">;
    benchmark: ISeriesApi<"Line">;
  } | null = null;
  let points = new Map<string, BilanPoint>();
  let others = new Map<string, number>();
  let otherName = "";
  let shown: Data | null = null;

  const axis = (price: number) => (estDiscret() ? MASQUE : `${nombre(price / 1000, 0)} k€`);

  function build(): NonNullable<typeof drawn> {
    const chart = createChart(host, {
      autoSize: true,
      layout: { fontFamily: "'Barlow Semi Condensed', Barlow, sans-serif", fontSize: 12, attributionLogo: false },
      rightPriceScale: { borderVisible: false, minimumWidth: 56 },
      timeScale: { borderVisible: false, minBarSpacing: 0.01 },
      crosshair: { mode: CrosshairMode.Magnet, horzLine: { visible: false, labelVisible: false } },
      localization: { locale: "fr-FR", priceFormatter: axis },
    });
    chart.applyOptions(chartColours(css("--panneau")));
    const colour = css("--mm1");
    const quiet = { priceLineVisible: false, lastValueVisible: false };
    const series = {
      chart,
      value: chart.addSeries(AreaSeries, { ...quiet, lineColor: colour, topColor: `${colour}40`, bottomColor: `${colour}00`, lineWidth: 2 }),
      invested: chart.addSeries(LineSeries, { ...quiet, color: css("--texte-3"), lineWidth: 1, lineType: LineType.WithSteps }),
      benchmark: chart.addSeries(LineSeries, { ...quiet, color: css("--laiton"), lineWidth: 1, lineStyle: LineStyle.Dashed }),
    };
    hover(host, () => {
      const point = points.get(at);
      if (!point) return [];
      const gap = point.value - point.invested;
      const lines: Node[] = [
        title(dateFr(point.day)),
        row("Valeur", montant(point.value, 0)),
        row("Argent investi", montant(point.invested, 0)),
      ];
      const other = others.get(point.day);
      if (other !== undefined) lines.push(row(otherName, montant(other, 0)));
      lines.push(row("Écart valeur − investi", montantSigne(gap, 0), sensPerso(gap)));
      return lines;
    });
    // The day under the crosshair; the chart hears the pointer before its host does.
    let at = "";
    chart.subscribeCrosshairMove((event) => {
      at = typeof event.time === "string" ? event.time : "";
      if (!at) hideTip();
    });
    return series;
  }

  function applyRange(): void {
    if (!drawn || !shown) return;
    const line = shown.bilan.curve;
    const range = state.bilanRange;
    const last = line.length ? line[line.length - 1].day : "";
    const from =
      !last || range === "Tout"
        ? null
        : range === "YTD"
          ? `${last.slice(0, 4)}-01-01`
          : dayText(dayTime(last) - RANGE_DAYS[range] * 86_400_000);
    if (line.length < 2 || from === null || from <= line[0].day) drawn.chart.timeScale().fitContent();
    else drawn.chart.timeScale().setVisibleRange({ from, to: last });
  }

  function draw(data: Data): void {
    shown = data;
    const { bilan, benchmark } = data;
    drawn ??= build();
    points = new Map(bilan.curve.map((point) => [point.day, point]));
    others = new Map((benchmark?.points ?? []).map((point) => [point.day, point.value]));
    otherName = benchmark?.label ?? "";
    drawn.value.setData(bilan.curve.map((point) => ({ time: point.day, value: point.value })));
    drawn.invested.setData(bilan.curve.map((point) => ({ time: point.day, value: point.invested })));
    drawn.benchmark.setData((benchmark?.points ?? []).map((point) => ({ time: point.day, value: point.value })));
    drawn.chart.applyOptions({ localization: { locale: "fr-FR", priceFormatter: axis } });
    applyRange();

    value.replaceChildren(node("span", "tb-chiffre num", montant(bilan.total, 0)), " ", todayLine(bilan));
    ranges.replaceChildren(
      segments(
        BILAN_RANGES.map((range) => [range, range] as const),
        state.bilanRange,
        (range) => {
          remember("bilanRange", range);
          if (shown) draw(shown);
        },
      ),
    );
    compare.value = state.bilanBenchmark;
    const entry = (colour: string, label: string) => {
      const item = node("span");
      item.append(dot(colour), label);
      return item;
    };
    legend.replaceChildren(
      entry(css("--mm1"), "Valeur"),
      entry(css("--texte-3"), "Argent investi"),
      ...(benchmark ? [entry(css("--laiton"), `Même argent placé sur ${benchmark.label}`)] : []),
    );
  }

  compare.addEventListener("change", () => {
    const choice = BILAN_BENCHMARKS.find((key) => key === compare.value);
    if (!choice) return;
    remember("bilanBenchmark", choice);
    context.reload();
  });

  return { draw, destroy: () => drawn?.chart.remove() };
}

// ---- The split ----

const AXES: Record<BilanAxis, string> = { account: "Compte", kind: "Type", sector: "Secteur", country: "Pays" };
const ACCOUNT_COLOURS: Record<string, string> = { PEA: "var(--pea)", CTO: "var(--cto)", Crypto: "var(--crypto)" };

function allocation({ bilan }: Data, tile: Tile, context: Context): Node[] {
  const chosen: BilanAxis = tile.axis ?? "account";
  const groups: Group[] = bilan.allocation[chosen];
  const pie = share(groups, chosen === "account" ? ACCOUNT_COLOURS : null);
  const { svg, parts } = drawPie(pie.slices);
  const point = (at: number | null) =>
    parts.forEach((part, index) => part.classList.toggle("efface", at !== null && index !== at));
  parts.forEach((part, index) => {
    const slice = pie.slices[index];
    hover(part, () => {
      point(index);
      return [title(slice.label), row(`${nombre(slice.pct, 0)} %`, montant(slice.value, 0))];
    });
    part.addEventListener("mouseleave", () => point(null));
  });
  const legend = list(
    groups.map((group, index) => {
      const line = node("li");
      const name = node("span", "nom");
      const swatch = node("span", "compte");
      swatch.style.background = pie.colours[index];
      name.append(swatch, group.label);
      line.append(name);
      if (tile.w > 1) line.append(node("span", "num", montant(group.value, 0)));
      line.append(node("span", "num tres-discret", `${nombre(group.pct, 0)} %`));
      line.addEventListener("mouseenter", () => point(pie.sliceOf[index]));
      line.addEventListener("mouseleave", () => point(null));
      return line;
    }),
  );
  const zone = node("div", "tb-zone");
  zone.appendChild(svg);
  const block = node("div", `tb-camembert${tile.w === 1 ? " vertical" : ""}`);
  block.appendChild(zone);
  if (tile.h < 2) return [block];
  block.appendChild(legend);
  const result: Node[] = [
    segments(
      BILAN_AXES.map((axis) => [axis, AXES[axis]] as const),
      chosen,
      (axis) => {
        tile.axis = axis;
        context.tileChanged();
      },
    ),
    block,
  ];
  if (chosen === "country" && bilan.countriesEstimated.length) {
    result.push(node("p", "tres-discret", `Estimation pour ${bilan.countriesEstimated.join(", ")}.`));
  }
  return result;
}

// ---- The gain of each day ----

function days({ bilan }: Data): Node[] {
  const found = bilan.days;
  if (!found.length) return [empty("Aucun jour de bourse cette année.")];
  const byDay = new Map(found.map((day) => [day.day, day]));
  // Weekends only appear for crypto currencies, which trade every day.
  const lines = found.some((day) => weekdayIndex(dayTime(day.day)) >= 5) ? 7 : 5;
  const biggest = Math.max(...found.map((day) => Math.abs(day.gain)));
  const first = dayTime(found[0].day);
  const last = dayTime(found[found.length - 1].day);
  const calendar = node("div", "tb-calendrier");
  calendar.style.gridTemplateRows = `repeat(${lines}, 13px)`;
  const months: [number, number][] = [];
  for (let time = first - weekdayIndex(first) * 86_400_000; time <= last; time += 86_400_000) {
    if (weekdayIndex(time) >= lines) continue;
    const day = byDay.get(dayText(time));
    if (!day) {
      calendar.appendChild(node("i"));
      continue;
    }
    const month = new Date(time).getUTCMonth();
    if (months[months.length - 1]?.[0] !== month) {
      months.push([month, Math.floor(calendar.children.length / lines)]);
    }
    const cell = node("span");
    cell.style.background = tint(day.gain, biggest);
    hover(cell, () => [
      title(dateFr(day.day)),
      row("Gain du jour", montantSigne(day.gain), sensPerso(day.gain)),
      row("Variation", pctPerso(day.pct), sensPerso(day.gain)),
    ]);
    calendar.appendChild(cell);
  }
  const columns = Math.ceil(calendar.children.length / lines);
  const names = node("div", "tb-mois");
  names.append(
    ...months.map(([month, column]) => {
      const name = node("span", "", MOIS[month]);
      name.style.left = `${(column / columns) * 100}%`;
      return name;
    }),
  );
  const wrapper = node("div", "tb-annee");
  wrapper.style.maxWidth = `${columns * 16}px`;
  wrapper.append(names, calendar);
  return [wrapper, node("p", "tres-discret", "Une case par jour de bourse, hors versements et retraits.")];
}

// ---- Risk ----

const NO_RISK = "Il faut au moins 60 jours d'historique.";

function indicators({ bilan }: Data, tile: Tile): Node[] {
  const risk = bilan.risk;
  if (!risk) return [empty(NO_RISK)];
  const percent = (value: number | undefined) => (value === undefined ? "—" : `${nombre(value)} %`);
  const plain = (value: number | undefined) => (value === undefined ? "—" : nombre(value));
  const rows: [string, (stats: RiskStats) => string][] = [
    ["Volatilité annuelle", (stats) => percent(stats.volatility)],
    ["Pire baisse", (stats) => (stats.drawdown ? pct(stats.drawdown.pct) : "—")],
    ["Bêta face au MSCI World", (stats) => plain(stats.beta)],
    ["Corrélation au MSCI World", (stats) => plain(stats.correlation)],
    ["Pire journée", (stats) => (stats.worst ? pct(stats.worst.pct) : "—")],
    ["Meilleure journée", (stats) => (stats.best ? pct(stats.best.pct) : "—")],
  ];
  const wide = tile.w > 1;
  return [
    table(
      wide ? ["Indicateur", "Sur 1 an", "Depuis l'origine"] : ["Indicateur", "1 an"],
      rows.map(([label, value]) =>
        wide ? tr(td(label, ""), td(value(risk.year)), td(value(risk.all))) : tr(td(label, ""), td(value(risk.year))),
      ),
    ),
  ];
}

// ---- Step 6: fees over time, goals, target (PLAN-6) ----

const ONE = new Intl.NumberFormat("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 });

function feesTile({ fees }: Data): Node[] {
  if (!fees) return [empty("Lecture…")];
  if (!fees.coverage.funds) return [empty("Aucun ETF dans ce périmètre.")];
  const value = estDiscret() ? montant(fees.cost, 0) : `− ${montant(fees.cost, 0)}`;
  const found = figure(value, `frais courants des ETF, à ${ONE.format(fees.ratePct)} % par an`, sensPerso(-1));
  found.push(
    node(
      "div",
      "tb-detail tres-discret",
      `${fees.coverage.known} ETF sur ${fees.coverage.funds} · hypothèse modifiable dans « Ce que ça coûte ». Pas une prévision.`,
    ),
  );
  return found;
}

function goalTile({ goals }: Data, tile: Tile, context: Context): Node[] {
  if (!goals) return [empty("Lecture…")];
  const active = goals.filter((view) => !view.goal.archived);
  if (!active.length) return [empty("Aucun objectif. Crée-en un dans l'onglet Objectifs.")];
  const view = active.find((found) => found.goal.id === tile.goal) ?? active[0];
  const { goal, evaluation } = view;
  const progress = Math.max(0, Math.min(1, evaluation.standing.value / goal.target));
  const result: Node[] = [];
  if (active.length > 1) {
    const choice = node("select");
    choice.setAttribute("aria-label", "Objectif montré");
    for (const found of active) choice.add(new Option(found.goal.name, String(found.goal.id)));
    choice.value = String(goal.id);
    choice.addEventListener("change", () => {
      tile.goal = Number(choice.value);
      context.tileChanged();
    });
    result.push(choice);
  } else result.push(node("div", "tb-detail", goal.name));
  const bar = node("div", "barre-progres");
  const filled = node("i");
  filled.style.width = `${progress * 100}%`;
  bar.appendChild(filled);
  result.push(
    ...figure(estDiscret() ? `${MASQUE} %` : `${Math.round(progress * 100)} %`, `${montant(evaluation.standing.value, 0)} sur ${montant(goal.target, 0)}`),
    bar,
    node("div", "tb-detail tres-discret", `Centrale : ${montant(evaluation.cases[1].value, 0)} le ${dateFr(goal.targetDay)}. Pas une prévision.`),
  );
  return result;
}

function targetTile({ targets }: Data, tile: Tile, context: Context): Node[] {
  const chosen: BilanAxis = tile.axis ?? "kind";
  const found = targets?.[chosen];
  const result: Node[] = [];
  if (tile.h >= 2) {
    result.push(
      segments(
        BILAN_AXES.map((axis) => [axis, AXES[axis]] as const),
        chosen,
        (axis) => {
          tile.axis = axis;
          context.tileChanged();
        },
      ),
    );
  }
  if (!found) return [...result, empty("Lecture…")];
  if (!found.saved) return [...result, empty("Aucune cible pour cet axe. Fixe-la dans la Répartition du Bilan.")];
  const rows = found.comparison.rows.filter((row) => !row.outside && row.gapPts !== undefined);
  result.push(
    table(
      ["Libellé", "Écart"],
      rows.map((row) => {
        const line = tr(td(row.label, ""), td(points(row.gapPts!)));
        line.title = side(row.gapPts!);
        return line;
      }),
    ),
  );
  const biggest = rows.reduce<(typeof rows)[number] | undefined>(
    (best, row) => (!best || Math.abs(row.gapPts!) > Math.abs(best.gapPts!) ? row : best),
    undefined,
  );
  if (biggest && !estDiscret()) result.push(node("div", "tb-detail tres-discret", `Plus grand écart : ${biggest.label}`));
  return result;
}

// ---- The catalogue ----

export const WIDGETS: Record<string, Widget> = {
  depuis: {
    title: "Depuis ta dernière visite",
    help: "Cinq faits datés, lus sur cet ordinateur",
    w: 2,
    h: 3,
    needs: "briefing",
    mount: simple(({ briefing }, _tile, context: Context) =>
      briefing ? briefingParts(briefing, context) : [empty("Lecture…")],
    ),
  },
  valeur: {
    title: "Valeur du portefeuille",
    help: "Le total et le gain du jour",
    w: 1,
    h: 1,
    mount: simple(({ bilan }) => figure(montant(bilan.total, 0), todayLine(bilan))),
  },
  annee: {
    title: "Depuis le 1er janvier",
    help: "Le gain de l'année",
    w: 1,
    h: 1,
    mount: simple(({ bilan }) => {
      const period = bilan.periods.find((entry) => entry.label === "Depuis le 1er janvier");
      if (!period) return [empty("—")];
      return figure(montantSigne(period.gain, 0), `${pctPerso(period.pct)} hors versements`, sensPerso(period.gain));
    }),
  },
  rendement: {
    title: "Rendement annuel moyen",
    help: "Par an depuis l'origine",
    w: 1,
    h: 1,
    mount: simple(({ bilan }) => {
      const found = figure(
        bilan.irr === undefined ? "—" : pctPerso(bilan.irr),
        bilan.irrNote ?? "par an depuis l'origine",
      );
      found[0].title = IRR_TIP;
      return found;
    }),
  },
  periodes: {
    title: "Gains par période",
    help: "Jour, semaine, mois, 1 an, origine",
    w: 4,
    h: 1,
    mount: simple(({ bilan }) => {
      const grid = node("div", "tb-periodes");
      grid.append(
        ...bilan.periods.map((period) => {
          const cell = node("div");
          cell.append(
            node("div", "lib", period.label),
            node("div", `g num ${sensPerso(period.gain)}`, montantSigne(period.gain, 0)),
            node("div", `num ${sensPerso(period.gain)}`, pctPerso(period.pct)),
          );
          return cell;
        }),
      );
      return [grid];
    }),
  },
  courbe: {
    title: "Évolution",
    help: "Valeur, argent investi et indice",
    w: 3,
    h: 3,
    needs: "benchmark",
    mount: curve,
  },
  repartition: {
    title: "Répartition",
    help: "Camembert par compte, type, secteur ou pays",
    w: 1,
    h: 3,
    mount: simple(allocation),
  },
  mois: {
    title: (year) => `Gain de chaque mois en ${year}`,
    help: "Barres des mois de l'année",
    w: 2,
    h: 2,
    mount: simple(({ bilan, year }) => [
      bars(
        bilan.months.map((month) => ({
          label: MOIS[month.month - 1],
          value: month.gain,
          lines: () => [
            title(`${MOIS[month.month - 1]} ${year}`),
            row("Gain", montantSigne(month.gain, 0), sensPerso(month.gain)),
            row("Variation", pctPerso(month.pct), sensPerso(month.gain)),
          ],
        })),
        false,
      ),
    ]),
  },
  jours: {
    title: (year) => `Gain de chaque jour en ${year}`,
    help: "Calendrier en couleurs",
    w: 2,
    h: 2,
    mount: simple(days),
  },
  mouvements: {
    title: "Ce qui bouge aujourd'hui",
    help: "Les plus fortes hausses et baisses du jour",
    w: 1,
    h: 2,
    needs: "summary",
    mount: simple(({ summary }, _tile, context) => {
      if (!summary) return [];
      if (!summary.todayLines.length) return [empty("Rien n'a bougé aujourd'hui.")];
      return [
        list(
          [...summary.todayLines]
            .sort((a, b) => Math.abs(b.gain) - Math.abs(a.gain))
            .map((line) => {
              const item = node("li");
              item.append(
                node("span", "nom", line.name),
                node("span", `num ${sensPerso(line.gain)}`, montantSigne(line.gain, 0)),
              );
              opens(item, line.isin, context);
              return item;
            }),
        ),
      ];
    }),
  },
  positions: {
    title: "Mes positions",
    help: "Valeur et gain de chaque ligne",
    w: 3,
    h: 4,
    mount: simple(({ bilan, year }, tile, context) => {
      if (!bilan.positions.length) return [empty("Aucune position.")];
      const wide = tile.w > 2;
      const narrow = tile.w < 2;
      const head = narrow
        ? ["Titre", "Valeur"]
        : wide
          ? ["Titre", "Compte", "Quantité", "Valeur", "Poids", "Gain latent", `Gain ${year}`]
          : ["Titre", "Valeur", "Gain latent"];
      return [
        table(
          head,
          bilan.positions.map((position) => {
            const sold = position.soldOn !== undefined;
            const name = td(position.name, "");
            if (position.soldOn) name.append(" ", node("span", "badge", `Vendu le ${dateFr(position.soldOn)}`));
            const value = td(sold ? "—" : montant(position.value, 0));
            const latent = td(
              sold ? "—" : montantSigne(position.latent, 0),
              sold ? "num" : `num ${sensPerso(position.latent)}`,
            );
            const line = narrow
              ? tr(name, value)
              : wide
                ? tr(
                    name,
                    td(nomCompte(position.account), ""),
                    td(qte(position.qty)),
                    value,
                    td(sold ? "—" : `${nombre(position.weightPct)} %`),
                    latent,
                    td(montantSigne(position.yearGain, 0), `num ${sensPerso(position.yearGain)}`),
                  )
                : tr(name, value, latent);
            if (sold) line.classList.add("vendu");
            opens(line, position.isin, context);
            simulationMenu(line, position.isin, position.qty > 0, name, position.account);
            return line;
          }),
        ),
      ];
    }),
  },
  avenir: {
    title: "À venir",
    help: "Résultats, dividendes, assemblées",
    w: 1,
    h: 2,
    needs: "agenda",
    mount: simple(({ agenda }, tile, context) => {
      if (!agenda) return [];
      if (!agenda.length) return [empty("Rien d'annoncé dans les 30 prochains jours.")];
      return [
        list(
          agenda.map((line) => {
            const kind = AGENDA_KINDS[line.kind];
            const amount = line.amount === undefined ? "" : `${money(line.amount, line.currency)} par action`;
            const name = node("span", "nom", line.name);
            const item = node("li");
            item.append(node("span", "num tres-discret", dateFr(line.day).replace(/ \d{4}$/, "")), name);
            if (tile.w === 1) name.appendChild(node("div", "tres-discret", kind));
            else item.append(node("span", "discret", kind), node("span", "num", amount));
            opens(item, line.isin, context);
            return item;
          }),
        ),
      ];
    }),
  },
  dividendes: {
    title: "Dividendes attendus",
    help: "Estimation sur 12 mois",
    w: 2,
    h: 2,
    mount: simple(({ bilan }, tile) => {
      const { total, months } = bilan.expectedDividends;
      if (total <= 0) return [empty("Aucun dividende attendu sur 12 mois.")];
      if (tile.h < 2) return figure(montant(total, 0), "sur 12 mois (estimation)");
      const heading = node("p", "tres-discret", `${montant(total, 0)} sur 12 mois (estimation)`);
      // The shape of the bars would give the amounts away.
      if (estDiscret()) return [heading, empty("Détail masqué en mode discret.")];
      return [
        heading,
        bars(
          months.map((month) => ({
            label: MOIS[month.month - 1],
            value: month.amount,
            lines: () => [title(MOIS[month.month - 1]), row("Attendu", montant(month.amount))],
          })),
          true,
        ),
      ];
    }),
  },
  risque: {
    title: "Risque",
    help: "Volatilité, pire baisse, bêta",
    w: 2,
    h: 3,
    mount: simple(indicators),
  },
  lignes: {
    title: "Risque par ligne",
    help: "Poids, volatilité et part dans le risque",
    w: 2,
    h: 3,
    mount: simple(({ bilan }, tile, context) => {
      const risk = bilan.risk;
      if (!risk) return [empty(NO_RISK)];
      const percent = (value: number | undefined) => (value === undefined ? "—" : `${nombre(value)} %`);
      const wide = tile.w > 1;
      return [
        table(
          wide ? ["Titre", "Poids", "Volatilité", "Bêta", "Part du risque"] : ["Titre", "Poids"],
          risk.lines.map((line) => {
            const cells = [td(line.name, ""), td(percent(line.weightPct))];
            if (wide) {
              cells.push(
                td(percent(line.volatility)),
                td(line.beta === undefined ? "—" : nombre(line.beta)),
                td(percent(line.contributionPct)),
              );
            }
            const result = tr(...cells);
            opens(result, line.isin, context);
            return result;
          }),
        ),
      ];
    }),
  },
  correlations: {
    title: "Titres qui bougent ensemble",
    help: "Grille des corrélations sur 1 an",
    w: 2,
    h: 3,
    mount: simple(({ bilan }) => {
      const found = bilan.risk?.correlations;
      if (!found?.names.length) return [empty(NO_RISK)];
      const grid = node("table", "tb-matrice");
      grid.append(
        ...found.names.map((name, at) => {
          const line = node("tr");
          const head = node("th", "", name);
          line.appendChild(head);
          found.names.forEach((other, column) => {
            const value = found.values[at][column];
            const cell = node("td", value === null ? "inconnue" : "");
            if (value !== null) cell.style.background = correlationColour(value);
            hover(cell, () => [
              title(name === other ? name : `${name} · ${other}`),
              value === null ? node("div", "", "Moins de 60 jours communs") : row("Corrélation", nombre(value)),
            ]);
            line.appendChild(cell);
          });
          return line;
        }),
      );
      const zone = node("div", "tb-zone");
      zone.appendChild(grid);
      return [zone, node("p", "tres-discret", "Rouge foncé : montent et baissent souvent ensemble. Bleu : à contresens.")];
    }),
  },
  exposition: {
    title: "Exposition réelle par société",
    help: "En direct et via les ETF",
    w: 2,
    h: 3,
    mount: simple(({ bilan }, tile) => {
      const companies = bilan.inside?.companies ?? [];
      if (!companies.length) return [empty("Aucun ETF détaillé dans ce périmètre.")];
      const wide = tile.w > 1;
      const amount = (value: number) => td(value > 0 ? montant(value, 0) : "—");
      return [
        table(
          wide ? ["Société", "En direct", "Via les ETF", "Poids"] : ["Société", "Poids"],
          companies.map((company) => {
            const weight = td(`${nombre(company.pct)} %`);
            return wide
              ? tr(td(company.name, ""), amount(company.direct), amount(company.viaFunds), weight)
              : tr(td(company.name, ""), weight);
          }),
        ),
      ];
    }),
  },
  couts: {
    title: "Ce que ça coûte",
    help: "Frais et impôts",
    w: 2,
    h: 3,
    mount: simple(({ bilan, year }, tile) => {
      const wide = tile.w > 1;
      return [
        table(
          wide ? ["Poste", String(year), "Depuis l'origine"] : ["Poste", String(year)],
          costRows(bilan.costs, (value) => montant(value)).map((cost) => {
            const cells = [td(cost.label, ""), ...cost.values.slice(0, wide ? 2 : 1).map(({ text }) => td(text))];
            const line = tr(...cells);
            if (cost.total) line.className = "tb-total";
            if (cost.note) line.title = cost.note;
            return line;
          }),
        ),
      ];
    }),
  },
  fraisLong: {
    title: "Frais sur 30 ans",
    help: "Coût projeté des frais courants des ETF",
    w: 1,
    h: 2,
    needs: "fees",
    mount: simple(feesTile),
  },
  objectif: {
    title: "Objectif",
    help: "Où en est un de tes objectifs",
    w: 1,
    h: 2,
    needs: "goals",
    mount: simple(goalTile),
  },
  cible: {
    title: "Écart à ma cible",
    help: "Répartition réelle face à ta cible",
    w: 1,
    h: 2,
    needs: "targets",
    mount: simple(targetTile),
  },
  brief: {
    title: "Brief de Claude",
    help: "Ta journée expliquée",
    w: 2,
    h: 3,
    needs: "brief",
    once: true,
    mount: (body, _tile, context) => {
      body.appendChild(context.brief);
      return { draw: () => {} };
    },
  },
};
