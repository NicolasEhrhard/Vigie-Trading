// « Qu'est-ce que je pourrais avoir mal compris ? » (PLAN-5 § 5.9): the local dossier, what
// would be sent, and Claude's answer. Facts shown are lines of the dossier. Nothing is saved.
import {
  AI_BUSY,
  AI_NO_CODE,
  AI_NO_CONSENT,
  AI_NO_KEY,
  counterDossier,
  counterRun,
  errorText,
  type CounterAnswer,
  type CounterArgument,
  type Dossier,
  type Observation,
} from "../api";
import { dateFr } from "../format";
import type { createClaudeDialogs } from "./claudeDialogs";
import { button, node } from "./outils";

type Dialogs = ReturnType<typeof createClaudeDialogs>;

const NOT_READY = "Claude n'est pas configuré : le dossier et « Ma conviction » restent utilisables sans lui.";

interface Shown {
  dossier?: Dossier;
  answer?: CounterAnswer;
  running: boolean;
  failure?: string;
}

function observations(list: Observation[]): HTMLElement {
  const made = node("ul", "liste-simple");
  for (const one of list) {
    const item = node("li", "", `[${one.id}] ${one.text}`);
    const origin = [one.day ? dateFr(one.day) : "", one.origin, one.limit ?? ""].filter(Boolean).join(" · ");
    item.append(node("div", "discret", origin));
    made.append(item);
  }
  return made;
}

function block(title: string, content: HTMLElement | null): HTMLElement[] {
  return content ? [node("h3", "sur", title), content] : [];
}

function argued(list: CounterArgument[]): HTMLElement | null {
  if (!list.length) return null;
  const made = node("ul", "liste-simple");
  for (const one of list) made.append(node("li", "", `${one.text} [${one.refs.join(", ")}]`));
  return made;
}

function plain(list: string[]): HTMLElement | null {
  if (!list.length) return null;
  const made = node("ul", "liste-simple");
  for (const one of list) made.append(node("li", "", one));
  return made;
}

function answer(found: CounterAnswer): HTMLElement[] {
  return [
    ...block("Faits sourcés", found.facts.length ? observations(found.facts) : null),
    ...block("Calculs de Vigie", found.calculations.length ? observations(found.calculations) : null),
    node("p", "aide", "Ce qui suit est une interprétation de Claude, à discuter : ce n'est ni un fait ni un conseil."),
    ...block("Arguments favorables", argued(found.pros)),
    ...block("Arguments contraires", argued(found.cons)),
    ...block("Ce qu'il faut supposer", argued(found.assumptions)),
    ...block("Ce qui le contredirait", plain(found.invalidation)),
    ...block("À vérifier", plain(found.toCheck)),
    ...block("Scénarios à discuter", plain(found.variants)),
    ...(found.unknownRefs
      ? [node("p", "discret", `${found.unknownRefs} référence(s) à des observations qui n'existent pas ont été retirées.`)]
      : []),
  ];
}

export function createContre(host: HTMLElement, dialogs: Dialogs) {
  let isin: string | null = null;
  /** What was read and received for each instrument, while the application runs. */
  const kept = new Map<string, Shown>();

  const state = (target: string): Shown => {
    let found = kept.get(target);
    if (!found) kept.set(target, (found = { running: false }));
    return found;
  };

  async function preview(target: string): Promise<void> {
    const shown = state(target);
    try {
      shown.dossier = await counterDossier(target);
      shown.failure = undefined;
    } catch (error) {
      shown.failure = errorText(error);
    }
    if (target === isin) draw();
  }

  async function ask(target: string): Promise<void> {
    const shown = state(target);
    if (shown.running || !(await dialogs.ensureConsent())) return;
    shown.running = true;
    shown.failure = undefined;
    shown.answer = undefined;
    if (target === isin) draw();
    try {
      const found = await counterRun(target);
      // Given up meanwhile: the answer is dropped.
      if (shown.running) shown.answer = found;
    } catch (error) {
      const text = errorText(error);
      if (shown.running && text !== AI_NO_CONSENT && text !== AI_BUSY) {
        shown.failure = text === AI_NO_KEY || text === AI_NO_CODE ? NOT_READY : text;
      }
    }
    shown.running = false;
    if (target === isin) draw();
  }

  function draw(): void {
    const title = node("h2", "", "Qu'est-ce que je pourrais avoir mal compris ?");
    const target = isin;
    if (!target) {
      host.replaceChildren(title);
      return;
    }
    const shown = state(target);
    const parts: HTMLElement[] = [
      title,
      node(
        "p",
        "lecture",
        "Claude cherche les arguments pour et contre à partir d'un dossier de données publiques sur ce titre. Ni tes montants, ni tes quantités, ni tes opérations, ni tes notes n'en font partie.",
      ),
    ];
    const actions = node("div", "attentes-actions");
    actions.append(button("Voir ce qui partirait", () => void preview(target)));
    if (shown.running) {
      actions.append(
        button("Ne pas attendre la réponse", () => {
          shown.running = false;
          draw();
        }, "lien"),
      );
    } else {
      actions.append(button("Demander à Claude", () => void ask(target), "bouton principal"));
    }
    actions.append(
      button("Noter mes contre-arguments", () =>
        document.querySelector("#conviction")?.scrollIntoView({ behavior: "smooth", block: "start" }), "lien"),
    );
    parts.push(actions);
    if (shown.running) parts.push(node("p", "discret", "Claude lit le dossier… (une à deux minutes)"));
    if (shown.failure) {
      const failure = node("p", "baisse", shown.failure);
      failure.setAttribute("role", "status");
      parts.push(failure);
    }
    if (shown.answer) parts.push(...answer(shown.answer));
    if (shown.dossier) {
      const detail = node("details");
      detail.open = !shown.answer;
      detail.append(
        node("summary", "", `Dossier envoyé : ${shown.dossier.name}, ${shown.dossier.category.toLowerCase()}, ${shown.dossier.observations.length} observation(s)`),
        shown.dossier.observations.length
          ? observations(shown.dossier.observations)
          : node("p", "vide", "Aucune donnée locale sur ce titre."),
      );
      parts.push(detail);
    }
    host.replaceChildren(...parts);
  }

  return {
    show(target: string): void {
      if (target === isin) return;
      isin = target;
      draw();
    },
  };
}
