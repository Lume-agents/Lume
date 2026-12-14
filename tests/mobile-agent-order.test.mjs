import test from "node:test";
import assert from "node:assert/strict";
import {
  emptyAgentListPrefs,
  normalizeAgentListPrefs,
  reorderSessionInList,
  sortMobileSessions,
  togglePinnedSession,
} from "../mobile/src/agentOrder.ts";

const makeSessions = (...ids) => ids.map((id) => ({ id }));

test("sortMobileSessions places pinned sessions first and preserves custom order", () => {
  const sessions = makeSessions("a", "b", "c", "d");
  const prefs = {
    pinnedIds: ["c"],
    customOrder: ["c", "d", "a", "b"],
  };
  assert.deepEqual(
    sortMobileSessions(sessions, prefs).map((s) => s.id),
    ["c", "d", "a", "b"],
  );
});

test("togglePinnedSession pins to top and unpins cleanly", () => {
  const ids = ["a", "b", "c"];
  const pinned1 = togglePinnedSession(emptyAgentListPrefs, "c", ids);
  assert.equal(pinned1.pinned, true);
  assert.deepEqual(
    sortMobileSessions(makeSessions(...ids), pinned1.prefs).map((s) => s.id),
    ["c", "a", "b"],
  );

  const pinned2 = togglePinnedSession(pinned1.prefs, "b", ["c", "a", "b"]);
  assert.equal(pinned2.pinned, true);
  assert.deepEqual(
    sortMobileSessions(makeSessions(...ids), pinned2.prefs).map((s) => s.id),
    ["b", "c", "a"],
  );

  const unpinned = togglePinnedSession(pinned2.prefs, "b", ["b", "c", "a"]);
  assert.equal(unpinned.pinned, false);
  assert.deepEqual(
    sortMobileSessions(makeSessions(...ids), unpinned.prefs).map((s) => s.id),
    ["c", "b", "a"],
  );
});

test("reorderSessionInList reorders within the same pin group only", () => {
  const ids = ["p1", "p2", "u1", "u2", "u3"];
  let prefs = {
    pinnedIds: ["p1", "p2"],
    customOrder: [...ids],
  };

  // Drag u3 up to u1 inside unpinned group
  prefs = reorderSessionInList(prefs, ids, "u3", "u1");
  assert.deepEqual(
    sortMobileSessions(makeSessions(...ids), prefs).map((s) => s.id),
    ["p1", "p2", "u3", "u1", "u2"],
  );

  // Drag p2 up to p1 inside pinned group
  prefs = reorderSessionInList(prefs, ids, "p2", "p1");
  assert.deepEqual(
    sortMobileSessions(makeSessions(...ids), prefs).map((s) => s.id),
    ["p2", "p1", "u3", "u1", "u2"],
  );

  // Cross-group drag (unpinned onto pinned) is ignored so dragging never accidentally pins/unpins
  const unchanged = reorderSessionInList(prefs, ids, "u3", "p1");
  assert.deepEqual(unchanged, prefs);
});

test("normalizeAgentListPrefs deduplicates and ignores malformed entries", () => {
  const normalized = normalizeAgentListPrefs({
    pinnedIds: ["a", "a", "", 42, " b "],
    customOrder: ["b", "a", "b"],
  });
  assert.deepEqual(normalized, {
    pinnedIds: ["a", "b"],
    customOrder: ["b", "a"],
  });
});
