/** @type {Record<string, string>} */
const htmlEscapes = {
  "&": "&amp;",
  "<": "&lt;",
  ">": "&gt;",
  '"': "&quot;",
  "'": "&#039;",
};

/** @param {unknown} value */
function escapeHtml(value) {
  return String(value ?? "").replace(/[&<>"']/g, (character) => htmlEscapes[character]);
}

/** @param {unknown} value */
function safeLink(value) {
  const href = String(value ?? "").trim();
  return /^(?:https?:|mailto:)/i.test(href) ? href : null;
}

/** @param {string} value */
function formatEmphasis(value) {
  return value
    .replace(/\*\*([^*\n]+)\*\*/g, "<strong>$1</strong>")
    .replace(/__([^_\n]+)__/g, "<strong>$1</strong>")
    .replace(/~~([^~\n]+)~~/g, "<del>$1</del>")
    .replace(/(^|[\s(])\*([^*\n]+)\*(?=$|[\s).,!?:;])/g, "$1<em>$2</em>")
    .replace(/(^|[\s(])_([^_\n]+)_(?=$|[\s).,!?:;])/g, "$1<em>$2</em>");
}

/** @param {string} source */
function renderInline(source) {
  /** @type {string[]} */
  const tokens = [];
  // Input must not be able to manufacture placeholders: resolving forged
  // references can otherwise recursively expand a tiny string into gigabytes.
  let tokenPrefix = `\uE000${source.length}:`;
  while (source.includes(tokenPrefix)) tokenPrefix += ":";
  const tokenPattern = new RegExp(`${tokenPrefix}(\\d+)\uE001`, "g");
  /** @param {string} html */
  // A pull request or issue of GitHub is marked so the chat can preview it in place.
  const githubReference = /^https:\/\/github\.com\/[\w.-]+\/[\w.-]+\/(?:pull|issues)\/\d+(?:[/?#].*)?$/;
  /** @param {string} href */
  const linkClass = (href) => (githubReference.test(href) ? ' class="github-ref"' : "");
  /** @param {string} html */
  const stash = (html) => {
    const index = tokens.push(html) - 1;
    return `${tokenPrefix}${index}\uE001`;
  };

  let value = source
    .replace(/`([^`\n]+)`/g, (_, code) => stash(`<code>${escapeHtml(code)}</code>`))
    .replace(/<(https?:\/\/[^>\s]+)>/gi, (_, href) => {
      const safeHref = safeLink(href);
      if (!safeHref || safeHref.includes(tokenPrefix)) return href;
      return stash(
        `<a${linkClass(safeHref)} href="${escapeHtml(safeHref)}" target="_blank" rel="noopener noreferrer">${escapeHtml(href)}</a>`,
      );
    })
    .replace(
      /\[([^\]\n]+)\]\(([^)\s]+)(?:\s+["'][^"']*["'])?\)/g,
      (match, label, href) => {
        const safeHref = safeLink(href);
        if (!safeHref || safeHref.includes(tokenPrefix)) return label;
        return stash(
          `<a${linkClass(safeHref)} href="${escapeHtml(safeHref)}" target="_blank" rel="noopener noreferrer">${formatEmphasis(escapeHtml(label))}</a>`,
        );
      },
    )
    // Bare GitHub pull request and issue URLs become links too.
    .replace(
      /(^|[\s(])(https:\/\/github\.com\/([\w.-]+)\/([\w.-]+)\/(?:pull|issues)\/(\d+))(?=[\s).,;:!?]|$)/g,
      (match, lead, href, owner, repo, number) =>
        `${lead}${stash(`<a class="github-ref" href="${escapeHtml(href)}" target="_blank" rel="noopener noreferrer">${escapeHtml(`${owner}/${repo}#${number}`)}</a>`)}`,
    )
    // Any other bare http(s) address is a link as well; trailing punctuation stays text.
    .replace(/(^|[\s(])(https?:\/\/[^\s<>()`]+[^\s<>()`.,;:!?'"])/gi, (match, lead, href) => {
      const safeHref = safeLink(href);
      if (!safeHref || safeHref.includes(tokenPrefix)) return match;
      return `${lead}${stash(`<a href="${escapeHtml(safeHref)}" target="_blank" rel="noopener noreferrer">${escapeHtml(href)}</a>`)}`;
    });

  value = formatEmphasis(escapeHtml(value));
  // A link label can contain an earlier inline-code token. Resolve nested
  // tokens before substituting the outer link, without leaving markers visible.
  for (let index = 0; index < tokens.length; index += 1) {
    tokens[index] = tokens[index].replace(tokenPattern, (_, nested) => tokens[Number(nested)] ?? "");
  }
  return value.replace(tokenPattern, (_, index) => tokens[Number(index)] ?? "");
}

/** @param {string} line */
function tableCells(line) {
  let source = line.trim();
  if (!source.includes("|")) return null;
  if (source.startsWith("|")) source = source.slice(1);
  if (source.endsWith("|") && !source.endsWith("\\|")) source = source.slice(0, -1);

  const cells = [];
  let cell = "";
  let escaped = false;
  let inCode = false;
  for (const character of source) {
    if (escaped) {
      cell += character;
      escaped = false;
    } else if (character === "\\") {
      cell += character;
      escaped = true;
    } else if (character === "`") {
      cell += character;
      inCode = !inCode;
    } else if (character === "|" && !inCode) {
      cells.push(cell.trim());
      cell = "";
    } else {
      cell += character;
    }
  }
  cells.push(cell.trim());
  return cells.length >= 2 ? cells : null;
}

/** @param {string[]} cells */
function tableAlignments(cells) {
  if (!cells.every((cell) => /^:?-{3,}:?$/.test(cell.replace(/\s/g, "")))) return null;
  return cells.map((cell) => {
    const marker = cell.replace(/\s/g, "");
    if (marker.startsWith(":") && marker.endsWith(":")) return "center";
    if (marker.endsWith(":")) return "right";
    return "left";
  });
}

/** @param {string[]} lines @param {number} index */
function tableAt(lines, index) {
  const header = tableCells(lines[index] ?? "");
  const separator = tableCells(lines[index + 1] ?? "");
  if (!header || !separator || header.length !== separator.length) return null;
  const alignments = tableAlignments(separator);
  return alignments ? { header, alignments } : null;
}

/** @param {string} line */
function startsBlock(line) {
  return /^\s*(?:```|#{1,4}\s+|>\s?|[-*+]\s+|\d+\.\s+|(?:---+|\*\*\*+)\s*$)/.test(line);
}

const LIST_MARKER = /^(\s*)([-*+]|\d+\.)\s+(.+)$/;
/** `[ ] text` or `[x] text` at the start of a list item: a checklist item. */
const TASK_MARKER = /^\[([ xX])\]\s+(.*)$/;

/** The checklist items of the document being rendered, counted in order so a click can find its line. */
let taskCount = 0;
let interactiveTasks = false;

/** @param {RegExpExecArray} task */
function renderTask(task) {
  const index = taskCount++;
  const checked = task[1] !== " " ? " checked" : "";
  const disabled = interactiveTasks ? "" : " disabled";
  return `<input type="checkbox" class="md-task-box" data-task="${index}"${checked}${disabled}> ${renderInline(task[2])}`;
}

/** @param {string} line */
function listMarker(line) {
  const match = LIST_MARKER.exec(line);
  if (!match) return null;
  const marker = match[2];
  return {
    indent: match[1].replace(/\t/g, "    ").length,
    ordered: /\d/.test(marker),
    number: Number.parseInt(marker, 10),
    text: match[3],
  };
}

/**
 * One list and the lists nested under its items. A blank line between items does not end it, so a
 * numbered list keeps counting; an indented marker opens a child list and indented text continues the item.
 * @param {string[]} lines
 * @param {number} start
 * @returns {{ html: string, index: number }}
 */
function renderList(lines, start) {
  const first = /** @type {NonNullable<ReturnType<typeof listMarker>>} */ (listMarker(lines[start]));
  const items = [];
  let index = start;
  while (index < lines.length) {
    const marker = listMarker(lines[index]);
    if (!marker || marker.indent !== first.indent || marker.ordered !== first.ordered) break;
    const task = TASK_MARKER.exec(marker.text);
    const text = [task ? renderTask(task) : renderInline(marker.text)];
    let children = "";
    index += 1;
    while (index < lines.length) {
      let next = index;
      while (next < lines.length && !lines[next].trim()) next += 1;
      if (next >= lines.length) break;
      const nextMarker = listMarker(lines[next]);
      if (nextMarker) {
        if (nextMarker.indent <= first.indent) break;
        const child = renderList(lines, next);
        children += child.html;
        index = child.index;
        continue;
      }
      // Text under the item belongs to it only while it stays indented and unbroken by a blank line.
      if (next !== index || startsBlock(lines[next]) || !/^\s+\S/.test(lines[next]) || children) break;
      text.push(renderInline(lines[next].trim()));
      index += 1;
    }
    items.push(`<li${task ? ' class="md-task"' : ""}>${text.join("<br>")}${children}</li>`);
    // Skip the blank lines only when another item of this list follows.
    let next = index;
    while (next < lines.length && !lines[next].trim()) next += 1;
    const following = next < lines.length ? listMarker(lines[next]) : null;
    if (following && following.indent === first.indent && following.ordered === first.ordered) index = next;
  }
  const tag = first.ordered ? "ol" : "ul";
  const attribute = first.ordered && first.number !== 1 ? ` start="${first.number}"` : "";
  return { html: `<${tag}${attribute}>${items.join("")}</${tag}>`, index };
}

/**
 * Remove provider-internal metadata that must never be presented as chat text.
 * @param {unknown} value
 */
export function stripInternalAgentMetadata(value) {
  return String(value ?? "")
    .replace(/\r\n?/g, "\n")
    .replace(/\n*<oai-mem-citation\b[^>]*>[\s\S]*?<\/oai-mem-citation>\n*/gi, "\n")
    .replace(/\n*<oai-mem-citation\b[^>]*>[\s\S]*$/gi, "")
    .trim();
}

/**
 * Render the supported Markdown subset after escaping all source HTML.
 * Only generated markup and explicitly allowed http(s)/mailto links survive.
 * Checklist items (`- [ ] text`) are checkboxes, disabled unless `interactiveTasks` is set; each carries
 * `data-task`, its position among the document's items, for `toggleTask` in notes.ts.
 * @param {unknown} markdown
 * @param {{ interactiveTasks?: boolean }} [options]
 */
export function renderSafeMarkdown(markdown, options = {}) {
  const source = stripInternalAgentMetadata(markdown);
  if (!source) return "";
  taskCount = 0;
  interactiveTasks = Boolean(options.interactiveTasks);

  const lines = source.split("\n");
  /** @type {string[]} */
  const output = [];
  let index = 0;

  while (index < lines.length) {
    const line = lines[index];
    if (!line.trim()) {
      index += 1;
      continue;
    }

    const fence = line.match(/^\s*```([a-z0-9_+-]*)\s*$/i);
    if (fence) {
      const language = fence[1] ? ` class="language-${fence[1].toLowerCase()}"` : "";
      const code = [];
      index += 1;
      while (index < lines.length && !/^\s*```\s*$/.test(lines[index])) {
        code.push(lines[index]);
        index += 1;
      }
      if (index < lines.length) index += 1;
      output.push(`<pre><code${language}>${escapeHtml(code.join("\n"))}</code></pre>`);
      continue;
    }

    const heading = line.match(/^\s*(#{1,4})\s+(.+)$/);
    if (heading) {
      const level = heading[1].length;
      output.push(`<h${level}>${renderInline(heading[2].trim())}</h${level}>`);
      index += 1;
      continue;
    }

    if (/^\s*(?:---+|\*\*\*+)\s*$/.test(line)) {
      output.push("<hr>");
      index += 1;
      continue;
    }

    const table = tableAt(lines, index);
    if (table) {
      const rows = [];
      index += 2;
      while (index < lines.length) {
        const cells = tableCells(lines[index]);
        if (!cells) break;
        rows.push(cells);
        index += 1;
      }
      const header = table.header.map((cell, cellIndex) =>
        `<th class="align-${table.alignments[cellIndex]}">${renderInline(cell)}</th>`,
      ).join("");
      const body = rows.map((cells) => `<tr>${table.header.map((_, cellIndex) =>
        `<td class="align-${table.alignments[cellIndex]}">${renderInline(cells[cellIndex] ?? "")}</td>`,
      ).join("")}</tr>`).join("");
      output.push(`<div class="markdown-table-wrap"><table><thead><tr>${header}</tr></thead><tbody>${body}</tbody></table></div>`);
      continue;
    }

    if (/^\s*>\s?/.test(line)) {
      const quote = [];
      while (index < lines.length && /^\s*>\s?/.test(lines[index])) {
        quote.push(lines[index].replace(/^\s*>\s?/, ""));
        index += 1;
      }
      output.push(`<blockquote>${quote.map(renderInline).join("<br>")}</blockquote>`);
      continue;
    }

    if (listMarker(line)) {
      const list = renderList(lines, index);
      output.push(list.html);
      index = list.index;
      continue;
    }

    const paragraph = [line.trim()];
    index += 1;
    while (index < lines.length && lines[index].trim() && !startsBlock(lines[index]) && !tableAt(lines, index)) {
      paragraph.push(lines[index].trim());
      index += 1;
    }
    output.push(`<p>${paragraph.map(renderInline).join("<br>")}</p>`);
  }

  return output.join("");
}
