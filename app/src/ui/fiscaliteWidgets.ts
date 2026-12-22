// What a tile of a dashboard of the Fiscalité can show. The figures are those of the Fiscalité
// page; the forms of the page are made again here, the simulator is the one of the page, moved.
import { perBroker, settingsSet, type TaxScreen } from "../api";
import { brokerName } from "../marche";
import { dateFr, montant, montantSigne, nombre, qte, sensPerso } from "../format";
import { node, row } from "./bilanView";
import type { GridContext, GridWidget, Mounted } from "./dashboardGrid";
import { bars, empty, figure, opens, simple, table, td, title, tr } from "./dashboardParts";
import { bracketSentence, PEA_CEILING, peaSentence, peaStats, RATE, SAVE_DELAY_MS, setValue } from "./fiscaliteView";
import { declarationNodes, taxFigures } from "./rapport";

export interface Data {
  result: TaxScreen;
  year: number;
}

export interface Context extends GridContext {
  openSheet: (isin: string) => void;
  /** The one « Simuler une vente » of the page. */
  simulator: HTMLElement;
}

export type Widget = GridWidget<Data, Context>;

const report = (error: unknown) => console.error(error);
const signed = (value: number) => `num ${sensPerso(value)}`;

/** One of the six figures at the top of the page. */
function headline(index: number, name: string, help: string | (() => string)): Widget {
  return {
    title: (year) => `${name} ${year}`,
    get help() {
      return typeof help === "string" ? help : help();
    },
    w: 1,
    h: 1,
    mount: simple(({ result }: Data) => {
      const found = taxFigures(result, montant, montantSigne)[index];
      return figure(found.value, found.note, found.signed === undefined ? "" : sensPerso(found.signed));
    }),
  };
}

/** The last row of a table: a label over the first columns, then the totals. */
function total(label: string, span: number, ...cells: HTMLTableCellElement[]): HTMLTableRowElement {
  const first = td(label, "");
  first.colSpan = span;
  const line = tr(first, ...cells);
  line.className = "tb-total";
  return line;
}

function stats(entries: [label: string, value: string, note?: string, tone?: string][]): HTMLElement {
  const result = node("div", "tb-periodes");
  result.append(
    ...entries.map(([label, value, note, tone]) => {
      const box = node("div");
      box.append(node("div", "lib", label), node("div", `g num ${tone ?? ""}`, value));
      if (note) box.append(node("div", "tb-detail num", note));
      return box;
    }),
  );
  return result;
}

function ceiling(deposits: number): HTMLElement {
  const result = node("div", "plafond");
  const filled = node("i");
  filled.style.width = `${Math.min(100, Math.max(0, (deposits / PEA_CEILING) * 100))}%`;
  result.appendChild(filled);
  return result;
}

/** A field saved a moment after the last keystroke, then everything is computed again. */
function field(
  id: string,
  label: string,
  type: "number" | "date",
  key: () => string,
  context: Context,
): { box: HTMLElement; input: HTMLInputElement } {
  const input = node("input");
  input.id = id;
  input.type = type;
  if (type === "number") {
    input.min = "0";
    input.step = "any";
  }
  const name = node("label", "", label);
  name.htmlFor = id;
  const box = node("div", "champ");
  box.append(name, input);
  let timer: number | undefined;
  input.addEventListener("input", () => {
    window.clearTimeout(timer);
    const target = key();
    const value = input.value;
    timer = window.setTimeout(() => {
      settingsSet(target, value).then(context.reload).catch(report);
    }, SAVE_DELAY_MS);
  });
  return { box, input };
}

// ---- The forms ----

