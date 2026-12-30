// The risk of an account of a leveraged broker, against the limits the person set (PLAN-17): what
// can be lost before the broker starts closing, where the risk comes from, and what was decided
// in advance. One account at a time: two currencies are never added. The verdict only comes from
// the limits of the person, and nothing here sends an order.
import {
  leverageDefenceSave,
  leverageLimitSave,
  leverageMargin,
  type ConnectionCard,
  type LimitKind,
  type MarginAccount,
  type MarginRisk,
} from "../api";
import { MASQUE, estDiscret, niveau, nombre, onDiscret } from "../format";
import { figure, KIND, moment, money, node } from "./connexions/levier";
import { createAtelier } from "./marge/atelier";
import { chanceText, one, percent, section, verdict } from "./marge/commun";
import { createPrevoir } from "./marge/prevoir";

const LIMITS: Record<LimitKind, { label: string; word: string; example: string }> = {
  MARGIN: { label: "Marge utilisée, en part du capital", word: "au plus", example: "50" },
  ALL_STOPS: { label: "Perte si tous les stops sont touchés", word: "au plus", example: "10" },
  ONE_STOP: { label: "Perte au stop de la position la plus risquée", word: "au plus", example: "3" },
  MOVEMENT: { label: "Mouvement contre toi avant le seuil de clôture", word: "au moins", example: "10" },
};

const BLOCKED: Record<NonNullable<MarginAccount["blocked"]>, string> = {
  OPTION: "Ce compte a une option. Sa perte se limite à sa prime, pas à un stop : ces calculs seraient faux.",
  CURRENCY: "Une position est dans une autre devise que celle du compte, et Vigie ne sait pas encore la convertir.",
  PRICE: "Un de tes marchés n'a pas de cours pour le moment.",
  GAINS: "Le gain que Vigie calcule ne retombe pas sur celui de ton courtier : tous les calculs seraient faux.",
  STOP_PASSED: "Un cours a déjà dépassé ton stop. Vigie attend la prochaine lecture de tes positions.",
  CAPITAL: "Le capital de ce compte est à zéro ou en dessous.",
};

function wayBack(risk: MarginRisk, toWorkshop: () => void): HTMLElement | null {
  const back = risk.back;
  if (!back || estDiscret()) return null;
  const ways: string[] = [];
  if (back.reduce !== undefined) ways.push(`réduire toutes tes positions de ${back.reduce} %`);
  for (const name of new Set(back.closeOne)) ways.push(`fermer une position : ${name}`);
  if (back.closeAll.length > 0) ways.push(`fermer ces positions : ${back.closeAll.join(", ")}`);
  if (ways.length === 0) return null;
  const box = node("div", "retour-limites");
  const list = node("ul");
  list.append(...ways.map((way) => node("li", "", way)));
  const more = node("button", "lien", "Chercher mieux dans l'atelier");
  more.type = "button";
  more.addEventListener("click", toWorkshop);
  box.append(node("b", "", "Pour revenir dans tes limites, une seule de ces actions suffirait"), list, more);
  return box;
}

function riskTable(account: MarginAccount, risk: MarginRisk): HTMLElement {
  const amount = (value: number) => money(value, account.currency);
  const table = node("table", "donnees");
  const head = node("tr");
  const titles = ["Position", "Part du risque", "Marge", "Stop", "Perte au stop", "Cours de rupture"];
  head.append(...titles.map((title, index) => node("th", index ? "num" : "", title)));
  table.append(head);
  const tone = estDiscret() ? "" : " baisse";
  const cell = (text: string, small = "", className = "") => {
    const created = node("td", `num ${className}`.trim(), text);
    if (small) created.append(node("small", "", small));
    return created;
  };
  // Without a stop first, then what weighs the most.
  const rows = [...risk.positions].sort(
    (a, b) => Number(a.stop !== undefined) - Number(b.stop !== undefined) || (b.share ?? 0) - (a.share ?? 0),
  );
  for (const position of rows) {
    const name = node("td", "", position.name);
    name.append(node("small", "", position.side === "BUY" ? "Achat" : "Vente"));
    const days = position.stopDays;
    const broken = position.breakLevel;
    const line = node("tr");
    line.append(
      name,
      cell(position.share === undefined ? "—" : estDiscret() ? MASQUE : `${nombre(position.share, 0)} %`),
      cell(position.margin === undefined ? "—" : `${risk.marginAbout ? "≈ " : ""}${amount(position.margin)}`),
      position.stop === undefined
        ? cell("Sans stop", "", "laiton")
        : cell(niveau(position.stop), days === undefined ? "" : `${one(days)} jour${days >= 2 ? "s" : ""} ordinaire${days >= 2 ? "s" : ""}`),
      position.stopLoss === undefined ? cell("—") : cell(amount(-position.stopLoss), "", tone.trim()),
      estDiscret()
        ? cell(MASQUE)
        : broken === undefined || position.breakMove === undefined
          ? cell("aucun")
          : cell(niveau(broken), `à ${one(position.breakMove)} %`),
    );
    table.append(line);
  }
  const total = risk.positions.reduce((sum, position) => sum + (position.stopLoss ?? 0), 0);
  const foot = node("tr", "total");
  const label = node("td", "", "Total");
  if (risk.withoutStop > 0) label.append(node("small", "", "pertes des positions avec un stop"));
  foot.append(label, cell(""), cell(amount(account.margin ?? 0)), cell(""), total > 0 ? cell(amount(-total), "", tone.trim()) : cell("—"), cell(""));
  table.append(foot);
  const scroller = node("div", "defile");
  scroller.append(table);
  return scroller;
}

