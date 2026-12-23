import type {
  AgentKind,
  GlobalMessageHit,
  RelayLumeNode,
  RemoteLumeNode,
  SessionNote,
  WorkspaceFileHit,
} from "$lib/domain";
import type { HubSession } from "$lib/hubProtocol";

export type PaletteCategory =
  | "all"
  | "chats"
  | "messages"
  | "notes"
  | "files"
  | "commands"
  | "computers";

import type { LumeIconName } from "$lib/LumeIcon.svelte";

export interface PaletteCommand {
  id: string;
  title: string;
  subtitle?: string;
  keywords?: string[];
  shortcut?: string;
  icon: LumeIconName;
  agent?: AgentKind;
  section?: string;
  /** Only listed when searched for, so many of a kind do not crowd out the others. */
  searchOnly?: boolean;
}

export interface PaletteItem {
  id: string;
  category: Exclude<PaletteCategory, "all">;
  title: string;
  subtitle: string;
  meta?: string;
  score: number;
  shortcut?: string;
  icon?: LumeIconName;
  agent?: AgentKind;
  session?: HubSession;
  message?: GlobalMessageHit;
  note?: SessionNote;
  file?: WorkspaceFileHit;
  command?: PaletteCommand;
  computer?: {
    id: string;
    name: string;
    transport: "lan" | "relay";
    platform?: "windows" | "linux" | "macos" | null;
    online?: boolean;
    sessionCount: number;
  };
}

export interface ParsedPaletteQuery {
  category: PaletteCategory;
  term: string;
  forcedByPrefix: boolean;
}

/**
 * Parses optional command-palette prefixes:
 * - `> ...` -> commands
 * - `@ ...` -> chats
 * - `# ...` -> files
 * - `? ...` -> messages
 */
export function parsePaletteQuery(
  rawQuery: string,
  activeCategory: PaletteCategory,
): ParsedPaletteQuery {
  const trimmed = rawQuery.trimStart();
  if (trimmed.startsWith(">")) {
    return { category: "commands", term: trimmed.slice(1).trim(), forcedByPrefix: true };
  }
  if (trimmed.startsWith("@")) {
    return { category: "chats", term: trimmed.slice(1).trim(), forcedByPrefix: true };
  }
  if (trimmed.startsWith("#")) {
    return { category: "files", term: trimmed.slice(1).trim(), forcedByPrefix: true };
  }
  if (trimmed.startsWith("?")) {
    return { category: "messages", term: trimmed.slice(1).trim(), forcedByPrefix: true };
  }
  return { category: activeCategory, term: rawQuery.trim(), forcedByPrefix: false };
}

function normalize(value: string): string {
  return value
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();
}

/**
 * Scores a candidate text against `term`. Returns `0` when it doesn't match,
 * or a higher positive number for stronger matches (exact > prefix > word > substring > subsequence).
 */
export function fuzzyScore(term: string, ...fields: (string | undefined | null)[]): number {
  const needle = normalize(term.trim());
  if (!needle) return 1;
  const tokens = needle.split(/\s+/).filter(Boolean);
  if (!tokens.length) return 1;

  let best = 0;
  const normalizedFields = fields
    .map((field) => (field ? normalize(field) : ""))
    .filter(Boolean);
  if (!normalizedFields.length) return 0;

  const combined = normalizedFields.join(" ");
  // Every whitespace-separated token must match somewhere in the combined fields.
  for (const token of tokens) {
    if (!combined.includes(token) && !isSubsequence(token, combined)) {
      return 0;
    }
  }

  for (let index = 0; index < normalizedFields.length; index += 1) {
    const field = normalizedFields[index];
    const weight = index === 0 ? 1.4 : index === 1 ? 1.0 : 0.75;
    let score = 0;
    if (field === needle) score = 120;
    else if (field.startsWith(needle)) score = 95;
    else if (field.includes(` ${needle}`) || field.includes(`/${needle}`) || field.includes(`-${needle}`)) score = 78;
    else if (field.includes(needle)) score = 62;
    else if (isSubsequence(needle, field)) score = 28;
    else {
      // Multi-token partial bonus
      let matchedTokens = 0;
      for (const token of tokens) {
        if (field.includes(token)) matchedTokens += 1;
      }
      if (matchedTokens > 0) score = 20 + matchedTokens * 14;
    }
    best = Math.max(best, Math.round(score * weight));
  }
  return best;
}

