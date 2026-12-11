import type { ComposerTriggers } from "$lib/domain";
// @ts-expect-error Node runs the same source in focused mention tests.
import { defaultComposerTriggers, escapeRegExp, normalizeComposerTriggers } from "./composerTriggers.ts";

export type MentionKind = "chat" | "file";

/** The mention token being typed at the caret (either a chat or a file/folder). */
export type MentionQuery = {
  kind: MentionKind;
  trigger: string;
  start: number;
  query: string;
};

export function mentionAtCaret(
  text: string,
  caret: number,
  triggers?: Partial<ComposerTriggers> | null,
): MentionQuery | null {
  const resolved = normalizeComposerTriggers(triggers ?? defaultComposerTriggers);
  const before = text.slice(0, caret);
  const candidates: Array<[MentionKind, string]> = [
    ["chat", resolved.chats],
    ["file", resolved.files],
  ];
  for (const [kind, trigger] of candidates) {
    const escaped = escapeRegExp(trigger);
    const pattern = new RegExp(`(^|\\s)${escaped}([^\\s${escaped}]*)$`);
    const match = pattern.exec(before);
    if (match) {
      return {
        kind,
        trigger,
        start: before.length - match[2].length - trigger.length,
        query: match[2],
      };
    }
  }
  return null;
}

/**
 * Goes up one folder inside a file mention token: `#src/lib/` becomes `#src/`, and `#src/` the top level `#`.
 * Null when the token is not a file mention or has no folder to leave, so the arrow key keeps moving the caret.
 */
export function parentMention(
  text: string,
  caret: number,
  mention: MentionQuery,
): { text: string; caret: number } | null {
  if (mention.kind !== "file") return null;
  const folder = mention.query.replace(/\/+$/, "");
  if (!mention.query.includes("/")) return null;
  const parent = folder.includes("/") ? folder.slice(0, folder.lastIndexOf("/") + 1) : "";
  const prefixLength = mention.trigger.length;
  const tokenEnd = mention.start + prefixLength + mention.query.length;
  if (caret !== tokenEnd) return null;
  const value = `${text.slice(0, mention.start + prefixLength)}${parent}${text.slice(tokenEnd)}`;
  return { text: value, caret: mention.start + prefixLength + parent.length };
}

/** Replaces the typed token with `<trigger><target>`; completed items get a trailing space, folders keep completing. */
export function applyMention(
  text: string,
  caret: number,
  mention: MentionQuery,
  target: string,
  keepOpen: boolean,
): { text: string; caret: number } {
  const after = text.slice(caret).replace(/^[^\s]*/, "");
  const inserted = `${mention.trigger}${target}${keepOpen || after.startsWith(" ") ? "" : " "}`;
  const value = `${text.slice(0, mention.start)}${inserted}${after}`;
  return { text: value, caret: mention.start + inserted.length };
}

/** Inserts a chat mention token at the caret (used when dragging a chat onto the composer). */
export function insertChatMentionText(
  text: string,
  caret: number,
  trigger: string,
  handle: string,
): { text: string; caret: number } {
  const safeCaret = Math.max(0, Math.min(text.length, caret));
  const before = text.slice(0, safeCaret);
  const after = text.slice(safeCaret);
  const leadingSpace = before.length > 0 && !/\s$/.test(before) ? " " : "";
  const trailingSpace = after.startsWith(" ") ? "" : " ";
  const inserted = `${leadingSpace}${trigger}${handle}${trailingSpace}`;
  return {
    text: `${before}${inserted}${after}`,
    caret: safeCaret + inserted.length,
  };
}

/** Turns a chat title into a compact, readable mention handle without spaces. */
export function chatMentionHandle(name: string): string {
  const cleaned = name
    .trim()
    .replace(/\s+/g, "-")
    .replace(/[^\p{L}\p{N}._-]/gu, "")
    .replace(/-+/g, "-")
    .replace(/^-|-$/g, "");
  return (cleaned || "chat").slice(0, 32);
}

/** Rewrites selected file mentions from a custom file trigger (e.g. `#src/app.ts`) to `@src/app.ts` for agent CLIs. */
export function normalizeFileTriggerForCli(
  text: string,
  fileTrigger: string,
  selectedPaths: Iterable<string>,
): string {
  if (!fileTrigger || fileTrigger === "@") return text;
  const paths = [...new Set([...selectedPaths].map((path) => path.trim()).filter(Boolean))]
    .sort((left, right) => right.length - left.length);
  if (!paths.length) return text;
  let result = text;
  for (const path of paths) {
    const pattern = new RegExp(`(^|\\s)${escapeRegExp(fileTrigger)}(${escapeRegExp(path)})(?=$|\\s|[),.;:!?])`, "g");
    result = result.replace(pattern, "$1@$2");
  }
  return result;
}

/** The search after `<trigger>note:`, or null when the token is not a note search. */
export function noteMentionQuery(mention: MentionQuery | null): string | null {
  if (!mention || !/^note:/i.test(mention.query)) return null;
  return mention.query.slice(5);
}

/** Drops the typed token, for a mention that attaches something instead of writing it. */
export function removeMention(text: string, caret: number, mention: MentionQuery): { text: string; caret: number } {
  const after = text.slice(caret).replace(/^[^\s]*/, "");
  const before = text.slice(0, mention.start);
  const value = before.endsWith(" ") && after.startsWith(" ") ? `${before}${after.slice(1)}` : `${before}${after}`;
  return { text: value, caret: mention.start };
}
