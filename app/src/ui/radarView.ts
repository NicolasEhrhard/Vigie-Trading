// « Radar » (PLAN-5 § 5.4): public rates, the euro against the dollar and the calendar. The
// cache is shown first; a feed is asked only once turned on. Nothing here depends on what is
// held, but the facultative sensitivity and the dates of the followed companies.
import {
  agenda,
  calendarClear,
  calendarGet,
  calendarImport,
  errorText,
  macroGet,
  macroRefresh,
  macroSensitivity,
  openLink,
  settingsGet,
  settingsSet,
  type AgendaLine,
  type CalendarView,
  type MacroCurve,
  type MacroPoint,
  type MacroRange,
  type MacroSeries,
  type MacroSpread,
  type RadarData,
} from "../api";
import { css, dateFr, estDiscret, MASQUE, MOIS, nombre, onDiscret, parisDay, signe } from "../format";
import { button, champ, choix, confirmer, dialogue, node } from "./outils";

const SVG = "http://www.w3.org/2000/svg";
const RANGES: [MacroRange, string][] = [
  ["1m", "1 mois"],
  ["3m", "3 mois"],
  ["1y", "1 an"],
];
const EVENT_KINDS: Record<string, string> = {
  CPI: "Inflation (CPI)",
  EMPLOYMENT: "Emploi",
  FOMC: "Réserve fédérale",
  ECB: "BCE",
  HICP: "Inflation (IPCH)",
  UNEMPLOYMENT: "Chômage",
  OTHER: "Autre",
};
const COMPANY_KINDS: Record<string, string> = {
  EARNINGS: "Résultats",
  DIVIDEND_EX: "Détachement du dividende",
  DIVIDEND_PAID: "Versement du dividende",
  AGM: "Assemblée générale",
};
/** Official pages; no figure of theirs is collected (see docs/sources-etape5.md). */
const LINKS = {
  taux: [
    ["Trésor américain", "https://home.treasury.gov/resource-center/data-chart-center/interest-rates"],
    ["BCE, taux longs", "https://data.ecb.europa.eu/data/datasets/IRS"],
    ["Banque de France", "https://www.banque-france.fr/fr/statistiques/taux-et-cours"],
  ],
  devises: [
    ["Pétrole Brent (EIA)", "https://www.eia.gov/opendata/browser/petroleum/pri/spt?data=value&facets=series&frequency=daily&series=RBRTE%3B"],
    ["Or (LBMA)", "https://www.lbma.org.uk/prices-and-data/lbma-precious-metal-prices"],
  ],
  risque: [
    ["VIX (Cboe)", "https://www.cboe.com/tradable_products/vix/vix_historical_data"],
    ["Crédit à haut rendement (FRED, ICE BofA)", "https://fred.stlouisfed.org/series/BAMLH0A0HYM2"],
  ],
  calendrier: [
    ["Fed (FOMC)", "https://www.federalreserve.gov/monetarypolicy/fomccalendars.htm"],
    ["BCE", "https://www.ecb.europa.eu/press/calendars/mgcgc/html/index.en.html"],
    ["BLS (inflation, emploi US)", "https://www.bls.gov/schedule/"],
    ["Eurostat", "https://ec.europa.eu/eurostat/news/euro-indicators/release-calendar"],
  ],
} as const;

const report = (error: unknown) => console.error(error);

/** A period as read: a day, or a month for a monthly series. */
export function periodLabel(period: string): string {
  if (period.length > 7) return dateFr(period);
  const [year, month] = period.split("-").map(Number);
  return `${MOIS[month - 1]} ${year}`;
}

export function seriesValue(series: MacroSeries, value: number): string {
  return series.unit === "PERCENT" ? `${nombre(value)} %` : `${value.toLocaleString("fr-FR", { minimumFractionDigits: 4, maximumFractionDigits: 4 })} $`;
}

export function seriesChange(series: MacroSeries): string {
  const change = series.reading?.change;
  if (!change) return "variation non mesurable";
  const size = change.basisPoints ? `${nombre(Math.round(Math.abs(change.value)), 0)} pb` : `${nombre(Math.abs(change.value))} %`;
  return `${signe(change.value)}${size} depuis ${periodLabel(series.reading!.reference!.period)}`;
}

