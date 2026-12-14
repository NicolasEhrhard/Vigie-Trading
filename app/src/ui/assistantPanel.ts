import {
  aiStatus,
  assistantReset,
  assistantSend,
  errorText,
  AI_BUSY,
  AI_NO_CODE,
  AI_NO_CONSENT,
  AI_NO_KEY,
  type AiStatus,
  type AssistantReply,
} from "../api";
import { nombre } from "../format";
import { costText, modelName, sourceList } from "./claudeCard";
import { notReady, type createClaudeDialogs } from "./claudeDialogs";
import { renderMarkdown } from "./markdown";

type Dialogs = ReturnType<typeof createClaudeDialogs>;

const BUSY_TEXT = "Claude répond encore à la question précédente. Réessaie dans un instant.";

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

/** The answer being waited for: its steps so far and its waiting line. */
interface Pending {
  bubble: HTMLElement;
  steps: HTMLElement;
  wait: HTMLElement;
}

/** The panel « Demander à Claude » (§ 7.5), on the right, above every view. */
export function createAssistantPanel(dialogs: Dialogs, onCounter: () => void) {
  const panel = find("#tiroir");
  const fil = find("#fil");
  const suggestions = find("#suggestions");
  const form = find<HTMLFormElement>("#formIa");
  const area = find<HTMLTextAreaElement>("#question");
  const send = find<HTMLButtonElement>("#envoyer");
  const report = (error: unknown) => console.error(error);

  /** Counts the conversations: an answer of an old one is dropped. */
  let epoch = 0;
  let waiting = false;
  let pending: Pending | null = null;

  const isOpen = () => panel.dataset.ouvert === "true";
  const open = () => {
    panel.dataset.ouvert = "true";
    area.focus();
  };
  const close = () => {
    panel.dataset.ouvert = "false";
  };

  function scrollDown(): void {
    fil.scrollTop = fil.scrollHeight;
  }

  function busy(value: boolean): void {
    waiting = value;
    send.disabled = value;
  }

  // ---- What the thread shows ----

  function showNotReady(status: AiStatus | null): void {
    const info = notReady(status);
    const bubble = node("div", "bulle-ia");
    const add = node("button", "bouton principal", info.action);
    add.type = "button";
    add.addEventListener("click", () => dialogs.openSettings().catch(report));
    const line = node("p");
    line.style.marginTop = "8px";
    line.append(add);
    bubble.append(node("p", "", `Pour utiliser Claude, ${info.title}.`), line);
    fil.append(bubble);
    scrollDown();
  }

  function answer(current: Pending, reply: AssistantReply): void {
    current.wait.remove();
    const text = node("div", "md");
    text.style.marginTop = "6px";
    text.append(renderMarkdown(reply.text));
    current.bubble.append(text);
    if (reply.sources.length) {
      const sources = node("div", "sources", "Sources");
      sources.append(sourceList(reply.sources, report));
      current.bubble.append(sources);
    }
    const used = `${modelName(reply.model)} · ${nombre(reply.tokens, 0)} jetons`;
    current.bubble.append(node("div", "meta-ia", `${used} · ${costText(reply.costUsd)}`));
  }

  function failed(current: Pending, error: unknown): void {
    const message = errorText(error);
    current.wait.remove();
    if (message === AI_NO_CONSENT) {
      // The user did not accept: the question was not sent.
      current.bubble.previousElementSibling?.remove();
      current.bubble.remove();
      if (!fil.childElementCount) suggestions.hidden = false;
      return;
    }
    if (message === AI_NO_KEY || message === AI_NO_CODE) {
      current.bubble.remove();
      aiStatus()
        .catch(() => null)
        .then(showNotReady)
        .catch(report);
      return;
    }
    current.bubble.append(node("div", "baisse", message === AI_BUSY ? BUSY_TEXT : message));
  }

  // ---- A question ----

  /** With `alone`, in a new conversation and with nothing for Claude to read. */
  async function ask(text: string, alone = false): Promise<void> {
    const question = text.trim();
    if (!question || waiting) return;
    // First the connection, then the consent.
    const status = await aiStatus().catch(() => null);
    if (status && !status.ready) {
      showNotReady(status);
      return;
    }
    if (!(await dialogs.ensureConsent())) return;
    if (alone) {
      // The core starts a new conversation too.
      epoch += 1;
      fil.replaceChildren();
    } else {
      area.value = "";
    }
    const mine = epoch;
    suggestions.hidden = true;
    // The comment of the mirror keeps its lines: what is sent can be read as it is.
    fil.append(node("div", alone ? "bulle-moi en-lignes" : "bulle-moi", question));
    const steps = node("div");
    steps.style.display = "grid";
    steps.style.gap = "4px";
    const wait = node("div", "etape en-cours", "Claude réfléchit…");
    const bubble = node("div", "bulle-ia");
    bubble.append(steps, wait);
    fil.append(bubble);
    const current: Pending = { bubble, steps, wait };
    pending = current;
    busy(true);
    scrollDown();
    try {
      const reply = await assistantSend(question, alone);
      if (mine === epoch) answer(current, reply);
    } catch (error) {
      if (mine === epoch) failed(current, error);
    } finally {
      if (mine === epoch) {
        busy(false);
        pending = null;
        scrollDown();
      }
    }
  }

  function reset(): void {
    epoch += 1;
    pending = null;
    busy(false);
    fil.replaceChildren();
    suggestions.hidden = false;
    assistantReset().catch(report);
  }

  form.addEventListener("submit", (event) => {
    event.preventDefault();
    void ask(area.value);
  });
  // Enter sends, Shift Enter adds a line.
  area.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      form.requestSubmit();
    }
  });
  suggestions.addEventListener("click", (event) => {
    const button = (event.target as Element).closest("button");
    // This one does not go through the conversation: it has its own dossier, on the sheet.
    if (button?.dataset.contre !== undefined) {
      close();
      onCounter();
    } else if (button?.textContent) void ask(button.textContent);
  });
  find("#tiroirNouvelle").addEventListener("click", reset);
  find("#tiroirReglages").addEventListener("click", () => dialogs.openSettings().catch(report));
  find("#tiroirFermer").addEventListener("click", close);

  return {
    isOpen,
    open,
    close,
    toggle(): void {
      if (isOpen()) close();
      else open();
    },
    /** The comment of the mirror: only this text is sent. Waits for an answer being written. */
    async comment(text: string): Promise<void> {
      open();
      await ask(text, true);
    },
    /** Opens with a question written but not sent. */
    prefill(text: string): void {
      area.value = text;
      open();
    },
    /** The core read something or searched the web for the answer being written. */
    step(label: string): void {
      if (!pending) return;
      pending.steps.append(node("div", "etape", label));
      scrollDown();
    },
  };
}
