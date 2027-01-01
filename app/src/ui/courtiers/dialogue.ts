// The dialog of connection: the list of the brokers Vigie reads, then the form of one of them.
import { catalogueList, type CatalogueEntry } from "../../api";
import { refreshConnections } from "../../marche";
import { createForm, hasForm, type ConnectionForm } from "../connexions/formulaires";
import { cards } from "./choix";
import { ACCESS, button, dot, FAMILY, node, report } from "./commun";

/** What a dialog of connection shows: the list of the brokers, or the form of one. */
type Dialog = { step: "list" } | { step: "form"; code: string; fromList: boolean };

/** `onOpen` is told when a form opens, `onDone` the connection a form has set up. */
export function createDialogue(onOpen: () => void, onDone: (connection: string) => void) {
  const veil = document.querySelector<HTMLElement>("#voileCourtiers")!;
  const dialogBox = document.querySelector<HTMLElement>("#dialogueCourtiers")!;
  let dialog: Dialog | null = null;
  let catalogue: CatalogueEntry[] = [];
  const forms = new Map<string, ConnectionForm>();

  function formOf(code: string): ConnectionForm {
    let form = forms.get(code);
    if (!form) {
      form = createForm(code, { onChange: syncDialog, onDone: opened });
      forms.set(code, form);
    }
    return form;
  }

  function openAdd(): void {
    dialog = { step: "list" };
    catalogueList()
      .then((list) => {
        catalogue = list;
        renderDialog();
      })
      .catch(report);
    renderDialog();
  }

  function openForm(code: string, fromList: boolean): void {
    onOpen();
    dialog = { step: "form", code, fromList };
    formOf(code).show?.();
    renderDialog();
  }

  /** A form did its work: the space of its connection opens. */
  function opened(connection: string): void {
    dialog = null;
    renderDialog();
    onDone(connection);
  }

  function closeDialog(): void {
    const left = dialog;
    dialog = null;
    if (left?.step === "form") formOf(left.code).close?.();
    renderDialog();
  }

  /** The form shows another step, or none: a form with nothing left to ask closes by itself. */
  function syncDialog(): void {
    if (dialog?.step !== "form") return;
    const { code } = dialog;
    if (formOf(code).hasStep()) return;
    const connected = cards().find((one) => one.broker === code);
    if (connected?.status === "UP_TO_DATE" || connected?.status === "CONNECTING") {
      closeDialog();
      refreshConnections().catch(report);
    }
  }

  function dialogHeader(title: string): HTMLElement {
    const head = node("header");
    const heading = node("h2", "", title);
    heading.id = "dialogueCourtiersTitre";
    const close = button("×", "fermer", closeDialog);
    close.setAttribute("aria-label", "Fermer");
    head.append(heading, close);
    return head;
  }

  function entryCard(entry: CatalogueEntry): HTMLElement {
    const usable = entry.available && hasForm(entry.code);
    const card = node("button", "carte-choix");
    card.type = "button";
    card.disabled = !usable;
    const families = entry.capabilities.families.map((one) => FAMILY[one]).join(" · ");
    card.append(
      dot(entry.code, entry.name, entry.colour, true),
      node("span", "titre", entry.name),
      node("span", "sous", families),
      node(
        "span",
        "etiquette",
        !entry.available
          ? "Déjà connecté"
          : !hasForm(entry.code)
            ? "Pas encore disponible"
            : ACCESS[entry.capabilities.access],
      ),
    );
    if (usable) card.addEventListener("click", () => openForm(entry.code, true));
    return card;
  }

  function renderDialog(): void {
    veil.hidden = dialog === null;
    if (dialog === null) return;
    if (dialog.step === "list") {
      const body = node("div", "corps");
      body.append(
        node("p", "", "Choisis le courtier à ajouter. Chacun garde son espace : rien ne se mélange."),
      );
      const choices = node("div", "choix");
      choices.append(...catalogue.map(entryCard));
      body.append(choices);
      dialogBox.replaceChildren(dialogHeader("Connecter un courtier"), body);
      return;
    }
    const { code, fromList } = dialog;
    const name =
      catalogue.find((entry) => entry.code === code)?.name ??
      cards().find((card) => card.broker === code)?.brokerName ??
      "";
    const body = node("div", "corps");
    body.append(formOf(code).element);
    if (fromList) {
      body.append(
        button("‹ Retour", "retour", () => {
          dialog = { step: "list" };
          formOf(code).close?.();
          renderDialog();
        }),
      );
    }
    const setUp = cards().some((card) => card.broker === code);
    const title = formOf(code).title?.(setUp) ?? (name ? `Connexion à ${name}` : "Connexion");
    dialogBox.replaceChildren(dialogHeader(title), body);
  }

  // A file dropped beside the zone of a form must not replace the page of Vigie by its content.
  for (const type of ["dragover", "drop"] as const) {
    document.addEventListener(type, (event) => {
      if (event.dataTransfer?.types.includes("Files")) event.preventDefault();
    });
  }
  veil.addEventListener("click", (event) => {
    if (event.target === veil) closeDialog();
  });

  return {
    /** Offers a broker to connect. */
    openAdd,
    openForm: (code: string) => openForm(code, false),
    isOpen: () => dialog !== null,
    /** Tells whether it was open. */
    close(): boolean {
      if (dialog === null) return false;
      closeDialog();
      return true;
    },
    /** The connections were read again. */
    sync: syncDialog,
  };
}
