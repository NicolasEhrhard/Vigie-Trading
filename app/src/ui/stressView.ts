// « Et si ? » under the risk of the Bilan (PLAN-5 § 5.5 and § 5.6). Every figure comes from the
// core; nothing here changes a position or an alert.
import {
  errorText,
  exposureGet,
  fundDelete,
  fundImport,
  fundList,
  stressHistory,
  stressPreview,
  stressReplay,
  type ExposureView,
  type FundMeta,
  type FundSnapshot,
  type Replay,
  type Scope,
  type StressClass,
  type StressRequest,
  type StressResult,
  type StressTarget,
} from "../api";
import { dateFr, estDiscret, MASQUE, montant, montantSigne, nombre, onDiscret, pctPerso, sensPerso } from "../format";
import { button, champ, choix, confirmer, dialogue, lireNombre, node, saisie } from "./outils";

const CLASSES: [StressClass, string][] = [
  ["STOCK", "Actions"],
  ["FUND", "Fonds"],
  ["CRYPTO", "Crypto-monnaies"],
  ["OTHER", "Autres"],
];
type Kind = StressTarget["type"];
const KINDS: [Kind, string][] = [
  ["ALL", "Tous les actifs investis"],
  ["CLASS", "Classe d'actifs"],
  ["SECTOR", "Secteur"],
  ["ISSUER", "Société (à travers les fonds)"],
  ["LINE", "Ligne"],
  ["CASH", "Liquidités"],
];
const STATES: Record<string, string> = {
  VERIFIED: "composition importée, datée",
  APPROXIMATE: "composition de l'indice : approximation",
  INDICATIVE: "composition sans date : aperçu indicatif",
  ESTIMATED: "secteurs estimés (Yahoo), sociétés inconnues",
  COLLATERAL: "panier de garantie : non ventilé",
  UNKNOWN: "contenu inconnu",
};
/** Conventions that can be changed, not computed extremes. */
const WINDOWS = [
  ["2008", "Année 2008", "2008-01-01", "2008-12-31"],
  ["2020", "19 février – 23 mars 2020", "2020-02-19", "2020-03-23"],
  ["2022", "Année 2022", "2022-01-01", "2022-12-31"],
  ["free", "Autres dates", "", ""],
] as const;

interface RuleInput {
  kind: Kind;
  key: string;
  change: string;
}
interface FxInput {
  change: string;
  isins: Set<string>;
}

const report = (error: unknown) => console.error(error);
const share = (value: number, capital: number) => (capital > 0 ? pctPerso((value / capital) * 100).replace("+", "") : "—");

