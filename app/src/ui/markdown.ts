/** The texts of Claude are shown with DOM nodes only, never with `innerHTML` (§ 7.7). */

const INLINE = /\*\*(.+?)\*\*|\[(\d+)\]/g;

/** `**bold**` and `[n]` marks inside a line; everything else stays plain text. */
function inline(parent: HTMLElement, line: string): void {
  let from = 0;
  for (const found of line.matchAll(INLINE)) {
    const start = found.index ?? 0;
    if (start > from) parent.append(document.createTextNode(line.slice(from, start)));
    if (found[1] !== undefined) {
      const strong = document.createElement("strong");
      strong.textContent = found[1];
      parent.append(strong);
    } else {
      const mark = document.createElement("sup");
      mark.className = "tres-discret";
      mark.textContent = `[${found[2]}]`;
      parent.append(mark);
    }
    from = start + found[0].length;
  }
  if (from < line.length) parent.append(document.createTextNode(line.slice(from)));
}

/**
 * The allowed subset: `## ` headings, `- ` lists, paragraphs, `**bold**` and `[n]` marks.
 * Any other mark (`#`, `*`, `>`, links, code) stays visible as written.
 */
export function renderMarkdown(text: string): DocumentFragment {
  const fragment = document.createDocumentFragment();
  let list: HTMLUListElement | null = null;
  for (const line of text.split(/\r?\n/)) {
    if (line.startsWith("- ")) {
      if (!list) {
        list = document.createElement("ul");
        fragment.append(list);
      }
      const item = document.createElement("li");
      inline(item, line.slice(2));
      list.append(item);
      continue;
    }
    list = null;
    if (line.startsWith("## ")) {
      const heading = document.createElement("h3");
      inline(heading, line.slice(3));
      fragment.append(heading);
    } else if (line.trim()) {
      const paragraph = document.createElement("p");
      inline(paragraph, line);
      fragment.append(paragraph);
    }
  }
  return fragment;
}
