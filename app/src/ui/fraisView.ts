// What the yearly fees of the funds would cost over time (PLAN-6 § 5.1), under the table of the
// costs of the Bilan. A projection on the user's hypotheses; the funds of the same index are
// facts side by side, never a choice made for the user.
import {
  errorText,
  feesProjection,
  fundEquivalentDelete,
  fundEquivalents,
  fundEquivalentSave,
  pastRates,
  type EquivalentsView,
  type FeeRow,
  type FeesView,
  type PastRates,
  type Scope,
  brokerNow,
} from "../api";
import { dateFr, estDiscret, montant, nombre, nomCompte, onDiscret, sensPerso } from "../format";

export const PROJECTION_NOTE = "Projection sur tes hypothèses, pas une prévision.";
export const EXCLUDED_NOTE = "Hors impôts et frais d'ordres, sauf mention.";
const HORIZONS = [10, 20, 30] as const;
const KEY = "vigie.frais";

function node<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text = ""): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

const pctText = (value: number, decimals = 2) =>
  `${value.toLocaleString("fr-FR", { minimumFractionDigits: decimals, maximumFractionDigits: decimals })} %`;
const cost = (value: number) => (estDiscret() ? montant(value, 0) : `− ${montant(value, 0)}`);
const readNumber = (input: HTMLInputElement) => {
  const value = Number(input.value.replace(",", ".").replace(/\s/g, ""));
  return Number.isFinite(value) ? value : NaN;
};

interface Settings {
  years: number;
  rate: number;
  monthly: number;
  orders: boolean;
}

/** The hypotheses last typed, shared with the tile of the dashboard. */
export function readSettings(): Settings {
  try {
    const saved = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Partial<Settings>;
    return {
      years: HORIZONS.includes(saved.years as 10) ? saved.years! : 30,
      // No rate is chosen for the user: 0 % until one is typed.
      rate: typeof saved.rate === "number" ? saved.rate : 0,
      monthly: typeof saved.monthly === "number" ? saved.monthly : 0,
      orders: saved.orders === true,
    };
  } catch {
    return { years: 30, rate: 0, monthly: 0, orders: false };
  }
}

