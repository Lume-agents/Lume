import type { SessionActivity } from "$lib/domain";

/** What another Claude session sent to this one: neither the person nor this agent said it. */
export const PEER_MESSAGE_KIND = "peer_message";

const opening = /^(?:<system-reminder\b[^>]*>\s*)?(?:Another Claude session sent a message[^\n]*\n\s*)?<cross-session-message(\s[^>]*)?>/;
const entities: Record<string, string> = { "&quot;": "\"", "&lt;": "<", "&gt;": ">", "&amp;": "&" };

/**
 * Claude Code hands those messages over in the user role, as `<cross-session-message from="…" from-name="…">`. The
 * desktop already sorts them out; this also covers a computer running an older Lume and what it kept in its history.
 */
export function parsePeerMessage(value?: string): { sender: string; text: string } | null {
  const text = (value ?? "").trimStart();
  const start = opening.exec(text);
  if (!start) return null;
  const rest = text.slice(start[0].length);
  const end = rest.lastIndexOf("</cross-session-message>");
  const name = /\bfrom-name="([^"]*)"/.exec(start[1] ?? "")?.[1] ?? "";
  return { sender: name.trim().replace(/&(?:quot|lt|gt|amp);/g, (entity) => entities[entity]), text: (end < 0 ? rest : rest.slice(0, end)).trim() };
}

/** A prompt that is really a message from another session, as what it is. Anything else comes back untouched. */
export function asPeerMessage(activity: SessionActivity): SessionActivity {
  if (activity.kind !== "prompt" || !activity.detail?.includes("<cross-session-message")) return activity;
  const message = parsePeerMessage(activity.detail);
  return message ? { ...activity, kind: PEER_MESSAGE_KIND, title: message.sender, detail: message.text } : activity;
}

/** The first thing it says, for the closed card. */
export function peerMessageSummary(text?: string): string {
  const line = (text ?? "").split("\n").map((part) => part.trim()).find(Boolean) ?? "";
  return line.replace(/^#{1,6}\s+/, "").replace(/(\*\*|__|`)/g, "");
}
