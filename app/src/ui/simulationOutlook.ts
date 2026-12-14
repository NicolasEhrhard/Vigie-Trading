import type { PriceOutlook } from "../api";
import { eur, eurSigne, nombre, pct, sens } from "../format";
import { compareAmounts, project } from "../simulationOutlook";
import { button, champ, choix, node } from "./outils";

export interface OutlookState {
  expanded: boolean;
  comparing: boolean;
  selected: string;
}

const money = (n: number) => eur(n, Number.isInteger(n) ? 0 : 2);
const movement = (n: number) => n > 0 ? "monte de " + nombre(n) + " %" :
  n < 0 ? "baisse de " + nombre(-n) + " %" : "reste stable";

export function showOutlook(output: HTMLElement, state: OutlookState, outlook: PriceOutlook | null,
  price: number, amount: number, buy: boolean, useAmount: (n: number) => void) {
  const sources = project(amount, price, outlook);
  const budget = money(amount);
  const summary: string[] = [];
  const forecast = node("details", "sim-forecast");
  forecast.open = state.expanded;
  forecast.ontoggle = () => { if (forecast.isConnected) state.expanded = forecast.open; };
  forecast.append(node("summary", "", buy ? `Que pourraient valoir tes ${budget} dans 12 mois ?` :
    `Et si tu gardais ces ${budget} de titres pendant 12 mois ?`));
  const scope = buy ? "Calcul sur le nouvel achat uniquement." :
    `En vendant maintenant, tu récupères ${budget}. Voici ce que cette part pourrait valoir si tu la gardais.`;
  forecast.append(node("p", "sim-hint", scope));
  summary.push("Scénarios à 12 mois. " + scope);
  if (!sources.length) {
    const missing = "Pas assez de données pour estimer le cours à 12 mois. Il faut au moins trois ans de cours ou des objectifs d’analystes exploitables.";
    forecast.append(node("p", "", missing));
    summary.push(missing);
  }
  for (const { title, cases, note } of sources) {
    const table = node("div", "sim-projection num");
    const head = node("div");
    head.append(node("strong", "", title), node("span", "", "Cours du titre"), node("span", "", "Tes " + budget));
    table.append(head);
    summary.push(title);
    for (const item of cases) {
      const row = node("div");
      const quote = node("span", "", eur(item.price));
      const total = node("span", "", eur(item.value));
      quote.append(node("small", sens(item.change), pct(item.change)));
      total.append(node("small", sens(item.gain), eurSigne(item.gain)));
      row.append(node("span", "", item.label), quote, total);
      table.append(row);
      summary.push(`${item.label} : ${pct(item.change)}, valeur ${eur(item.value)}, variation ${eurSigne(item.gain)}`);
    }
    forecast.append(table, node("p", "sim-hint", note));
  }
  if (sources.length) forecast.append(node("p", "sim-hint", "Scénarios indicatifs, hors dividendes, frais et impôts. Les pertes peuvent être plus importantes."));
  output.append(forecast);

  const compare = node("details", "sim-compare");
  compare.open = state.comparing;
  compare.ontoggle = () => { if (compare.isConnected) state.comparing = compare.open; };
  const half = money(amount / 2);
  compare.append(node("summary", "", buy ? `Investir ${budget}, ${half} ou rien ?` : `Vendre ${budget}, ${half} ou rien ?`));
  const choices = sources.flatMap(({ title, cases }) => cases.map((c) =>
    ({ label: `${title} · ${c.label.toLowerCase()} (${pct(c.change)})`, change: c.change })));
  if (!choices.length) {
    choices.push({ label: "Exemple de baisse (−10 %)", change: -10 }, { label: "Exemple de hausse (+10 %)", change: 10 });
  }
  const select = choix(choices.map((c, i) => [String(i), c.label] as const), state.selected);
  if (select.selectedIndex < 0) select.selectedIndex = sources.length ? 1 : 0;
  const rows = node("div", "sim-options-result");
  function draw() {
    const { change } = choices[select.selectedIndex];
    const intro = `Si le titre ${movement(change)} en 12 mois, voici ce que deviendraient tes ${budget}.`;
    rows.replaceChildren(node("p", "", intro));
    for (const item of compareAmounts(amount, buy, change)) {
      const row = node("div");
      const action = !item.traded ? (buy ? "Ne rien investir" : "Ne rien vendre") :
        (buy ? "Investir " : "Vendre ") + money(item.traded);
      const left = node("span", "", action);
      const parts = [];
      if (item.cash < amount) parts.push(money(item.shares) + " en titres");
      if (item.cash > 0) parts.push(money(item.cash) + " disponibles");
      left.append(node("small", "", parts.join(" + ")));
      const right = node("strong", "num", eur(item.value));
      right.append(node("small", item.gain ? sens(item.gain) : "", item.gain ? eurSigne(item.gain) : "Inchangé"));
      row.append(left, right);
      rows.append(row);
    }
  }
  select.onchange = () => { state.selected = select.value; draw(); };
  draw();
  compare.append(champ(sources.length ? "Choisis un scénario à 12 mois" : "Exemple fictif, sans prévision", select).box, rows,
    node("p", "sim-hint", "L’argent disponible est supposé non rémunéré. Les autres positions restent inchangées."),
    button("Simuler " + half, () => useAmount(amount / 2), "bouton principal"));
  output.append(compare);
  return summary;
}