function isSubsequence(needle: string, haystack: string): boolean {
  let cursor = 0;
  for (let i = 0; i < haystack.length && cursor < needle.length; i += 1) {
    if (haystack[i] === needle[cursor]) cursor += 1;
  }
  return cursor === needle.length;
}

/**
 * Extracts matching live messages from currently loaded sessions so messages appear instantaneously
 * even before the SQLite archive search returns.
 */
export function searchLiveSessionMessages(
  sessions: HubSession[],
  sessionNameOf: (session: HubSession) => string,
  term: string,
  limit = 14,
): GlobalMessageHit[] {
  const clean = term.trim();
  if (!clean) return [];
  const needle = normalize(clean);
  const hits: GlobalMessageHit[] = [];

  for (const session of sessions) {
    const name = sessionNameOf(session);
    for (let i = session.activities.length - 1; i >= 0; i -= 1) {
      const activity = session.activities[i];
      if (activity.kind !== "prompt" && activity.kind !== "message") continue;
      const body = (activity.detail || activity.title || "").trim();
      if (!body || !normalize(body).includes(needle)) continue;
      hits.push({
        id: `live:${session.id}:${activity.id}`,
        threadKey: `${session.agent}:${session.nativeSessionId || session.id}`,
        sessionId: session.id,
        nativeSessionId: session.nativeSessionId,
        sessionName: name,
        agent: session.agent,
        project: session.project,
        role: activity.kind === "prompt" ? "prompt" : "response",
        excerpt: buildExcerpt(body, clean, 150),
        createdAt: activity.createdAt || session.updatedAt,
      });
      if (hits.length >= limit * 2) break;
    }
    for (let i = session.results.length - 1; i >= 0; i -= 1) {
      const result = session.results[i];
      if (!result.response || !normalize(result.response).includes(needle)) continue;
      hits.push({
        id: `live-res:${session.id}:${result.id}`,
        threadKey: `${session.agent}:${session.nativeSessionId || session.id}`,
        sessionId: session.id,
        nativeSessionId: session.nativeSessionId,
        sessionName: name,
        agent: session.agent,
        project: session.project,
        role: "response",
        excerpt: buildExcerpt(result.response, clean, 150),
        createdAt: result.createdAt || session.updatedAt,
      });
      if (hits.length >= limit * 2) break;
    }
  }

  hits.sort((a, b) => b.createdAt - a.createdAt);
  const seen = new Set<string>();
  return hits
    .filter((hit) => {
      const key = `${hit.sessionId || hit.threadKey}::${hit.excerpt.slice(0, 72)}`;
      if (seen.has(key)) return false;
      seen.add(key);
      return true;
    })
    .slice(0, limit);
}

export function buildExcerpt(text: string, query: string, maxLength = 150): string {
  const collapsed = text.replace(/\s+/g, " ").trim();
  if (collapsed.length <= maxLength) return collapsed;
  const idx = normalize(collapsed).indexOf(normalize(query));
  const start = idx >= 0 ? Math.max(0, idx - Math.floor(maxLength / 3)) : 0;
  const end = Math.min(collapsed.length, start + maxLength);
  const adjustedStart = Math.max(0, end - maxLength);
  const prefix = adjustedStart > 0 ? "…" : "";
  const suffix = end < collapsed.length ? "…" : "";
  return `${prefix}${collapsed.slice(adjustedStart, end)}${suffix}`;
}

export interface BuildPaletteInput {
  rawQuery: string;
  activeCategory: PaletteCategory;
  sessions: HubSession[];
  sessionNameOf: (session: HubSession) => string;
  statusLabelOf: (session: HubSession) => string;
  archivedMessages: GlobalMessageHit[];
  notes: SessionNote[];
  files: WorkspaceFileHit[];
  commands: PaletteCommand[];
  lanNodes: RemoteLumeNode[];
  relayNodes: RelayLumeNode[];
  pt: boolean;
}

