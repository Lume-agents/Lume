import type { AgentKind, ChatMentionMode, ComposerTriggers } from "$lib/domain";
// @ts-expect-error Node runs the same source in focused tests.
import { defaultComposerTriggers, escapeRegExp, normalizeComposerTriggers } from "./composerTriggers.ts";
// @ts-expect-error Node runs the same source in focused tests.
import { createThreadAvatarConfig } from "./threadAvatar.ts";

export type InlineChatChip = {
  kind: "chat";
  id: string;
  sessionId: string;
  name: string;
  seed: string;
  handle: string;
  agent: AgentKind;
  mode: ChatMentionMode;
};

export type InlineFileChip = {
  kind: "file";
  id: string;
  path: string;
  isDirectory: boolean;
};

export type InlinePromptChip = InlineChatChip | InlineFileChip;

export type PromptSegment =
  | { type: "text"; text: string }
  | { type: "chip"; chip: InlinePromptChip };

let chipSeq = 0;

export function nextChipId(prefix: "chat" | "file"): string {
  chipSeq += 1;
  return `${prefix}-${Date.now().toString(36)}-${chipSeq.toString(36)}`;
}

export function chipTokenText(
  chip: Pick<InlineChatChip, "kind" | "handle"> | Pick<InlineFileChip, "kind" | "path">,
  triggers?: Partial<ComposerTriggers> | null,
): string {
  const resolved = normalizeComposerTriggers(triggers ?? defaultComposerTriggers);
  if (chip.kind === "chat") return `${resolved.chats}${chip.handle}`;
  return `${resolved.files}${chip.path}`;
}

export function serializeSegments(
  segments: readonly PromptSegment[],
  triggers?: Partial<ComposerTriggers> | null,
): string {
  return segments
    .map((segment) => (segment.type === "text" ? segment.text : chipTokenText(segment.chip, triggers)))
    .join("");
}

export function extractMentionedChats(chips: readonly InlinePromptChip[], limit = 4): InlineChatChip[] {
  const seen = new Set<string>();
  const result: InlineChatChip[] = [];
  for (const chip of chips) {
    if (chip.kind !== "chat") continue;
    if (seen.has(chip.sessionId)) continue;
    seen.add(chip.sessionId);
    result.push(chip);
    if (result.length >= limit) break;
  }
  return result;
}

export function extractFilePaths(chips: readonly InlinePromptChip[]): string[] {
  const seen = new Set<string>();
  const result: string[] = [];
  for (const chip of chips) {
    if (chip.kind !== "file") continue;
    if (seen.has(chip.path)) continue;
    seen.add(chip.path);
    result.push(chip.path);
  }
  return result;
}

export function nextChatMentionMode(mode: ChatMentionMode): ChatMentionMode {
  if (mode === "auto") return "context";
  if (mode === "context") return "direct";
  return "auto";
}

/** Splits a file path into optional directory prefix and display name for crisp inline chip rendering. */
export function splitFileChipDisplay(path: string): { dir: string; name: string } {
  const trimmed = path.replace(/\/+$/, "");
  const slash = trimmed.lastIndexOf("/");
  if (slash < 0) return { dir: "", name: path };
  const trailing = path.endsWith("/") ? "/" : "";
  return {
    dir: trimmed.slice(0, slash + 1),
    name: `${trimmed.slice(slash + 1)}${trailing}`,
  };
}

/**
 * Re-hydrates a plain text string into text + inline chip segments when known chats or files
 * match token boundaries (used for draft restore, send-error recovery, and trigger changes).
 */
export function hydratePromptSegments(
  text: string,
  knownChats: readonly Omit<InlineChatChip, "id">[],
  knownFiles: readonly Omit<InlineFileChip, "id">[],
  triggers?: Partial<ComposerTriggers> | null,
): PromptSegment[] {
  if (!text) return [];
  const resolved = normalizeComposerTriggers(triggers ?? defaultComposerTriggers);
  type Matcher = { token: string; makeChip: () => InlinePromptChip };
  const matchers: Matcher[] = [];
  for (const chat of knownChats) {
    if (!chat.handle) continue;
    matchers.push({
      token: `${resolved.chats}${chat.handle}`,
      makeChip: () => ({ ...chat, id: nextChipId("chat") }),
    });
  }
  for (const file of knownFiles) {
    if (!file.path) continue;
    matchers.push({
      token: `${resolved.files}${file.path}`,
      makeChip: () => ({ ...file, id: nextChipId("file") }),
    });
  }
  if (!matchers.length) return [{ type: "text", text }];

  // Match longest tokens first so `#src/lib/a.ts` beats `#src/lib/`.
  matchers.sort((a, b) => b.token.length - a.token.length);
  const byToken = new Map<string, Matcher>();
  for (const matcher of matchers) {
    if (!byToken.has(matcher.token)) byToken.set(matcher.token, matcher);
  }
  const alternation = [...byToken.keys()].map(escapeRegExp).join("|");
  const pattern = new RegExp(`(^|[\\s([{"'])(${alternation})(?=$|[\\s)\\]}",.;:!?])`, "g");

  const segments: PromptSegment[] = [];
  let cursor = 0;
  for (const match of text.matchAll(pattern)) {
    const lead = match[1] ?? "";
    const token = match[2] ?? "";
    const tokenStart = (match.index ?? 0) + lead.length;
    const matcher = byToken.get(token);
    if (!matcher) continue;
    if (tokenStart > cursor) {
      segments.push({ type: "text", text: text.slice(cursor, tokenStart) });
    }
    segments.push({ type: "chip", chip: matcher.makeChip() });
    cursor = tokenStart + token.length;
  }
  if (cursor < text.length) {
    segments.push({ type: "text", text: text.slice(cursor) });
  }
  return segments;
}

