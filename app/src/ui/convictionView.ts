// « Ma conviction » of the sheet (PLAN-5 § 5.7): four answers, observable checks and the user's
// own verdicts. Nothing changes unless the user validates it. Hidden whole in discreet mode.
import {
  convictionDelete,
  convictionGet,
  convictionSave,
  errorText,
  reviewSave,
  type Conviction,
  type ConvictionCheck,
  type ConvictionState,
  type ConvictionText,
  type ConvictionVersion,
} from "../api";
import { dateFr, estDiscret, nombre, onDiscret, parisDay } from "../format";
import { button, champ, choix, confirmer, dialogue, lireNombre, node, saisie } from "./outils";

const STATES: Record<ConvictionState, string> = {
  CONFIRMED: "confirmé",
  WATCH: "à surveiller",
  CONTRADICTED: "contredit",
  INSUFFICIENT: "données insuffisantes",
};
const METRICS = [
  ["", "Aucune (jugement personnel)"],
  ["REVENUE", "Chiffre d'affaires"],
  ["EPS", "BPA"],
  ["GROSS_MARGIN", "Marge brute (%)"],
  ["OPERATING_MARGIN", "Marge opérationnelle (%)"],
] as const;
const HINTS: Record<string, string> = {
  STOCK: "Pour une action : croissance, marges, avantage sur les concurrents, dépendances.",
  ETF: "Pour un fonds : indice suivi, réplication, frais, écart de suivi, rôle dans ton portefeuille.",
  CRYPTO: "Pour une crypto : tes hypothèses, l'usage, la liquidité, les risques propres.",
};
const QUESTIONS = [
  ["thesis", "Pourquoi cet actif ?"],
  ["horizon", "Sur quel horizon ?"],
  ["counter", "Quel est le meilleur argument contraire ?"],
  ["falsifier", "Quel fait te ferait changer d'avis ?"],
] as const;

/** A check as typed, so that nothing is rewritten under the cursor. */
interface CheckRow {
  key: string;
  text: string;
  metric: string;
  threshold: string;
  direction: "BELOW" | "ABOVE";
  periods: string;
  source: string;
}

interface Draft {
  thesis: string;
  horizon: string;
  counter: string;
  falsifier: string;
  notes: string;
  changeReason: string;
  nextReview: string;
  scenarioId: string;
  checks: CheckRow[];
}

const rowOf = (check?: ConvictionCheck): CheckRow => ({
  key: check?.key ?? "",
  text: check?.text ?? "",
  metric: check?.metric ?? "",
  threshold: check?.threshold === null || check?.threshold === undefined ? "" : String(check.threshold).replace(".", ","),
  direction: check?.direction ?? "BELOW",
  periods: check?.periods ? String(check.periods) : "2",
  source: check?.source ?? "",
});

const draftOf = (version?: ConvictionVersion): Draft => ({
  thesis: version?.thesis ?? "",
  horizon: version?.horizon ?? "",
  counter: version?.counter ?? "",
  falsifier: version?.falsifier ?? "",
  notes: version?.notes ?? "",
  changeReason: version && !version.validatedAt ? (version.changeReason ?? "") : "",
  nextReview: version?.nextReview ?? "",
  scenarioId: version?.scenarioId ? String(version.scenarioId) : "",
  checks: version?.checks.map(rowOf) ?? [],
});

/** The text as the core reads it, or what is wrong with what is typed. */
function textOf(draft: Draft): ConvictionText | string {
  const checks: ConvictionText["checks"] = [];
  for (const row of draft.checks) {
    if (!row.text.trim()) return "Chaque critère a un texte ; retire ceux qui sont vides.";
    const threshold = lireNombre(row.threshold);
    if (row.metric && (threshold === null || threshold === undefined)) return "Un critère mesuré demande un seuil.";
    checks.push({
      key: row.key,
      text: row.text,
      metric: (row.metric || null) as ConvictionCheck["metric"],
      threshold: row.metric ? threshold! : null,
      direction: row.metric ? row.direction : null,
      periods: row.metric ? Number(row.periods) : null,
      source: row.source.trim() || null,
    });
  }
  return {
    thesis: draft.thesis,
    horizon: draft.horizon,
    counter: draft.counter,
    falsifier: draft.falsifier,
    notes: draft.notes.trim() || null,
    changeReason: draft.changeReason.trim() || null,
    nextReview: draft.nextReview || null,
    scenarioId: draft.scenarioId ? Number(draft.scenarioId) : null,
    checks,
  };
}

