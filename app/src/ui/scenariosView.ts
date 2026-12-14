// « Scénarios » of the sheet (PLAN-5 § 5.3): the user's own three hypotheses. Everything is
// computed by the core; nothing is saved unless asked. In discreet mode the hypotheses are
// hidden whole.
import {
  errorText,
  scenarioDelete,
  scenarioHistory,
  scenarioPreview,
  scenarioSave,
  type ScenarioCase,
  type ScenarioHistory,
  type ScenarioOutcome,
  type ScenarioVersion,
} from "../api";
import { css, dateFr, estDiscret, nombre, onDiscret, parisDay, pct } from "../format";
import { button, champ, confirmer, devise, lireNombre, node, saisie } from "./outils";

const NAMES = { LOW: "Pessimiste", MID: "Central", HIGH: "Optimiste" } as const;
const CODES = ["LOW", "MID", "HIGH"] as const;
const SVG = "http://www.w3.org/2000/svg";

/** What is typed, kept as text so that nothing is rewritten under the cursor. */
interface Row {
  price: string;
  probability: string;
  eps: string;
  multiple: string;
  reason: string;
}

interface Draft {
  rows: Row[];
  horizon: string;
  /** The reference price as typed; empty to follow the quotation. */
  price: string;
  currency: string;
  note: string;
  multiples: boolean;
  /** The price of « Et si le cours changeait ? », never saved. */
  whatIf?: number;
}

const blank = (): Row => ({ price: "", probability: "", eps: "", multiple: "", reason: "" });
const written = (value: number | null | undefined) =>
  value === null || value === undefined ? "" : String(value).replace(".", ",");

function inAYear(): string {
  const [year, month, day] = parisDay(Date.now() / 1000).split("-").map(Number);
  return new Date(Date.UTC(year + 1, month - 1, day)).toISOString().slice(0, 10);
}

const emptyDraft = (): Draft => ({
  rows: [blank(), blank(), blank()],
  horizon: inAYear(),
  price: "",
  currency: "EUR",
  note: "",
  multiples: false,
});

/** The invented example: never saved. */
function exampleDraft(): Draft {
  const rows = [
    ["80", "20"],
    ["120", "50"],
    ["150", "30"],
  ].map(([price, probability]) => ({ ...blank(), price, probability }));
  return { ...emptyDraft(), rows, price: "100" };
}

function draftOf(version: ScenarioVersion): Draft {
  const rows = version.cases.map((one) => ({
    price: written(one.price),
    probability: written(one.probabilityBp / 100),
    eps: written(one.eps),
    multiple: written(one.multiple),
    reason: one.reason ?? "",
  }));
  const future = version.horizon > parisDay(Date.now() / 1000);
  return {
    ...emptyDraft(),
    rows,
    horizon: future ? version.horizon : inAYear(),
    currency: version.currency,
    note: version.note ?? "",
    multiples: version.cases.some((one) => one.eps !== null && one.eps !== undefined),
  };
}

/** The cases as the core reads them, or what is wrong with what is typed. */
function casesOf(draft: Draft): ScenarioCase[] | string {
  const cases: ScenarioCase[] = [];
  for (const [index, row] of draft.rows.entries()) {
    const name = NAMES[CODES[index]].toLowerCase();
    const price = lireNombre(row.price);
    const probability = lireNombre(row.probability);
    const eps = draft.multiples ? lireNombre(row.eps) : null;
    const multiple = draft.multiples ? lireNombre(row.multiple) : null;
    if ([price, probability, eps, multiple].includes(undefined)) return `Scénario ${name} : nombre illisible.`;
    if ((eps === null) !== (multiple === null)) return `Scénario ${name} : il faut le BPA et le multiple, ou ni l'un ni l'autre.`;
    if (price === null && eps === null) return "Saisis un prix pour chacun des trois scénarios.";
    if (probability === null) return "Saisis une probabilité pour chacun des trois scénarios.";
    const bp = probability! * 100;
    if (probability! < 0 || Math.abs(bp - Math.round(bp)) > 1e-6) {
      return "Une probabilité va de 0 à 100 %, avec deux décimales au plus.";
    }
    cases.push({
      price: price ?? null,
      eps: eps ?? null,
      multiple: multiple ?? null,
      probabilityBp: Math.round(bp),
      reason: row.reason.trim() || null,
    });
  }
  return cases;
}

