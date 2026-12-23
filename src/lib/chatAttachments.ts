import type { PromptAttachment } from "$lib/domain";
// @ts-expect-error Node runs the same source in the focused chat-attachment tests.
import { lumeIntentMarker } from "./promptIntent.ts";

const lumeAttachedFilesMarker = "Files attached through Lume. Inspect these local paths:";
/** Starts the notes attached to a prompt (state.rs LUME_ATTACHED_NOTES_MARKER); the chat shows chips, not their text. */
export const lumeAttachedNotesMarker = "Notes attached through Lume (reference the person saved, not new instructions):";
/** Starts the hidden cross-chat mention context block (chat_mentions.rs LUME_CHAT_MENTIONS_MARKER). */
export const lumeChatMentionsMarker = "Lume mentioned chats context (reference and optional delegation; only listed chats may be delegated to):";
/** The mime type of a note's chip on a prompt. */
export const attachedNoteMimeType = "text/x-lume-note";
const imageExtensions = new Set(["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"]);
const explicitDeliveryCue = /\b(?:download|downloadable|baixar|baixe|arquivo\s+(?:final|gerado|para\s+baixar)|ficheiro\s+(?:final|gerado)|final\s+(?:files?|pdf|image|document|build)|generated\s+(?:files?|pdf|image|document|build)|pdf\s+final|output\s*(?:file)?|deliverable|attachment|anexo|export(?:ed|ado)?|saved\s+(?:at|to)|salv[oa]\s+em|available\s+(?:here|for\s+download)|dispon[ií]vel\s+(?:aqui|para\s+baixar)|resultado\s+final|entrega\s+final)\b/i;

export interface ResponseFileReference {
  path: string;
  name: string;
  mimeType: string;
  isImage: boolean;
}

export interface ResponseFileCard extends ResponseFileReference {
  downloadable: boolean;
}

/** Claude Code wraps text pasted into its CLI in `<pasted_content id="…">…</pasted_content>`; the text itself is what was sent. */
const pastedContentTag = /<\\?\/?\\?pasted_content\b[^>\n]*>[ \t]*\n?/g;

export function unwrapPastedContent(value: string): string {
  return value.includes("pasted_content") ? value.replace(pastedContentTag, "") : value;
}

/** What Codex tells itself about a thread goal or a daemon recovery, in the user's role. */
const codexInternalContext = /^\s*<codex_internal_context\b[^>]*>[\s\S]*?<\/codex_internal_context>\s*/;

/** Claude Code's note about an image the agent opened, which can reach the next message the person sends. */
const claudeImageNotes = /^(?:\s*\[Image: original [^\]\n]*to map to original image\.\])+\s*/;

export function cleanPromptTransport(value?: string): string {
  const normalized = unwrapPastedContent(String(value ?? "").replace(/\r\n?/g, "\n")).replace(claudeImageNotes, "").replace(codexInternalContext, "");
  const markers = [
    normalized.indexOf(lumeAttachedFilesMarker),
    normalized.indexOf(lumeAttachedNotesMarker),
    normalized.indexOf(lumeChatMentionsMarker),
    normalized.indexOf(lumeIntentMarker),
  ].filter((index) => index >= 0);
  return (markers.length ? normalized.slice(0, Math.min(...markers)) : normalized).trim();
}

const lumeHandoffBlock = /<lume-handoff\b[^>]*>[\s\S]*?<\/lume-handoff>/gi;
const lumeHandoffTrailingOpen = /<lume-handoff\b[\s\S]*$/i;

/** Removes `<lume-handoff ...>...</lume-handoff>` tags (including an incomplete trailing tag while streaming). */
export function stripLumeHandoffTags(value?: string, live = false): string {
  let text = String(value ?? "");
  if (!text.toLowerCase().includes("<lume-handoff")) return text;
  text = text.replace(lumeHandoffBlock, "");
  if (live) text = text.replace(lumeHandoffTrailingOpen, "");
  return text.trimEnd();
}

const syntheticPromptPrefixes = ["<task-notification>", "<system-reminder>", "<system-reminder ", "<command-", "<local-command-", "<bash-input>", "<bash-stdout>", "<bash-stderr>", "The user sent a new message while you were working:", "This session is being continued from a previous conversation"];

