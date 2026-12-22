import { simulationMenu } from "./simulationMenu";
import {
  AreaSeries,
  createChart,
  CrosshairMode,
  LineSeries,
  LineStyle,
  LineType,
  type IChartApi,
  type ISeriesApi,
  type Time,
} from "lightweight-charts";
import {
  agenda,
  benchmarkCurve,
  bilanGet,
  dollarEffect,
  type CalendarKind,
  type AccountKind,
  type BenchmarkCurve,
  type Bilan,
  type BilanPosition,
  type Dollar,
  type Group,
  type Inside,
  type RiskStats,
  type Scope,
  brokerNow,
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
  onDiscret,
  parisDay,
  pct,
  pctPerso,
  qte,
  sensPerso,
  closeNote,
  UNPRICED_WHY,
} from "../format";
import { chartColours } from "../theme";
import { drawPie, share } from "./camembert";
import { createBriefCard } from "./claudeCard";
import { correlationPhrases } from "./correlations";
import { money } from "./evenements";
import { costRows, costSentences, imprimerBilan } from "./rapport";
import { createFeesSection } from "./fraisView";
import { createTargetPanel } from "./repartitionView";
import {
  BILAN_AXES,
  BILAN_BENCHMARKS,
  BILAN_RANGES,
  remember,
  state,
  type BilanAxis,
  type BilanBenchmark,
  type BilanRange,
} from "../state";

const DAY_MS = 86_400_000;
const RANGE_DAYS: Record<string, number> = { "1M": 31, "3M": 92, "1A": 365 };
/** Gain of a day, from the biggest loss to the biggest gain; the theme gives the colours. */
const LOSSES = ["var(--perte-1)", "var(--perte-2)", "var(--perte-3)"];
const GAINS = ["var(--gain-1)", "var(--gain-2)", "var(--gain-3)"];
const NEUTRAL = "var(--neutre)";
const CELL_STEP = 16;
export const IRR_TIP =
  "Taux de rendement interne annuel, calculé avec les dates de chaque achat, vente et dividende.";
/** The two ends of the scale of the correlations; white is 0. */
const OPPOSITE = [59, 130, 246];
const TOGETHER = [217, 72, 65];

const find = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;

export function node<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text = "",
): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

export function row(label: Node | string, value: string, tone = ""): HTMLElement {
  const line = node("div", "ligne");
  line.append(node("span"), node("span", `num ${tone}`, value));
  line.firstElementChild!.append(label);
  return line;
}

export function dot(colour: string): HTMLElement {
  const mark = node("span", "puce");
  mark.style.background = colour;
  return mark;
}

/** Puts a tooltip next to a point of its host, on the left when it would not fit. */
function placeTip(tip: HTMLElement, host: HTMLElement, x: number, y: number): void {
  tip.style.display = "block";
  const width = tip.offsetWidth;
  const height = tip.offsetHeight;
  const left = x + 16 + width > host.clientWidth ? x - 16 - width : x + 16;
  const top = Math.min(Math.max(4, y - height / 2), host.clientHeight - height - 4);
  tip.style.left = `${left}px`;
  tip.style.top = `${top}px`;
}

export const dayTime = (day: string) => Date.parse(`${day}T00:00:00Z`);
export const dayText = (time: number) => new Date(time).toISOString().slice(0, 10);
/** Monday is 0. */
export const weekdayIndex = (time: number) => (new Date(time).getUTCDay() + 6) % 7;

/** Colour of a day, by the size of its gain against the biggest of the year. */
export function tint(gain: number, biggest: number): string {
  const ratio = biggest > 0 ? Math.abs(gain) / biggest : 0;
  if (!(ratio >= 0.08)) return NEUTRAL;
  const step = ratio < 0.33 ? 0 : ratio < 0.66 ? 1 : 2;
  return gain > 0 ? GAINS[step] : LOSSES[step];
}

interface Drawn {
  chart: IChartApi;
  value: ISeriesApi<"Area">;
  invested: ISeriesApi<"Line">;
  benchmark: ISeriesApi<"Line">;
}

export const AGENDA_KINDS: Record<CalendarKind, string> = {
  EARNINGS: "Résultats",
  DIVIDEND_EX: "Dividende détaché",
  DIVIDEND_PAY: "Paiement du dividende",
  AGM: "Assemblée générale",
};

/** Colour of a correlation, from blue (-1) through white (0) to red (+1). */
export function correlationColour(value: number): string {
  const end = value < 0 ? OPPOSITE : TOGETHER;
  const share = Math.min(1, Math.abs(value));
  return `rgb(${end.map((part) => Math.round(255 + (part - 255) * share)).join(",")})`;
}