function curve(account: MarginAccount): HTMLElement | null {
  const points = account.curve;
  if (points.length < 3 || estDiscret()) return null;
  const shares = points.map((point) => point.share);
  const low = Math.min(...shares), high = Math.max(...shares), spread = Math.max(high - low, 1);
  const first = points[0]!.t, span = Math.max(points[points.length - 1]!.t - first, 1);
  const place = (index: number) => [((points[index]!.t - first) / span) * 890 + 5, 12 + ((high - shares[index]!) / spread) * 80] as const;
  const worst = shares.indexOf(low);
  const [x, y] = place(worst);
  const space = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(space, "svg");
  svg.setAttribute("viewBox", "0 0 900 104");
  svg.setAttribute("role", "img");
  svg.setAttribute("aria-label", `Coussin depuis un mois, au plus bas à ${one(low)} % du capital`);
  svg.classList.add("courbe-coussin");
  const line = document.createElementNS(space, "polyline");
  line.setAttribute("points", points.map((_, index) => place(index).map((value) => value.toFixed(1)).join(",")).join(" "));
  const dot = document.createElementNS(space, "circle");
  dot.setAttribute("cx", String(x));
  dot.setAttribute("cy", String(y));
  dot.setAttribute("r", "4");
  svg.append(line, dot);
  return section("Ton coussin depuis un mois", svg, node("p", "discret", `Au plus bas : ${one(low)} % du capital, le ${moment(points[worst]!.t)}.`));
}

type Tab = "maintenant" | "prevoir" | "atelier";
const TABS: [Tab, string][] = [["maintenant", "Maintenant"], ["prevoir", "Prévoir"], ["atelier", "Atelier"]];

