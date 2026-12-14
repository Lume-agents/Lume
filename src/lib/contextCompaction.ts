import type { ContextCompactionSettings } from "./domain";

export const MIN_CONTEXT_TOKEN_THRESHOLD = 20_000;
export const MAX_CONTEXT_TOKEN_THRESHOLD = 1_000_000;
export const MIN_CODEX_COMPACT_PERCENT = 50;
export const MAX_CODEX_COMPACT_PERCENT = 95;

export const CONTEXT_WARNING_TOKEN_PRESETS = [80_000, 100_000, 150_000, 200_000, 300_000, 500_000] as const;
export const AUTO_COMPACT_TOKEN_PRESETS = [100_000, 150_000, 200_000, 300_000, 500_000] as const;

export const LEGACY_AUTO_COMPACT_KEY = "lume-auto-compact-v1";
export const LEGACY_CODEX_AUTO_COMPACT_KEY = "lume-codex-auto-compact";
export const LEGACY_CODEX_COMPACT_THRESHOLD_KEY = "lume-codex-compact-threshold";
export const LEGACY_COMPACTION_MIGRATED_KEY = "lume-context-compaction-migrated-v1";

export const defaultContextCompactionSettings: ContextCompactionSettings = {
  warningTokens: 150_000,
  autoCompactEnabled: false,
  autoCompactTokens: 150_000,
  codexAutoCompactEnabled: false,
  codexAutoCompactPercent: 85,
};

export function clampTokenThreshold(value: unknown, fallback = defaultContextCompactionSettings.warningTokens): number {
  const numeric = typeof value === "number" ? value : Number(value);
  if (!Number.isFinite(numeric) || numeric <= 0) return fallback;
  return Math.min(MAX_CONTEXT_TOKEN_THRESHOLD, Math.max(MIN_CONTEXT_TOKEN_THRESHOLD, Math.round(numeric)));
}

export function clampCodexCompactPercent(value: unknown, fallback = defaultContextCompactionSettings.codexAutoCompactPercent): number {
  const numeric = typeof value === "number" ? value : Number(value);
  if (!Number.isFinite(numeric) || numeric <= 0) return fallback;
  return Math.min(MAX_CODEX_COMPACT_PERCENT, Math.max(MIN_CODEX_COMPACT_PERCENT, Math.round(numeric)));
}

export function normalizeContextCompaction(
  input?: Partial<ContextCompactionSettings> | null,
): ContextCompactionSettings {
  return {
    warningTokens: clampTokenThreshold(input?.warningTokens, defaultContextCompactionSettings.warningTokens),
    autoCompactEnabled: Boolean(input?.autoCompactEnabled ?? defaultContextCompactionSettings.autoCompactEnabled),
    autoCompactTokens: clampTokenThreshold(input?.autoCompactTokens, defaultContextCompactionSettings.autoCompactTokens),
    codexAutoCompactEnabled: Boolean(input?.codexAutoCompactEnabled ?? defaultContextCompactionSettings.codexAutoCompactEnabled),
    codexAutoCompactPercent: clampCodexCompactPercent(
      input?.codexAutoCompactPercent,
      defaultContextCompactionSettings.codexAutoCompactPercent,
    ),
  };
}

export function isContextCompactionCustomized(settings: ContextCompactionSettings): boolean {
  const normalized = normalizeContextCompaction(settings);
  return (
    normalized.warningTokens !== defaultContextCompactionSettings.warningTokens
    || normalized.autoCompactEnabled !== defaultContextCompactionSettings.autoCompactEnabled
    || normalized.autoCompactTokens !== defaultContextCompactionSettings.autoCompactTokens
    || normalized.codexAutoCompactEnabled !== defaultContextCompactionSettings.codexAutoCompactEnabled
    || normalized.codexAutoCompactPercent !== defaultContextCompactionSettings.codexAutoCompactPercent
  );
}

/** Converts an input in thousands of tokens (e.g. 150 -> 150_000) into a clamped token count. */
export function parseTokenThresholdK(valueK: number | string, fallbackTokens: number): number {
  const numeric = typeof valueK === "number" ? valueK : Number(String(valueK).trim());
  if (!Number.isFinite(numeric) || numeric <= 0) return clampTokenThreshold(fallbackTokens);
  return clampTokenThreshold(Math.round(numeric * 1_000), fallbackTokens);
}

