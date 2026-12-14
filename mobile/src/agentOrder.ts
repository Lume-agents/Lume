export type AgentListPrefs = {
  pinnedIds: string[];
  customOrder: string[];
};

const MAX_STORED_IDS = 240;

export const emptyAgentListPrefs: AgentListPrefs = {
  pinnedIds: [],
  customOrder: [],
};

function dedupeIds(ids: unknown): string[] {
  if (!Array.isArray(ids)) return [];
  const seen = new Set<string>();
  const result: string[] = [];
  for (const raw of ids) {
    const id = typeof raw === "string" ? raw.trim() : "";
    if (!id || seen.has(id)) continue;
    seen.add(id);
    result.push(id);
    if (result.length >= MAX_STORED_IDS) break;
  }
  return result;
}

export function normalizeAgentListPrefs(raw: unknown): AgentListPrefs {
  if (!raw || typeof raw !== "object") return { pinnedIds: [], customOrder: [] };
  const record = raw as Record<string, unknown>;
  return {
    pinnedIds: dedupeIds(record.pinnedIds),
    customOrder: dedupeIds(record.customOrder),
  };
}

/**
 * Sorts sessions with pinned items always at the top, preserving custom drag order
 * within pinned and unpinned groups and falling back to the incoming snapshot order.
 */
export function sortMobileSessions<T extends { id: string }>(
  sessions: readonly T[],
  prefs: AgentListPrefs,
): T[] {
  if (sessions.length <= 1) return [...sessions];
  const pinnedSet = new Set(prefs.pinnedIds);
  const orderIndex = new Map<string, number>();
  prefs.customOrder.forEach((id, index) => orderIndex.set(id, index));
  const snapshotIndex = new Map<string, number>();
  sessions.forEach((session, index) => snapshotIndex.set(session.id, index));

  return [...sessions].sort((left, right) => {
    const leftPinned = pinnedSet.has(left.id) ? 0 : 1;
    const rightPinned = pinnedSet.has(right.id) ? 0 : 1;
    if (leftPinned !== rightPinned) return leftPinned - rightPinned;

    const leftCustom = orderIndex.get(left.id);
    const rightCustom = orderIndex.get(right.id);
    if (leftCustom !== undefined && rightCustom !== undefined) {
      return leftCustom - rightCustom;
    }
    if (leftCustom !== undefined) return -1;
    if (rightCustom !== undefined) return 1;

    return (snapshotIndex.get(left.id) ?? 0) - (snapshotIndex.get(right.id) ?? 0);
  });
}

/** Toggles pin status for a session, placing newly pinned sessions at the top of the pinned group. */
export function togglePinnedSession(
  prefs: AgentListPrefs,
  sessionId: string,
  allSessionIds: readonly string[],
): { prefs: AgentListPrefs; pinned: boolean } {
  const cleanId = sessionId.trim();
  if (!cleanId) return { prefs, pinned: false };

  const wasPinned = prefs.pinnedIds.includes(cleanId);
  const pinnedIds = wasPinned
    ? prefs.pinnedIds.filter((id) => id !== cleanId)
    : [cleanId, ...prefs.pinnedIds.filter((id) => id !== cleanId)];

  // Ensure every currently visible session has a deterministic slot in customOrder.
  const baseOrder = dedupeIds([...prefs.customOrder, ...allSessionIds]);
  const nextOrder = wasPinned
    ? baseOrder
    : [cleanId, ...baseOrder.filter((id) => id !== cleanId)];

  return {
    prefs: {
      pinnedIds: pinnedIds.slice(0, MAX_STORED_IDS),
      customOrder: nextOrder.slice(0, MAX_STORED_IDS),
    },
    pinned: !wasPinned,
  };
}

/**
 * Reorders `fromId` to the position of `toId` inside the same pin group (pinned among pinned,
 * unpinned among unpinned) so dragging never accidentally unpins or mixes pinned chats.
 */
export function reorderSessionInList(
  prefs: AgentListPrefs,
  allSessionIds: readonly string[],
  fromId: string,
  toId: string,
): AgentListPrefs {
  if (!fromId || !toId || fromId === toId) return prefs;
  const pinnedSet = new Set(prefs.pinnedIds);
  if (pinnedSet.has(fromId) !== pinnedSet.has(toId)) return prefs;

  // Build the current canonical sorted IDs across all sessions plus any saved historical IDs.
  const seeded = sortMobileSessions(
    dedupeIds([...allSessionIds, ...prefs.customOrder]).map((id) => ({ id })),
    prefs,
  ).map((item) => item.id);

  const fromIndex = seeded.indexOf(fromId);
  const toIndex = seeded.indexOf(toId);
  if (fromIndex < 0 || toIndex < 0 || fromIndex === toIndex) return prefs;

  const moved = [...seeded];
  const [item] = moved.splice(fromIndex, 1);
  moved.splice(toIndex, 0, item);

  const nextPinnedIds = pinnedSet.has(fromId)
    ? moved.filter((id) => pinnedSet.has(id))
    : prefs.pinnedIds;

  return {
    pinnedIds: nextPinnedIds.slice(0, MAX_STORED_IDS),
    customOrder: moved.slice(0, MAX_STORED_IDS),
  };
}
