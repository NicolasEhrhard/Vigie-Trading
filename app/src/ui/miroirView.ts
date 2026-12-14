import {
  aiStatus,
  errorText,
  mirrorGet,
  type Mirror,
  type MirrorBin,
  type MirrorCycle,
  type Scope,
} from "../api";
import { dateFr, MOIS, montant, montantSigne, nombre, pct, sens, sensPerso } from "../format";
import { remember, state } from "../state";
import { createComparison } from "./comparaisonDecisions";

const NOT_ENOUGH = "Pas encore assez d'opérations pour le dire.";
const NO_CLAUDE = "Configure l'accès à Claude (« Demander à Claude », puis « Réglages »).";
const ONE_DECIMAL = new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 1 });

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

/** « 1 achat », « 3 achats ». */
const count = (value: number, one: string, many = `${one}s`) =>
  `${value} ${value < 2 ? one : many}`;

const percent = (value: number) => `${nombre(Math.round(value), 0)} %`;

/** « 12 jours » under two months, else « 4 mois »: as the core writes it for Claude. */
function duration(days: number): string {
  if (days >= 60) return `${Math.round(days / 30.44)} mois`;
  return count(Math.round(days), "jour");
}

/** A table: the heads, then the cells of each line, each with its class. */
function table(heads: string[], lines: [string, string?][][]): HTMLTableElement {
  const made = node("table", "donnees");
  const head = node("tr");
  head.append(...heads.map((text) => node("th", "", text)));
  const body = node("tbody");
  for (const cells of lines) {
    const line = node("tr");
    line.append(...cells.map(([text, className]) => node("td", className ?? "num", text)));
    body.append(line);
  }
  made.createTHead().append(head);
  made.append(body);
  return made;
}

/** Columns of counts, each with its label and what its tooltip says. */
function columns(items: { label: string; title: string; parts: number[] }[]): HTMLElement {
  const highest = Math.max(1, ...items.map((item) => item.parts.reduce((a, b) => a + b, 0)));
  const chart = node("div", "colonnes");
  for (const item of items) {
    const column = node("div", "colonne");
    column.title = item.title;
    const stack = node("div", "pile");
    item.parts.forEach((value, index) => {
      const part = node("i", `part-${index}`);
      part.style.height = `${(value / highest) * 100}%`;
      stack.append(part);
    });
    column.append(stack, node("span", "", item.label));
    chart.append(column);
  }
  return chart;
}

function binText(bin: MirrorBin): string {
  const edge = (value: number) => pct(value).replace(",00", "");
  const bought = count(bin.count, "achat");
  if (bin.from === undefined) return `Moins de ${edge(bin.to!)} : ${bought}`;
  if (bin.to === undefined) return `${edge(bin.from)} et plus : ${bought}`;
  return `De ${edge(bin.from)} à ${edge(bin.to)} : ${bought}`;
}

interface Section {
  key: string;
  title: string;
  enough: boolean;
  figure: string;
  sentence: string;
  detail: () => Node[];
}

function disposition({ disposition: found }: Mirror): Section {
  const share = (sold: number, kept: number) =>
    sold + kept ? percent((sold / (sold + kept)) * 100) : "—";
  return {
    key: "disposition",
    title: "Vendre les gagnants, garder les perdants ?",
    enough: found.enough,
    figure: found.enough
      ? `${percent(found.gainsPct!)} de tes lignes en gain ont été vendues, contre ${percent(found.lossesPct!)} de celles en perte`
      : "",
    sentence:
      "Quand la première part est nettement plus haute, on parle d'effet de disposition : on encaisse vite les gains et on garde les pertes.",
    detail: () => {
      const nodes: Node[] = [
        node(
          "p",
          "aide",
          "Chaque jour où tu as vendu, chaque ligne détenue dans le compte compte une fois : vendue (au prix de vente) ou gardée (au cours de clôture), en gain ou en perte sur son prix de revient.",
        ),
        table(
          ["Lignes", "Vendues", "Gardées", "Part vendue"],
          [
            [
              ["En gain", ""],
              [String(found.realisedGains)],
              [String(found.paperGains)],
              [share(found.realisedGains, found.paperGains)],
            ],
            [
              ["En perte", ""],
              [String(found.realisedLosses)],
              [String(found.paperLosses)],
              [share(found.realisedLosses, found.paperLosses)],
            ],
          ],
        ),
      ];
      if (found.skippedDays) {
        nodes.push(
          node(
            "p",
            "aide",
            `Non compté, faute de cours de clôture : ${count(found.skippedDays, "jour")} de vente.`,
          ),
        );
      }
      return nodes;
    },
  };
}

