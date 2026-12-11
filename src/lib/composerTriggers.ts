import type { ComposerTriggers } from "$lib/domain";

export type ComposerTriggerKey = keyof ComposerTriggers;

export const defaultComposerTriggers: ComposerTriggers = {
  chats: "@",
  files: "#",
  commands: "/",
};

export const composerTriggerKeys: ComposerTriggerKey[] = ["chats", "files", "commands"];

/** Single printable non-alphanumeric ASCII symbol allowed as a composer trigger. */
export function isValidComposerTrigger(value: string): boolean {
  if (typeof value !== "string" || value.length !== 1) return false;
  const code = value.charCodeAt(0);
  if (code < 0x21 || code > 0x7e) return false;
  return !/[A-Za-z0-9]/.test(value);
}

/** Normalizes partial or legacy preferences into distinct, valid single-char triggers. */
export function normalizeComposerTriggers(
  triggers?: Partial<ComposerTriggers> | null,
): ComposerTriggers {
  const candidates: ComposerTriggers = {
    chats: isValidComposerTrigger(triggers?.chats ?? "") ? triggers!.chats! : defaultComposerTriggers.chats,
    files: isValidComposerTrigger(triggers?.files ?? "") ? triggers!.files! : defaultComposerTriggers.files,
    commands: isValidComposerTrigger(triggers?.commands ?? "") ? triggers!.commands! : defaultComposerTriggers.commands,
  };
  const used = new Set<string>();
  const resolved = { ...defaultComposerTriggers };
  for (const key of composerTriggerKeys) {
    const candidate = candidates[key];
    if (!used.has(candidate)) {
      resolved[key] = candidate;
      used.add(candidate);
      continue;
    }
    const fallback = defaultComposerTriggers[key];
    if (!used.has(fallback)) {
      resolved[key] = fallback;
      used.add(fallback);
      continue;
    }
    for (const symbol of ["@", "#", "/", "!", "$", "+", "~", ":", "%", "&"]) {
      if (!used.has(symbol)) {
        resolved[key] = symbol;
        used.add(symbol);
        break;
      }
    }
  }
  return resolved;
}

export function validateComposerTriggers(triggers: ComposerTriggers): string | null {
  const seen = new Set<string>();
  for (const key of composerTriggerKeys) {
    const value = triggers[key];
    if (!isValidComposerTrigger(value)) {
      return "Use a single symbol (like @, #, /, ! or $) for each trigger.";
    }
    if (seen.has(value)) {
      return "Each composer trigger must use a different symbol.";
    }
    seen.add(value);
  }
  return null;
}

export function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}