const day = (instant: number) => dateFr(parisDay(instant));

export function createConviction(host: HTMLElement) {
  let isin: string | null = null;
  let found: Conviction | null = null;
  /** Set while the form is open. */
  let draft: Draft | null = null;
  const drafts = new Map<string, Draft>();
  let ticket = 0;

  const report = (error: unknown) => console.error(error);

  function area(label: string, value: string, change: (text: string) => void, rows = 2): HTMLElement {
    const input = node("textarea");
    input.rows = rows;
    input.value = value;
    input.maxLength = 4000;
    input.addEventListener("input", () => change(input.value));
    return champ(label, input).box;
  }

  function checkBlock(state: Draft, row: CheckRow, index: number): HTMLElement {
    const block = node("fieldset", "conviction-critere");
    block.append(node("legend", "", `Critère ${index + 1}`));
    const measure = choix(METRICS, row.metric as (typeof METRICS)[number][0]);
    const direction = choix(
      [["BELOW", "contredit sous le seuil"], ["ABOVE", "contredit au-dessus du seuil"]] as const,
      row.direction,
    );
    const threshold = saisie("text", row.threshold);
    threshold.inputMode = "decimal";
    const periods = saisie("number", row.periods);
    periods.min = "1";
    periods.max = "8";
    const source = saisie("text", row.source);
    const rule = node("div", "grille-champs");
    rule.append(champ("Sens", direction).box, champ("Seuil", threshold).box, champ("Périodes de suite", periods).box);
    rule.hidden = !row.metric;
    measure.addEventListener("change", () => {
      row.metric = measure.value;
      rule.hidden = !row.metric;
    });
    direction.addEventListener("change", () => (row.direction = direction.value as CheckRow["direction"]));
    threshold.addEventListener("input", () => (row.threshold = threshold.value));
    periods.addEventListener("input", () => (row.periods = periods.value));
    source.addEventListener("input", () => (row.source = source.value));
    block.append(
      area("Le fait observable", row.text, (text) => (row.text = text)),
      champ("Mesure", measure).box,
      rule,
      champ("Source à consulter (facultative)", source).box,
      button("Retirer ce critère", () => {
        state.checks.splice(index, 1);
        draw();
      }, "lien"),
    );
    return block;
  }

  function form(state: Draft, current: Conviction): HTMLElement {
    const block = node("div", "conviction-forme");
    const latest = current.versions[0];
    const revising = latest?.validatedAt !== undefined && latest?.validatedAt !== null;
    const hint = current.kind ? HINTS[current.kind] : undefined;
    if (hint) block.append(node("p", "aide", hint));
    for (const [key, label] of QUESTIONS) {
      block.append(area(label, state[key], (text) => (state[key] = text), key === "horizon" ? 1 : 3));
    }
    state.checks.forEach((row, index) => block.append(checkBlock(state, row, index)));
    if (state.checks.length < 10) {
      block.append(
        button("Ajouter un critère", () => {
          state.checks.push(rowOf());
          draw();
        }),
      );
    }
    const next = saisie("date", state.nextReview);
    next.addEventListener("input", () => (state.nextReview = next.value));
    const scenario = choix([
      ["", "Aucun"] as const,
      ...current.scenarios.map((one) => [String(one.id), `Version ${one.revision} du ${day(one.createdAt)}`] as const),
    ], state.scenarioId);
    scenario.addEventListener("change", () => (state.scenarioId = scenario.value));
    const row = node("div", "grille-champs");
    row.append(champ("Prochaine revue (facultative)", next).box, champ("Scénarios liés", scenario).box);
    block.append(row, area("Notes personnelles (facultatives)", state.notes, (text) => (state.notes = text)));
    // Version 2 and after say why they exist.
    if (revising || (latest?.revision ?? 1) > 1) {
      block.append(area("Pourquoi ce changement ?", state.changeReason, (text) => (state.changeReason = text)));
    }
    const feedback = node("p", "aide");
    feedback.setAttribute("role", "status");
    const send = (validate: boolean) => {
      const text = textOf(state);
      if (typeof text === "string") {
        feedback.textContent = text;
        return;
      }
      const target = isin!;
      convictionSave(target, text, current.revision, validate)
        .then(() => {
          drafts.delete(target);
          if (target !== isin) return;
          draft = null;
          return load();
        })
        .catch((error) => (feedback.textContent = errorText(error)));
    };
    const actions = node("div", "attentes-actions");
    actions.append(
      button("Valider", () => send(true), "bouton principal"),
      button("Enregistrer le brouillon", () => send(false)),
    );
    if (revising) {
      actions.append(
        button("Abandonner la révision", () => {
          drafts.delete(isin!);
          draft = null;
          draw();
        }),
      );
    }
    block.append(actions, feedback);
    return block;
  }

  function ruleText(check: ConvictionCheck): string {
    if (!check.metric) return "Jugement personnel";
    const label = METRICS.find(([key]) => key === check.metric)?.[1] ?? check.metric;
    const sense = check.direction === "BELOW" ? "sous" : "au-dessus de";
    return `${label} ${sense} ${nombre(check.threshold!)} pendant ${check.periods} période(s) de suite`;
  }

  /** The verdict is the user's: Vigie only shows what the publications say. */
  function revisit(check: ConvictionCheck): void {
    const target = isin!;
    const verdict = choix(Object.entries(STATES) as [ConvictionState, string][], "WATCH");
    const reason = node("textarea");
    reason.rows = 3;
    reason.maxLength = 4000;
    const feedback = node("p", "aide");
    const opened = dialogue("Revoir ce critère", (close) => [
      button("Annuler", close),
      button("Enregistrer ma revue", () => {
        reviewSave(target, check.id, verdict.value as ConvictionState, reason.value.trim() || null)
          .then(() => {
            close();
            return load();
          })
          .catch((error) => (feedback.textContent = errorText(error)));
      }, "bouton principal"),
    ]);
    opened.body.append(node("p", "", check.text), champ("Mon constat", verdict).box, champ("Pourquoi (facultatif)", reason).box, feedback);
  }

  function checkLine(check: ConvictionCheck, current: Conviction, older: ConvictionVersion[]): HTMLElement {
    const item = node("li", "conviction-ligne");
    item.append(node("p", "", check.text), node("p", "discret", `${ruleText(check)}${check.source ? ` · source : ${check.source}` : ""}`));
    const observed = current.observed[check.key];
    if (observed) {
      const values = observed.values.map(([end, value]) => `${nombre(value)} (période close le ${dateFr(end)})`).join(", ");
      item.append(node("p", "discret", `Publications : ${STATES[observed.state]}${values ? ` — ${values}` : ""}`));
    }
    // The last verdict on this check, even given on an earlier version.
    const reviews = [check, ...older.flatMap((version) => version.checks.filter((one) => one.key === check.key))]
      .flatMap((one) => one.reviews)
      .sort((a, b) => b.createdAt - a.createdAt);
    const last = reviews[0];
    item.append(
      node("p", "", last ? `Mon constat du ${day(last.createdAt)} : ${STATES[last.state]}` : "Pas encore revu."),
    );
    if (last) {
      item.append(node("p", "discret", `Faits d'alors : ${last.observation}${last.reason ? ` — ${last.reason}` : ""}`));
    }
    item.append(button("Revoir", () => revisit(check), "lien"));
    return item;
  }

  function answers(version: ConvictionVersion): HTMLElement {
    const list = node("dl", "conviction-reponses");
    for (const [key, label] of QUESTIONS) list.append(node("dt", "", label), node("dd", "", version[key] || "—"));
    if (version.notes) list.append(node("dt", "", "Notes"), node("dd", "", version.notes));
    return list;
  }

  function validated(current: Conviction, version: ConvictionVersion): HTMLElement {
    const block = node("div");
    block.append(
      node("p", "discret", `Version ${version.revision}, validée le ${day(version.validatedAt!)}${version.nextReview ? ` · prochaine revue le ${dateFr(version.nextReview)}` : ""}`),
    );
    if (current.news.length && current.since) {
      const news = node("div", "conviction-nouveau");
      news.append(node("p", "", `Depuis ta dernière revue du ${dateFr(current.since)} :`));
      const list = node("ul", "liste-simple");
      for (const one of current.news) {
        list.append(node("li", "", `${dateFr(one.day)} : résultats connus pour la période close le ${dateFr(one.periodEnd)}`));
      }
      news.append(list);
      block.append(news);
    }
    block.append(answers(version));
    const scenario = current.scenarios.find((one) => one.id === version.scenarioId);
    if (scenario) block.append(node("p", "discret", `Scénarios liés : version ${scenario.revision} du ${day(scenario.createdAt)}.`));
    if (version.checks.length) {
      const list = node("ul", "liste-simple");
      for (const check of version.checks) list.append(checkLine(check, current, current.versions.slice(1)));
      block.append(list);
    }
    const actions = node("div", "attentes-actions");
    actions.append(
      button("Réviser", () => {
        draft = draftOf(version);
        drafts.set(isin!, draft);
        draw();
      }),
    );
    block.append(actions);
    return block;
  }

  function earlier(current: Conviction): HTMLElement | null {
    const older = current.versions.slice(1);
    if (!older.length) return null;
    const block = node("details", "conviction-anciennes");
    block.append(node("summary", "", `Versions précédentes (${older.length})`));
    for (const version of older) {
      const item = node("div", "scenario-version");
      item.append(node("p", "", `Version ${version.revision}, validée le ${day(version.validatedAt!)}`));
      // What the next one said it changed.
      const after = current.versions.find((one) => one.revision === version.revision + 1);
      if (after?.changeReason) item.append(node("p", "discret", `Changée ensuite parce que : ${after.changeReason}`));
      item.append(answers(version));
      const list = node("ul", "liste-simple");
      for (const check of version.checks) list.append(node("li", "", `${check.text} (${ruleText(check)})`));
      item.append(list);
      block.append(item);
    }
    return block;
  }

  function draw(): void {
    const title = node("h2", "", "Ma conviction");
    if (estDiscret()) {
      host.replaceChildren(title, node("p", "vide", "Tes convictions sont masquées en mode discret."));
      return;
    }
    const current = found;
    if (!current) {
      host.replaceChildren(title);
      return;
    }
    const latest = current.versions[0];
    const parts: HTMLElement[] = [
      title,
      node("p", "lecture", "Ce que tu penses, écrit par toi et gardé sur cet ordinateur. Une publication ou une baisse du cours ne le change pas."),
    ];
    if (latest && !latest.validatedAt && !draft) {
      draft = draftOf(latest);
      drafts.set(isin!, draft);
    }
    if (draft) {
      parts.push(form(draft, current));
    } else if (latest) {
      parts.push(validated(current, latest));
    } else {
      parts.push(
        button("Écrire ma conviction", () => {
          draft = draftOf();
          drafts.set(isin!, draft);
          draw();
        }),
      );
    }
    const before = earlier(current);
    if (before) parts.push(before);
    if (latest) {
      parts.push(
        button("Effacer ma conviction sur ce titre", () => {
          const target = isin!;
          void confirmer("Effacer la conviction", "Toutes les versions, critères et revues de ce titre seront effacés. C'est définitif.", "Effacer").then((yes) => {
            if (!yes) return;
            drafts.delete(target);
            draft = null;
            convictionDelete(target).then(load).catch(report);
          });
        }, "lien"),
      );
    }
    host.replaceChildren(...parts);
  }

  async function load(): Promise<void> {
    const target = isin;
    if (!target) return;
    const mine = ++ticket;
    const next = await convictionGet(target);
    if (mine !== ticket || target !== isin) return;
    found = next;
    draw();
  }

  onDiscret(draw);

  return {
    show(target: string): void {
      if (target !== isin) {
        isin = target;
        found = null;
        draft = drafts.get(target) ?? null;
        draw();
      }
      load().catch(report);
    },
  };
}
