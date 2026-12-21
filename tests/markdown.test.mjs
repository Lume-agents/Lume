import assert from "node:assert/strict";
import { renderSafeMarkdown, stripInternalAgentMetadata } from "../src/lib/markdown.js";
import { renderWorkspaceMarkdownWithFileBadges } from "../src/lib/workspaceFileReferences.js";
// Lume Mobile bundles this same module, so one renderer is the one both apps use.
const renderMobileMarkdown = renderSafeMarkdown;

const rendered = renderSafeMarkdown(`Resposta visível.

<oai-mem-citation>
<citation_entries>
MEMORY.md:1-2|note=[internal]
</citation_entries>
<rollout_ids>
019f8061-7032-7521-b333-84f84c744fa8
</rollout_ids>
</oai-mem-citation>`);

assert.equal(rendered, "<p>Resposta visível.</p>");
assert.equal(rendered.includes("oai-mem-citation"), false);
assert.equal(stripInternalAgentMetadata("Visible\n<oai-mem-citation>hidden"), "Visible");
assert.equal(
  renderSafeMarkdown("Arquivo: [README](https://example.com/README.md)"),
  '<p>Arquivo: <a href="https://example.com/README.md" target="_blank" rel="noopener noreferrer">README</a></p>',
);
const nestedLink = "Veja [`npx … create`](https://www.npmjs.com/package/@pixel-point/toolcraft).";
const expectedNestedLink = '<p>Veja <a href="https://www.npmjs.com/package/@pixel-point/toolcraft" target="_blank" rel="noopener noreferrer"><code>npx … create</code></a>.</p>';
assert.equal(renderSafeMarkdown(nestedLink), expectedNestedLink);
assert.equal(renderMobileMarkdown(nestedLink), expectedNestedLink);
assert.equal(renderSafeMarkdown("[`<script>`](javascript:evil)"), "<p><code>&lt;script&gt;</code></p>");

// User-controlled private-use characters are text, never renderer placeholders.
const forgedTokens = Array.from({ length: 20 }, (_, i) => `[x](https://a/\uE000${Math.max(0, i - 1)}\uE001\uE000${Math.max(0, i - 1)}\uE001)`).join(" ");
const safeForgedOutput = renderSafeMarkdown(forgedTokens);
assert.ok(safeForgedOutput.length < forgedTokens.length * 10, "forged placeholders must not expand recursively");
assert.ok(safeForgedOutput.includes("\uE0000\uE001"), "private-use characters remain visible text");
assert.doesNotMatch(renderSafeMarkdown('[x](https://a/<https://b>)'), /href="[^"]*<a /, "generated tokens never enter href attributes");
for (const input of [
  '<img src=x onerror="alert(1)">',
  '<svg onload="alert(1)"><script>alert(1)</script></svg>',
  '[x](javascript:alert(1))',
  '[x](data:text/html,alert(1))',
  '[x](https://example.com/"onmouseover="alert)',
]) {
  const html = renderSafeMarkdown(input);
  assert.doesNotMatch(html, /<(?:img|svg|script)\b|href="(?:javascript|data):|\s+on(?:error|load|mouseover)="/i, `unsafe markup for ${input}`);
}
assert.equal(renderWorkspaceMarkdownWithFileBadges(nestedLink, () => "<svg></svg>"), expectedNestedLink);

const table = renderSafeMarkdown(`| Phase | Status |
| :--- | ---: |
| Context Builder | Complete |
| Safety | **Testing** |`);
assert.match(table, /<div class="markdown-table-wrap"><table>/);
assert.match(table, /<th class="align-left">Phase<\/th>/);
assert.match(table, /<th class="align-right">Status<\/th>/);
assert.match(table, /<td class="align-right"><strong>Testing<\/strong><\/td>/);
assert.equal(renderMobileMarkdown(`| Phase | Status |\n| :--- | ---: |\n| Context Builder | Complete |\n| Safety | **Testing** |`), table);
assert.equal(renderSafeMarkdown("A | B\nStill text"), "<p>A | B<br>Still text</p>");