/** The Bilan view: value of the portfolio, gains by day and month, allocation, positions. */
export function createBilanView(
  onOpenSheet: (isin: string) => void,
  dialogs: Parameters<typeof createBriefCard>[0]["dialogs"],
  /** Opens the sheet on the results of a company. */
  onOpenResults: (isin: string) => void,
) {
  const brief = createBriefCard({ host: find("#bilanBrief"), dialogs });
  const valueLine = find("#bilanValeur");
  const subLine = find("#bilanSous");
  const scopes = find("#bilanCompte");
  const ranges = find("#bilanDuree");
  const compare = find<HTMLSelectElement>("#bilanIndice");
  const legend = find("#bilanLegende");
  const host = find("#bilanCourbe");
  const band = find("#bilanBande");
  const dollar = find("#bilanDollar");
  let dollarData: Dollar | null = null;
  const coming = find("#bilanAgenda");
  const dividends = find("#bilanDividendes");
  const dividendsTotal = find("#bilanDividendesTotal");
  const dividendsZone = find("#bilanZoneDividendes");
  const dividendsBars = find("#bilanDividendesMois");
  const dividendsTip = find("#bilanTipDividendes");
  const years = find("#bilanAnnee");
  const daysZone = find("#bilanZoneJours");
  const monthLabels = find("#bilanMoisJours");
  const calendar = find("#bilanJours");
  const dayTip = find("#bilanTipJours");
  const monthsTitle = find("#bilanTitreMois");
  const monthsZone = find("#bilanZoneMois");
  const bars = find("#bilanBarres");
  const monthNames = find("#bilanNomsMois");
  const monthTip = find("#bilanTipMois");
  const axes = find("#bilanAxe");
  const split = find("#bilanRepartition");
  const splitList = find("#bilanListeRepartition");
  const splitBlock = split.parentElement!;
  const splitViews = find("#bilanVueRepartition");
  const targetHost = find("#bilanCible");
  const target = createTargetPanel(targetHost);
  let targetShown = localStorage.getItem("vigie.repartitionVue") === "cible";
  /** The pie, or the gaps to the target of the user (PLAN-6 § 5.3); asked only when shown. */
  function showTarget(): void {
    for (const button of splitViews.querySelectorAll("button")) {
      button.setAttribute("aria-pressed", String((button.dataset.v === "cible") === targetShown));
    }
    splitBlock.hidden = targetShown;
    targetHost.hidden = !targetShown;
    if (targetShown) target.show(state.bilanScope, state.bilanAxis).catch(report);
  }
  splitViews.addEventListener("click", (event) => {
    const button = (event.target as Element).closest("button");
    if (!button) return;
    targetShown = button.dataset.v === "cible";
    localStorage.setItem("vigie.repartitionVue", targetShown ? "cible" : "camembert");
    showTarget();
  });
  const splitTip = node("div", "tip");
  split.addEventListener("mouseleave", () => {
    splitTip.style.display = "none";
  });
  const countryNote = find("#bilanNotePays");
  const exposure = find("#bilanExposition");
  const companies = find("#bilanSocietes");
  const riskBody = find("#bilanRisque");
  const riskMissing = find("#bilanRisqueAbsent");
  const indicators = find("#bilanIndicateurs");
  const riskLines = find("#bilanRisqueLignes");
  const correlations = find("#bilanCorr");
  const correlationsText = find("#bilanCorrPhrases");
  const correlationsZone = find("#bilanZoneCorr");
  const correlationsTip = find("#bilanTipCorr");
  const costsYear = find("#bilanCoutsAnnee");
  const costsBody = find("#bilanCouts");
  const fees = createFeesSection(find("#bilanFraisFutur"));
  const costsSentences = find("#bilanCoutsPhrases");
  const positionsHelp = find("#bilanAidePositions");
  const positionsHead = find("#bilanEnteteTable");
  const positions = find("#bilanPositions");

  let year: number | null = null;
  let data: Bilan | null = null;
  let benchmark: BenchmarkCurve | null = null;
  let benchmarkKey = "";
  // Only the answer to the latest request is drawn.
  let ticket = 0;
  let drawn: Drawn | null = null;
  let values = new Map<string, { value: number; invested: number }>();
  let benchmarkValues = new Map<string, number>();

  // The printable report of the year and scope shown; not in discreet mode (§ 5.2 of PLAN-3).
  const pdfButton = find<HTMLButtonElement>("#bilanPdf");
  function showPdfButton(): void {
    pdfButton.disabled = estDiscret();
    pdfButton.title = estDiscret() ? "Affiche les montants pour exporter (D)" : "Imprimer ou enregistrer le bilan de l'année en PDF";
  }
  showPdfButton();
  onDiscret(showPdfButton);
  pdfButton.addEventListener("click", () => {
    if (estDiscret() || year === null) return;
    pdfButton.disabled = true;
    imprimerBilan(state.bilanScope, year)
      .catch((error: unknown) => console.error(error))
      .finally(showPdfButton);
  });

  const tip = node("div", "tip");
  host.appendChild(tip);

  /** The euro axis of the curve, in thousands: hidden in discreet mode. */
  const axis = (price: number) => (estDiscret() ? MASQUE : `${nombre(price / 1000, 0)} k€`);

  function build(): Drawn {
    const chart = createChart(host, {
      autoSize: true,
      layout: {
        fontFamily: "'Barlow Semi Condensed', Barlow, sans-serif",
        fontSize: 12,
        attributionLogo: false,
      },
      rightPriceScale: { borderVisible: false, minimumWidth: 66 },
      timeScale: { borderVisible: false, minBarSpacing: 0.01 },
      crosshair: {
        mode: CrosshairMode.Magnet,
        horzLine: { visible: false, labelVisible: false },
      },
      localization: {
        locale: "fr-FR",
        priceFormatter: axis,
      },
    });
    chart.applyOptions(chartColours(css("--fond")));
    onDiscret(() => chart.applyOptions({ localization: { locale: "fr-FR", priceFormatter: axis } }));
    const colour = css("--mm1");
    const quiet = { priceLineVisible: false, lastValueVisible: false };
    const value = chart.addSeries(AreaSeries, {
      ...quiet,
      lineColor: colour,
      topColor: `${colour}40`,
      bottomColor: `${colour}00`,
      lineWidth: 2,
    });
    const invested = chart.addSeries(LineSeries, {
      ...quiet,
      color: css("--texte-3"),
      lineWidth: 1,
      lineType: LineType.WithSteps,
    });
    const benchmarkSeries = chart.addSeries(LineSeries, {
      ...quiet,
      color: css("--laiton"),
      lineWidth: 1,
      lineStyle: LineStyle.Dashed,
    });
    chart.subscribeCrosshairMove((event) => {
      const day = event.time as Time | undefined;
      const point = typeof day === "string" ? values.get(day) : undefined;
      if (!point || !event.point || typeof day !== "string") {
        tip.style.display = "none";
        return;
      }
      const lines: HTMLElement[] = [
        node("div", "titre", dateFr(day)),
        row(valueLabel("Valeur", css("--mm1")), montant(point.value, 0)),
        row(valueLabel("Argent investi", css("--texte-3")), montant(point.invested, 0)),
      ];
      const other = benchmarkValues.get(day);
      if (other !== undefined && benchmark) {
        lines.push(row(valueLabel(benchmark.label, css("--laiton")), montant(other, 0)));
      }
      const gap = point.value - point.invested;
      lines.push(row("Écart valeur − investi", montantSigne(gap, 0), sensPerso(gap)));
      tip.replaceChildren(...lines);
      placeTip(tip, host, event.point.x, 40);
    });
    return { chart, value, invested, benchmark: benchmarkSeries };
  }

  function valueLabel(text: string, colour: string): Node {
    const label = document.createDocumentFragment();
    label.append(dot(colour), text);
    return label;
  }

  function renderControls(): void {
    const mark = (group: HTMLElement, attribute: string, current: string) => {
      group.querySelectorAll("button").forEach((button) => {
        button.setAttribute("aria-pressed", String(button.getAttribute(attribute) === current));
      });
    };
    mark(scopes, "data-c", state.bilanScope);
    mark(ranges, "data-d", state.bilanRange);
    mark(axes, "data-a", state.bilanAxis);
    compare.value = state.bilanBenchmark;
  }

  function renderHeader(bilan: Bilan): void {
    valueLine.textContent = montant(bilan.total, 0);
    if (bilan.totalIsClose) {
      const note = node("span", "discret", ` (${closeNote(bilan)})`);
      if (bilan.unpriced) note.title = UNPRICED_WHY;
      note.style.fontSize = "14px";
      note.style.fontWeight = "400";
      valueLine.append(note);
    }
    const { gain, pct: change } = bilan.today;
    subLine.replaceChildren(
      node("span", sensPerso(gain), `${montantSigne(gain)} (${pctPerso(change)})`),
      " ",
      node("span", "discret", "aujourd'hui"),
    );
  }

  function rangeStart(last: string): string | null {
    const range: BilanRange = state.bilanRange;
    if (range === "Tout") return null;
    if (range === "YTD") return `${last.slice(0, 4)}-01-01`;
    return dayText(dayTime(last) - RANGE_DAYS[range] * DAY_MS);
  }

  function applyRange(): void {
    if (!drawn || !data) return;
    const curve = data.curve;
    const from = curve.length ? rangeStart(curve[curve.length - 1].day) : null;
    if (curve.length < 2 || from === null || from <= curve[0].day) {
      drawn.chart.timeScale().fitContent();
    } else {
      drawn.chart.timeScale().setVisibleRange({ from, to: curve[curve.length - 1].day });
    }
  }

  function renderCurve(bilan: Bilan): void {
    drawn ??= build();
    const curve = bilan.curve;
    values = new Map(curve.map((point) => [point.day, point]));
    benchmarkValues = new Map((benchmark?.points ?? []).map((point) => [point.day, point.value]));
    drawn.value.setData(curve.map((point) => ({ time: point.day, value: point.value })));
    drawn.invested.setData(curve.map((point) => ({ time: point.day, value: point.invested })));
    drawn.benchmark.setData(
      (benchmark?.points ?? []).map((point) => ({ time: point.day, value: point.value })),
    );
    applyRange();

    const last = curve[curve.length - 1];
    const lines: HTMLElement[] = [];
    const entry = (colour: string, label: string, amount: string) => {
      const item = node("span");
      item.append(dot(colour), `${label} `, node("b", "num", amount));
      return item;
    };
    if (last) {
      lines.push(entry(css("--mm1"), "Valeur", montant(last.value, 0)));
      lines.push(entry(css("--texte-3"), "Argent investi", montant(last.invested, 0)));
      const same = benchmark?.points[benchmark.points.length - 1];
      if (benchmark && same) {
        const item = entry(css("--laiton"), `Même argent placé sur ${benchmark.label}`, montant(same.value, 0));
        const gap = last.value - same.value;
        item.append(" ", node("span", `num ${sensPerso(gap)}`, `(${montantSigne(gap, 0)} pour toi)`));
        lines.push(item);
      }
    }
    legend.replaceChildren(...lines);
  }

  function renderBand(bilan: Bilan): void {
    const cells = bilan.periods.map((period) => {
      const cell = node("div");
      cell.append(
        node("div", "lib", period.label),
        node("div", `g num ${sensPerso(period.gain)}`, montantSigne(period.gain, 0)),
        node("div", `p num ${sensPerso(period.gain)}`, pctPerso(period.pct)),
      );
      return cell;
    });
    const rate = node("div", "rendement");
    rate.title = IRR_TIP;
    rate.append(
      node("div", "lib", "Rendement annuel moyen"),
      node("div", "g num", bilan.irr === undefined ? "—" : pctPerso(bilan.irr)),
      node("div", "p discret", bilan.irrNote ?? "par an depuis l'origine"),
    );
    band.replaceChildren(...cells, rate);
  }

  // Only the answer to the latest request of the agenda is drawn.
  let agendaTicket = 0;

  async function loadAgenda(): Promise<void> {
    const mine = ++agendaTicket;
    const lines = await agenda(state.bilanScope);
    if (mine !== agendaTicket) return;
    if (!lines.length) {
      coming.replaceChildren(node("li", "discret", "Rien d'annoncé dans les 30 prochains jours."));
      return;
    }
    coming.replaceChildren(
      ...lines.map((line) => {
        const name = node("button", "nom", line.name);
        name.type = "button";
        name.addEventListener("click", () => {
          if (line.kind === "EARNINGS") onOpenResults(line.isin);
          else onOpenSheet(line.isin);
        });
        const amount =
          line.amount === undefined ? "" : `${money(line.amount, line.currency)} par action`;
        const item = node("li");
        item.append(
          node("span", "num discret", dateFr(line.day)),
          name,
          node("span", "", AGENDA_KINDS[line.kind]),
          node("span", "num", amount),
        );
        return item;
      }),
    );
  }

  /** The dividends expected over twelve months, hidden whole in discreet mode. */
  function renderDividends(bilan: Bilan): void {
    const { total, months } = bilan.expectedDividends;
    dividends.hidden = total <= 0;
    dividendsTip.style.display = "none";
    dividendsTotal.textContent = `Dividendes attendus sur 12 mois : ${montant(total, 0)} (estimation)`;
    dividendsZone.hidden = estDiscret();
    const biggest = Math.max(...months.map((month) => month.amount), 0);
    dividendsBars.replaceChildren(
      ...months.map((month) => {
        const column = node("div", "col");
        const plot = node("div", "h");
        const fill = document.createElement("i");
        fill.style.height = `${biggest > 0 ? (month.amount / biggest) * 100 : 0}%`;
        plot.appendChild(fill);
        column.append(plot, node("span", "", MOIS[month.month - 1]));
        column.addEventListener("mouseenter", () => {
          dividendsTip.replaceChildren(
            node("div", "titre", MOIS[month.month - 1]),
            row("Attendu", montant(month.amount)),
          );
          const box = column.getBoundingClientRect();
          const zone = dividendsZone.getBoundingClientRect();
          placeTip(dividendsTip, dividendsZone, box.left - zone.left + box.width / 2, 0);
        });
        column.addEventListener("mouseleave", () => {
          dividendsTip.style.display = "none";
        });
        return column;
      }),
    );
  }

  function renderYears(bilan: Bilan): void {
    years.replaceChildren(
      ...bilan.years.map((value) => {
        const button = node("button", "", String(value));
        button.type = "button";
        button.setAttribute("aria-pressed", String(value === year));
        button.addEventListener("click", () => {
          if (value === year) return;
          year = value;
          refresh(false).catch(report);
        });
        return button;
      }),
    );
  }

  function renderDays(bilan: Bilan): void {
    calendar.replaceChildren();
    monthLabels.replaceChildren();
    dayTip.style.display = "none";
    const days = bilan.days;
    if (!days.length) return;
    const found = new Map(days.map((day) => [day.day, day]));
    // Weekends only appear for crypto currencies, which trade every day.
    const lines = days.some((day) => weekdayIndex(dayTime(day.day)) >= 5) ? 7 : 5;
    calendar.style.gridTemplateRows = `repeat(${lines}, 13px)`;
    const biggest = Math.max(...days.map((day) => Math.abs(day.gain)));
    const first = dayTime(days[0].day);
    const last = dayTime(days[days.length - 1].day);
    let month = -1;
    for (let time = first - weekdayIndex(first) * DAY_MS; time <= last; time += DAY_MS) {
      if (weekdayIndex(time) >= lines) continue;
      const day = found.get(dayText(time));
      if (!day) {
        calendar.appendChild(document.createElement("i"));
        continue;
      }
      const dayMonth = new Date(time).getUTCMonth();
      if (dayMonth !== month) {
        month = dayMonth;
        const label = node("span", "", MOIS[month]);
        label.style.left = `${Math.floor(calendar.children.length / lines) * CELL_STEP}px`;
        monthLabels.appendChild(label);
      }
      const cell = node("span");
      cell.style.background = tint(day.gain, biggest);
      cell.addEventListener("mouseenter", () => {
        dayTip.replaceChildren(
          node("div", "titre", dateFr(day.day)),
          row("Gain du jour", montantSigne(day.gain), sensPerso(day.gain)),
          row("Variation", pctPerso(day.pct), sensPerso(day.gain)),
        );
        const box = cell.getBoundingClientRect();
        const zone = daysZone.getBoundingClientRect();
        placeTip(dayTip, daysZone, box.left - zone.left + 7, box.top - zone.top + 7);
      });
      cell.addEventListener("mouseleave", () => {
        dayTip.style.display = "none";
      });
      calendar.appendChild(cell);
    }
  }

  function renderMonths(bilan: Bilan): void {
    monthsTitle.textContent = `Gain de chaque mois en ${year}`;
    monthTip.style.display = "none";
    const months = bilan.months;
    const biggest = Math.max(...months.map((month) => Math.abs(month.gain)), 0);
    bars.replaceChildren(
      ...months.map((month) => {
        const height = biggest > 0 ? (Math.abs(month.gain) / biggest) * 100 : 0;
        const column = node("div", "col");
        const up = node("div", "h");
        const down = node("div", "b");
        const fill = document.createElement("i");
        fill.style.height = `${height}%`;
        (month.gain >= 0 ? up : down).appendChild(fill);
        column.append(up, down);
        column.addEventListener("mouseenter", () => {
          monthTip.replaceChildren(
            node("div", "titre", `${MOIS[month.month - 1]} ${year}`),
            row("Gain", montantSigne(month.gain, 0), sensPerso(month.gain)),
            row("Variation", pctPerso(month.pct), sensPerso(month.gain)),
          );
          const box = column.getBoundingClientRect();
          const zone = monthsZone.getBoundingClientRect();
          placeTip(monthTip, monthsZone, box.left - zone.left + box.width / 2, 60);
        });
        column.addEventListener("mouseleave", () => {
          monthTip.style.display = "none";
        });
        return column;
      }),
    );
    monthNames.replaceChildren(...months.map((month) => node("span", "", MOIS[month.month - 1])));
  }

  function renderAllocation(bilan: Bilan): void {
    const axis: BilanAxis = state.bilanAxis;
    renderExposure(axis === "sector" ? bilan.inside : undefined);
    renderCountryNote(axis === "country" ? bilan : undefined);
    const groups: Group[] = bilan.allocation[axis];
    const accountColours: Record<string, string> = {
      PEA: "var(--pea)",
      CTO: "var(--cto)",
      Crypto: "var(--crypto)",
    };
    const pie = share(groups, axis === "account" ? accountColours : null);
    const { svg, parts } = drawPie(pie.slices);
    // The slice pointed, in the pie or in the list, stands out.
    const point = (at: number | null) => {
      parts.forEach((part, index) => part.classList.toggle("efface", at !== null && index !== at));
      if (at === null) splitTip.style.display = "none";
    };
    parts.forEach((part, index) => {
      const slice = pie.slices[index];
      part.addEventListener("mousemove", (event) => {
        point(index);
        splitTip.replaceChildren(
          node("div", "titre", slice.label),
          row(`${nombre(slice.pct, 0)} %`, montant(slice.value, 0)),
        );
        const box = split.getBoundingClientRect();
        const { clientX, clientY } = event as MouseEvent;
        placeTip(splitTip, split, clientX - box.left, clientY - box.top);
      });
      part.addEventListener("mouseleave", () => point(null));
    });
    splitTip.style.display = "none";
    split.replaceChildren(svg, splitTip);
    splitList.replaceChildren(
      ...groups.map((group, index) => {
        const line = node("div");
        const name = node("span");
        const swatch = node("span", "compte");
        swatch.style.background = pie.colours[index];
        name.append(swatch, group.label);
        line.append(
          name,
          node("span", "num", montant(group.value, 0)),
          node("span", "num tres-discret", `${nombre(group.pct, 0)} %`),
        );
        line.addEventListener("mouseenter", () => point(pie.sliceOf[index]));
        line.addEventListener("mouseleave", () => point(null));
        return line;
      }),
    );
  }

  /** Says what the split by country rests on. */
  function renderCountryNote(bilan: Bilan | undefined): void {
    const lines: string[] = [];
    if (bilan?.allocation.country.some((group) => group.label === "Autres pays")) {
      lines.push("« Autres pays » : la part des ETF que Trade Republic ne détaille pas par pays.");
    }
    if (bilan?.countriesEstimated.length) {
      lines.push(
        `Estimation pour ${bilan.countriesEstimated.join(", ")} : pays d'un autre ETF qui suit le même indice.`,
      );
    }
    countryNote.hidden = !lines.length;
    countryNote.textContent = lines.join(" ");
  }

  /** What is held of each company, directly and through the funds. */
  function renderExposure(inside: Inside | undefined): void {
    exposure.hidden = !inside?.companies.length;
    const cell = (text: string) => node("td", "num", text);
    const amount = (value: number) => cell(value > 0 ? montant(value, 0) : "—");
    companies.replaceChildren(
      ...(inside?.companies ?? []).map((company) => {
        const line = node("tr");
        line.append(
          node("td", "", company.name),
          amount(company.direct),
          amount(company.viaFunds),
          amount(company.total),
          cell(`${nombre(company.pct)} %`),
          node("td", "g recouvrement", company.lines ? `dans ${company.lines} de tes lignes` : ""),
        );
        return line;
      }),
    );
  }

  /** One value of an indicator, with the dates under it when it has some. */
  function figure(text: string, detail = ""): HTMLElement {
    const cell = node("td", "num", text);
    if (detail) cell.appendChild(node("div", "tres-discret", detail));
    return cell;
  }

  function renderIndicators(year: RiskStats, all: RiskStats): void {
    const share = (value: number | undefined) =>
      value === undefined ? "—" : `${nombre(value)} %`;
    const plain = (value: number | undefined) => (value === undefined ? "—" : nombre(value));
    const fall = ({ drawdown }: RiskStats) =>
      drawdown
        ? figure(
            pct(drawdown.pct),
            `du ${dateFr(drawdown.peak)} au ${dateFr(drawdown.trough)}, ${
              drawdown.recovered ? `revenu le ${dateFr(drawdown.recovered)}` : "pas encore revenu"
            }`,
          )
        : figure("—");
    const day = (found: RiskStats["worst"]) =>
      found ? figure(pct(found.pct), dateFr(found.day)) : figure("—");
    const beta = year.beta === undefined ? "" : nombre(year.beta);
    const rows: [string, string, (stats: RiskStats) => HTMLElement][] = [
      [
        "Volatilité annuelle",
        "De combien ton portefeuille varie, en moyenne, sur un an.",
        (stats) => figure(share(stats.volatility)),
      ],
      ["Pire baisse", "La plus forte chute que tu as traversée.", fall],
      [
        "Bêta face au MSCI World",
        beta && `${beta} : quand le marché mondial fait 1 %, ton portefeuille fait ${beta} % en moyenne.`,
        (stats) => figure(plain(stats.beta)),
      ],
      ["Corrélation au MSCI World", "", (stats) => figure(plain(stats.correlation))],
      ["Pire journée", "", (stats) => day(stats.worst)],
      ["Meilleure journée", "", (stats) => day(stats.best)],
    ];
    indicators.replaceChildren(
      ...rows.map(([label, help, value]) => {
        const name = node("td", "", label);
        if (help) name.appendChild(node("div", "tres-discret", help));
        const line = node("tr");
        line.append(name, value(year), value(all));
        return line;
      }),
    );
  }

  function renderCorrelations(names: string[], values: (number | null)[][]): void {
    correlationsTip.style.display = "none";
    correlationsText.replaceChildren(
      ...correlationPhrases(names, values).flatMap(({ text, pairs }) => {
        const sentence = node("p", "", text);
        if (!pairs.length) return [sentence];
        const list = node("ul");
        list.append(...pairs.map((pair) => node("li", "", pair)));
        return [sentence, list];
      }),
    );
    const head = node("tr");
    head.append(node("th"), ...names.map((_, index) => node("th", "num", String(index + 1))));
    correlations.replaceChildren(
      head,
      ...names.map((name, row_) => {
        const line = node("tr");
        const title = node("th", "nom", `${row_ + 1}. ${name}`);
        title.title = name;
        line.append(
          title,
          ...names.map((other, column) => {
            const value = values[row_][column];
            const cell = node("td", value === null ? "inconnue" : "");
            if (value !== null) cell.style.background = correlationColour(value);
            cell.addEventListener("mouseenter", () => {
              correlationsTip.replaceChildren(
                node("div", "titre", name === other ? name : `${name} · ${other}`),
                value === null
                  ? node("div", "", "Moins de 60 jours communs")
                  : row("Corrélation", nombre(value)),
              );
              const box = cell.getBoundingClientRect();
              const zone = correlationsZone.getBoundingClientRect();
              placeTip(correlationsTip, correlationsZone, box.left - zone.left + box.width / 2, box.top - zone.top + box.height / 2);
            });
            cell.addEventListener("mouseleave", () => {
              correlationsTip.style.display = "none";
            });
            return cell;
          }),
        );
        return line;
      }),
    );
  }

  function renderRisk(bilan: Bilan): void {
    const risk = bilan.risk;
    riskMissing.hidden = !!risk;
    riskBody.hidden = !risk;
    if (!risk) return;
    renderIndicators(risk.year, risk.all);

    riskLines.replaceChildren(
      ...risk.lines.map((line) => {
        const tr = node("tr", "clic");
        tr.append(
          node("td", "", line.name),
          node("td", "num", `${nombre(line.weightPct)} %`),
          node("td", "num", line.volatility === undefined ? "—" : `${nombre(line.volatility)} %`),
          node("td", "num", line.beta === undefined ? "—" : nombre(line.beta)),
          node("td", "num", line.contributionPct === undefined ? "—" : `${nombre(line.contributionPct)} %`),
        );
        tr.tabIndex = 0;
        tr.addEventListener("click", () => onOpenSheet(line.isin));
        tr.addEventListener("keydown", (event) => {
          if (event.key === "Enter") onOpenSheet(line.isin);
        });
        return tr;
      }),
    );
    renderCorrelations(risk.correlations.names, risk.correlations.values);
  }

  /** The amounts are masked in discreet mode; the percentage is not. */
  function renderCosts(bilan: Bilan): void {
    const money = (value: number) => montant(value);
    costsYear.textContent = String(year);
    costsBody.replaceChildren(
      ...costRows(bilan.costs, money).map((cost) => {
        const line = node("tr", cost.total ? "total" : "");
        const name = node("td", "", cost.label);
        if (cost.note) name.appendChild(node("div", "tres-discret", cost.note));
        line.append(
          name,
          ...cost.values.map(({ text, note }) => {
            const cell = node("td", "num", text);
            if (note) cell.appendChild(node("div", "tres-discret", note));
            return cell;
          }),
        );
        return line;
      }),
    );
    costsSentences.replaceChildren(...costSentences(bilan.costs, money).map((sentence) => node("p", "", sentence)));
  }

  function renderPositions(bilan: Bilan): void {
    const heads: [string, string][] = [
      ["Titre", ""],
      ["Compte", "g"],
      ["Quantité", ""],
      ["Prix de revient", ""],
      ["Cours", ""],
      ["Valeur", ""],
      ["Poids", ""],
      ["Gain latent", ""],
      ["Dividendes reçus", ""],
      [`Gain ${year}`, ""],
      [`Part du gain ${year}`, "contrib"],
    ];
    positionsHead.replaceChildren(...heads.map(([text, className]) => node("th", className, text)));
    positionsHelp.textContent = `Clique sur une ligne pour ouvrir la fiche du titre. La barre montre la part de chaque titre dans le gain de ${year}.`;

    const accountColours: Record<AccountKind, string> = {
      PEA: css("--pea"),
      CTO: css("--cto"),
      CRYPTO: css("--crypto"),
    };
    const sum = bilan.positions.reduce((total, line) => total + Math.abs(line.yearGain), 0);
    const bar = (gain: number) => {
      const part = sum > 0 ? (gain / sum) * 50 : 0;
      const fill = document.createElement("i");
      if (gain >= 0) {
        fill.style.cssText = `left:50%;width:${part}%;background:var(--hausse);border-radius:0 3px 3px 0`;
      } else {
        fill.style.cssText = `right:50%;width:${-part}%;background:var(--baisse);border-radius:3px 0 0 3px`;
      }
      const track = node("div");
      track.appendChild(fill);
      const cell = node("td", "contrib");
      cell.appendChild(track);
      return cell;
    };
    const cell = (text: string, className = "num") => node("td", className, text);
    const line = (position: BilanPosition) => {
      const sold = position.soldOn !== undefined;
      const tr = node("tr", sold ? "clic vendu" : "clic");
      const name = node("td", "", position.name);
      if (position.soldOn) {
        name.append(" ", node("span", "badge", `Vendu le ${dateFr(position.soldOn)}`));
      }
      const account = node("td", "g");
      const swatch = node("span", "compte");
      swatch.style.background = accountColours[position.account];
      account.append(swatch, nomCompte(position.account));
      const latent = cell("", sold || position.unpriced ? "num" : `num ${sensPerso(position.latent)}`);
      if (sold || position.unpriced) latent.textContent = "—";
      else {
        latent.append(montantSigne(position.latent, 0));
        if (position.latentPct !== undefined) {
          latent.append(" ", node("span", "tres-discret", pctPerso(position.latentPct)));
        }
      }
      tr.append(
        name,
        account,
        cell(qte(position.qty)),
        cell(sold ? "—" : nombre(position.pru)),
        cell(sold || position.price === undefined ? "—" : nombre(position.price)),
        cell(sold || position.unpriced ? "—" : montant(position.value, 0)),
        cell(sold ? "—" : `${nombre(position.weightPct)} %`),
        latent,
        cell(position.dividends > 0 ? montant(position.dividends) : "—"),
        cell(montantSigne(position.yearGain, 0), `num ${sensPerso(position.yearGain)}`),
        bar(position.yearGain),
      );
      tr.tabIndex = 0;
      tr.addEventListener("click", () => onOpenSheet(position.isin));
      simulationMenu(tr, position.isin, position.qty > 0, name, position.account);
      tr.addEventListener("keydown", (event) => {
        if (event.key === "Enter") onOpenSheet(position.isin);
      });
      return tr;
    };
    positions.replaceChildren(...bilan.positions.map(line));
  }

  function renderAll(bilan: Bilan): void {
    renderControls();
    renderHeader(bilan);
    renderCurve(bilan);
    renderBand(bilan);
    renderDividends(bilan);
    renderYears(bilan);
    renderDays(bilan);
    renderMonths(bilan);
    renderAllocation(bilan);
    renderRisk(bilan);
    renderCosts(bilan);
    renderPositions(bilan);
  }

  const report = (error: unknown) => console.error(error);

  /** One line: what the exchange rate alone did to the American shares. */
  function renderDollar(): void {
    dollar.hidden = !dollarData;
    if (!dollarData) return;
    const { effect } = dollarData;
    const amount = node("b", `num ${sensPerso(effect)}`, estDiscret() ? MASQUE : montantSigne(effect));
    dollar.replaceChildren("Le dollar, sur un an : ", amount, " sur tes actions américaines");
  }
  onDiscret(renderDollar);

  async function loadDollar(scope: Scope): Promise<void> {
    const found = await dollarEffect(scope);
    if (scope !== state.bilanScope) return;
    dollarData = found;
    renderDollar();
  }
  const currentYear = () => Number(parisDay(Date.now() / 1000).slice(0, 4));

  /** Asks the core again. The index is asked again only when `full` or when it changed. */
  async function refresh(full = true): Promise<void> {
    const mine = ++ticket;
    const scope: Scope = state.bilanScope;
    const wanted = year ?? currentYear();
    let result = await bilanGet(scope, wanted);
    if (mine !== ticket) return;
    year = wanted;
    // The current year may hold no operation yet: show the latest year that does.
    if (result.years.length && !result.years.includes(wanted)) {
      year = result.years[result.years.length - 1];
      result = await bilanGet(scope, year);
      if (mine !== ticket) return;
    }
    data = result;
    // The prices do not change the dates.
    if (full) loadAgenda().catch(report);
    if (full) loadDollar(scope).catch(report);
    if (full) fees.refresh(scope).catch(report);
    if (full) showTarget();
    const key = `${brokerNow()}|${scope}|${state.bilanBenchmark}`;
    if (state.bilanBenchmark === "NONE" || benchmarkKey !== key) {
      benchmark = null;
      benchmarkKey = "";
    }
    renderAll(result);
    if (state.bilanBenchmark === "NONE" || (!full && benchmarkKey === key)) return;
    try {
      const curve = await benchmarkCurve(scope, state.bilanBenchmark);
      if (mine !== ticket) return;
      benchmark = curve;
      benchmarkKey = key;
    } catch (error) {
      // Recorded by the core, and shown by the status indicator.
      console.error(error);
      // Not asked again at every price, only at the next full refresh.
      benchmark = null;
      benchmarkKey = key;
      return;
    }
    renderCurve(result);
  }

  scopes.addEventListener("click", (event) => {
    const button = (event.target as Element).closest("button");
    if (!button) return;
    remember("bilanScope", button.dataset.c as Scope);
    renderControls();
    refresh(true).catch(report);
  });
  ranges.addEventListener("click", (event) => {
    const button = (event.target as Element).closest("button");
    const range = BILAN_RANGES.find((value) => value === button?.dataset.d);
    if (!range) return;
    remember("bilanRange", range);
    renderControls();
    applyRange();
  });
  axes.addEventListener("click", (event) => {
    const button = (event.target as Element).closest("button");
    const axis = BILAN_AXES.find((value) => value === button?.dataset.a);
    if (!axis) return;
    remember("bilanAxis", axis);
    renderControls();
    if (data) renderAllocation(data);
    showTarget();
  });
  compare.addEventListener("change", () => {
    const choice = BILAN_BENCHMARKS.find((value) => value === compare.value) as BilanBenchmark;
    remember("bilanBenchmark", choice);
    refresh(true).catch(report);
  });
  renderControls();

  return {
    refresh,
    /** Dates of an instrument arrived. */
    agendaUpdated: () => loadAgenda().catch(report),
    /** The theme changed: the curve is built again with its colours. */
    retheme(): void {
      drawn?.chart.remove();
      drawn = null;
      if (data) renderAll(data);
    },
    /** Reads the brief of today again. */
    loadBrief: () => brief.load(),
    aiRunning: brief.running,
  };
}
