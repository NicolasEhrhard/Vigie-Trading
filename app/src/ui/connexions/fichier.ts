// What the forms that read a file share: the zone where it is dropped, and its content.
import { button, node } from "../courtiers/commun";

const MAX_BYTES = 20 * 1024 * 1024;
const SHEET =
  '<svg width="30" height="30" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5M12 18v-6M9.5 14.5 12 12l2.5 2.5"/></svg>';

/** The file in base 64, as the core takes it. `broker` names whose export it should be. */
export function contentOf(file: File, broker: string): Promise<string> {
  if (file.size > MAX_BYTES) {
    return Promise.reject(new Error(`Ce fichier est trop gros pour un export de ${broker} (20 Mo au plus).`));
  }
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(new Error("Ce fichier n'a pas pu être lu."));
    reader.onload = () => resolve(String(reader.result).replace(/^[^,]*,/, ""));
    reader.readAsDataURL(file);
  });
}

/** What went wrong, without the « Error: » of the browser. */
export const reasonOf = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

export function alertLine(text: string): HTMLElement {
  const line = node("p", "erreur", text);
  line.setAttribute("role", "alert");
  return line;
}

/**
 * The file picked or dropped on `element`, given to `read` while `ready` says so. `picker` stays
 * in the form at each drawing; `zone` draws where the file goes.
 */
export function createDepot(
  element: HTMLElement,
  ready: () => boolean,
  read: (file: File) => void,
  kind = { accept: ".xlsx", says: "Dépose le fichier ici" },
) {
  const picker = node("input");
  picker.type = "file";
  picker.accept = kind.accept;
  picker.hidden = true;
  picker.addEventListener("change", () => {
    const file = picker.files?.[0];
    if (file) read(file);
  });
  const mark = (on: boolean) => element.querySelector(".depot")?.classList.toggle("survol", on);
  element.addEventListener("dragover", () => mark(true));
  element.addEventListener("dragleave", () => mark(false));
  element.addEventListener("drop", (event) => {
    event.preventDefault();
    const file = event.dataTransfer?.files[0];
    if (file && ready()) read(file);
  });
  return {
    picker,
    /** `busy` says what is being done with the file, `error` whether it was refused. */
    zone(busy: string, fileName: string, refused: boolean): HTMLButtonElement {
      const zone = button("", `depot${refused ? " refus" : ""}`, () => picker.click());
      zone.disabled = busy !== "";
      zone.innerHTML = SHEET;
      zone.append(
        node("span", "titre", busy || kind.says),
        node("span", "sous", busy ? fileName : "ou clique pour le choisir"),
      );
      return zone;
    },
  };
}
