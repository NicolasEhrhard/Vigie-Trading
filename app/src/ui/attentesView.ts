// « Attentes et résultats » in the sheet of a company (PLAN-5 § 5.1 and 5.2). The figures of
// companies stay visible in discreet mode; the estimates of the user are hidden.
import {
  errorText,
  expectationsAdd,
  expectationsArchive,
  expectationsDelete,
  expectationsGet,
  expectationsImport,
  guidanceAdd,
  guidanceRemove,
  openLink,
  type Basis,
  type Dossier,
  type DossierPeriod,
  type DossierRow,
  type FigureEntry,
  type KnownFigure,
  type Metric,
  type Moved,
  type Outlook,
  type PeriodKind,
  type Provenance,
} from "../api";
import { css, dateFr, estDiscret, MASQUE, nombre, onDiscret, parisDay } from "../format";
import {
  button,
  champ,
  choix,
  confirmer,
  dialogue,
  grand,
  jourCourt,
  lireNombre,
  node,
  pctSigne,
  points,
  saisie,
} from "./outils";

const METRICS: Record<Metric, string> = {
  EPS: "BPA par action",
  REVENUE: "Chiffre d'affaires",
  GROSS_MARGIN: "Marge brute",
  OPERATING_MARGIN: "Marge opérationnelle",
};
const PROVENANCES: Record<Provenance, string> = {
  OBSERVED: "observé avant publication",
  IMPORTED: "importé",
  MANUAL: "saisi",
  HISTORY: "historique fourni",
  PERSONAL: "mon estimation",
  PUBLISHED: "publié",
};
const BASES: Record<Basis, string> = { adjusted: "ajusté", gaap: "GAAP", unknown: "base non précisée" };
const BASIS_OPTIONS = [
  ["unknown", "Non précisée"],
  ["adjusted", "Ajustée"],
  ["gaap", "Normes comptables (GAAP, IFRS)"],
] as const;
const KIND_OPTIONS = [
  ["QUARTER", "Trimestre"],
  ["HALF", "Semestre"],
  ["YEAR", "Exercice"],
] as const;
const POSITIONS = {
  BELOW: "Le consensus est sous la fourchette.",
  INSIDE: "Le consensus est dans la fourchette.",
  ABOVE: "Le consensus est au-dessus de la fourchette.",
} as const;
const SVG = "http://www.w3.org/2000/svg";

const isMargin = (metric: Metric) => metric === "GROSS_MARGIN" || metric === "OPERATING_MARGIN";
const sourceName = (source: string) => (source === "YAHOO" ? "Yahoo" : source);
const today = () => parisDay(Date.now() / 1000);

function value(metric: Metric, figure: KnownFigure): string {
  if (figure.provenance === "PERSONAL" && estDiscret()) return MASQUE;
  if (isMargin(metric)) return `${nombre(figure.value)} %`;
  if (metric === "REVENUE") return grand(figure.value, figure.currency);
  return `${nombre(figure.value)}${figure.currency ? ` ${figure.currency}` : ""}`;
}

function origin(figure: KnownFigure): string {
  const when = figure.day ? `, ${dateFr(figure.day)}` : "";
  return `${sourceName(figure.source)} · ${PROVENANCES[figure.provenance]}${when}`;
}

function gapText(row: DossierRow): string {
  if (row.gap === undefined) return "—";
  if (isMargin(row.metric)) return points(row.gap);
  if (row.surprisePct !== undefined) return pctSigne(row.surprisePct);
  const published = row.published!;
  const size = row.metric === "REVENUE" ? grand(Math.abs(row.gap), published.currency) : nombre(Math.abs(row.gap));
  return `${row.gap > 0 ? "+" : "−"}${size} (attendu nul)`;
}

function moved(label: string, move: Moved, comparator?: string): HTMLElement {
  const parts = [`${label} (${dateFr(move.day)}) : ${pctSigne(move.pct)}`];
  if (move.comparatorPct !== undefined && move.relativePoints !== undefined) {
    parts.push(`${comparator} : ${pctSigne(move.comparatorPct)}`);
    parts.push(`écart ${points(move.relativePoints)}`);
  } else if (comparator) {
    parts.push(`${comparator} : cours manquant à ces dates`);
  }
  return node("li", "num", parts.join(" · "));
}