function bracket(body: HTMLElement, _tile: unknown, context: Context): Mounted<Data> {
  // The choices of the page.
  const select = document.querySelector<HTMLSelectElement>("#fiscTmi")!.cloneNode(true) as HTMLSelectElement;
  select.id = "tbTmi";
  const name = node("label", "", "Ton taux marginal d'imposition");
  name.htmlFor = select.id;
  const choice = node("div", "champ");
  choice.append(name, select);
  const costs = node("div");
  const wrapper = node("div", "bareme");
  wrapper.append(choice, costs);
  body.appendChild(wrapper);
  select.addEventListener("change", () => {
    settingsSet("tax.tmi", select.value).then(context.reload).catch(report);
  });
  return {
    draw({ result }) {
      const found = result.comparison;
      if (document.activeElement !== select) select.value = found ? String(found.tmi) : "";
      if (!found) {
        costs.replaceChildren(empty("Choisis ton taux pour comparer."));
        return;
      }
      const lines = node("table", "donnees");
      const rows = node("tbody");
      rows.append(
        tr(td("Impôt au PFU", "g"), td(montant(found.pfu))),
        tr(td("Impôt au barème", "g"), td(montant(found.scale))),
      );
      lines.appendChild(rows);
      const gap = node("p");
      gap.appendChild(bracketSentence(found));
      costs.replaceChildren(lines, gap);
    },
  };
}

function rates(body: HTMLElement, _tile: unknown, context: Context): Mounted<Data> {
  let year = new Date().getFullYear();
  const ir = field("tbIr", "Impôt sur le revenu (%)", "number", () => `tax.rate_ir.${year}`, context);
  const ps = field("tbPs", "Prélèvements sociaux (%)", "number", () => `tax.rate_ps.${year}`, context);
  const sum = node("div", "tb-detail num");
  const wrapper = node("div", "taux tb-champs");
  wrapper.append(ir.box, ps.box);
  body.append(wrapper, sum);
  return {
    draw(data) {
      year = data.year;
      const found = data.result.rates;
      setValue(ir.input, String(found.ir));
      setValue(ps.input, String(found.ps));
      sum.textContent = `Prélèvement forfaitaire unique : ${RATE.format(found.ir + found.ps)} %`;
    },
  };
}

function peaSettings(body: HTMLElement, _tile: unknown, context: Context): Mounted<Data> {
  const prior = field("tbAvant", "", "number", () => perBroker("tax.pea_prior_deposits"), context);
  const opening = field("tbOuverture", "Date d'ouverture, si le PEA a été transféré", "date", () => perBroker("tax.pea_open_date"), context);
  const wrapper = node("div", "taux tb-champs");
  wrapper.append(prior.box, opening.box);
  body.appendChild(wrapper);
  return {
    draw({ result }) {
      prior.box.querySelector("label")!.textContent = `Versements faits avant ${brokerName()}`;
      setValue(prior.input, String(result.pea.priorDeposits));
      setValue(opening.input, result.pea.openDateSetting ?? "");
    },
  };
}

// ---- The catalogue ----

