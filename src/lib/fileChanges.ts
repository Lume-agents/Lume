export interface FileChangeSummary {
  path: string;
  added: number;
  removed: number;
}

/**
 * How a changed file is named: by its name inside the project; outside it, from the folder it shares with the
 * project ("/src/lib/A.svelte" for an agent started in "…/app/src-tauri"), or whole when they only share the
 * home folder or less.
 */
export function displayFileChangePath(path: string, roots: string[] = []): string {
  const normalized = path.trim();
  const isExternal =
    /^(?:[a-z]:[\\/]|[\\/]{1,2}|\.\.[\\/])/i.test(normalized);
  if (isExternal) {
    const flat = normalized.replace(/\\/g, "/");
    const inside = roots.some((root) => {
      const base = root.replace(/\\/g, "/").replace(/\/+$/, "");
      return base && flat.toLowerCase().startsWith(`${base.toLowerCase()}/`);
    });
    if (!inside) return pathFromSharedFolder(flat, roots) ?? normalized;
  }
  return normalized.split(/[\\/]/).pop() || normalized;
}

export interface FolderGroup<T> {
  key: string;
  /** The folder its files are listed under; null for a file listed on its own. */
  folder: string | null;
  files: Array<{ file: T; name: string }>;
}

/**
 * Two or more files of the same folder go together under it, each by its own name, where the first one was. A file
 * alone in its folder keeps `displayFileChangePath`, and so do those at the root of the project.
 */
export function groupFilesByFolder<T>(files: readonly T[], pathOf: (file: T) => string, roots: string[] = []): FolderGroup<T>[] {
  const folders = files.map((file) => displayFolder(pathOf(file), roots));
  const counts = new Map<string, number>();
  for (const folder of folders) counts.set(folder, (counts.get(folder) ?? 0) + 1);
  const groups = new Map<string, FolderGroup<T>>();
  files.forEach((file, index) => {
    const path = pathOf(file);
    const folder = folders[index];
    const shared = Boolean(folder) && counts.get(folder)! > 1;
    const key = shared ? `${folder}/` : path;
    const entry = { file, name: shared ? path.trim().split(/[\\/]/).pop() || path : displayFileChangePath(path, roots) };
    const group = groups.get(key);
    if (group) group.files.push(entry);
    else groups.set(key, { key, folder: shared ? folder : null, files: [entry] });
  });
  return [...groups.values()];
}

/** The folder of a file: relative inside the agent's folder, otherwise as `displayFileChangePath` names it. */
function displayFolder(path: string, roots: string[]): string {
  let flat = path.trim().replace(/\\/g, "/");
  if (/^(?:[a-z]:\/|\/)/i.test(flat)) {
    const root = roots[0]?.replace(/\\/g, "/").replace(/\/+$/, "");
    flat = root && flat.toLowerCase().startsWith(`${root.toLowerCase()}/`)
      ? flat.slice(root.length + 1)
      : pathFromSharedFolder(flat, roots) ?? flat;
  }
  return flat.slice(0, Math.max(0, flat.lastIndexOf("/")));
}

/** Folders deep enough to name a project: below a user's home ("/home/me", "/Users/me", "C:/Users/me"). */
function homeDepth(segments: string[]): number {
  const [first = "", second = ""] = segments;
  if (/^[a-z]:$/i.test(first)) return /^users$/i.test(second) ? 3 : 1;
  if (/^(?:home|users)$/i.test(first)) return 2;
  return first === "root" ? 1 : 0;
}

function pathFromSharedFolder(path: string, roots: string[]): string | null {
  if (path.startsWith("..")) return null;
  const segments = path.split("/").filter(Boolean);
  const windows = /^[a-z]:$/i.test(segments[0] ?? "");
  let best = 0;
  for (const root of roots) {
    const rootSegments = root.replace(/\\/g, "/").split("/").filter(Boolean);
    let shared = 0;
    while (
      shared < rootSegments.length && shared < segments.length - 1
      && (windows ? rootSegments[shared].toLowerCase() === segments[shared].toLowerCase() : rootSegments[shared] === segments[shared])
    ) shared += 1;
    best = Math.max(best, shared);
  }
  return best > homeDepth(segments) ? `/${segments.slice(best).join("/")}` : null;
}

