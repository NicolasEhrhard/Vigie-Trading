// Goals (PLAN-6 § 5.2): an amount at a date, three yearly rates typed by the user, the planned
// path and what happened. The preview never writes; saving adds a revision.
import {
  errorText,
  goalArchive,
  goalDelete,
  goalPreview,
  goalRates,
  goalSave,
  goalsList,
  type GoalInput,
  type GoalView,
  type PastRates,
  type RateOrigin,
} from "../api";
import { dateFr, estDiscret, MASQUE, montant, onDiscret } from "../format";
import { EXCLUDED_NOTE, PROJECTION_NOTE } from "./fraisView";

const SCOPES: [string, string][] = [
  ["ALL", "Tous les comptes"],
  ["PEA,CTO", "PEA + CTO"],
  ["PEA", "PEA"],
  ["CTO", "CTO"],
  ["CRYPTO", "Crypto"],
];
const SVG = "http://www.w3.org/2000/svg";

function node<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text = ""): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

function svgNode(tag: string, attributes: Record<string, string | number>): SVGElement {
  const created = document.createElementNS(SVG, tag);
  for (const [key, value] of Object.entries(attributes)) created.setAttribute(key, String(value));
  return created;
}

const one = (value: number) => value.toLocaleString("fr-FR", { minimumFractionDigits: 1, maximumFractionDigits: 1 });
const rateText = (value: number) => `${one(value)} %`;
const personal = (value: number) => (estDiscret() ? `${MASQUE} %` : rateText(value));
const monthYear = (day: string) =>
  new Date(`${day}T12:00:00`).toLocaleDateString("fr-FR", { month: "long", year: "numeric" });
const readNumber = (input: HTMLInputElement) => Number(input.value.replace(/\s/g, "").replace(",", "."));
const scopeName = (scope: string) => SCOPES.find(([key]) => key === scope)?.[1] ?? scope;

