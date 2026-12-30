// « Prévoir »: the month that comes, the days of crisis, a move against the account, and its
// positions replayed on a year (PLAN-17 D8, D17, D22, D25). For the account as it is, or as it is
// tried in the workshop.
import {
  leverageCrisisSave,
  leverageForecast,
  leverageMoves,
  type CrisisFamily,
  type Forecast,
  type MarginAccount,
  type MoveCourse,
  type Trial,
} from "../../api";
import { estDiscret, nombre } from "../../format";
import { figure, money, node } from "../connexions/levier";
import { attemptOf, chanceText, drawing, isChanged, lastOnly, one, percent, read, section, trialOf, write } from "./commun";

const CRISES: Record<Forecast["crises"][number]["code"], [string, string]> = {
  CRASH: ["Krach des bourses", "d'après le 12 mars 2020"],
  OIL: ["Effondrement du pétrole", "d'après le 9 mars 2020"],
  CURRENCY: ["Choc sur une devise", "d'après le franc suisse, le 15 janvier 2015"],
  REBOUND: ["Rebond violent", "le krach à l'envers"],
};
const OUTCOMES: Record<Forecast["crises"][number]["outcome"], [string, string]> = {
  HOLDS: ["Le compte tient", "hausse"],
  EMPTY: ["Plus rien de disponible", "laiton"],
  CLOSING: ["Fermeture possible", "baisse"],
  RUINED: ["Capital perdu", "baisse"],
};
const FAMILIES: Record<CrisisFamily, string> = {
  INDEX: "Indices",
  SHARE: "Actions",
  COMMODITY: "Matières premières",
  CURRENCY: "Devises",
  OTHER: "Autres marchés",
};
const NOTHING: Trial = { kept: {} };
const px = (value: number) => value.toFixed(1);

