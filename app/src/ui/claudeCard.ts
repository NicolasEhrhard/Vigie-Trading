import {
  aiAnalysesList,
  aiAnalysisGet,
  aiAnalyzeInstrument,
  aiBriefRun,
  aiBriefToday,
  aiRunning,
  aiStatus,
  errorText,
  openLink,
  AI_BUSY,
  AI_NO_CODE,
  AI_NO_CONSENT,
  AI_NO_KEY,
  type AiRunningEvent,
  type AiSource,
  type AiStatus,
  type AnalysisItem,
  type AnalysisView,
  brokerNow,
} from "../api";
import { dateFr, nombre, parisDay, parisParts } from "../format";
import { notReady, type createClaudeDialogs } from "./claudeDialogs";
import { renderMarkdown } from "./markdown";

type Dialogs = ReturnType<typeof createClaudeDialogs>;

const MODELS: Record<string, { name: string; short: string; cost: string }> = {
  "claude-opus-5-5": { name: "Claude Opus 5.5", short: "Opus 5.5", cost: "0,10 à 0,30 $" },
  "claude-sonnet-5-5": { name: "Claude Sonnet 5.5", short: "Sonnet 5.5", cost: "0,05 à 0,15 $" },
};
const TONES = { positif: "--hausse", prudent: "--laiton", negatif: "--baisse" } as const;
export const AI_SHEET_WARNING =
  "Analyse générée par Claude à partir des données de l'application et de recherches sur le web. Elle peut contenir des erreurs. Ce n'est pas un conseil en investissement.";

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

function button(label: string, className = "bouton"): HTMLButtonElement {
  const created = node("button", className, label);
  created.type = "button";
  return created;
}

/** « Opus 5.5 » for a known model, else the name as given. */
export function modelName(model: string): string {
  return (
    MODELS[model]?.short ??
    Object.entries(MODELS).find(([id]) => model.startsWith(id))?.[1].short ??
    model
  );
}

function hour(ts: number): string {
  const parts = parisParts(ts);
  return `${String(parts.hour).padStart(2, "0")}:${String(parts.minute).padStart(2, "0")}`;
}

/** « 30 nov. 2026 à 17:52 ». */
export function dateTime(ts: number): string {
  return `${dateFr(parisDay(ts))} à ${hour(ts)}`;
}

/** The cost of a request; nothing is billed for one made with the subscription. */
export function costText(cost: number | undefined): string {
  if (cost === undefined) return "coût inconnu";
  return cost === 0 ? "compris dans ton abonnement" : `≈ ${nombre(cost)} $`;
}

/** The sources of a text of Claude: a numbered list of links that open the browser. */
export function sourceList(sources: AiSource[], report: (error: unknown) => void): HTMLOListElement {
  const list = node("ol");
  for (const source of sources) {
    const item = node("li");
    if (source.url.startsWith("https://")) {
      const link = node("a", "lien", source.title);
      link.href = source.url;
      link.addEventListener("click", (event) => {
        event.preventDefault();
        openLink(source.url).catch(report);
      });
      item.append(link);
    } else {
      item.append(source.title);
    }
    list.append(item);
  }
  return list;
}

function waitingLine(text: string, running = false): HTMLElement {
  return node("div", running ? "etape en-cours" : "etape", text);
}

const report = (error: unknown) => console.error(error);

/** What the screen does with a failed call: the state it shows. */
type Failure = { kind: "not-ready" } | { kind: "message"; text: string } | null;

function failureOf(error: unknown): Failure {
  const text = errorText(error);
  if (text === AI_NO_KEY || text === AI_NO_CODE) return { kind: "not-ready" };
  // The user cancelled the consent; a request already running is shown as running.
  if (text === AI_NO_CONSENT || text === AI_BUSY) return null;
  return { kind: "message", text };
}

// ---- The banner of the analysis, on the sheet ----

