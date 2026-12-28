import { insuranceCommit, insurancePreview, type InsurancePreview } from "../../api";
import { dateFr, nombre, parts } from "../../format";
import { button, node } from "../courtiers/commun";
import { alertLine, contentOf, createDepot, reasonOf } from "./fichier";
import type { ConnectionForm, FormHooks } from "./formulaires";

/**
 * The form of Linxea (PLAN-15): it reads the « Relevé de Situation » the person downloads. First
 * the file, then what it says; nothing is written before the last button, nothing can be corrected
 * by hand, and the file is kept nowhere.
 */
export function createLinxeaForm(hooks: FormHooks): ConnectionForm {
  const element = node("div", "form-connexion import-fichier import-releve");
  let busy = "";
  let error = "";
  let fileName = "";
  let content = "";
  /** What the file says; null while there is no file. */
  let found: InsurancePreview | null = null;
  /** Raised each time a file is chosen or the form reset: a late answer for another is dropped. */
  let turn = 0;
  const depot = createDepot(element, () => busy === "" && found === null, (file) => void readFile(file), {
    accept: ".pdf",
    says: "Dépose le PDF ici",
  });

  function reset(): void {
    turn += 1;
    busy = "";
    error = "";
    fileName = "";
    content = "";
    found = null;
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
    } catch (reason) {
      if (mine !== turn) return;
      error = reasonOf(reason);
    }
    busy = "";
    render();
  }

  async function save(): Promise<void> {
    const mine = turn;
    busy = "Ajout en cours…";
    error = "";
    render();
    try {
      await insuranceCommit(content);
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
      node("p", "", "Dans ton espace Linxea, télécharge le « Relevé de Situation » au format PDF. Aucun mot de passe à donner."),
      depot.zone(busy, fileName, error !== ""),
      ...(error ? [alertLine(fileName ? `« ${fileName} » : ${error}` : error)] : []),
      node(
        "p",
        "note",
        "Le fichier est lu sur cet ordinateur. Vigie ne garde ni ton nom ni ton adresse. Seul l'ISIN des supports sert à chercher leur cours, chez OpenFIGI et Yahoo.",
      ),
    ];
  }

  function table(contract: InsurancePreview): HTMLElement {
    const list = node("table", "supports");
    const body = list.createTBody();
    const row = (name: string | HTMLElement, value: string) => {
      const first = node("td");
      first.append(name);
      body.insertRow().append(first, node("td", "num", value));
    };
    row("Opérations lues", String(contract.operations));
    row("Versé", `${nombre(contract.paid)} €`);
    row("Frais de gestion", `${nombre(contract.fees)} €`);
    for (const line of contract.lines) {
      const name = node("span", "", line.name);
      if (line.units !== null) name.append(node("span", "sous", `${parts(line.units)} parts`));
      row(name, `${nombre(line.amount)} €`);
    }
    list.createTFoot().insertRow().append(node("td", "", "Valeur du contrat"), node("td", "num", `${nombre(contract.total)} €`));
    const box = node("div", "cadre-titres");
    box.append(list);
    return box;
  }

  function checkStep(contract: InsurancePreview): HTMLElement[] {
    const head = `${contract.product} · contrat ${contract.number} · ouvert le ${dateFr(contract.openedOn)} · relevé du ${dateFr(contract.day)}`;
    const shown: HTMLElement[] = [
      node("p", "", head),
      table(contract),
      node("p", "note", "Les opérations redonnent bien les parts et la valeur du relevé."),
    ];
    if (contract.later) {
      shown.push(node("p", "avis", `Tu as déjà un relevé plus récent, du ${dateFr(contract.later)}. Celui-ci ne s'ajoute qu'à la courbe.`));
    }
    if (error) shown.push(alertLine(error));
    const actions = node("div", "actions-dialogue");
    const back = button("Changer de fichier", "lien", () => {
      reset();
      render();
    });
    const go = button(busy || "Ajouter ce relevé", "principal", () => void save());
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