export function buildPaletteItems(input: BuildPaletteInput): {
  parsed: ParsedPaletteQuery;
  items: PaletteItem[];
} {
  const parsed = parsePaletteQuery(input.rawQuery, input.activeCategory);
  const { category, term } = parsed;
  const include = (target: Exclude<PaletteCategory, "all">) =>
    category === "all" || category === target;

  const items: PaletteItem[] = [];

  if (include("chats")) {
    const chatLimit = category === "chats" ? 30 : term ? 8 : 6;
    const chatItems: PaletteItem[] = [];
    for (const session of input.sessions) {
      const name = input.sessionNameOf(session);
      const score = fuzzyScore(
        term,
        name,
        session.project,
        session.agentLabel,
        session.remote?.computer,
        session.workingDirectory,
      );
      if (score <= 0) continue;
      const recencyBonus = Math.min(18, Math.floor((session.updatedAt || 0) / 1e12));
      const runningBonus = session.status === "running" || session.status === "permission_required" ? 12 : 0;
      chatItems.push({
        id: `chat:${session.id}`,
        category: "chats",
        title: name,
        subtitle: [
          session.agentLabel,
          session.project,
          session.remote?.computer ? `@ ${session.remote.computer}` : "",
        ]
          .filter(Boolean)
          .join(" · "),
        meta: input.statusLabelOf(session),
        score: score + recencyBonus + runningBonus + (term ? 15 : 20),
        agent: session.agent,
        session,
      });
    }
    chatItems.sort((a, b) => b.score - a.score || (b.session?.updatedAt || 0) - (a.session?.updatedAt || 0));
    items.push(...chatItems.slice(0, chatLimit));
  }

  if (include("commands")) {
    const cmdLimit = category === "commands" ? 32 : term ? 8 : 8;
    const cmdItems: PaletteItem[] = [];
    for (const command of input.commands) {
      if (command.searchOnly && !term) continue;
      const score = fuzzyScore(
        term,
        command.title,
        command.subtitle,
        ...(command.keywords || []),
      );
      if (score <= 0) continue;
      cmdItems.push({
        id: `cmd:${command.id}`,
        category: "commands",
        title: command.title,
        subtitle: command.subtitle || (input.pt ? "Comando do Lume" : "Lume command"),
        shortcut: command.shortcut,
        icon: command.icon,
        agent: command.agent,
        score: score + (term ? 18 : 10),
        command,
      });
    }
    cmdItems.sort((a, b) => b.score - a.score);
    items.push(...cmdItems.slice(0, cmdLimit));
  }

  if (include("messages") && (term.length >= 2 || category === "messages")) {
    const liveHits = term ? searchLiveSessionMessages(input.sessions, input.sessionNameOf, term, 12) : [];
    const merged = [...liveHits, ...input.archivedMessages];
    const seen = new Set<string>();
    const msgItems: PaletteItem[] = [];
    for (const hit of merged) {
      const dedupeKey = `${hit.threadKey}::${hit.excerpt.slice(0, 72)}`;
      if (seen.has(dedupeKey)) continue;
      seen.add(dedupeKey);
      const score = term
        ? fuzzyScore(term, hit.excerpt, hit.sessionName, hit.project)
        : 10;
      if (score <= 0) continue;
      const roleLabel =
        hit.role === "prompt"
          ? input.pt
            ? "Prompt"
            : "Prompt"
          : input.pt
            ? "Resposta"
            : "Response";
      msgItems.push({
        id: `msg:${hit.id}`,
        category: "messages",
        title: hit.excerpt,
        subtitle: [roleLabel, hit.sessionName || hit.project || hit.threadKey]
          .filter(Boolean)
          .join(" · "),
        score: score + (hit.sessionId ? 8 : 0),
        agent: hit.agent,
        message: hit,
      });
    }
    msgItems.sort((a, b) => b.score - a.score || (b.message?.createdAt || 0) - (a.message?.createdAt || 0));
    items.push(...msgItems.slice(0, category === "messages" ? 25 : 6));
  }

  if (include("notes")) {
    const noteLimit = category === "notes" ? 25 : term ? 6 : 3;
    const noteItems: PaletteItem[] = [];
    for (const note of input.notes) {
      const score = fuzzyScore(
        term,
        note.title,
        note.body,
        note.project,
        ...(note.tags || []),
      );
      if (score <= 0) continue;
      noteItems.push({
        id: `note:${note.id}`,
        category: "notes",
        title: note.title || (input.pt ? "Nota sem título" : "Untitled note"),
        subtitle: [
          note.kind === "plan" ? (input.pt ? "Plano" : "Plan") : (input.pt ? "Nota" : "Note"),
          note.project ? note.project.split(/[\\/]/).filter(Boolean).pop() : "",
          ...(note.tags || []).slice(0, 2).map((tag) => `#${tag}`),
        ]
          .filter(Boolean)
          .join(" · "),
        score: score + (note.pinned ? 6 : 0),
        note,
      });
    }
    noteItems.sort((a, b) => b.score - a.score || (b.note?.updatedAt || 0) - (a.note?.updatedAt || 0));
    items.push(...noteItems.slice(0, noteLimit));
  }

  if (include("files") && (term.length >= 1 || category === "files")) {
    const fileLimit = category === "files" ? 30 : 8;
    const fileItems: PaletteItem[] = [];
    for (const file of input.files) {
      const base = file.path.replace(/\/$/, "").split("/").pop() || file.path;
      const score = fuzzyScore(term, base, file.path, file.project);
      if (score <= 0) continue;
      fileItems.push({
        id: `file:${file.directory}:${file.path}`,
        category: "files",
        title: base,
        subtitle: `${file.project} · ${file.path}`,
        score,
        file,
      });
    }
    fileItems.sort((a, b) => b.score - a.score || a.title.length - b.title.length);
    items.push(...fileItems.slice(0, fileLimit));
  }

  if (include("computers")) {
    const compItems: PaletteItem[] = [];
    const seenIds = new Set<string>();
    const addComputer = (
      id: string,
      name: string,
      transport: "lan" | "relay",
      platform?: "windows" | "linux" | "macos" | null,
    ) => {
      if (seenIds.has(id)) return;
      seenIds.add(id);
      const count = input.sessions.filter((session) => session.remote?.computerId === id).length;
      const score = fuzzyScore(term, name, transport, platform);
      if (score <= 0) return;
      compItems.push({
        id: `pc:${id}`,
        category: "computers",
        title: name,
        subtitle: [
          transport === "lan" ? "LAN" : "Relay",
          count > 0
            ? input.pt
              ? `${count} ${count === 1 ? "sessão ativa" : "sessões ativas"}`
              : `${count} active ${count === 1 ? "session" : "sessions"}`
            : input.pt
              ? "Computador pareado"
              : "Paired computer",
        ].join(" · "),
        score: score + (count > 0 ? 10 : 0),
        computer: { id, name, transport, platform, online: count > 0, sessionCount: count },
      });
    };

    const sessionComputerName = (nodeId: string) =>
      input.sessions.find((session) => session.remote?.computerId === nodeId)?.remote?.computer;

    for (const node of input.lanNodes) {
      const displayName = sessionComputerName(node.nodeId) || node.address || node.nodeId;
      addComputer(node.nodeId, displayName, "lan", null);
    }
    for (const node of input.relayNodes) {
      const displayName = sessionComputerName(node.nodeId) || node.nodeId;
      addComputer(node.nodeId, displayName, "relay", null);
    }
    // Also surface any remote computer seen in active sessions even before node list loads.
    for (const session of input.sessions) {
      if (session.remote) {
        addComputer(session.remote.computerId, session.remote.computer, "relay");
      }
    }
    compItems.sort((a, b) => b.score - a.score);
    items.push(...compItems.slice(0, category === "computers" ? 20 : 4));
  }

  if (category === "all" && term) {
    items.sort((a, b) => b.score - a.score);
  }

  return { parsed, items };
}