/** The banner of the sheet (§ 7.7): five states. Gives the analysis shown to the sheet. */
export function createInstrumentBanner(deps: {
  host: HTMLElement;
  dialogs: Dialogs;
  /** Name of the instrument shown. */
  name: () => string;
  /** The analysis shown changed. */
  onChange: () => void;
}) {
  const { host, dialogs } = deps;
  let isin: string | null = null;
  let status: AiStatus | null = null;
  let analysis: AnalysisView | null = null;
  let items: AnalysisItem[] = [];
  let running = false;
  let failure: string | null = null;
  let loaded = false;
  let ticket = 0;

  function tone(): string {
    const value = analysis?.analysis?.verdict.ton;
    return `var(${value ? TONES[value] : "--texte-3"})`;
  }

  function scrollTo(selector: string): void {
    document.querySelector(selector)?.scrollIntoView({ behavior: "smooth", block: "start" });
  }

  function openSettings(): void {
    dialogs.openSettings().catch(report);
  }

  function box(...children: (Node | string)[]): void {
    host.replaceChildren(...children);
  }

  function renderNever(): void {
    const info = MODELS[status?.model ?? ""] ?? MODELS["claude-opus-5-5"];
    const price =
      status?.access === "subscription"
        ? "elle compte dans les limites de ton abonnement,"
        : `coût estimé ${info.cost}`;
    const launch = button("Lancer l'analyse", "bouton principal");
    launch.addEventListener("click", () => void run());
    const buttons = node("div", "boutons");
    buttons.append(launch);
    box(
      node("div", "titre", "Pas encore d'analyse par Claude pour ce titre"),
      node(
        "p",
        "these",
        `Les graphiques ci-dessous sont calculés par l'application. Claude ajoute le verdict, le contexte hors analyse technique, les niveaux, la figure, Fibonacci, les scénarios et une phrase de lecture sous chaque graphique. Environ une à deux minutes ; ${price} avec ${info.name}.`,
      ),
      buttons,
    );
  }

  function renderRunning(): void {
    const steps = node("div", "these");
    steps.style.display = "grid";
    steps.style.gap = "6px";
    steps.style.marginTop = "4px";
    const note = node("div", "", "Tu peux changer de page, l'analyse continue.");
    note.style.fontSize = "12px";
    note.style.color = "var(--texte-3)";
    steps.append(
      waitingLine("A rassemblé les cours, les indicateurs et ta position"),
      waitingLine("Cherche le contexte et rédige… (jusqu'à 3 minutes)", true),
      note,
    );
    box(node("div", "titre", `Claude analyse ${deps.name()}…`), steps);
  }

  function renderNotReady(): void {
    const info = notReady(status);
    const add = button(info.action, "bouton principal");
    add.addEventListener("click", openSettings);
    const buttons = node("div", "boutons");
    buttons.append(add);
    box(
      node("div", "titre", `Pour l'analyse par Claude, ${info.title}`),
      node("p", "these", info.text),
      buttons,
    );
  }

  function renderError(): void {
    const retry = button("Réessayer", "bouton principal");
    retry.addEventListener("click", () => void run());
    const settings = button("Réglages de Claude");
    settings.addEventListener("click", openSettings);
    const buttons = node("div", "boutons");
    buttons.append(retry, settings);
    box(
      node("div", "titre baisse", failure ?? ""),
      node("p", "these", "La dernière analyse n'a pas abouti."),
      buttons,
    );
  }

  function renderReady(view: AnalysisView): void {
    const analysisData = view.analysis;
    if (!analysisData) return renderNever();
    const levels = button("Voir les niveaux");
    levels.addEventListener("click", () => scrollTo("#niveaux"));
    const season = button("Saisonnalité");
    season.addEventListener("click", () => scrollTo("#saison"));
    const buttons = node("div", "boutons");
    buttons.append(levels, season);

    const meta = node("div", "meta-ia");
    const searches = view.webSearches;
    meta.append(
      node("span", "marque-ia", "Claude"),
      node("span", "", `Analyse du ${dateTime(view.createdAt)}`),
      node(
        "span",
        "",
        [
          modelName(view.model),
          `${nombre(view.tokens, 0)} jetons`,
          searches > 0 ? `${searches} recherche${searches > 1 ? "s" : ""} web` : "",
          costText(view.costUsd),
        ]
          .filter(Boolean)
          .join(" · "),
      ),
    );
    const again = button("Relancer l'analyse", "lien");
    again.addEventListener("click", () => void run());
    meta.append(again);
    const others = items.filter((item) => item.id !== view.id);
    if (others.length) {
      const select = node("select");
      select.style.cssText =
        "background:var(--panneau-2);color:var(--texte-2);border:1px solid var(--trait);border-radius:5px;font:inherit;font-size:12px";
      select.append(new Option("Analyses précédentes", ""));
      for (const item of others) select.append(new Option(dateTime(item.createdAt), String(item.id)));
      select.addEventListener("change", () => {
        if (select.value) void show(Number(select.value));
      });
      meta.append(select);
    }
    if (failure) {
      const problem = node("span", "baisse", `La dernière tentative a échoué : ${failure}`);
      meta.append(problem);
    }
    host.style.setProperty("--ton", tone());
    box(
      node("div", "titre", analysisData.verdict.texte),
      node("p", "these", analysisData.these),
      buttons,
      meta,
    );
  }

  function render(): void {
    host.style.setProperty("--ton", "var(--texte-3)");
    if (!loaded) return box();
    if (running) renderRunning();
    else if (analysis) renderReady(analysis);
    else if (failure) renderError();
    else if (status && !status.ready) renderNotReady();
    else renderNever();
    host.style.setProperty("--ton", analysis && !running ? tone() : "var(--texte-3)");
  }

  async function show(id: number): Promise<void> {
    const mine = ticket;
    const view = await aiAnalysisGet(id);
    if (mine !== ticket) return;
    analysis = view;
    render();
    deps.onChange();
  }

  /** Reads everything about an instrument again. */
  async function load(target: string, keepShown = false): Promise<void> {
    ticket += 1;
    const mine = ticket;
    if (target !== isin || !keepShown) {
      isin = target;
      analysis = null;
      items = [];
      running = false;
      failure = null;
      loaded = false;
      render();
      deps.onChange();
    }
    const [newStatus, active, list] = await Promise.all([
      aiStatus().catch(() => null),
      aiRunning().catch(() => []),
      aiAnalysesList(target).catch(() => [] as AnalysisItem[]),
    ]);
    if (mine !== ticket) return;
    status = newStatus;
    running = active.some((entry) => entry.feature === "INSTRUMENT" && entry.isin === target);
    items = list;
    // Keep the analysis chosen in the selector while it still exists.
    const wanted = analysis && list.some((item) => item.id === analysis?.id) ? analysis.id : list[0]?.id;
    analysis = wanted === undefined ? null : await aiAnalysisGet(wanted);
    if (mine !== ticket) return;
    loaded = true;
    render();
    deps.onChange();
  }

  async function run(): Promise<void> {
    const target = isin;
    if (!target || running) return;
    if (!(await dialogs.ensureConsent())) return;
    failure = null;
    running = true;
    render();
    try {
      const broker = brokerNow();
      const view = await aiAnalyzeInstrument(target);
      // Written about the position held at the broker shown before.
      if (broker !== brokerNow() && target === isin) return void (await load(target, true));
      if (target === isin) {
        analysis = view;
        items = await aiAnalysesList(target);
      }
    } catch (error) {
      const problem = failureOf(error);
      if (problem?.kind === "not-ready" && status) status.ready = false;
      if (problem?.kind === "message") failure = problem.text;
      if (problem === null && errorText(error) === AI_BUSY) return;
    }
    if (target === isin) {
      running = false;
      render();
      deps.onChange();
    }
  }

  dialogs.onChange(() => {
    aiStatus()
      .then((value) => {
        status = value;
        render();
      })
      .catch(report);
  });

  return {
    /** Shows the state of the analysis of an instrument. */
    load,
    /** The analysis shown, when there is one. */
    current: (): AnalysisView | null => analysis,
    /** The core started or ended a request. */
    running(event: AiRunningEvent): void {
      if (event.feature !== "INSTRUMENT" || event.isin !== isin) return;
      if (event.running) {
        running = true;
        render();
      } else if (isin) {
        // The result is in the database: read it, unless this window already has it.
        void load(isin, true).catch(report);
      }
    },

  };
}