export const WIDGETS: Record<string, Widget> = {
  resume: {
    title: (year) => `Résumé ${year}`,
    help: "Les six chiffres de l'année",
    w: 4,
    h: 1,
    mount: simple(({ result }: Data) => [
      stats(
        taxFigures(result, montant, montantSigne).map((found) => [
          found.label,
          found.value,
          found.note,
          found.signed === undefined ? "" : sensPerso(found.signed),
        ]),
      ),
    ]),
  },
  impot: headline(5, "Impôt restant", "Ce qu'il resterait à payer, estimé"),
  pvcto: headline(0, "Plus-values CTO", "Gain net des ventes du compte-titres"),
  pvcrypto: headline(1, "Plus-values crypto", "Gain net des cessions de crypto"),
  bruts: headline(2, "Dividendes bruts", "Dividendes imposables, hors PEA"),
  interets: headline(3, "Intérêts", "Intérêts du compte espèces"),
  retenus: headline(4, "Impôts retenus", () => `Déjà prélevés par ${brokerName()}`),
  ventescto: {
    title: (year) => `Ventes du CTO en ${year}`,
    help: "Chaque vente et son résultat",
    w: 2,
    h: 3,
    mount: simple(({ result, year }: Data, _tile, context: Context) => {
      if (!result.ctoSales.length) return [empty(`Aucune vente sur le CTO en ${year}.`)];
      const net = result.summary.ctoNet;
      const rows = result.ctoSales.map((sale) => {
        const line = tr(
          td(dateFr(sale.day), "num g"),
          td(sale.name, "g"),
          td(qte(sale.qty)),
          td(montant(sale.proceeds)),
          td(montantSigne(sale.gain), signed(sale.gain)),
        );
        opens(line, sale.isin, context);
        return line;
      });
      rows.push(total(`Total ${year}`, 4, td(montantSigne(net), signed(net))));
      return [table(["Date", "Titre", "Quantité", "Cession", "+/− value"], rows)];
    }),
  },
  ventescrypto: {
    title: (year) => `Cessions de crypto en ${year}`,
    help: "Chaque cession et son résultat",
    w: 2,
    h: 3,
    mount: simple(({ result, year }: Data) => {
      if (!result.cryptoSales.length) return [empty(`Aucune cession de crypto-monnaie en ${year}.`)];
      const gain = result.summary.cryptoGain;
      const rows = result.cryptoSales.map((sale) =>
        tr(
          td(dateFr(sale.day), "num g"),
          td(sale.name, "g"),
          td(montant(sale.proceeds)),
          td(montant(sale.part)),
          td(montantSigne(sale.gain), signed(sale.gain)),
        ),
      );
      rows.push(total(`Total ${year}`, 4, td(montantSigne(gain), signed(gain))));
      const content: Node[] = [table(["Date", "Actif", "Cession", "Part imputée", "+/− value"], rows)];
      if (result.summary.cryptoExempt) {
        content.push(node("p", "tb-detail", "Cessions de l'année ≤ 305 € : exonéré."));
      }
      return content;
    }),
  },
  chaquevente: {
    title: (year) => `Résultat de chaque vente en ${year}`,
    help: "Les gains et pertes en barres, CTO et crypto",
    w: 2,
    h: 3,
    mount: simple(({ result, year }: Data) => {
      const sales = [...result.ctoSales, ...result.cryptoSales].sort((a, b) => a.day.localeCompare(b.day));
      if (!sales.length) return [empty(`Aucune vente en ${year}.`)];
      return [
        bars(
          sales.map((sale) => ({
            label: `${sale.day.slice(8)}/${sale.day.slice(5, 7)}`,
            value: sale.gain,
            lines: () => [
              title(sale.name),
              row("Vendu le", dateFr(sale.day)),
              row("Résultat", montantSigne(sale.gain), sensPerso(sale.gain)),
            ],
          })),
          false,
        ),
      ];
    }),
  },
  revenus: {
    title: (year) => `Dividendes et intérêts ${year}`,
    help: "Brut, impôts retenus et net reçu",
    w: 2,
    h: 2,
    mount: simple(({ result, year }: Data) =>
      result.income.length
        ? [
            table(
              ["Origine", "Brut", "Retenus", "Net reçu"],
              result.income.map((line) =>
                tr(td(line.label, "g"), td(montant(line.gross)), td(montant(line.withheld)), td(montant(line.net))),
              ),
            ),
          ]
        : [empty(`Aucun dividende ni intérêt en ${year}.`)],
    ),
  },
  reports: {
    title: "Moins-values à reporter",
    help: "Ce qu'il reste à imputer, et jusqu'à quand",
    w: 2,
    h: 2,
    mount: simple(({ result, year }: Data) => {
      if (!result.carry.length) return [empty("Aucune moins-value à reporter.")];
      const rows = result.carry.map((loss) => {
        const line = tr(
          td(String(loss.year), "g"),
          td(montant(loss.amount)),
          td(montant(loss.used)),
          td(montant(loss.left)),
          td(String(loss.usableUntil)),
        );
        if (loss.usableUntil === result.currentYear) {
          line.lastElementChild!.appendChild(node("div", "dernier", "Dernière année d'usage"));
        }
        if (loss.usableUntil < year) {
          line.className = "vendu";
          line.title = "Cette moins-value n'est plus utilisable.";
        }
        return line;
      });
      return [table(["Année", "Moins-value", "Imputée", "Reste", "Jusqu'en"], rows)];
    }),
  },
  pea: {
    title: "Mon PEA",
    help: "Ancienneté, plafond et impôt d'un retrait",
    w: 2,
    h: 3,
    mount: simple(({ result }: Data) => {
      const text = node("p", "tb-detail");
      text.appendChild(peaSentence(result));
      return [stats(peaStats(result)), ceiling(result.pea.deposits), text];
    }),
  },
  cinqans: {
    title: "Cinq ans du PEA",
    help: "La date, et le temps qu'il reste",
    w: 1,
    h: 1,
    mount: simple(({ result }: Data) => {
      const [, value, note] = peaStats(result)[2];
      return figure(value, note ?? "");
    }),
  },
  versements: {
    title: "Versements au PEA",
    help: "Où tu en es du plafond",
    w: 1,
    h: 1,
    mount: simple(({ result }: Data) => [
      ...figure(montant(result.pea.deposits, 0), `reste ${montant(result.pea.ceilingLeft, 0)} sur 150 000 €`),
      ceiling(result.pea.deposits),
    ]),
  },
  latent: {
    title: "Si je vendais aujourd'hui (CTO)",
    help: "Plus-value latente et impôt de chaque ligne",
    w: 2,
    h: 3,
    mount: simple(({ result }: Data, _tile, context: Context) => {
      const { lines, latent, tax } = result.whatIf;
      if (!lines.length) return [empty("Aucune ligne détenue sur le CTO.")];
      const rows = lines.map((entry) => {
        const line = tr(
          td(entry.name, "g"),
          td(montant(entry.value)),
          td(nombre(entry.pmp)),
          td(montantSigne(entry.latent), signed(entry.latent)),
          td(entry.latent > 0 ? montant(entry.tax) : "—"),
        );
        opens(line, entry.isin, context);
        return line;
      });
      rows.push(total("Tout vendre", 3, td(montantSigne(latent), signed(latent)), td(montant(tax))));
      return [table(["Titre", "Valeur", "PMP", "Latent", "Impôt"], rows)];
    }),
  },
  toutvendre: {
    title: "Impôt si je vendais tout",
    help: "Tout le CTO, pertes et gains compensés",
    w: 1,
    h: 1,
    mount: simple(({ result }: Data) => {
      const { latent, tax } = result.whatIf;
      const detail = node("span");
      detail.append("CTO, latent ", node("span", signed(latent), montantSigne(latent)));
      return figure(montant(tax), detail);
    }),
  },
  simulateur: {
    title: "Simuler une vente",
    help: "Une ligne du CTO, une crypto ou un retrait du PEA",
    w: 2,
    h: 5,
    needs: "simulator",
    once: true,
    mount: (body, _tile, context) => {
      const { simulator } = context;
      // A damaged setting could ask for it twice.
      if (simulator.closest(".tb-corps")) return { draw: () => {} };
      const home = document.createComment("simulateur");
      simulator.before(home);
      body.appendChild(simulator);
      return { draw: () => {}, destroy: () => home.replaceWith(simulator) };
    },
  },
  bareme: {
    title: (year) => `PFU ou barème ${year}`,
    help: "Lequel coûte le moins avec ton taux",
    w: 1,
    h: 3,
    once: true,
    mount: bracket,
  },
  declaration: {
    title: (year) => `Ma déclaration ${year}`,
    help: "Les cases et formulaires d'une année terminée",
    w: 3,
    h: 5,
    mount: simple(({ result }: Data) => {
      if (!result.declaration) {
        return [empty("L'aide à la déclaration apparaît pour une année terminée : choisis-en une ci-dessus.")];
      }
      const wrapper = node("div", "declaration");
      wrapper.append(...declarationNodes(result.declaration, montant, "donnees"));
      return [wrapper];
    }),
  },
  taux: {
    title: (year) => `Taux utilisés en ${year}`,
    help: "Impôt sur le revenu et prélèvements sociaux",
    w: 1,
    h: 2,
    once: true,
    mount: rates,
  },
  reglagespea: {
    title: "Réglages du PEA",
    help: "Versements d'avant et date d'ouverture",
    w: 1,
    h: 2,
    once: true,
    mount: peaSettings,
  },
};
