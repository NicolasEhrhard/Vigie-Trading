/** The system of the computer: the shortcuts, the names and the commands depend on it. */
export const isMac = /Mac/i.test(navigator.platform || navigator.userAgent);

/** How the key of the shortcuts is written: « ⌘ » on a Mac, « Ctrl » elsewhere. */
export const modLabel = isMac ? "⌘" : "Ctrl";

/** Where the application keeps the codes of the user. */
export const secretStore = isMac ? "le trousseau de macOS" : "le coffre sécurisé de Windows";

/** The key of the shortcuts, alone: Cmd on a Mac, Ctrl elsewhere. */
export function isMod(event: KeyboardEvent | MouseEvent): boolean {
  if (event.altKey) return false;
  return isMac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
}

/** Writes the shortcuts of the page the way the system does. */
export function adaptShortcuts(): void {
  if (!isMac) return;
  for (const element of document.querySelectorAll("kbd, .pied")) {
    if (element.children.length || !element.textContent?.includes("Ctrl")) continue;
    element.textContent = element.textContent.replace(/\bCtrl\b/g, modLabel);
  }
}
