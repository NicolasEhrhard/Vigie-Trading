// The page Bilan of a connection of life insurance (PLAN-14 D8, D9 and D11): what each contract is
// worth, statement after statement, how it is spread, and when it turns eight.
import { insuranceOpenedOn, type InsuranceContract, type InsuranceView } from "../../api";
import { css, dateFr, estDiscret, montant, montantSigne, nombre, parisDay, sensPerso } from "../../format";
import { dayTime } from "../bilanView";
import { button, node } from "../courtiers/commun";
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

export function createContractBilan(root: HTMLElement, changed: () => Promise<void>) {
  let view: InsuranceView | null = null;
  let curves: ReturnType<typeof createCurve>[] = [];
  /** The contract whose day is being typed: the page is not drawn again under it. */
  let editing: number | null = null;

  function eightYears(contract: InsuranceContract): HTMLElement {
    const box = block("Les 8 ans du contrat");
    const { openedOn, eightYears: on } = contract;
    const edit = () => {
      editing = contract.id;
      const form = node("form", "saisie-ouverture");
      const label = node("label", "", "Contrat ouvert le");
      const input = node("input");
      input.type = "date";
      input.value = openedOn ?? "";
      label.append(input);
      const save = node("button", "principal", "Enregistrer");
      save.type = "submit";
      const cancel = button("Annuler", "lien", () => {
        editing = null;
        render();
      });
      const error = node("p", "erreur");
      error.setAttribute("role", "alert");
      form.append(label, save, ...(openedOn ? [cancel] : []), error);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        save.disabled = true;
        insuranceOpenedOn(contract.id, input.value || null)
          .then(() => {
            editing = null;
            return changed();
          })
          .catch((reason: unknown) => {
            save.disabled = false;
            error.textContent = String(reason);
          });
      });
      box.replaceChildren(node("h2", "", "Les 8 ans du contrat"), form);
      return input;
    };
    if (!openedOn || !on) {
      edit();
      // Nothing is typed yet: the page can still be drawn again.
      editing = null;
      box.querySelector("input")?.addEventListener("input", () => {
        editing = contract.id;
      });
      return box;
    }
    const today = parisDay(Math.floor(Date.now() / 1000));
    const done = today >= on;
    const way = (dayTime(today) - dayTime(openedOn)) / (dayTime(on) - dayTime(openedOn));
    const share = Math.max(0, Math.min(1, way));
    const drawn = bar([{ share, colour: "--laiton" }]);
    drawn.setAttribute("role", "img");
    drawn.setAttribute("aria-label", `${nombre(share * 100, 0)} % du chemin`);
    const says = node("p", "infos", `Ouvert le ${dateFr(openedOn)}. ${done ? "Les 8 ans sont passés." : `Dans ${between(today, on)}.`} `);
    says.append(button("Modifier", "lien", () => edit().focus()));
    box.append(node("p", "huit num", dateFr(on)), drawn, says);
    return box;
  }

  function contractNodes(contract: InsuranceContract, several: boolean): HTMLElement {
    const created = node("article", "contrat");
    if (several) created.append(node("h1", "", contractName(contract)));
    const figures = node("section", "chiffres");
    figures.append(tile("Valeur", montant(contract.value, 0)));
    const gain = contract.gain;
    figures.append(
      tile("Gain, hors fonds en euros", gain ? montantSigne(gain.amount, 0) : "—", gain ? sensPerso(gain.amount) : ""),
    );
    const curve = createCurve("--panneau");
    curves.push(curve);
    const pile = node("div", "pile");
    pile.append(spread(contract), eightYears(contract));
    const two = node("div", "deux");
    two.append(block("Valeur du contrat", curve.element), pile);
    created.append(figures, two);
    return created;
  }

  function render(): void {
    if (!view || !root.offsetParent || editing !== null) return;
    const { contracts } = view;
    for (const curve of curves) curve.remove();
    curves = [];
    root.replaceChildren(...contracts.map((contract) => contractNodes(contract, contracts.length > 1)));
    contracts.forEach((contract, i) => {
      if (estDiscret()) return curves[i].hide();
      curves[i].draw({ points: contract.statements, statements: true, name: "Valeur du contrat à chaque relevé" });
    });
  }

  return {
    render,
    /** Another page or another broker: what was being typed is left. */
    leave(): void {
      editing = null;
    },
    show(next: InsuranceView | null): void {
      view = next;
      if (next) return render();
      editing = null;
      for (const curve of curves) curve.remove();
      curves = [];
      root.replaceChildren();
    },
  };
}