function afterSales({ afterSales: found }: Mirror, onSheet: (isin: string) => void): Section {
  return {
    key: "ventes",
    title: "Après tes ventes",
    enough: found.enough,
    figure: found.enough
      ? `${pct(found.medianPct)} : variation médiane du cours 3 mois après tes ventes`
      : "",
    sentence:
      "La moitié de tes ventes ont été suivies d'une variation plus haute que ce chiffre, l'autre moitié d'une variation plus basse.",
    detail: () => {
      const made = table(
        ["Date", "Titre", "Prix de vente", "1 mois", "3 mois", "6 mois", "1 an", "Si tu avais gardé, à 3 mois"],
        found.rows.map((row) => [
          [dateFr(row.day), ""],
          [row.name, "g"],
          [`${nombre(row.price)} €`],
          ...row.changes.map((change): [string, string] =>
            change === null ? ["—", "num"] : [pct(change), `num ${sens(change)}`],
          ),
          row.kept === undefined
            ? ["—", "num"]
            : [montantSigne(row.kept, 0), `num ${sensPerso(row.kept)}`],
        ]),
      );
      made.querySelectorAll("tbody tr").forEach((line, index) => {
        line.classList.add("clic");
        line.addEventListener("click", () => onSheet(found.rows[index].isin));
      });
      const scroll = node("div", "defile");
      scroll.append(made);
      return [
        node(
          "p",
          "aide",
          "Variation du cours Trade Republic depuis ton prix de vente. « — » : la date n'est pas passée, ou le cours n'est pas connu.",
        ),
        scroll,
      ];
    },
  };
}

function afterRise({ afterRise: found }: Mirror): Section {
  return {
    key: "achats",
    title: "Acheter après une hausse ?",
    enough: found.enough,
    figure: found.enough
      ? `${percent(found.sharePct!)} de tes achats ont suivi une hausse de plus de 10 %`
      : "",
    sentence: "Chaque achat est comparé au cours du titre 20 jours de bourse plus tôt.",
    detail: () => [
      node(
        "p",
        "aide",
        `Variation des 20 jours de bourse précédents, par tranches de 5 % (${count(found.purchases, "achat")}). Survole une barre pour le détail.`,
      ),
      columns(
        found.bins.map((bin, index) => ({
          // One edge in two is written, to stay readable.
          label:
            bin.from === undefined
              ? "<"
              : bin.to === undefined
                ? ">"
                : index % 2
                  ? `${bin.from}`.replace("-", "−")
                  : "",
          title: binText(bin),
          parts: [bin.count],
        })),
      ),
    ],
  };
}

function averaging({ averaging: found }: Mirror): Section {
  return {
    key: "renforts",
    title: "Renforcer à la baisse ou à la hausse",
    enough: found.enough,
    figure: found.enough
      ? `${count(found.below, "renforcement")} sous ton prix de revient, ${found.above} au-dessus`
      : "",
    sentence:
      "Un renforcement est un achat sur une ligne déjà détenue, un autre jour que le premier achat.",
    detail: () => {
      const total = found.below + found.above;
      return [
        table(
          ["Prix d'achat", "Renforcements", "Part"],
          [
            [["Sous le prix de revient", ""], [String(found.below)], [percent((found.below / total) * 100)]],
            [["Au-dessus", ""], [String(found.above)], [percent((found.above / total) * 100)]],
          ],
        ),
      ];
    },
  };
}

function holdingTime({ holdingTime: found }: Mirror): Section {
  const gains =
    found.gainDays === undefined
      ? "aucune position soldée en gain"
      : `${duration(found.gainDays)} pour les gains`;
  const losses =
    found.lossDays === undefined
      ? "aucune position soldée en perte"
      : `${duration(found.lossDays)} pour les pertes`;
  return {
    key: "duree",
    title: "Combien de temps tu gardes",
    enough: found.enough,
    figure: `${gains}, ${losses}`,
    sentence:
      "Durée médiane entre le premier achat et la vente qui solde la position. Le gain ou la perte ne compte pas les dividendes.",
    detail: () => [
      table(
        ["Positions soldées", "Nombre", "Durée médiane"],
        [
          [
            ["En gain", ""],
            [String(found.gains)],
            [found.gainDays === undefined ? "—" : duration(found.gainDays)],
          ],
          [
            ["En perte", ""],
            [String(found.losses)],
            [found.lossDays === undefined ? "—" : duration(found.lossDays)],
          ],
        ],
      ),
    ],
  };
}