export function createObjectifsView() {
  const page = document.querySelector<HTMLElement>("#objectifsPage")!;
  const list = node("ul", "liste-objectifs");
  const showArchived = node("label", "case-frais");
  const archivedBox = node("input");
  archivedBox.type = "checkbox";
  showArchived.append(archivedBox, node("span", "", "Montrer les objectifs archivés"));
  const side = node("div", "objectifs-cote");
  side.append(list, showArchived);
  const detail = node("div", "objectif-detail");
  page.replaceChildren(side, detail);

  let goals: GoalView[] = [];
  let selected: number | null = null;
  let draft = false;
  let preview: GoalView | null = null;
  let rates: PastRates | null = null;
  let previewTicket = 0;
  let timer = 0;
  let realEuros = false;

  // ---- The form ----
  const fields = {
    name: node("input"),
    target: node("input", "saisie-perso"),
    day: node("input"),
    scope: node("select"),
    monthly: node("input", "saisie-perso"),
    low: node("input", "saisie-perso"),
    mid: node("input", "saisie-perso"),
    high: node("input", "saisie-perso"),
    inflation: node("input"),
  };
  fields.day.type = "date";
  for (const [key, label] of SCOPES) fields.scope.add(new Option(label, key));
  for (const input of [fields.target, fields.monthly, fields.low, fields.mid, fields.high, fields.inflation]) {
    input.inputMode = "decimal";
  }
  let midOrigin: RateOrigin = "MANUAL";
  let midPeriod: string | null = null;
  fields.mid.addEventListener("input", () => {
    midOrigin = "MANUAL";
    midPeriod = null;
  });
  const realBox = node("input");
  realBox.type = "checkbox";

  function box(label: string, input: HTMLElement): HTMLElement {
    const found = node("label", "champ-frais");
    found.append(node("span", "", label), input);
    return found;
  }

  function readInput(): GoalInput | string {
    const numbers = {
      target: readNumber(fields.target),
      monthly: readNumber(fields.monthly),
      low: readNumber(fields.low),
      mid: readNumber(fields.mid),
      high: readNumber(fields.high),
      inflation: readNumber(fields.inflation),
    };
    if (Object.values(numbers).some((value) => !Number.isFinite(value))) return "Un nombre n'est pas lisible.";
    if (!fields.day.value) return "Choisis une date cible.";
    return {
      name: fields.name.value.trim(),
      scope: fields.scope.value,
      targetDay: fields.day.value,
      midOrigin,
      midPeriod,
      ...numbers,
    };
  }

  function fill(view: GoalView | null): void {
    const revision = view?.goal.revisions[view.goal.revisions.length - 1];
    fields.name.value = view?.goal.name ?? "";
    fields.target.value = view ? String(view.goal.target).replace(".", ",") : "";
    fields.day.value = view?.goal.targetDay ?? "";
    fields.scope.value = view?.goal.scope ?? "ALL";
    fields.scope.disabled = !!view;
    fields.monthly.value = String(revision?.monthly ?? 0).replace(".", ",");
    // Vigie chooses no rate: 0 % until the user types one or takes one from the past.
    fields.low.value = String(revision?.low ?? 0).replace(".", ",");
    fields.mid.value = String(revision?.mid ?? 0).replace(".", ",");
    fields.high.value = String(revision?.high ?? 0).replace(".", ",");
    fields.inflation.value = String(revision?.inflation ?? 0).replace(".", ",");
    midOrigin = revision?.midOrigin ?? "MANUAL";
    midPeriod = revision?.midPeriod ?? null;
  }

  // ---- Drawing ----
  const error = node("p", "erreur-frais");
  error.hidden = true;
  const cards = node("div", "frais-chiffres");
  const needed = node("p", "aide");
  const chart = node("div", "objectif-courbe saisie-perso");
  const legend = node("div", "legende-objectif");
  const reading = node("div", "lecture-objectif");
  const note = node("p", "aide");
  const revisions = node("details", "revisions-objectif");
  const freedom = node("details", "revisions-objectif");
  const takes = node("div", "frais-reprises");
  const actions = node("div", "cible-actions");

  function fail(problem: unknown): void {
    error.hidden = false;
    error.textContent = errorText(problem);
  }

  function renderList(): void {
    list.replaceChildren();
    for (const view of goals.filter((found) => archivedBox.checked || !found.goal.archived)) {
      const button = node("button", "objectif-ligne");
      button.type = "button";
      button.setAttribute("aria-current", String(view.goal.id === selected && !draft));
      const progress = Math.max(0, Math.min(1, view.evaluation.standing.value / view.goal.target));
      const bar = node("div", "barre-progres");
      const filled = node("i");
      filled.style.width = `${progress * 100}%`;
      bar.append(filled);
      button.append(
        node("span", "nom", view.goal.name + (view.goal.archived ? " (archivé)" : "")),
        node("span", "tres-discret", `${montant(view.goal.target, 0)} · ${monthYear(view.goal.targetDay)} · ${scopeName(view.goal.scope)}`),
        bar,
      );
      button.addEventListener("click", () => select(view.goal.id));
      list.appendChild(node("li")).append(button);
    }
    const add = node("button", "objectif-ligne nouveau", "+ Nouvel objectif");
    add.type = "button";
    add.setAttribute("aria-current", String(draft));
    add.addEventListener("click", () => {
      draft = true;
      selected = null;
      fill(null);
      preview = null;
      renderList();
      renderDetail();
      fields.name.focus();
    });
    list.appendChild(node("li")).append(add);
  }

  function renderTakes(): void {
    takes.replaceChildren();
    const take = (label: string, rate: number, origin: RateOrigin, period: string) => {
      const button = node("button", "lien", label);
      button.type = "button";
      button.addEventListener("click", () => {
        fields.mid.value = one(rate).replace(/\s/g, "");
        midOrigin = origin;
        midPeriod = period;
        schedule();
      });
      takes.append(button);
    };
    if (rates?.portfolio && !estDiscret()) {
      const found = rates.portfolio;
      take(
        `Centrale = mon rendement passé (${rateText(found.rate)}, ${dateFr(found.from)} → ${dateFr(found.to)})`,
        found.rate,
        "PORTFOLIO_IRR",
        `${found.from}/${found.to}`,
      );
    } else if (rates?.portfolioNote) takes.append(node("span", "tres-discret", rates.portfolioNote));
    for (const found of rates?.passive ?? []) {
      take(`Centrale = ${found.label} (${rateText(found.rate)})`, found.rate, "PASSIVE_REF", `${found.from}/${found.to}`);
    }
  }

  function card(label: string, rate: number, value: number, realValue: number, reached: string | undefined, months: number, target: number, targetDay: string, central: boolean): HTMLElement {
    const found = node("div", `frais-chiffre${central ? " central" : ""}`);
    const shown = realEuros ? realValue : value;
    const gap = ((value - target) / target) * 100;
    found.append(
      node("div", "lib", `${label} · ${personal(rate)}`),
      node("div", "val num", montant(shown, 0)),
      node(
        "div",
        "sous",
        estDiscret()
          ? ""
          : reached && reached <= targetDay
            ? `cible atteinte en ${monthYear(reached)}`
            : `cible non atteinte en ${monthYear(targetDay)} (${gap < 0 ? "−" : "+"}${one(Math.abs(gap))} %)` +
              (reached ? `, atteinte en ${monthYear(reached)}` : ""),
      ),
    );
    if (months === 0) found.lastElementChild!.textContent = "date cible atteinte";
    return found;
  }

  function drawChart(view: GoalView): void {
    const width = 760;
    const height = 260;
    const margin = { left: 60, right: 12, top: 14, bottom: 26 };
    const plan = view.evaluation.plan;
    if (plan.length < 2) {
      chart.replaceChildren();
      return;
    }
    const time = (day: string) => new Date(`${day}T12:00:00`).getTime();
    const t0 = time(plan[0].day);
    const t1 = time(plan[plan.length - 1].day);
    const top = Math.max(view.goal.target, ...plan.map((point) => point.high), ...view.real.map((point) => point.value)) * 1.05;
    const x = (day: string) => margin.left + ((time(day) - t0) / Math.max(1, t1 - t0)) * (width - margin.left - margin.right);
    const y = (value: number) => height - margin.bottom - (value / top) * (height - margin.top - margin.bottom);
    const svg = svgNode("svg", { viewBox: `0 0 ${width} ${height}`, role: "img" }) as SVGSVGElement;
    svg.setAttribute("aria-label", estDiscret() ? "Courbe masquée" : `Trajectoires prévues et réel, cible ${montant(view.goal.target, 0)}`);
    const step = top > 400_000 ? 100_000 : top > 150_000 ? 50_000 : top > 40_000 ? 20_000 : top > 10_000 ? 5_000 : 1_000;
    for (let value = 0; value <= top; value += step) {
      svg.append(svgNode("line", { x1: margin.left, x2: width - margin.right, y1: y(value), y2: y(value), class: "grille" }));
      const label = svgNode("text", { x: margin.left - 6, y: y(value) + 4, "text-anchor": "end" });
      label.textContent = estDiscret() ? "" : `${(value / 1000).toLocaleString("fr-FR")} k€`;
      svg.append(label);
    }
    const firstYear = Number(plan[0].day.slice(0, 4));
    const lastYear = Number(plan[plan.length - 1].day.slice(0, 4));
    const every = Math.max(1, Math.ceil((lastYear - firstYear) / 6));
    for (let year = firstYear + 1; year <= lastYear; year += every) {
      const day = `${year}-01-01`;
      if (time(day) > t1) break;
      const label = svgNode("text", { x: x(day), y: height - 8, "text-anchor": "middle" });
      label.textContent = String(year);
      svg.append(label);
    }
    const line = (points: [string, number][], className: string) =>
      svgNode("polyline", { points: points.map(([day, value]) => `${x(day).toFixed(1)},${y(value).toFixed(1)}`).join(" "), class: className });
    const band = [...plan.map((point) => `${x(point.day)},${y(point.high)}`), ...plan.map((point) => `${x(point.day)},${y(point.low)}`).reverse()];
    svg.append(svgNode("polygon", { points: band.join(" "), class: "bande" }));
    svg.append(line(plan.map((point) => [point.day, point.low]), "prudent"));
    svg.append(line(plan.map((point) => [point.day, point.high]), "prudent"));
    svg.append(line(plan.map((point) => [point.day, point.mid]), "central"));
    svg.append(svgNode("line", { x1: margin.left, x2: width - margin.right, y1: y(view.goal.target), y2: y(view.goal.target), class: "cible" }));
    const today = Math.min(x(view.today), width - margin.right);
    svg.append(svgNode("line", { x1: today, x2: today, y1: margin.top, y2: height - margin.bottom, class: "aujourdhui" }));
    const todayLabel = svgNode("text", { x: today + 4, y: margin.top + 10 });
    todayLabel.textContent = "aujourd'hui";
    svg.append(todayLabel);
    if (view.real.length > 1) svg.append(line(view.real.map((point) => [point.day, point.value]), "reel"));
    chart.replaceChildren(svg);
  }

  function renderDetail(): void {
    const view = preview ?? goals.find((found) => found.goal.id === selected) ?? null;
    detail.replaceChildren();
    if (!view && !draft) {
      detail.append(
        node("p", "discret", "Aucun objectif pour l'instant."),
        node("p", "aide", "Un objectif, c'est un montant à une date, sur un périmètre. Vigie projette ta valeur selon tes hypothèses, sans rien prévoir."),
      );
      return;
    }
    const form = node("div", "frais-reglages");
    form.append(
      box("Nom", fields.name),
      box("Montant cible (€)", fields.target),
      box("Date cible", fields.day),
      box("Périmètre", fields.scope),
      box("Versement mensuel (€)", fields.monthly),
    );
    const hypotheses = node("div", "frais-reglages");
    const realLabel = node("label", "case-frais");
    realLabel.append(realBox, node("span", "", "En euros d'aujourd'hui"));
    hypotheses.append(
      box("Prudente (% par an)", fields.low),
      box("Centrale (% par an)", fields.mid),
      box("Favorable (% par an)", fields.high),
      box("Inflation (% par an)", fields.inflation),
      realLabel,
    );
    renderTakes();
    detail.append(form, hypotheses, takes, error);
    if (view) {
      const evaluation = view.evaluation;
      const names = ["Prudente", "Centrale", "Favorable"];
      cards.replaceChildren(
        ...evaluation.cases.map((found, index) =>
          card(names[index], found.rate, found.value, found.realValue, found.reachedOn, evaluation.monthsLeft, view.goal.target, view.goal.targetDay, index === 1),
        ),
      );
      const mid = evaluation.cases[1].rate;
      needed.textContent =
        evaluation.neededMonthly === undefined
          ? ""
          : evaluation.neededMonthly === 0
            ? `Avec ${personal(mid)} par an, la cible serait atteinte sans autre versement.`
            : `Avec ${personal(mid)} par an, il faudrait ${montant(evaluation.neededMonthly)} par mois pour atteindre ${montant(view.goal.target, 0)} en ${monthYear(view.goal.targetDay)}, à partir de ${montant(evaluation.standing.value, 0)} aujourd'hui.` +
              (realEuros ? ` Valeurs en euros d'aujourd'hui, inflation de ${rateText(view.goal.revisions[view.goal.revisions.length - 1].inflation)}.` : "");
      drawChart(view);
      legend.replaceChildren(
        ...[
          ["reel", "Réel"],
          ["central", "Centrale prévue"],
          ["prudent", "Prudente et favorable"],
          ["cible", "Cible"],
        ].map(([className, label]) => {
          const item = node("span");
          item.append(node("i", className), label);
          return item;
        }),
      );
      const standing = evaluation.standing;
      const started = view.goal.startDay < view.today;
      reading.hidden = !started || draft;
      if (started) {
        const paidGap = standing.paid - standing.plannedPaid;
        const parts = [
          `Aujourd'hui : ${montant(standing.value, 0)}, contre ${montant(standing.planned, 0)} sur la trajectoire centrale prévue.`,
          `Tu as versé ${montant(Math.abs(paidGap), 0)} ${paidGap < 0 ? "de moins" : "de plus"} que prévu (${montant(standing.paid, 0)} au lieu de ${montant(standing.plannedPaid, 0)}).`,
        ];
        if (standing.gainPct !== undefined && standing.plannedGainPct !== undefined) {
          const gap = standing.gainPct - standing.plannedGainPct;
          parts.push(
            `À versements égaux, le portefeuille a fait ${personal(standing.gainPct)} contre ${personal(standing.plannedGainPct)} prévus : ` +
              (estDiscret() ? `${MASQUE} points` : `${gap >= 0 ? "+" : "−"}${one(Math.abs(gap))} points ${gap >= 0 ? "au-dessus" : "en dessous"}`) +
              " de la trajectoire centrale (rendement approché).",
          );
        }
        reading.textContent = parts.join(" ");
      }
      note.textContent = `${PROJECTION_NOTE} ${EXCLUDED_NOTE} Départ figé : ${montant(view.goal.startValue, 0)} le ${dateFr(view.goal.startDay)}.`;
      detail.append(cards, needed, chart, legend, reading, note);
    }
    actions.replaceChildren();
    const save = node("button", "bouton", draft ? "Créer l'objectif" : "Enregistrer une révision");
    save.type = "button";
    save.addEventListener("click", () => {
      const input = readInput();
      if (typeof input === "string") return fail(input);
      const current = goals.find((found) => found.goal.id === selected);
      const base = current ? current.goal.revisions[current.goal.revisions.length - 1].revision : null;
      goalSave(draft ? null : selected, draft ? null : base, input)
        .then(async (id) => {
          draft = false;
          selected = id;
          preview = null;
          await load();
        })
        .catch(fail);
    });
    actions.append(save);
    const current = goals.find((found) => found.goal.id === selected);
    if (current && !draft) {
      const archive = node("button", "bouton", current.goal.archived ? "Réactiver" : "Archiver");
      archive.type = "button";
      archive.addEventListener("click", () => {
        goalArchive(current.goal.id, !current.goal.archived).then(load).catch(fail);
      });
      const remove = node("button", "bouton", "Supprimer");
      remove.type = "button";
      remove.addEventListener("click", () => {
        if (!confirm(`Supprimer « ${current.goal.name} » et toutes ses révisions ? Cette suppression est définitive.`)) return;
        goalDelete(current.goal.id)
          .then(() => {
            selected = null;
            return load();
          })
          .catch(fail);
      });
      actions.append(archive, remove);
    }
    detail.append(actions);
    if (current && !draft) {
      revisions.replaceChildren(node("summary", "", `Révisions de l'objectif (${current.goal.revisions.length})`));
      const items = node("ul");
      for (const revision of current.goal.revisions) {
        const origin =
          revision.midOrigin === "PORTFOLIO_IRR" ? ", centrale reprise de ton rendement passé" : revision.midOrigin === "PASSIVE_REF" ? ", centrale reprise de la référence passive" : "";
        items.append(
          node(
            "li",
            "",
            `${dateFr(revision.fromDay)} · révision ${revision.revision} · versement ${montant(revision.monthly, 0)} · taux ${personal(revision.low)} / ${personal(revision.mid)} / ${personal(revision.high)}${origin}`,
          ),
        );
      }
      revisions.append(items, node("p", "aide", "Une révision s'applique à partir de son jour : la trajectoire prévue avant elle reste celle d'alors."));
      detail.append(revisions);
    }
    detail.append(freedom);
  }

  function buildFreedom(): void {
    freedom.replaceChildren(node("summary", "", "Option : calculer une cible de liberté financière"));
    const spending = node("input", "saisie-perso");
    spending.inputMode = "decimal";
    const withdrawal = node("input", "saisie-perso");
    withdrawal.inputMode = "decimal";
    const result = node("p", "");
    const use = node("button", "lien", "Prendre ce montant comme cible");
    use.type = "button";
    use.hidden = true;
    let amount = 0;
    const compute = () => {
      const yearly = readNumber(spending);
      const rate = readNumber(withdrawal);
      use.hidden = true;
      if (!(yearly > 0) || !(rate > 0)) {
        result.textContent = "Saisis tes dépenses annuelles et un taux de retrait : Vigie n'en propose aucun.";
        return;
      }
      amount = Math.round(yearly / (rate / 100));
      result.textContent = `${montant(yearly, 0)} ÷ ${rateText(rate)} = ${montant(amount, 0)}`;
      use.hidden = false;
    };
    spending.addEventListener("input", compute);
    withdrawal.addEventListener("input", compute);
    use.addEventListener("click", () => {
      fields.target.value = String(amount);
      schedule();
    });
    const row = node("div", "frais-reglages");
    row.append(box("Dépenses annuelles (€)", spending), box("Taux de retrait (%)", withdrawal));
    freedom.append(row, result, use);
    compute();
  }

  // ---- Preview while typing: nothing is written ----
  function schedule(): void {
    window.clearTimeout(timer);
    timer = window.setTimeout(() => {
      const input = readInput();
      if (typeof input === "string") return;
      const mine = ++previewTicket;
      goalPreview(draft ? null : selected, input)
        .then((found) => {
          if (mine !== previewTicket) return;
          error.hidden = true;
          preview = found;
          renderDetail();
        })
        .catch((problem: unknown) => {
          if (mine === previewTicket) fail(problem);
        });
    }, 250);
  }
  for (const input of Object.values(fields)) input.addEventListener("input", schedule);
  fields.scope.addEventListener("change", () => {
    goalRates(fields.scope.value)
      .then((found) => {
        rates = found;
        renderTakes();
      })
      .catch(() => undefined);
    schedule();
  });
  realBox.addEventListener("change", () => {
    realEuros = realBox.checked;
    renderDetail();
  });
  archivedBox.addEventListener("change", renderList);
  page.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && (preview || draft)) {
      preview = null;
      draft = false;
      fill(goals.find((found) => found.goal.id === selected) ?? null);
      renderList();
      renderDetail();
    }
  });

  function select(id: number): void {
    draft = false;
    selected = id;
    preview = null;
    const view = goals.find((found) => found.goal.id === id) ?? null;
    fill(view);
    goalRates(view?.goal.scope ?? "ALL")
      .then((found) => {
        rates = found;
        renderTakes();
      })
      .catch(() => undefined);
    renderList();
    renderDetail();
  }

  async function load(): Promise<void> {
    goals = await goalsList();
    if (selected === null || !goals.some((found) => found.goal.id === selected)) {
      selected = goals.find((found) => !found.goal.archived)?.goal.id ?? null;
    }
    if (!draft && !preview) fill(goals.find((found) => found.goal.id === selected) ?? null);
    if (!rates) rates = await goalRates(fields.scope.value).catch(() => null);
    renderList();
    renderDetail();
  }

  buildFreedom();
  onDiscret(() => {
    renderList();
    renderDetail();
  });

  return {
    refresh: () => load().catch(fail),
  };
}