export function createPrevoir(host: HTMLElement, connection: () => string) {
  let account: MarginAccount | null = null;
  let drawn = "";
  /** The crises are open to be changed. */
  let editing = false;
  const way = { market: "", stops: false, raised: false };
  /** The move chosen, in percent. */
  let move = 5;
  let course: MoveCourse | null = null;
  const moves = node("div");

  const trial = () => {
    const attempt = attemptOf(account!.id);
    return attempt.shown && isChanged(attempt) ? trialOf(attempt) : NOTHING;
  };
  const amount = (value: number) => money(value, account!.currency);
  const loss = (value: number) => (value < 0 && !estDiscret() ? "baisse" : "");
  const visible = () => host.dataset.view === "prevoir" && host.isConnected;

  function month(forecast: Forecast): HTMLElement {
    const { month: coming, capital, threshold } = forecast;
    if (!coming) {
      return section("Le mois qui vient, si tu ne touches à rien", node("p", "discret", "Il manque encore l'historique d'un de tes marchés."));
    }
    const { bands } = coming;
    const last = bands.length - 1;
    const parts: (Element | null)[] = [
      node("p", "aide", "1 000 mois fabriqués avec les vraies séances de l'année passée, remises dans le désordre."),
    ];
    if (!estDiscret()) {
      const high = Math.max(...bands.map((band) => band[4]));
      const low = Math.min(...bands.map((band) => band[0]), threshold === undefined ? Infinity : threshold * 0.8);
      const x = (day: number) => (day / last) * 900;
      const y = (value: number) => 8 + ((high - value) / Math.max(high - low, 1)) * 190;
      const area = (from: 0 | 1, to: 3 | 4, tone: string) =>
        `<polygon class="${tone}" points="${[
          ...bands.map((band, day) => `${px(x(day))},${px(y(band[from]))}`),
          ...bands.map((band, day) => `${px(x(day))},${px(y(band[to]))}`).reverse(),
        ].join(" ")}"/>`;
      const middle = bands.map((band, day) => `${px(x(day))},${px(y(band[2]))}`).join(" ");
      const line = threshold === undefined || threshold <= 0
        ? ""
        : `<line class="seuil" x1="0" x2="900" y1="${px(y(threshold))}" y2="${px(y(threshold))}"/><text class="seuil-nom" x="6" y="${px(y(threshold) - 6)}">Seuil de clôture</text>`;
      parts.push(
        drawing(900, 222, "Capital possible sur vingt séances", `${area(0, 4, "large")}${area(1, 3, "milieu")}<polyline class="capital" points="${middle}"/>${line}<text x="0" y="218">Aujourd'hui</text><text x="900" y="218" text-anchor="end">20 séances</text>`),
      );
    }
    const chance = (value: number) => (estDiscret() ? percent(0) : chanceText(value));
    const tiles = node("div", "chiffres-levier");
    if (coming.closing !== undefined) {
      tiles.append(figure("Seuil de clôture", chance(coming.closing), "chance de l'atteindre", !estDiscret() && coming.closing >= 1 ? "baisse" : ""));
    }
    const bad = bands[last]![0] - capital;
    tiles.append(
      figure("Plus rien de disponible", chance(coming.empty), "chance que ça arrive", !estDiscret() && coming.empty >= 5 ? "laiton" : ""),
      figure("Un mauvais mois", amount(bad), "1 mois sur 20 fait pire", loss(bad)),
    );
    parts.push(tiles, node("p", "discret", "Une estimation tirée d'une seule année, sans tes stops. Bande du milieu : la moitié des cas. Bande large : 9 cas sur 10."));
    return section("Le mois qui vient, si tu ne touches à rien", ...parts);
  }

  async function saveMove(field: HTMLInputElement, crisis: string, family: CrisisFamily, value: number | null): Promise<void> {
    try {
      await leverageCrisisSave(crisis, family, value);
      field.defaultValue = field.value;
      // Once the Tab key has reached the next field: redrawn before, it would be lost.
      await new Promise((done) => setTimeout(done));
      compute();
    } catch (error) {
      field.setCustomValidity("Pas enregistré : réessaie.");
      field.reportValidity();
      console.error(error);
    }
  }

  function crisisEditor(forecast: Forecast): HTMLElement {
    const box = node("details", "crises-modifier");
    box.open = editing;
    box.addEventListener("toggle", () => {
      editing = box.open;
    });
    const table = node("table", "donnees");
    const head = node("tr");
    head.append(node("th", "", "Mouvement, en %"), ...forecast.families.map((family) => node("th", "num", FAMILIES[family])));
    table.append(head);
    let changed = false;
    for (const crisis of forecast.crises) {
      const line = node("tr");
      line.append(node("td", "", CRISES[crisis.code][0]));
      for (const family of forecast.families) {
        const written = crisis.moves.find((other) => other.family === family)!;
        const field = node("input");
        field.inputMode = "decimal";
        field.maxLength = 8;
        field.setAttribute("aria-label", `${CRISES[crisis.code][0]}, ${FAMILIES[family]}, en pour cent`);
        field.value = write(written.percent).replace("-", "−");
        field.defaultValue = field.value;
        field.addEventListener("input", () => field.setCustomValidity(""));
        field.addEventListener("change", () => {
          const value = field.value.trim() === "" ? null : read(field.value);
          const low = family === "CURRENCY" ? 0 : -99.9;
          if (value !== null && !(value >= low && value <= 100)) {
            field.setCustomValidity(`Un nombre de ${write(low).replace("-", "−")} à 100. Vide : la valeur de départ.`);
            field.reportValidity();
            return;
          }
          void saveMove(field, crisis.code, family, value === written.start ? null : value);
        });
        const own = written.percent !== written.start;
        changed ||= own;
        const cell = node("td", "num");
        cell.append(field, node("small", "", own ? `départ : ${write(written.start).replace("-", "−")}` : written.real ? "vraie journée" : "hypothèse"));
        line.append(cell);
      }
      table.append(line);
    }
    const scroller = node("div", "defile");
    scroller.append(table);
    box.append(node("summary", "", "Modifier les crises"), scroller);
    if (forecast.families.includes("CURRENCY")) {
      box.append(node("p", "discret", "Une devise peut bondir dans les deux sens : son mouvement est toujours compté contre toi."));
    }
    if (changed) {
      const back = node("button", "lien", "Remettre les valeurs de départ");
      back.type = "button";
      back.addEventListener("click", () => {
        const own = forecast.crises.flatMap((crisis) =>
          crisis.moves.filter((other) => other.percent !== other.start).map((other) => leverageCrisisSave(crisis.code, other.family, null)),
        );
        Promise.all(own).catch(console.error).finally(compute);
      });
      box.append(back);
    }
    return box;
  }

  function crises(forecast: Forecast): HTMLElement {
    const table = node("table", "donnees");
    const head = node("tr");
    head.append(node("th", "", "Scénario"), node("th", "num", "Effet"), node("th", "num", "Capital après"), node("th", "num", "Ton compte"));
    table.append(head);
    for (const crisis of forecast.crises) {
      const [name, day] = CRISES[crisis.code];
      const [outcome, tone] = OUTCOMES[crisis.outcome];
      const title = node("td", "", name);
      title.append(node("small", "", day));
      const line = node("tr");
      line.append(
        title,
        node("td", `num ${loss(crisis.effect)}`.trim(), amount(crisis.effect)),
        node("td", "num", amount(crisis.capital)),
        estDiscret() ? node("td", "num", percent(0)) : node("td", `num ${tone}`, outcome),
      );
      table.append(line);
    }
    const scroller = node("div", "defile");
    scroller.append(table);
    return section(
      "Les jours de crise",
      scroller,
      node("p", "discret", "Le marché saute d'un coup : tes stops ne sont pas comptés, car ils seraient exécutés bien plus loin. Une partie des mouvements sont des hypothèses."),
      estDiscret() ? null : crisisEditor(forecast),
    );
  }

  function replay(forecast: Forecast): HTMLElement | null {
    const past = forecast.replay;
    if (!past) return null;
    const parts: Element[] = [
      node("p", "aide", "Chaque barre est une vraie séance passée. Les marchés qui montent et baissent ensemble sont donc pris en compte."),
    ];
    const share = (value: number) => (estDiscret() ? "" : `${one((value / forecast.capital) * 100)} % du capital`);
    if (!estDiscret()) {
      const most = Math.max(...past.days.map(Math.abs), 1e-9);
      const step = 900 / past.days.length;
      const bars = past.days
        .map((value, index) => {
          const height = Math.max(0.5, (Math.abs(value) / most) * 70);
          return `<rect class="${value <= past.edge ? "pire" : "seance"}" x="${px(index * step)}" y="${px(value > 0 ? 75 - height : 75)}" width="${px(step * 0.72)}" height="${px(height)}"/>`;
        })
        .join("");
      parts.push(drawing(900, 150, "Gain ou perte de chaque séance rejouée", `${bars}<line class="zero" x1="0" x2="900" y1="75" y2="75"/>`));
    }
    const tiles = node("div", "chiffres-levier");
    tiles.append(
      figure("Mauvaise journée", amount(-past.badDay), share(past.badDay), loss(-past.badDay)),
      figure("Pire journée", amount(-past.worstDay), share(past.worstDay), loss(-past.worstDay)),
    );
    parts.push(tiles, node("p", "discret", "Mauvaise journée : la moyenne des 5 % de séances les plus mauvaises, en rouge. Sans compter tes stops. Une journée pire que tout ce qui s'est produit sur un an reste possible."));
    return section("Tes positions rejouées sur un an", ...parts);
  }

  /** The drawing and the tiles for the move chosen; the slider stays the same one. */
  function drawMove(slider: HTMLInputElement, picture: HTMLElement, tiles: HTMLElement, words: HTMLElement): void {
    if (!course) return;
    const { max, points, capital, empty, closing } = course;
    const last = points.length - 1;
    move = Math.min(move, max);
    slider.max = String(max);
    slider.step = String(max / last);
    slider.value = String(move);
    const place = Math.round((move / max) * last);
    const [lost, margin] = points[place]!;
    if (estDiscret()) picture.replaceChildren();
    else {
      const x = (value: number) => (value / max) * 900;
      const high = Math.max(capital, ...points.map(([, held]) => held)) * 1.08;
      const low = Math.min(0, ...points.map(([gone]) => capital - gone));
      const y = (value: number) => 10 + ((high - value) / (high - low)) * 200;
      const curve = (value: (point: [number, number]) => number) =>
        points.map((point, index) => `${px((index / last) * 900)},${px(y(value(point)))}`).join(" ");
      const zone = (from: number | undefined, to: number, tone: string) =>
        from === undefined || from >= max || to <= from ? "" : `<rect class="${tone}" x="${px(x(from))}" y="10" width="${px(x(to) - x(from))}" height="200"/>`;
      picture.replaceChildren(
        drawing(
          900,
          234,
          "Capital et marge selon le mouvement des marchés",
          `${zone(empty, Math.min(closing ?? max, max), "zone-vide")}${zone(closing, max, "zone-cloture")}
           <polyline class="marge" points="${curve(([, held]) => held)}"/><polyline class="capital" points="${curve(([gone]) => capital - gone)}"/>
           <line class="repere" x1="${px(x(move))}" x2="${px(x(move))}" y1="10" y2="210"/><circle class="point" cx="${px(x(move))}" cy="${px(y(capital - lost))}" r="5"/>
           <text x="6" y="${px(y(capital) - 6)}">Capital</text><text x="6" y="${px(y(points[0]![1]) - 6)}">Marge</text>
           <text x="0" y="230">0 %</text><text x="450" y="230" text-anchor="middle">${one(max / 2)} %</text><text x="900" y="230" text-anchor="end">${nombre(max, 0)} %</text>`,
        ),
      );
    }
    const state = closing !== undefined && move >= closing
      ? ["Fermeture possible", "baisse"]
      : empty !== undefined && move >= empty
        ? ["Plus rien de disponible", "laiton"]
        : ["Le compte tient", "hausse"];
    const hidden = estDiscret();
    tiles.replaceChildren(
      figure("Mouvement contre toi", `${one(move)} %`),
      figure("Perte", amount(-lost), "", loss(-lost)),
      figure("Capital restant", amount(capital - lost)),
      figure("Disponible", amount(capital - lost - margin), hidden ? "" : state[0], hidden ? "" : state[1]),
    );
    const said: string[] = [];
    if (empty !== undefined) {
      said.push(empty === 0 ? "Tu n'as déjà plus de marge disponible." : `Dès ${one(empty)} %, tu n'as plus de marge disponible.`);
    }
    said.push(
      closing !== undefined
        ? `À ${one(closing)} %, ton courtier commencerait à fermer.`
        : way.stops
          ? "Le seuil de clôture n'est pas atteint : tes stops ferment avant."
          : "Le seuil de clôture n'est pas atteint.",
    );
    words.textContent = hidden ? "" : said.join(" ");
  }

  const readMoves = lastOnly(async () => {
    const asked = account;
    if (!asked) return;
    const read = await leverageMoves(connection(), asked.id, trial(), {
      market: way.market || null,
      stops: way.stops,
      raised: way.raised,
    });
    if (account?.id !== asked.id || !visible()) return;
    course = read;
    redrawMove();
  });
  let redrawMove = () => {};

  function moveSection(forecast: Forecast): HTMLElement {
    const market = node("select");
    if (!forecast.markets.some((other) => other.epic === way.market)) way.market = "";
    for (const other of [{ epic: "", name: "Tous en même temps" }, ...forecast.markets]) {
      const option = node("option", "", other.name);
      option.value = other.epic;
      market.append(option);
    }
    market.value = way.market;
    market.addEventListener("change", () => {
      way.market = market.value;
      readMoves();
    });
    const box = (text: string, key: "stops" | "raised") => {
      const input = node("input");
      input.type = "checkbox";
      input.checked = way[key];
      input.addEventListener("change", () => {
        way[key] = input.checked;
        readMoves();
      });
      const label = node("label");
      label.append(input, ` ${text}`);
      return label;
    };
    const choice = node("label", "", "Marché ");
    choice.append(market);
    const settings = node("div", "reglages-mouvement");
    settings.append(choice, box("Compter mes stops", "stops"), box("Marges relevées de moitié", "raised"));
    const slider = node("input");
    slider.type = "range";
    slider.min = "0";
    slider.setAttribute("aria-label", "Mouvement contre toi, en pour cent");
    const [picture, tiles, words] = [node("div"), node("div", "chiffres-levier"), node("p", "discret")];
    slider.addEventListener("input", () => {
      move = Number(slider.value);
      redrawMove();
    });
    redrawMove = () => drawMove(slider, picture, tiles, words);
    redrawMove();
    moves.replaceChildren(
      section(
        "Et si les marchés vont contre toi ?",
        settings,
        picture,
        slider,
        tiles,
        words,
        node("p", "discret", "Un stop non garanti peut être exécuté à un cours moins bon, surtout après une nuit ou un week-end."),
      ),
    );
    return moves;
  }

  function choice(): HTMLElement | null {
    const attempt = attemptOf(account!.id);
    if (!isChanged(attempt)) return null;
    const group = node("div", "segments");
    for (const [text, value] of [["Mes vraies positions", false], ["Mon essai de l'atelier", true]] as const) {
      const button = node("button", "", text);
      button.type = "button";
      button.setAttribute("aria-pressed", String(attempt.shown === value));
      button.addEventListener("click", () => {
        attempt.shown = value;
        course = null;
        compute();
      });
      group.append(button);
    }
    return group;
  }

  function draw(forecast: Forecast): void {
    const attempt = attemptOf(account!.id);
    const key = JSON.stringify([account!.id, forecast, attempt.shown, isChanged(attempt), estDiscret()]);
    if (key === drawn) return;
    const focused = document.activeElement;
    const field = focused instanceof HTMLInputElement && host.contains(focused) ? focused : null;
    if (field && field.type !== "range" && field.value !== field.defaultValue) {
      field.addEventListener("blur", () => setTimeout(compute), { once: true });
      return;
    }
    drawn = key;
    const top = choice();
    const parts = forecast.positions === 0
      ? [node("p", "discret", attempt.shown && isChanged(attempt) ? "Aucune position dans cet essai." : "Aucune position ouverte. Tu peux en essayer une dans l'atelier.")]
      : [month(forecast), crises(forecast), moveSection(forecast), replay(forecast)];
    host.replaceChildren(...[top, ...parts].filter((part) => part !== null));
    const label = field?.getAttribute("aria-label");
    if (label) [...host.querySelectorAll("input")].find((input) => input.getAttribute("aria-label") === label)?.focus();
  }

  const compute = lastOnly(async () => {
    const asked = account;
    if (!asked) return;
    try {
      const read = await leverageForecast(connection(), asked.id, trial());
      if (account?.id !== asked.id || !visible()) return;
      draw(read);
      if (read.positions > 0) readMoves();
    } catch (error) {
      if (account?.id !== asked.id || !visible()) return;
      drawn = "";
      host.replaceChildren(node("p", "erreur", "Impossible de prévoir pour le moment."));
      throw error;
    }
  });

  return {
    show(next: MarginAccount): void {
      if (account?.id !== next.id) course = null;
      account = next;
      if (host.childElementCount === 0) drawn = "";
      host.dataset.view = "prevoir";
      compute();
    },
  };
}
