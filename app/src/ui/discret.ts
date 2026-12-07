import { settingsGet, settingsSet } from "../api";
import { estDiscret, setDiscret } from "../format";
import { eye } from "./eye";

const KEY = "ui.discret";

/**
 * The discreet mode (§ 5.1 of PLAN-3): the D key or the eye of the top bar hides the amounts of the
 * user. `load` must run before anything is drawn.
 */
export function createDiscret(refreshAll: () => void) {
  const button = document.querySelector<HTMLButtonElement>("#discret")!;

  function show(): void {
    const on = estDiscret();
    document.body.classList.toggle("discret", on);
    button.setAttribute("aria-pressed", String(on));
    button.title = on ? "Afficher les montants (D)" : "Masquer les montants (D)";
    button.replaceChildren(eye(on));
  }

  /** The core reads this copy for the tooltip and the menu of the tray. */
  function save(): void {
    settingsSet(KEY, estDiscret() ? "1" : "0").catch((error: unknown) => console.error(error));
  }

  function toggle(): void {
    setDiscret(!estDiscret());
    show();
    save();
    refreshAll();
  }

  button.addEventListener("click", toggle);

  return {
    async load(): Promise<void> {
      setDiscret((await settingsGet(KEY)) === "1");
      show();
      save();
    },
    toggle,
    /** Chosen from the menu of the tray: applied as a press on D. */
    apply(on: boolean): void {
      if (on !== estDiscret()) toggle();
    },
  };
}