export function createMarge(current: () => ConnectionCard | null) {
  const root = document.querySelector<HTMLElement>("#margeLevier")!;
  /** The account chosen, and the broker last asked for, so that a late answer is dropped. */
  let chosen = "";
  let asked = "";
  let accounts: MarginAccount[] = [];
  let drawn = "";
  let tab: Tab = "maintenant";
  const host = node("div", "vue-marge");
  const views = {
    prevoir: createPrevoir(host, () => asked),
    atelier: createAtelier(host, () => asked, () => open("prevoir")),
  };
  /** The order of the reads: an answer older than a change of the person is dropped. */
  let turn = 0;

  /** Saves what a field holds, then reads the page again; says so next to it when it cannot. */
  async function save(field: HTMLInputElement, write: () => Promise<void>): Promise<void> {
    try {
      await write();
      field.setCustomValidity("");
      field.defaultValue = field.value;
      // Once the Tab key or the click has reached the next field: redrawn before, it would be lost.
      await new Promise((done) => setTimeout(done));
      await refresh();
    } catch (error) {
      field.setCustomValidity("Pas enregistré : réessaie.");
      field.reportValidity();
      console.error(error);
    }
  }

  function limitLines(account: MarginAccount): HTMLElement {
    const list = node("div", "limites");
    for (const line of account.limits) {
      const { label, word, example } = LIMITS[line.kind];
      const field = node("input", "limite-champ");
      field.inputMode = "decimal";
      field.placeholder = example;
      field.setAttribute("aria-label", `Limite, en pour cent : ${label}`);
      field.disabled = estDiscret();
      field.value = line.limit === undefined || estDiscret() ? "" : String(line.limit).replace(".", ",");
      field.defaultValue = field.value;
      field.addEventListener("input", () => field.setCustomValidity(""));
      field.addEventListener("change", () => {
        const text = field.value.trim().replace(",", ".");
        const value = text === "" ? null : Number(text);
        if (value !== null && !(value > 0 && value <= 100)) {
          field.setCustomValidity("Un nombre au-dessus de 0, jusqu'à 100. Vide : pas de limite.");
          field.reportValidity();
          return;
        }
        void save(field, () => leverageLimitSave(account.id, line.kind, value));
      });
      const set = node("span", "", `${word} `);
      set.append(field, " %");
      const standing = { UNSET: ["", ""], KEPT: ["Respectée", "hausse"], OVER: ["Dépassée", "baisse"], UNSURE: ["À vérifier", "laiton"] }[line.standing ?? "UNSET"];
      const row = node("div", "limite");
      row.append(node("span", "", label), node("b", "", percent(line.value)), set, estDiscret() ? node("span") : node("span", standing[1], standing[0]));
      list.append(row);
    }
    return list;
  }

  function defence(account: MarginAccount): HTMLElement {
    const list = node("div", "paliers");
    for (const line of account.defence) {
      const reached = line.loss !== undefined && line.loss <= 0;
      const where = estDiscret() || line.loss === undefined ? "" : reached ? "atteint" : `après ${nombre(line.loss, 0)} ${account.currency === "EUR" ? "€" : account.currency} de perte`;
      const field = node("input");
      field.maxLength = 200;
      field.placeholder = "Ce que je ferai";
      field.disabled = estDiscret();
      field.setAttribute("aria-label", `Ce que je ferai quand la marge atteint ${line.tier} % du capital`);
      field.value = estDiscret() ? "" : line.text;
      field.defaultValue = field.value;
      field.addEventListener("change", () => void save(field, () => leverageDefenceSave(account.id, line.tier, field.value)));
      const row = node("div", "palier");
      const tone = reached && !estDiscret() ? "baisse" : "";
      row.append(node("b", tone, `${line.tier} %`), node("span", tone || "discret", where), field);
      list.append(row);
    }
    return section("Mon plan de défense", node("p", "aide", "Décidé au calme : ce que tu feras quand ta marge atteint cette part de ton capital."), list);
  }

  function accountNodes(account: MarginAccount): HTMLElement[] {
    const amount = (value: number | undefined) => (value === undefined ? "—" : money(value, account.currency));
    if (account.asOf === undefined) {
      return [node("p", "discret", "Ce compte n'a pas encore été lu.")];
    }
    const risk = account.risk;
    const tiles = node("div", "chiffres-levier");
    const hidden = estDiscret();
    if (account.cushion !== undefined && account.positions > 0) {
      const days = risk?.worstDay && account.cushion > 0 ? `${one(account.cushion / risk.worstDay)} fois ta pire journée sur un an` : "avant le seuil de clôture";
      tiles.append(figure("Coussin", amount(account.cushion), hidden ? "" : days));
    }
    tiles.append(
      figure("Capital", amount(account.capital), "tes fonds et tes gains en cours"),
      figure("Marge utilisée", amount(account.margin)),
      figure("Disponible", amount(account.available)),
      figure("Exposition", amount(account.exposure), hidden || account.leverage === undefined ? "" : `levier réel : ${one(account.leverage)}`),
    );
    const read = node("p", "aide", `Lu le ${moment(account.asOf)}`);
    if (!risk) {
      const why = account.blocked ? `Pas de calcul du risque. ${BLOCKED[account.blocked]}` : "Aucune position ouverte";
      const parts = [section("Ton risque maintenant", read, node("p", account.blocked ? "laiton" : "verdict", why), tiles, limitLines(account))];
      return [...parts, defence(account)];
    }
    const chance =
      risk.chance === undefined || hidden
        ? null
        : node("p", "discret", `Chance d'atteindre le seuil de clôture dans le mois si tu ne fais rien : ${chanceText(risk.chance)}. Une estimation tirée de la dernière année, sans tes stops.`);
    const close = account.closeOut === undefined ? null : node("p", "discret", `Seuil de clôture : ton courtier commence à fermer quand ton capital tombe à ${nombre(account.closeOut, 0)} % de ta marge. Il ne garantit ni le moment ni le cours.`);
    const parts: HTMLElement[] = [
      section("Ton risque maintenant", read, verdict(account.limits.map((line) => line.standing ?? "UNSET"), risk.withoutStop), chance, tiles, limitLines(account), wayBack(risk, () => open("atelier")), close),
    ];
    const notes: HTMLElement[] = [];
    if (!hidden) {
      for (const [a, b] of risk.sameBets) {
        notes.push(node("p", "laiton", `${a} et ${b} gagnent et perdent les mêmes jours : c'est presque le même pari.`));
      }
    }
    const after = [
      node("p", "discret", "Cours de rupture : le niveau où ton courtier commencerait à fermer si ce marché bougeait seul, sans ton stop. Un stop à moins d'un jour ordinaire peut être touché sans vrai retournement."),
    ];
    if (risk.sessions === undefined) {
      after.push(node("p", "discret", "Part du risque, jours ordinaires et chance dans le mois : il manque encore l'historique d'un de tes marchés."));
    }
    parts.push(section("D'où vient le risque", ...notes, riskTable(account, risk), ...after), defence(account));
    const past = curve(account);
    if (past) parts.push(past);
    return parts;
  }

  function open(next: Tab): void {
    tab = next;
    render();
    root.closest(".vue")?.scrollTo(0, 0);
  }

  /** The accounts, when there are several, then the three views of the one chosen. */
  function heading(account: MarginAccount, withTabs: boolean): HTMLElement[] {
    const parts: HTMLElement[] = [];
    const choice = (buttons: [string, boolean, () => void][], label: string) => {
      const group = node("div", "segments");
      group.setAttribute("role", "group");
      group.setAttribute("aria-label", label);
      for (const [text, pressed, act] of buttons) {
        const button = node("button", "", text);
        button.type = "button";
        button.setAttribute("aria-pressed", String(pressed));
        button.addEventListener("click", act);
        group.append(button);
      }
      parts.push(group);
    };
    if (accounts.length > 1) {
      choice(
        accounts.map((other) => [`${other.label} · ${KIND[other.kind] ?? other.kind}`, other.id === account.id, () => {
          chosen = other.id;
          render();
        }]),
        "Compte",
      );
    }
    if (withTabs) choice(TABS.map(([key, text]) => [text, key === tab, () => open(key)]), "Vue de la marge");
    return parts;
  }

  function render(): void {
    const account = accounts.find((one) => one.id === chosen) ?? accounts[0];
    // The two other views work on a calculation that this account must allow.
    const calculated = account?.asOf !== undefined && !account.blocked && (account.capital ?? 0) > 0;
    if (account && calculated && tab !== "maintenant") {
      const key = JSON.stringify([tab, account.id, accounts.map((other) => other.label), estDiscret()]);
      if (key !== drawn) {
        drawn = key;
        host.replaceChildren();
        root.replaceChildren(...heading(account, true), host);
      }
      views[tab].show(account);
      return;
    }
    // Read again once a minute: the page is redrawn only when something changed, and never while
    // the person is typing.
    const key = JSON.stringify([account, accounts.length, estDiscret()]);
    if (key === drawn) return;
    const focused = document.activeElement;
    const field = focused instanceof HTMLInputElement && root.contains(focused) ? focused : null;
    if (drawn && field && field.value !== field.defaultValue) {
      field.addEventListener("blur", () => setTimeout(render), { once: true });
      return;
    }
    drawn = key;
    if (!account) {
      root.replaceChildren(node("p", "discret", "Aucun compte n'a encore été lu."));
      return;
    }
    root.replaceChildren(...heading(account, calculated), ...accountNodes(account));
    // The same field keeps the focus: the Tab key goes from one limit to the next.
    const label = field?.getAttribute("aria-label");
    if (label) [...root.querySelectorAll("input")].find((input) => input.getAttribute("aria-label") === label)?.focus();
  }

  async function refresh(): Promise<void> {
    const card = current();
    if (!card?.capabilities.families.includes("LEVERAGED")) return;
    if (asked !== card.id) {
      asked = card.id;
      accounts = [];
      drawn = "";
      root.replaceChildren(node("p", "discret", "Lecture de la marge…"));
    }
    const mine = ++turn;
    try {
      const read = await leverageMargin(card.id);
      if (asked !== card.id || mine !== turn) return;
      accounts = read.accounts;
      render();
    } catch (error) {
      drawn = "";
      root.replaceChildren(node("p", "erreur", "Impossible de lire la marge de ce courtier."));
      throw error;
    }
  }

  onDiscret(() => {
    if (drawn) render();
  });

  return { refresh };
}
