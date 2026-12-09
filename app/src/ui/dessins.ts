// Drawings over the prices of the main chart, as in TradingView: lines, Fibonacci, shapes, texts,
// measures and positions. They are kept for each instrument, in time and price, so that they stay
// in place whatever the zoom or the unit of time.
import type {
  IChartApi,
  IPrimitivePaneRenderer,
  IPrimitivePaneView,
  ISeriesApi,
  ISeriesPrimitive,
  ISeriesPrimitiveAxisView,
  Logical,
  SeriesType,
  Time,
} from "lightweight-charts";
import { isDaily, settingsGet, settingsSet, type Candle, type Unit } from "../api";
import { css, dateFr, nombre, parisDay, parisParts } from "../format";
import { safeColour } from "../indicatorCatalog";
import { colourChoices } from "./colourChoices";
import {
  GROUPS,
  icon,
  ICONS,
  parseDrawings,
  TOOLS,
  type Dash,
  type Drawing,
  type Kind,
  type Pt,
} from "./dessinsCatalogue";
import { channelPoint, contrast, handles, moveHandle, paint, Timeline, type Shape, type View } from "./dessinsRendu";

type ToolChoice = Kind | "cursor";

interface Prefs {
  /** The points stick to the opening, high, low or close of the candle. */
  magnet: boolean;
  /** The tool stays chosen after a drawing. */
  keep: boolean;
  locked: boolean;
  hidden: boolean;
  /** The tool last chosen in each group. */
  last: Record<string, Kind>;
}

interface Draft {
  d: Drawing;
  /** Points already placed. */
  placed: number;
  down: { x: number; y: number };
  brushing?: boolean;
}

interface Drag {
  d: Drawing;
  /** -1 moves the whole drawing. */
  handle: number;
  from: Pt[];
  logical: number;
  price: number;
  before: string;
  moved: boolean;
}

const PREFS_KEY = "ui.dessins";
const HANDLE_RADIUS = 5;
const HIT_HANDLE = 8;
const SIZES = [10, 12, 14, 16, 20, 24, 32, 40];
const WITHOUT_LINE: Kind[] = ["text", "pricelabel", "long", "short"];
const WITH_TEXT: Kind[] = ["text", "hline"];

function defaultColour(kind: Kind): string {
  switch (kind) {
    case "fib":
    case "fibext":
      return "#8791a1";
    case "rect":
    case "ellipse":
    case "triangle":
      return "#9085e9";
    case "brush":
      return "#e255a1";
    case "pricelabel":
    case "text":
      return "#d4ae5a";
    default:
      return safeColour(css("--mm1")) ?? "#3987e5";
  }
}

function element<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text = ""): HTMLElementTagNameMap[K] {
  const created = document.createElement(tag);
  created.className = className;
  created.textContent = text;
  return created;
}

function iconButton(inner: string, label: string, click: (event: MouseEvent) => void, size = 22): HTMLButtonElement {
  const button = element("button", "outil-dessin");
  button.type = "button";
  button.title = label;
  button.setAttribute("aria-label", label);
  button.appendChild(icon(inner, size));
  button.addEventListener("click", (event) => {
    event.stopPropagation();
    click(event);
  });
  return button;
}

