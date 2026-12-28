// The page Bilan of a connection of life insurance (PLAN-15): for each contract what it is worth
// against what was paid in, day by day, its fees, when it turns eight and what a withdrawal would
// be taxed on. A contract still known by the Excel file only says its value and its statements.
import type { InsuranceAccount, InsuranceContract, InsuranceView } from "../../api";
import { css, dateFr, estDiscret, montant, montantSigne, nombre, parisDay, pctPerso, sensPerso } from "../../format";
import { dayTime } from "../bilanView";
import { node } from "../courtiers/commun";
import { createCurve } from "./courbe";
import { contractName, KINDS } from "./positions";

const COLOURS = { FUND: "--part-1", REAL_ESTATE: "--part-4", EURO: "--part-7" } as const;

const plural = (n: number, word: string) => `${n} ${word}${n > 1 && !word.endsWith("s") ? "s" : ""}`;

/** « 2 ans et 4 mois » between two days; the months begun do not count. */
export function between(from: string, to: string): string {
  const [y1, m1, d1] = from.split("-").map(Number);
  const [y2, m2, d2] = to.split("-").map(Number);
  const months = (y2 - y1) * 12 + (m2 - m1) - (d2 < d1 ? 1 : 0);
  if (months < 1) return "moins d'un mois";
  const years = Math.floor(months / 12);
  const said = [];
  if (years) said.push(plural(years, "an"));
  if (months % 12) said.push(plural(months % 12, "mois"));
  return said.join(" et ");
}

function tile(label: string, value: string, tone = ""): HTMLElement {
  const created = node("div", "chiffre");
  created.append(node("small", "", label), node("span", `num ${tone}`, value));
  return created;
}

function block(title: string, ...content: HTMLElement[]): HTMLElement {
  const created = node("section", "bloc");
  created.append(node("h2", "", title), ...content);
  return created;
}

function bar(parts: { share: number; colour: string }[]): HTMLElement {
  const created = node("div", "barre-parts");
  for (const { share, colour } of parts) {
    const part = node("i");
    part.style.width = `${share * 100}%`;
    part.style.background = css(colour);
    created.append(part);
  }
  return created;
}

function spread(contract: InsuranceContract): HTMLElement {
  const parts = KINDS.map(([kind, name]) => ({
    name,
    colour: COLOURS[kind],
    value: contract.supports.filter((one) => one.kind === kind).reduce((sum, one) => sum + one.value, 0),
  })).filter((part) => part.value > 0);
  const share = (value: number) => (contract.value > 0 ? value / contract.value : 0);
  const drawn = bar(parts.map(({ colour, value }) => ({ colour, share: share(value) })));
  drawn.setAttribute("aria-hidden", "true");
  const list = node("ul", "parts");
  for (const { name, colour, value } of parts) {
    const dot = node("i");
    dot.style.background = css(colour);
    const item = node("li");
    item.append(
      dot,
      node("span", "", name),
      node("span", "num", montant(value, 0)),
      node("span", "num sous", `${nombre(share(value) * 100, 0)} %`),
    );
    list.append(item);
  }
  return block("Répartition", drawn, list);
}

function eightYears(contract: InsuranceContract): HTMLElement | null {
  const { openedOn, eightYears: on } = contract;
  if (!openedOn || !on) return null;
  const today = parisDay(Math.floor(Date.now() / 1000));
  const way = (dayTime(today) - dayTime(openedOn)) / (dayTime(on) - dayTime(openedOn));
  const share = Math.max(0, Math.min(1, way));
  const drawn = bar([{ share, colour: "--laiton" }]);
  drawn.setAttribute("role", "img");
  drawn.setAttribute("aria-label", `${nombre(share * 100, 0)} % du chemin`);
  const left = today >= on ? "Les 8 ans sont passés." : `Dans ${between(today, on)}.`;
  return block("Les 8 ans du contrat", node("p", "huit num", dateFr(on)), drawn, node("p", "infos", `Ouvert le ${dateFr(openedOn)}. ${left}`));
}

function fees(account: InsuranceAccount): HTMLElement | null {
  if (!account.fees.length) return null;
  const list = node("ul", "lignes");
  for (const { year, amount } of account.fees) {
    const item = node("li");
    item.append(node("span", "", String(year)), node("span", "num", montant(amount)));
    list.append(item);
  }
  return block("Frais de gestion", list, node("p", "infos", "Prélevés en parts, déjà comptés dans le gain."));
}