/** A small curve, broken where something is missing; with a zero line for differences. */
export function miniCurve(points: MacroPoint[], zero = false): SVGSVGElement | null {
  if (points.length < 2) return null;
  const [width, height] = [200, 40];
  const times = points.map((point) => Date.parse(point.period.length > 7 ? point.period : `${point.period}-28`));
  const values = points.map((point) => point.value).concat(zero ? [0] : []);
  const [low, high] = [Math.min(...values), Math.max(...values)];
  const x = (index: number) => (times[points.length - 1] === times[0] ? 0 : ((times[index] - times[0]) / (times[points.length - 1] - times[0])) * width);
  const y = (value: number) => (high === low ? height / 2 : height - 2 - ((value - low) / (high - low)) * (height - 4));
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
  svg.setAttribute("preserveAspectRatio", "none");
  svg.setAttribute("class", "radar-courbe");
  svg.setAttribute("aria-hidden", "true");
  const line = (attributes: Record<string, string>) => {
    const path = document.createElementNS(SVG, "path");
    for (const [name, value] of Object.entries(attributes)) path.setAttribute(name, value);
    svg.append(path);
  };
  if (zero) line({ d: `M0 ${y(0)}H${width}`, stroke: css("--trait"), fill: "none" });
  const d = points.map((point, index) => `${index === 0 || point.gap ? "M" : "L"}${x(index).toFixed(1)} ${y(point.value).toFixed(1)}`).join(" ");
  line({ d, stroke: css("--laiton"), fill: "none", "stroke-width": "1.5", "vector-effect": "non-scaling-stroke" });
  return svg;
}

/** The yield curve of the last date over the one at the start of the range. */
function yieldCurve(now: MacroCurve, before?: MacroCurve): HTMLElement {
  const box = node("div", "radar-rendements");
  const [width, height, left, bottom] = [640, 200, 40, 24];
  const all = [...now.points, ...(before?.points ?? [])];
  const [low, high] = [Math.min(...all.map((p) => p.value)), Math.max(...all.map((p) => p.value))];
  // Maturities spread by their logarithm, or the short ones would all overlap.
  const at = (years: number) => Math.log(years * 12);
  const [first, last] = [at(Math.min(...all.map((p) => p.years))), at(Math.max(...all.map((p) => p.years)))];
  const x = (years: number) => left + (last === first ? 0 : ((at(years) - first) / (last - first)) * (width - left - 12));
  const y = (value: number) => (high === low ? height / 2 : 10 + ((high - value) / (high - low)) * (height - bottom - 16));
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
  svg.setAttribute("role", "img");
  svg.setAttribute("aria-label", `Courbe des taux américains au ${dateFr(now.day)} : ${now.points.map((p) => `${p.label} ${nombre(p.value)} %`).join(", ")}`);
  const add = (tag: string, attributes: Record<string, string | number>, text?: string) => {
    const element = document.createElementNS(SVG, tag);
    for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, String(value));
    if (text) element.textContent = text;
    svg.append(element);
  };
  for (const value of [low, high]) add("text", { x: 0, y: y(value) + 4 }, `${nombre(value)} %`);
  const path = (curve: MacroCurve) => curve.points.map((p, i) => `${i ? "L" : "M"}${x(p.years).toFixed(1)} ${y(p.value).toFixed(1)}`).join(" ");
  if (before && before.day !== now.day) add("path", { d: path(before), fill: "none", stroke: css("--texte-2"), "stroke-dasharray": "4 4" });
  add("path", { d: path(now), fill: "none", stroke: css("--laiton"), "stroke-width": 2 });
  for (const point of now.points) add("circle", { cx: x(point.years), cy: y(point.value), r: 3, fill: css("--laiton") });
  for (const point of now.points) {
    if (![0.25, 1, 2, 5, 10, 30].includes(point.years)) continue;
    add("text", { x: x(point.years), y: height - 6, "text-anchor": "middle" }, point.label.replace("US ", ""));
  }
  const legend = before && before.day !== now.day ? `Trait plein : ${dateFr(now.day)} · pointillé : ${dateFr(before.day)}.` : `${dateFr(now.day)}.`;
  box.append(svg, node("p", "aide", `${legend} Maturités connues ce jour-là, sans interpolation.`));
  return box;
}

