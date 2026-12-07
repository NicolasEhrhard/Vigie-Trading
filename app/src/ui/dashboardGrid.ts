// A page of dashboards: a grid of tiles the user fills, sizes and orders, from a template or from
// a blank page, under a name of their own. What the tiles show is given by the page that uses it.
import { remember, state, PAGE_MODES, type Dashboards, type PageMode, type Tile } from "../state";
import { node } from "./bilanView";
import { hideTip } from "./dashboardParts";

const ROW_GAP = 12;
const MOST_ROWS = 5;

export interface Mounted<D> {
  draw: (data: D) => void;
  destroy?: () => void;
}

export interface GridContext {
  /** A choice made inside a tile: saved, and the tile drawn again. */
  tileChanged: () => void;
  /** A choice that changes what is asked to the core. */
  reload: () => void;
}

export interface GridWidget<D, C> {
  title: string | ((year: number) => string);
  help: string;
  /** Size of a new tile. */
  w: number;
  h: number;
  /** What it needs beyond the data every tile gets. */
  needs?: string;
  /** Made of an element that exists once. */
  once?: boolean;
  mount: (body: HTMLElement, tile: Tile, context: C) => Mounted<D>;
}

export interface Template {
  name: string;
  tiles: Tile[];
}

export const tile = (widget: string | undefined, w: number, h: number, axis?: Tile["axis"]): Tile => ({ widget, w, h, axis });

/** The blank page: only a starting point of « Nouveau dashboard ». */
const BLANK: Tile[] = [
  tile(undefined, 1, 1), tile(undefined, 1, 1), tile(undefined, 1, 1), tile(undefined, 1, 1),
  tile(undefined, 3, 3), tile(undefined, 1, 3), tile(undefined, 2, 2), tile(undefined, 2, 2),
];

const copy = (tiles: Tile[]) => tiles.map((entry) => ({ ...entry }));

export function button(className: string, text: string, label: string, action: (event: MouseEvent) => void): HTMLButtonElement {
  const created = node("button", className, text);
  created.type = "button";
  if (label !== text) {
    created.title = label;
    created.setAttribute("aria-label", label);
  }
  created.addEventListener("click", action);
  return created;
}

export interface GridOptions<D, C extends GridContext> {
  /** Where the dashboards are built. */
  host: HTMLElement;
  /** The saved dashboards of this page. */
  saved: () => Dashboards;
  save: () => void;
  /** The first one is shown when nothing else is. */
  templates: Record<string, Template>;
  widgets: Record<string, GridWidget<D, C>>;
  /** What the page adds to the context of the grid. */
  context: Omit<C, keyof GridContext>;
  data: () => D | null;
  /** The year the titles are written with. */
  year: () => number;
  /** The choices of the page, on the left of the actions. */
  filters: HTMLElement[];
  renderFilters: () => void;
  /** Shown above the tiles, whatever they are. */
  notices?: HTMLElement[];
  /** Asks the core again, after the tiles changed. */
  reload: () => void;
  /** The tiles were just built. */
  rendered?: () => void;
}