export function createStress(host: HTMLElement) {
  let open = false;
  let scope: Scope = "ALL";
  let exposure: ExposureView | null = null;
  let snapshots: FundSnapshot[] = [];
  let tab: "choc" | "periode" | "fonds" = "choc";
  let rules: RuleInput[] = [{ kind: "ALL", key: "", change: "" }];
  let fx: FxInput[] = [];
  let withCash = false;
  let cash = "";
  let result: StressResult | null = null;
  let order: { key: "name" | "value" | "delta"; down: boolean } = { key: "delta", down: false };
  let replay: Replay | null = null;
  let period = { preset: "2008", from: "2008-01-01", to: "2008-12-31" };
  let ticket = 0;
  let asked = 0;

  const output = node("div");

  function keys(kind: Kind): [string, string][] {
    if (!exposure) return [];
    if (kind === "CLASS") return CLASSES;
    if (kind === "SECTOR") {
      const names = new Set([...exposure.sectorsChoices, "Technologie", "Énergie"]);
      return [...names].map((name) => [name, name]);
    }
    if (kind === "ISSUER") return exposure.inside.issuers.map((issuer) => [issuer.key, issuer.name]);
    if (kind === "LINE") return exposure.lines.map((line) => [line.isin, line.name]);
    return [];
  }

  /** The request as typed, or what is missing. */
  function request(): StressRequest | string {
    const built: StressRequest = { rules: [], fx: [], cash: null };
    if (withCash) {
      const amount = lireNombre(cash);
      if (amount === null || amount === undefined || amount < 0) return "Indique le montant des liquidités, ou décoche-les.";
      built.cash = amount;
    }
    for (const rule of rules) {
      const change = lireNombre(rule.change);
      if (change === null) continue;
      if (change === undefined) return "Un des chocs n'est pas un nombre.";
      const target = (rule.kind === "ALL" || rule.kind === "CASH" ? { type: rule.kind } : { type: rule.kind, key: rule.key }) as StressTarget;
      if (rule.kind !== "ALL" && rule.kind !== "CASH" && !rule.key) return "Choisis ce que vise chaque choc.";
      built.rules.push({ target, changePct: change });
    }
    for (const one of fx) {
      const change = lireNombre(one.change);
      if (change === null) continue;
      if (change === undefined) return "Une hypothèse de change n'est pas un nombre.";
      if (one.isins.size) built.fx.push({ changePct: change, isins: [...one.isins] });
    }
    if (!built.rules.length && !built.fx.length) return "Saisis une variation pour voir son effet.";
    return built;
  }

  async function compute(): Promise<void> {
    const mine = ++asked;
    const built = request();
    if (typeof built === "string") {
      result = null;
      output.replaceChildren(node("p", "vide", built));
      return;
    }
    try {
      const found = await stressPreview(scope, built);
      if (mine !== asked) return;
      result = found;
      drawResult(built);
    } catch (error) {
      if (mine === asked) output.replaceChildren(node("p", "baisse", errorText(error)));
    }
  }

  function figure(label: string, value: string, tone = ""): HTMLElement {
    const cell = node("div");
    cell.append(node("div", "discret", label), node("div", `grand num ${tone}`, value));
    return cell;
  }

  function table(titles: string[], rows: (string | Node)[][]): HTMLElement {
    const created = node("table", "donnees");
    const head = node("tr");
    head.append(...titles.map((title) => node("th", "", title)));
    const thead = node("thead");
    thead.append(head);
    const body = node("tbody");
    for (const cells of rows) {
      const row = node("tr");
      cells.forEach((content, index) => {
        const cell = node("td", index ? "num" : "g");
        cell.append(content);
        row.append(cell);
      });
      body.append(row);
    }
    created.append(thead, body);
    const wrap = node("div", "table-large");
    wrap.append(created);
    return wrap;
  }

  function ruleName(target: StressTarget): string {
    if (target.type === "ALL") return "Tous les actifs investis";
    if (target.type === "CASH") return "Liquidités";
    const found = keys(target.type).find(([key]) => key === target.key);
    return found?.[1] ?? target.key;
  }

  function drawResult(built: StressRequest): void {
    const found = result!;
    const parts: Node[] = [];
    const summary = node("div", "scenario-resultat");
    summary.append(
      figure("Capital retenu", montant(found.capital)),
      figure("Variation", montantSigne(found.delta), sensPerso(found.delta)),
      figure("En % du périmètre", pctPerso(found.deltaPct), sensPerso(found.delta)),
      figure("Capital simulé", montant(found.after)),
    );
    parts.push(summary);
    if (found.unvalued.length) parts.push(node("p", "baisse", `Sous-total seulement : sans valeur pour ${found.unvalued.join(", ")}.`));
    if (found.identifiedOnly) parts.push(node("p", "aide", "Impact sur la part identifiée, reste inchangé par hypothèse. Ce n'est ni une perte maximale ni un risque probabilisé."));
    if (found.unknown > 0) parts.push(node("p", "aide", `Part non ventilée pour cette question : ${montant(found.unknown)} (${share(found.unknown, found.capital)}). Elle peut être exposée.`));
    if (built.rules.length) {
      parts.push(
        table(
          ["Choc", "Variation", "Direct", "Via les fonds", "Total identifié", "Remplacé par un choc plus précis", "Effet"],
          built.rules.map((rule, index) => {
            const one = found.rules[index];
            const via = node("span");
            via.textContent = one.via.length ? one.via.map((v) => `${v.name} : ${montant(v.value)}`).join(" · ") : "—";
            return [ruleName(rule.target), `${nombre(rule.changePct)} %`, montant(one.direct), via, `${montant(one.identified)} (${share(one.identified, found.capital)})`, one.replaced ? montant(one.replaced) : "—", montantSigne(one.delta)];
          }),
        ),
      );
    }
    const lines = [...found.lines].sort((a, b) => {
      const way = order.down ? -1 : 1;
      return way * (order.key === "name" ? a.name.localeCompare(b.name) : a[order.key] - b[order.key]);
    });
    const contributions = table(
      ["Ligne", "Valeur", "Touché", "Variation"],
      lines.map((line) => [line.name, montant(line.value), montant(line.touched), montantSigne(line.delta)]),
    );
    const sorts: ("name" | "value" | "delta" | null)[] = ["name", "value", null, "delta"];
    contributions.querySelectorAll("th").forEach((head, index) => {
      const key = sorts[index];
      if (!key) return;
      const label = head.textContent ?? "";
      head.replaceChildren(
        button(label, () => {
          order = { key, down: order.key === key ? !order.down : false };
          drawResult(built);
        }, "lien"),
      );
    });
    parts.push(node("h4", "", "D'où vient la variation"), contributions);
    output.replaceChildren(...parts);
  }

  function ruleRow(rule: RuleInput): HTMLElement {
    const row = node("div", "stress-regle");
    const kind = choix(KINDS, rule.kind);
    kind.setAttribute("aria-label", "Ce que vise le choc");
    kind.addEventListener("change", () => {
      rule.kind = kind.value as Kind;
      rule.key = keys(rule.kind)[0]?.[0] ?? "";
      draw();
    });
    row.append(kind);
    const options = keys(rule.kind);
    if (options.length) {
      if (!rule.key) rule.key = options[0][0];
      const key = choix(options, rule.key);
      key.setAttribute("aria-label", "Cible");
      key.addEventListener("change", () => {
        rule.key = key.value;
        void compute();
      });
      row.append(key);
    }
    const change = saisie("text", rule.change);
    change.inputMode = "decimal";
    change.placeholder = "−20";
    change.setAttribute("aria-label", "Variation en %");
    change.addEventListener("input", () => {
      rule.change = change.value;
      void compute();
    });
    row.append(change, node("span", "discret", "%"), button("Retirer", () => {
      rules.splice(rules.indexOf(rule), 1);
      draw();
    }, "lien"));
    return row;
  }

  function fxRow(one: FxInput): HTMLElement {
    const block = node("fieldset", "scenario-cas");
    block.append(node("legend", "", "Hypothèse de change"));
    const change = saisie("text", one.change);
    change.inputMode = "decimal";
    change.addEventListener("input", () => {
      one.change = change.value;
      void compute();
    });
    block.append(champ("Variation en euros de la devise (%)", change).box);
    block.append(node("p", "aide", "Coche les lignes que tu sais exposées à cette devise, sans couverture : la devise de cotation seule ne le prouve pas."));
    const list = node("div", "stress-lignes");
    for (const line of exposure!.lines) {
      const label = node("label", "scenario-case");
      const box = node("input");
      box.type = "checkbox";
      box.checked = one.isins.has(line.isin);
      box.addEventListener("change", () => {
        if (box.checked) one.isins.add(line.isin);
        else one.isins.delete(line.isin);
        void compute();
      });
      label.append(box, ` ${line.name}`);
      list.append(label);
    }
    block.append(list, button("Retirer", () => {
      fx.splice(fx.indexOf(one), 1);
      draw();
    }, "lien"));
    return block;
  }

  function buildTab(): Node[] {
    const parts: Node[] = [];
    const cashLabel = node("label", "scenario-case");
    const box = node("input");
    box.type = "checkbox";
    box.checked = withCash;
    box.addEventListener("change", () => {
      withCash = box.checked;
      draw();
    });
    cashLabel.append(box, " Inclure des liquidités");
    const cashRow = node("div", "stress-regle");
    cashRow.append(cashLabel);
    if (withCash) {
      const amount = saisie("text", cash);
      amount.inputMode = "decimal";
      if (estDiscret()) amount.type = "password";
      amount.setAttribute("aria-label", "Montant des liquidités en euros");
      amount.addEventListener("input", () => {
        cash = amount.value;
        void compute();
      });
      cashRow.append(amount, node("span", "discret", "€ (Vigie ne connaît pas ton solde : saisis-le)"));
    }
    parts.push(cashRow, ...rules.map(ruleRow), ...fx.map(fxRow));
    const tools = node("div", "attentes-actions");
    const add = (kind: Kind, key: string) => () => {
      rules.push({ kind, key, change: "" });
      draw();
    };
    tools.append(
      button("Ajouter un choc", add("LINE", exposure!.lines[0]?.isin ?? "")),
      button("Correction technologique", add("SECTOR", "Technologie")),
      button("Crise énergétique", add("SECTOR", "Énergie")),
      button("Ajouter une hypothèse de change", () => {
        fx.push({ change: "", isins: new Set() });
        draw();
      }),
      button("Tout remettre à zéro", () => {
        rules = [{ kind: "ALL", key: "", change: "" }];
        fx = [];
        withCash = false;
        cash = "";
        draw();
      }),
    );
    parts.push(tools, node("p", "aide", "Le plus précis remplace le général : ligne ou société, puis secteur, puis classe, puis tout. Les liquidités ne bougent que si un choc les vise."), output);
    void compute();
    return parts;
  }

  function periodTab(): Node[] {
    const parts: Node[] = [node("p", "lecture", "Qu'aurait donné la composition actuelle sur cette période ? Poids d'aujourd'hui figés au départ, cours sans dividendes, convertis au change de l'époque.")];
    const row = node("div", "stress-regle");
    const preset = choix(WINDOWS.map(([key, label]) => [key, label] as const), period.preset);
    preset.setAttribute("aria-label", "Période");
    preset.addEventListener("change", () => {
      const found = WINDOWS.find(([key]) => key === preset.value)!;
      period = { preset: preset.value, from: found[2] || period.from, to: found[3] || period.to };
      replay = null;
      draw();
    });
    const date = (key: "from" | "to", label: string) => {
      const input = saisie("date", period[key]);
      input.setAttribute("aria-label", label);
      input.addEventListener("change", () => {
        period = { ...period, preset: "free", [key]: input.value };
        preset.value = "free";
        replay = null;
      });
      return input;
    };
    const status = node("span", "discret");
    const run = button("Rejouer", () => {
      stressReplay(scope, period.from, period.to)
        .then((found) => {
          replay = found;
          draw();
        })
        .catch((error) => (status.textContent = errorText(error)));
    }, "bouton principal");
    const fetch = button("Charger l'historique des cours", () => {
      fetch.disabled = true;
      status.textContent = "Chargement depuis les places de cotation…";
      stressHistory(scope)
        .then((failed) => (status.textContent = failed ? `Historique chargé, sauf ${failed} série(s).` : "Historique chargé."))
        .catch((error) => (status.textContent = errorText(error)))
        .finally(() => (fetch.disabled = false));
    });
    row.append(preset, date("from", "Début"), date("to", "Fin"), fetch, run, status);
    parts.push(row);
    if (!replay) return parts;
    const found = replay;
    const full = found.coveredPct >= 99.995;
    const covered = nombre(found.coveredPct);
    const points = `${estDiscret() ? MASQUE : nombre(found.contribution)} points`;
    if (found.coveredPct <= 0) {
      parts.push(node("p", "vide", "Aucune ligne exploitable sur cette période : construis un choc à la place."), button("Construire un choc", () => {
        tab = "choc";
        draw();
      }));
    } else if (full) {
      parts.push(node("p", "grand num", `La composition actuelle aurait varié de ${pctPerso(found.contribution)}.`));
    } else {
      const summary = node("div", "scenario-resultat");
      summary.append(figure("Couvert", `${covered} %`), figure("Apport des lignes couvertes", points), figure("Inconnu", `${nombre(100 - found.coveredPct)} %`));
      parts.push(summary, node("p", "aide", "Couverture partielle : ce chiffre n'est pas ce que le portefeuille aurait fait."));
    }
    if (found.livedPct !== undefined) parts.push(node("p", "num", `À part, ce que tes comptes ont réellement vécu sur cette période : ${pctPerso(found.livedPct)}.`));
    parts.push(
      table(
        ["Ligne", "Poids", "Variation", "Apport (points)", "Exclue parce que"],
        found.lines.map((line) => [line.name, `${nombre(line.weightPct)} %`, line.returnPct === undefined ? "—" : `${nombre(line.returnPct)} %`, line.contribution === undefined ? "—" : estDiscret() ? MASQUE : nombre(line.contribution), line.reason ?? ""]),
      ),
      node("p", "aide", "Les cours sont ceux de la place choisie, ajustés des divisions par la source ; fusions et scissions ne sont pas reconstituées. Une part de fonds est rejouée par son cours, sans sa composition d'aujourd'hui."),
    );
    return parts;
  }

  function askImport(isin: string, name: string): void {
    const file = node("input");
    file.type = "file";
    file.accept = ".csv,text/csv";
    const source = saisie("text");
    const day = saisie("date");
    const kind = choix([
      ["PHYSICAL", "Ce que le fonds détient (réplication physique)"],
      ["INDEX", "La composition de l'indice suivi (approximation)"],
      ["COLLATERAL", "Le panier de garantie d'un swap"],
    ] as const);
    const out = node("div");
    let text = "";
    const meta = (): FundMeta => ({ source: source.value, asOf: day.value || null, exposure: kind.value as FundMeta["exposure"] });
    const apply = button("Importer", () => {
      fundImport(isin, meta(), text, true)
        .then(() => {
          opened.close();
          return load();
        })
        .catch((error) => out.replaceChildren(node("p", "baisse", errorText(error))));
    }, "bouton principal");
    apply.disabled = true;
    const preview = async () => {
      apply.disabled = true;
      out.replaceChildren();
      const chosen = file.files?.[0];
      if (!chosen || !source.value.trim()) return;
      try {
        text = await chosen.text();
        const found = await fundImport(isin, meta(), text, false);
        const list = node("ul", "liste-simple");
        list.append(...found.errors.map((one) => node("li", "baisse", one)), ...found.warnings.map((one) => node("li", "discret", one)));
        if (!found.errors.length) out.append(node("p", "", `${found.lines} ligne(s), ${nombre(found.coveragePct)} % du fonds.`));
        out.append(list);
        apply.disabled = found.errors.length > 0;
      } catch (error) {
        out.append(node("p", "baisse", errorText(error)));
      }
    };
    for (const input of [file, source, day, kind]) input.addEventListener("change", () => void preview());
    const opened = dialogue(`Composition de ${name}`, (close) => [button("Annuler", close), apply]);
    opened.body.append(
      node("p", "aide", "Fichier CSV « isin;name;weight;nature;sector;issuer_id », poids en % (4 = 4 %). Utilise un fichier que tu as le droit d'utiliser ; il reste sur cet ordinateur."),
      champ("D'où vient le fichier", source).box,
      champ("Date d'effet (vide si inconnue)", day).box,
      champ("Ce que dit le fichier", kind).box,
      champ("Fichier", file).box,
      out,
    );
  }

  function fundsTab(): Node[] {
    const found = exposure!;
    const parts: Node[] = [];
    const funds = found.lines.filter((line) => line.content);
    if (funds.length) {
      parts.push(
        node("h4", "", "Ce qu'on sait de chaque fonds"),
        table(
          ["Fonds", "Contenu", "Date d'effet", "Couvert", ""],
          funds.map((line) => {
            const content = line.content!;
            const actions = node("span");
            actions.append(button("Importer", () => askImport(line.isin, line.name), "lien"));
            const last = snapshots.find((one) => one.fundIsin === line.isin);
            if (last) {
              actions.append(" ", button("Effacer", () => {
                void confirmer("Effacer la composition", `Effacer le dernier import de ${line.name} (${last.source}) ?`, "Effacer").then((yes) => {
                  if (yes) fundDelete(last.id).then(load).catch(report);
                });
              }, "lien"));
            }
            const dated = content.asOf ? `${dateFr(content.asOf)} (${content.ageDays} j)` : "—";
            return [line.name, `${STATES[content.state]}${content.source ? ` · ${content.source}` : ""}`, dated, content.coveragePct === undefined ? "—" : `${nombre(content.coveragePct)} %`, actions];
          }),
        ),
      );
    }
    const inside = found.inside;
    parts.push(
      node("h4", "", "Sociétés identifiées"),
      node("p", "aide", `Société connue pour ${nombre(inside.issuerCoverage * 100)} % de la valeur, secteur pour ${nombre(inside.sectorCoverage * 100)} %. Le reste n'est pas « sans exposition ».`),
      table(
        ["Société", "Direct", "Via les fonds", "Total", "Part"],
        inside.issuers.slice(0, 20).map((issuer) => [issuer.name, montant(issuer.direct), issuer.via.length ? issuer.via.map((v) => `${v.name} : ${montant(v.value)}`).join(" · ") : "—", montant(issuer.total), share(issuer.total, inside.capital)]),
      ),
      node("h4", "", "Secteurs"),
      table(["Secteur", "Valeur", "Part"], inside.sectors.map(([name, value]) => [name, montant(value), share(value, inside.capital)])),
    );
    return parts;
  }

  function draw(): void {
    const title = node("h3", "", "Et si ?");
    const toggle = button(open ? "Fermer la simulation" : "Simuler un choc", () => {
      open = !open;
      if (open) load().catch(report);
      else draw();
    });
    if (!open) {
      host.replaceChildren(title, node("p", "aide", "Ce qu'une baisse changerait à tes lignes d'aujourd'hui. Rien n'est modifié."), toggle);
      return;
    }
    if (!exposure) {
      host.replaceChildren(title, node("p", "discret", "Chargement…"), toggle);
      return;
    }
    if (!exposure.lines.length) {
      host.replaceChildren(title, node("p", "vide", "Aucune ligne détenue dans ce périmètre."), toggle);
      return;
    }
    const segments = node("div", "segments");
    for (const [key, label] of [["choc", "Construire un choc"], ["periode", "Rejouer une période"], ["fonds", "Fonds et expositions"]] as const) {
      const choice = button(label, () => {
        tab = key;
        draw();
      }, "");
      choice.setAttribute("aria-pressed", String(tab === key));
      segments.append(choice);
    }
    const dated = node("p", "aide", `Périmètre : ${scope === "ALL" ? "tous les comptes" : scope === "CRYPTO" ? "compte crypto" : scope}. Valeurs du ${dateFr(exposure.valuedOn)}.`);
    const content = tab === "choc" ? buildTab() : tab === "periode" ? periodTab() : fundsTab();
    host.replaceChildren(title, toggle, segments, dated, ...content);
  }

  async function load(): Promise<void> {
    draw();
    const mine = ++ticket;
    const [found, imported] = await Promise.all([exposureGet(scope), fundList()]);
    if (mine !== ticket) return;
    exposure = found;
    snapshots = imported;
    draw();
  }

  onDiscret(draw);
  draw();

  return {
    /** The account looked at changed, or its figures. */
    show(wanted: Scope): void {
      if (wanted !== scope) {
        scope = wanted;
        exposure = null;
        result = null;
        replay = null;
        rules = [{ kind: "ALL", key: "", change: "" }];
        fx = [];
        if (open) load().catch(report);
        else draw();
      }
    },
  };
}