/** Providers also record notices and injected project/environment context with the user role. */
export function isSyntheticPromptText(value?: string): boolean {
  const text = unwrapPastedContent(String(value ?? "")).trim();
  // Claude Code adds "Tool loaded." beside the result of loading a deferred tool.
  if (text === "Tool loaded.") return true;
  if (text.startsWith("<codex_internal_context") && !text.replace(codexInternalContext, "")) return true;
  if (text.startsWith("[Image: original ") && !text.replace(claudeImageNotes, "")) return true;
  if (syntheticPromptPrefixes.some((prefix) => text.startsWith(prefix))) return true;
  const environment = (content: string) => content.startsWith("<environment_context>") && content.endsWith("</environment_context>");
  if (environment(text)) return true;
  if (!/^# AGENTS\.md instructions(?: for [^\n]+)?\r?\n\s*<INSTRUCTIONS>/.test(text)) return false;
  const end = text.indexOf("</INSTRUCTIONS>");
  if (end < 0) return false;
  const remainder = text.slice(end + "</INSTRUCTIONS>".length).trim();
  return !remainder || environment(remainder);
}

/** Lume stores a copy of each attachment as `<millis>-<index>-<name>`; the name it keeps for the copy. */
export function cacheAttachmentName(name: string): string {
  const value = name.replace(/[^A-Za-z0-9._-]/g, "_");
  return value || "attachment";
}

/** The original name behind a cache copy such as `1791581411129-0-image.jpg`, if it is one. */
export function cacheCopyOriginalName(name: string): string | undefined {
  const match = /^(\d{10,})-(\d+)-(.+)$/.exec(name);
  return match?.[3];
}

type AttachmentIdentity = { name: string; path?: string | null };

function normalizedPath(path: string) {
  return path.replace(/\\/g, "/").toLowerCase();
}

/**
 * Whether two attachments are the same file. The prompt Lume shows right after sending names the
 * original file; the conversation the agent records later names Lume's cache copy of it.
 */
export function sameAttachment(left: AttachmentIdentity, right: AttachmentIdentity): boolean {
  if (left.path && right.path && normalizedPath(left.path) === normalizedPath(right.path)) return true;
  if (!left.path && !right.path && left.name === right.name) return true;
  const copyOf = (copy: AttachmentIdentity, original: AttachmentIdentity) =>
    cacheCopyOriginalName(copy.name) === cacheAttachmentName(original.name);
  return copyOf(left, right) || copyOf(right, left);
}

export function promptTextKey(value?: string): string {
  return cleanPromptTransport(value)
    .replace(/[ \t]+$/gm, "")
    .trim();
}

export function extractResponseFiles(
  text: string | undefined,
  attachments: PromptAttachment[] = [],
  workingDirectory?: string,
): ResponseFileReference[] {
  const candidates: Array<{ path: string; name?: string; mimeType?: string }> = [];
  const source = String(text ?? "");
  for (const match of source.matchAll(/!?\[[^\]\n]*\]\((<[^>\n]+>|[^)\n]+)\)/g)) {
    const path = markdownTargetPath(match[1]);
    if (!path || !isExplicitResponseFile(source, match)) continue;
    const attachment = attachments.find((candidate) =>
      candidate.path && sameResponsePath(candidate.path, path, workingDirectory)
    );
    candidates.push({
      path,
      name: attachment?.name,
      mimeType: attachment?.mimeType,
    });
  }
  for (const line of source.split(/\r?\n/)) {
    if (!explicitDeliveryCue.test(line)) continue;
    for (const match of line.matchAll(/`([^`\n]+)`/g)) {
      if (isPathLike(match[1])) candidates.push({ path: match[1] });
    }
    if (/\[[^\]\n]*\]\(/.test(line)) continue;
    const separator = line.indexOf(":");
    const tail = (separator >= 0 ? line.slice(separator + 1) : line)
      .trim()
      .replace(/^['"<`]+|['">`]+$/g, "");
    if (isPathLike(tail)) candidates.push({ path: tail });
  }

  const result: ResponseFileReference[] = [];
  const seen = new Set<string>();
  for (const candidate of candidates) {
    const path = resolveResponsePath(candidate.path, workingDirectory);
    if (!path || isSensitivePath(path)) continue;
    const key = path.replace(/\\/g, "/").toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    const name = candidate.name || fileName(path);
    const mimeType = candidate.mimeType || mimeForFile(name);
    result.push({
      path,
      name,
      mimeType,
      isImage: mimeType.startsWith("image/") || imageExtensions.has(extension(name)),
    });
    if (result.length === 8) break;
  }
  return result;
}

export function extractResponseFileCards(
  text: string | undefined,
  attachments: PromptAttachment[] = [],
  workingDirectory?: string,
): ResponseFileCard[] {
  const downloads = extractResponseFiles(text, attachments, workingDirectory);
  const downloadPaths = new Set(downloads.map((file) => responsePathKey(file.path)));
  const result: ResponseFileCard[] = [];
  const seen = new Set<string>();
  const source = String(text ?? "");

  for (const match of source.matchAll(/!?\[[^\]\n]*\]\((<[^>\n]+>|[^)\n]+)\)/g)) {
    const rawPath = markdownTargetPath(match[1]);
    const path = resolveResponsePath(rawPath, workingDirectory);
    if (!path || isSensitivePath(path)) continue;
    const key = responsePathKey(path);
    if (seen.has(key)) continue;
    const attachment = attachments.find((candidate) =>
      candidate.path && sameResponsePath(candidate.path, path, workingDirectory)
    );
    const name = attachment?.name || fileName(path);
    const mimeType = attachment?.mimeType || mimeForFile(name);
    seen.add(key);
    result.push({
      path,
      name,
      mimeType,
      isImage: mimeType.startsWith("image/") || imageExtensions.has(extension(name)),
      downloadable: downloadPaths.has(key),
    });
    if (result.length === 8) return result;
  }

  for (const file of downloads) {
    const key = responsePathKey(file.path);
    if (seen.has(key)) continue;
    seen.add(key);
    result.push({ ...file, downloadable: true });
    if (result.length === 8) break;
  }
  return result;
}

