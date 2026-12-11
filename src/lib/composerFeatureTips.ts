export type ComposerFeatureTipKind = "chats" | "files" | "commands";

export const COMPOSER_FEATURE_TIPS_STORAGE_KEY = "lume:composer-feature-tips-seen:v1";

export type ComposerTipStorage = Pick<Storage, "getItem" | "setItem">;

function defaultStorage(): ComposerTipStorage | null {
  if (typeof localStorage === "undefined") return null;
  return localStorage;
}

export function readSeenComposerTips(storage: ComposerTipStorage | null = defaultStorage()): Set<ComposerFeatureTipKind> {
  const seen = new Set<ComposerFeatureTipKind>();
  if (!storage) return seen;
  try {
    const raw = storage.getItem(COMPOSER_FEATURE_TIPS_STORAGE_KEY);
    if (!raw) return seen;
    const parsed: unknown = JSON.parse(raw);
    if (Array.isArray(parsed)) {
      for (const item of parsed) {
        if (item === "chats" || item === "files" || item === "commands") seen.add(item);
      }
    } else if (parsed && typeof parsed === "object") {
      for (const key of ["chats", "files", "commands"] as const) {
        if ((parsed as Record<string, unknown>)[key] === true) seen.add(key);
      }
    }
  } catch {
    // Ignore corrupt localStorage entries.
  }
  return seen;
}

export function hasSeenComposerTip(
  kind: ComposerFeatureTipKind,
  storage: ComposerTipStorage | null = defaultStorage(),
): boolean {
  return readSeenComposerTips(storage).has(kind);
}

export function markComposerTipSeen(
  kind: ComposerFeatureTipKind,
  storage: ComposerTipStorage | null = defaultStorage(),
): Set<ComposerFeatureTipKind> {
  const seen = readSeenComposerTips(storage);
  seen.add(kind);
  if (storage) {
    try {
      const payload: Record<string, boolean> = {};
      for (const key of seen) payload[key] = true;
      storage.setItem(COMPOSER_FEATURE_TIPS_STORAGE_KEY, JSON.stringify(payload));
    } catch {
      // Ignore storage quota / privacy mode errors.
    }
  }
  return seen;
}
