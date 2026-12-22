import {
  errorText,
  openFolder,
  settingsSet,
  taxExport,
  taxSimulate,
  taxYear,
  type SimKind,
  type SimRequest,
  type Simulator,
  type TaxScreen,
  type TaxYear,
  brokerNow,
  perBroker,
} from "../api";
import { dateFr, estDiscret, montant, montantSigne, nombre, onDiscret, parisDay, qte, sensPerso } from "../format";
import { brokerName, connectionsNow, onConnectionsView } from "../marche";
import { declarationNodes, imprimerFiscalite, taxFigures } from "./rapport";

export const PEA_CEILING = 150_000;
export const SAVE_DELAY_MS = 500;
const TOAST_MS = 6000;
export const RATE = new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 2 });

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
export function sentence(parts: (string | { bold: string })[]): DocumentFragment {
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

/** « dans 1 an, 4 mois et 12 jours ». */
function within(left: NonNullable<TaxScreen["peaCountdown"]>): string {
  const parts = [
    left.years && `${left.years} an${left.years > 1 ? "s" : ""}`,
    left.months && `${left.months} mois`,
    left.days && `${left.days} jour${left.days > 1 ? "s" : ""}`,
  ].filter(Boolean) as string[];
  const last = parts.pop();
  return `dans ${parts.length ? `${parts.join(", ")} et ` : ""}${last}`;
}

/** Before 1 June the declaration of the previous year is the one that matters. */
function defaultYear(): number {
  const today = parisDay(Date.now() / 1000);
  const year = Number(today.slice(0, 4));
  return today < `${year}-06-01` ? year - 1 : year;
}

/** A field that the user is typing in keeps what was typed. */
export function setValue(input: HTMLInputElement, value: string): void {
  if (document.activeElement !== input) input.value = value;
}

/** A number as typed in France, without more than eight decimals. */
const plain = (value: number) =>
  Number.isFinite(value) ? String(Math.round(value * 1e8) / 1e8).replace(".", ",") : "";

/** What a field holds, with a comma or a point; `NaN` when it is not a number. */
function typed(input: HTMLInputElement): number {
  const text = input.value.trim().replace(",", ".");
  const value = Number(text);
  return text && value >= 0 ? value : Number.NaN;
}

/** The four figures of the PEA. */
export function peaStats(result: TaxScreen): [label: string, value: string, note?: string][] {
  const { pea } = result;
  const today = parisDay(Date.now() / 1000);
  const given = pea.openDateSetting !== null && pea.openDateSetting === pea.opened;
  const since = pea.fiveYears ? `depuis le ${dateFr(pea.fiveYears)}` : "";
  const left = result.peaCountdown ? within(result.peaCountdown) : since;
  return [
    [given ? "Ouverture du plan" : "Premier versement", pea.opened ? dateFr(pea.opened) : "—"],
    ["Ancienneté", pea.opened ? age(pea.opened, today) : "—"],
    ["Cinq ans le", pea.fiveYears ? dateFr(pea.fiveYears) : "—", left],
    ["Valeur actuelle", montant(pea.value, 0)],
  ];
}

/** The deposits of the PEA against its ceiling, and what a withdrawal would cost. */
export function peaSentence(result: TaxScreen): DocumentFragment {
  const { pea } = result;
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
  return sentence([
    "Versements : ",
    { bold: montant(pea.deposits, 0) },
    " sur un plafond de 150 000 €, reste ",
    montant(pea.ceilingLeft, 0),
    ".",
    ...withdrawal,
  ]);
}

/** Which of the flat rate and the scale costs less. */
export function bracketSentence(found: NonNullable<TaxScreen["comparison"]>): DocumentFragment {
  const start = `Avec un taux marginal de ${RATE.format(found.tmi)} %, `;
  return sentence(
    Math.abs(found.gap) < 0.005
      ? [start, "le barème et le PFU coûteraient la même chose."]
      : [
          start,
          "le barème coûterait ",
          { bold: montant(Math.abs(found.gap)) },
          ` de ${found.gap > 0 ? "plus" : "moins"} que le PFU.`,
        ],
  );
}

/** « Simuler une vente » (PLAN-4 § 5.9 a). It only reads: nothing is kept or changed. */
function createSimulator() {
  const choice = find("#simChoix");
  const nothing = find("#simVide");
  const form = find("#simSaisie");
  const lineSelect = find<HTMLSelectElement>("#simLigne");
  const slider = find<HTMLInputElement>("#simCurseur");
  const qtyField = find<HTMLInputElement>("#simQte");
  const qtyHeld = find("#simDetenu");
  const priceField = find<HTMLInputElement>("#simCours");
  const amountField = find<HTMLInputElement>("#simMontant");
  const amountHeld = find("#simValeur");
  const results = find("#simResultat");
  const sentences = find("#simPhrases");
  const lossesZone = find("#simReport");
  const losses = find("#simPertes");

  let kind: SimKind = "CTO";
  let isin = "";
  // `null` until the user changes them: the whole line, at the price of now.
  let qty: number | null = null;
  let price: number | null = null;
  let amount: number | null = null;
  let choices: Simulator | null = null;
  let listed = "";
  let ticket = 0;

  const lines = () => (kind === "CRYPTO" ? choices?.crypto : choices?.cto) ?? [];
  const selected = () => lines().find((line) => line.isin === isin) ?? lines()[0];

  /** Puts the slider on a quantity: by whole shares only when the quantity is one. */
  function setSlider(value: number): void {
    const held = selected()?.qty ?? 0;
    slider.max = String(held);
    slider.step = Number.isInteger(held) && Number.isInteger(value) ? "1" : "any";
    slider.value = String(Math.min(value, held) || 0);
  }

  /** The sale described by the fields, when they describe one. */
  function asked(): SimRequest | null {
    if (!choices) return null;
    if (kind === "PEA") {
      const wanted = amount ?? choices.peaValue;
      return wanted > 0 ? { kind, amount: wanted } : null;
    }
    const line = selected();
    if (!line) return null;
    const wanted = qty ?? line.qty;
    const at = price ?? line.price;
    return wanted > 0 && at >= 0
      ? { kind, isin: line.isin, qty: Math.min(wanted, line.qty), price: at }
      : null;
  }

  function renderForm(): void {
    if (!choices) return;
    for (const button of choice.querySelectorAll("button")) {
      button.setAttribute("aria-pressed", String(button.dataset.s === kind));
    }
    const empty =
      kind === "PEA"
        ? choices.peaValue > 0
          ? ""
          : "Le PEA ne contient rien à retirer."
        : lines().length
          ? ""
          : kind === "CTO"
            ? "Aucune ligne détenue sur le CTO."
            : "Aucune crypto-monnaie détenue.";
    nothing.textContent = empty;
    nothing.hidden = !empty;
    form.hidden = !!empty;
    for (const field of form.querySelectorAll<HTMLElement>(".champ")) {
      field.hidden = (field.dataset.pour === "PEA") !== (kind === "PEA");
    }
    // Quantities and amounts of the user are not readable in discreet mode.
    for (const field of [qtyField, amountField]) field.classList.toggle("masque", estDiscret());
    if (kind === "PEA") {
      setValue(amountField, plain(amount ?? Math.round(choices.peaValue * 100) / 100));
      amountHeld.textContent = `sur ${montant(choices.peaValue)}`;
      return;
    }
    const line = selected();
    if (!line) return;
    // The list is only rebuilt when it changes, so that it stays open under the mouse.
    const key = lines().map((found) => `${found.isin}${found.name}`).join("|");
    if (key !== listed) {
      listed = key;
      lineSelect.replaceChildren(
        ...lines().map((found) => Object.assign(node("option", "", found.name), { value: found.isin })),
      );
    }
    lineSelect.value = line.isin;
    setSlider(qty ?? line.qty);
    setValue(qtyField, plain(qty ?? line.qty));
    qtyHeld.textContent = `sur ${qte(line.qty)}`;
    setValue(priceField, plain(price ?? line.price));
  }

  type Row = [label: string, value: string, tone?: string, note?: string];

  function renderResult(found: Simulator | null): void {
    const result = found?.result;
    const rows: Row[] = [];
    const notes: string[] = [];
    lossesZone.hidden = result?.kind !== "CTO";
    if (found && result) {
      const rate = RATE.format(found.rates.ir + found.rates.ps);
      const tax = (extra: number): Row =>
        extra < -0.005
          ? [`Impôt en moins au PFU (${rate} %)`, montant(-extra)]
          : [`Impôt supplémentaire au PFU (${rate} %)`, montant(Math.max(0, extra))];
      const signed = (label: string, value: number): Row => [label, montantSigne(value), sensPerso(value)];
      if (result.kind === "CTO") {
        rows.push(
          ["Prix de vente", montant(result.proceeds)],
          ["Prix de revient (PMP)", montant(result.cost), "", `${nombre(result.pmp)} € par titre`],
          signed("Plus ou moins-value", result.gain),
          signed(`Résultat déjà réalisé en ${found.year}`, result.realized),
          ["Imputé sur le résultat de l'année", montant(result.againstYear)],
          result.againstCarry < -0.005
            ? ["Moins-values reportées rendues disponibles", montant(-result.againstCarry)]
            : ["Imputé sur les moins-values reportées", montant(Math.max(0, result.againstCarry))],
          tax(result.extraTax),
        );
        losses.replaceChildren(
          ...(result.left.length
            ? result.left.map((loss) =>
                rowOf(cell(String(loss.year), "g"), cell(montant(loss.left)), cell(String(loss.usableUntil))),
              )
            : [emptyRow(3, "Aucune moins-value à reporter.")]),
        );
      } else if (result.kind === "CRYPTO") {
        rows.push(
          ["Prix de vente", montant(result.proceeds)],
          ["Valeur actuelle du portefeuille crypto", montant(result.portfolioValue)],
          ["Prix total d'acquisition actuel", montant(result.acquisition)],
          ["Part imputée", montant(result.part)],
          signed("Plus ou moins-value", result.gain),
          [`Cessions déjà faites en ${found.year}`, montant(result.yearProceeds)],
          [`Cessions de ${found.year} avec cette vente`, montant(result.totalProceeds)],
          tax(result.extraTax),
        );
        if (result.crosses) {
          notes.push("Avec cette vente, tes cessions de l'année dépasseraient 305 € : toutes deviendraient imposables.");
        } else if (result.exempt) {
          notes.push("Avec cette vente, tes cessions de l'année resteraient à 305 € ou moins : exonérées.");
        }
      } else {
        const label = result.closesPlan ? "Impôt au PFU" : "Prélèvements sociaux";
        rows.push(
          ["Montant du retrait", montant(result.amount)],
          signed("Part de gain", result.gainPart),
          [`${label} (${RATE.format(result.rate)} %)`, montant(result.tax)],
        );
        if (result.closesPlan) notes.push("Ce retrait fermerait le plan.");
      }
    }
    results.replaceChildren(
      ...rows.map(([label, value, tone, note]) => {
        const name = cell(label, "g");
        if (note) name.appendChild(node("div", "tres-discret", note));
        return rowOf(name, cell(value, `num ${tone ?? ""}`));
      }),
    );
    sentences.replaceChildren(...notes.map((note) => node("p", "", note)));
  }

  async function compute(): Promise<void> {
    const mine = ++ticket;
    const request = asked();
    const found = request ? await taxSimulate(request) : null;
    if (mine === ticket) renderResult(found);
  }

  /** The lines and prices of now, then the simulation again. */
  async function refresh(): Promise<void> {
    const mine = ++ticket;
    const found = await taxSimulate(null);
    if (mine !== ticket) return;
    choices = found;
    renderForm();
    await compute();
  }

  function changed(): void {
    renderForm();
    compute().catch(report);
  }

  choice.addEventListener("click", (event) => {
    const wanted = (event.target as Element).closest("button")?.dataset.s as SimKind | undefined;
    if (!wanted || wanted === kind) return;
    kind = wanted;
    isin = "";
    qty = price = amount = null;
    listed = "";
    changed();
  });
  lineSelect.addEventListener("change", () => {
    isin = lineSelect.value;
    qty = price = null;
    changed();
  });
  slider.addEventListener("input", () => {
    // Six decimals are enough when dragging; the end of the slider is all that is held.
    const held = selected()?.qty ?? 0;
    const found = Number(slider.value);
    qty = found >= held ? held : Math.round(found * 1e6) / 1e6;
    qtyField.value = plain(qty);
    compute().catch(report);
  });
  qtyField.addEventListener("input", () => {
    qty = typed(qtyField);
    setSlider(qty);
    compute().catch(report);
  });
  // Once typed, more than held is brought back to what is held.
  qtyField.addEventListener("change", () => {
    const held = selected()?.qty;
    if (qty !== null && held !== undefined && qty > held) {
      qty = held;
      qtyField.value = plain(held);
    }
  });
  priceField.addEventListener("input", () => {
    price = typed(priceField);
    compute().catch(report);
  });
  amountField.addEventListener("input", () => {
    amount = typed(amountField);
    compute().catch(report);
  });

  return { refresh };
}

/** The Fiscalité view: the tax estimate of one calendar year. */
export function createFiscaliteView() {
  const years = find("#fiscAnnee");
  const exportButton = find<HTMLButtonElement>("#fiscExporter");
  const pdfButton = find<HTMLButtonElement>("#fiscPdf");
  const declarationZone = find("#fiscDeclaration");
  const summary = find("#fiscResume");
  const ctoBody = find("#fiscCto");
  const ctoTotal = find("#fiscCtoTotal");
  const cryptoBody = find("#fiscCrypto");
  const cryptoTotal = find("#fiscCryptoTotal");
  const incomeBody = find("#fiscRevenus");
  const lossesBody = find("#fiscPertes");
  const peaStatsBox = find("#fiscPea");
  const ceiling = find("#fiscPlafond");
  const ceilingText = find("#fiscPlafondTexte");
  const whatIfBody = find("#fiscSimulation");
  const whatIfTotal = find("#fiscSimTotal");
  const flatRate = find("#fiscPfu");
  const deadline = find("#fiscEcheance");
  const leveraged = find("#fiscLevier");
  const bracket = find<HTMLSelectElement>("#fiscTmi");
  const bracketBody = find("#fiscBareme");
  const bracketGap = find("#fiscEcart");
  const prior = find<HTMLInputElement>("#fiscAvant");
  const opening = find<HTMLInputElement>("#fiscOuverture");
  const incomeTax = find<HTMLInputElement>("#fiscIr");
  const socialLevies = find<HTMLInputElement>("#fiscPs");
  const toast = find("#fiscToast");
  const simulator = createSimulator();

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

  function renderSummary(result: TaxScreen): void {
    summary.replaceChildren(
      ...taxFigures(result, montant, montantSigne).map((figure) => {
        const tone = figure.signed === undefined ? "" : sensPerso(figure.signed);
        const box = node("div");
        box.append(node("div", "lib", figure.label), node("div", `g num ${tone}`, figure.value), node("div", "p num", figure.note));
        return box;
      }),
    );
  }

  function renderDeclaration(result: TaxScreen): void {
    const found = result.declaration;
    declarationZone.hidden = !found;
    declarationZone.replaceChildren(
      ...(found
        ? [node("h2", "", `Pour ta déclaration ${found.year}`), ...declarationNodes(found, montant, "donnees")]
        : []),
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

  function renderDeadline(result: TaxScreen): void {
    deadline.hidden = result.expiring <= 0.005;
    deadline.textContent = `${montant(result.expiring)} de moins-values ne seront plus utilisables après le 31 décembre ${result.currentYear}.`;
  }

  function renderLosses(result: TaxScreen, shown: number): void {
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
            if (loss.usableUntil === result.currentYear) {
              line.lastElementChild!.appendChild(node("div", "dernier", "Dernière année d'usage"));
            }
            if (loss.usableUntil < shown) {
              line.className = "vendu";
              line.title = "Cette moins-value n'est plus utilisable.";
            }
            return line;
          })
        : [emptyRow(5, "Aucune moins-value à reporter.")]),
    );
  }

  function renderPea(result: TaxScreen): void {
    peaStatsBox.replaceChildren(
      ...peaStats(result).map(([label, value, note]) => {
        const box = node("div");
        box.append(node("div", "lib", label), node("div", "v num", value));
        if (note) box.append(node("div", "tres-discret num", note));
        return box;
      }),
    );
    ceiling.style.width = `${Math.min(100, Math.max(0, (result.pea.deposits / PEA_CEILING) * 100))}%`;
    ceilingText.replaceChildren(peaSentence(result));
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

  /** « PFU ou barème » (PLAN-4 § 5.9 b). */
  function renderBracket(result: TaxScreen): void {
    const found = result.comparison;
    if (document.activeElement !== bracket) bracket.value = found ? String(found.tmi) : "";
    bracketGap.hidden = !found;
    if (!found) {
      bracketBody.replaceChildren();
      return;
    }
    bracketBody.replaceChildren(
      rowOf(cell("Impôt au PFU", "g"), cell(montant(found.pfu))),
      rowOf(cell("Impôt au barème", "g"), cell(montant(found.scale))),
    );
    bracketGap.replaceChildren(bracketSentence(found));
  }

  function renderFields(result: TaxYear): void {
    setValue(prior, String(result.pea.priorDeposits));
    setValue(opening, result.pea.openDateSetting ?? "");
    setValue(incomeTax, String(result.rates.ir));
    setValue(socialLevies, String(result.rates.ps));
    flatRate.textContent = `Total : ${RATE.format(result.rates.ir + result.rates.ps)} %`;
  }

  /** The broker named by the texts of the page: the figures are those of the one on screen. */
  const standard = find("#fiscBandeau").textContent!;
  function renderBroker(): void {
    const name = brokerName();
    document.querySelectorAll("[data-courtier]").forEach((span) => (span.textContent = name));
    const text =
      brokerNow() === "tr"
        ? standard
        : `Estimation calculée à partir des opérations ${name} connues de Vigie. Elle ne remplace ni les documents fiscaux de ${name}, ni un conseil fiscal. Les opérations faites chez d'autres courtiers ne sont pas comptées.`;
    // The mosaic holds a copy of the notice.
    document.querySelectorAll("#vueFiscalite .bandeau").forEach((notice) => (notice.textContent = text));
  }

  function render(result: TaxScreen, shown: number): void {
    renderBroker();
    renderYears(result, shown);
    renderDeadline(result);
    renderSummary(result);
    renderCto(result, shown);
    renderCrypto(result, shown);
    renderIncome(result, shown);
    renderLosses(result, shown);
    renderPea(result);
    renderWhatIf(result);
    renderBracket(result);
    renderDeclaration(result);
    renderFields(result);
  }

  /**
   * An account with leverage is not in these figures (PLAN-9 D7): said once, calmly, as soon as
   * a connection has one. It reads what a connection can do, never the name of a broker.
   */
  function showLeveragedNote(): void {
    const has = connectionsNow()?.connections.some((card) => card.capabilities.families.includes("LEVERAGED"));
    leveraged.hidden = !has;
  }
  showLeveragedNote();
  onConnectionsView(showLeveragedNote);

  /** The estimate of the year shown; `null` when a newer request was made meanwhile. */
  async function load(): Promise<{ result: TaxScreen; year: number } | null> {
    const mine = ++ticket;
    let wanted = year ?? defaultYear();
    let result = await taxYear(wanted);
    if (mine !== ticket) return null;
    // Nothing happened in the default year: show the latest year that has operations.
    if (!chosen && result.years.length && !result.years.includes(wanted)) {
      wanted = [...result.years].reverse().find((value) => value <= wanted) ?? result.years[result.years.length - 1];
      result = await taxYear(wanted);
      if (mine !== ticket) return null;
    }
    year = wanted;
    return { result, year: wanted };
  }

  /** A year chosen by the user. */
  function choose(value: number): void {
    year = value;
    chosen = true;
  }

  async function refresh(): Promise<void> {
    const found = await load();
    if (!found) return;
    render(found.result, found.year);
    await simulator.refresh();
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
    choose(value);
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

  // The printable report of the year shown; not in discreet mode (§ 5.2 of PLAN-3).
  function showPdfButton(): void {
    pdfButton.disabled = estDiscret();
    pdfButton.title = estDiscret() ? "Affiche les montants pour exporter (D)" : "Imprimer ou enregistrer la fiscalité de l'année en PDF";
  }
  showPdfButton();
  onDiscret(showPdfButton);
  pdfButton.addEventListener("click", () => {
    if (estDiscret()) return;
    pdfButton.disabled = true;
    imprimerFiscalite(year ?? defaultYear())
      .catch((error) => say(errorText(error)))
      .finally(showPdfButton);
  });

  bracket.addEventListener("change", () => {
    settingsSet("tax.tmi", bracket.value)
      .then(refresh)
      .catch(report);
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
  save(prior, () => perBroker("tax.pea_prior_deposits"));
  save(opening, () => perBroker("tax.pea_open_date"));
  save(incomeTax, () => `tax.rate_ir.${year ?? defaultYear()}`);
  save(socialLevies, () => `tax.rate_ps.${year ?? defaultYear()}`);

  return { refresh, load, choose, refreshSimulator: simulator.refresh };
}

function report(error: unknown): void {
  console.error(error);
}
