import {
  newsFeed,
  openLink,
  settingsSet,
  type MarketNews,
  type NewsFeed,
  type NewsItem,
  type PositionNews,
  type PriceUpdate,
} from "../api";
import { dateFr, ilYa, parisDay, pct, sens } from "../format";

/** The setting of the core that turns the headlines on (`views/actualites.rs`). */
const ENABLED = "news.enabled";
const THEMES = ["Paris", "Wall Street", "Banques centrales", "Crypto"];

const report = (error: unknown) => console.error(error);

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

function showChange(element: HTMLElement, change: number | undefined): void {
  element.textContent = change === undefined ? "" : pct(change);
  element.className = `var-jour num ${change === undefined ? "" : sens(change)}`;
}

/** The view « Actualités »: the headlines on the positions and those of the markets. */
export function createActualitesView(onSheet: (isin: string) => void) {
  const find = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
  const intro = find("#actuIntro");
  const body = find("#actuCorps");
  const state = find("#actuEtat");
  const refresh = find<HTMLButtonElement>("#actuActualiser");
  const stop = find<HTMLButtonElement>("#actuDesactiver");
  const choice = find<HTMLSelectElement>("#actuTitre");
  const themes = find("#actuThemes");
  const positions = find("#actuPositions");
  const market = find("#actuMarches");

  let feed: NewsFeed | null = null;
  /** What each column is narrowed to; empty for everything. */
  let isin = "";
  let theme = "";
  let ticket = 0;

  /** Name and age, then title and source; titles and sources come from outside: text only. */
  function article(item: NewsItem, tag: HTMLElement): HTMLLIElement {
    const line = node("li");
    const link = node("a", "", item.title);
    const url = item.url;
    if (url) {
      link.href = url;
      link.addEventListener("click", (event) => {
        event.preventDefault();
        openLink(url).catch(report);
      });
    }
    const age = ilYa(item.ts, Math.floor(Date.now() / 1000));
    tag.append(node("span", "age", age));
    line.append(tag, link);
    if (item.source) line.append(node("div", "meta", item.source));
    return line;
  }

  /** Lines under a heading for each day, most recent first. */
  function byDay<T extends NewsItem>(
    host: HTMLElement,
    items: T[],
    tag: (item: T) => HTMLElement,
    nothing: string,
  ): void {
    if (!items.length) {
      host.replaceChildren(node("p", "vide", nothing));
      return;
    }
    const now = Math.floor(Date.now() / 1000);
    const today = parisDay(now);
    const yesterday = parisDay(now - 86_400);
    const days = new Map<string, T[]>();
    for (const item of items) {
      const day = parisDay(item.ts);
      days.set(day, [...(days.get(day) ?? []), item]);
    }
    host.replaceChildren(
      ...[...days].flatMap(([day, lines]) => {
        const name = day === today ? "Aujourd'hui" : day === yesterday ? "Hier" : dateFr(day);
        const list = node("ul", "actus");
        list.append(...lines.map((item) => article(item, tag(item))));
        return [node("h3", "", name), list];
      }),
    );
  }

  function positionTag(item: PositionNews): HTMLElement {
    const tag = node("div", "etiquette");
    const name = node("button", "titre-suivi", item.name);
    name.type = "button";
    name.title = "Ouvrir la fiche";
    name.addEventListener("click", () => onSheet(item.isin));
    const change = node("span");
    change.dataset.isin = item.isin;
    showChange(change, item.dayChangePct);
    tag.append(name, change);
    return tag;
  }

  function themeTag(item: MarketNews): HTMLElement {
    const tag = node("div", "etiquette");
    tag.append(node("span", "theme", item.theme));
    return tag;
  }

  function renderPositions(shown: NewsFeed): void {
    const names = new Map(shown.positions.map((item) => [item.isin, item.name]));
    if (!names.has(isin)) isin = "";
    choice.replaceChildren(
      new Option("Tous mes titres", ""),
      ...[...names]
        .sort((a, b) => a[1].localeCompare(b[1], "fr"))
        .map(([value, name]) => new Option(name, value)),
    );
    choice.value = isin;
    byDay(
      positions,
      shown.positions.filter((item) => !isin || item.isin === isin),
      positionTag,
      shown.followed
        ? shown.refreshing
          ? "Recherche en cours…"
          : "Aucune actualité sur tes titres ces sept derniers jours."
        : "Aucune action ni crypto en portefeuille.",
    );
    find("#actuNote").textContent = shown.leftOut
      ? "Les ETF et les fonds ne sont pas recherchés : la presse n'écrit pas sur leur nom."
      : "";
  }

  function renderMarket(shown: NewsFeed): void {
    themes.replaceChildren(
      ...["", ...THEMES].map((value) => {
        const button = node("button", "", value || "Tout");
        button.type = "button";
        button.setAttribute("aria-pressed", String(value === theme));
        button.addEventListener("click", () => {
          theme = value;
          renderMarket(shown);
        });
        return button;
      }),
    );
    byDay(
      market,
      shown.market.filter((item) => !theme || item.theme === theme),
      themeTag,
      shown.refreshing ? "Recherche en cours…" : "Aucune actualité à afficher.",
    );
  }

  function render(): void {
    if (!feed) return;
    const on = feed.enabled;
    intro.hidden = on;
    body.hidden = !on;
    refresh.hidden = !on;
    stop.hidden = !on;
    refresh.disabled = feed.refreshing;
    if (!on) {
      state.textContent = "";
      return;
    }
    state.textContent = feed.refreshing
      ? "Recherche en cours…"
      : feed.updatedAt
        ? `Mis à jour : ${ilYa(feed.updatedAt, Math.floor(Date.now() / 1000)).toLowerCase()}`
        : "Rien n'a pu être lu : vérifie ta connexion, puis clique sur Actualiser.";
    renderPositions(feed);
    renderMarket(feed);
  }

  /** Reads what is kept; the core asks again for what is old, or everything with `force`. */
  async function load(force = false): Promise<void> {
    ticket += 1;
    const mine = ticket;
    const value = await newsFeed(force);
    if (mine !== ticket) return;
    feed = value;
    render();
  }

  async function enable(on: boolean): Promise<void> {
    await settingsSet(ENABLED, on ? "1" : "0");
    await load();
  }

  find("#actuActiver").addEventListener("click", () => void enable(true).catch(report));
  stop.addEventListener("click", () => void enable(false).catch(report));
  refresh.addEventListener("click", () => void load(true).catch(report));
  choice.addEventListener("change", () => {
    isin = choice.value;
    if (feed) renderPositions(feed);
  });

  return {
    load,
    /** Live prices: only the changes of the day follow them. */
    prices(updates: PriceUpdate[]): void {
      for (const update of updates) {
        for (const item of feed?.positions ?? []) {
          if (item.isin === update.isin) item.dayChangePct = update.dayChangePct;
        }
        positions
          .querySelectorAll<HTMLElement>(`[data-isin="${CSS.escape(update.isin)}"]`)
          .forEach((element) => showChange(element, update.dayChangePct));
      }
    },
  };
}
