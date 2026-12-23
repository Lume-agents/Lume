import type { HubEventEnvelope, HubSession, HubSnapshot } from "$lib/hubProtocol";

type ListPatch = { ids?: string[]; items: Array<{ id: string }> };

/** The changes that turn an earlier snapshot into the current one (`SnapshotPatch` in mobile_updates.rs). */
export type SnapshotPatch = {
  /** The stream message whose snapshot this one builds on. */
  base: number;
  fields: Record<string, unknown>;
  /** Every session, in order. One that is not here is gone. */
  sessionIds: string[];
  sessions: Array<{
    id: string;
    fields: Record<string, unknown>;
    removed?: string[];
    lists?: Record<string, ListPatch>;
  }>;
};

/** An update as Android hands it over, already applied there: revisions tell whether the page has the same base. */
export type NativePatch = {
  computerId?: string | null;
  isPrimary?: boolean;
  baseRevision: number;
  revision: number;
  patch: SnapshotPatch;
  events?: HubEventEnvelope[];
};

/** The list with the changed items in place; null when an item it needs is not on this phone. */
function patchList(current: unknown, patch: ListPatch): unknown[] | null {
  const before = Array.isArray(current) ? (current as Array<{ id: string }>) : [];
  const items = new Map(before.map((item) => [item.id, item]));
  for (const item of patch.items) items.set(item.id, item);
  const list = (patch.ids ?? before.map((item) => item.id)).map((id) => items.get(id));
  return list.includes(undefined) ? null : list;
}

/**
 * The snapshot after `patch`. What did not change keeps its identity, so only the conversation that did is drawn
 * again. Null when something is missing here and the whole snapshot must be asked for.
 */
export function applySnapshotPatch(snapshot: HubSnapshot, patch: SnapshotPatch): HubSnapshot | null {
  const sessions = new Map<string, HubSession>((snapshot.sessions ?? []).map((session) => [session.id, session]));
  for (const change of patch.sessions) {
    const next: Record<string, unknown> = { ...sessions.get(change.id), ...change.fields };
    for (const field of change.removed ?? []) delete next[field];
    for (const [name, list] of Object.entries(change.lists ?? {})) {
      const items = patchList(next[name], list);
      if (!items) return null;
      next[name] = items;
    }
    sessions.set(change.id, next as unknown as HubSession);
  }
  const ordered = patch.sessionIds.map((id) => sessions.get(id));
  if (ordered.includes(undefined)) return null;
  return { ...snapshot, ...patch.fields, sessions: ordered as HubSession[] };
}