function links(list: readonly (readonly [string, string])[]): HTMLElement {
  const block = node("p", "radar-liens");
  block.append(node("span", "discret", "Sources officielles : "));
  list.forEach(([label, url], index) => {
    if (index) block.append(" · ");
    block.append(button(label, () => void openLink(url).catch(report), "lien"));
  });
  return block;
}

export function createRadarView(page: HTMLElement, openSheet: (isin: string) => void) {
  let range: MacroRange = "3m";
  let data: RadarData | null = null;
  let calendar: CalendarView | null = null;
  let companies: AgendaLine[] = [];
  let ticket = 0;
  let refreshing = false;
  const shown = { US: true, EA: true, COMPANY: true };
  const closed = new Set<string>();
  let sensitivity: HTMLElement | null = null;

  function section(key: string, title: string, ...content: (Node | null)[]): HTMLElement {
    const block = node("details", "radar-section");
    block.open = !closed.has(key);
    block.addEventListener("toggle", () => (block.open ? closed.delete(key) : closed.add(key)));
    block.append(node("summary", "", title), ...content.filter((one): one is Node => one !== null));
    return block;
  }

  function tile(series: MacroSeries): HTMLElement {
    const block = node("div", "radar-tuile");
    block.append(node("div", "discret", series.label));
    const reading = series.reading;
    if (!reading) {
      const feed = data?.feeds.find((one) => one.source === series.source);
      block.append(node("p", "vide", feed?.enabled ? "Pas encore de chiffre." : "Flux non activé."));
      return block;
    }
    block.append(node("div", "grand num", seriesValue(series, reading.last.value)));
    block.append(node("div", "num", seriesChange(series)));
    const curve = miniCurve(reading.points);
    if (curve) block.append(curve);
    const source = series.source === "ECB" ? "BCE" : "Trésor américain";
    const dated = node("div", "tres-discret", `${periodLabel(reading.last.period)} · ${source} · ${series.frequency === "DAILY" ? "quotidien" : "mensuel"}`);
    block.append(dated);
    if (reading.points.some((point) => point.gap)) block.append(node("div", "tres-discret", "Des périodes manquent : la courbe s'interrompt."));
    if (reading.stale) block.append(node("div", "baisse", `Plus de ${series.staleDays} jours sans nouveau chiffre.`));
    const limit = button(`Signaler après ${series.staleDays} j`, () => askStale(series), "lien");
    block.append(limit);
    return block;
  }

  function askStale(series: MacroSeries): void {
    const input = node("input");
    input.type = "number";
    input.min = "1";
    input.max = "400";
    input.value = String(series.staleDays);
    const opened = dialogue("Fraîcheur", (close) => [
      button("Annuler", close),
      button("Enregistrer", () => {
        const days = Math.round(Number(input.value));
        if (days < 1 || days > 400) return;
        close();
        settingsSet(`macro.stale.${series.id}`, String(days)).then(load).catch(report);
      }, "bouton principal"),
    ]);
    opened.body.append(node("p", "aide", `${series.label} : signaler un retard après ce nombre de jours civils.`), champ("Jours", input).box);
  }

  function spreadTile(label: string, spread: MacroSpread | undefined, note: string): HTMLElement | null {
    if (!spread) return null;
    const block = node("div", "radar-tuile");
    block.append(node("div", "discret", label));
    block.append(node("div", "grand num", `${signe(spread.bp)}${nombre(Math.round(Math.abs(spread.bp)), 0)} pb`));
    const from = new Date(Date.now() - { "1m": 31, "3m": 92, "1y": 366 }[range] * 86_400_000).toISOString().slice(0, 7);
    const curve = miniCurve(spread.points.filter((point) => point.period >= from), true);
    if (curve) block.append(curve);
    block.append(node("div", "tres-discret", `${periodLabel(spread.period)} · ${note}`));
    return block;
  }

  function feedsBlock(found: RadarData): HTMLElement {
    const block = node("div", "radar-flux");
    const destinations: Record<string, string> = {
      "macro.treasury": "home.treasury.gov (Trésor américain)",
      "macro.ecb": "data-api.ecb.europa.eu (BCE)",
    };
    for (const [setting, host] of Object.entries(destinations)) {
      const feeds = found.feeds.filter((feed) => feed.setting === setting);
      const label = node("label", "scenario-case");
      const box = node("input");
      box.type = "checkbox";
      box.checked = feeds.some((feed) => feed.enabled);
      box.addEventListener("change", () => {
        settingsSet(setting, box.checked ? "1" : "0")
          .then(async () => {
            await load();
            if (box.checked) await refresh(false);
          })
          .catch(report);
      });
      label.append(box, ` Demander les chiffres à ${host}`);
      const lines = node("div", "tres-discret");
      for (const feed of feeds) {
        const status = feed.status;
        if (!status) continue;
        const success = status.lastSuccess ? `dernière réussite le ${dateFr(parisDay(status.lastSuccess))}` : "jamais réussi";
        const problem = status.code === "OK" ? "" : status.code === "EMPTY" ? " · rien de nouveau" : ` · dernier essai en échec (${status.code})`;
        lines.append(node("div", "", `${feed.label} : ${success}${problem}`));
      }
      block.append(label, lines);
    }
    block.append(node("p", "aide", "Ces requêtes ne contiennent rien de tes titres ni de ton compte. Sans activation, aucun appel."));
    return block;
  }

  async function measureSensitivity(): Promise<void> {
    const found = await macroSensitivity();
    const box = node("div");
    if (!found.found) {
      box.append(node("p", "vide", `Pas assez de semaines communes : ${found.pairs ?? 0}, il en faut 40.`));
    } else {
      const one = found.found;
      const slope = (value: number) => (estDiscret() ? MASQUE : `${signe(value)}${nombre(Math.abs(value))} point`);
      box.append(
        node("p", "num", `Pour +100 pb du 10 ans américain dans la semaine : ${slope(one.slope)} de rendement du portefeuille en moyenne. Corrélation ${estDiscret() ? MASQUE : nombre(one.correlation)}.`),
        node("p", "aide", `${one.pairs} semaines, du ${dateFr(one.from)} au ${dateFr(one.to)}. Description du passé : ni une cause, ni une prévision.`),
      );
      if (one.unstable) box.append(node("p", "baisse", "Instable : sur les 26 dernières semaines la relation va dans l'autre sens."));
      else if (Math.abs(one.correlation) < 0.3) box.append(node("p", "aide", "Lien faible : les semaines s'écartent beaucoup de cette pente."));
    }
    sensitivity = box;
    draw();
  }

  function calendarBlock(found: CalendarView): Node[] {
    const parts: Node[] = [];
    const filters = node("div", "attentes-actions");
    for (const [key, label] of [["US", "États-Unis"], ["EA", "Zone euro"], ["COMPANY", "Mes entreprises"]] as const) {
      const toggle = node("label", "scenario-case");
      const box = node("input");
      box.type = "checkbox";
      box.checked = shown[key];
      box.addEventListener("change", () => {
        shown[key] = box.checked;
        draw();
      });
      toggle.append(box, ` ${label}`);
      filters.append(toggle);
    }
    filters.append(button("Importer un calendrier", askImport));
    if (Object.keys(found.coverage).length) {
      filters.append(
        button("Effacer l'importé", () => {
          void confirmer("Effacer le calendrier", "Tous les événements importés seront effacés.", "Effacer").then((yes) => {
            if (yes) calendarClear().then(load).catch(report);
          });
        }),
      );
    }
    parts.push(filters);
    // What is not known is said, never shown as « nothing ».
    for (const [zone, label] of [["US", "États-Unis"], ["EA", "Zone euro"]] as const) {
      if (!shown[zone]) continue;
      const until = found.coverage[zone];
      if (!until) parts.push(node("p", "aide", `${label} : aucun calendrier importé, les dates ne sont pas connues.`));
      else if (until < found.to) parts.push(node("p", "aide", `${label} : calendrier à actualiser, il s'arrête au ${dateFr(until)}.`));
    }

    interface Row { day: string; time: string; title: string; detail: string; cancelled: boolean; open?: () => void }
    const paris = new Intl.DateTimeFormat("fr-FR", { timeZone: "Europe/Paris", hour: "2-digit", minute: "2-digit" });
    const rows: Row[] = [];
    for (const event of found.events) {
      if (event.zone !== "OTHER" && !shown[event.zone]) continue;
      const local =
        event.instant !== undefined && event.timezone
          ? `${new Intl.DateTimeFormat("fr-FR", { timeZone: event.timezone, hour: "2-digit", minute: "2-digit" }).format(event.instant * 1000)} à ${event.timezone}, le ${dateFr(event.localDate)}`
          : `date du ${dateFr(event.localDate)} chez la source`;
      const state = event.state === "CANCELLED" ? "Annulé · " : event.state === "MOVED" ? "Déplacé · " : "";
      rows.push({
        day: event.instant !== undefined ? parisDay(event.instant) : event.localDate,
        time: event.instant !== undefined ? paris.format(event.instant * 1000) : "Heure à confirmer",
        title: `${state}${event.title}`,
        detail: `${EVENT_KINDS[event.kind] ?? "Autre"} · ${local}`,
        cancelled: event.state === "CANCELLED",
        open: event.url ? () => void openLink(event.url!).catch(report) : undefined,
      });
    }
    if (shown.COMPANY) {
      for (const line of companies) {
        if (line.day < found.from || line.day > found.to) continue;
        rows.push({ day: line.day, time: "Heure à confirmer", title: line.name, detail: COMPANY_KINDS[line.kind] ?? "Autre", cancelled: false, open: () => openSheet(line.isin) });
      }
    }
    rows.sort((a, b) => a.day.localeCompare(b.day) || a.time.localeCompare(b.time));
    if (!rows.length) {
      parts.push(node("p", "vide", `Rien de connu du ${dateFr(found.from)} au ${dateFr(found.to)} dans ce qui est affiché.`));
    } else {
      const list = node("ul", "radar-agenda");
      for (const row of rows) {
        const item = node("li", row.cancelled ? "annule" : "");
        const name = row.open ? button(row.title, row.open, "lien") : node("span", "", row.title);
        item.append(node("span", "num discret", dateFr(row.day)), node("span", "num discret", row.time), name, node("span", "tres-discret", row.detail));
        list.append(item);
      }
      parts.push(list);
    }
    parts.push(node("p", "aide", "Heures de Paris. Un calendrier ne dit rien des chiffres attendus."));
    return parts;
  }

  function askImport(): void {
    const file = node("input");
    file.type = "file";
    file.accept = ".csv,.ics,text/csv,text/calendar";
    const zone = choix([["US", "États-Unis"], ["EA", "Zone euro"]] as const);
    const out = node("div");
    let text = "";
    const apply = button("Importer", () => {
      calendarImport(text, zone.value, true)
        .then(() => {
          opened.close();
          return load();
        })
        .catch((error) => out.replaceChildren(node("p", "baisse", errorText(error))));
    }, "bouton principal");
    apply.disabled = true;
    const preview = async () => {
      apply.disabled = true;
      out.replaceChildren();
      const chosen = file.files?.[0];
      if (!chosen) return;
      try {
        text = await chosen.text();
        const found = await calendarImport(text, zone.value, false);
        out.append(node("p", "", `${found.read} événement(s) lus : ${found.added} nouveaux, ${found.moved} déplacés, ${found.cancelled} annulés, ${found.unchanged} inchangés.`));
        if (found.rejected.length) {
          const list = node("ul", "liste-simple");
          list.append(...found.rejected.slice(0, 20).map((why) => node("li", "baisse", why)));
          out.append(list);
        }
        apply.disabled = found.read === 0;
      } catch (error) {
        out.append(node("p", "baisse", errorText(error)));
      }
    };
    file.addEventListener("change", () => void preview());
    zone.addEventListener("change", () => void preview());
    const opened = dialogue("Importer un calendrier", (close) => [button("Annuler", close), apply]);
    opened.body.append(
      node("p", "aide", "Fichier ICS d'un institut, ou CSV « date;time;timezone;zone;kind;title;url ». Rien n'est exécuté et aucun lien du fichier n'est suivi."),
      champ("Fichier", file).box,
      champ("Zone d'un fichier ICS", zone).box,
      out,
    );
  }

  function draw(): void {
    if (!data || !calendar) return;
    const found = data;
    const head = node("section", "tete-miroir");
    const segments = node("div", "segments");
    for (const [key, label] of RANGES) {
      const choice = button(label, () => {
        range = key;
        settingsSet("radar.range", key).then(load).catch(report);
      }, "");
      choice.setAttribute("aria-pressed", String(key === range));
      segments.append(choice);
    }
    head.append(node("h1", "", "Radar"), segments);
    const update = button(refreshing ? "Actualisation…" : "Actualiser", () => void refresh(true).catch(report));
    update.disabled = refreshing || !found.feeds.some((feed) => feed.enabled);
    head.append(update);

    const of = (id: string) => tile(found.series.find((series) => series.id === id)!);
    const tiles = (...list: (HTMLElement | null)[]) => {
      const grid = node("div", "radar-tuiles");
      grid.append(...list.filter((one): one is HTMLElement => one !== null));
      return grid;
    };
    const measure = button("Mesurer la sensibilité de mon portefeuille", () => void measureSensitivity().catch(report));
    const rates = section(
      "taux",
      "Taux",
      tiles(
        of("US_2Y"),
        of("US_10Y"),
        spreadTile("Pente US · 10 ans moins 2 ans", found.slope, "même jour"),
        of("FR10Y"),
        of("DE10Y"),
        spreadTile("France moins Allemagne · 10 ans", found.franceGermany, "dernier mois commun, pas l'écart du jour"),
      ),
      found.curve ? yieldCurve(found.curve, found.curveBefore) : null,
      measure,
      sensitivity,
      links(LINKS.taux),
    );
    const rest = node("p", "aide", "Aucun flux branché pour le Brent et l'or : droits ou clé à vérifier. Les liens ouvrent la source.");
    page.replaceChildren(
      head,
      node("p", "aide", "Contexte de marché, indépendant de tes titres. Chaque chiffre porte sa date et sa source."),
      feedsBlock(found),
      rates,
      section("devises", "Devises et matières premières", tiles(of("EURUSD")), rest, links(LINKS.devises)),
      section("risque", "Volatilité et crédit", node("p", "aide", "Aucun flux branché : les droits de ces séries ne sont pas établis pour une application distribuée."), links(LINKS.risque)),
      section("calendrier", "Calendrier · 30 jours", ...calendarBlock(calendar), links(LINKS.calendrier)),
    );
  }

  async function load(): Promise<void> {
    const mine = ++ticket;
    const [found, dates] = await Promise.all([macroGet(range), calendarGet()]);
    if (mine !== ticket) return;
    data = found;
    calendar = dates;
    draw();
    // The dates of the companies stay usable when the rest fails, and the other way round.
    agenda("ALL")
      .then((lines) => {
        if (mine !== ticket) return;
        companies = lines;
        draw();
      })
      .catch(report);
  }

  async function refresh(asked: boolean): Promise<void> {
    if (refreshing) return;
    refreshing = true;
    draw();
    try {
      await macroRefresh(asked);
    } finally {
      refreshing = false;
      await load();
    }
  }

  onDiscret(() => {
    sensitivity = null;
    draw();
  });

  return {
    /** Cache first, then whatever is due. */
    async show(): Promise<void> {
      const saved = await settingsGet("radar.range");
      if (saved === "1m" || saved === "1y") range = saved;
      await load();
      if (data?.feeds.some((feed) => feed.enabled)) await refresh(false);
    },
    retheme: draw,
  };
}
