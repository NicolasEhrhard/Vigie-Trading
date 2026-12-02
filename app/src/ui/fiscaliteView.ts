import {
  errorText,
  openFolder,
  settingsSet,
  taxExport,
  taxYear,
  type TaxYear,
} from "../api";
import { dateFr, montant, montantSigne, nombre, parisDay, qte, sensPerso } from "../format";

const PEA_CEILING = 150_000;
const SAVE_DELAY_MS = 500;
const TOAST_MS = 6000;
const RATE = new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 2 });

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

function cell(text: string, className = "num"): HTMLTableCellElement {
  return node("td", className, text);
}

function rowOf(...cells: HTMLTableCellElement[]): HTMLTableRowElement {
  const created = node("tr");
  created.append(...cells);
  return created;
}

function emptyRow(columns: number, text: string): HTMLTableRowElement {
  const empty = cell(text, "vide");
  empty.colSpan = columns;
  return rowOf(empty);
}

function totalRow(columns: number, label: string, value: HTMLTableCellElement): HTMLTableRowElement {
  const first = cell(label, "");
  first.colSpan = columns - 1;
  return rowOf(first, value);
}

/** Text and bold values in one line, without HTML. */
function sentence(parts: (string | { bold: string })[]): DocumentFragment {
  const fragment = document.createDocumentFragment();
  for (const part of parts) {
    fragment.append(typeof part === "string" ? part : node("b", "num", part.bold));
  }
  return fragment;
}

/** Years and months between two `YYYY-MM-DD` days. */
function age(from: string, to: string): string {
  const [fromYear, fromMonth, fromDate] = from.split("-").map(Number);
  const [toYear, toMonth, toDate] = to.split("-").map(Number);
  let months = (toYear - fromYear) * 12 + (toMonth - fromMonth) - (toDate < fromDate ? 1 : 0);
  months = Math.max(0, months);
  const years = Math.floor(months / 12);
  return `${years} an${years > 1 ? "s" : ""} et ${months % 12} mois`;
}

/** Before 1 June the declaration of the previous year is the one that matters. */
function defaultYear(): number {
  const today = parisDay(Date.now() / 1000);
  const year = Number(today.slice(0, 4));
  return today < `${year}-06-01` ? year - 1 : year;
}

