import { insuranceCommit, insurancePreview, type InsurancePreview } from "../../api";
import { dateFr, nombre, parts } from "../../format";
import { button, node } from "../courtiers/commun";
import { alertLine, contentOf, createDepot, reasonOf } from "./fichier";
import type { ConnectionForm, FormHooks } from "./formulaires";

/**
 * The form of Linxea (PLAN-14 lot 142): it reads the Excel file the person exports. First the
 * file, then the statement it holds; nothing is written before the last button, nothing can be
 * corrected by hand, and the file is kept nowhere.
 */
export function createLinxeaForm(hooks: FormHooks): ConnectionForm {
  const element = node("div", "form-connexion import-fichier import-releve");
  let busy = "";
  let error = "";
  let fileName = "";
  let content = "";
  /** What the file says; null while there is no file. */
  let found: InsurancePreview[] | null = null;
  /** The days typed, one per contract of the file. */
  let openings: string[] = [];
  /** Raised each time a file is chosen or the form reset: a late answer for another is dropped. */
  let turn = 0;
  const depot = createDepot(element, () => busy === "" && found === null, (file) => void readFile(file));

  function reset(): void {
    turn += 1;
    busy = "";
    error = "";
    fileName = "";
    content = "";
    found = null;
    openings = [];
    depot.picker.value = "";
  }

  async function readFile(file: File): Promise<void> {
    reset();
    const mine = turn;
    fileName = file.name;
    busy = "Lecture du fichier…";
    render();
    try {
      const read = await contentOf(file, "Linxea");
      const view = await insurancePreview(read);
      if (mine !== turn) return;
      content = read;
      found = view;
      openings = view.map(() => "");
    } catch (reason) {
      if (mine !== turn) return;
      error = reasonOf(reason);
    }
    busy = "";
    render();
  }

  async function save(): Promise<void> {
    const mine = turn;
    const replace = found?.some((contract) => contract.replaces) ?? false;
    busy = "Ajout en cours…";
    error = "";
    render();
    try {
      await insuranceCommit(content, replace, openings.map((day) => day || null));
      reset();
      element.hidden = true;
      hooks.onDone?.("linxea");
    } catch (reason) {
      if (mine !== turn) return;
      busy = "";
      error = reasonOf(reason);
      render();
    }
  }

  function fileStep(): HTMLElement[] {
    return [
      node("p", "", "Vigie lit le fichier Excel de ton espace Linxea. Aucun mot de passe à donner."),
      depot.zone(busy, fileName, error !== ""),
      ...(error ? [alertLine(fileName ? `« ${fileName} » : ${error}` : error)] : []),
      node(
        "p",
        "note",
        "Le fichier est lu sur cet ordinateur. Vigie ne garde pas ton nom. Seul l'ISIN des supports sert à chercher leur cours, chez OpenFIGI et Yahoo.",
      ),
    ];
  }

  function table(contract: InsurancePreview): HTMLElement {
    const list = node("table", "supports");
    const head = list.createTHead().insertRow();
    for (const [i, title] of ["Support", "Parts", "Valeur de part", "Montant"].entries()) {
      head.append(node("th", i ? "num" : "", title));
    }
    const body = list.createTBody();
    for (const line of contract.lines) {
      const name = node("td");
      name.append(node("span", "", line.name));
      if (line.isin) name.append(node("span", "sous", line.isin));
      body.insertRow().append(
        name,
        node("td", "num", line.units === null ? "—" : parts(line.units)),
        node("td", "num", line.price === null ? "—" : nombre(line.price)),
        node("td", "num", `${nombre(line.amount)} €`),
      );
    }
    const total = node("td", "", "Total du contrat");
    total.colSpan = 3;
    list.createTFoot().insertRow().append(total, node("td", "num", `${nombre(contract.total)} €`));
    const box = node("div", "cadre-titres");
    box.append(list);
    return box;
  }

  function checkStep(contracts: InsurancePreview[]): HTMLElement[] {
    const shown: HTMLElement[] = [];
    contracts.forEach((contract, at) => {
      const day = dateFr(contract.day);
      shown.push(node("p", "", `${contract.product} · contrat ${contract.number} · relevé du ${day}`), table(contract));
      if (contract.replaces) {
        shown.push(node("p", "avis", `Vigie a déjà un relevé du ${day} : celui-ci le remplacera.`));
      }
      if (contract.later) {
        shown.push(
          node("p", "avis", `Tu as déjà un relevé plus récent, du ${dateFr(contract.later)}. Celui-ci ne s'ajoute qu'à la courbe.`),
        );
      }
      // Asked once: it can be changed in the Bilan.
      if (contract.openedOn) return;
      const field = node("label", "champ-date");
      const input = node("input");
      input.type = "date";
      input.value = openings[at];
      input.disabled = busy !== "";
      input.addEventListener("input", () => {
        openings[at] = input.value;
      });
      field.append(node("span", "", "Contrat ouvert le, facultatif"), input);
      shown.push(field);
    });
    if (error) shown.push(alertLine(error));
    const actions = node("div", "actions-dialogue");
    const back = button("Changer de fichier", "lien", () => {
      reset();
      render();
    });
    const replaces = contracts.some((contract) => contract.replaces);
    const go = button(busy || (replaces ? "Remplacer le relevé" : "Ajouter ce relevé"), "principal", () => void save());
    back.disabled = go.disabled = busy !== "";
    actions.append(back, go);
    return [...shown, actions];
  }

  function render(): void {
    element.replaceChildren(depot.picker, ...(found ? checkStep(found) : fileStep()));
    hooks.onChange();
  }

  element.hidden = true;
  return {
    element,
    title: () => "Ajouter un relevé Linxea",
    hasStep: () => !element.hidden,
    show(): void {
      // Reopened while a statement is being written: its end closes it.
      if (found && busy !== "") return;
      reset();
      element.hidden = false;
      render();
    },
  };
}