/** The successive expected EPS as a small curve; the table above says the same in text. */
function curve(values: { day: string; value: number }[]): SVGSVGElement {
  const [width, height, pad] = [260, 48, 4];
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
  svg.setAttribute("class", "mini-courbe");
  svg.setAttribute("role", "img");
  const first = values[0];
  const last = values[values.length - 1];
  svg.setAttribute(
    "aria-label",
    `Attendu de ${nombre(first.value)} le ${dateFr(first.day)} à ${nombre(last.value)} le ${dateFr(last.day)}`,
  );
  const time = (day: string) => Date.parse(`${day}T00:00:00Z`);
  const low = Math.min(...values.map((point) => point.value));
  const high = Math.max(...values.map((point) => point.value));
  const span = time(last.day) - time(first.day) || 1;
  const line = document.createElementNS(SVG, "polyline");
  line.setAttribute(
    "points",
    values
      .map((point) => {
        const x = pad + ((time(point.day) - time(first.day)) / span) * (width - 2 * pad);
        const y = high === low ? height / 2 : height - pad - ((point.value - low) / (high - low)) * (height - 2 * pad);
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" "),
  );
  line.setAttribute("fill", "none");
  line.setAttribute("stroke", css("--laiton"));
  line.setAttribute("stroke-width", "2");
  svg.append(line);
  return svg;
}

function table(period: DossierPeriod): HTMLElement {
  const wrap = node("div", "table-large");
  const created = node("table", "donnees attentes-table");
  const head = node("tr");
  for (const title of ["Indicateur", "Attendu", "Publié", "Écart", "Source"]) head.append(node("th", "", title));
  const body = node("tbody");
  for (const row of period.rows) {
    const line = node("tr");
    const expected = node("td", "num", row.expected ? value(row.metric, row.expected) : "—");
    for (const other of row.others ?? []) {
      expected.append(node("div", "second", `${value(row.metric, other)} (${PROVENANCES[other.provenance]})`));
    }
    const published = node("td", "num", row.published ? value(row.metric, row.published) : "—");
    for (const later of row.restatements ?? []) {
      published.append(
        node("div", "second", `retraité : ${value(row.metric, later)}${later.day ? ` le ${dateFr(later.day)}` : ""}`),
      );
    }
    const gap = node("td", `num ${row.gap === undefined ? "" : row.gap >= 0 ? "hausse" : "baisse"}`, gapText(row));
    if (row.gap === undefined && row.reason) gap.append(node("div", "second", row.reason));
    const source = node("td", "g origine");
    if (row.expected) source.append(node("div", "", `Attendu : ${origin(row.expected)}`));
    if (row.published) {
      source.append(node("div", "", `Publié : ${origin(row.published)}, ${BASES[row.published.basis]}`));
      const url = row.published.url;
      if (url) source.append(button("Communiqué", () => void openLink(url), "lien"));
    }
    line.append(node("td", "g", METRICS[row.metric]), expected, published, gap, source);
    body.append(line);
  }
  const thead = node("thead");
  thead.append(head);
  created.append(thead, body);
  wrap.append(created);
  return wrap;
}

function revisions(period: DossierPeriod): HTMLElement {
  const block = node("div", "attentes-revisions");
  block.append(node("h3", "sur", "Révisions de l'attendu"));
  const all = period.revisions.points;
  if (!all.length) {
    block.append(node("p", "vide", "Aucun relevé avant publication."));
    return block;
  }
  const first = all[0];
  const last = all[all.length - 1];
  block.append(
    node(
      "p",
      "aide",
      all.length === 1
        ? `Un seul relevé, le ${dateFr(first.day)}.`
        : `${all.length} relevés, du ${dateFr(first.day)} au ${dateFr(last.day)}.`,
    ),
  );
  const eps = all.flatMap((point) => (point.eps === undefined ? [] : [{ day: point.day, value: point.eps }]));
  if (eps.length > 1) block.append(curve(eps));
  const list = node("ul", "liste-simple num");
  for (const back of period.revisions.back) {
    const known = back.known;
    const parts = known
      ? [
          known.eps === undefined ? "" : `BPA ${nombre(known.eps)}`,
          known.revenue === undefined ? "" : `CA ${grand(known.revenue)}`,
          `relevé du ${jourCourt(known.day)}`,
        ].filter(Boolean)
      : ["pas de relevé aussi ancien"];
    list.append(node("li", "", `À ${back.days} jours : ${parts.join(" · ")}`));
  }
  block.append(list);
  return block;
}

function fundamentals(period: DossierPeriod): HTMLElement | undefined {
  const lines: string[] = [];
  const change = period.yearly;
  if (change?.revenuePct !== undefined) lines.push(`Chiffre d'affaires sur un an : ${pctSigne(change.revenuePct)}`);
  if (change?.epsPct !== undefined) lines.push(`BPA sur un an : ${pctSigne(change.epsPct)}`);
  if (period.freeCashFlow !== undefined) {
    lines.push(`Flux de trésorerie disponible : ${grand(period.freeCashFlow)}`);
  }
  if (!lines.length) return undefined;
  const block = node("div");
  block.append(node("h3", "sur", "Fondamentaux comparables"));
  const list = node("ul", "liste-simple num");
  list.append(...lines.map((line) => node("li", "", line)));
  block.append(list);
  if (change) {
    block.append(node("p", "aide", `Comparé au même trimestre un an plus tôt (clos le ${dateFr(change.against)}).`));
  }
  if (period.freeCashFlow !== undefined) {
    block.append(node("p", "aide", "Flux disponible : flux opérationnel moins investissements payés."));
  }
  return block;
}

// ---- Typing a figure, an outlook or a file ----

function message(host: HTMLElement, text: string, error = true): void {
  host.querySelector(".retour")?.remove();
  host.append(node("p", error ? "retour baisse" : "retour aide", text));
}

function figureDialog(isin: string, period: DossierPeriod | undefined, done: () => void): void {
  const kind = choix(
    [
      ["actual", "Chiffre publié"],
      ["estimate", "Consensus que j'ai lu"],
      ["personal", "Mon estimation"],
    ] as const,
    "actual",
  );
  const periodKind = choix(KIND_OPTIONS, period?.periodKind ?? "QUARTER");
  const fields = {
    end: saisie("date", period?.periodEnd ?? ""),
    day: saisie("date", period?.announcementDay ?? ""),
    known: saisie("date", today()),
    currency: saisie("text", period?.rows.find((row) => row.published ?? row.expected)?.published?.currency ?? ""),
    basis: choix(BASIS_OPTIONS),
    eps: saisie(),
    revenue: saisie(),
    gross: saisie(),
    operating: saisie(),
    cash: saisie(),
    source: saisie("text", "Communiqué"),
    url: saisie(),
  };
  const opened = dialogue("Saisir un chiffre", (close) => [
    button("Annuler", close),
    button(
      "Enregistrer",
      () => {
        const read = (input: HTMLInputElement) => lireNombre(input.value);
        const numbers = [fields.eps, fields.revenue, fields.gross, fields.operating, fields.cash].map(read);
        if (numbers.includes(undefined)) return message(opened.body, "Un des nombres n'est pas lisible.");
        const [eps, revenue, grossMargin, operatingMargin, freeCashFlow] = numbers as (number | null)[];
        if (!fields.end.value || !fields.known.value) {
          return message(opened.body, "La fin de période et la date de connaissance sont nécessaires.");
        }
        const entry: FigureEntry = {
          kind: kind.value as FigureEntry["kind"],
          periodEnd: fields.end.value,
          periodKind: periodKind.value as PeriodKind,
          eventDay: fields.day.value || null,
          knownOn: fields.known.value,
          currency: fields.currency.value.trim() || null,
          basis: fields.basis.value as Basis,
          eps,
          revenue,
          grossMargin,
          operatingMargin,
          freeCashFlow,
          url: fields.url.value.trim() || null,
          source: fields.source.value,
        };
        expectationsAdd(isin, entry)
          .then(() => {
            close();
            done();
          })
          .catch((error: unknown) => message(opened.body, errorText(error)));
      },
      "bouton principal",
    ),
  ]);
  const grid = node("div", "grille-champs");
  for (const [label, input] of [
    ["Sorte", kind],
    ["Période", periodKind],
    ["Fin de la période", fields.end],
    ["Jour de l'annonce", fields.day],
    ["Connu le", fields.known],
    ["Devise (USD, EUR…)", fields.currency],
    ["Base comptable", fields.basis],
    ["BPA par action", fields.eps],
    ["Chiffre d'affaires (en unités)", fields.revenue],
    ["Marge brute (%)", fields.gross],
    ["Marge opérationnelle (%)", fields.operating],
    ["Flux de trésorerie disponible", fields.cash],
    ["Source", fields.source],
    ["Lien (https://)", fields.url],
  ] as const) {
    grid.append(champ(label, input).box);
  }
  opened.body.append(
    node("p", "aide", "Jamais un chiffre tiré d'un titre de presse : reprends le communiqué et son lien."),
    grid,
  );
}

function outlookDialog(isin: string, done: () => void): void {
  const metric = choix(
    [
      ["REVENUE", "Chiffre d'affaires"],
      ["EPS", "BPA par action"],
      ["GROSS_MARGIN", "Marge brute (%)"],
      ["OPERATING_MARGIN", "Marge opérationnelle (%)"],
    ] as const,
    "REVENUE",
  );
  const periodKind = choix(KIND_OPTIONS, "QUARTER");
  const fields = {
    end: saisie("date"),
    published: saisie("date", today()),
    low: saisie(),
    high: saisie(),
    currency: saisie(),
    basis: choix(BASIS_OPTIONS),
    url: saisie(),
  };
  const opened = dialogue("Perspective de la direction", (close) => [
    button("Annuler", close),
    button(
      "Enregistrer",
      () => {
        const low = lireNombre(fields.low.value);
        const high = lireNombre(fields.high.value) ?? low;
        if (low === null || low === undefined || high === undefined || !fields.end.value || !fields.published.value) {
          return message(opened.body, "Il faut la période visée, la date de l'annonce et au moins la borne basse.");
        }
        guidanceAdd(isin, {
          periodEnd: fields.end.value,
          periodKind: periodKind.value as PeriodKind,
          metric: metric.value as Metric,
          low,
          high: high ?? low,
          currency: fields.currency.value.trim() || null,
          basis: fields.basis.value as Basis,
          publishedDay: fields.published.value,
          url: fields.url.value.trim() || null,
        })
          .then(() => {
            close();
            done();
          })
          .catch((error: unknown) => message(opened.body, errorText(error)));
      },
      "bouton principal",
    ),
  ]);
  const grid = node("div", "grille-champs");
  for (const [label, input] of [
    ["Indicateur", metric],
    ["Période visée", periodKind],
    ["Fin de cette période", fields.end],
    ["Annoncée le", fields.published],
    ["Borne basse", fields.low],
    ["Borne haute", fields.high],
    ["Devise", fields.currency],
    ["Base comptable", fields.basis],
    ["Lien (https://)", fields.url],
  ] as const) {
    grid.append(champ(label, input).box);
  }
  opened.body.append(grid);
}

function importDialog(done: () => void): void {
  const file = node("input");
  file.type = "file";
  file.accept = ".csv,text/csv";
  const report = node("div");
  let text = "";
  const commit = button(
    "Importer",
    () => {
      commit.disabled = true;
      expectationsImport(text, true)
        .then((result) => {
          if (!result.committed) return;
          opened.close();
          done();
        })
        .catch((error: unknown) => message(opened.body, errorText(error)));
    },
    "bouton principal",
  );
  commit.disabled = true;
  const opened = dialogue("Importer des chiffres", (close) => [button("Annuler", close), commit]);
  file.addEventListener("change", async () => {
    commit.disabled = true;
    report.replaceChildren();
    opened.body.querySelector(".retour")?.remove();
    const chosen = file.files?.[0];
    if (!chosen) return;
    try {
      text = await chosen.text();
      const preview = await expectationsImport(text, false);
      report.append(
        node("p", "", `${preview.added} à ajouter, ${preview.duplicates} déjà là, ${preview.errors} en erreur.`),
      );
      const list = node("ul", "liste-simple apercu-import");
      for (const row of preview.rows) {
        const state = row.state === "NEW" ? "à ajouter" : row.state === "DUPLICATE" ? "déjà là" : "erreur";
        list.append(
          node(
            "li",
            row.state === "ERROR" ? "baisse" : "",
            `Ligne ${row.line} · ${state} · ${row.isin ?? ""} ${row.message}`,
          ),
        );
      }
      report.append(list);
      commit.disabled = preview.errors > 0 || preview.added === 0;
    } catch (error) {
      message(opened.body, errorText(error));
    }
  });
  opened.body.append(
    node("p", "aide", "Fichier CSV au format de Vigie : séparateur « ; », décimales au point, dates AAAA-MM-JJ."),
    node("code", "commande", "isin;symbol;period_end;event_day;observed_at;kind;currency;basis;eps;revenue;source"),
    champ("Fichier", file).box,
    report,
    node("p", "aide", "N'importe que ce que tu as le droit de conserver."),
  );
}

// ---- The section ----

export function createAttentes(host: HTMLElement, menu: HTMLElement | null) {
  let isin: string | null = null;
  let dossier: Dossier | null = null;
  /** The end of the period shown; the nearest one when unset. */
  let chosen: string | undefined;
  let ticket = 0;
  /** Scrolls to the section once it is drawn. */
  let reveal = false;

  const report = (error: unknown) => console.error(error);

  async function load(): Promise<void> {
    if (!isin) return;
    const mine = ++ticket;
    const target = isin;
    const found = await expectationsGet(target);
    if (mine !== ticket || target !== isin) return;
    dossier = found;
    draw();
    if (reveal && found.applicable) {
      reveal = false;
      requestAnimationFrame(() => host.scrollIntoView({ block: "start" }));
    }
  }

  const reload = () => load().catch(report);

  /** The published period, else the next one. */
  function shown(found: Dossier): DossierPeriod | undefined {
    return (
      found.periods.find((period) => period.periodEnd === chosen) ??
      found.periods.find((period) => period.status !== "UPCOMING") ??
      found.periods[found.periods.length - 1]
    );
  }

  function header(period: DossierPeriod): HTMLElement {
    const line = node("p", "attentes-statut");
    const day = period.announcementDay ? dateFr(period.announcementDay) : undefined;
    const text =
      period.status === "PUBLISHED"
        ? day
          ? `Publié le ${day}.`
          : "Publié ; chronologie non vérifiée."
        : period.status === "AWAITING"
          ? `Annoncé pour le ${day} ; aucun chiffre reçu.`
          : day
            ? `Attendu le ${day}${period.dateIsEstimate ? " (date supposée)" : ""}. Pas encore publié.`
            : "Date de publication inconnue.";
    line.textContent = text;
    return line;
  }

  function reaction(period: DossierPeriod): HTMLElement | undefined {
    const found = period.reaction;
    if (!found) return undefined;
    const block = node("div");
    block.append(node("h3", "sur", "Réaction du cours"));
    const list = node("ul", "liste-simple");
    const comparator = dossier?.comparator?.label;
    list.append(moved("Première clôture", found.first, comparator));
    if (found.fifth) list.append(moved("5e séance", found.fifth, comparator));
    if (found.twentieth) list.append(moved("20e séance", found.twentieth, comparator));
    block.append(
      list,
      node("p", "aide", `Depuis la clôture du ${dateFr(found.before)} ; ce n'est pas la variation à l'instant de l'annonce.`),
    );
    return block;
  }

  function outlook(line: Outlook): HTMLElement {
    const item = node("li");
    const amount = (value: number) =>
      isMargin(line.metric) ? `${nombre(value)} %` : line.metric === "REVENUE" ? grand(value, line.currency) : nombre(value);
    const range = line.low === line.high ? amount(line.low) : `${amount(line.low)} à ${amount(line.high)}`;
    item.append(
      node("span", "", `${line.label} · ${METRICS[line.metric]} : ${range} (annoncé le ${dateFr(line.publishedDay)}). `),
      node(
        "span",
        "discret",
        line.position && line.consensus
          ? `${POSITIONS[line.position]} (${amount(line.consensus.value)}, ${origin(line.consensus)})`
          : "Aucun consensus de cet horizon connu à cette date.",
      ),
    );
    const url = line.url;
    if (url) item.append(button("Source", () => void openLink(url).catch(report), "lien"));
    item.append(
      button(
        "Retirer",
        () =>
          void confirmer("Retirer la perspective", "Cette saisie sera effacée.", "Retirer").then((yes) => {
            if (yes) guidanceRemove(line.id).then(reload).catch(report);
          }),
        "lien",
      ),
    );
    return item;
  }

  function footer(found: Dossier): HTMLElement {
    const block = node("div");
    const facts: string[] = [];
    if (found.followedSince) facts.push(`Suivi commencé le ${dateFr(found.followedSince)}.`);
    if (found.receivedAt) facts.push(`Actualisé le ${dateFr(parisDay(found.receivedAt))}.`);
    block.append(node("p", "pied-g", facts.join(" ")));
    if (!found.archiveEnabled) {
      const note = node(
        "p",
        "aide",
        "Les attentes reçues ne sont pas conservées : quand le fournisseur passe au trimestre suivant, le chiffre d'affaires attendu est perdu. " +
          "Les conserver garde une copie sur cet ordinateur seulement ; les conditions de Yahoo encadrent l'usage de ses données, à toi d'en juger.",
      );
      note.append(
        " ",
        button("Les conserver", () => void expectationsArchive(true).then(reload).catch(report), "lien"),
      );
      block.append(note);
    } else {
      const note = node("p", "aide", "Les attentes reçues sont conservées sur cet ordinateur. ");
      note.append(button("Arrêter", () => void expectationsArchive(false).then(reload).catch(report), "lien"));
      block.append(note);
    }
    const actions = node("div", "attentes-actions");
    const target = isin!;
    actions.append(
      button("Saisir un chiffre", () => figureDialog(target, shown(found), reload)),
      button("Perspective de la direction", () => outlookDialog(target, reload)),
      button("Importer un fichier", () => importDialog(reload)),
    );
    const symbol = found.symbol;
    if (symbol) {
      actions.append(
        button("Voir chez Yahoo", () =>
          void openLink(`https://finance.yahoo.com/quote/${encodeURIComponent(symbol)}/analysis/`).catch(report),
        ),
      );
    }
    actions.append(
      button("Effacer ce dossier", () => {
        void confirmer(
          "Effacer le dossier des résultats",
          "Les observations, saisies et perspectives conservées pour ce titre seront effacées. C'est définitif.",
          "Effacer",
        ).then((yes) => {
          if (yes) expectationsDelete(target).then(reload).catch(report);
        });
      }),
    );
    block.append(actions);
    return block;
  }

  function draw(): void {
    const found = dossier;
    host.hidden = !found?.applicable;
    if (menu) menu.hidden = host.hidden;
    if (!found?.applicable) {
      host.replaceChildren();
      return;
    }
    const title = node("h2", "", "Attentes et résultats");
    const period = shown(found);
    if (!period) {
      host.replaceChildren(
        title,
        node("p", "vide", "Aucun résultat connu pour cette société : saisis-en un ou importe un fichier."),
        footer(found),
      );
      return;
    }
    const picker = choix(
      found.periods.map((one) => [one.periodEnd, `${one.label} · clos le ${dateFr(one.periodEnd)}`] as const),
      period.periodEnd,
    );
    picker.setAttribute("aria-label", "Période");
    picker.addEventListener("change", () => {
      chosen = picker.value;
      draw();
      host.querySelector("select")?.focus();
    });
    const extras = node("div", "attentes-colonnes");
    for (const part of [reaction(period), revisions(period), fundamentals(period)]) {
      if (part) extras.append(part);
    }
    const parts: HTMLElement[] = [title, picker, header(period)];
    parts.push(
      period.rows.length ? table(period) : node("p", "vide", "Aucun chiffre pour cette période."),
      extras,
    );
    const outlooks = found.outlooks;
    if (outlooks.length) {
      const list = node("ul", "liste-simple perspectives");
      list.append(...outlooks.map(outlook));
      parts.push(node("h3", "sur", "Perspectives de la direction"), list);
    }
    parts.push(footer(found));
    host.replaceChildren(...parts);
  }

  onDiscret(draw);

  return {
    /** Another instrument, or the same one read again. */
    show(target: string): void {
      if (target !== isin) {
        isin = target;
        dossier = null;
        chosen = undefined;
        draw();
      }
      reload();
    },
    /** Shows a period and brings the section on screen. */
    focus(periodEnd?: string): void {
      chosen = periodEnd;
      reveal = true;
      reload();
    },
  };
}
