import { settingsGet, settingsSet } from "../api";
import { estDiscret, setDiscret } from "../format";

const KEY = "ui.discret";

/**
 * The discreet mode (§ 5.1 of PLAN-3): the D key, the box of the settings or the menu of the tray
 * hides the amounts of the user. `load` must run before anything is drawn.
 */
export function createDiscret(refreshAll: () => void) {
  function show(): void {
    document.body.classList.toggle("discret", estDiscret());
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