// ---- The card of the brief, on the Bilan view ----

/** The card « Ta journée expliquée » (§ 7.7): the same states as the banner. */
export function createBriefCard(deps: { host: HTMLElement; dialogs: Dialogs }) {
  const { dialogs } = deps;
  const card = node("article", "carte-ia");
  card.id = "brief";
  const head = node("header");
  head.append(node("h2", "", "Ta journée expliquée"), node("span", "marque-ia", "Claude"));
  const body = node("div", "corps");
  card.append(head, body);
  deps.host.replaceChildren(card);

  let status: AiStatus | null = null;
  let brief: AnalysisView | null = null;
  let running = false;
  let failure: string | null = null;
  let loaded = false;
  let ticket = 0;

  function openSettings(): void {
    dialogs.openSettings().catch(report);
  }

  function renderNever(): void {
    const intro = node(
      "p",
      "discret",
      "Claude lit les variations de tes positions et cherche dans l'actualité pourquoi elles ont bougé.",
    );
    intro.style.fontSize = "13px";
    const launch = button("Expliquer ma journée", "bouton principal");
    launch.addEventListener("click", () => void run());
    const line = node("p");
    line.style.marginTop = "12px";
    line.append(launch);
    body.replaceChildren(
      intro,
      line,
      node("p", "avertissement", "Le premier usage affiche ce qui est envoyé à Claude."),
    );
  }

  function renderRunning(): void {
    const steps = node("div");
    steps.style.display = "grid";
    steps.style.gap = "8px";
    steps.append(
      waitingLine("A rassemblé tes positions du jour"),
      waitingLine("Cherche l'actualité et rédige…", true),
    );
    body.replaceChildren(steps);
  }

  function renderNotReady(): void {
    const info = notReady(status);
    const add = button(info.action, "bouton principal");
    add.addEventListener("click", openSettings);
    const line = node("p");
    line.style.marginTop = "12px";
    line.append(add);
    body.replaceChildren(
      node("p", "discret", `Pour expliquer ta journée, ${info.title}. ${info.text}`),
      line,
    );
  }

  function renderError(): void {
    const retry = button("Réessayer", "bouton principal");
    retry.addEventListener("click", () => void run());
    const settings = button("Réglages de Claude");
    settings.addEventListener("click", openSettings);
    const line = node("p");
    line.style.marginTop = "12px";
    line.style.display = "flex";
    line.style.gap = "8px";
    line.append(retry, settings);
    body.replaceChildren(node("p", "baisse", failure ?? ""), line);
  }

  function renderDone(view: AnalysisView): void {
    const text = node("div", "md");
    text.append(renderMarkdown(view.text ?? ""));
    const parts: (Node | string)[] = [text];
    if (view.sources.length) {
      const sources = node("div", "sources", "Sources");
      sources.append(sourceList(view.sources, report));
      parts.push(sources);
    }
    const meta = node("div", "meta-ia");
    meta.append(
      node("span", "", `Aujourd'hui à ${hour(view.createdAt)}`),
      node("span", "", modelName(view.model)),
      node("span", "", costText(view.costUsd)),
    );
    const again = button("Refaire", "lien");
    again.addEventListener("click", () => void run());
    meta.append(again);
    if (view.truncated) meta.append(node("span", "", "Réponse coupée par la limite de longueur."));
    if (failure) meta.append(node("span", "baisse", `La dernière tentative a échoué : ${failure}`));
    parts.push(meta, node("p", "avertissement", "Généré par Claude. Ce n'est pas un conseil en investissement."));
    body.replaceChildren(...parts);
  }

  function render(): void {
    if (!loaded) return body.replaceChildren();
    if (running) renderRunning();
    else if (brief) renderDone(brief);
    else if (failure) renderError();
    else if (status && !status.ready) renderNotReady();
    else renderNever();
  }

  /** Reads the brief of today again. */
  async function load(): Promise<void> {
    ticket += 1;
    const mine = ticket;
    const [newStatus, active, today] = await Promise.all([
      aiStatus().catch(() => null),
      aiRunning().catch(() => []),
      aiBriefToday().catch(() => null),
    ]);
    if (mine !== ticket) return;
    status = newStatus;
    running = active.some((entry) => entry.feature === "BRIEF");
    brief = today;
    loaded = true;
    render();
  }

  async function run(): Promise<void> {
    if (running) return;
    if (!(await dialogs.ensureConsent())) return;
    failure = null;
    running = true;
    render();
    const broker = brokerNow();
    try {
      const written = await aiBriefRun();
      // Written about the broker shown before: it waits in its own space.
      if (broker !== brokerNow()) return void (await load());
      brief = written;
    } catch (error) {
      const problem = failureOf(error);
      if (problem?.kind === "not-ready" && status) status.ready = false;
      if (problem?.kind === "message") failure = problem.text;
      if (problem === null && errorText(error) === AI_BUSY) return;
    }
    running = false;
    render();
  }

  dialogs.onChange(() => {
    aiStatus()
      .then((value) => {
        status = value;
        render();
      })
      .catch(report);
  });

  return {
    load,
    /** The core started or ended a request. */
    running(event: AiRunningEvent): void {
      if (event.feature !== "BRIEF") return;
      if (event.running) {
        running = true;
        render();
      } else {
        void load().catch(report);
      }
    },
  };
}