function pace({ pace: found }: Mirror): Section {
  const perMonth = ONE_DECIMAL.format(found.perMonth);
  return {
    key: "rythme",
    title: "Ton rythme",
    enough: found.enough,
    figure: `${perMonth} ${found.perMonth < 2 ? "opération" : "opérations"} par mois en moyenne sur 12 mois`,
    sentence: "Achats et ventes, plans d'investissement compris.",
    detail: () => {
      const legend = node("p", "aide");
      legend.append(
        "Opérations par mois sur 24 mois : ",
        node("i", "puce part-0"),
        " achats ",
        node("i", "puce part-1"),
        " ventes",
      );
      const turnover =
        found.turnoverPct === undefined ? "—" : percent(found.turnoverPct);
      return [
        legend,
        columns(
          found.months.map((month, index) => ({
            label: index % 3 === 2 ? MOIS[month.month - 1] : "",
            title: `${MOIS[month.month - 1]} ${month.year} : ${count(month.buys, "achat")}, ${count(month.sells, "vente")}`,
            parts: [month.buys, month.sells],
          })),
        ),
        node(
          "p",
          "",
          `Rotation en ${found.year} : ${turnover} (ventes de l'année ÷ valeur moyenne du portefeuille).`,
        ),
        node("p", "", `Frais d'ordres en ${found.year} : ${montant(found.fees)}.`),
      ];
    },
  };
}

/** Two columns read side by side: kept narrow. */
function shortTable(heads: string[], lines: [string, string?][][]): HTMLTableElement {
  const made = table(heads, lines);
  made.classList.add("table-courte");
  return made;
}

/** Closed cycles (PLAN-5 § 5.8): counted per account, never offset between two. */
function cycles({ cycles: found }: Mirror, onSheet: (isin: string) => void, unfolded: Set<string>): HTMLElement {
  const made = node("section", "mesure");
  made.append(node("h2", "", "Tes cycles clôturés"));
  const stats = found.stats;
  made.append(
    node(
      "p",
      "aide",
      `Un cycle va du premier titre détenu au dernier vendu, compte par compte. ${count(stats.count, "cycle compté", "cycles comptés")}, ${count(stats.open, "ouvert")}, ${count(stats.excluded, "exclu")}.`,
    ),
  );
  if (!stats.enough) {
    made.append(node("p", "discret", "Moins de cinq cycles clôturés : pas de statistiques."));
  } else {
    const money = (value: number | null) => (value === null ? "—" : montantSigne(value));
    const ratio = (value: number | null) => (value === null ? "—" : nombre(value));
    made.append(
      node("p", "chiffre", `Résultat moyen d\x27un cycle : ${money(stats.expectancy)}`),
      shortTable(
        ["Mesure", "Valeur"],
        (
          [
            ["Cycles gagnants", `${percent(stats.winRatePct!)} (${stats.wins} sur ${stats.count}, ${count(stats.flat, "nul")})`],
            ["Gain moyen", money(stats.averageGain)],
            ["Perte moyenne", money(stats.averageLoss)],
            ["Gain moyen ÷ perte moyenne", ratio(stats.payoff)],
            ["Facteur de profit", stats.profitFactor === null ? "Aucune perte observée" : ratio(stats.profitFactor)],
            ["Résultat médian", money(stats.median)],
            ["Durée médiane", stats.medianDays === null ? "—" : duration(stats.medianDays)],
            ["Moyenne avec les dividendes", money(stats.expectancyWithIncome)],
            ["Montants engagés au total", montant(stats.invested)],
            ["Clôtures", `du ${dateFr(stats.firstClosed!)} au ${dateFr(stats.lastClosed!)}`],
          ] as const
        ).map(([label, value]) => [
          [label, ""],
          [value],
        ]),
      ),
      node(
        "p",
        "aide",
        "Frais d\x27ordres compris, impôt personnel non déduit. Une moyenne passée sur un petit nombre de cycles est fragile et ne dit rien des suivants.",
      ),
    );
  }
  if (found.rows.length) {
    const detail = node("details");
    detail.open = unfolded.has("cycles");
    detail.addEventListener("toggle", () => {
      if (detail.open) unfolded.add("cycles");
      else unfolded.delete("cycles");
    });
    const state = (row: MirrorCycle) => row.excluded ?? (row.closed ? "" : "ouvert");
    const listed = table(
      ["Titre", "Compte", "Ouvert le", "Soldé le", "Engagé", "Résultat", "Dividendes", "Remarque"],
      found.rows.map((row) => [
        [row.name, ""],
        [row.account, ""],
        [dateFr(row.opened)],
        [row.closed ? dateFr(row.closed) : "—"],
        [montant(row.invested)],
        [row.result === undefined ? "—" : montantSigne(row.result), row.result === undefined ? "num" : `num ${sensPerso(row.result)}`],
        [montant(row.income)],
        [state(row), ""],
      ]),
    );
    listed.querySelectorAll("tbody tr").forEach((line, index) => {
      line.firstElementChild!.addEventListener("click", () => onSheet(found.rows[index].isin));
    });
    const wrap = node("div", "table-large");
    wrap.append(listed);
    detail.append(node("summary", "", "Détail"), wrap);
    made.append(detail);
  }
  return made;
}