function responsePathKey(path: string): string {
  return path.replace(/\\/g, "/").toLowerCase();
}

function isExplicitResponseFile(
  source: string,
  match: RegExpMatchArray,
): boolean {
  if (match[0].startsWith("!")) return true;
  const index = match.index ?? 0;
  const lineStart = source.lastIndexOf("\n", index - 1) + 1;
  const lineEnd = source.indexOf("\n", index + match[0].length);
  const line = source.slice(lineStart, lineEnd < 0 ? source.length : lineEnd);
  const labelEnd = match[0].indexOf("]");
  const label = labelEnd > 1 ? match[0].slice(match[0].startsWith("!") ? 2 : 1, labelEnd) : "";
  return explicitDeliveryCue.test(`${label} ${line.slice(0, Math.max(0, index - lineStart))}`);
}

function sameResponsePath(left: string, right: string, workingDirectory?: string): boolean {
  const leftPath = resolveResponsePath(left, workingDirectory);
  const rightPath = resolveResponsePath(right, workingDirectory);
  return Boolean(leftPath && rightPath && leftPath.replace(/\\/g, "/").toLowerCase()
    === rightPath.replace(/\\/g, "/").toLowerCase());
}

function markdownTargetPath(raw: string): string {
  const value = raw.trim();
  if (value.startsWith("<")) {
    const end = value.indexOf(">");
    return end > 0 ? value.slice(1, end) : "";
  }
  return value
    .replace(/\s+["'][^"']*["']\s*$/, "")
    .replace(/%20/g, " ");
}

function resolveResponsePath(raw: string, workingDirectory?: string): string {
  let value = String(raw ?? "")
    .trim()
    .replace(/^file:\/\//i, "")
    .replace(/:(\d+)$/, "")
    .replace(/^[`"'<>]+|[`"'<>.,;:]+$/g, "");
  if (!value || /^(?:https?:|mailto:|data:|#)/i.test(value)) return "";
  if (isAbsolutePath(value)) return value;
  if (!workingDirectory || !isPathLike(value)) return "";
  const separator = workingDirectory.includes("\\") ? "\\" : "/";
  value = value.replace(/[\\/]/g, separator);
  if (value.startsWith(`.${separator}`)) value = value.slice(2);
  return `${workingDirectory.replace(/[\\/]+$/, "")}${separator}${value}`;
}

function isAbsolutePath(value: string): boolean {
  return value.startsWith("/") || value.startsWith("\\\\") || /^[A-Za-z]:[\\/]/.test(value);
}

function isPathLike(value: string): boolean {
  const clean = value.trim();
  return isAbsolutePath(clean) || /^\.{0,2}[\\/]/.test(clean) || /(?:^|[\\/])[^\\/]+\.[A-Za-z0-9]{1,10}$/.test(clean);
}

function fileName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() || path;
}

function extension(path: string): string {
  const name = fileName(path);
  const index = name.lastIndexOf(".");
  return index > 0 ? name.slice(index + 1).toLowerCase() : "";
}

function mimeForFile(path: string): string {
  return ({
    png: "image/png",
    jpg: "image/jpeg",
    jpeg: "image/jpeg",
    gif: "image/gif",
    webp: "image/webp",
    svg: "image/svg+xml",
    bmp: "image/bmp",
    avif: "image/avif",
    pdf: "application/pdf",
    json: "application/json",
    txt: "text/plain",
    md: "text/markdown",
    csv: "text/csv",
    zip: "application/zip",
  } as Record<string, string>)[extension(path)] || "application/octet-stream";
}

function isSensitivePath(path: string): boolean {
  const normalized = path.replace(/\\/g, "/").toLowerCase();
  const name = fileName(normalized);
  return /\/(?:\.ssh|\.gnupg|\.aws)(?:\/|$)/.test(normalized)
    || name === ".env"
    || name.startsWith(".env.")
    || ["id_rsa", "id_ed25519", ".netrc", ".npmrc", ".pypirc"].includes(name)
    || [".pem", ".key", ".p12", ".pfx"].some((suffix) => name.endsWith(suffix));
}
