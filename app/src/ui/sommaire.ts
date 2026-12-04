/**
 * The contents of a long page: one entry per section carrying `data-sommaire`. A column on the
 * left of a wide window, a bar under the top of a narrow one; the entry on screen is marked.
 */
export function createSommaire(view: HTMLElement): void {
  const scroller = view.closest<HTMLElement>(".page-vue")!;
  const nav = view.querySelector<HTMLElement>(".sommaire")!;
  const sections = [...view.querySelectorAll<HTMLElement>("[data-sommaire]")];
  /** The entry just clicked: the last sections are too short to reach the top of the window. */
  let chosen: HTMLElement | undefined;
  /** Where that click leads, and whether the page got there: any later move forgets the click. */
  let landing = 0;
  let landed = false;
  const away = () => Math.abs(scroller.scrollTop - landing) > 2;

  /** Height hidden by the bar, none for the column. */
  const covered = () => (getComputedStyle(nav).flexDirection === "row" ? nav.offsetHeight : 0);
  const place = (section: HTMLElement) =>
    section.getBoundingClientRect().top - scroller.getBoundingClientRect().top - covered();

  const entries = sections.map((section) => {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = section.dataset.sommaire ?? "";
    button.addEventListener("click", () => {
      const wanted = scroller.scrollTop + place(section) - 16;
      landing = Math.max(0, Math.min(wanted, scroller.scrollHeight - scroller.clientHeight));
      landed = !away();
      chosen = section;
      mark();
      scroller.scrollTo({ top: landing, behavior: "smooth" });
    });
    nav.appendChild(button);
    return { section, button };
  });

  function mark(): void {
    if (view.hidden) return;
    if (!away()) landed = true;
    else if (landed) chosen = undefined;
    const shown = sections.filter((section) => !section.hidden);
    const reached = shown.filter((section) => place(section) <= 80);
    const bottom =
      scroller.scrollTop > 0 &&
      scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 2;
    const current = chosen ?? (bottom ? shown[shown.length - 1] : reached[reached.length - 1] ?? shown[0]);
    for (const { section, button } of entries) {
      // A section that has nothing to show has no entry either.
      button.hidden = section.hidden;
      button.setAttribute("aria-current", String(section === current));
    }
  }

  // The user takes over, even before the page got there: the place on screen decides.
  for (const kind of ["wheel", "pointerdown", "keydown"]) {
    const forget = (event: Event) => {
      if (!nav.contains(event.target as Node)) chosen = undefined;
    };
    document.addEventListener(kind, forget, { capture: true, passive: true });
  }
  scroller.addEventListener("scroll", mark, { passive: true });
  // The view comes on screen, or its content grows.
  new ResizeObserver(mark).observe(view);
  const hidden = new MutationObserver(mark);
  for (const section of sections) {
    hidden.observe(section, { attributes: true, attributeFilter: ["hidden"] });
  }
}
