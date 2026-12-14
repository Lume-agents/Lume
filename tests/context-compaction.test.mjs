import assert from "node:assert/strict";
import test from "node:test";

const {
  LEGACY_AUTO_COMPACT_KEY,
  LEGACY_CODEX_AUTO_COMPACT_KEY,
  LEGACY_CODEX_COMPACT_THRESHOLD_KEY,
  LEGACY_COMPACTION_MIGRATED_KEY,
  clampCodexCompactPercent,
  clampTokenThreshold,
  defaultContextCompactionSettings,
  formatTokenThreshold,
  heavyContextRenotifyDelta,
  isContextCompactionCustomized,
  mirrorLegacyContextCompaction,
  normalizeContextCompaction,
  parseTokenThresholdK,
  readLegacyContextCompaction,
  shouldShowHeavyContextWarning,
  shouldTriggerAutoCompaction,
} = await import("../src/lib/contextCompaction.ts");

const { sessionContextUsage } = await import("../src/lib/contextUsage.ts");

test("context compaction normalizes and clamps token and percent thresholds", () => {
  assert.deepEqual(normalizeContextCompaction(undefined), defaultContextCompactionSettings);
  assert.equal(clampTokenThreshold(5_000), 20_000);
  assert.equal(clampTokenThreshold(5_000_000), 1_000_000);
  assert.equal(clampTokenThreshold("not-a-number", 120_000), 120_000);
  assert.equal(clampCodexCompactPercent(10), 50);
  assert.equal(clampCodexCompactPercent(100), 95);
  assert.equal(parseTokenThresholdK("250", 150_000), 250_000);
  assert.equal(parseTokenThresholdK("10", 150_000), 20_000);
  assert.equal(parseTokenThresholdK("2000", 150_000), 1_000_000);
  assert.equal(formatTokenThreshold(150_000), "150k");
  assert.equal(formatTokenThreshold(1_000_000), "1M");
  assert.equal(isContextCompactionCustomized(defaultContextCompactionSettings), false);
  assert.equal(
    isContextCompactionCustomized({ ...defaultContextCompactionSettings, warningTokens: 200_000 }),
    true,
  );
});

test("heavy context warning respects custom token threshold and dismissal delta", () => {
  assert.equal(heavyContextRenotifyDelta(150_000), 100_000);
  assert.equal(heavyContextRenotifyDelta(60_000), 40_000);
  assert.equal(heavyContextRenotifyDelta(30_000), 25_000);

  // Works immediately even when threshold is below 100k (no stuck 100k floor when undismissed).
  assert.equal(
    shouldShowHeavyContextWarning({
      eligible: true,
      compacting: false,
      contextTokens: 60_000,
      warningTokens: 60_000,
      dismissedAtTokens: undefined,
    }),
    true,
  );
  assert.equal(
    shouldShowHeavyContextWarning({
      eligible: true,
      compacting: false,
      contextTokens: 59_999,
      warningTokens: 60_000,
      dismissedAtTokens: undefined,
    }),
    false,
  );
  // After dismissing at 60k, stays hidden until 60k + 40k = 100k.
  assert.equal(
    shouldShowHeavyContextWarning({
      eligible: true,
      compacting: false,
      contextTokens: 95_000,
      warningTokens: 60_000,
      dismissedAtTokens: 60_000,
    }),
    false,
  );
  assert.equal(
    shouldShowHeavyContextWarning({
      eligible: true,
      compacting: false,
      contextTokens: 100_000,
      warningTokens: 60_000,
      dismissedAtTokens: 60_000,
    }),
    true,
  );
});

test("auto-compaction respects configured token threshold and Codex percentage", () => {
  const settings = normalizeContextCompaction({
    warningTokens: 120_000,
    autoCompactEnabled: true,
    autoCompactTokens: 220_000,
    codexAutoCompactEnabled: true,
    codexAutoCompactPercent: 75,
  });

  assert.equal(
    shouldTriggerAutoCompaction({
      agent: "claude_code",
      compactsHeavyChats: true,
      contextTokens: 200_000,
      contextWindow: 1_000_000,
      contextPercent: 20,
      settings,
    }),
    false,
  );
  assert.equal(
    shouldTriggerAutoCompaction({
      agent: "claude_code",
      compactsHeavyChats: true,
      contextTokens: 220_000,
      contextWindow: 1_000_000,
      contextPercent: 22,
      settings,
    }),
    true,
  );
  assert.equal(
    shouldTriggerAutoCompaction({
      agent: "codex",
      compactsHeavyChats: false,
      contextTokens: 150_000,
      contextWindow: 200_000,
      contextPercent: 75,
      settings,
    }),
    true,
  );
  assert.equal(
    shouldTriggerAutoCompaction({
      agent: "codex",
      compactsHeavyChats: false,
      contextTokens: 140_000,
      contextWindow: 200_000,
      contextPercent: 70,
      settings,
    }),
    false,
  );
});

test("sessionContextUsage elevates meter to warn when reaching custom warningTokens", () => {
  const session = {
    agent: "claude_code",
    promptTokenUsage: [
      { turnId: "t1", totalTokens: 120_000, contextTokens: 120_000, contextWindow: 1_000_000, createdAt: 100 },
    ],
    activities: [],
  };
  assert.equal(sessionContextUsage(session)?.level, "ok");
  assert.equal(sessionContextUsage(session, 150_000)?.level, "ok");
  assert.equal(sessionContextUsage(session, 120_000)?.level, "warn");
});

test("legacy localStorage compaction keys migrate once and mirror back", () => {
  const map = new Map([
    [LEGACY_AUTO_COMPACT_KEY, "1"],
    [LEGACY_CODEX_AUTO_COMPACT_KEY, "1"],
    [LEGACY_CODEX_COMPACT_THRESHOLD_KEY, "70"],
  ]);
  const storage = {
    getItem: (key) => map.get(key) ?? null,
    setItem: (key, value) => map.set(key, value),
  };

  const migrated = readLegacyContextCompaction(storage);
  assert.deepEqual(migrated, {
    autoCompactEnabled: true,
    codexAutoCompactEnabled: true,
    codexAutoCompactPercent: 70,
  });

  mirrorLegacyContextCompaction(normalizeContextCompaction(migrated), storage);
  assert.equal(map.get(LEGACY_COMPACTION_MIGRATED_KEY), "1");
  assert.equal(readLegacyContextCompaction(storage), null);
});
