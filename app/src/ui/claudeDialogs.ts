import {
  aiConsent,
  aiRemoveKey,
  aiSetAccess,
  aiSetKey,
  aiSetOptions,
  aiStatus,
  aiTest,
  errorText,
  openLink,
  AI_NO_CODE,
  AI_NO_KEY,
  type AiAccess,
  type AiStatus,
} from "../api";
import { nombre } from "../format";
import { isMac, modLabel, secretStore } from "../platform";

const MODELS: { id: string; name: string; text: Record<AiAccess, string> }[] = [
  {
    id: "claude-opus-5-5",
    name: "Claude Opus 5.5",
    text: {
      api: "Analyses plus fouillées. Environ 0,10 à 0,30 $ par analyse.",
      subscription: "Analyses plus fouillées, mais atteint plus vite les limites de ton abonnement.",
    },
  },
  {
    id: "claude-sonnet-5-5",
    name: "Claude Sonnet 5.5",
    text: {
      api: "Plus rapide, environ deux fois moins cher.",
      subscription: "Plus rapide, et ménage les limites de ton abonnement.",
    },
  },
];
const ACCESSES: { id: AiAccess; name: string; text: string }[] = [
  {
    id: "subscription",
    name: "Mon abonnement Claude (Pro ou Max)",
    text: "Rien à payer en plus : les demandes comptent dans les limites de ton abonnement.",
  },
  {
    id: "api",
    name: "Une clé API",
    text: "Payante à l'usage, avec des crédits achetés sur console.anthropic.com.",
  },
];
const SETUP_GUIDE = "https://code.claude.com/docs/en/setup";
const INSTALL_COMMAND = isMac
  ? "curl -fsSL https://claude.ai/install.sh | bash"
  : "irm https://claude.ai/install.ps1 | iex";
const TERMINAL = isMac ? "le Terminal" : "PowerShell";
const OPEN_TERMINAL = isMac
  ? "Ouvre le Terminal : appuie sur Cmd + Espace, tape « Terminal », puis Entrée."
  : "Ouvre PowerShell : appuie sur la touche Windows, tape « PowerShell », puis Entrée.";
const PASTE = `colle-la dans ${TERMINAL} (${modLabel} + V), puis appuie sur Entrée`;
const COPIED_MS = 2000;

/**
 * A command of Claude Code, with the whole path of the program when it is known: the folder
 * of the installer is not always on the path of the terminal.
 */
function claudeCommand(program: string | undefined, args: string): string {
  if (!program) return `claude ${args}`;
  return isMac ? `"${program}" ${args}` : `& "${program}" ${args}`;
}
const CONFIRM_MS = 4000;

const find = <T extends HTMLElement>(selector: string) => document.querySelector<T>(selector)!;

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

function button(label: string, className = "bouton"): HTMLButtonElement {
  const created = node("button", className, label);
  created.type = "button";
  return created;
}

/** What to say, and on which button, while no request can be sent. */
export function notReady(status: AiStatus | null): { title: string; text: string; action: string } {
  if (status?.access === "api") {
    return {
      title: "ajoute ta clé API Anthropic",
      text: `Elle est enregistrée dans ${secretStore}, comme les identifiants de tes courtiers. Tu peux aussi passer par ton abonnement Claude, au choix dans les réglages.`,
      action: "Ajouter une clé API",
    };
  }
  if (status && !status.code.installed) {
    return {
      title: "installe Claude Code",
      text: "C'est le programme d'Anthropic qui relie l'application à ton abonnement Claude (Pro ou Max). Les réglages te guident pas à pas.",
      action: "Me guider",
    };
  }
  if (status?.code.paidKey) {
    return {
      title: "reconnecte Claude Code avec ton abonnement",
      text: "Il est connecté avec une clé payante. Les réglages montrent comment changer.",
      action: "Me guider",
    };
  }
  return {
    title: "connecte ton abonnement",
    text: "Claude Code doit être connecté à ton compte Claude. Les réglages te guident pas à pas.",
    action: "Me guider",
  };
}

/** A command to paste in the terminal, with the button that copies it. */
function commandBlock(text: string): HTMLElement {
  const block = node("span", "bloc-commande");
  const code = node("code", "commande", text);
  const copy = button("Copier");
  let timer: number | undefined;
  const say = (label: string) => {
    copy.textContent = label;
    window.clearTimeout(timer);
    timer = window.setTimeout(() => (copy.textContent = "Copier"), COPIED_MS);
  };
  copy.addEventListener("click", () => {
    navigator.clipboard.writeText(text).then(
      () => say("Copié"),
      () => {
        // The command stays selected, ready to be copied with the keyboard.
        window.getSelection()?.selectAllChildren(code);
        say(`Fais ${modLabel} + C`);
      },
    );
  });
  block.append(code, copy);
  return block;
}