export type InlineMessageToken =
  | { kind: "text"; text: string }
  | { kind: "chat"; text: string; name: string; seed: string; sessionId?: string }
  | { kind: "file"; text: string; path: string; isDirectory: boolean };

export type KnownMessageChat = {
  sessionId: string;
  name: string;
  handle: string;
  seed: string;
};

/**
 * Highlights `@chat` mentions and `#file/path` (or `@file/path`) references inside already-sent user
 * message text so the chat bubble matches the inline chips from the composer.
 */
export function tokenizeInlineMessageMentions(
  text: string,
  triggers?: Partial<ComposerTriggers> | null,
  knownChats: readonly KnownMessageChat[] = [],
): InlineMessageToken[] {
  if (!text) return [];
  const resolved = normalizeComposerTriggers(triggers ?? defaultComposerTriggers);
  const chatByHandle = new Map<string, KnownMessageChat>();
  for (const chat of knownChats) {
    if (chat.handle) chatByHandle.set(chat.handle.toLowerCase(), chat);
  }

  const chatTrigger = escapeRegExp(resolved.chats);
  const fileTrigger = escapeRegExp(resolved.files);
  const triggerGroup = chatTrigger === fileTrigger ? chatTrigger : `${chatTrigger}|${fileTrigger}`;
  // Also recognize `@path/to/file.ext` because CLI-normalized outgoing messages convert `#path` to `@path`.
  const pattern = new RegExp(
    `(^|[\\s([{"'])((?:${triggerGroup}|@)([^\\s)\\]}",;:!?]+))`,
    "g",
  );

  const tokens: InlineMessageToken[] = [];
  let cursor = 0;

  for (const match of text.matchAll(pattern)) {
    const lead = match[1] ?? "";
    const full = match[2] ?? "";
    const trigger = full.slice(0, 1);
    const body = full.slice(1);
    const start = (match.index ?? 0) + lead.length;

    let token: InlineMessageToken | null = null;
    if (trigger === resolved.chats) {
      const matchedChat = chatByHandle.get(body.toLowerCase());
      if (matchedChat) {
        token = {
          kind: "chat",
          text: full,
          name: matchedChat.name,
          seed: matchedChat.seed,
          sessionId: matchedChat.sessionId,
        };
      }
    }

    if (!token && (trigger === resolved.files || trigger === "@")) {
      const looksLikePath =
        body.includes("/")
        || /\.[A-Za-z0-9]{1,8}$/.test(body);
      const looksLikeHexColor = trigger === "#" && /^[0-9a-fA-F]{3,8}$/.test(body);
      const looksLikeIssueNumber = trigger === "#" && /^\d+$/.test(body);
      if (looksLikePath && !looksLikeHexColor && !looksLikeIssueNumber) {
        token = {
          kind: "file",
          text: full,
          path: body,
          isDirectory: body.endsWith("/"),
        };
      }
    }

    if (!token) continue;
    if (start > cursor) {
      tokens.push({ kind: "text", text: text.slice(cursor, start) });
    }
    tokens.push(token);
    cursor = start + full.length;
  }

  if (cursor < text.length) {
    tokens.push({ kind: "text", text: text.slice(cursor) });
  }
  return tokens;
}