/** The Fiscalité view: the tax estimate of one calendar year. */
export function createFiscaliteView() {
  const years = find("#fiscAnnee");
  const exportButton = find<HTMLButtonElement>("#fiscExporter");
  const summary = find("#fiscResume");
  const ctoBody = find("#fiscCto");
  const ctoTotal = find("#fiscCtoTotal");
  const cryptoBody = find("#fiscCrypto");
  const cryptoTotal = find("#fiscCryptoTotal");
  const incomeBody = find("#fiscRevenus");
  const lossesBody = find("#fiscPertes");
  const peaStats = find("#fiscPea");
  const ceiling = find("#fiscPlafond");
  const ceilingText = find("#fiscPlafondTexte");
  const whatIfBody = find("#fiscSimulation");
  const whatIfTotal = find("#fiscSimTotal");
  const flatRate = find("#fiscPfu");
  const prior = find<HTMLInputElement>("#fiscAvant");
  const opening = find<HTMLInputElement>("#fiscOuverture");
  const incomeTax = find<HTMLInputElement>("#fiscIr");
  const socialLevies = find<HTMLInputElement>("#fiscPs");
  const toast = find("#fiscToast");

  /** Chosen by the user; until then, the year of the next declaration. */
  let year: number | null = null;
  let chosen = false;
  // Only the answer to the latest request is drawn.
  let ticket = 0;
  let toastTimer: number | undefined;

  function renderYears(result: TaxYear, shown: number): void {
    const list = result.years.includes(shown)
      ? result.years
      : [...result.years, shown].sort((a, b) => a - b);
    years.replaceChildren(
      ...list.map((value) => {
        const choice = node("button", "", String(value));
        choice.type = "button";
        choice.dataset.a = String(value);
        choice.setAttribute("aria-pressed", String(value === shown));
        return choice;
      }),
    );
  }

  function renderSummary(result: TaxYear): void {
    const { summary: figures, rates } = result;
    const sales = figures.ctoSales;
    const total = rates.ir + rates.ps;
    const crypto = figures.cryptoExempt
      ? ["Exonérées", `cessions ${montant(figures.cryptoProceeds)} ≤ 305 €`]
      : [montantSigne(figures.cryptoNet), `cessions ${montant(figures.cryptoProceeds)}`];
    const cases: [string, string, string, string][] = [
      ["Plus-values nettes du CTO", montantSigne(figures.ctoNet), `${sales} vente${sales > 1 ? "s" : ""}`, sensPerso(figures.ctoNet)],
      ["Plus-values crypto", crypto[0], crypto[1], figures.cryptoExempt ? "" : sensPerso(figures.cryptoNet)],
      ["Dividendes bruts imposables", montant(figures.dividendsGross), "hors PEA", ""],
      ["Intérêts", montant(figures.interestGross), "compte espèces", ""],
      ["Impôts déjà retenus", montant(figures.withheld), "par Trade Republic", ""],
      ["Impôt restant estimé", montant(figures.taxLeft), `au taux de ${RATE.format(total)} %`, ""],
    ];
    summary.replaceChildren(
      ...cases.map(([label, value, note, tone]) => {
        const box = node("div");
        box.append(node("div", "lib", label), node("div", `g num ${tone}`, value), node("div", "p num", note));
        return box;
      }),
    );
  }

  function renderCto(result: TaxYear, shown: number): void {
    const sales = result.ctoSales;
    ctoBody.replaceChildren(
      ...(sales.length
        ? sales.map((sale) =>
            rowOf(
              cell(dateFr(sale.day)),
              cell(sale.name, "g"),
              cell(qte(sale.qty)),
              cell(montant(sale.proceeds)),
              cell(nombre(sale.pmp)),
              cell(montant(sale.cost)),
              cell(montantSigne(sale.gain), `num ${sensPerso(sale.gain)}`),
            ),
          )
        : [emptyRow(7, `Aucune vente sur le CTO en ${shown}.`)]),
    );
    const net = result.summary.ctoNet;
    ctoTotal.replaceChildren(
      ...(sales.length
        ? [totalRow(7, `Total ${shown}`, cell(montantSigne(net), `num ${sensPerso(net)}`))]
        : []),
    );
  }

  function renderCrypto(result: TaxYear, shown: number): void {
    const sales = result.cryptoSales;
    cryptoBody.replaceChildren(
      ...(sales.length
        ? sales.map((sale) =>
            rowOf(
              cell(dateFr(sale.day)),
              cell(sale.name, "g"),
              cell(montant(sale.proceeds)),
              cell(montant(sale.portfolioValue)),
              cell(montant(sale.acquisitionBefore)),
              cell(montant(sale.part), "num formule"),
              cell(montantSigne(sale.gain), `num ${sensPerso(sale.gain)}`),
            ),
          )
        : [emptyRow(7, `Aucune cession de crypto-monnaie en ${shown}.`)]),
    );
    const gain = result.summary.cryptoGain;
    const exempt = result.summary.cryptoExempt ? " · cessions de l'année ≤ 305 € : exonéré" : "";
    cryptoTotal.replaceChildren(
      ...(sales.length
        ? [totalRow(7, `Total ${shown}${exempt}`, cell(montantSigne(gain), `num ${sensPerso(gain)}`))]
        : []),
    );
  }

  function renderIncome(result: TaxYear, shown: number): void {
    incomeBody.replaceChildren(
      ...(result.income.length
        ? result.income.map((line) =>
            rowOf(
              cell(line.label, "g"),
              cell(montant(line.gross)),
              cell(montant(line.withheld)),
              cell(montant(line.net)),
            ),
          )
        : [emptyRow(4, `Aucun dividende ni intérêt en ${shown}.`)]),
    );
  }

  function renderLosses(result: TaxYear, shown: number): void {
    lossesBody.replaceChildren(
      ...(result.carry.length
        ? result.carry.map((loss) => {
            const line = rowOf(
              cell(String(loss.year), "g"),
              cell(montant(loss.amount)),
              cell(montant(loss.used)),
              cell(montant(loss.left)),
              cell(String(loss.usableUntil)),
            );
            if (loss.usableUntil < shown) {
              line.className = "vendu";
              line.title = "Cette moins-value n'est plus utilisable.";
            }
            return line;
          })
        : [emptyRow(5, "Aucune moins-value à reporter.")]),
    );
  }

  function renderPea(result: TaxYear): void {
    const { pea } = result;
    const today = parisDay(Date.now() / 1000);
    const given = pea.openDateSetting !== null && pea.openDateSetting === pea.opened;
    const stats: [string, string][] = [
      [given ? "Ouverture du plan" : "Premier versement", pea.opened ? dateFr(pea.opened) : "—"],
      ["Ancienneté", pea.opened ? age(pea.opened, today) : "—"],
      ["Cinq ans le", pea.fiveYears ? dateFr(pea.fiveYears) : "—"],
      ["Valeur actuelle", montant(pea.value, 0)],
    ];
    peaStats.replaceChildren(
      ...stats.map(([label, value]) => {
        const box = node("div");
        box.append(node("div", "lib", label), node("div", "v num", value));
        return box;
      }),
    );
    ceiling.style.width = `${Math.min(100, Math.max(0, (pea.deposits / PEA_CEILING) * 100))}%`;
    const rate = pea.beforeFiveYears ? result.rates.ir + result.rates.ps : result.rates.ps;
    const withdrawal: (string | { bold: string })[] =
      pea.gain > 0
        ? pea.beforeFiveYears
          ? [
              " Si tu retirais aujourd'hui, avant cinq ans, le gain de ",
              montant(pea.gain, 0),
              ` serait imposé à ${RATE.format(rate)} %, soit environ `,
              { bold: montant(pea.withdrawalTax, 0) },
              ", et le plan serait clos.",
            ]
          : [
              " Si tu retirais aujourd'hui, après cinq ans, le gain de ",
              montant(pea.gain, 0),
              ` serait soumis aux seuls prélèvements sociaux (${RATE.format(rate)} %), soit environ `,
              { bold: montant(pea.withdrawalTax, 0) },
              ".",
            ]
        : [" Si tu retirais aujourd'hui, il n'y aurait pas de gain à imposer."];
    ceilingText.replaceChildren(
      sentence([
        "Versements : ",
        { bold: montant(pea.deposits, 0) },
        " sur un plafond de 150 000 €, reste ",
        montant(pea.ceilingLeft, 0),
        ".",
        ...withdrawal,
      ]),
    );
  }

  function renderWhatIf(result: TaxYear): void {
    const { lines, latent, tax } = result.whatIf;
    whatIfBody.replaceChildren(
      ...(lines.length
        ? lines.map((line) =>
            rowOf(
              cell(line.name, "g"),
              cell(qte(line.qty)),
              cell(montant(line.value)),
              cell(nombre(line.pmp)),
              cell(montantSigne(line.latent), `num ${sensPerso(line.latent)}`),
              cell(line.latent > 0 ? montant(line.tax) : "—"),
            ),
          )
        : [emptyRow(6, "Aucune ligne détenue sur le CTO.")]),
    );
    whatIfTotal.replaceChildren(
      ...(lines.length
        ? [
            rowOf(
              Object.assign(cell("Tout vendre, pertes et gains compensés", ""), { colSpan: 4 }),
              cell(montantSigne(latent), `num ${sensPerso(latent)}`),
              cell(montant(tax)),
            ),
          ]
        : []),
    );
  }

  /** A field that the user is typing in keeps what was typed. */
  function setValue(input: HTMLInputElement, value: string): void {
    if (document.activeElement !== input) input.value = value;
  }

  function renderFields(result: TaxYear): void {
    setValue(prior, String(result.pea.priorDeposits));
    setValue(opening, result.pea.openDateSetting ?? "");
    setValue(incomeTax, String(result.rates.ir));
    setValue(socialLevies, String(result.rates.ps));
    flatRate.textContent = `Total : ${RATE.format(result.rates.ir + result.rates.ps)} %`;
  }

  function render(result: TaxYear, shown: number): void {
    renderYears(result, shown);
    renderSummary(result);
    renderCto(result, shown);
    renderCrypto(result, shown);
    renderIncome(result, shown);
    renderLosses(result, shown);
    renderPea(result);
    renderWhatIf(result);
    renderFields(result);
  }

  async function refresh(): Promise<void> {
    const mine = ++ticket;
    let wanted = year ?? defaultYear();
    let result = await taxYear(wanted);
    if (mine !== ticket) return;
    // Nothing happened in the default year: show the latest year that has operations.
    if (!chosen && result.years.length && !result.years.includes(wanted)) {
      wanted = [...result.years].reverse().find((value) => value <= wanted) ?? result.years[result.years.length - 1];
      result = await taxYear(wanted);
      if (mine !== ticket) return;
    }
    year = wanted;
    render(result, wanted);
  }

  function say(text: string, path?: string): void {
    window.clearTimeout(toastTimer);
    toast.replaceChildren(text);
    if (path) {
      const open = node("button", "bouton", "Ouvrir le dossier");
      open.type = "button";
      open.addEventListener("click", () => {
        openFolder(path).catch((error) => say(errorText(error)));
      });
      toast.append(open);
    }
    toast.dataset.ouvert = "true";
    toastTimer = window.setTimeout(() => {
      toast.dataset.ouvert = "false";
    }, TOAST_MS);
  }

  years.addEventListener("click", (event) => {
    const value = Number((event.target as Element).closest("button")?.dataset.a);
    if (!value || value === year) return;
    year = value;
    chosen = true;
    refresh().catch(report);
  });

  exportButton.addEventListener("click", () => {
    const shown = year ?? defaultYear();
    exportButton.disabled = true;
    taxExport(shown)
      .then((path) => say(`Fichier enregistré : ${path}`, path))
      .catch((error) => say(errorText(error)))
      .finally(() => {
        exportButton.disabled = false;
      });
  });

  /** Saves a field 500 ms after the last keystroke, then computes the view again. */
  function save(input: HTMLInputElement, key: () => string): void {
    let timer: number | undefined;
    input.addEventListener("input", () => {
      window.clearTimeout(timer);
      const target = key();
      const value = input.value;
      timer = window.setTimeout(() => {
        settingsSet(target, value)
          .then(refresh)
          .catch(report);
      }, SAVE_DELAY_MS);
    });
  }
  save(prior, () => "tax.pea_prior_deposits");
  save(opening, () => "tax.pea_open_date");
  save(incomeTax, () => `tax.rate_ir.${year ?? defaultYear()}`);
  save(socialLevies, () => `tax.rate_ps.${year ?? defaultYear()}`);

  return { refresh };
}

function report(error: unknown): void {
  console.error(error);
}
