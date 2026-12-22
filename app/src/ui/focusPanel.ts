import {
  alertAdd,
  alertsList,
  instrumentGet,
  positionDetail,
  type Alert,
  type AlertKind,
  type AlertParams,
  type PositionDetail,
} from "../api";
import { alertRow } from "./alertesPanel";
import { dateFr, eur, montant, montantSigne, NO_PRICE, nomCompte, parisDay, pctPerso, qte, sensPerso } from "../format";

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

interface Choice {
  label: string;
  /** What follows the field, and its first value; absent when there is nothing to type. */
  field?: { unit: string; value?: string };
  /** « Me prévenir à chaque fois » ticked at first. */
  rearm: boolean;
  /** The alerts created: one, except for the highs and lows. */
  make: (value: number) => [AlertKind, AlertParams][];
  held?: boolean;
  company?: boolean;
}

const price = { unit: "€" };
const percent = { unit: "%" };

const CHOICES: Record<string, Choice> = {
  PRICE_ABOVE: { label: "le cours dépasse", field: price, rearm: false, make: (v) => [["PRICE_ABOVE", { price: v }]] },
  PRICE_BELOW: { label: "le cours passe sous", field: price, rearm: false, make: (v) => [["PRICE_BELOW", { price: v }]] },
  DAY_MOVE: { label: "le cours bouge de plus de … % dans la journée", field: percent, rearm: true, make: (v) => [["DAY_MOVE", { pct: v }]] },
  GAIN: { label: "mon gain dépasse … %", field: percent, rearm: true, held: true, make: (v) => [["VS_PRU", { pct: v }]] },
  LOSS: { label: "ma perte dépasse … %", field: percent, rearm: true, held: true, make: (v) => [["VS_PRU", { pct: -v }]] },
  DRAWDOWN: { label: "le cours recule de … % depuis son plus haut d'un an", field: percent, rearm: true, make: (v) => [["DRAWDOWN", { pct: v }]] },
  RSI: { label: "le RSI passe sous 30 ou au-dessus de 70", rearm: true, make: () => [["RSI", { below: 30, above: 70 }]] },
  MA_CROSS: { label: "la moyenne 50 jours croise la 200 jours", rearm: true, make: () => [["MA_CROSS", { fast: 50, slow: 200 }]] },
  HIGH_LOW: { label: "nouveau plus haut ou plus bas sur un an", rearm: true, make: () => [["HIGH_52W", {}], ["LOW_52W", {}]] },
  VOLUME: { label: "le volume dépasse … fois la moyenne", field: { unit: "fois", value: "2" }, rearm: true, make: (v) => [["VOLUME", { factor: v }]] },
  EARNINGS_SOON: { label: "des résultats approchent", field: { unit: "jours avant", value: "3" }, rearm: true, company: true, make: (v) => [["EARNINGS_SOON", { days: Math.round(v) }]] },
};

/** « 64,5 » or « 1 250 » as typed by the user. */
function typedNumber(text: string): number | null {
  const value = Number(text.replace(/\s/g, "").replace(",", "."));
  return Number.isFinite(value) && value > 0 ? value : null;
}