export function formatTokenThreshold(tokens: number): string {
  const clamped = clampTokenThreshold(tokens);
  if (clamped >= 1_000_000) {
    const millions = clamped / 1_000_000;
    return Number.isInteger(millions) ? `${millions}M` : `${millions.toFixed(1)}M`;
  }
  return `${Math.round(clamped / 1_000)}k`;
}

/** Additional tokens needed before re-showing a dismissed warning banner (100k at the 150k default). */
export function heavyContextRenotifyDelta(warningTokens: number): number {
  const clamped = clampTokenThreshold(warningTokens);
  return Math.min(100_000, Math.max(25_000, Math.round((clamped * 2) / 3)));
}

export function shouldShowHeavyContextWarning(options: {
  eligible: boolean;
  compacting: boolean;
  contextTokens: number;
  warningTokens: number;
  dismissedAtTokens?: number | null;
}): boolean {
  if (!options.eligible || options.compacting) return false;
  const threshold = clampTokenThreshold(options.warningTokens);
  if (!Number.isFinite(options.contextTokens) || options.contextTokens < threshold) return false;
  const dismissedAt = options.dismissedAtTokens ?? 0;
  if (dismissedAt <= 0) return true;
  return options.contextTokens >= dismissedAt + heavyContextRenotifyDelta(threshold);
}

export function shouldTriggerAutoCompaction(options: {
  agent: string;
  compactsHeavyChats: boolean;
  contextTokens: number;
  contextWindow: number;
  contextPercent: number;
  settings: ContextCompactionSettings;
}): boolean {
  const settings = normalizeContextCompaction(options.settings);
  if (options.compactsHeavyChats) {
    return settings.autoCompactEnabled && options.contextTokens >= settings.autoCompactTokens;
  }
  if (options.agent === "codex") {
    return (
      settings.codexAutoCompactEnabled
      && options.contextWindow > 0
      && options.contextPercent >= settings.codexAutoCompactPercent
    );
  }
  return false;
}

/** Reads legacy localStorage compaction keys once so pre-existing user preferences migrate smoothly. */
export function readLegacyContextCompaction(
  storage: Pick<Storage, "getItem"> | null | undefined,
): Partial<ContextCompactionSettings> | null {
  if (!storage) return null;
  try {
    if (storage.getItem(LEGACY_COMPACTION_MIGRATED_KEY) === "1") return null;
    const rawAuto = storage.getItem(LEGACY_AUTO_COMPACT_KEY);
    const rawCodexAuto = storage.getItem(LEGACY_CODEX_AUTO_COMPACT_KEY);
    const rawCodexThreshold = storage.getItem(LEGACY_CODEX_COMPACT_THRESHOLD_KEY);
    const patch: Partial<ContextCompactionSettings> = {};
    let found = false;
    if (rawAuto === "1") {
      patch.autoCompactEnabled = true;
      found = true;
    }
    if (rawCodexAuto === "1") {
      patch.codexAutoCompactEnabled = true;
      found = true;
    }
    if (rawCodexThreshold != null && rawCodexThreshold.trim() !== "") {
      const parsed = clampCodexCompactPercent(rawCodexThreshold);
      if (parsed !== defaultContextCompactionSettings.codexAutoCompactPercent) {
        patch.codexAutoCompactPercent = parsed;
        found = true;
      }
    }
    return found ? patch : null;
  } catch {
    return null;
  }
}

export function mirrorLegacyContextCompaction(
  settings: ContextCompactionSettings,
  storage: Pick<Storage, "setItem"> | null | undefined,
): void {
  if (!storage) return;
  try {
    const normalized = normalizeContextCompaction(settings);
    storage.setItem(LEGACY_AUTO_COMPACT_KEY, normalized.autoCompactEnabled ? "1" : "0");
    storage.setItem(LEGACY_CODEX_AUTO_COMPACT_KEY, normalized.codexAutoCompactEnabled ? "1" : "0");
    storage.setItem(LEGACY_CODEX_COMPACT_THRESHOLD_KEY, String(normalized.codexAutoCompactPercent));
    storage.setItem(LEGACY_COMPACTION_MIGRATED_KEY, "1");
  } catch {
    // Ignore storage quota or private-mode errors.
  }
}
