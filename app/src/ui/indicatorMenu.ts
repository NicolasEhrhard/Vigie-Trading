import { newIndicator, offered, settings } from "../indicatorCatalog";
import type { Indicator } from "../state";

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

/** Without accents nor capitals, so that « ecart » finds « Écart-type ». */
const plain = (text: string) => text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();

/** The list of every indicator, with its search. It stays open to add several. */
export function createIndicatorMenu(
  current: () => Indicator[],
  add: (indicator: Indicator) => void,
  show: (id: string) => void,
  /** Whether it makes sense for the instrument on screen. */
  fits: (indicator: Indicator) => boolean,
) {
  const background = node("div", "dialogue-fond");
  const dialog = node("div", "dialogue liste-indicateurs");
  dialog.setAttribute("role", "dialog");
  dialog.setAttribute("aria-modal", "true");
  dialog.setAttribute("aria-label", "Indicateurs");
  const header = node("header");
  const cross = node("button", "fermer", "×");
  cross.type = "button";
  cross.setAttribute("aria-label", "Fermer");
  header.append(node("h2", "", "Indicateurs"), cross);
  const input = node("input");
  input.type = "search";
  input.placeholder = "Chercher";
  input.setAttribute("aria-label", "Chercher un indicateur");
  const list = node("ul");
  const none = node("p", "discret", "Aucun indicateur de ce nom.");
  dialog.append(header, input, list, none);
  background.appendChild(dialog);
  document.body.appendChild(background);

  let choice = 0;
  let rows: HTMLButtonElement[] = [];

  const isOpen = () => background.dataset.ouvert === "true";
  const close = () => {
    background.dataset.ouvert = "false";
  };

  /** One more of this kind, unless a hidden one only waits to be shown. */
  function choose(kind: string): void {
    const same = current().filter((indicator) => indicator.kind === kind);
    const created = newIndicator(kind, current());
    // Hidden and untouched settings: showing it is what is asked for.
    const waiting = same.find(
      (other) => other.hidden && String(settings(other)) === String(settings(created)),
    );
    if (waiting) show(waiting.id);
    // Only the computed ones can be there twice, with other settings.
    else if (!same.length || settings(created).length) add(created);
    render();
  }

  function mark(): void {
    rows.forEach((row, index) => row.classList.toggle("actif", index === choice));
  }

  function render(): void {
    const words = plain(input.value).split(/\s+/).filter(Boolean);
    // The names that start with what is typed come first, so that Enter takes the expected one.
    const starts = (name: string) => Number(plain(name).startsWith(words.join(" ")));
    const found = offered()
      .filter(
        (entry) =>
          fits({ id: "", kind: entry.kind }) &&
          words.every((word) => plain(entry.words).includes(word)),
      )
      .sort((a, b) => starts(b.name) - starts(a.name));
    choice = Math.min(choice, Math.max(0, found.length - 1));
    rows = found.map(({ kind, name }, index) => {
      const row = node("button");
      row.type = "button";
      const count = current().filter((indicator) => indicator.kind === kind).length;
      row.append(
        node("span", "", name),
        node("span", "ajoutes", count > 1 ? `Ajouté ×${count}` : count ? "Ajouté" : ""),
      );
      row.addEventListener("click", () => {
        choice = index;
        choose(kind);
      });
      return row;
    });
    const scroll = list.scrollTop;
    list.replaceChildren(
      ...rows.map((row) => {
        const item = node("li");
        item.appendChild(row);
        return item;
      }),
    );
    list.scrollTop = scroll;
    none.hidden = rows.length > 0;
    mark();
  }

  input.addEventListener("input", () => {
    choice = 0;
    render();
    list.scrollTop = 0;
  });
  cross.addEventListener("click", close);
  background.addEventListener("click", (event) => {
    if (event.target === background) close();
  });
  // Registered before the keys of the application, which must not act behind the list.
  document.addEventListener(
    "keydown",
    (event) => {
      if (!isOpen() || event.ctrlKey || event.metaKey) return;
      event.stopImmediatePropagation();
      if (event.key === "Escape") {
        event.preventDefault();
        close();
      } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const next = choice + (event.key === "ArrowDown" ? 1 : -1);
        choice = Math.max(0, Math.min(rows.length - 1, next));
        mark();
        rows[choice]?.scrollIntoView({ block: "nearest" });
      } else if (event.key === "Enter" && event.target === input) {
        event.preventDefault();
        rows[choice]?.click();
      }
    },
    true,
  );

  return {
    close,
    open(): void {
      background.dataset.ouvert = "true";
      input.value = "";
      choice = 0;
      render();
      list.scrollTop = 0;
      input.focus();
    },
  };
}
