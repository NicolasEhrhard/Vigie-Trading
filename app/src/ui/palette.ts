import { search, watchlistAdd, type PriceUpdate, type SearchHit } from "../api";
import { nombre, nomCompte, pct, sens } from "../format";
import { delayedPrices, listCanChange, marketLive, marketName } from "../marche";
import { isMod } from "../platform";

const TYPING_DELAY_MS = 250;
const nothing = () =>
  delayedPrices()
    ? "Aucune action ni aucun ETF de ce nom."
    : `Aucun titre de ce nom n'est disponible chez ${marketName() || "Trade Republic"}.`;
const NOTHING_KNOWN = "Aucun titre de ce nom parmi ceux que Vigie connaît.";

/** What the search without a source of the market says first. */
function limitedNote(): string {
  if (delayedPrices()) return "Recherche limitée aux titres déjà connus : TradingView n'a pas répondu.";
  const who = marketName() || "La source du marché";
  return `Recherche limitée aux titres déjà connus : ${who} n'est pas connecté.`;
}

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

/** Search of a title (Ctrl K): among those of Trade Republic, or of the whole market. */
export function createPalette(
  onOpen: (isin: string) => void,
  onAlerts: () => void,
  onGoals: () => void,
  onConnections: () => void,
  onScreener: () => void,
  /** Whether the broker open has this page. */
  offers: (page: "projection" | "screener") => boolean,
) {
  const background = document.querySelector<HTMLElement>("#palette")!;
  const input = document.querySelector<HTMLInputElement>("#saisie")!;
  const results = document.querySelector<HTMLUListElement>("#resultats")!;
  let hits: SearchHit[] = [];
  /** The hits come from the instruments already known, not from the source of the market. */
  let limited = false;
  let choice = 0;
  let timer: number | undefined;
  // Only the answer to the latest query is shown.
  let request = 0;

  const isOpen = () => background.dataset.ouvert === "true";

  function entry(hit: SearchHit, index: number): HTMLLIElement {
    const button = node("button", index === choice ? "actif" : "");
    button.type = "button";
    const names = node("span", "", hit.name);
    const meta = node("div", "meta");
    meta.append(node("span", "", hit.isin.startsWith("XF000") ? "Crypto-monnaie" : hit.isin));
    if (hit.exchangeLabel) meta.append(node("span", "", hit.exchangeLabel));
    if (hit.peaEligible) meta.append(node("span", "badge pea", "Éligible PEA"));
    if (hit.heldIn) meta.append(node("span", "badge", `Dans mon ${nomCompte(hit.heldIn)}`));
    names.appendChild(meta);
    const quote = node("span", "num cotation", hit.price === undefined ? "" : nombre(hit.price));
    if (hit.dayChangePct !== undefined) {
      quote.appendChild(node("div", sens(hit.dayChangePct), pct(hit.dayChangePct)));
    }
    button.append(names, quote);
    button.addEventListener("click", () => select(index));
    const line = node("li");
    line.appendChild(button);
    return line;
  }

  const COMMANDS = [
    { name: "Alertes", hint: "Mes alertes", run: onAlerts },
    { name: "Projection", hint: "Versements, retraits et rendement moyen", run: onGoals },
    { name: "Courtiers", hint: "Connecter un courtier", run: onConnections },
    { name: "Screener", hint: "Classer les sociétés selon ce qui compte pour toi", run: onScreener },
  ];
  /** A command is offered above the instruments when the start of its name is typed. */
  const command = () => {
    const query = input.value.trim().toLowerCase();
    if (query.length < 3) return undefined;
    return COMMANDS.find(
      ({ name, run }) =>
        name.toLowerCase().startsWith(query) &&
        (run !== onScreener || offers("screener")) &&
        (run !== onGoals || offers("projection")),
    );
  };
  /** Rows taken by the command, above the instruments. */
  const above = () => (command() ? 1 : 0);
  const rows = () => hits.length + above();

  function commandEntry({ name, hint }: (typeof COMMANDS)[number]): HTMLLIElement {
    const button = node("button", choice === 0 ? "actif" : "");
    button.type = "button";
    button.append(node("span", "", name), node("span", "discret", hint));
    button.addEventListener("click", (event) => {
      // The click would otherwise reach the panel just opened and close it.
      event.stopPropagation();
      select(0);
    });
    const line = node("li");
    line.appendChild(button);
    return line;
  }

  function render(): void {
    const offered = command();
    const first = above();
    results.replaceChildren(
      ...(offered ? [commandEntry(offered)] : []),
      ...(limited ? [node("li", "discret limite", limitedNote())] : []),
      ...hits.map((hit, index) => entry(hit, index + first)),
    );
    results.querySelector(".actif")?.scrollIntoView({ block: "nearest" });
  }

  async function run(): Promise<void> {
    const query = input.value.trim();
    const ticket = ++request;
    let found: SearchHit[] = [];
    let answered = false;
    let narrowed = false;
    if (query) {
      try {
        const answer = await search(query);
        found = answer.hits;
        narrowed = answer.limited;
        answered = true;
      } catch (error) {
        // Recorded by the core, and shown by the status indicator.
        console.error(error);
      }
    }
    if (ticket !== request) return;
    hits = found;
    limited = narrowed;
    choice = 0;
    render();
    if (answered && !rows()) {
      results.appendChild(node("li", "discret aucun", narrowed ? NOTHING_KNOWN : nothing()));
    }
  }

  function close(): void {
    background.dataset.ouvert = "false";
    window.clearTimeout(timer);
    request++;
  }

  const hitAt = (index: number) => hits[index - above()];

  function select(index: number): void {
    const offered = command();
    if (index === 0 && offered) {
      close();
      offered.run();
      return;
    }
    const hit = hitAt(index);
    if (!hit) return;
    close();
    onOpen(hit.isin);
  }

  async function follow(index: number): Promise<void> {
    const hit = hitAt(index);
    // Following needs a list that can change.
    if (!hit || !listCanChange()) return;
    await watchlistAdd(hit.isin);
    close();
  }

  input.addEventListener("input", () => {
    window.clearTimeout(timer);
    timer = window.setTimeout(() => void run(), TYPING_DELAY_MS);
    // The entry of a command does not wait for the search.
    hits = [];
    limited = false;
    choice = 0;
    render();
  });
  background.addEventListener("click", (event) => {
    if (event.target === background) close();
  });

  return {
    isOpen,
    /** Opens empty, or already searching for `query`. */
    open(query = ""): void {
      background.dataset.ouvert = "true";
      background.querySelector(".pied span")!.textContent = delayedPrices()
        ? "Actions et ETF de toutes les places, cherchés chez TradingView."
        : marketLive()
          ? `Seuls les titres disponibles chez ${marketName()} apparaissent.`
          : "Seuls les titres déjà connus de Vigie apparaissent.";
      input.value = query;
      hits = [];
      limited = false;
      choice = 0;
      render();
      input.focus();
      if (query) run().catch((error) => console.error(error));
    },
    /** Keys while the search is open. */
    key(event: KeyboardEvent): void {
      if (event.key === "Escape") {
        event.preventDefault();
        close();
      } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const next = choice + (event.key === "ArrowDown" ? 1 : -1);
        choice = Math.max(0, Math.min(rows() - 1, next));
        render();
      } else if (event.key === "Enter") {
        event.preventDefault();
        if (isMod(event)) follow(choice).catch((error) => console.error(error));
        else select(choice);
      }
    },
    prices(updates: PriceUpdate[]): void {
      if (!isOpen()) return;
      let changed = false;
      for (const update of updates) {
        for (const hit of hits.filter((other) => other.isin === update.isin)) {
          hit.price = update.price;
          hit.dayChangePct = update.dayChangePct;
          changed = true;
        }
      }
      if (changed) render();
    },
  };
}
