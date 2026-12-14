import {
  bilanGet, errorText, exposureGet, instrumentGet, outlookGet, settingsGet, settingsSet,
  type AccountKind, type Bilan, type ExposureView, type Instrument, type PriceOutlook,
} from "../api";
import { estDiscret, eur, nomCompte, onDiscret } from "../format";
import { simulate, type Operation, type Snapshot } from "../simulation";
import type { createClaudeDialogs } from "./claudeDialogs";
import { button, champ, choix, lireNombre, node, saisie } from "./outils";
import { bindMenus, type Actions } from "./simulationMenu";
import { renderImpact, simulationAnalysis, unitsText } from "./simulationResult";

type Dialogs = ReturnType<typeof createClaudeDialogs>;
const labels = { open: "Ouvrir", add: "Renforcer", reduce: "Réduire", close: "Clôturer" };
const inputText = (n: number) => String(+n.toFixed(10)).replace(".", ",");
function numeric(placeholder: string) {
  const input = saisie();
  input.inputMode = "decimal";
  input.placeholder = placeholder;
  return input;
}

function journalFor(isin: string) {
  const key = "simulation.journal." + isin;
  const box = node("details");
  const list = node("div", "sim-notes");
  box.append(node("summary", "", "Journal de ce titre"), list);
  let entries: string[] = [];
  function draw() {
    list.replaceChildren(...entries.map((text) => node("p", "", text)));
    if (!entries.length) list.textContent = "Aucune simulation enregistrée.";
  }
  const ready = settingsGet(key).then((raw) => {
    if (raw) entries = JSON.parse(raw);
    draw();
    return true;
  }).catch(() => {
    list.textContent = "Journal indisponible.";
    return false;
  });
  async function save(entry: string) {
    if (!await ready) throw Error("Journal indisponible.");
    const next = [new Date().toLocaleString("fr-FR") + " · " + entry, ...entries];
    await settingsSet(key, JSON.stringify(next));
    entries = next;
    draw();
  }
  return { box, save };
}

export function createSimulation(dialogs: Dialogs, actions: Actions) {
  const back = node("div", "sim-back");
  back.hidden = true;
  const panel = node("aside", "sim-panel");
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-label", "Simuler une opération");
  panel.setAttribute("aria-modal", "true");
  const header = node("header");
  const dismiss = button("✕", close, "bouton");
  dismiss.setAttribute("aria-label", "Fermer la simulation");
  header.append(node("h2", "", "◇ Simulation"), dismiss);
  const body = node("div", "sim-body");
  panel.append(header, body, node("footer", "", "Simulation uniquement · Aucun ordre transmis"));
  back.append(panel);
  document.body.append(back);
  const { menu, close: closeMenu } = bindMenus(actions, open);
  let generation = 0;
  let previous: HTMLElement | null = null;
  function close() {
    closeMenu();
    if (back.hidden) return;
    generation++;
    back.hidden = true;
    body.replaceChildren();
    previous?.focus({ preventScroll: true });
  }
  back.addEventListener("click", (e) => { if (e.target === back) close(); });
  onDiscret(close);

  async function open(isin: string, preferred?: AccountKind, requested?: Operation) {
    const id = ++generation;
    previous = document.activeElement as HTMLElement;
    back.hidden = false;
    dismiss.focus();
    body.scrollTop = 0;
    if (estDiscret()) {
      body.textContent = "Désactive le mode discret pour simuler une opération.";
      return;
    }
    body.textContent = "Lecture du portefeuille…";
    try {
      const [asset, bilan, exposure, outlook] = await Promise.all([
        instrumentGet(isin, true), bilanGet("ALL", new Date().getFullYear()),
        exposureGet("ALL").catch(() => null), outlookGet(isin).catch(() => null),
      ]);
      if (id !== generation) return;
      body.replaceChildren();
      form(body, dialogs, asset, bilan, exposure, outlook, preferred, requested);
    } catch (e) {
      if (id === generation) body.textContent = errorText(e);
    }
  }

  function key(e: KeyboardEvent) {
    if (e.key === "Escape") { e.preventDefault(); close(); return; }
    const root = menu.hidden ? panel : menu;
    const items = [...root.querySelectorAll<HTMLElement>("button:enabled,input:enabled,select,summary,textarea")]
      .filter((el) => el.getClientRects().length);
    const i = items.indexOf(document.activeElement as HTMLElement);
    const arrow = !menu.hidden && ["ArrowUp", "ArrowDown"].includes(e.key);
    if (arrow || e.key === "Tab") {
      const step = e.shiftKey || e.key === "ArrowUp" ? -1 : 1;
      e.preventDefault();
      items[(i + step + items.length) % items.length]?.focus();
    }
  }
  return { open, key, active: () => !back.hidden || !menu.hidden };
}

