import {
  importCheck,
  importCommit,
  importPreview,
  importTitles,
  type ImportCandidate,
  type ImportPreview,
  type ImportTitle,
} from "../../api";
import { dateFr, montantSigne, parisDay } from "../../format";
import type { ConnectionForm, FormHooks } from "./formulaires";

/** What the person sees of a title: an ISIN found or accepted, a question, or nothing yet. */
type Row = {
  title: ImportTitle;
  candidates: ImportCandidate[];
  /** The ISIN kept for this title. */
  kept: ImportCandidate | null;
  /** Confirmed at an earlier import: nothing to send. */
  known: boolean;
  /** An ISIN that exists under another symbol, or that OpenFIGI does not know: to accept. */
  doubt: { candidate: ImportCandidate; text: string } | null;
  typing: boolean;
  busy: boolean;
  error: string;
};

const MAX_BYTES = 20 * 1024 * 1024;
const SHEET =
  '<svg width="30" height="30" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5M12 18v-6M9.5 14.5 12 12l2.5 2.5"/></svg>';

function node<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text = "") {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

function button(label: string, className: string, onClick: () => void): HTMLButtonElement {
  const created = node("button", className, label);
  created.type = "button";
  created.addEventListener("click", onClick);
  return created;
}

const plural = (count: number, one: string, many = `${one}s`) =>
  `${count.toLocaleString("fr-FR")} ${count > 1 ? many : one}`;
const quantity = (value: number) => value.toLocaleString("fr-FR", { maximumFractionDigits: 6 });
/** « 21 déc. », for lines whose year is said above. */
const shortDay = (ts: number) => dateFr(parisDay(ts)).replace(/ \d{4}$/, "");

function toBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error("Ce fichier n'a pas pu être lu."));
    reader.onload = () => resolve(String(reader.result).replace(/^[^,]*,/, ""));
    reader.readAsDataURL(file);
  });
}

/** What a new operation is, in words. */
function lineText(line: ImportPreview["newLines"][number]): string {
  const name = line.name ?? "";
  const shares = line.quantity === null ? "" : `${quantity(line.quantity)} `;
  if (line.kind === "BUY") return `Achat de ${shares}${name}`;
  if (line.kind === "SELL") return `Vente de ${shares}${name}`;
  if (line.kind === "DIVIDEND") return `Dividende ${name}`;
  if (line.flow === "DEPOSIT" || line.flow === "PEA_DEPOSIT") return "Versement";
  if (line.flow === "WITHDRAWAL") return "Retrait";
  if (line.flow === "INTEREST") return "Intérêts";
  if (line.brokerType === "SEC fee") return `Frais américains ${name}`.trim();
  if (line.brokerType === "Tax IFTT") return `Taxe française ${name}`.trim();
  return `${line.brokerType} ${name}`.trim();
}

const goesOut = (line: ImportPreview["newLines"][number]) =>
  line.kind === "BUY" ||
  line.flow === "WITHDRAWAL" ||
  line.brokerType === "SEC fee" ||
  line.brokerType === "Tax IFTT";

/**
 * The form of XTB (PLAN-11 lot 110): it has no connection, so it reads the Excel file the person
 * exports. First the file, then what it would add; nothing is written before the last button. The
 * file is kept in memory until the import is done or the form is opened again, and nowhere else.
 */