/** Right column of the full screen: position, operations and alerts of the instrument. */
export function createFocusPanel() {
  const find = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
  const positionBlock = find("#position");
  const journal = find("#journal");
  const alertsBlock = find("#alertes");

  const list = node("div");
  const form = node("form", "saisie-alerte nouvelle");
  const select = node("select");
  const input = node("input", "num");
  input.inputMode = "decimal";
  input.autocomplete = "off";
  input.setAttribute("aria-label", "Valeur de l'alerte");
  const unit = node("span", "discret");
  const valueLine = node("div", "valeur");
  valueLine.append(input, unit);
  const every = node("input");
  every.type = "checkbox";
  const everyLine = node("label", "chaque");
  everyLine.append(every, "Me prévenir à chaque fois");
  const add = node("button", "bascule", "Ajouter");
  add.type = "submit";
  const prompt = node("label", "", "Me prévenir quand…");
  prompt.appendChild(select);
  form.append(prompt, valueLine, everyLine, add);
  alertsBlock.replaceChildren(list, form);

  let isin: string | null = null;
  // Only the answer to the latest request is shown.
  let request = 0;
  let company = false;
  let held = false;

  /** The field and the box of the choice made. */
  function showChoice(): void {
    const choice = CHOICES[select.value];
    valueLine.hidden = !choice.field;
    unit.textContent = choice.field?.unit ?? "";
    input.value = choice.field?.value ?? "";
    every.checked = choice.rearm;
  }

  /** The sentences that make sense for this instrument; the choice made stays. */
  function showChoices(): void {
    const keys = Object.keys(CHOICES).filter(
      (key) => (held || !CHOICES[key].held) && (company || !CHOICES[key].company),
    );
    const shown = [...select.options].map((option) => option.value);
    if (keys.join() === shown.join()) return;
    const current = select.value;
    select.replaceChildren(
      ...keys.map((key) => {
        const option = node("option", "", CHOICES[key].label);
        option.value = key;
        return option;
      }),
    );
    if (keys.includes(current)) {
      select.value = current;
    } else {
      showChoice();
    }
  }
  showChoices();
  select.addEventListener("change", showChoice);

  function showPosition(detail: PositionDetail | null): void {
    if (!detail?.account) {
      positionBlock.replaceChildren(
        node("h2", "", "Ma position"),
        node("p", "contenu discret", "Tu ne détiens pas ce titre."),
      );
    } else {
      const content = node("div", "contenu");
      const gain = detail.unpriced
        ? node("div", "depuis-achat discret", NO_PRICE)
        : node(
            "div",
            `num depuis-achat ${sensPerso(detail.gain)}`,
            `${montantSigne(detail.gain)} (${pctPerso(detail.gainPct)}) depuis l'achat`,
          );
      const figures = node("div", "chiffres num");
      const figure = (label: string, value: string, tone = "") => {
        figures.append(node("span", "discret", label), node("span", tone, value));
      };
      figure("Quantité", qte(detail.qty));
      figure("Prix de revient", eur(detail.pru));
      if (!detail.unpriced) {
        figure("Gain aujourd'hui", montantSigne(detail.gainToday), sensPerso(detail.gainToday));
      }
      figure("Dividendes reçus", montant(detail.dividends));
      content.append(node("div", "gros num", detail.unpriced ? "—" : montant(detail.value)), gain, figures);
      positionBlock.replaceChildren(
        node("h2", "", `Ma position dans mon ${nomCompte(detail.account)}`),
        content,
      );
    }

    const trades = detail?.trades ?? [];
    if (!trades.length) {
      journal.replaceChildren(node("li", "discret aucune", "Aucune opération."));
      return;
    }
    journal.replaceChildren(
      ...trades.map((trade) => {
        const bought = trade.side === "BUY";
        const text = node("span", "", `${bought ? "Achat" : "Vente"} de ${qte(trade.qty)}`);
        text.appendChild(node("div", "tres-discret date", dateFr(parisDay(trade.ts))));
        const line = node("li");
        line.append(
          node("i", `tri ${bought ? "achat" : "vente"}`),
          text,
          node("span", "num", montant(trade.amount)),
        );
        return line;
      }),
    );
  }

  function showAlerts(alerts: Alert[]): void {
    list.replaceChildren(...alerts.map((alert) => alertRow(alert, refresh)));
  }

  async function refresh(): Promise<void> {
    const current = isin;
    if (!current) return;
    const ticket = ++request;
    const [detail, alerts] = await Promise.all([positionDetail(current), alertsList(current)]);
    if (ticket !== request) return;
    showPosition(detail);
    showAlerts(alerts);
    held = !!detail?.account;
    showChoices();
  }

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const choice = CHOICES[select.value];
    const value = choice.field ? typedNumber(input.value) : 0;
    if (!isin || value === null) {
      input.focus();
      return;
    }
    const target = isin;
    const rearm = every.checked;
    try {
      for (const [kind, params] of choice.make(value)) {
        await alertAdd(target, kind, params, rearm);
      }
    } catch (error) {
      // A value the core does not take stays in the field.
      console.error(error);
      input.focus();
      return;
    }
    showChoice();
    await refresh();
  });

  return {
    refresh,
    async open(next: string): Promise<void> {
      const changed = next !== isin;
      isin = next;
      if (changed) {
        company = false;
        showChoices();
        showChoice();
        // Only a company publishes results.
        instrumentGet(next)
          .then((instrument) => {
            if (isin !== next) return;
            company = instrument.kind === "STOCK";
            showChoices();
          })
          .catch((error) => console.error(error));
      }
      await refresh();
    },
  };
}