export function createContractBilan(root: HTMLElement) {
  let view: InsuranceView | null = null;
  let curves: ReturnType<typeof createCurve>[] = [];
  /** The withdrawal being tried on each contract, kept from one drawing to the next. */
  const tried = new Map<number, string>();

  /** A withdrawal is taxed on its share of gain only: that of the whole contract. */
  function withdrawal(contract: InsuranceContract, account: InsuranceAccount): HTMLElement {
    const field = node("label", "champ-rachat", "Montant en euros");
    const input = node("input");
    input.inputMode = "decimal";
    input.value = tried.get(contract.id) ?? "";
    input.placeholder = "500";
    field.append(input);
    const taxed = node("span", "num");
    const tell = () => {
      tried.set(contract.id, input.value);
      const wanted = Number(input.value.replace(/\s/g, "").replace(",", "."));
      const possible = input.value !== "" && wanted >= 0 && wanted <= contract.value;
      taxed.textContent = possible ? montant((wanted * Math.max(0, account.gain.amount)) / contract.value) : "—";
    };
    input.addEventListener("input", tell);
    tell();
    const line = node("ul", "lignes");
    const item = node("li");
    item.append(node("span", "", "Part de gain, imposable"), taxed);
    line.append(item);
    return block("Si tu rachètes", field, line, node("p", "infos", "Le reste est ton argent versé. L'impôt dépend de ta situation."));
  }

  function contractNodes(contract: InsuranceContract, several: boolean): HTMLElement {
    const created = node("article", "contrat");
    if (several) created.append(node("h1", "", contractName(contract)));
    const { account } = contract;
    const figures = node("section", account ? "chiffres quatre" : "chiffres");
    figures.append(tile("Valeur", montant(contract.value)));
    if (account) {
      const { amount, pct } = account.gain;
      const gain = `${montantSigne(amount)}${pct === undefined ? "" : ` · ${pctPerso(pct)}`}`;
      figures.append(tile("Versé", montant(account.paid)), tile("Retiré", montant(account.withdrawn)), tile("Gain", gain, sensPerso(amount)));
    } else {
      const gain = contract.gain;
      figures.append(
        tile("Gain, hors fonds en euros", gain ? montantSigne(gain.amount, 0) : "—", gain ? sensPerso(gain.amount) : ""),
      );
    }
    const curve = createCurve("--panneau");
    curves.push(curve);
    const pile = node("div", "pile");
    const kinds = new Set(contract.supports.map((one) => one.kind));
    for (const one of [
      account ? fees(account) : null,
      // A single group would be a bar of one colour: it says nothing.
      kinds.size > 1 ? spread(contract) : null,
      eightYears(contract),
      account ? withdrawal(contract, account) : null,
    ]) {
      if (one) pile.append(one);
    }
    if (!account) {
      pile.append(block("Versements et opérations", node("p", "infos", "Dépose le « Relevé de Situation » PDF de ton espace Linxea pour voir ce que tu as versé, ton gain et tes opérations.")));
    }
    const two = node("div", "deux");
    let shown: HTMLElement;
    if (account) {
      const legend = node("p", "legende");
      for (const [name, colour] of [["Valeur", "--mm1"], ["Versé", "--laiton"]]) {
        const item = node("span");
        const mark = node("i");
        mark.style.background = css(colour);
        item.append(mark, name);
        legend.append(item);
      }
      shown = block("Depuis l'ouverture", legend, curve.element);
    } else {
      shown = block("Valeur du contrat", curve.element);
    }
    two.append(shown, pile);
    created.append(figures, two);
    return created;
  }

  function render(): void {
    if (!view || !root.offsetParent) return;
    const { contracts } = view;
    for (const curve of curves) curve.remove();
    curves = [];
    root.replaceChildren(...contracts.map((contract) => contractNodes(contract, contracts.length > 1)));
    contracts.forEach(({ account, statements }, i) => {
      if (estDiscret()) return curves[i].hide();
      curves[i].draw(
        account
          ? { points: account.value, paid: account.payments, statements: false, name: "Valeur du contrat et versements depuis l'ouverture" }
          : { points: statements, statements: true, name: "Valeur du contrat à chaque relevé" },
      );
    });
  }

  return {
    render,
    show(next: InsuranceView | null): void {
      view = next;
      if (next) return render();
      tried.clear();
      for (const curve of curves) curve.remove();
      curves = [];
      root.replaceChildren();
    },
  };
}