/** The Miroir view: what the operations say of the way of investing. */
export function createMiroirView(
  onSheet: (isin: string) => void,
  onComment: (question: string) => void,
) {
  const scopes = find("#miroirCompte");
  const body = find("#miroirSections");
  const ask = find<HTMLButtonElement>("#miroirClaude");
  const note = find("#miroirClaudeNote");
  /** The details unfolded stay so when the view is drawn again. */
  const unfolded = new Set<string>();
  let data: Mirror | null = null;
  // Only the answer to the latest request is drawn.
  let ticket = 0;

  function draw(section: Section): HTMLElement {
    const made = node("section", "mesure");
    made.append(node("h2", "", section.title));
    if (!section.enough) {
      made.append(node("p", "discret", NOT_ENOUGH));
      return made;
    }
    const detail = node("details");
    detail.open = unfolded.has(section.key);
    detail.addEventListener("toggle", () => {
      if (detail.open) unfolded.add(section.key);
      else unfolded.delete(section.key);
    });
    detail.append(node("summary", "", "Détail"), ...section.detail());
    made.append(node("p", "chiffre", section.figure), node("p", "aide", section.sentence), detail);
    return made;
  }

  function render(): void {
    scopes.querySelectorAll("button").forEach((button) => {
      button.setAttribute("aria-pressed", String(button.dataset.c === state.miroirScope));
    });
    if (!data) return;
    body.replaceChildren(
      ...[
        disposition(data),
        afterSales(data, onSheet),
        afterRise(data),
        averaging(data),
        holdingTime(data),
        pace(data),
      ].map(draw),
      cycles(data, onSheet, unfolded),
      comparison.section(state.miroirScope),
    );
  }

  const comparison = createComparison(
    () => state.bilanBenchmark,
    () => render(),
  );

  /** The button of Claude works with an access to Claude and something to comment. */
  function showButton(ready: boolean): void {
    const enough = data?.question !== undefined;
    ask.disabled = !ready || !enough;
    ask.title = !ready ? NO_CLAUDE : enough ? "" : NOT_ENOUGH;
    note.textContent = !ready
      ? NO_CLAUDE
      : "Claude reçoit seulement les chiffres principaux ci-dessus : aucun montant, aucun nom de titre, aucune date.";
  }

  async function refresh(): Promise<void> {
    const mine = ++ticket;
    render();
    try {
      const found = await mirrorGet(state.miroirScope);
      if (mine !== ticket) return;
      data = found;
      render();
    } catch (error) {
      if (mine !== ticket) return;
      body.replaceChildren(node("p", "baisse", errorText(error)));
      data = null;
    }
    const status = await aiStatus().catch(() => null);
    if (mine === ticket) showButton(status?.ready === true);
  }

  scopes.addEventListener("click", (event) => {
    const scope = (event.target as Element).closest("button")?.dataset.c as Scope | undefined;
    if (!scope || scope === state.miroirScope) return;
    remember("miroirScope", scope);
    // The figures of another scope must not stay under this one.
    data = null;
    body.replaceChildren();
    ask.disabled = true;
    refresh().catch((error: unknown) => console.error(error));
  });
  ask.addEventListener("click", () => {
    if (data?.question) onComment(data.question);
  });

  return { refresh };
}
