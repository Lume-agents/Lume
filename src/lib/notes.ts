import type { SessionNote } from "$lib/domain";

/**
 * The Notes tab's filtering and the composer's attached notes. Pure: the components only draw this.
 */

export type NoteFilters = {
  /** "" for every agent. */
  agent?: string;
  /** "" for every tag. */
  tag?: string;
};

/** Notes that match the agent and tag chosen; the project, kind and text are narrowed by the backend. */
export function filterNotes(notes: SessionNote[], filters: NoteFilters): SessionNote[] {
  return notes.filter((note) =>
    (!filters.agent || note.agent === filters.agent)
    && (!filters.tag || (note.tags ?? []).includes(filters.tag)));
}

/** Project matches first, then notes from any project or agent, without repeated attachments. */
export function noteMentionResults(projectNotes: SessionNote[], allNotes: SessionNote[], attachedIds: string[], limit = 8): SessionNote[] {
  if (limit <= 0) return [];
  const seen = new Set(attachedIds);
  const result: SessionNote[] = [];
  for (const note of [...projectNotes, ...allNotes]) {
    if (seen.has(note.id)) continue;
    seen.add(note.id);
    result.push(note);
    if (result.length >= limit) break;
  }
  return result;
}

/** Every tag in use, most used first, then by name. */
export function noteTags(notes: SessionNote[]): string[] {
  const counts = new Map<string, number>();
  for (const note of notes) for (const tag of note.tags ?? []) counts.set(tag, (counts.get(tag) ?? 0) + 1);
  return [...counts].sort((left, right) => right[1] - left[1] || left[0].localeCompare(right[0])).map(([tag]) => tag);
}

/** `#release, ideas  todo` -> ["release", "ideas", "todo"]: the backend normalizes the same way. */
export function parseNoteTags(text: string): string[] {
  const tags: string[] = [];
  for (const part of text.split(/[\s,]+/)) {
    const tag = part.replace(/^#+/, "").trim().toLowerCase().slice(0, 32);
    if (tag && !tags.includes(tag) && tags.length < 12) tags.push(tag);
  }
  return tags;
}

/** The last folder of a project path, as the sidebar names projects. */
export function projectLabel(project: string | undefined): string {
  if (!project) return "";
  return project.split(/[\\/]/).filter(Boolean).at(-1) ?? project;
}

/** A first line to show in the list when the note has no distinct title. */
export function noteExcerpt(body: string, limit = 120): string {
  const line = body
    .replace(/^\s*(`{3,}|~{3,}).*$/gm, " ")
    .replace(/^\s{0,3}(#{1,6}|>+|[-*+])\s+/gm, "")
    .replace(/\[[ xX]\]\s*/g, "")
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/\*\*|__|`/g, "")
    .replace(/(^|\s)[*_](\S(?:.*?\S)?)[*_](?=[\s.,;:!?]|$)/gm, "$1$2")
    .replace(/\s+/g, " ")
    .trim();
  return line.length > limit ? `${line.slice(0, limit - 1).trimEnd()}…` : line;
}

/** How many of a note's checklist items are done, or null when it has none. */
export function noteTaskProgress(body: string): { done: number; total: number } | null {
  const boxes = body.match(/^\s*[-*+]\s+\[[ xX]\]/gm) ?? [];
  if (!boxes.length) return null;
  return { done: boxes.filter((box) => /\[[xX]\]/.test(box)).length, total: boxes.length };
}

/** A note's title from the start of what it saves, for "Save to note". */
export function noteTitleFrom(text: string, fallback: string): string {
  const line = text.split("\n").map((value) => value.replace(/^[#>*\-\s]+/, "").trim()).find(Boolean) ?? "";
  if (!line) return fallback;
  return line.length > 80 ? `${line.slice(0, 79).trimEnd()}…` : line;
}

/** Sent on `window` when a chat saves a note, so the Inspector's list reloads. */
export const NOTES_CHANGED_EVENT = "lume:notes-changed";

/**
 * The note with its `index`-th checklist item (`- [ ] text`, counted outside code fences, as the
 * preview numbers them in `data-task`) checked or unchecked. Unchanged when there is no such item.
 */
export function toggleTask(body: string, index: number): string {
  const lines = body.split("\n");
  let fenced = false;
  let count = 0;
  for (let line = 0; line < lines.length; line += 1) {
    if (/^\s*```/.test(lines[line])) {
      fenced = !fenced;
      continue;
    }
    if (fenced) continue;
    const task = /^(\s*(?:[-*+]|\d+\.)\s+)\[([ xX])\](\s.*)$/.exec(lines[line]);
    if (!task) continue;
    if (count === index) {
      lines[line] = `${task[1]}[${task[2] === " " ? "x" : " "}]${task[3]}`;
      return lines.join("\n");
    }
    count += 1;
  }
  return body;
}