export function createXtbForm(hooks: FormHooks): ConnectionForm {
  const element = node("div", "form-connexion import-xtb");
  const picker = node("input");
  picker.type = "file";
  picker.accept = ".xlsx";
  picker.hidden = true;

  let step: "file" | "check" = "file";
  let busy = "";
  let error = "";
  let fileName = "";
  let content = "";
  let preview: ImportPreview | null = null;
  let kind: "CTO" | "PEA" | null = null;
  let rows: Row[] = [];
  let searching = false;
  let partial = false;
  /** Raised each time a file is chosen or the form reset: a late answer for another is dropped. */
  let turn = 0;

  function reset(): void {
    turn += 1;
    step = "file";
    busy = "";
    error = "";
    fileName = "";
    content = "";
    preview = null;
    kind = null;
    rows = [];
    searching = false;
    partial = false;
    picker.value = "";
  }

  async function readFile(file: File): Promise<void> {
    reset();
    const mine = turn;
    fileName = file.name;
    if (file.size > MAX_BYTES) {
      error = "Ce fichier est trop gros pour un export de XTB (20 Mo au plus).";
      return render();
    }
    busy = "Lecture du fichier…";
    render();
    try {
      const read = await toBase64(file);
      const view = await importPreview(read);
      if (mine !== turn) return;
      content = read;
      preview = view;
      rows = view.titles.map(rowOf);
      step = "check";
      busy = "";
      render();
      await searchTitles();
    } catch (reason) {
      if (mine !== turn) return;
      busy = "";
      error = reason instanceof Error ? reason.message : String(reason);
      render();
    }
  }

  function rowOf(title: ImportTitle): Row {
    const { found } = title;
    return {
      title,
      candidates: found.state === "TO_CHOOSE" ? found.candidates : [],
      kept: found.state === "TO_CHOOSE" ? null : found.candidate,
      known: found.state === "KNOWN",
      doubt: null,
      typing: false,
      busy: false,
      error: "",
    };
  }

  /** Asks for the ISINs Vigie does not have; what the person did meanwhile is kept. */
  async function searchTitles(): Promise<void> {
    const mine = turn;
    const missing = rows.filter((row) => row.kept === null && row.candidates.length === 0);
    if (missing.length === 0) return;
    searching = true;
    partial = false;
    render();
    try {
      const answer = await importTitles(missing.map(({ title }) => ({ code: title.code, name: title.name })));
      if (mine !== turn) return;
      partial = answer.partial;
      missing.forEach((row, index) => {
        if (row.kept || row.doubt || row.busy || row.typing) return;
        Object.assign(row, rowOf({ ...row.title, found: answer.found[index] }));
      });
    } catch (reason) {
      if (mine !== turn) return;
      console.error(reason);
      partial = true;
    }
    searching = false;
    render();
  }

  async function choose(row: Row, isin: string, name?: string): Promise<void> {
    const mine = turn;
    row.busy = true;
    row.error = "";
    render();
    try {
      const answer = await importCheck(row.title.code, isin);
      if (mine !== turn) return;
      row.typing = false;
      if (answer.verdict === "MATCHES") {
        row.kept = { isin: answer.isin, name: name ?? row.title.name };
      } else {
        const candidate = { isin: answer.isin, name: name ?? row.title.name };
        const symbols = answer.verdict === "DIFFERS" ? answer.symbols.slice(0, 3).join(", ") : "";
        const text =
          answer.verdict === "UNKNOWN"
            ? "OpenFIGI ne connaît pas cet ISIN. Vérifie-le bien avant de le garder."
            : `Cet ISIN est celui de « ${answer.name} »${symbols ? `, symbole ${symbols} sur cette place` : ", absent de cette place"}. Est-ce bien ton titre ?`;
        row.doubt = { candidate, text };
      }
    } catch (reason) {
      if (mine !== turn) return;
      row.typing = true;
      row.error = String(reason);
    }
    row.busy = false;
    render();
  }

  async function save(): Promise<void> {
    const mine = turn;
    const choices = rows.flatMap((row) =>
      row.kept && !row.known ? [{ code: row.title.code, isin: row.kept.isin, name: row.kept.name }] : [],
    );
    busy = "Ajout en cours…";
    error = "";
    render();
    try {
      await importCommit(content, kind, choices);
      reset();
      element.hidden = true;
      hooks.onDone?.("xtb");
    } catch (reason) {
      if (mine !== turn) return;
      busy = "";
      error = String(reason);
      render();
    }
  }

  // ---- What is drawn ----

  function dropZone(): HTMLButtonElement {
    const zone = button("", `depot${error ? " refus" : ""}`, () => picker.click());
    zone.disabled = busy !== "";
    zone.innerHTML = SHEET;
    zone.append(
      node("span", "titre", busy || "Dépose le fichier ici"),
      node("span", "sous", busy ? fileName : "ou clique pour le choisir"),
    );
    return zone;
  }

  function fileStep(): HTMLElement[] {
    const steps = node("ol", "marche");
    steps.innerHTML =
      "<li>Ouvre <strong>xStation</strong> dans ton navigateur, puis l'<strong>historique du compte</strong>.</li>" +
      "<li>Choisis la période <strong>de l'ouverture du compte à aujourd'hui</strong>.</li>" +
      "<li>Exporte en <strong>Excel</strong>.</li>";
    const parts: HTMLElement[] = [
      node(
        "p",
        "",
        "XTB n'offre pas de connexion directe. Vigie lit le fichier Excel que tu télécharges chez XTB : aucun mot de passe à donner.",
      ),
      steps,
      dropZone(),
    ];
    if (error) parts.push(alertLine(fileName ? `« ${fileName} » : ${error}` : error));
    parts.push(node("p", "note", "Le fichier est lu sur cet ordinateur et n'est envoyé nulle part. Seuls le symbole et le nom des titres servent à chercher leur ISIN chez Trade Republic et OpenFIGI."));
    return parts;
  }

  function alertLine(text: string): HTMLElement {
    const line = node("p", "erreur", text);
    line.setAttribute("role", "alert");
    return line;
  }

  function titleRow(row: Row): HTMLTableRowElement {
    const line = node("tr");
    const what = node("td");
    const state = node("td", "etat-titre");
    line.append(node("td", "code", row.title.code), what, state);
    if (row.kept) {
      what.append(node("span", "titre", row.kept.name), node("span", "sous", row.kept.isin));
      state.append(node("span", "", row.known ? "Déjà associé" : "Trouvé"));
      state.append(
        button("Changer", "lien", () => {
          if (row.kept) row.candidates = [row.kept, ...row.candidates.filter((c) => c.isin !== row.kept?.isin)];
          Object.assign(row, { kept: null, known: false, typing: true });
          render();
        }),
      );
      return line;
    }
    line.className = "doute";
    if (row.busy) {
      what.append(node("span", "titre", row.title.name));
      state.textContent = "Contrôle…";
      return line;
    }
    if (row.doubt) {
      const { candidate, text } = row.doubt;
      what.append(node("span", "titre", candidate.isin), node("span", "sous", text));
      const actions = node("div", "actions-titre");
      actions.append(
        button("Oui, le garder", "lien", () => {
          Object.assign(row, { kept: candidate, doubt: null });
          render();
        }),
        button("Changer", "lien", () => {
          Object.assign(row, { doubt: null, typing: row.candidates.length === 0 });
          render();
        }),
      );
      what.append(actions);
      state.textContent = "À confirmer";
      return line;
    }
    what.append(node("span", "titre", row.title.name));
    if (row.candidates.length > 0 && !row.typing) {
      const list = node("select");
      list.setAttribute("aria-label", `Titre pour ${row.title.code}`);
      list.append(new Option("Choisis le bon titre", ""));
      for (const { isin, name } of row.candidates) list.append(new Option(`${name} · ${isin}`, isin));
      list.append(new Option("Saisir un autre ISIN…", "other"));
      list.addEventListener("change", () => {
        if (list.value === "other") {
          row.typing = true;
          render();
        } else {
          void choose(row, list.value, row.candidates.find((c) => c.isin === list.value)?.name);
        }
      });
      what.append(list);
      state.textContent = "À choisir";
      return line;
    }
    if (searching && !row.typing) {
      state.textContent = "Recherche…";
      return line;
    }
    const form = node("form", "saisie-isin");
    const field = node("input");
    field.name = "isin";
    field.dataset.code = row.title.code;
    field.placeholder = "ISIN (12 caractères)";
    field.maxLength = 20;
    field.autocomplete = "off";
    field.spellcheck = false;
    field.setAttribute("aria-label", `ISIN pour ${row.title.code}`);
    const check = node("button", "lien", "Vérifier");
    check.type = "submit";
    form.append(field, check);
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      if (field.value.trim()) void choose(row, field.value);
    });
    what.append(form);
    if (row.error) what.append(alertLine(row.error));
    if (row.candidates.length > 0) {
      what.append(
        button("‹ Revenir au choix", "lien", () => {
          Object.assign(row, { typing: false, error: "" });
          render();
        }),
      );
    }
    state.textContent = "À saisir";
    return line;
  }

  function checkStep(view: ImportPreview): HTMLElement[] {
    const parts: HTMLElement[] = [];
    const first = view.accountKind === null;

    const file = node("div", "fichier");
    const text = node("span", "texte");
    const until = `jusqu'au ${dateFr(view.lastDay)}`;
    const period = view.firstDay && first ? `du ${dateFr(view.firstDay)} au ${dateFr(view.lastDay)}` : until;
    text.append(
      node("span", "titre", fileName),
      node("span", "sous", `Compte ${view.account}${first ? "" : ` (${view.accountKind})`} · ${period}`),
    );
    file.append(text, button("Changer", "lien", () => {
      reset();
      render();
    }));
    parts.push(file);

    if (first) {
      parts.push(node("h3", "", "Quel est ce compte ?"));
      const group = node("div", "comptes");
      for (const one of ["CTO", "PEA"] as const) {
        const pick = button(one === "CTO" ? "Compte-titres (CTO)" : "PEA", "", () => {
          kind = one;
          render();
        });
        pick.dataset.compte = one;
        pick.setAttribute("aria-pressed", String(kind === one));
        group.append(pick);
      }
      parts.push(group);
    }
    if (view.currency === null) {
      parts.push(
        node("p", "avis", "Le fichier ne dit pas la devise du compte. Continue seulement s'il est en euros."),
      );
    }

    parts.push(
      node(
        "h3",
        "",
        view.newCount === 0
          ? "Rien de nouveau"
          : first
            ? `${plural(view.newCount, "opération lue", "opérations lues")}`
            : `${plural(view.newCount, "nouvelle opération", "nouvelles opérations")}`,
      ),
    );
    if (first) {
      const list = node("ul", "compte-lignes");
      const { buys, sells, dividends, transfers, others } = view.counts;
      const entries: [number, string, string][] = [
        [buys, "achat", "achats"],
        [sells, "vente", "ventes"],
        [dividends, "dividende", "dividendes"],
        [transfers, "versement ou retrait", "versements et retraits"],
        [others, "frais ou intérêt", "frais et intérêts"],
      ];
      for (const [count, one, many] of entries) if (count > 0) list.append(node("li", "", plural(count, one, many)));
      parts.push(list);
    } else if (view.newLines.length > 0) {
      const table = node("table", "nouvelles");
      for (const line of view.newLines) {
        const row = table.insertRow();
        row.append(
          node("td", "", shortDay(line.ts)),
          node("td", "", lineText(line)),
          node("td", "num", montantSigne(goesOut(line) ? -line.amount : line.amount)),
        );
      }
      parts.push(table);
      const others = view.newCount - view.newLines.length;
      if (others > 0) parts.push(node("p", "note", `Et ${plural(others, "autre")}, plus ${others > 1 ? "anciennes" : "ancienne"}.`));
    }
    if (view.knownCount > 0) {
      parts.push(
        node("p", "note", `${plural(view.knownCount, "opération est", "opérations sont")} déjà dans Vigie : rien ne sera compté deux fois.`),
      );
    }
    if (view.cfdLines > 0) {
      parts.push(
        node("p", "note", `${plural(view.cfdLines, "ligne")} de CFD laissées de côté (${montantSigne(view.cfdResult)} en tout) : Vigie ne compte pas les CFD de XTB.`),
      );
    }
    if (view.unknownTypes.length > 0) {
      parts.push(node("p", "avis", `Type d'opération inconnu, gardé sans être compté : ${view.unknownTypes.join(", ")}.`));
    }
    for (const problem of view.problems) parts.push(node("p", "avis", `${problem}.`));

    // At a first import every title can be corrected; later, only the new ones are asked.
    const shown = first ? rows : rows.filter((row) => row.title.found.state !== "KNOWN");
    if (shown.length > 0) {
      const left = shown.filter((row) => row.kept === null).length;
      const title =
        left === 0
          ? `${plural(shown.length, "titre associé", "titres associés")}`
          : `${plural(left, "titre")} à associer sur ${shown.length}`;
      parts.push(node("h3", "", title));
      if (searching) parts.push(node("p", "note", "Recherche des titres… Cela peut prendre une minute."));
      if (partial && left > 0) {
        const again = node("p", "avis", "La recherche n'a pas répondu pour tous les titres. Connecte Trade Republic pour qu'elle les trouve, ou saisis leur ISIN. ");
        again.append(button("Chercher à nouveau", "lien", () => void searchTitles()));
        parts.push(again);
      }
      const box = node("div", "cadre-titres");
      const table = node("table", "associations");
      // What waits for the person first, then the order of the core: what is held, then the rest.
      const order = [...shown.filter((row) => row.kept === null), ...shown.filter((row) => row.kept !== null)];
      const body = table.createTBody();
      body.append(...order.map(titleRow));
      box.append(table);
      parts.push(box);
    }

    if (view.gaps.length > 0) {
      const box = node("div", "avis ecarts");
      box.append(
        node("strong", "", "Les quantités ne correspondent pas aux positions de XTB"),
        node("p", "", "Il manque sans doute des opérations dans le fichier. Exporte plutôt depuis l'ouverture du compte."),
      );
      const list = node("ul");
      for (const gap of view.gaps) {
        list.append(node("li", "", `${gap.name} : ${quantity(gap.held)} chez XTB, ${quantity(gap.computed)} d'après les opérations`));
      }
      box.append(list);
      parts.push(box);
    } else {
      parts.push(node("p", "accord", "Les quantités calculées correspondent aux positions du fichier."));
    }
    if (error) parts.push(alertLine(error));

    const ready = (!first || kind !== null) && rows.every((row) => row.kept !== null) && busy === "";
    const label =
      busy ||
      (view.newCount === 0
        ? "Mettre à jour la date"
        : `Ajouter ${plural(view.newCount, "opération")}${view.gaps.length > 0 ? " quand même" : ""}`);
    const go = button(label, "principal", () => void save());
    go.disabled = !ready;
    const actions = node("div", "actions-dialogue");
    if (!ready && busy === "") {
      actions.append(node("span", "reste", kind === null && first ? "Choisis d'abord CTO ou PEA." : "Il reste des titres à associer."));
    }
    actions.append(go);
    parts.push(actions);
    return parts;
  }

  function render(): void {
    // What is being typed and where the list is stay as they were through a new drawing.
    const typed = new Map(
      [...element.querySelectorAll<HTMLInputElement>("input[data-code]")].map((field) => [field.dataset.code, field.value]),
    );
    const active = document.activeElement;
    const focused = active instanceof HTMLInputElement ? active.dataset.code : undefined;
    const top = element.querySelector(".cadre-titres")?.scrollTop ?? 0;
    element.replaceChildren(picker, ...(step === "check" && preview ? checkStep(preview) : fileStep()));
    for (const field of element.querySelectorAll<HTMLInputElement>("input[data-code]")) {
      field.value = typed.get(field.dataset.code) ?? "";
      if (field.dataset.code === focused) field.focus();
    }
    element.querySelector(".cadre-titres")?.scrollTo(0, top);
    hooks.onChange();
  }

  picker.addEventListener("change", () => {
    const file = picker.files?.[0];
    if (file) void readFile(file);
  });
  element.addEventListener("dragover", () => element.querySelector(".depot")?.classList.add("survol"));
  element.addEventListener("dragleave", () => element.querySelector(".depot")?.classList.remove("survol"));
  element.addEventListener("drop", (event) => {
    event.preventDefault();
    const file = event.dataTransfer?.files[0];
    if (file && busy === "" && step === "file") void readFile(file);
  });

  element.hidden = true;
  return {
    element,
    title: (update) => (update ? "Importer la suite" : "Ajouter XTB"),
    hasStep: () => !element.hidden,
    show(): void {
      // Reopened while an import is being written: its end closes it.
      if (step === "check" && busy !== "") return;
      reset();
      element.hidden = false;
      render();
    },
  };
}