function cleanPath(value: string, workingDirectory?: string): string | null {
  let path = value.trim().replace(/^["']|["']$/g, "");
  const patchPath = path.match(
    /\*\*\*\s+(?:Update|Add|Delete)\s+File:\s+(.+?)(?=\s+(?:\*\*\*|@@)|$)/,
  );
  if (patchPath) path = patchPath[1].trim();
  path = path.split(/\s@@\s/, 1)[0].split(/\s\*\*\*\s/, 1)[0].trim();
  if (/[\r\n]/.test(path)) return null;
  if (path === "/dev/null") return null;
  path = path.replace(/\\/g, "/").replace(/^\/\/\?\//, "").replace(/^(?:\.\/)+/, "");
  if (path.startsWith("a/") || path.startsWith("b/")) path = path.slice(2);
  const root = workingDirectory?.replace(/\\/g, "/").replace(/^\/\/\?\//, "").replace(/\/+$/, "");
  if (root) {
    // Windows paths ignore case, and the agent and the shell often disagree on the drive letter or folder
    // casing, which left the same file listed twice (once relative, once absolute).
    const windowsRoot = /^(?:[a-z]:|\/\/)/i.test(root);
    const [candidate, base] = windowsRoot ? [path.toLowerCase(), root.toLowerCase()] : [path, root];
    if (candidate === base || candidate.startsWith(`${base}/`)) {
      path = path.slice(root.length).replace(/^[\\/]+/, "");
    }
  }
  return path || null;
}

export function normalizeFileChangePath(path: string, workingDirectory?: string): string {
  return cleanPath(path, workingDirectory) ?? path.trim();
}

function record(
  summaries: Map<string, FileChangeSummary>,
  path: string | null,
  added = 0,
  removed = 0,
) {
  if (!path) return;
  const current = summaries.get(path);
  if (current) {
    current.added = Math.max(current.added, added);
    current.removed = Math.max(current.removed, removed);
  } else {
    summaries.set(path, { path, added, removed });
  }
}

export function summarizeFileChanges(
  detail: string,
  reportedFiles: string[],
  workingDirectory?: string,
): FileChangeSummary[] {
  const summaries = new Map<string, FileChangeSummary>();
  const explicitlyReportedPaths = new Set<string>();
  let currentPath: string | null = null;
  let added = 0;
  let removed = 0;
  let counting = false;
  // Inside a hunk the header says how many lines it holds, so a changed line that merely starts with
  // "--" or "++" (a SQL comment, `++i`, a YAML separator) is still counted and never read as a file header.
  let hunkOld = 0;
  let hunkNew = 0;

  const flush = () => {
    record(summaries, currentPath, added, removed);
    added = 0;
    removed = 0;
  };

  for (const line of detail.split(/\r?\n/)) {
    if (counting && currentPath && (hunkOld > 0 || hunkNew > 0)) {
      if (line.startsWith("+")) { added += 1; hunkNew -= 1; continue; }
      if (line.startsWith("-")) { removed += 1; hunkOld -= 1; continue; }
      if (line.startsWith("\\")) continue;
      if (line.startsWith(" ") || line === "") { hunkOld -= 1; hunkNew -= 1; continue; }
      hunkOld = 0;
      hunkNew = 0;
    }
    const patchHeader = line.match(/^\*\*\* (?:Update|Add|Delete) File:\s+(.+)$/);
    const gitHeader = line.match(/^diff --git a\/(.+?) b\/(.+)$/);
    const nextFile = line.match(/^\+\+\+\s+(?:b\/)?(.+)$/);
    if (patchHeader || gitHeader || nextFile) {
      flush();
      currentPath = cleanPath(
        patchHeader?.[1] ?? gitHeader?.[2] ?? nextFile?.[1] ?? "",
        workingDirectory,
      );
      counting = Boolean(patchHeader || gitHeader);
      continue;
    }
    if (line.startsWith("@@")) {
      counting = true;
      const sizes = line.match(/^@@ -\d+(?:,(\d+))? \+\d+(?:,(\d+))? @@/);
      hunkOld = sizes ? Number(sizes[1] ?? 1) : 0;
      hunkNew = sizes ? Number(sizes[2] ?? 1) : 0;
      continue;
    }
    if (line === "*** End Patch") {
      flush();
      currentPath = null;
      counting = false;
      continue;
    }
    if (!currentPath || !counting) continue;
    if (line.startsWith("+") && !line.startsWith("+++")) added += 1;
    if (line.startsWith("-") && !line.startsWith("---")) removed += 1;
  }
  flush();

  const inlinePatch =
    /\*\*\*\s+(?:Update|Add|Delete)\s+File:\s+(.+?)(?=\s+(?:\*\*\*|@@)|[\r\n]|$)/g;
  for (const match of detail.matchAll(inlinePatch)) {
    record(summaries, cleanPath(match[1], workingDirectory));
  }

  for (const reported of reportedFiles) {
    if (
      reported.includes("\n") ||
      reported.includes("*** Begin Patch") ||
      /\*\*\*\s+(?:Update|Add|Delete)\s+File:/.test(reported)
    ) {
      for (const summary of summarizeFileChanges(reported, [], workingDirectory)) {
        record(summaries, summary.path, summary.added, summary.removed);
        explicitlyReportedPaths.add(summary.path);
      }
      continue;
    }
    const path = cleanPath(reported, workingDirectory);
    record(summaries, path);
    if (path) explicitlyReportedPaths.add(path);
  }
  // Keep path-only entries only when the provider explicitly reported the
  // file. Free-form Codex text can contain patch-like `+++` lines that are
  // not real file changes.
  return [...summaries.values()].filter(
    (change) => change.added > 0 || change.removed > 0 || explicitlyReportedPaths.has(change.path),
  );
}

/** Claude Code and Antigravity edit a file one tool call at a time: every call is its own change to the same file. */
export function isSeparateEdit(activity: { id: string; kind: string }): boolean {
  return (
    activity.kind === "file" &&
    (activity.id.startsWith("claude:") ||
      activity.id.startsWith("agy-tool:") ||
      activity.id.startsWith("antigravity:") ||
      activity.id.startsWith("antigravity-stream:"))
  );
}

/**
 * Adds changes that are separate edits (one tool call each) to what a turn already changed, summing the lines
 * instead of treating a repeated file as the same report seen twice, which `mergeFileChanges` does.
 */
export function addFileChanges(
  target: FileChangeSummary[],
  incoming: FileChangeSummary[],
  workingDirectory?: string,
): void {
  for (const change of incoming) {
    const path = normalizeFileChangePath(change.path, workingDirectory);
    const current = target.find((item) => normalizeFileChangePath(item.path, workingDirectory) === path);
    if (current) {
      current.added += change.added;
      current.removed += change.removed;
    } else {
      target.push({ ...change, path });
    }
  }
  absorbBareNames(target);
}

/**
 * A final response can name a file without its folder ("ActivityTraceGroup.svelte") or with a path relative to a
 * folder the session does not run in ("src/lib/ActivityTraceGroup.svelte"), and that mention reaches the list next
 * to the edit of the same file, which carries the full path. A relative path joins the one longer path it stands
 * for; when two folders hold a file that ends the same way it is left as it is.
 */
function absorbBareNames(list: FileChangeSummary[]): void {
  const absolute = (path: string) => /^(?:[a-z]:\/|\/)/i.test(path);
  for (const bare of [...list]) {
    if (absolute(bare.path)) continue;
    const owners = list.filter((other) => other !== bare && other.path.length > bare.path.length && other.path.endsWith(`/${bare.path}`));
    if (owners.length !== 1) continue;
    owners[0].added = Math.max(owners[0].added, bare.added);
    owners[0].removed = Math.max(owners[0].removed, bare.removed);
    list.splice(list.indexOf(bare), 1);
  }
}

export function mergeFileChanges(
  target: FileChangeSummary[],
  incoming: FileChangeSummary[],
  workingDirectory?: string,
): void {
  const merged = new Map<string, FileChangeSummary>();
  for (const change of [...target, ...incoming]) {
    const path = normalizeFileChangePath(change.path, workingDirectory);
    const current = merged.get(path);
    if (current) {
      current.added = Math.max(current.added, change.added);
      current.removed = Math.max(current.removed, change.removed);
    } else {
      merged.set(path, { ...change, path });
    }
  }
  target.splice(0, target.length, ...merged.values());
  absorbBareNames(target);
}

export type FileChangeKind = "created" | "edited" | "deleted";

/** Whether a recorded diff of one file made it, changed it or removed it. A diff that says nothing is an edit. */
export function fileChangeKind(diff: string | undefined | null): FileChangeKind {
  const text = diff ?? "";
  if (/^(?:new file mode|--- \/dev\/null|Binary files \/dev\/null )/m.test(text)) return "created";
  if (/^(?:deleted file mode|\+\+\+ \/dev\/null|Binary files .* and \/dev\/null differ)/m.test(text)) return "deleted";
  return "edited";
}

/** The image formats Lume can show a preview of. */
export function isPreviewableImage(path: string): boolean {
  return /\.(?:png|jpe?g|gif|webp)$/i.test(path);
}