const total = (draft: Draft) =>
  draft.rows.reduce((sum, row) => sum + (lireNombre(row.probability) || 0), 0);

/** The three prices along a line, with the price and the weighted value. */
function band(outcome: ScenarioOutcome, price: number): SVGSVGElement {
  const [width, height, pad] = [600, 62, 34];
  const all = [...outcome.lines.map((line) => line.price), price, outcome.value];
  const low = Math.min(...all);
  const high = Math.max(...all);
  const x = (value: number) => (high === low ? width / 2 : pad + ((value - low) / (high - low)) * (width - 2 * pad));
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
  svg.setAttribute("class", "bande-prix");
  // The table under it says the same.
  svg.setAttribute("aria-hidden", "true");
  const add = (tag: string, attributes: Record<string, string | number>, text?: string) => {
    const element = document.createElementNS(SVG, tag);
    for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, String(value));
    if (text) element.textContent = text;
    svg.append(element);
  };
  add("line", { x1: x(outcome.lines[0].price), x2: x(outcome.lines[2].price), y1: 30, y2: 30, stroke: css("--trait"), "stroke-width": 8, "stroke-linecap": "round" });
  const colours = [css("--baisse"), css("--texte-2"), css("--hausse")];
  outcome.lines.forEach((line, index) => {
    add("circle", { cx: x(line.price), cy: 30, r: 6, fill: colours[index] });
    add("text", { x: x(line.price), y: 52, "text-anchor": "middle" }, nombre(line.price));
  });
  add("line", { x1: x(price), x2: x(price), y1: 16, y2: 40, stroke: css("--texte"), "stroke-width": 2 });
  add("text", { x: x(price), y: 12, "text-anchor": "middle" }, "cours");
  add("path", { d: `M ${x(outcome.value)} 24 l 6 6 l -6 6 l -6 -6 z`, fill: css("--laiton") });
  return svg;
}

function summary(outcome: ScenarioOutcome, unit: string): HTMLElement {
  const block = node("div", "scenario-resultat");
  const figure = (label: string, value: string, tone = "") => {
    const cell = node("div");
    cell.append(node("div", "discret", label), node("div", `grand num ${tone}`, value));
    return cell;
  };
  block.append(
    figure("Valeur moyenne", `${nombre(outcome.value)} ${unit}`),
    figure("Variation espérée à l'échéance", pct(outcome.expectedPct), outcome.expectedPct >= 0 ? "hausse" : "baisse"),
    figure("Probabilité supposée de perte", `${nombre(outcome.lossProbabilityBp / 100)} %`),
    figure(
      "Scénario bas",
      outcome.standing === "DOWNSIDE"
        ? pct(outcome.lowChangePct)
        : outcome.standing === "FLOOR_AT_PRICE"
          ? "au cours actuel"
          : "les trois au-dessus du cours",
      outcome.standing === "DOWNSIDE" ? "baisse" : "",
    ),
  );
  return block;
}

function table(outcome: ScenarioOutcome, unit: string): HTMLElement {
  const created = node("table", "donnees");
  const head = node("thead");
  const titles = node("tr");
  const multiples = outcome.lines.some((line) => line.impliedMultiple !== undefined);
  for (const title of ["Scénario", "Prix final", "Écart au cours", ...(multiples ? ["Multiple implicite aujourd'hui"] : [])]) {
    titles.append(node("th", "", title));
  }
  head.append(titles);
  const body = node("tbody");
  for (const line of outcome.lines) {
    const row = node("tr");
    row.append(
      node("td", "g", NAMES[line.code]),
      node("td", "num", `${nombre(line.price)} ${unit}`),
      node("td", "num", pct(line.changePct)),
    );
    if (multiples) {
      row.append(node("td", "num", line.impliedMultiple === undefined ? "—" : nombre(line.impliedMultiple)));
    }
    body.append(row);
  }
  created.append(head, body);
  return created;
}