export function createGrid<D, C extends GridContext>(options: GridOptions<D, C>) {
  const { host, saved, save, templates, widgets } = options;
  const scroller = host.closest<HTMLElement>(".page-vue")!;
  const fallback = Object.keys(templates)[0];

  const models = node("div", "segments");
  const own = node("div", "segments");
  const reset = button("bouton", "Réinitialiser ce modèle", "Réinitialiser ce modèle", () => {
    delete saved().layouts[saved().current];
    changed();
  });
  const rename = button("bouton", "Renommer", "Renommer", () => renameDashboard());
  const remove = button("bouton", "Supprimer", "Supprimer", () => removeDashboard());
  const edit = button("bouton", "Personnaliser", "Personnaliser", () => {
    editing = !editing;
    render();
  });
  const grid = node("div", "tb-grille");
  const hint = node(
    "p",
    "tb-aide",
    "Glisse une tuile par son titre pour la déplacer, tire le coin doré pour changer sa taille, ✕ pour la retirer.",
  );

  function line(label: string, ...content: Node[]): HTMLElement {
    const result = node("div", "tb-rang");
    result.append(node("span", "lib", label), ...content);
    return result;
  }
  const actions = node("div", "droite");
  actions.append(
    reset,
    rename,
    remove,
    button("bouton", "+ Ajouter une tuile", "+ Ajouter une tuile", () => openCatalogue()),
    edit,
  );
  const tools = node("div", "tb-rang");
  tools.append(...options.filters, actions);
  host.append(
    line("Modèles", models),
    line("Mes dashboards", own, button("bouton principal", "+ Nouveau dashboard", "+ Nouveau dashboard", () => createDashboard())),
    tools,
    ...(options.notices ?? []),
    hint,
    grid,
  );

  let editing = false;
  let active = false;
  let mounted: { widget: GridWidget<D, C>; view: Mounted<D>; heading: HTMLElement }[] = [];
  let menu: HTMLElement | null = null;
  let dialog: HTMLElement | null = null;

  const mine = () => saved().own.find((item) => item.id === saved().current);
  /** The tiles of a dashboard as they are now, changed or not. */
  const tilesOf = (id: string): Tile[] =>
    saved().layouts[id] ?? templates[id]?.tiles ?? (id === "vierge" ? BLANK : []);
  /** The tiles shown, ready to be changed. */
  function tiles(): Tile[] {
    const { current, layouts } = saved();
    return (layouts[current] ??= copy(tilesOf(current)));
  }
  const shows = (need: string) =>
    tilesOf(saved().current).some((entry) => entry.widget && widgets[entry.widget]?.needs === need);

  /** After a change of the tiles: saved, drawn, and what the new ones need asked. */
  function changed(): void {
    save();
    render();
    options.reload();
  }

  function draw(): void {
    hideTip();
    const data = options.data();
    if (!data) return;
    for (const { widget, view, heading } of mounted) {
      if (typeof widget.title === "function") heading.textContent = widget.title(options.year());
      view.draw(data);
    }
    renderTools();
  }

  // ---- The grid ----

  function renderTools(): void {
    const { current, layouts } = saved();
    const tab = (id: string, name: string) => {
      const result = button("", name, name, () => {
        if (saved().current === id) return;
        saved().current = id;
        changed();
      });
      result.setAttribute("aria-pressed", String(id === current));
      return result;
    };
    models.replaceChildren(...Object.entries(templates).map(([id, entry]) => tab(id, entry.name)));
    own.replaceChildren(...saved().own.map((item) => tab(item.id, item.name)));
    own.hidden = !saved().own.length;
    options.renderFilters();
    reset.hidden = !!mine() || !layouts[current];
    rename.hidden = remove.hidden = !mine();
    edit.textContent = editing ? "Terminer" : "Personnaliser";
    edit.setAttribute("aria-pressed", String(editing));
    hint.hidden = !editing;
  }

  function unmount(): void {
    for (const { view } of mounted) view.destroy?.();
    mounted = [];
    hideTip();
    closeMenu();
  }

  /** Builds the tiles again; the data stays. */
  function render(): void {
    if (!active) return;
    const top = scroller.scrollTop;
    unmount();
    // A template that was removed, or a damaged setting.
    if (!templates[saved().current] && !mine()) saved().current = fallback;
    grid.classList.toggle("edition", editing);
    const list = tilesOf(saved().current);
    grid.replaceChildren(...list.map(buildTile));
    if (!list.length) {
      const add = button("tb-ajouter", "", "Ajouter une première tuile", () => openCatalogue());
      add.append(node("b", "", "+"), node("span", "", "Ajouter une première tuile"));
      const box = node("div", "tb-sans-tuile");
      box.appendChild(add);
      grid.appendChild(box);
    }
    options.rendered?.();
    renderTools();
    draw();
    scroller.scrollTop = top;
  }

  function place(section: HTMLElement, entry: Tile): void {
    section.dataset.w = String(entry.w);
    section.dataset.h = String(entry.h);
    section.style.gridColumn = `span ${entry.w}`;
    section.style.gridRow = `span ${entry.h}`;
  }

  function buildTile(entry: Tile, index: number): HTMLElement {
    const widget = entry.widget ? widgets[entry.widget] : undefined;
    const section = node("section", widget ? "tb-tuile" : "tb-tuile vide");
    section.dataset.index = String(index);
    place(section, entry);
    const cross = button("tb-rond tb-retirer", "✕", "Retirer la tuile", () => removeTile(index));
    const corner = node("span", "tb-taille");
    corner.addEventListener("pointerdown", (event) => resize(event, index, section));

    if (!widget) {
      const add = button("tb-ajouter", "", "Choisir le contenu de cette tuile", () => openCatalogue(index));
      add.append(node("b", "", "+"), node("span", "", "Ajouter"));
      section.append(add, cross, corner);
      return section;
    }
    const heading = node("h2", "", typeof widget.title === "function" ? "" : widget.title);
    const settings = button("tb-rond tb-reglages", "⋯", "Réglages de la tuile", () => openMenu(settings, index));
    const head = node("header");
    head.append(node("span", "tb-poignee", "⋮⋮"), heading, settings, cross);
    head.addEventListener("pointerdown", (event) => move(event, index, section));
    const body = node("div", "tb-corps");
    section.append(head, body, corner);
    // A copy, so that a template stays untouched: a choice made inside the tile is written to the
    // saved one below.
    const shownTile = { ...entry };
    const view = widget.mount(body, shownTile, {
      ...options.context,
      reload: options.reload,
      tileChanged: () => {
        tiles()[index].axis = shownTile.axis;
        save();
        draw();
      },
    } as C);
    mounted.push({ widget, view, heading });
    return section;
  }

  function removeTile(index: number): void {
    tiles().splice(index, 1);
    changed();
  }

  function moveTile(from: number, to: number): void {
    const list = tiles();
    if (to < 0 || to >= list.length || to === from) return;
    const [taken] = list.splice(from, 1);
    list.splice(to, 0, taken);
    changed();
  }

  /** Follows the pointer until it is let go. */
  function follow(onMove: (event: PointerEvent) => void, onEnd: (event: PointerEvent) => void): void {
    const end = (event: PointerEvent) => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      onEnd(event);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
  }

  // By pointer events: the window of Tauri keeps the native drag and drop for itself.
  function move(start: PointerEvent, index: number, section: HTMLElement): void {
    if (!editing || start.button !== 0 || (start.target as Element).closest("button")) return;
    start.preventDefault();
    let target: HTMLElement | null = null;
    section.classList.add("glisse");
    follow(
      (event) => {
        target?.classList.remove("cible");
        const found = document.elementFromPoint(event.clientX, event.clientY)?.closest<HTMLElement>(".tb-tuile");
        target = found && found !== section ? found : null;
        target?.classList.add("cible");
        const box = scroller.getBoundingClientRect();
        if (event.clientY > box.bottom - 50) scroller.scrollTop += 14;
        else if (event.clientY < box.top + 50) scroller.scrollTop -= 14;
      },
      (event) => {
        section.classList.remove("glisse");
        target?.classList.remove("cible");
        if (target && event.type === "pointerup") moveTile(index, Number(target.dataset.index));
      },
    );
  }

  /** By the corner, one column or row at a time. */
  function resize(start: PointerEvent, index: number, section: HTMLElement): void {
    start.preventDefault();
    const style = getComputedStyle(grid);
    const columns = style.gridTemplateColumns.split(" ").length;
    const stepX = parseFloat(style.gridTemplateColumns) + ROW_GAP;
    const stepY = parseFloat(style.gridAutoRows) + ROW_GAP;
    const box = section.getBoundingClientRect();
    const size = { ...tilesOf(saved().current)[index] };
    follow(
      (event) => {
        size.w = Math.max(1, Math.min(columns, Math.round((event.clientX - box.left) / stepX)));
        size.h = Math.max(1, Math.min(MOST_ROWS, Math.round((event.clientY - box.top) / stepY)));
        place(section, size);
      },
      () => {
        Object.assign(tiles()[index], { w: size.w, h: size.h });
        changed();
      },
    );
  }

  // ---- The menu of a tile ----

  function closeMenu(): boolean {
    const open = menu !== null;
    menu?.remove();
    menu = null;
    return open;
  }

  function openMenu(anchor: HTMLElement, index: number): void {
    closeMenu();
    const entry = tilesOf(saved().current)[index];
    const sizes = (label: string, key: "w" | "h", most: number) => {
      const group = node("div", "segments");
      for (let value = 1; value <= most; value++) {
        const choice = button("", String(value), `${label} : ${value}`, () => {
          tiles()[index][key] = value;
          changed();
          const again = grid.children[index]?.querySelector<HTMLElement>(".tb-reglages");
          if (again) openMenu(again, index);
        });
        choice.setAttribute("aria-pressed", String(entry[key] === value));
        group.appendChild(choice);
      }
      const result = node("div", "tb-choix-taille");
      result.append(node("span", "", label), group);
      return result;
    };
    const order = node("div", "tb-ordre");
    order.append(
      button("bouton", "← Avant", "← Avant", () => moveTile(index, index - 1)),
      button("bouton", "Après →", "Après →", () => moveTile(index, index + 1)),
    );
    const panel = node("div", "tb-menu");
    panel.append(
      button("bouton principal", "Changer le contenu", "Changer le contenu", () => {
        closeMenu();
        openCatalogue(index);
      }),
      sizes("Largeur", "w", 4),
      sizes("Hauteur", "h", MOST_ROWS),
      order,
      button("bouton", "Retirer la tuile", "Retirer la tuile", () => removeTile(index)),
    );
    document.body.appendChild(panel);
    const box = anchor.getBoundingClientRect();
    panel.style.left = `${Math.max(8, box.right - panel.offsetWidth)}px`;
    panel.style.top = `${Math.max(8, Math.min(box.bottom + 4, window.innerHeight - panel.offsetHeight - 8))}px`;
    menu = panel;
  }

  document.addEventListener("pointerdown", (event) => {
    const target = event.target as Element;
    if (menu && !menu.contains(target) && !target.closest(".tb-reglages")) closeMenu();
  });

  // ---- Dialogs ----

  function closeDialog(): boolean {
    const open = dialog !== null;
    dialog?.remove();
    dialog = null;
    return open;
  }

  function openDialog(title: string, content: HTMLElement, className = ""): void {
    closeDialog();
    closeMenu();
    const box = node("div", `dialogue ${className}`);
    box.setAttribute("role", "dialog");
    box.setAttribute("aria-label", title);
    const head = node("header", "tb-dialogue-tete");
    head.append(node("h2", "", title), button("tb-rond", "✕", "Fermer", () => closeDialog()));
    box.append(head, content);
    const back = node("div", "dialogue-fond");
    back.dataset.ouvert = "true";
    back.appendChild(box);
    back.addEventListener("click", (event) => {
      if (event.target === back) closeDialog();
    });
    document.body.appendChild(back);
    dialog = back;
  }

  /** Fills the tile at `index`, or adds one at the end. */
  function openCatalogue(index?: number): void {
    const present = new Set(tilesOf(saved().current).map((entry) => entry.widget));
    const catalogue = node("div", "tb-catalogue");
    catalogue.append(
      ...Object.entries(widgets).map(([key, widget]) => {
        const name = typeof widget.title === "function" ? widget.title(options.year()) : widget.title;
        const choice = button("", "", name, () => {
          const list = tiles();
          if (index === undefined) list.push({ widget: key, w: widget.w, h: widget.h });
          else list[index].widget = key;
          closeDialog();
          changed();
          if (index === undefined) grid.lastElementChild?.scrollIntoView({ block: "nearest" });
        });
        choice.removeAttribute("title");
        choice.removeAttribute("aria-label");
        choice.append(node("b", "", name), node("span", "", widget.help));
        if (present.has(key)) {
          choice.appendChild(node("span", "", "Déjà affichée"));
          choice.disabled = widget.once === true;
        }
        return choice;
      }),
    );
    openDialog("Que veux-tu afficher ?", catalogue, "tb-large");
    catalogue.querySelector("button")?.focus();
  }

  function form(title: string, fields: HTMLElement[], action: string, done: () => void): void {
    const result = node("form");
    const body = node("div", "corps");
    body.append(...fields);
    const send = node("button", "bouton principal", action);
    send.type = "submit";
    const foot = node("footer");
    foot.append(button("bouton", "Annuler", "Annuler", () => closeDialog()), send);
    result.append(body, foot);
    result.addEventListener("submit", (event) => {
      event.preventDefault();
      closeDialog();
      done();
    });
    openDialog(title, result);
  }

  function field(label: string, input: HTMLElement): HTMLElement {
    const result = node("div", "champ");
    const name = node("label", "", label);
    input.id = "tbChamp" + label.replace(/\W/g, "");
    name.htmlFor = input.id;
    result.append(name, input);
    return result;
  }

  function nameInput(value: string): HTMLInputElement {
    const input = node("input");
    input.type = "text";
    input.value = value;
    input.required = true;
    input.pattern = ".*\\S.*";
    input.maxLength = 30;
    input.autocomplete = "off";
    return input;
  }

  /** Two dashboards never share a name. */
  function freeName(wanted: string, except?: string): string {
    const taken = new Set(saved().own.filter((item) => item.id !== except).map((item) => item.name.toLowerCase()));
    let name = wanted.trim();
    for (let n = 2; taken.has(name.toLowerCase()); n++) name = `${wanted.trim()} (${n})`;
    return name;
  }

  function createDashboard(): void {
    const name = nameInput(freeName("Mon dashboard"));
    const from = node("select");
    from.add(new Option("Une page blanche", "vierge"));
    for (const [id, entry] of Object.entries(templates)) from.add(new Option(`Le modèle « ${entry.name} »`, id));
    for (const item of saved().own) from.add(new Option(`Une copie de « ${item.name} »`, item.id));
    form("Nouveau dashboard", [field("Nom", name), field("Partir de", from)], "Créer", () => {
      const id = `perso-${Date.now()}`;
      saved().layouts[id] = copy(tilesOf(from.value));
      saved().own.push({ id, name: freeName(name.value) });
      saved().current = id;
      editing = false;
      changed();
    });
    name.select();
  }

  function renameDashboard(): void {
    const item = mine();
    if (!item) return;
    const name = nameInput(item.name);
    form("Renommer le dashboard", [field("Nom", name)], "Renommer", () => {
      item.name = freeName(name.value, item.id);
      save();
      renderTools();
    });
    name.select();
  }

  function removeDashboard(): void {
    const item = mine();
    if (!item) return;
    const question = node("p", "", `« ${item.name} » et sa disposition seront effacés. Tes données ne changent pas.`);
    form("Supprimer ce dashboard ?", [question], "Supprimer", () => {
      saved().own = saved().own.filter((other) => other.id !== item.id);
      delete saved().layouts[item.id];
      saved().current = saved().own[0]?.id ?? fallback;
      editing = false;
      changed();
    });
  }

  return {
    draw,
    render,
    shows,
    active: () => active,
    show(): void {
      active = true;
      render();
    },
    /** Left for the long page: what the tiles hold is let go. */
    hide(): void {
      active = false;
      unmount();
      grid.replaceChildren();
    },
    /** Closes the dialog or the menu on top; tells whether there was one. */
    closeTop: (): boolean => closeDialog() || closeMenu(),
  };
}

/** The switch of a page between its long form and its dashboards. */
export function createModeSwitch(options: {
  group: HTMLElement;
  long: HTMLElement;
  dashboards: HTMLElement;
  mode: () => PageMode;
  keep: (mode: PageMode) => void;
  dashboard: { show: () => void; hide: () => void };
  /** The other form was just chosen: it asks what it shows. */
  switched: () => void;
}): void {
  const { group, long, dashboards, dashboard } = options;

  function apply(): void {
    const mode = options.mode();
    group.querySelectorAll("button").forEach((choice) => {
      choice.setAttribute("aria-pressed", String(choice.dataset.mode === mode));
    });
    long.hidden = mode !== "page";
    dashboards.hidden = mode !== "tuiles";
    if (mode === "tuiles") dashboard.show();
    else dashboard.hide();
  }

  group.addEventListener("click", (event) => {
    const choice = (event.target as Element).closest("button");
    const mode = PAGE_MODES.find((value) => value === choice?.dataset.mode);
    if (!mode || mode === options.mode()) return;
    options.keep(mode);
    apply();
    options.switched();
  });
  apply();
}

/** Saves the dashboards of a page. */
export const keepDashboards = (key: "dashboards" | "fiscDashboards") => () => remember(key, state[key]);
