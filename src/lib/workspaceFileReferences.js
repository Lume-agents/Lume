import { renderSafeMarkdown } from "./markdown.js";

const inlineReference = /`[^`\n]*`|(!?)\[([^\]\n]*)\]\((<[^>\n]+>|[^)\n]+)\)|\(([^()\n]+)\)/g;
/** @type {Record<string, string>} */
const htmlEscapes = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#039;" };

/** @param {string} value */
function escapeHtml(value) {
  return value.replace(/[&<>"']/g, (character) => htmlEscapes[character]);
}

/** @param {string} raw @param {boolean} parenthesized */
function localFileReference(raw, parenthesized) {
  const target = raw.trim()
    .replace(/\s+["'][^"']*["']\s*$/, "")
    .replace(/^<|>$/g, "")
    .replace(/^file:\/\//i, "")
    .replace(/%20/g, " ");
  if (!target || (/^(?:[a-z][a-z\d+.-]*:|#)/i.test(target) && !/^[a-z]:[\\/]/i.test(target))) return null;
  if (parenthesized && !/[\\/]/.test(target)) return null;

  const path = target.replace(/:\d+(?::\d+)?$/, "");
  const name = path.split(/[\\/]/).pop() ?? "";
  if (!/\.[a-z\d]{1,10}$/i.test(name)) return null;
  const lower = path.replace(/\\/g, "/").toLowerCase();
  if (/(?:^|\/)(?:\.ssh|\.gnupg|\.aws)(?:\/|$)/.test(lower)
    || /^(?:\.env(?:\..*)?|id_rsa|id_ed25519|\.netrc|\.npmrc|\.pypirc)$/i.test(name)
    || /\.(?:pem|key|p12|pfx)$/i.test(name)) return null;
  return { path: target, name };
}

/** @param {string} path @param {string | undefined} workingDirectory */
function openablePath(path, workingDirectory) {
  // The line the agent named stays on the path so the editor opens there.
  const position = /:\d+(?::\d+)?$/.exec(path)?.[0] ?? "";
  const withoutLine = position ? path.slice(0, -position.length) : path;
  if (/^(?:\/|\\\\|[a-z]:[\\/])/i.test(withoutLine)) return withoutLine + position;
  if (!workingDirectory) return "";
  const separator = workingDirectory.includes("\\") ? "\\" : "/";
  return `${workingDirectory.replace(/[\\/]+$/, "")}${separator}${withoutLine.replace(/[\\/]/g, separator).replace(/^\.\//, "")}${position}`;
}

/** A path an agent wrote as inline code: `src/app.ts` or `src/app.ts:42`. */
const codePath = /^(?:\.{0,2}[\\/]|[a-z]:[\\/])?[\w.@-]+(?:[\\/][\w.@ -]+)*\.[a-z\d]{1,10}(?::\d+(?::\d+)?)?$/i;

/**
 * Decorate local file references after safe Markdown rendering so paths never
 * enter the DOM as unescaped HTML. The icon renderer only receives static
 * local icon assets; text and titles are escaped here.
 * @param {string} source
 * @param {(path: string) => string} renderIcon
 * @param {string} [workingDirectory]
 */
export function renderWorkspaceMarkdownWithFileBadges(source, renderIcon, workingDirectory) {
  /** @type {string[]} */
  const badges = [];
  const text = String(source ?? "");
  // Only substitute placeholders created during this render, never text from
  // a message that happens to resemble one, especially inside an href.
  let tokenPrefix = `\uE100LUMEFILE${text.length}:`;
  while (text.includes(tokenPrefix)) tokenPrefix += ":";
  const tokenPattern = new RegExp(`${tokenPrefix}(\\d+)\uE101`, "g");
  let inFence = false;
  const marked = text.split("\n").map((line) => {
    if (/^\s*```/.test(line)) {
      inFence = !inFence;
      return line;
    }
    if (inFence) return line;
    return line.replace(inlineReference, (match, image, _label, markdownPath, parenthesizedPath) => {
      if (match.startsWith("`")) {
        const code = match.slice(1, -1).trim();
        // A bare name with no folder could be anything (`index.js`, `v1.2`); a path is a file.
        if (badges.length >= 16 || !codePath.test(code) || !/[\\/]/.test(code)) return match;
        const reference = localFileReference(code, false);
        const path = reference && openablePath(reference.path, workingDirectory);
        if (!reference || !path) return match;
        const label = /:\d+(?::\d+)?$/.exec(code)?.[0] ?? "";
        const badge = `<button class="inline-file-badge" type="button" data-local-file="${escapeHtml(path)}" title="${escapeHtml(code)}">${renderIcon(reference.name)}<span class="inline-file-name">${escapeHtml(reference.name + label)}</span></button>`;
        return `${tokenPrefix}${badges.push(badge) - 1}\uE101`;
      }
      if (image === "!") {
        const reference = localFileReference(markdownPath ?? "", false);
        return reference ? "" : match;
      }
      if (badges.length >= 16) return match;
      const reference = localFileReference(markdownPath ?? parenthesizedPath, parenthesizedPath !== undefined);
      if (!reference) return match;
      const path = openablePath(reference.path, workingDirectory);
      const tag = path ? "button" : "span";
      const action = path ? ` type="button" data-local-file="${escapeHtml(path)}"` : "";
      const badge = `<${tag} class="inline-file-badge"${action} title="${escapeHtml(reference.path)}">${renderIcon(reference.name)}<span class="inline-file-name">${escapeHtml(reference.name)}</span></${tag}>`;
      const token = `${tokenPrefix}${badges.push(badge) - 1}\uE101`;
      return parenthesizedPath === undefined ? token : `(${token})`;
    });
  }).join("\n");

  return renderSafeMarkdown(marked).replace(tokenPattern, (_, index) => badges[Number(index)] ?? "");
}