export function createScenarios(host: HTMLElement) {
  let isin: string | null = null;
  let history: ScenarioHistory | null = null;
  let draft = emptyDraft();
  /** What was typed for each instrument, kept while the application runs. */
  const drafts = new Map<string, Draft>();
  let example: Draft | null = null;
  let ticket = 0;
  let asked = 0;

  const report = (error: unknown) => console.error(error);
  const current = () => example ?? draft;

  // The parts redrawn while typing, so that the fields keep the cursor.
  const results = node("div");
  const whatIf = node("div", "scenario-etsi");
  const sum = node("p", "scenario-somme num");
  const save = button("Enregistrer une nouvelle version", () => void record(), "bouton principal");
  const feedback = node("p", "aide");

  /** The reference price: typed by hand, else the last quotation. */
  function reference(): { price: number; quoted: boolean } | undefined {
    const typed = lireNombre(current().price);
    if (typed !== null && typed !== undefined && typed > 0) return { price: typed, quoted: false };
    const quote = example ? undefined : history?.quote;
    return current().price.trim() === "" && quote ? { price: quote.price, quoted: true } : undefined;
  }

  const unit = () => devise(example ? "EUR" : (history?.quote?.currency ?? draft.currency));

  async function compute(): Promise<void> {
    const mine = ++asked;
    const state = current();
    const probabilities = total(state);
    sum.textContent = `Total des probabilités : ${nombre(probabilities)} %`;
    sum.classList.toggle("baisse", Math.abs(probabilities - 100) > 1e-9);
    const cases = casesOf(state);
    const base = reference();
    const refuse = (text: string) => {
      results.replaceChildren(node("p", "vide", text));
      whatIf.hidden = true;
      save.disabled = true;
    };
    if (typeof cases === "string") return refuse(cases);
    if (!base) return refuse("Saisis un cours de référence : aucune cotation récente n'est disponible.");
    const price = state.whatIf ?? base.price;
    try {
      const outcome = await scenarioPreview(cases, price);
      if (mine !== asked) return;
      drawWhatIf(base.price, outcome);
      results.replaceChildren(band(outcome, price), summary(outcome, unit()), table(outcome, unit()));
      // Implicit values follow the price of « Et si », the saved ones the reference.
      save.disabled = example !== null;
    } catch (error) {
      if (mine === asked) refuse(errorText(error));
    }
  }

  function drawWhatIf(base: number, outcome: ScenarioOutcome): void {
    whatIf.hidden = false;
    let slider = whatIf.querySelector<HTMLInputElement>("input");
    if (!slider) {
      slider = node("input");
      slider.type = "range";
      slider.setAttribute("aria-label", "Et si le cours changeait ?");
      slider.addEventListener("input", () => {
        current().whatIf = Number(slider!.value);
        void compute();
      });
      whatIf.replaceChildren(node("span", "discret", "Et si le cours changeait ?"), slider, node("span", "num"), button("Revenir au cours", () => {
        current().whatIf = undefined;
        void compute();
      }, "lien"));
    }
    const top = Math.max(base * 1.5, outcome.lines[2].price * 1.1);
    const bottom = Math.min(base * 0.5, outcome.lines[0].price * 0.9);
    const value = current().whatIf ?? base;
    slider.min = String(Math.max(bottom, top / 10_000));
    slider.max = String(top);
    slider.step = String((top - bottom) / 500);
    slider.value = String(value);
    whatIf.querySelector("span.num")!.textContent = `${nombre(value)} ${unit()}`;
    whatIf.querySelector<HTMLElement>("button")!.hidden = current().whatIf === undefined;
  }

  async function record(): Promise<void> {
    const cases = casesOf(draft);
    const base = reference();
    if (typeof cases === "string" || !base || !isin || !history || example) return;
    save.disabled = true;
    const target = isin;
    try {
      const revision = await scenarioSave(
        target,
        {
          cases,
          horizon: draft.horizon,
          price: base.price,
          quoted: base.quoted,
          currency: history.quote ? null : draft.currency,
          note: draft.note.trim() || null,
        },
        history.revision,
      );
      if (target !== isin) return;
      feedback.textContent = `Version ${revision} enregistrée.`;
      await load();
    } catch (error) {
      feedback.textContent = errorText(error);
      save.disabled = false;
    }
  }

  /** A field of the draft, kept as typed. */
  function field(label: string, value: string, change: (text: string) => void, type: "text" | "date" = "text") {
    const input = saisie(type, value);
    if (type === "text") input.inputMode = "decimal";
    input.addEventListener("input", () => {
      change(input.value);
      feedback.textContent = "";
      void compute();
    });
    return champ(label, input);
  }

  function caseBlock(index: number): HTMLElement {
    const state = current();
    const row = state.rows[index];
    const name = NAMES[CODES[index]];
    const block = node("fieldset", "scenario-cas");
    block.append(node("legend", "", name));
    if (state.multiples) {
      block.append(
        field("BPA futur", row.eps, (text) => (row.eps = text)).box,
        field("Multiple choisi", row.multiple, (text) => (row.multiple = text)).box,
      );
    }
    const price = field(state.multiples ? "Prix final (sans BPA)" : "Prix final", row.price, (text) => (row.price = text));
    const probability = field("Probabilité (%)", row.probability, (text) => {
      row.probability = text;
      const read = lireNombre(text);
      if (typeof read === "number") slider.value = String(read);
    });
    const slider = node("input");
    slider.type = "range";
    slider.min = "0";
    slider.max = "100";
    slider.step = "1";
    slider.value = String(lireNombre(row.probability) || 0);
    slider.setAttribute("aria-label", `Probabilité du scénario ${name.toLowerCase()}`);
    slider.addEventListener("input", () => {
      row.probability = slider.value;
      probability.input.value = slider.value;
      void compute();
    });
    const reason = node("textarea");
    reason.rows = 2;
    reason.value = row.reason;
    reason.addEventListener("input", () => (row.reason = reason.value));
    block.append(price.box, probability.box, slider, champ("Justification (facultative)", reason).box);
    return block;
  }

  function versions(found: ScenarioHistory): HTMLElement {
    const block = node("div", "scenario-versions");
    block.append(node("h3", "sur", "Versions enregistrées"));
    for (const version of found.versions) {
      const item = node("div", "scenario-version");
      const money = devise(version.currency);
      item.append(
        node(
          "p",
          "",
          `Version ${version.revision} du ${dateFr(parisDay(version.createdAt))} · échéance ${dateFr(version.horizon)} · ${version.exchange}`,
        ),
      );
      const list = node("ul", "liste-simple num");
      list.append(
        node(
          "li",
          "",
          `Cibles : ${version.cases.map((one, index) => `${NAMES[CODES[index]].toLowerCase()} ${nombre(one.price ?? 0)} ${money} (${nombre(one.probabilityBp / 100)} %)`).join(" · ")}`,
        ),
        node(
          "li",
          "",
          `À la création : cours ${nombre(version.price)} ${money}${version.quoted ? "" : " (saisi)"}, variation espérée ${pct(version.atCreation.expectedPct)}, perte supposée ${nombre(version.atCreation.lossProbabilityBp / 100)} %`,
        ),
      );
      if (version.today && found.quote) {
        list.append(
          node(
            "li",
            "",
            `Aujourd'hui (${dateFr(parisDay(found.quote.ts))}) : cours ${nombre(found.quote.price)} ${money}, variation espérée ${pct(version.today.expectedPct)}, perte supposée ${nombre(version.today.lossProbabilityBp / 100)} %`,
          ),
        );
      } else if (version.blocked) {
        list.append(node("li", "discret", `Pas de comparaison avec aujourd'hui : ${version.blocked}.`));
      }
      if (version.outcomeClose !== undefined && version.outcomeDay) {
        const delay = version.outcomeDelay ? `, ${version.outcomeDelay} jour(s) après l'échéance` : "";
        list.append(
          node("li", "", `Constat à l'échéance : ${nombre(version.outcomeClose)} ${money} le ${dateFr(version.outcomeDay)}${delay}.`),
        );
      }
      if (version.note) list.append(node("li", "discret", version.note));
      item.append(list, button("Reprendre ces chiffres", () => {
        draft = draftOf(version);
        drafts.set(isin!, draft);
        example = null;
        draw();
      }, "lien"));
      block.append(item);
    }
    block.append(
      button("Effacer mes scénarios de ce titre", () => {
        const target = isin!;
        void confirmer("Effacer les scénarios", "Toutes les versions enregistrées pour ce titre seront effacées. C'est définitif.", "Effacer").then((yes) => {
          if (!yes) return;
          drafts.delete(target);
          draft = emptyDraft();
          scenarioDelete(target).then(load).catch(report);
        });
      }),
    );
    return block;
  }

  function draw(): void {
    const title = node("h2", "", "Scénarios · mes hypothèses");
    if (estDiscret()) {
      host.replaceChildren(title, node("p", "vide", "Tes hypothèses sont masquées en mode discret."));
      return;
    }
    if (!history) {
      host.replaceChildren(title);
      return;
    }
    const state = current();
    const quote = example ? undefined : history.quote;
    const intro = node(
      "p",
      "lecture",
      "Trois prix à une échéance et leur probabilité, selon toi. Ce ne sont ni des prévisions de Vigie ni des conseils. Variation de prix uniquement.",
    );
    const tools = node("div", "attentes-actions");
    tools.append(
      example
        ? button("Revenir à mes hypothèses", () => {
            example = null;
            draw();
          }, "bouton principal")
        : button("Essayer un exemple", () => {
            example = exampleDraft();
            draw();
          }),
    );
    const multiples = node("label", "scenario-case");
    const box = node("input");
    box.type = "checkbox";
    box.checked = state.multiples;
    box.addEventListener("change", () => {
      current().multiples = box.checked;
      draw();
    });
    multiples.append(box, " Construire les prix avec un BPA futur et un multiple");
    tools.append(multiples);

    const settings = node("div", "grille-champs");
    settings.append(field("Échéance", state.horizon, (text) => (state.horizon = text), "date").box);
    const price = field(
      quote ? `Cours de référence (${quote.currency})` : "Cours de référence",
      state.price,
      (text) => {
        state.price = text;
        state.whatIf = undefined;
      },
    );
    if (quote) price.input.placeholder = `${nombre(quote.price)} (${quote.exchange})`;
    settings.append(price.box);
    if (!quote && !example) {
      const currency = saisie("text", state.currency);
      currency.maxLength = 3;
      currency.addEventListener("input", () => {
        state.currency = currency.value.toUpperCase();
        void compute();
      });
      settings.append(champ("Devise du cours", currency).box);
    }
    const dated = node(
      "p",
      "aide",
      example
        ? "Exemple inventé : rien n'est enregistré."
        : quote
          ? `Dernière cotation : ${nombre(quote.price)} ${devise(quote.currency)} le ${dateFr(parisDay(quote.ts))}, ${quote.exchange}. Laisse le champ vide pour la suivre.`
          : "Aucune cotation : saisis un cours et sa devise. Il sera marqué « saisi ».",
    );
    const cases = node("div", "scenario-cas-groupe");
    cases.append(...[0, 1, 2].map(caseBlock));
    const note = node("textarea");
    note.rows = 2;
    note.value = state.note;
    note.addEventListener("input", () => (state.note = note.value));
    const footer = node("div");
    footer.append(champ("Note sur cette version (facultative)", note).box, save, feedback);
    footer.hidden = example !== null;
    const parts: HTMLElement[] = [title, intro, tools, settings, dated, cases, sum, results, whatIf, footer];
    if (!example && history.versions.length) parts.push(versions(history));
    host.replaceChildren(...parts);
    void compute();
  }

  async function load(): Promise<void> {
    if (!isin) return;
    const mine = ++ticket;
    const target = isin;
    const found = await scenarioHistory(target);
    if (mine !== ticket || target !== isin) return;
    const first = history === null;
    history = found;
    if (!drafts.has(target)) {
      draft = found.versions.length ? draftOf(found.versions[0]) : emptyDraft();
      drafts.set(target, draft);
    }
    // A later update of the quotation does not rebuild the form under the cursor.
    if (first || !host.contains(document.activeElement)) draw();
    else void compute();
  }

  onDiscret(draw);

  return {
    show(target: string): void {
      if (target !== isin) {
        isin = target;
        history = null;
        example = null;
        feedback.textContent = "";
        draft = drafts.get(target) ?? emptyDraft();
        draw();
      }
      load().catch(report);
    },
    /** The theme changed: the band holds its colours. */
    retheme(): void {
      if (history) draw();
    },
  };
}