/** The section, built once in `host`; `refresh` asks the core again for a scope. */
export function createFeesSection(host: HTMLElement) {
  const settings = readSettings();
  let scope: Scope = "ALL";
  let view: FeesView | null = null;
  let rates: PastRates | null = null;
  let opened: string | null = null;
  let ticket = 0;

  const title = node("h3", "", "Ce que tes frais coûteront");
  const controls = node("div", "frais-reglages");
  const horizon = node("div", "segments");
  horizon.setAttribute("role", "group");
  horizon.setAttribute("aria-label", "Horizon");
  for (const years of HORIZONS) {
    const button = node("button", "", `${years} ans`);
    button.type = "button";
    button.dataset.y = String(years);
    horizon.append(button);
  }
  const field = (label: string, input: HTMLInputElement) => {
    const box = node("label", "champ-frais");
    box.append(node("span", "", label), input);
    return box;
  };
  const rate = node("input", "saisie-perso");
  rate.inputMode = "decimal";
  rate.value = String(settings.rate).replace(".", ",");
  const monthly = node("input", "saisie-perso");
  monthly.inputMode = "decimal";
  monthly.value = String(settings.monthly).replace(".", ",");
  const takes = node("div", "frais-reprises");
  const orders = node("input");
  orders.type = "checkbox";
  orders.checked = settings.orders;
  const ordersLabel = node("label", "case-frais");
  const ordersText = node("span", "", "Ajouter les frais d'ordres au rythme des 12 derniers mois, sur une ligne séparée");
  ordersLabel.append(orders, ordersText);
  const horizonBox = node("div", "champ-frais");
  horizonBox.append(node("span", "", "Horizon"), horizon);
  controls.append(
    horizonBox,
    field("Rendement brut supposé (% par an)", rate),
    field("Versement mensuel sur les ETF (€)", monthly),
    takes,
  );
  const error = node("p", "erreur-frais");
  error.hidden = true;
  const figures = node("div", "frais-chiffres");
  const tableHelp = node("p", "aide", "Clique sur un ETF pour voir les fonds connus qui suivent le même indice.");
  const table = node("table", "donnees frais-table");
  const note = node("p", "aide");
  host.append(title, controls, ordersLabel, error, figures, tableHelp, table, note);

  function save(): void {
    localStorage.setItem(KEY, JSON.stringify(settings));
  }

  function renderControls(): void {
    for (const button of horizon.querySelectorAll("button")) {
      button.setAttribute("aria-pressed", String(Number(button.dataset.y) === settings.years));
    }
    takes.replaceChildren();
    const take = (label: string, value: number) => {
      const button = node("button", "lien", label);
      button.type = "button";
      button.addEventListener("click", () => {
        settings.rate = Math.round(value * 10) / 10;
        rate.value = String(settings.rate).replace(".", ",");
        save();
        load().catch(show);
      });
      takes.append(button);
    };
    if (rates?.portfolio && !estDiscret()) {
      const { rate: value, from } = rates.portfolio;
      take(`Reprendre mon rendement passé (${pctText(value, 1)} par an depuis ${dateFr(from)})`, value);
    }
    const passive = rates?.passive.find((found) => found.label.endsWith("10 ans")) ?? rates?.passive[0];
    if (passive) take(`Reprendre la moyenne ${passive.label} (${pctText(passive.rate, 1)} par an)`, passive.rate);
  }

  function show(problem: unknown): void {
    error.hidden = false;
    error.textContent = errorText(problem);
  }

  function figure(label: string, value: string, sub: string, className = ""): HTMLElement {
    const box = node("div", `frais-chiffre ${className}`);
    box.append(node("div", "lib", label), node("div", "val num", value), node("div", "sous", sub));
    return box;
  }

  function render(): void {
    renderControls();
    if (!view) return;
    const found = view;
    const known = found.coverage.known;
    if (!found.coverage.funds) {
      figures.replaceChildren(node("p", "discret", "Aucun ETF dans ce périmètre : rien à projeter."));
      table.replaceChildren();
      tableHelp.hidden = true;
      note.textContent = "";
      return;
    }
    tableHelp.hidden = false;
    const ordersCost = found.ordersCost ?? 0;
    figures.replaceChildren(
      figure("Sans frais", montant(found.without, 0), `dans ${found.years} ans, à ${pctText(found.ratePct, 1)} par an`),
      figure("Avec les frais actuels", montant(found.with, 0), "même rendement, frais déduits chaque année"),
      figure(
        "Coût des frais",
        cost(found.cost + ordersCost),
        found.without > 0
          ? `${pctText((found.cost / found.without) * 100, 1)} de la valeur sans frais` +
              (found.ordersCost !== undefined ? ` · dont frais d'ordres ${montant(ordersCost, 0)}` : "")
          : "",
        "central",
      ),
    );
    const head = node("tr");
    for (const [text, className] of [
      ["ETF", ""],
      ["Compte", "g"],
      ["Frais courants", ""],
      ["Valeur", ""],
      [`Coût sur ${found.years} ans`, ""],
    ]) {
      head.append(node("th", className, text));
    }
    const thead = node("thead");
    thead.append(head);
    const body = node("tbody");
    for (const row of found.rows) body.append(...line(row));
    const foot = node("tfoot");
    const total = node("tr");
    total.append(
      node("td", "", "Total des frais connus"),
      node("td"),
      node("td"),
      node("td", "num", montant(found.coverage.knownValue, 0)),
      node("td", `num ${sensPerso(-1)}`, cost(found.cost)),
    );
    foot.append(total);
    table.replaceChildren(thead, body, foot);
    const share = found.coverage.fundsValue > 0 ? (found.coverage.knownValue / found.coverage.fundsValue) * 100 : 0;
    note.textContent =
      (known === found.coverage.funds
        ? "Frais connus pour tous les ETF. "
        : `Frais connus pour ${known} ETF sur ${found.coverage.funds}, soit ${nombre(share, 0)} % de leur valeur. `) +
      `${PROJECTION_NOTE} ${EXCLUDED_NOTE}`;
  }

  function line(row: FeeRow): HTMLElement[] {
    const key = `${row.isin}|${row.account}`;
    const tr = node("tr", row.cost === undefined ? "inconnu" : "clic");
    const name = node("td");
    const chevron = node("span", "chevron", row.cost === undefined ? "" : "›");
    name.append(chevron, row.name);
    tr.append(
      name,
      node("td", "g", nomCompte(row.account)),
      node("td", "num", row.ter === undefined ? "inconnus" : pctText(row.ter)),
      node("td", "num", montant(row.value, 0)),
      node("td", "num", row.cost === undefined ? "hors total" : cost(row.cost)),
    );
    if (row.cost === undefined) return [tr];
    tr.tabIndex = 0;
    tr.setAttribute("aria-expanded", String(opened === key));
    const toggle = () => {
      opened = opened === key ? null : key;
      render();
    };
    tr.addEventListener("click", toggle);
    tr.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        toggle();
      }
      if (event.key === "Escape" && opened === key) toggle();
    });
    if (opened !== key) return [tr];
    const drawer = node("tr", "tiroir-frais");
    const cell = node("td");
    cell.colSpan = 5;
    const inside = node("div", "dedans", "Lecture…");
    cell.append(inside);
    drawer.append(cell);
    fundEquivalents({
      isin: row.isin,
      account: row.account,
      value: row.value,
      latent: row.latent,
      ter: row.ter,
      years: settings.years,
      ratePct: settings.rate,
    })
      .then((found) => fillDrawer(inside, row, found))
      .catch((problem: unknown) => {
        inside.textContent = errorText(problem);
      });
    return [tr, drawer];
  }

  function fillDrawer(inside: HTMLElement, row: FeeRow, found: EquivalentsView): void {
    inside.replaceChildren();
    const years = settings.years;
    inside.append(
      node(
        "p",
        "aide",
        found.index
          ? `Fonds connus qui suivent le ${found.index}, triés par nom. Coût calculé sur ta valeur actuelle, ${years} ans, ${pctText(settings.rate, 1)} par an.`
          : "Vigie ne reconnaît pas l'indice de ce fonds : seuls les fonds que tu as ajoutés apparaissent.",
      ),
    );
    if (found.rows.length) {
      const table = node("table", "donnees");
      const head = node("tr");
      for (const text of ["Fonds", "Frais courants", `Coût sur ${years} ans`, "Réplication", "Revenus", "Devise", "PEA", "Donnée du", ""]) {
        head.append(node("th", text === "Fonds" ? "" : "g", text));
      }
      const thead = node("thead");
      thead.append(head);
      const body = node("tbody");
      for (const fund of found.rows) {
        const tr = node("tr");
        const name = node("td");
        name.append(fund.name);
        if (fund.held) name.append(" ", node("span", "etiquette-fonds detenu", "détenu"));
        if (fund.note) name.append(node("div", "tres-discret", fund.note));
        const day = node("td", "g", fund.checked ? dateFr(fund.checked) : "—");
        if (fund.stale) day.append(" ", node("span", "etiquette-fonds verifier", "à vérifier"));
        const source = node("td", "g");
        if (fund.url) {
          const link = node("a", "lien", "fiche");
          link.href = fund.url;
          link.target = "_blank";
          link.rel = "noreferrer";
          source.append(link);
        }
        if (fund.personalId !== undefined) {
          const remove = node("button", "lien", "retirer");
          remove.type = "button";
          remove.addEventListener("click", () => {
            fundEquivalentDelete(fund.personalId!)
              .then(() => load())
              .catch(show);
          });
          source.append(remove);
        }
        tr.append(
          name,
          node("td", "g num", pctText(fund.ter)),
          node("td", "g num", cost(fund.cost)),
          node("td", "g", fund.replication ?? "—"),
          node("td", "g", fund.distribution ?? "—"),
          node("td", "g", fund.currency ?? "—"),
          node("td", "g", fund.pea === undefined ? "—" : fund.pea ? "oui" : "non"),
          day,
          source,
        );
        body.append(tr);
      }
      table.append(thead, body);
      inside.append(table);
    }
    const change = found.change;
    const parts = [
      "Même indice ne veut pas dire même résultat : réplication, écart de suivi, fiscalité et éligibilité au compte comptent aussi.",
      "Changer de fonds a un coût :",
    ];
    const costs: string[] = [];
    if (change.orderFee !== undefined) costs.push(`frais d'ordres, ${montant(change.orderFee)} au dernier ordre, à l'achat comme à la vente`);
    if (change.account === "PEA") costs.push("sur un PEA, pas d'impôt tant que rien n'est retiré");
    else if (change.tax !== undefined)
      costs.push(
        change.tax > 0
          ? `impôt d'une vente aujourd'hui, environ ${montant(change.tax, 0)} au taux de ${nombre(change.taxRate, 0)} % sur le gain latent`
          : "pas d'impôt sur une vente aujourd'hui, la ligne n'étant pas en gain",
      );
    const warning = node("div", "avert-frais", `${parts.join(" ")} ${costs.join(" ; ")}.`);
    inside.append(warning, addForm(row));
  }

  function addForm(row: FeeRow): HTMLElement {
    const details = node("details", "ajout-fonds");
    details.append(node("summary", "lien", "Ajouter un fonds moi-même"));
    const form = node("form", "frais-reglages");
    const isin = node("input");
    isin.placeholder = "ISIN";
    isin.maxLength = 12;
    const name = node("input");
    name.placeholder = "Nom du fonds";
    const ter = node("input");
    ter.placeholder = "0,12";
    ter.inputMode = "decimal";
    const asOf = node("input");
    asOf.type = "date";
    const add = node("button", "bouton", "Ajouter");
    add.type = "submit";
    const box = (label: string, input: HTMLInputElement) => {
      const found = node("label", "champ-frais");
      found.append(node("span", "", label), input);
      return found;
    };
    form.append(box("ISIN", isin), box("Nom", name), box("Frais courants (%)", ter), box("Donnée du", asOf), add);
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      fundEquivalentSave({
        isin: row.isin,
        otherIsin: isin.value.trim().toUpperCase(),
        name: name.value.trim(),
        ter: readNumber(ter),
        asOf: asOf.value || null,
        note: null,
      })
        .then(() => load())
        .catch(show);
    });
    details.append(form);
    return details;
  }

  async function load(): Promise<void> {
    const mine = ++ticket;
    const asked = { scope, years: settings.years, rate: settings.rate, monthly: settings.monthly, orders: settings.orders };
    const found = await feesProjection(asked.scope, asked.years, asked.rate, asked.monthly, asked.orders);
    if (mine !== ticket) return;
    error.hidden = true;
    view = found;
    render();
  }

  horizon.addEventListener("click", (event) => {
    const button = (event.target as Element).closest("button");
    if (!button) return;
    settings.years = Number(button.dataset.y);
    save();
    load().catch(show);
  });
  const typed = (input: HTMLInputElement, keep: (value: number) => void) => {
    input.addEventListener("change", () => {
      const value = readNumber(input);
      if (Number.isNaN(value)) {
        show("Nombre illisible.");
        return;
      }
      keep(value);
      save();
      load().catch(show);
    });
  };
  typed(rate, (value) => (settings.rate = value));
  typed(monthly, (value) => (settings.monthly = value));
  orders.addEventListener("change", () => {
    settings.orders = orders.checked;
    save();
    load().catch(show);
  });
  onDiscret(render);

  let broker = brokerNow();
  return {
    /** Asks again for `next`; the rates taken from the past are asked once per scope and broker. */
    async refresh(next: Scope): Promise<void> {
      const changed = next !== scope || broker !== brokerNow() || !rates;
      scope = next;
      broker = brokerNow();
      if (changed) {
        pastRates(next)
          .then((found) => {
            if (scope !== next) return;
            rates = found;
            renderControls();
          })
          .catch(() => undefined);
      }
      await load().catch(show);
    },
  };
}