/** Deterministic mini ThreadAvatar SVG string matching `ThreadAvatar.svelte` pixel-for-pixel. */
export function renderMiniAvatarSvg(seed: string, size = 14): string {
  const avatar = createThreadAvatarConfig(seed);
  let bodyMarkup = "";
  if (avatar.body === "cube") {
    bodyMarkup =
      `<path d="M16 23 23 16h27l-7 7Z" fill="${avatar.light}"/>`
      + `<path d="m43 23 7-7v27l-7 7Z" fill="${avatar.shade}"/>`
      + `<rect x="14" y="23" width="29" height="27" rx="7" fill="${avatar.base}"/>`;
  } else if (avatar.body === "capsule") {
    bodyMarkup =
      `<path d="M20 18h23c6 0 10 5 10 11v11c0 5-4 9-9 9H20Z" fill="${avatar.shade}"/>`
      + `<rect x="12" y="18" width="34" height="31" rx="16" fill="${avatar.base}"/>`
      + `<path d="M19 20c6-4 17-4 23 0-8 1-15 3-21 7-3 2-6-4-2-7Z" fill="${avatar.light}" opacity="0.8"/>`;
  } else if (avatar.body === "gem") {
    bodyMarkup =
      `<path d="m32 14 18 10-4 22-14 7-17-8-3-21Z" fill="${avatar.base}"/>`
      + `<path d="m32 14 18 10-12 5-26-5Z" fill="${avatar.light}"/>`
      + `<path d="m38 29 12-5-4 22-14 7Z" fill="${avatar.shade}"/>`;
  } else if (avatar.body === "arch") {
    bodyMarkup =
      `<path d="M16 31c0-10 7-17 17-17h4c9 0 16 7 16 16v18H16Z" fill="${avatar.shade}"/>`
      + `<path d="M11 31c0-9 7-16 16-16h4c9 0 16 7 16 16v17H11Z" fill="${avatar.base}"/>`
      + `<path d="M16 26c4-9 17-12 26-4-8-2-16 0-22 6-3 3-6 2-4-2Z" fill="${avatar.light}" opacity="0.82"/>`;
  } else if (avatar.body === "sphere") {
    bodyMarkup =
      `<circle cx="33" cy="33" r="19" fill="${avatar.shade}"/>`
      + `<circle cx="29" cy="31" r="18" fill="${avatar.base}"/>`
      + `<path d="M17 25c5-10 18-13 27-5-10-2-17 1-24 8-2 2-5 0-3-3Z" fill="${avatar.light}" opacity="0.88"/>`;
  } else if (avatar.body === "triangle") {
    bodyMarkup =
      `<path d="M34 13 54 43 46 49 11 47Z" fill="${avatar.shade}"/>`
      + `<path d="M34 13 11 47 46 49Z" fill="${avatar.base}"/>`
      + `<path d="M34 13 11 47 23 48Z" fill="${avatar.light}" opacity="0.76"/>`
      + `<path d="M34 13 46 49 54 43Z" fill="${avatar.shade}"/>`;
  } else if (avatar.body === "pentagon") {
    bodyMarkup =
      `<path d="M36 12 55 23 50 46 43 50 20 50 10 27Z" fill="${avatar.shade}"/>`
      + `<path d="M32 15 48 25 43 48 20 48 13 25Z" fill="${avatar.base}"/>`
      + `<path d="M32 15 39 12 55 23 48 25Z" fill="${avatar.light}"/>`
      + `<path d="M48 25 55 23 50 46 43 48Z" fill="${avatar.shade}"/>`;
  } else {
    bodyMarkup =
      `<path d="M18 17h25l7 7v23H18Z" fill="${avatar.shade}"/>`
      + `<rect x="11" y="24" width="34" height="25" rx="7" fill="${avatar.base}"/>`
      + `<path d="M18 17h25l-6 8H11Z" fill="${avatar.light}"/>`
      + `<rect x="18" y="14" width="24" height="8" rx="4" fill="${avatar.base}"/>`;
  }

  const eyesMarkup = avatar.eyes
    .map(
      (eye) =>
        `<ellipse cx="${eye.cx}" cy="${eye.cy}" rx="${eye.rx}" ry="${eye.ry}" fill="#101817" transform="rotate(${eye.rotate} ${eye.cx} ${eye.cy})"/>`,
    )
    .join("");

  return (
    `<svg class="inline-chip-avatar" width="${size}" height="${size}" viewBox="0 0 64 64" aria-hidden="true" focusable="false">`
    + `<rect x="1" y="1" width="62" height="62" rx="17" fill="${avatar.background}"/>`
    + `<ellipse cx="32" cy="51" rx="18" ry="5" fill="${avatar.deep}" opacity="0.15"/>`
    + `<g transform="translate(${avatar.offsetX} ${avatar.offsetY}) rotate(${avatar.tilt} 32 33)">${bodyMarkup}${eyesMarkup}</g>`
    + `</svg>`
  );
}

export function renderFileChipIconSvg(isDirectory: boolean, size = 11): string {
  if (isDirectory) {
    return (
      `<svg class="inline-chip-file-icon" width="${size}" height="${size}" viewBox="0 0 16 16" fill="none" aria-hidden="true" focusable="false">`
      + `<path d="M1.75 4.25C1.75 3.42 2.42 2.75 3.25 2.75H6.1L7.45 4.25H12.75C13.58 4.25 14.25 4.92 14.25 5.75V11.75C14.25 12.58 13.58 13.25 12.75 13.25H3.25C2.42 13.25 1.75 12.58 1.75 11.75V4.25Z" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/>`
      + `</svg>`
    );
  }
  return (
    `<svg class="inline-chip-file-icon" width="${size}" height="${size}" viewBox="0 0 16 16" fill="none" aria-hidden="true" focusable="false">`
    + `<path d="M4 2.25H9.25L12.5 5.5V13.25C12.5 13.53 12.28 13.75 12 13.75H4C3.72 13.75 3.5 13.53 3.5 13.25V2.75C3.5 2.47 3.72 2.25 4 2.25Z" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/>`
    + `<path d="M9 2.5V5.75H12.25" stroke="currentColor" stroke-width="1.35" stroke-linejoin="round"/>`
    + `</svg>`
  );
}