/** Numbered steps, each a sentence followed by its command when it has one. */
function stepList(steps: [text: string, command?: string][]): HTMLOListElement {
  const list = node("ol", "etapes-guide");
  for (const [text, command] of steps) {
    const item = node("li", "", text);
    if (command) item.append(commandBlock(command));
    list.append(item);
  }
  return list;
}

/** The settings of Claude and the window that asks for the consent (§ 7.6). */
export function createClaudeDialogs() {
  const settings = find("#reglages");
  const consent = find("#consentement");
  const listeners: (() => void)[] = [];
  let replacing = false;
  let testResult: HTMLElement | null = null;
  let answer: ((accepted: boolean) => void) | null = null;

  const changed = () => listeners.forEach((listener) => listener());
  const report = (error: unknown) => console.error(error);

  function isOpen(dialog: HTMLElement): boolean {
    return dialog.dataset.ouvert === "true";
  }

  // ---- Settings ----

  /** A list of choices, each with a name and an explanation. */
  function choiceField(
    title: string,
    group: string,
    options: { id: string; name: string; text: string }[],
    chosen: string,
    choose: (id: string) => Promise<void>,
  ): HTMLElement {
    const field = node("div", "champ");
    field.append(node("span", "lib", title));
    const choices = node("div", "choix-modele");
    for (const option of options) {
      const label = node("label");
      const radio = node("input");
      radio.type = "radio";
      radio.name = group;
      radio.value = option.id;
      radio.checked = chosen === option.id;
      radio.addEventListener("change", () => {
        choose(option.id)
          .then(() => {
            changed();
            return render();
          })
          .catch(report);
      });
      const text = node("span");
      text.append(node("b", "", option.name), document.createElement("br"), option.text);
      label.append(radio, text);
      choices.append(label);
    }
    field.append(choices);
    return field;
  }

  function accessField(status: AiStatus): HTMLElement {
    return choiceField("Connexion", "connexion", ACCESSES, status.access, (id) => {
      testResult = null;
      return aiSetAccess(id as AiAccess);
    });
  }

  /** Claude Code: what is missing, and the commands that give it. */
  function codeField(status: AiStatus): HTMLElement {
    const field = node("div", "champ");
    field.append(node("span", "lib", "Claude Code"));
    const { code } = status;
    const line = (text: string, className = "") => node("span", className, text);
    const login = claudeCommand(code.program, "auth login");
    const browser = "Une page s'ouvre dans ton navigateur : connecte-toi avec ton compte Claude.";
    const verify = "Reviens ici et clique sur « Vérifier à nouveau ».";
    if (code.signedIn) {
      const plan = code.plan ? ` ${code.plan[0].toUpperCase()}${code.plan.slice(1)}` : "";
      field.append(line(`Connecté avec ton abonnement Claude${plan}.`, "ok"));
    } else if (!code.installed) {
      field.append(
        line("Claude Code, le programme d'Anthropic, n'est pas installé sur cet ordinateur. Il te faut un abonnement Claude Pro ou Max ; sans abonnement, choisis « Une clé API » ci-dessus."),
        line("Étape 1 sur 2 : l'installer.", "etape-guide"),
        stepList([
          [OPEN_TERMINAL],
          [`Copie cette commande, ${PASTE}.`, INSTALL_COMMAND],
          [`Attends la fin de l'installation. ${verify} La connexion (étape 2) s'affichera.`],
        ]),
      );
    } else if (code.paidKey) {
      field.append(
        line("Claude Code est connecté avec une clé payante, pas avec ton abonnement.", "baisse"),
        stepList([
          [OPEN_TERMINAL],
          [`Déconnecte la clé : copie cette commande, ${PASTE}.`, claudeCommand(code.program, "auth logout")],
          [`Puis fais de même avec celle-ci. ${browser}`, login],
          [verify],
        ]),
      );
    } else {
      field.append(
        line("Claude Code est installé mais pas connecté."),
        line("Étape 2 sur 2 : le connecter.", "etape-guide"),
        stepList([
          [OPEN_TERMINAL],
          [`Copie cette commande, ${PASTE}.`, login],
          [browser],
          [verify],
        ]),
      );
    }
    const check = button("Vérifier à nouveau");
    check.addEventListener("click", () => {
      check.disabled = true;
      check.textContent = "Vérification…";
      render(true).then(changed).catch(report);
    });
    const guide = button("Mode d'emploi", "lien");
    guide.addEventListener("click", () => openLink(SETUP_GUIDE).catch(report));
    const buttons = node("span");
    buttons.append(check, " ", guide);
    field.append(buttons);
    return field;
  }

  function keyField(status: AiStatus): HTMLElement {
    const field = node("div", "champ");
    field.append(node("span", "lib", "Clé API Anthropic"));
    if (status.hasKey && !replacing) {
      const hint = node("span");
      hint.append(
        `Clé enregistrée dans ${secretStore}, se terminant par `,
        node("span", "num", `…${status.keyHint ?? ""}`),
        ".",
      );
      const replace = button("Remplacer la clé");
      replace.addEventListener("click", () => {
        replacing = true;
        void render();
      });
      const remove = button("Supprimer la clé");
      let timer: number | undefined;
      remove.addEventListener("click", () => {
        if (timer === undefined) {
          remove.textContent = "Confirmer la suppression";
          timer = window.setTimeout(() => {
            timer = undefined;
            remove.textContent = "Supprimer la clé";
          }, CONFIRM_MS);
          return;
        }
        window.clearTimeout(timer);
        aiRemoveKey()
          .then(() => {
            testResult = null;
            changed();
            return render();
          })
          .catch(report);
      });
      const buttons = node("span");
      buttons.append(replace, " ", remove);
      field.append(hint, buttons);
      return field;
    }
    const input = node("input");
    input.type = "password";
    input.placeholder = "Colle ta clé API ici";
    input.autocomplete = "off";
    input.spellcheck = false;
    const save = button("Enregistrer", "bouton principal");
    const message = node("span", "baisse");
    const submit = () => {
      const value = input.value;
      if (!value.trim()) return;
      save.disabled = true;
      aiSetKey(value)
        .then(() => {
          // The key is not kept anywhere on the screen.
          input.value = "";
          replacing = false;
          testResult = null;
          changed();
          return render();
        })
        .catch((error) => {
          message.textContent = errorText(error);
          save.disabled = false;
        });
    };
    save.addEventListener("click", submit);
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        submit();
      }
    });
    const row = node("span");
    row.style.display = "flex";
    row.style.gap = "8px";
    input.style.flex = "1";
    row.append(input, save);
    if (replacing) {
      const cancel = button("Annuler");
      cancel.addEventListener("click", () => {
        replacing = false;
        void render();
      });
      row.append(cancel);
    }
    field.append(
      row,
      message,
      node("span", "tres-discret", "Une clé se crée sur console.anthropic.com, rubrique « API keys »."),
    );
    return field;
  }

  function modelField(status: AiStatus): HTMLElement {
    const options = MODELS.map((model) => ({ ...model, text: model.text[status.access] }));
    return choiceField("Modèle", "modele", options, status.model, (id) =>
      aiSetOptions(id, status.webSearch),
    );
  }

  function webField(status: AiStatus): HTMLElement {
    const label = node("label");
    label.style.display = "flex";
    label.style.gap = "8px";
    label.style.alignItems = "center";
    const box = node("input");
    box.type = "checkbox";
    box.checked = status.webSearch;
    box.style.accentColor = "var(--laiton)";
    box.addEventListener("change", () => {
      aiSetOptions(status.model, box.checked)
        .then(() => {
          changed();
          return render();
        })
        .catch(report);
    });
    label.append(box, " Autoriser Claude à chercher des actualités sur le web");
    return label;
  }

  function spendField(status: AiStatus): HTMLElement {
    const field = node("div", "champ");
    const count = status.monthRequests;
    const requests = `${count} demande${count > 1 ? "s" : ""}`;
    const spent = `≈ ${nombre(status.monthCostUsd)} $`;
    if (status.access === "api") {
      field.append(
        node("span", "lib", "Dépenses estimées ce mois-ci"),
        node("span", "num", `${spent} · ${requests}`),
      );
    } else {
      // What the key cost earlier in the month is still shown.
      const earlier = status.monthCostUsd > 0 ? ` · ${spent} avec la clé API` : "";
      field.append(
        node("span", "lib", "Demandes ce mois-ci"),
        node("span", "num", `${requests}${earlier}`),
      );
    }
    return field;
  }

  function testField(): HTMLElement {
    const row = node("div");
    const test = button("Tester la connexion");
    testResult ??= node("span");
    const result = testResult;
    test.addEventListener("click", () => {
      test.disabled = true;
      result.className = "tres-discret";
      result.textContent = "Test en cours…";
      aiTest()
        .then((text) => {
          result.className = "ok";
          result.textContent = text;
        })
        .catch((error) => {
          const text = errorText(error);
          result.className = "baisse";
          if (text === AI_NO_KEY) result.textContent = "Ajoute d'abord une clé API.";
          else if (text === AI_NO_CODE) result.textContent = "Installe d'abord Claude Code.";
          else result.textContent = text;
        })
        .finally(() => {
          test.disabled = false;
          changed();
        });
    });
    row.append(test, " ", result);
    return row;
  }

  /** `refresh` asks Claude Code again instead of using what it said a moment ago. */
  async function render(refresh = false): Promise<void> {
    const status = await aiStatus(refresh);
    const dialog = node("div", "dialogue");
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-label", "Réglages de Claude");
    const head = node("header");
    head.append(node("h2", "", "Réglages de Claude"));
    const body = node("div", "corps");
    body.append(
      accessField(status),
      status.access === "api" ? keyField(status) : codeField(status),
      modelField(status),
      webField(status),
      spendField(status),
      testField(),
    );
    const foot = node("footer");
    const close = button("Fermer");
    close.addEventListener("click", () => closeSettings());
    foot.append(close);
    dialog.append(head, body, foot);
    settings.replaceChildren(dialog);
  }

  function closeSettings(): void {
    settings.dataset.ouvert = "false";
    replacing = false;
    // Whatever was typed is dropped with the dialog.
    settings.replaceChildren();
  }

  settings.addEventListener("click", (event) => {
    if (event.target === settings) closeSettings();
  });

  // ---- Consent ----

  function closeConsent(accepted: boolean): void {
    consent.dataset.ouvert = "false";
    const reply = answer;
    answer = null;
    reply?.(accepted);
  }

  function buildConsent(access: AiAccess): void {
    const dialog = node("div", "dialogue");
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-label", "Avant d'utiliser Claude");
    const head = node("header");
    head.append(node("h2", "", "Avant d'utiliser Claude"));
    const body = node("div", "corps");
    const list = node("ul");
    for (const line of [
      "les noms, ISIN, quantités, prix de revient et valeurs de tes positions ;",
      "tes opérations et tes gains, quand ta question les demande ;",
      "les cours, chiffres clés, résultats et actualités du titre analysé ;",
      "les noms des titres de ta liste de suivi, quand ta question les demande.",
    ]) {
      list.append(node("li", "", line));
    }
    const terms =
      access === "api"
        ? [
            "Chaque demande est facturée sur ton compte Anthropic. Le coût estimé s'affiche après chaque réponse.",
          ]
        : [
            "La demande passe par Claude Code, qui y ajoute quelques informations sur cet ordinateur : version du système et chemin d'un dossier de l'application.",
            "Les données partent selon les conditions et les réglages de confidentialité de ton compte Claude. Vérifie sur claude.ai si tes échanges servent à améliorer les modèles.",
            "Chaque demande compte dans les limites de ton abonnement.",
          ];
    body.append(
      node("p", "", "Pour répondre, l'application envoie à Anthropic, l'éditeur de Claude :"),
      list,
      node(
        "p",
        "",
        "Elle n'envoie jamais ton numéro de téléphone, ton code PIN, tes numéros de compte ni ton IBAN.",
      ),
      ...terms.map((text) => node("p", "", text)),
    );
    const foot = node("footer");
    const cancel = button("Annuler");
    cancel.addEventListener("click", () => closeConsent(false));
    const accept = button("J'ai compris, continuer", "bouton principal");
    accept.addEventListener("click", () => {
      aiConsent()
        .then(() => {
          changed();
          closeConsent(true);
        })
        .catch((error) => {
          report(error);
          closeConsent(false);
        });
    });
    foot.append(cancel, accept);
    dialog.append(head, body, foot);
    consent.replaceChildren(dialog);
    accept.focus();
  }

  consent.addEventListener("click", (event) => {
    if (event.target === consent) closeConsent(false);
  });

  return {
    /** The settings of Claude. */
    async openSettings(): Promise<void> {
      replacing = false;
      // The user may just have signed in: ask again while nothing is ready.
      const status = await aiStatus();
      await render(status.access === "subscription" && !status.ready);
      settings.dataset.ouvert = "true";
    },
    /** True once the user accepted, now or before; false when they cancel. */
    async ensureConsent(): Promise<boolean> {
      // Each way of connecting is accepted on its own: always ask the core.
      const status = await aiStatus();
      if (status.consent) return true;
      if (isOpen(consent)) return false;
      return new Promise<boolean>((resolve) => {
        answer = resolve;
        buildConsent(status.access);
        consent.dataset.ouvert = "true";
      });
    },
    /** Escape closes the dialog on top; tells whether there was one. */
    closeTop(): boolean {
      if (isOpen(consent)) {
        closeConsent(false);
        return true;
      }
      if (isOpen(settings)) {
        closeSettings();
        return true;
      }
      return false;
    },
    isOpen: () => isOpen(settings) || isOpen(consent),
    /** Called when the connection, the model, the web search or the consent changed. */
    onChange(listener: () => void): void {
      listeners.push(listener);
    },
  };
}
