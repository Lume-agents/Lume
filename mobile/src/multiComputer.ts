import type { HubSession } from "$lib/hubProtocol";
import type { SavedComputer } from "./savedComputers";

export type MobileSession = HubSession & {
  computerId: string;
  computerName: string;
  rawSessionId: string;
};

export type SessionRouteTarget = {
  computerId: string;
  rawSessionId: string;
};

/** The merged form of each session, reused while the session is the same object, so an unchanged chat stays the same. */
const merged = new WeakMap<HubSession, MobileSession>();

export type ComputerRuntimeState = {
  id: string;
  name: string;
  status: "online" | "connecting" | "offline";
  transport: "lan" | "relay" | null;
  label: string;
  scopes: string[];
  deviceName?: string;
  sessionCount: number;
  activeCount: number;
  attentionCount: number;
};

export type ComputerSessionsInput = {
  computerId: string;
  computerName: string;
  sessions: HubSession[];
};

export const MAX_MONITORED_COMPUTERS = 6;

export function normalizeMonitoredIds(
  ids: Iterable<string>,
  saved: SavedComputer[],
  activeId: string | null,
  max = MAX_MONITORED_COMPUTERS,
): string[] {
  const valid = new Set(saved.filter((item) => !item.revoked).map((item) => item.id));
  const result: string[] = [];
  const push = (id: string | null | undefined) => {
    const clean = String(id || "").trim();
    if (!clean || !valid.has(clean) || result.includes(clean)) return;
    result.push(clean);
  };
  push(activeId);
  for (const id of ids) push(id);
  return result.slice(0, max);
}

/**
 * Merges sessions from one or more monitored computers into a unified list.
 * Keeps each session's raw desktop ID whenever unique (preserving existing pins/drafts),
 * and automatically namespaces colliding IDs across computers.
 */
export function mergeMultiComputerSessions(inputs: ComputerSessionsInput[]): {
  sessions: MobileSession[];
  routing: Map<string, SessionRouteTarget>;
} {
  const idCounts = new Map<string, number>();
  for (const group of inputs) {
    for (const session of group.sessions) {
      idCounts.set(session.id, (idCounts.get(session.id) ?? 0) + 1);
    }
  }

  const sessions: MobileSession[] = [];
  const routing = new Map<string, SessionRouteTarget>();

  for (const group of inputs) {
    for (const session of group.sessions) {
      const collides = (idCounts.get(session.id) ?? 0) > 1;
      const mobileId = collides ? `${group.computerId}::${session.id}` : session.id;
      routing.set(mobileId, { computerId: group.computerId, rawSessionId: session.id });
      let mobile = merged.get(session);
      if (mobile?.id !== mobileId || mobile.computerId !== group.computerId || mobile.computerName !== group.computerName) {
        mobile = {
          ...session,
          id: mobileId,
          computerId: group.computerId,
          computerName: group.computerName,
          rawSessionId: session.id,
        };
        merged.set(session, mobile);
      }
      sessions.push(mobile);
    }
  }

  return { sessions, routing };
}

export function resolveTargetSessionId(
  sessions: MobileSession[],
  sessionId: string,
  computerId?: string | null,
): string | null {
  const cleanSession = String(sessionId || "").trim();
  if (!cleanSession) return null;
  const cleanComputer = String(computerId || "").trim();
  if (cleanComputer) {
    const exact = sessions.find(
      (item) => item.computerId === cleanComputer && (item.rawSessionId === cleanSession || item.id === cleanSession),
    );
    if (exact) return exact.id;
  }
  const byId = sessions.find((item) => item.id === cleanSession || item.rawSessionId === cleanSession);
  return byId?.id ?? null;
}

export function summarizeMultiConnection(
  states: ComputerRuntimeState[],
  language: "en" | "pt-BR",
): { state: "online" | "connecting" | "offline" | "idle"; label: string } {
  const pt = language === "pt-BR";
  if (states.length === 0) {
    return { state: "idle", label: pt ? "Não pareado" : "Not paired" };
  }
  if (states.length === 1) {
    return { state: states[0].status, label: states[0].label };
  }
  const online = states.filter((item) => item.status === "online").length;
  const connecting = states.filter((item) => item.status === "connecting").length;
  if (online === states.length) {
    return { state: "online", label: `${online} PCs` };
  }
  if (online > 0) {
    return { state: "online", label: `${online}/${states.length} PCs` };
  }
  if (connecting > 0) {
    return { state: "connecting", label: pt ? "Conectando PCs…" : "Connecting PCs…" };
  }
  return { state: "offline", label: pt ? "Offline" : "Offline" };
}
