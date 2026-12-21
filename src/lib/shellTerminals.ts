import { listen } from "@tauri-apps/api/event";
import { startShellCommand } from "$lib/lume";

/** A `!command` a chat runs in a real terminal. It outlives the chat's pane, so switching chats and back shows it whole. */
export type ShellRun = {
  id: string;
  sessionId: string;
  command: string;
  /** Everything the terminal printed, kept to replay into a terminal opened later. */
  chunks: Uint8Array[];
  finished: boolean;
  exitCode: number | null;
};

type Listener = (run: ShellRun, chunk?: Uint8Array) => void;

const KEPT_BYTES = 512 * 1024;
const runs = new Map<string, ShellRun>();
const bySession = new Map<string, string>();
const listeners = new Set<Listener>();
/** Output and ends of terminals whose id has not come back yet: a quick command can finish before `start` returns. */
const early = new Map<string, { chunks: Uint8Array[]; exitCode?: number | null }>();

function earlyFor(id: string) {
  let entry = early.get(id);
  if (!entry) {
    entry = { chunks: [] };
    early.set(id, entry);
    // Only the newest few can still be waiting on their start.
    if (early.size > 8) early.delete(early.keys().next().value!);
  }
  return entry;
}
let listening: Promise<void> | null = null;

function decode(data: string): Uint8Array {
  const binary = atob(data);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index);
  return bytes;
}

function notify(run: ShellRun, chunk?: Uint8Array) {
  for (const listener of listeners) listener(run, chunk);
}

function keep(run: ShellRun, chunk: Uint8Array) {
  run.chunks.push(chunk);
  let total = run.chunks.reduce((sum, kept) => sum + kept.length, 0);
  while (total > KEPT_BYTES && run.chunks.length > 1) total -= run.chunks.shift()!.length;
}

function listenOnce(): Promise<void> {
  listening ??= Promise.all([
    listen<{ id: string; data: string }>("shell-terminal-output", ({ payload }) => {
      const run = runs.get(payload.id);
      const chunk = decode(payload.data);
      if (!run) {
        earlyFor(payload.id).chunks.push(chunk);
        return;
      }
      keep(run, chunk);
      notify(run, chunk);
    }),
    listen<{ id: string; sessionId: string; exitCode: number | null }>("shell-terminal-exit", ({ payload }) => {
      const run = runs.get(payload.id);
      if (!run) {
        earlyFor(payload.id).exitCode = payload.exitCode;
        return;
      }
      run.finished = true;
      run.exitCode = payload.exitCode;
      notify(run);
    }),
  ]).then(() => undefined);
  return listening;
}

export async function runShellCommand(sessionId: string, command: string, cols: number, rows: number): Promise<ShellRun> {
  await listenOnce();
  const id = await startShellCommand(sessionId, command, cols, rows);
  const arrived = early.get(id);
  early.delete(id);
  const run: ShellRun = {
    id,
    sessionId,
    command,
    chunks: arrived?.chunks ?? [],
    finished: arrived?.exitCode !== undefined,
    exitCode: arrived?.exitCode ?? null,
  };
  const previous = bySession.get(sessionId);
  if (previous) runs.delete(previous);
  runs.set(id, run);
  bySession.set(sessionId, id);
  notify(run);
  return run;
}

export function shellRunFor(sessionId: string): ShellRun | undefined {
  const id = bySession.get(sessionId);
  return id ? runs.get(id) : undefined;
}

/** Closes a chat's terminal panel; the command keeps its record in the chat. */
export function dismissShellRun(sessionId: string) {
  const id = bySession.get(sessionId);
  if (!id) return;
  const run = runs.get(id);
  bySession.delete(sessionId);
  runs.delete(id);
  if (run) notify(run);
}

export function onShellRuns(listener: Listener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