export function createDrawings(host: HTMLElement, surface: HTMLElement, bar: HTMLElement) {
  let items: Drawing[] = [];
  let isin: string | null = null;
  let chart: IChartApi | null = null;
  let series: ISeriesApi<SeriesType> | null = null;
  let candles: Candle[] = [];
  let unit: Unit = "1d";
  let timeline: Timeline | null = null;
  let tool: ToolChoice = "cursor";
  let prefs: Prefs = { magnet: false, keep: false, locked: false, hidden: false, last: {} };
  let selected: string | null = null;
  let draft: Draft | null = null;
  let drag: Drag | null = null;
  let requestUpdate: (() => void) | null = null;
  let history: string[] = [];
  let future: string[] = [];
  /** What a click can hit, as painted last. */
  const shapes = new Map<string, Shape>();
  let shownHandles: { x: number; y: number }[] = [];
  const hitContext = document.createElement("canvas").getContext("2d")!;

  const find = (id: string | null) => items.find((item) => item.id === id) ?? null;
  const redraw = () => requestUpdate?.();

  // ---------- Saving ----------

  let saveTimer = 0;
  let pending: (() => void) | null = null;
  let writing: Promise<void> = Promise.resolve();

  function write(key: string, text: string): void {
    writing = writing.then(() => settingsSet(key, text)).catch((error) => console.error(error));
  }

  function save(): void {
    const key = isin;
    if (!key) return;
    const text = JSON.stringify(items);
    pending = () => write(`dessins.${key}`, text);
    window.clearTimeout(saveTimer);
    saveTimer = window.setTimeout(flush, 400);
  }

  function flush(): void {
    window.clearTimeout(saveTimer);
    const run = pending;
    pending = null;
    run?.();
  }
  window.addEventListener("beforeunload", flush);

  function savePrefs(): void {
    write(PREFS_KEY, JSON.stringify(prefs));
  }

  void settingsGet(PREFS_KEY).then((text) => {
    if (!text) return;
    try {
      const saved = JSON.parse(text) as Partial<Prefs>;
      const last: Record<string, Kind> = {};
      for (const group of GROUPS) {
        const kind = saved.last?.[group.id];
        if (kind && group.tools.includes(kind)) last[group.id] = kind;
      }
      prefs = {
        magnet: saved.magnet === true,
        keep: saved.keep === true,
        locked: saved.locked === true,
        hidden: saved.hidden === true,
        last,
      };
      renderBar();
      redraw();
    } catch {
      // A damaged setting: the defaults stay.
    }
  });

  // ---------- History ----------

  function checkpoint(): void {
    history.push(JSON.stringify(items));
    if (history.length > 100) history.shift();
    future = [];
  }

  function restore(from: string[], to: string[]): boolean {
    const previous = from.pop();
    if (previous === undefined) return false;
    to.push(JSON.stringify(items));
    items = parseDrawings(previous);
    if (!find(selected)) selected = null;
    save();
    renderProps();
    redraw();
    return true;
  }
  const undo = () => restore(history, future);
  const redo = () => restore(future, history);

  // ---------- Coordinates ----------

  function view(): View | null {
    if (!chart || !series || !timeline || timeline.ts.length < 2) return null;
    const scale = chart.timeScale();
    const x0 = scale.logicalToCoordinate(0 as Logical);
    const x1 = scale.logicalToCoordinate(1 as Logical);
    if (x0 === null || x1 === null || x1 === x0) return null;
    const spacing = x1 - x0;
    const line = timeline;
    const prices = series;
    return {
      w: scale.width(),
      h: chart.panes()[0]?.getHeight() ?? 0,
      x: (t) => x0 + line.toLogical(t) * spacing,
      y: (p) => prices.priceToCoordinate(p),
      logical: (x) => (x - x0) / spacing,
      price: (y) => prices.coordinateToPrice(y),
      timeline: line,
      up: safeColour(css("--hausse")) ?? "#35b97a",
      down: safeColour(css("--baisse")) ?? "#e5584f",
      background: safeColour(css("--fond")) ?? "#121821",
      text: css("--texte"),
      duration,
    };
  }

  function duration(seconds: number): string {
    const days = seconds / 86_400;
    if (days >= 60) return `${nombre(days / 30.44, 0)} mois`;
    if (days >= 1) return `${nombre(days, 0)} j`;
    if (seconds >= 3600) return `${nombre(seconds / 3600, 0)} h`;
    return `${nombre(seconds / 60, 0)} min`;
  }

  function timeText(t: number): string {
    const day = dateFr(parisDay(t));
    if (isDaily(unit)) return day;
    const { hour, minute } = parisParts(t);
    return `${day} ${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}`;
  }

  /** The point under the pixel; on a candle unless `free`, on its prices with the magnet. */
  function pointAt(x: number, y: number, free = false): Pt | null {
    const v = view();
    if (!v) return null;
    let logical = v.logical(x);
    let price = v.price(y);
    if (price === null) return null;
    if (!free) {
      logical = Math.round(logical);
      const candle = candles[logical];
      if (prefs.magnet && candle) {
        let gap = Infinity;
        for (const value of [candle.o, candle.h, candle.l, candle.c]) {
          const at = v.y(value);
          if (at !== null && Math.abs(at - y) < gap) {
            gap = Math.abs(at - y);
            price = value;
          }
        }
      }
    }
    return { t: v.timeline.toTime(logical), p: price };
  }

  const local = (event: MouseEvent) => {
    const box = surface.getBoundingClientRect();
    return { x: event.clientX - box.left, y: event.clientY - box.top };
  };

  function inPane(at: { x: number; y: number }): boolean {
    const v = view();
    return !!v && at.x >= 0 && at.y >= 0 && at.x < v.w && at.y < v.h;
  }

  // ---------- Painting ----------

  function paintAll(ctx: CanvasRenderingContext2D): void {
    shapes.clear();
    shownHandles = [];
    const v = view();
    if (!v) return;
    const list = prefs.hidden ? [] : [...items];
    if (draft) list.push(draft.d);
    for (const d of list) {
      ctx.save();
      const shape = paint(ctx, d, v);
      ctx.restore();
      if (shape && d !== draft?.d) shapes.set(d.id, shape);
    }
    const chosen = draft?.d ?? (prefs.hidden ? null : find(selected));
    if (!chosen) return;
    shownHandles = handles(chosen, v);
    ctx.save();
    ctx.setLineDash([]);
    ctx.lineWidth = 1.5;
    for (const point of shownHandles) {
      ctx.beginPath();
      ctx.arc(point.x, point.y, HANDLE_RADIUS, 0, Math.PI * 2);
      ctx.fillStyle = v.background;
      ctx.fill();
      ctx.strokeStyle = chosen.kind === "long" || chosen.kind === "short" ? v.text : chosen.color;
      ctx.stroke();
    }
    ctx.restore();
  }

  function hitTest(at: { x: number; y: number }): { id: string; handle: number } | null {
    const chosen = find(selected);
    if (chosen) {
      const index = shownHandles.findIndex((point) => Math.hypot(point.x - at.x, point.y - at.y) <= HIT_HANDLE);
      if (index >= 0) return { id: chosen.id, handle: index };
    }
    for (let index = items.length - 1; index >= 0; index--) {
      const d = items[index];
      const shape = shapes.get(d.id);
      if (!shape) continue;
      hitContext.lineWidth = Math.max(10, d.width + 8);
      if (
        hitContext.isPointInStroke(shape.stroke, at.x, at.y) ||
        (shape.fill && hitContext.isPointInPath(shape.fill, at.x, at.y))
      ) {
        return { id: d.id, handle: -1 };
      }
    }
    return null;
  }

  const renderer: IPrimitivePaneRenderer = {
    draw(target) {
      target.useMediaCoordinateSpace(({ context }) => paintAll(context));
    },
  };
  const paneView: IPrimitivePaneView = { zOrder: () => "top", renderer: () => renderer };

  function axisLabel(coordinate: () => number | null, text: () => string, colour: string): ISeriesPrimitiveAxisView {
    return {
      coordinate: () => coordinate() ?? -1000,
      text,
      textColor: () => contrast(colour),
      backColor: () => colour,
      visible: () => coordinate() !== null,
    };
  }

  const primitive: ISeriesPrimitive<Time> = {
    attached(param) {
      requestUpdate = param.requestUpdate;
    },
    detached() {
      requestUpdate = null;
    },
    updateAllViews() {},
    paneViews: () => [paneView],
    priceAxisViews() {
      if (prefs.hidden || !series) return [];
      const prices = series;
      const views: ISeriesPrimitiveAxisView[] = [];
      const add = (d: Drawing, index: number) => {
        const colour = d.kind === "long" || d.kind === "short" ? css("--texte-3") : d.color;
        views.push(
          axisLabel(
            () => (d.points[index] ? prices.priceToCoordinate(d.points[index].p) : null),
            () => (d.points[index] ? nombre(d.points[index].p) : ""),
            safeColour(colour) ?? "#8791a1",
          ),
        );
      };
      for (const d of items) if (d.kind === "hline" || d.kind === "hray") add(d, 0);
      const chosen = draft?.d ?? find(selected);
      if (chosen && !["hline", "hray", "vline", "brush", "text"].includes(chosen.kind)) {
        chosen.points.forEach((_, index) => add(chosen, index));
      }
      return views;
    },
    timeAxisViews() {
      const v = view();
      if (prefs.hidden || !v) return [];
      const views: ISeriesPrimitiveAxisView[] = [];
      const add = (d: Drawing, index: number) => {
        views.push(
          axisLabel(
            () => (d.points[index] ? v.x(d.points[index].t) : null),
            () => (d.points[index] ? timeText(d.points[index].t) : ""),
            d.kind === "long" || d.kind === "short" ? "#8791a1" : d.color,
          ),
        );
      };
      for (const d of items) if (d.kind === "vline") add(d, 0);
      const chosen = draft?.d ?? find(selected);
      if (chosen && !["hline", "hray", "vline", "brush"].includes(chosen.kind)) {
        chosen.points.forEach((_, index) => add(chosen, index));
      }
      return views;
    },
  };

  // ---------- Drawing ----------

  function newDrawing(kind: Kind, at: Pt): Drawing {
    return {
      id: `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 7)}`,
      kind,
      points: [at],
      color: defaultColour(kind),
      width: kind === "fib" || kind === "fibext" ? 1 : 2,
      style: 0,
      size: kind === "text" ? 16 : undefined,
    };
  }

  function setDraftPoint(pt: Pt): void {
    if (!draft || !timeline) return;
    const { d, placed } = draft;
    d.points[placed] = d.kind === "channel" && placed === 2 ? channelPoint(d.points[0], d.points[1], pt, timeline) : pt;
  }

  /** A position starts with room for a gain twice the loss, sized on the screen. */
  function position(d: Drawing, at: Pt): void {
    const v = view();
    const y = v?.y(at.p);
    if (!v || y === null || y === undefined) return;
    const end = v.timeline.toTime(Math.round(v.timeline.toLogical(at.t)) + 25);
    const sign = d.kind === "long" ? -1 : 1;
    const target = v.price(y + sign * 70) ?? at.p;
    const stop = v.price(y - sign * 35) ?? at.p;
    d.points = [at, { t: end, p: target }, { t: end, p: stop }];
  }

  function finish(d: Drawing): void {
    checkpoint();
    items.push(d);
    draft = null;
    if (!prefs.keep) setTool("cursor");
    select(d.id);
    save();
    if (d.kind === "text") editText(d, true);
  }

  function place(at: { x: number; y: number }): void {
    if (tool === "cursor") return;
    const spec = TOOLS[tool];
    const pt = pointAt(at.x, at.y, spec.clicks === 0);
    if (!pt) return;
    if (!draft) {
      const d = newDrawing(tool, pt);
      if (spec.clicks === 0) {
        draft = { d, placed: 1, down: at, brushing: true };
      } else if (spec.clicks === 1) {
        if (d.kind === "long" || d.kind === "short") position(d, pt);
        finish(d);
        return;
      } else {
        d.points = [pt, { ...pt }];
        draft = { d, placed: 1, down: at };
      }
      redraw();
      return;
    }
    setDraftPoint(pt);
    draft.placed++;
    if (draft.placed >= spec.clicks) {
      finish(draft.d);
      return;
    }
    draft.d.points.push({ ...pt });
    setDraftPoint(pt);
    redraw();
  }

  function follow(at: { x: number; y: number }): void {
    if (!draft) return;
    const d = draft.d;
    if (draft.brushing) {
      const last = d.points[d.points.length - 1];
      const v = view();
      const lastY = v?.y(last.p);
      if (v && lastY !== null && lastY !== undefined && Math.hypot(v.x(last.t) - at.x, lastY - at.y) < 2) return;
      const pt = pointAt(at.x, at.y, true);
      if (pt) d.points.push(pt);
      redraw();
      return;
    }
    const pt = pointAt(at.x, at.y);
    if (!pt) return;
    setDraftPoint(pt);
    redraw();
  }

  function dragTo(at: { x: number; y: number }): void {
    const v = view();
    if (!drag || !v) return;
    const price = v.price(at.y);
    if (price === null) return;
    const { d } = drag;
    if (drag.handle >= 0) {
      const pt = pointAt(at.x, at.y);
      if (!pt) return;
      moveHandle(d, drag.from, drag.handle, pt, v.timeline);
    } else {
      const raw = v.logical(at.x) - drag.logical;
      const shift = d.kind === "brush" ? raw : Math.round(raw);
      const dp = price - drag.price;
      d.points = drag.from.map((point) => ({
        t: v.timeline.toTime(v.timeline.toLogical(point.t) + shift),
        p: point.p + dp,
      }));
    }
    drag.moved = true;
    redraw();
  }

  function cancelDraft(): boolean {
    if (!draft) return false;
    draft = null;
    redraw();
    return true;
  }

  function remove(id: string): void {
    checkpoint();
    items = items.filter((item) => item.id !== id);
    if (selected === id) selected = null;
    save();
    renderProps();
    redraw();
  }

  /** Changes the selected drawing, with a step in the history. */
  function change(apply: (d: Drawing) => void): void {
    const d = find(selected);
    if (!d) return;
    checkpoint();
    apply(d);
    save();
    renderProps();
    redraw();
  }

  function select(id: string | null): void {
    selected = id;
    closeColours();
    renderProps();
    redraw();
  }

  // ---------- Mouse ----------

  const block = (event: Event) => {
    event.stopPropagation();
    event.preventDefault();
  };

  /** The last press on the chart only let go of the selected drawing. */
  let unselected = false;

  surface.addEventListener(
    "mousedown",
    (event) => {
      unselected = false;
      if (event.button !== 0 || !chart) return;
      const at = local(event);
      if (!inPane(at)) return;
      if (tool !== "cursor") {
        block(event);
        place(at);
        return;
      }
      if (prefs.hidden) return;
      const hit = hitTest(at);
      if (!hit) {
        unselected = !!selected;
        if (selected) select(null);
        return;
      }
      block(event);
      if (selected !== hit.id) select(hit.id);
      const d = find(hit.id);
      const v = view();
      const price = v?.price(at.y);
      if (!d || !v || price === null || price === undefined || d.locked || prefs.locked) return;
      drag = {
        d,
        handle: hit.handle,
        from: d.points.map((point) => ({ ...point })),
        logical: v.logical(at.x),
        price,
        before: JSON.stringify(items),
        moved: false,
      };
    },
    true,
  );

  surface.addEventListener(
    "dblclick",
    (event) => {
      if (tool !== "cursor" || prefs.hidden) return;
      const hit = hitTest(local(event));
      const d = find(hit?.id ?? null);
      if (!d) return;
      block(event);
      if (WITH_TEXT.includes(d.kind) && !d.locked && !prefs.locked) editText(d, false);
    },
    true,
  );

  window.addEventListener("mousemove", (event) => {
    if (!chart) return;
    const at = local(event);
    if (draft) {
      follow(at);
      return;
    }
    if (drag) {
      dragTo(at);
      return;
    }
    const over = event.target instanceof Node && surface.contains(event.target);
    const hit = over && tool === "cursor" && !prefs.hidden && inPane(at) ? hitTest(at) : null;
    const fixed = !!hit && (find(hit.id)?.locked || prefs.locked);
    surface.classList.toggle("dessin-deplacer", !!hit && hit.handle < 0 && !fixed);
    surface.classList.toggle("dessin-poignee", !!hit && hit.handle >= 0 && !fixed);
    surface.classList.toggle("dessin-survol", !!hit && fixed);
  });

  window.addEventListener("mouseup", (event) => {
    if (drag) {
      if (drag.moved) {
        history.push(drag.before);
        future = [];
        save();
      }
      drag = null;
      return;
    }
    if (!draft) return;
    if (draft.brushing) {
      const d = draft.d;
      draft = null;
      if (d.points.length > 1) finish(d);
      else redraw();
      return;
    }
    // Pressed, moved, released: the second point is where the button was released.
    const at = local(event);
    if (draft.placed === 1 && Math.hypot(at.x - draft.down.x, at.y - draft.down.y) > 6) place(at);
  });

  // ---------- Text ----------

  let editor: HTMLTextAreaElement | null = null;

  function editText(d: Drawing, created: boolean): void {
    closeEditor(false);
    const v = view();
    const y = v?.y(d.points[0].p);
    if (!v || y === null || y === undefined) return;
    const box = element("textarea", "editeur-dessin");
    const size = d.kind === "text" ? (d.size ?? 16) : 13;
    box.value = d.text ?? "";
    box.placeholder = "Texte";
    box.rows = Math.max(1, box.value.split("\n").length);
    box.style.left = `${Math.min(v.x(d.points[0].t), v.w - 200)}px`;
    box.style.top = `${d.kind === "text" ? y : y - size - 14}px`;
    box.style.fontSize = `${size}px`;
    box.style.color = d.color;
    let done = false;
    const end = (keep: boolean) => {
      if (done) return;
      done = true;
      editor = null;
      box.remove();
      const text = box.value.replace(/\s+$/, "");
      if (!keep) {
        if (created && !d.text) dropCreated(d);
        return;
      }
      if (!text && d.kind === "text") {
        if (created) dropCreated(d);
        else remove(d.id);
        return;
      }
      if (text === (d.text ?? "")) return;
      if (!created) checkpoint();
      d.text = text || undefined;
      save();
      renderProps();
      redraw();
    };
    box.addEventListener("keydown", (event) => {
      event.stopPropagation();
      if (event.key === "Enter" && !event.shiftKey) {
        event.preventDefault();
        end(true);
      } else if (event.key === "Escape") {
        event.preventDefault();
        end(false);
      }
    });
    box.addEventListener("input", () => {
      box.rows = Math.max(1, box.value.split("\n").length);
    });
    box.addEventListener("blur", () => end(true));
    host.appendChild(box);
    editor = box;
    (box as HTMLTextAreaElement & { end?: typeof end }).end = end;
    box.focus();
  }

  /** A text abandoned as soon as placed leaves no trace, not even in the history. */
  function dropCreated(d: Drawing): void {
    items = items.filter((item) => item !== d);
    history.pop();
    if (selected === d.id) selected = null;
    save();
    renderProps();
    redraw();
  }

  function closeEditor(keep: boolean): boolean {
    const open = editor as (HTMLTextAreaElement & { end?: (keep: boolean) => void }) | null;
    if (!open) return false;
    open.end?.(keep);
    return true;
  }

  // ---------- Toolbar ----------

  bar.replaceChildren();
  bar.setAttribute("role", "toolbar");
  bar.setAttribute("aria-label", "Outils de dessin");
  bar.setAttribute("aria-orientation", "vertical");

  const flyout = element("div", "menu-dessins");
  flyout.hidden = true;
  document.body.appendChild(flyout);
  let flyoutGroup: string | null = null;

  const cursorButton = iconButton(ICONS.cursor, "Curseur (Échap)", () => setTool("cursor"));
  bar.appendChild(cursorButton);

  const groupButtons = new Map<string, HTMLButtonElement>();
  for (const group of GROUPS) {
    const wrap = element("div", "groupe-dessin");
    const main = iconButton("", group.label, () => {
      const kind = prefs.last[group.id] ?? group.tools[0];
      setTool(tool === kind ? "cursor" : kind);
    });
    const more = element("button", "plus-dessin");
    more.type = "button";
    more.title = `${group.label} : tous les outils`;
    more.setAttribute("aria-label", more.title);
    more.setAttribute("aria-haspopup", "menu");
    more.appendChild(icon(`<path d="m9 6 6 6-6 6"/>`, 10));
    more.addEventListener("click", (event) => {
      event.stopPropagation();
      if (flyoutGroup === group.id) closeFlyout();
      else openFlyout(group.id, wrap);
    });
    wrap.append(main, more);
    bar.appendChild(wrap);
    groupButtons.set(group.id, main);
  }

  bar.appendChild(element("div", "separateur-dessin"));
  const magnetButton = iconButton(ICONS.magnet, "Aimant : les points se collent aux prix des bougies", () => {
    prefs.magnet = !prefs.magnet;
    savePrefs();
    renderBar();
  });
  const keepButton = iconButton(ICONS.keep, "Rester en mode dessin après chaque dessin", () => {
    prefs.keep = !prefs.keep;
    savePrefs();
    renderBar();
  });
  const lockButton = iconButton(ICONS.lock, "", () => {
    prefs.locked = !prefs.locked;
    savePrefs();
    renderBar();
  });
  const hideButton = iconButton(ICONS.eye, "", () => {
    prefs.hidden = !prefs.hidden;
    if (prefs.hidden) select(null);
    savePrefs();
    renderBar();
    redraw();
  });
  let confirmTimer = 0;
  const trashButton = iconButton(ICONS.trash, "Supprimer tous les dessins de ce titre", () => {
    if (!items.length) return;
    if (!trashButton.classList.contains("confirmer")) {
      trashButton.classList.add("confirmer");
      trashButton.title = `Cliquer encore pour supprimer les ${items.length} dessins (Ctrl+Z pour revenir)`;
      window.clearTimeout(confirmTimer);
      confirmTimer = window.setTimeout(renderBar, 3000);
      return;
    }
    checkpoint();
    items = [];
    selected = null;
    save();
    renderBar();
    renderProps();
    redraw();
  });
  bar.append(magnetButton, keepButton, lockButton, hideButton, trashButton);

  function renderBar(): void {
    cursorButton.setAttribute("aria-pressed", String(tool === "cursor"));
    for (const group of GROUPS) {
      const button = groupButtons.get(group.id)!;
      const kind = group.tools.includes(tool as Kind) ? (tool as Kind) : (prefs.last[group.id] ?? group.tools[0]);
      const spec = TOOLS[kind];
      button.replaceChildren(icon(spec.icon));
      const shortcut = spec.key ? ` (Alt+${spec.key.toUpperCase()})` : "";
      button.title = `${spec.label}${shortcut}`;
      button.setAttribute("aria-label", spec.label);
      button.setAttribute("aria-pressed", String(tool === kind));
    }
    magnetButton.setAttribute("aria-pressed", String(prefs.magnet));
    keepButton.setAttribute("aria-pressed", String(prefs.keep));
    lockButton.setAttribute("aria-pressed", String(prefs.locked));
    lockButton.replaceChildren(icon(prefs.locked ? ICONS.lock : ICONS.unlock));
    lockButton.title = prefs.locked ? "Déverrouiller les dessins" : "Verrouiller tous les dessins";
    hideButton.setAttribute("aria-pressed", String(prefs.hidden));
    hideButton.replaceChildren(icon(prefs.hidden ? ICONS.eyeOff : ICONS.eye));
    hideButton.title = prefs.hidden ? "Afficher les dessins" : "Masquer tous les dessins";
    trashButton.classList.remove("confirmer");
    trashButton.title = "Supprimer tous les dessins de ce titre";
    trashButton.disabled = !items.length;
  }

  function openFlyout(groupId: string, anchor: HTMLElement): void {
    const group = GROUPS.find((other) => other.id === groupId)!;
    flyoutGroup = groupId;
    flyout.replaceChildren(
      element("div", "titre-dessins", group.label),
      ...group.tools.map((kind) => {
        const spec = TOOLS[kind];
        const row = element("button", "");
        row.type = "button";
        row.setAttribute("aria-pressed", String(tool === kind));
        row.append(icon(spec.icon, 18), element("span", "", spec.label));
        if (spec.key) row.appendChild(element("kbd", "", `Alt+${spec.key.toUpperCase()}`));
        row.addEventListener("click", (event) => {
          event.stopPropagation();
          closeFlyout();
          setTool(kind);
        });
        return row;
      }),
    );
    flyout.hidden = false;
    const box = anchor.getBoundingClientRect();
    flyout.style.left = `${box.right + 6}px`;
    flyout.style.top = `${Math.min(box.top, window.innerHeight - flyout.offsetHeight - 8)}px`;
  }

  function closeFlyout(): boolean {
    if (flyout.hidden) return false;
    flyout.hidden = true;
    flyoutGroup = null;
    return true;
  }
  document.addEventListener("mousedown", (event) => {
    if (!flyout.hidden && !(event.target instanceof Node && flyout.contains(event.target))) {
      if (!(event.target instanceof Node && bar.contains(event.target))) closeFlyout();
    }
    if (!colours.hidden && !(event.target instanceof Node && (colours.contains(event.target) || props.contains(event.target)))) {
      closeColours();
    }
  });

  function setTool(next: ToolChoice): void {
    cancelDraft();
    closeFlyout();
    tool = next;
    if (next !== "cursor") {
      const group = GROUPS.find((other) => other.tools.includes(next));
      if (group && prefs.last[group.id] !== next) {
        prefs.last[group.id] = next;
        savePrefs();
      }
      if (prefs.hidden) {
        prefs.hidden = false;
        savePrefs();
      }
      selected = null;
      renderProps();
    }
    surface.classList.toggle("dessin-outil", next !== "cursor");
    renderBar();
    redraw();
  }

  // ---------- Properties of the selected drawing ----------

  const props = element("div", "proprietes-dessin");
  props.hidden = true;
  const colours = element("div", "teintes-dessin");
  colours.hidden = true;
  host.append(props, colours);
  for (const layer of [props, colours]) {
    // The chart under them must not start moving.
    layer.addEventListener("mousedown", (event) => event.stopPropagation());
  }

  function closeColours(): void {
    colours.hidden = true;
  }

  function renderProps(): void {
    const d = find(selected);
    renderBar();
    if (!d || prefs.hidden) {
      props.hidden = true;
      closeColours();
      return;
    }
    const parts: HTMLElement[] = [];
    parts.push(element("span", "nom-dessin", TOOLS[d.kind].label));
    if (d.kind !== "long" && d.kind !== "short") {
      const swatch = element("button", "couleur-dessin");
      swatch.type = "button";
      swatch.title = "Couleur";
      swatch.setAttribute("aria-label", "Couleur");
      swatch.setAttribute("aria-haspopup", "dialog");
      swatch.style.background = d.color;
      swatch.addEventListener("click", (event) => {
        event.stopPropagation();
        if (!colours.hidden) {
          closeColours();
          return;
        }
        colours.replaceChildren(
          colourChoices("du dessin", d.color, d.color, (colour) => {
            change((target) => {
              target.color = colour ?? defaultColour(target.kind);
            });
            closeColours();
          }),
        );
        colours.hidden = false;
        const box = swatch.getBoundingClientRect();
        const origin = host.getBoundingClientRect();
        colours.style.left = `${box.left - origin.left}px`;
        colours.style.top = `${box.bottom - origin.top + 6}px`;
      });
      parts.push(swatch);
    }
    if (!WITHOUT_LINE.includes(d.kind)) {
      const width = element("select", "epaisseur-dessin");
      width.title = "Épaisseur";
      width.setAttribute("aria-label", "Épaisseur");
      for (const value of [1, 2, 3, 4]) width.appendChild(new Option(`${value} px`, String(value), false, d.width === value));
      width.addEventListener("change", () => change((target) => (target.width = Number(width.value))));
      parts.push(width);
      if (d.kind !== "brush") {
        const styles: [Dash, string, string][] = [
          [0, ICONS.solid, "Trait continu"],
          [1, ICONS.dashed, "Tirets"],
          [2, ICONS.dotted, "Pointillés"],
        ];
        for (const [style, inner, label] of styles) {
          const button = iconButton(inner, label, () => change((target) => (target.style = style)), 18);
          button.setAttribute("aria-pressed", String(d.style === style));
          parts.push(button);
        }
      }
    }
    if (d.kind === "text") {
      const size = element("select", "taille-dessin");
      size.title = "Taille du texte";
      size.setAttribute("aria-label", "Taille du texte");
      for (const value of SIZES) size.appendChild(new Option(`${value} px`, String(value), false, (d.size ?? 16) === value));
      size.addEventListener("change", () => change((target) => (target.size = Number(size.value))));
      parts.push(size);
    }
    if (WITH_TEXT.includes(d.kind)) {
      parts.push(
        iconButton(ICONS.edit, d.kind === "text" ? "Modifier le texte" : "Ajouter un texte sur la ligne", () => {
          if (!d.locked && !prefs.locked) editText(d, false);
        }, 18),
      );
    }
    const lock = iconButton(d.locked ? ICONS.lock : ICONS.unlock, d.locked ? "Déverrouiller ce dessin" : "Verrouiller ce dessin", () =>
      change((target) => (target.locked = target.locked ? undefined : true)), 18);
    lock.setAttribute("aria-pressed", String(!!d.locked));
    parts.push(lock);
    const clone = iconButton(`<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V5a1 1 0 0 0-1-1H5a1 1 0 0 0-1 1v10a1 1 0 0 0 1 1h3"/>`, "Dupliquer", () => {
      const v = view();
      if (!v) return;
      checkpoint();
      const copy: Drawing = {
        ...d,
        id: `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 7)}`,
        locked: undefined,
        points: d.points.map((point) => ({ t: v.timeline.toTime(v.timeline.toLogical(point.t) + 5), p: point.p })),
      };
      items.push(copy);
      selected = copy.id;
      save();
      renderProps();
      redraw();
    }, 18);
    parts.push(clone);
    parts.push(iconButton(ICONS.trash, "Supprimer (Suppr)", () => remove(d.id), 18));
    props.replaceChildren(...parts);
    props.hidden = false;
  }

  // ---------- Keyboard ----------

  function key(event: KeyboardEvent): boolean {
    if (editor) {
      if (event.key === "Escape") return closeEditor(false);
      return false;
    }
    const target = event.target;
    if (target instanceof Element && target.closest("input, select, textarea")) return false;
    const mod = event.ctrlKey || event.metaKey;
    const name = event.key.toLowerCase();
    if (event.key === "Escape") {
      return closeFlyout() || cancelDraft() || (tool !== "cursor" && (setTool("cursor"), true)) || (!!selected && (select(null), true));
    }
    if ((event.key === "Delete" || event.key === "Backspace") && selected && !mod && !event.altKey) {
      const d = find(selected);
      if (d && (d.locked || prefs.locked)) return true;
      remove(selected);
      return true;
    }
    if (mod && !event.altKey && name === "z" && !event.shiftKey) return undo();
    if (mod && !event.altKey && (name === "y" || (name === "z" && event.shiftKey))) return redo();
    if (event.altKey && !mod && !event.shiftKey) {
      const found = Object.values(TOOLS).find((spec) => spec.key === name);
      if (found) {
        setTool(tool === found.kind ? "cursor" : found.kind);
        return true;
      }
    }
    return false;
  }

  renderBar();

  return {
    /** The chart was built again: the drawings go over its prices. */
    attach(next: IChartApi, prices: ISeriesApi<SeriesType>): void {
      chart = next;
      series = prices;
      prices.attachPrimitive(primitive);
    },
    detach(): void {
      cancelDraft();
      drag = null;
      closeEditor(true);
      chart = null;
      series = null;
      requestUpdate = null;
    },
    /** The candles on screen, in the order of the chart. */
    setCandles(list: Candle[], current: Unit): void {
      candles = list;
      unit = current;
      timeline = list.length ? new Timeline(list) : null;
      redraw();
    },
    async open(next: string): Promise<void> {
      if (next === isin) return;
      flush();
      closeEditor(true);
      isin = next;
      items = [];
      history = [];
      future = [];
      selected = null;
      draft = null;
      drag = null;
      renderProps();
      redraw();
      const text = await settingsGet(`dessins.${next}`);
      if (isin !== next) return;
      // Whatever was drawn while they were read is kept too.
      items = [...parseDrawings(text), ...items];
      renderBar();
      redraw();
    },
    key,
    unselected: () => unselected,
  };
}