const icon = () => '<svg class="inline-file-icon" aria-hidden="true"></svg>';
const forgedBadge = renderWorkspaceMarkdownWithFileBadges('[link](https://example.com/\uE100LUMEFILE0\uE101) [file](src/main.rs)', icon, '/work');
assert.doesNotMatch(forgedBadge, /href="[^"]*<button/, "message text cannot inject a badge into a link attribute");
assert.equal((forgedBadge.match(/class="inline-file-badge"/g) ?? []).length, 1);
const cited = renderWorkspaceMarkdownWithFileBadges(
  "Feito no chat do workspace (Documents/Projetos/Ideias/Lume/src/lib/WorkspaceSessionPane.svelte).",
  icon,
);
assert.match(cited, /workspace \(<span class="inline-file-badge"[^>]*><svg[^>]*><\/svg><span class="inline-file-name">WorkspaceSessionPane\.svelte<\/span><\/span>\)\.<\/p>/);
assert.equal(cited.includes("Arquivo citado"), false);
assert.match(
  renderWorkspaceMarkdownWithFileBadges("Veja [o arquivo](/work/src/main.rs).", icon),
  /<span class="inline-file-name">main\.rs<\/span>/,
);
assert.match(
  renderWorkspaceMarkdownWithFileBadges("Veja [o arquivo](/work/src/main.rs).", icon, "/work"),
  /<button class="inline-file-badge" type="button" data-local-file="\/work\/src\/main\.rs"/,
);
assert.equal(
  renderWorkspaceMarkdownWithFileBadges("Veja [site](https://example.com/main.rs) e `src/main.rs`.", icon),
  renderSafeMarkdown("Veja [site](https://example.com/main.rs) e `src/main.rs`."),
);
assert.equal(
  renderWorkspaceMarkdownWithFileBadges("```\nsrc/main.rs\n```", icon),
  renderSafeMarkdown("```\nsrc/main.rs\n```"),
);
assert.equal(
  renderWorkspaceMarkdownWithFileBadges("Não destaque (src/.env).", icon),
  renderSafeMarkdown("Não destaque (src/.env)."),
);
assert.match(
  renderWorkspaceMarkdownWithFileBadges("Arquivo (src/<img onerror=x>.ts).", icon),
  /title="src\/&lt;img onerror=x&gt;\.ts"/,
);
assert.equal(
  renderWorkspaceMarkdownWithFileBadges("Here:\n\n![Prototype](/work/proto.jpg)\n\nNext.", icon, "/work"),
  "<p>Here:</p><p>Next.</p>",
);

console.log("markdown test suite passed");

{
  const html = renderSafeMarkdown("See https://github.com/Lume-agents/Lume/pull/26, and [the issue](https://github.com/o/r/issues/3). Plain https://example.com/x is a link too.");
  assert.match(html, /<a class="github-ref" href="https:\/\/github.com\/Lume-agents\/Lume\/pull\/26"[^>]*>Lume-agents\/Lume#26<\/a>/);
  assert.match(html, /<a class="github-ref" href="https:\/\/github.com\/o\/r\/issues\/3"/);
  assert.match(html, /<a href="https:\/\/example.com\/x"[^>]*>https:\/\/example.com\/x<\/a> is a link/);
  // Trailing punctuation is not part of the address.
  assert.match(renderSafeMarkdown("Open http://127.0.0.1:4180/."), /href="http:\/\/127.0.0.1:4180\/"/);
}

// Lists: numbering survives nested bullets and blank lines, and each kind stays what it was written as.
assert.equal(renderSafeMarkdown("1. a\n   - x\n   - y\n2. b"), "<ol><li>a<ul><li>x</li><li>y</li></ul></li><li>b</li></ol>");
assert.equal(renderSafeMarkdown("1. a\n\n2. b\n\n3. c"), "<ol><li>a</li><li>b</li><li>c</li></ol>");
assert.equal(renderSafeMarkdown("3. c\n4. d"), '<ol start="3"><li>c</li><li>d</li></ol>');
assert.equal(renderSafeMarkdown("- a\n- b\n\ntext"), "<ul><li>a</li><li>b</li></ul><p>text</p>");
assert.equal(renderSafeMarkdown("- a\n1. b"), "<ul><li>a</li></ul><ol><li>b</li></ol>");
assert.equal(renderSafeMarkdown("1. a\n   more\n2. b"), "<ol><li>a<br>more</li><li>b</li></ol>");
console.log("markdown list tests passed");

// Checklist items: disabled checkboxes in chats, clickable in notes, numbered as notes.ts toggleTask counts them.
{
  const source = "- [ ] Tag `v1`\n- [x] Changelog\n\n```\n- [ ] in code\n```\n\n1. [X] ordered\n- [ ]no space\n- [y] other";
  const chat = renderSafeMarkdown(source);
  assert.match(chat, /<li class="md-task"><input type="checkbox" class="md-task-box" data-task="0" disabled> Tag <code>v1<\/code><\/li>/);
  assert.match(chat, /data-task="1" checked disabled> Changelog/);
  assert.match(chat, /data-task="2" checked disabled> ordered/);
  assert.equal((chat.match(/md-task-box/g) ?? []).length, 3, "code, a missing space and [y] are not items");
  assert.match(chat, /<li>\[ \]no space<\/li>/);
  const notes = renderSafeMarkdown(source, { interactiveTasks: true });
  assert.equal(notes.includes("disabled"), false);
  assert.match(renderSafeMarkdown("- [ ] after"), /disabled/, "interactive items are not left on for the next render");
  assert.match(renderSafeMarkdown("- [ ] <img src=x onerror=alert(1)>"), /&lt;img/, "the item's text is escaped");
}

// A path written as inline code opens the file at the line named; plain code stays code.
{
  const html = renderWorkspaceMarkdownWithFileBadges("Changed `src/app/launcher.rs:640`, ran `npm run build`, kept `index.js`", () => "", "/repo");
  assert.match(html, /data-local-file="\/repo\/src\/app\/launcher.rs:640"/);
  assert.match(html, /<code>npm run build<\/code>/);
  assert.match(html, /<code>index.js<\/code>/);
  assert.doesNotMatch(renderWorkspaceMarkdownWithFileBadges("`~/.ssh/id_rsa.pub`", () => "", "/repo"), /data-local-file/);
}
