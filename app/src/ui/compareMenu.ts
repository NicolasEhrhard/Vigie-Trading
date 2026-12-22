import { search, type SearchHit } from "../api";
import { marketName } from "../marche";
import type { Comparison } from "../state";

/** The keys are those of the core (`views/bilan.rs`). */
const INDICES: Comparison[] = [
  { target: "MSCI_WORLD", name: "MSCI World" },
  { target: "SP500", name: "S&P 500" },
  { target: "CAC40", name: "CAC 40 (sans dividendes)" },
];
const TYPING_DELAY_MS = 250;
const SHOWN = 8;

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

/** « Comparer » : the three indices, or any instrument of the search of Trade Republic. */
export function createCompareMenu(choose: (comparison: Comparison) => void) {
  // The class of the indicator menu also tells the keyboard that a menu is open.
  const menu = node("div", "menu-indicateurs menu-comparer");
  menu.hidden = true;
  const input = node("input");
  input.type = "search";
  input.placeholder = "Autre ETF, action…";
  input.setAttribute("aria-label", "Chercher un titre à comparer");
  const results = node("div", "resultats");
  let timer: number | undefined;
  // Only the answer to the latest query is shown.
  let request = 0;
  let hits: SearchHit[] = [];

  function close(): void {
    menu.hidden = true;
    window.clearTimeout(timer);
    request++;
  }

  function entry(label: string, detail: string, comparison: Comparison): HTMLButtonElement {
    const button = node("button");
    button.type = "button";
    button.append(label);
    if (detail) button.append(node("span", "meta", detail));
    button.addEventListener("click", () => {
      close();
      choose(comparison);
    });
    return button;
  }

  const pick = (hit: SearchHit) => ({ target: hit.isin, name: hit.name });

  async function run(): Promise<void> {
    const query = input.value.trim();
    const ticket = ++request;
    if (!query) {
      hits = [];
      results.replaceChildren();
      return;
    }
    try {
      const answer = await search(query);
      if (ticket !== request) return;
      hits = answer.hits.slice(0, SHOWN);
      results.replaceChildren(
        ...(answer.limited
          ? [
              node(
                "p",
                "discret",
                `Recherche limitée aux titres déjà connus : ${marketName() || "la source du marché"} n'est pas connecté.`,
              ),
            ]
          : []),
        ...hits.map((hit) =>
          entry(hit.name, [hit.isin, hit.exchangeLabel].filter(Boolean).join(" · "), pick(hit)),
        ),
      );
      if (!hits.length) results.append(node("p", "discret", "Aucun titre de ce nom."));
    } catch (error) {
      // Recorded by the core, and shown by the status indicator.
      console.error(error);
      if (ticket !== request) return;
      hits = [];
      results.replaceChildren(
        node("p", "discret", `La recherche a besoin de la connexion à ${marketName() || "Trade Republic"}.`),
      );
    }
  }

  input.addEventListener("input", () => {
    window.clearTimeout(timer);
    // What was found for the previous text is no longer offered to the Enter key.
    hits = [];
    timer = window.setTimeout(() => void run(), TYPING_DELAY_MS);
  });
  input.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || !hits.length) return;
    event.preventDefault();
    close();
    choose(pick(hits[0]));
  });

  menu.append(...INDICES.map((index) => entry(index.name, "", index)), input, results);
  document.body.appendChild(menu);

  document.addEventListener("click", (event) => {
    if (!menu.hidden && !menu.contains(event.target as Node)) close();
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !menu.hidden) close();
  });

  return {
    close,
    toggle(anchor: HTMLElement): void {
      if (!menu.hidden) {
        close();
        return;
      }
      input.value = "";
      hits = [];
      results.replaceChildren();
      menu.hidden = false;
      const box = anchor.getBoundingClientRect();
      menu.style.left = `${Math.max(8, Math.min(box.left, innerWidth - menu.offsetWidth - 8))}px`;
      menu.style.top = `${box.bottom + 4}px`;
      input.focus();
    },
  };
}
