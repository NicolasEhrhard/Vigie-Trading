// « Atelier »: other sizes, one more position, and what the account becomes (PLAN-17 D9, D23).
// Every figure comes from the core. Nothing is kept, and nothing here can reach the broker except
// the reading of a market the person looks for.
import {
  leverageLighten,
  leverageMarketRead,
  leverageSearch,
  leverageWorkshop,
  type MarginAccount,
  type Stand,
  type Workshop,
} from "../../api";
import { estDiscret, niveau } from "../../format";
import { moment, money, node } from "../connexions/levier";
import { attemptOf, chanceText, isChanged, lastOnly, percent, section, trialOf, verdict, write } from "./commun";

const SIDES = { BUY: "Achat", SELL: "Vente" } as const;

/** A size: as many decimals as it has, five at most. */
const sized = (value: number) => value.toLocaleString("fr-FR", { maximumFractionDigits: 5 });

function link(text: string, act: () => void): HTMLButtonElement {
  const button = node("button", "lien", text);
  button.type = "button";
  button.addEventListener("click", act);
  return button;
}

function field(label: string, control: HTMLElement): HTMLLabelElement {
  const created = node("label", "", label);
  created.append(control);
  return created;
}

export function createAtelier(host: HTMLElement, connection: () => string, toForecast: () => void) {
  let account: MarginAccount | null = null;
  let workshop: Workshop | null = null;
  /** What the controls were built for. */
  let built = "";
  let news = "";
  const sliders = new Map<string, { slider: HTMLInputElement; output: HTMLElement; size: number }>();
  const market = node("select");
  const found = node("div", "trouves");
  const result = node("div", "resultat-ajout");
  const report = node("div", "bilan-essai");
  const reset = link("Tout remettre", () => {
    if (!account) return;
    const attempt = attemptOf(account.id);
    attempt.kept = {};
    attempt.included = false;
    news = "";
    compute();
  });

  const problem = (added: NonNullable<Workshop["added"]>, side: "BUY" | "SELL"): string => {
    switch (added.problem) {
      case "OPTION": return "Une option ne peut pas être essayée ici.";
      case "PRICE": return "Pas de cours pour ce marché pour le moment.";
      case "CURRENCY": return `Ce marché est en ${added.currency ?? "une autre devise"}, et ton compte en ${account!.currency}. Vigie ne sait pas encore convertir.`;
      case "RULES": return "Ton courtier ne donne pas de quoi calculer la marge de ce marché pour cette taille.";
      case "STOP": return side === "BUY" ? "Pour un achat, le stop doit être sous le cours." : "Pour une vente, le stop doit être au-dessus du cours.";
      case "SMALL": return `La taille minimale de ce marché est ${sized(added.minSize ?? 0)}.`;
      case "SIZE": return "Écris une taille.";
      default: return "";
    }
  };

  function drawResult(): void {
    const attempt = attemptOf(account!.id);
    const added = workshop!.added;
    if (!attempt.epic || !added) {
      result.replaceChildren();
      return;
    }
    const parts: HTMLElement[] = [];
    if (added.price !== undefined) {
      const least = added.minSize === undefined ? "" : ` · taille minimale : ${sized(added.minSize)}`;
      parts.push(node("p", "discret", `Cours : ${niveau(added.price)}, lu le ${moment(added.asOf ?? 0)}${least}`));
    }
    const wrong = problem(added, attempt.side);
    if (wrong) parts.push(node("p", added.problem === "SIZE" ? "discret" : "laiton", wrong));
    if (added.exposure !== undefined && added.margin !== undefined) {
      const amount = (value: number) => money(value, account!.currency);
      parts.push(node("p", "", `Exposition : ${amount(added.exposure)} · marge : ${amount(added.margin)}`));
    }
    if (!estDiscret()) {
      if (added.biggest !== undefined) {
        const line = node("p", "", "Plus grande taille dans tes limites : ");
        const biggest = added.biggest;
        line.append(node("b", "", sized(biggest)), " ", link("Prendre", () => {
          attempt.size = write(biggest);
          size.value = attempt.size;
          compute();
        }));
        parts.push(line);
        if (!attempt.stop.trim()) {
          parts.push(node("p", "laiton", "Sans stop, cette taille ne tient pas compte de tes limites de perte."));
        }
      } else if (added.noBiggest) {
        parts.push(node("p", added.noBiggest === "NO_LIMIT" ? "discret" : "laiton", {
          NO_LIMIT: "Fixe tes limites dans la vue Maintenant pour connaître la plus grande taille.",
          OVER: "Tes limites sont déjà dépassées sans elle.",
          NONE: "Aucune taille ne tient dans tes limites.",
        }[added.noBiggest]));
      }
    }
    if (added.shortHistory && !added.problem) {
      parts.push(node("p", "discret", "L'historique de ce marché manque : la mauvaise journée et la chance dans le mois ne sont pas calculées avec lui."));
    }
    if (!added.problem || attempt.included) {
      parts.push(link(attempt.included ? "Retirer de l'essai" : "Ajouter à l'essai", () => {
        attempt.included = !attempt.included;
        compute();
      }));
    }
    result.replaceChildren(...parts);
  }

  function drawReport(): void {
    const { now, trial } = workshop!;
    const attempt = attemptOf(account!.id);
    const changed = isChanged(attempt);
    const amount = (value: number | undefined) => (value === undefined ? "—" : money(value, account!.currency));
    const table = node("table", "donnees");
    const head = node("tr");
    head.append(node("th"), node("th", "num", "Maintenant"), node("th", "num", "Essai"));
    table.append(head);
    // `better`: 1 when more is better, −1 when less is.
    const row = (label: string, value: (stand: Stand) => number | undefined, text: (stand: Stand) => string, better: 1 | -1, small?: (stand: Stand) => string) => {
      const line = node("tr");
      const [before, after] = [value(now), value(trial)];
      const moved = changed && !estDiscret() && before !== undefined && after !== undefined && Math.abs(after - before) > 1e-9;
      const tone = moved ? ((after - before) * better > 0 ? "hausse" : "baisse") : "";
      const cell = (stand: Stand, className: string) => {
        const created = node("td", `num ${className}`.trim(), text(stand));
        if (small) created.append(node("small", "", small(stand)));
        return created;
      };
      line.append(node("td", "", label), cell(now, ""), cell(trial, tone));
      table.append(line);
    };
    // Without a position nothing can be lost: the best there is.
    const none = (stand: Stand, value: number | undefined) => (stand.positions === 0 ? 0 : value);
    row("Coussin", (stand) => stand.cushion, (stand) => amount(stand.cushion), 1);
    row("Marge utilisée", (stand) => stand.margin, (stand) => amount(stand.margin), -1, (stand) => percent(stand.marginShare));
    row("Disponible", (stand) => stand.available, (stand) => amount(stand.available), 1);
    row("Perte si tous les stops sont touchés", (stand) => stand.allStops, (stand) => percent(stand.allStops), -1);
    row("Position la plus risquée", (stand) => stand.oneStop, (stand) => percent(stand.oneStop), -1);
    row(
      "Mouvement avant le seuil",
      (stand) => stand.movement ?? 101,
      (stand) => (stand.positions === 0 ? "—" : stand.movement === undefined && !estDiscret() ? "plus de 100 %" : percent(stand.movement)),
      1,
    );
    row("Mauvaise journée", (stand) => none(stand, stand.badDay), (stand) => (stand.badDay === undefined ? "—" : amount(-stand.badDay)), -1);
    row(
      "Seuil atteint dans le mois",
      (stand) => none(stand, stand.chance),
      (stand) => (stand.chance === undefined ? "—" : estDiscret() ? percent(0) : chanceText(stand.chance)),
      -1,
    );
    const title = changed
      ? trial.positions === 0
        ? node("p", "verdict", "Aucune position dans cet essai")
        : verdict(trial.standings, trial.withoutStop)
      : node("p", "verdict discret", "Change une taille pour commencer");
    const scroller = node("div", "defile");
    scroller.append(table);
    const parts: HTMLElement[] = [title];
    if (changed && trial.available < 0) {
      parts.push(node("p", "baisse", "Pas assez de marge disponible pour cet essai."));
    }
    if (news) parts.push(node("p", "laiton", news));
    parts.push(scroller);
    if (now.positions > 0 && now.badDay === undefined) {
      parts.push(node("p", "discret", "Mauvaise journée et chance dans le mois : il manque encore l'historique d'un de tes marchés."));
    }
    if (changed && trial.positions > 0) {
      parts.push(link("Voir cet essai dans Prévoir", () => {
        attempt.shown = true;
        toForecast();
      }));
    }
    report.replaceChildren(...parts);
  }

  function drawSliders(): void {
    const attempt = attemptOf(account!.id);
    for (const [deal, { slider, output, size: whole }] of sliders) {
      const part = attempt.kept[deal] ?? 100;
      slider.value = String(part);
      output.textContent = part === 0 ? "fermée" : `${part} %`;
      if (part > 0 && !estDiscret()) output.append(node("small", "", `taille ${sized((whole * part) / 100)}`));
    }
    reset.disabled = !isChanged(attempt);
  }

  function drawMarkets(): void {
    const attempt = attemptOf(account!.id);
    const options = [["", "Choisir"], ...workshop!.markets.map((other) => [other.epic, other.name])];
    const key = JSON.stringify(options);
    if (market.dataset.key !== key) {
      market.dataset.key = key;
      market.replaceChildren(...options.map(([epic, name]) => {
        const option = node("option", "", name);
        option.value = epic!;
        return option;
      }));
    }
    market.value = attempt.epic;
  }

  const compute = lastOnly(async () => {
    const asked = account;
    if (!asked) return;
    const attempt = attemptOf(asked.id);
    let read: Workshop;
    try {
      read = await leverageWorkshop(connection(), asked.id, trialOf(attempt));
    } catch (error) {
      if (account?.id !== asked.id || !visible()) return;
      built = "";
      host.replaceChildren(node("p", "erreur", "Impossible de calculer l'essai pour le moment."));
      throw error;
    }
    if (account?.id !== asked.id || !visible()) return;
    workshop = read;
    // A position closed at the broker is no longer part of what is tried.
    for (const deal of Object.keys(attempt.kept)) {
      if (!read.positions.some((position) => position.dealId === deal)) delete attempt.kept[deal];
    }
    const key = JSON.stringify([asked.id, read.positions, estDiscret()]);
    if (key !== built) {
      built = key;
      build();
    }
    drawSliders();
    drawMarkets();
    drawResult();
    drawReport();
  });

  /** The page may have moved on to another view while the core was answering. */
  const visible = () => host.dataset.view === "atelier" && host.isConnected;

  async function choose(epic: string): Promise<void> {
    const attempt = attemptOf(account!.id);
    attempt.epic = epic;
    attempt.included = false;
    attempt.stop = "";
    stop.value = "";
    if (!epic) {
      found.replaceChildren();
      return compute();
    }
    found.replaceChildren(node("p", "discret", "Lecture du marché…"));
    try {
      await leverageMarketRead(connection(), epic);
      if (attempt.epic === epic) found.replaceChildren();
    } catch (error) {
      if (attempt.epic === epic) found.replaceChildren(node("p", "laiton", `Marché pas relu : ${String(error)}`));
    }
    compute();
  }

  const size = node("input");
  const stop = node("input");
  const side = node("select");
  for (const [control, key, placeholder] of [[size, "size", ""], [stop, "stop", "Aucun"]] as const) {
    control.inputMode = "decimal";
    control.placeholder = placeholder;
    control.maxLength = 20;
    control.addEventListener("input", () => {
      attemptOf(account!.id)[key] = control.value;
      compute();
    });
  }
  for (const [value, text] of Object.entries(SIDES)) {
    const option = node("option", "", text);
    option.value = value;
    side.append(option);
  }
  side.addEventListener("change", () => {
    attemptOf(account!.id).side = side.value as "BUY" | "SELL";
    compute();
  });
  market.addEventListener("change", () => void choose(market.value));

  function searchForm(): HTMLFormElement {
    const form = node("form", "chercher-marche");
    const text = node("input");
    text.type = "search";
    text.placeholder = "Chercher un autre marché";
    text.setAttribute("aria-label", "Nom du marché à chercher");
    text.maxLength = 60;
    const button = node("button", "bouton", "Chercher");
    button.type = "submit";
    form.append(text, button);
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      const words = text.value.trim();
      if (words.length < 2) {
        found.replaceChildren(node("p", "discret", "Écris au moins deux lettres."));
        return;
      }
      button.disabled = true;
      found.replaceChildren(node("p", "discret", "Recherche…"));
      leverageSearch(connection(), words)
        .then((markets) => {
          if (markets.length === 0) {
            found.replaceChildren(node("p", "discret", "Aucun marché trouvé."));
            return;
          }
          const list = node("ul");
          for (const other of markets) {
            const line = node("li");
            line.append(link(other.expiry ? `${other.name} · ${other.expiry}` : other.name, () => {
              text.value = "";
              void choose(other.epic);
            }));
            list.append(line);
          }
          found.replaceChildren(list);
        })
        .catch((error: unknown) => found.replaceChildren(node("p", "laiton", String(error))))
        .finally(() => {
          button.disabled = false;
        });
    });
    return form;
  }

  function build(): void {
    const attempt = attemptOf(account!.id);
    const list = node("div", "reglettes");
    sliders.clear();
    for (const position of workshop!.positions) {
      const slider = node("input");
      slider.type = "range";
      slider.min = "0";
      slider.max = "200";
      slider.step = "5";
      slider.setAttribute("aria-label", `Part gardée, en pour cent : ${position.name}, ${SIDES[position.side]}`);
      slider.addEventListener("input", () => {
        attempt.kept[position.dealId] = Number(slider.value);
        news = "";
        drawSliders();
        compute();
      });
      const name = node("span", "", position.name);
      name.append(node("small", "", SIDES[position.side]));
      const output = node("output");
      sliders.set(position.dealId, { slider, output, size: position.size });
      const row = node("div", "reglette");
      row.append(name, slider, output);
      list.append(row);
    }
    const actions = node("div", "actions-essai");
    if (sliders.size > 0) {
      actions.append(link("Alléger au plus juste", () => void lighten()));
    }
    actions.append(reset);
    side.value = attempt.side;
    size.value = attempt.size;
    stop.value = attempt.stop;
    const form = node("div", "ajout");
    form.append(field("Marché", market), field("Sens", side), field("Taille", size), field("Stop", stop));
    found.replaceChildren();
    const left = node("div");
    left.append(list, actions, node("h3", "", "Une position de plus"), form, searchForm(), found, result);
    const bench = node("div", "etabli");
    bench.append(left, report);
    host.replaceChildren(
      section(
        "L'atelier",
        node("p", "aide", "Change la taille de tes positions, ajoutes-en une, et regarde le compte réagir. Rien n'est envoyé à ton courtier."),
        bench,
      ),
    );
  }

  async function lighten(): Promise<void> {
    const asked = account!;
    const attempt = attemptOf(asked.id);
    if (workshop!.trial.standings.every((standing) => standing === "UNSET")) {
      news = "Fixe d'abord tes limites dans la vue Maintenant.";
    } else if (!workshop!.trial.standings.includes("OVER")) {
      news = "Aucune limite n'est dépassée : rien à alléger.";
    } else {
      const kept = await leverageLighten(connection(), asked.id, trialOf(attempt)).catch((error: unknown) => {
        console.error(error);
        return null;
      });
      news = kept
        ? "Une façon de revenir dans tes limites, pas forcément la meilleure."
        : "Alléger tes positions ne suffit pas à revenir dans tes limites.";
      if (kept) attempt.kept = kept;
    }
    compute();
  }

  return {
    show(next: MarginAccount): void {
      if (account?.id !== next.id) news = "";
      account = next;
      if (!host.querySelector(".etabli")) built = "";
      host.dataset.view = "atelier";
      compute();
    },
  };
}