function form(body: HTMLElement, dialogs: Dialogs, asset: Instrument, bilan: Bilan, exposure: ExposureView | null,
  outlook: PriceOutlook | null, preferred?: AccountKind, requested?: Operation) {
  const held = bilan.positions.filter((p) => p.isin === asset.isin && p.qty > 0);
  const accounts: AccountKind[] = asset.kind === "CRYPTO" ? ["CRYPTO"] : asset.peaEligible ? ["CTO", "PEA"] : ["CTO"];
  const options = [...new Set([...held.map((p) => p.account), ...accounts])];
  const account = choix(options.map((a) => [a, nomCompte(a)] as const), preferred && options.includes(preferred) ? preferred : options[0]);
  const price = held[0]?.price ?? asset.price ?? (outlook?.currency === "EUR" ? outlook.price : undefined);
  const view = { expanded: true, comparing: false, selected: "" };
  const quote = numeric("Cours estimé en €");
  const title = node("div", "sim-title");
  const name = node("div");
  name.append(node("h3", "", asset.name), node("span", "", price ? unitsText(price) + " € · Cours figé" : asset.isin));
  title.append(name, champ("Compte", account).box);
  body.append(title);
  if (!price) body.append(champ("Cours hypothétique en euros", quote).box);
  const modes = node("div", "segments");
  const amount = numeric("Montant");
  const unit = choix([["eur", "Euros"], ["qty", "Quantité"]] as const);
  const fields = node("div", "sim-pair");
  const field = champ("Montant", amount);
  fields.append(field.box, champ("Unité", unit).box);
  const slider = node("input");
  slider.type = "range";
  slider.min = "0";
  slider.step = "any";
  slider.setAttribute("aria-label", "Montant en euros");
  const presets = node("div", "sim-options");
  const cash = numeric("Facultatif");
  const limit = numeric("Facultatif");
  const prefs = node("div", "sim-pair");
  prefs.append(champ("Liquidités totales (€)", cash).box, champ("Poids maximal (%)", limit).box);
  const output = node("section");
  const note = saisie();
  note.placeholder = "Pourquoi cette opération ?";
  const info = node("p", "sim-hint");
  const journal = journalFor(asset.isin);
  body.append(modes, fields, slider, presets, prefs, info, output, journal.box);
  const position = () => held.find((p) => p.account === account.value);
  const currentPrice = () => price || lireNombre(quote.value) || 0;
  let op: Operation;
  function select(next?: Operation) {
    const p = position();
    const available: Operation[] = p ? ["add", "reduce", "close"] : ["open"];
    op = next && available.includes(next) ? next : available[0];
    modes.replaceChildren(...available.map((mode) => {
      const b = button(labels[mode], () => select(mode), "");
      b.setAttribute("aria-pressed", String(mode === op));
      return b;
    }));
    const sale = op === "reduce" || op === "close";
    const full = op === "close";
    amount.disabled = unit.disabled = full;
    slider.hidden = presets.hidden = full;
    unit.value = sale ? "qty" : "eur";
    amount.value = sale ? inputText(p!.qty * (full ? 1 : 0.5)) : "100";
    presets.replaceChildren(...(sale ? [10, 25, 50, 75] : [100, 250, 500, 1000]).map((v) =>
      button(v + (sale ? " %" : " €"), () => {
        unit.value = sale ? "qty" : "eur";
        amount.value = inputText(sale ? p!.qty * v / 100 : v);
        update();
      }, "bouton")));
    update();
  }

  function update() {
    output.replaceChildren();
    field.box.querySelector(".lib")!.textContent = unit.value === "eur" ? "Montant" : "Quantité";
    const p = position();
    const course = currentPrice();
    const value = lireNombre(amount.value) ?? 0;
    const euros = unit.value === "eur" ? value : value * course;
    slider.max = String(op === "reduce" ? (p?.qty ?? 0) * course : Math.max(1000, euros, lireNombre(cash.value) ?? 0));
    slider.value = String(euros);
    info.textContent = "Tous comptes · " + (cash.value.trim() ? "Liquidités incluses." : "Poids hors liquidités.") +
      " Hors frais et impôts." + (bilan.totalIsClose ? " Certaines valorisations utilisent la clôture ou sont absentes." : "");
    try {
      const liquid = lireNombre(cash.value);
      const cap = lireNombre(limit.value);
      if (liquid === undefined || cap === undefined) throw Error("Vérifie les liquidités et la limite.");
      const direct = held.reduce((sum, line) => sum + line.qty * course, 0);
      const invested = bilan.total - held.reduce((sum, line) => sum + line.value, 0) + direct;
      const snapshot: Snapshot = { price: course, qty: p?.qty ?? 0, pru: p?.pru ?? 0, invested, direct,
        cash: liquid ?? undefined, limit: cap ?? undefined };
      const result = simulate(snapshot, op, value, unit.value === "eur" ? "eur" : "qty");
      const action = `${labels[op]} · ${account.value} · ${eur(result.amount)} · ${unitsText(result.units)} unités à ${unitsText(course)} €${price ? "" : " (hypothèse)"}`;
      const { summary, analysis } = renderImpact(output, snapshot, result, asset, exposure, bilan, p?.account, outlook, view, (n) => {
        if (op === "close") select("reduce");
        unit.value = "eur";
        amount.value = inputText(n);
        update();
      });
      const context = [asset.name, asset.isin, action, info.textContent, summary].join("\n");
      analysis.append(simulationAnalysis(dialogs, asset.isin, context));
      const save = button("Enregistrer dans mon journal", async () => {
        save.disabled = true;
        try {
          await journal.save([action, info.textContent, summary, note.value.trim()].join("\n"));
          save.textContent = "✓ Simulation enregistrée";
        } catch (e) {
          save.disabled = false;
          save.textContent = errorText(e);
        }
      });
      output.append(champ("Note personnelle", note).box, save);
    } catch (e) {
      output.append(node("p", "sim-alert", errorText(e)));
    }
  }
  account.onchange = () => select();
  for (const field of [amount, cash, limit, quote]) field.oninput = update;
  slider.oninput = () => {
    const n = Number(slider.value);
    amount.value = inputText(unit.value === "eur" ? +n.toFixed(2) : n / (currentPrice() || 1));
    update();
  };
  unit.onchange = () => {
    const n = lireNombre(amount.value);
    if (n && currentPrice()) amount.value = inputText(unit.value === "qty" ? n / currentPrice() : n * currentPrice());
    update();
  };
  select(requested);
  if (!price) quote.focus();
  else if (!amount.disabled) amount.select();
}
