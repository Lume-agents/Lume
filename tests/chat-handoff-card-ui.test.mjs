// Exercise ChatHandoffCard expand/collapse, auto-collapse after 2s, and always-visible actions.
import assert from "node:assert/strict";
import { build, transformSync } from "esbuild";
import { compile, compileModule } from "svelte/compiler";
import { readFileSync, existsSync, mkdtempSync } from "node:fs";
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { join, dirname, extname, sep } from "node:path";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";
import { once } from "node:events";
import { executable, browserArguments } from "./support/browser.mjs";

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const output = mkdtempSync(join(tmpdir(), "lume-handoff-card-ui-"));

await build({
  stdin: {
    contents: `
      import "./src/app.css";
      import { mount, unmount } from "svelte";
      import ChatHandoffCard, { resetChatHandoffCardStates } from "./src/lib/ChatHandoffCard.svelte";
      window.__opened = [];
      window.__confirmed = [];
      window.__resetHandoffStates = resetChatHandoffCardStates;
      let current = null;
      window.__mountCard = (handoff, autoCollapseMs = 260) => {
        if (current) unmount(current);
        current = mount(ChatHandoffCard, {
          target: document.getElementById("app"),
          props: {
            handoff,
            language: "pt-BR",
            autoCollapseMs,
            onOpenSession: (id) => window.__opened.push(id),
            onConfirm: (record, edited) => window.__confirmed.push([record.id, edited ?? null]),
            onSaveWorkflow: (src, dst) => window.__savedWorkflow = [src, dst],
          },
        });
      };
    `,
    resolveDir: root,
  },
  external: ["/fonts/*"],
  define: { "import.meta.env": '{"DEV":true}' },
  outfile: join(output, "app.js"),
  bundle: true,
  format: "esm",
  platform: "browser",
  conditions: ["browser", "svelte"],
  loader: { ".woff2": "file", ".woff": "file", ".png": "file", ".svg": "file" },
  plugins: [
    {
      name: "svelte-fixture",
      setup(builder) {
        builder.onResolve({ filter: /^\$lib\// }, ({ path }) => {
          const base = join(root, "src/lib", path.slice(5));
          return { path: existsSync(base) ? base : `${base}.ts` };
        });
        builder.onLoad({ filter: /\.svelte\.ts$/ }, ({ path }) => {
          const stripped = transformSync(readFileSync(path, "utf8"), { loader: "ts", sourcefile: path }).code;
          return { contents: compileModule(stripped, { filename: path }).js.code, loader: "js", resolveDir: dirname(path) };
        });
        builder.onLoad({ filter: /\.svelte$/ }, ({ path }) => ({
          contents: compile(readFileSync(path, "utf8"), { filename: path, css: "injected" }).js.code,
          loader: "js",
          resolveDir: dirname(path),
        }));
      },
    },
  ],
});

const server = createServer((request, response) => {
  const path = new URL(request.url, "http://localhost").pathname;
  if (path === "/") {
    return response.end('<html><body><div id="app" style="padding:16px;width:620px"></div><script type="module" src="/app.js"></script></body></html>');
  }
  const file = join(output, path.slice(1));
  if (!file.startsWith(output + sep) || !existsSync(file)) return response.writeHead(404).end();
  response.setHeader("content-type", { ".css": "text/css", ".js": "text/javascript" }[extname(file)] || "application/octet-stream");
  response.end(readFileSync(file));
});

server.listen(0, "127.0.0.1");
await once(server, "listening");
const browser = spawn(executable, browserArguments(), { stdio: ["ignore", "ignore", "pipe"] });
let socket;

try {
  const endpoint = await new Promise((resolve, reject) => {
    let log = "";
    const timer = setTimeout(() => reject(new Error("Chromium startup timeout: " + log)), 15000);
    browser.stderr.on("data", (chunk) => {
      log += chunk;
      const match = log.match(/DevTools listening on (ws:\/\/\S+)/);
      if (match) {
        clearTimeout(timer);
        resolve(match[1]);
      }
    });
    browser.once("exit", (code) => {
      clearTimeout(timer);
      reject(new Error("Chromium exited: " + code));
    });
  });

  socket = new WebSocket(endpoint);
  await once(socket, "open");
  const pending = new Map();
  let sequence = 0;
  const failures = [];
  socket.addEventListener("message", ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) {
      const callback = pending.get(message.id);
      pending.delete(message.id);
      message.error ? callback.reject(new Error(message.error.message)) : callback.resolve(message.result);
    }
    if (message.method === "Runtime.exceptionThrown") {
      failures.push(message.params.exceptionDetails.exception?.description || message.params.exceptionDetails.text);
    }
  });
  const send = (method, params = {}, sessionId) =>
    new Promise((resolve, reject) => {
      const id = ++sequence;
      pending.set(id, { resolve, reject });
      socket.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
    });
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const call = (method, params) => send(method, params, sessionId);
  await call("Runtime.enable");
  await call("Page.enable");
  const evaluate = async (expression) => {
    const result = await call("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description || result.exceptionDetails.text);
    return result.result.value;
  };
  const delay = (ms = 60) => new Promise((resolve) => setTimeout(resolve, ms));
  async function wait(expression) {
    const deadline = Date.now() + 8000;
    while (Date.now() < deadline) {
      if (await evaluate(expression)) return;
      await delay(40);
    }
    throw new Error("Timed out: " + expression + "\n" + failures.join("\n"));
  }

  await call("Page.navigate", { url: "http://127.0.0.1:" + server.address().port });
  await wait("typeof window.__mountCard === 'function'");

  // 1. Starts expanded when newly appearing, then auto-collapses after timeout while keeping actions visible.
  await evaluate(`window.__mountCard({
    id: "handoff:1",
    sourceSessionId: "claude:1",
    sourceName: "Claude",
    sourceSeed: "claude:1",
    targetSessionId: "codex:ipg",
    targetName: "ipg",
    targetSeed: "codex:ipg",
    instruction: "Execute IPG-1538 e IPG-1530",
    status: "sent",
    direct: false,
    chainDepth: 1,
    createdAt: Date.now(),
    updatedAt: Date.now(),
  }, 300)`);

  await wait("Boolean(document.querySelector('.handoff-instruction'))");
  const initialState = await evaluate(`({
    expanded: document.querySelector('.handoff-header-toggle')?.getAttribute('aria-expanded'),
    bodyVisible: Boolean(document.querySelector('.handoff-instruction')),
    footerButtons: [...document.querySelectorAll('.chat-handoff-card > footer button')].map((b) => b.textContent.trim()),
  })`);
  assert.equal(initialState.expanded, "true");
  assert.equal(initialState.bodyVisible, true);
  assert.deepEqual(initialState.footerButtons, ["Abrir ipg", "Salvar como workflow"]);

  // Wait for automatic collapse.
  await wait("!document.querySelector('.handoff-instruction')");
  const collapsedState = await evaluate(`({
    expanded: document.querySelector('.handoff-header-toggle')?.getAttribute('aria-expanded'),
    bodyVisible: Boolean(document.querySelector('.handoff-instruction')),
    footerButtons: [...document.querySelectorAll('.chat-handoff-card > footer button')].map((b) => b.textContent.trim()),
  })`);
  assert.equal(collapsedState.expanded, "false");
  assert.equal(collapsedState.bodyVisible, false);
  assert.deepEqual(collapsedState.footerButtons, ["Abrir ipg", "Salvar como workflow"]);

  // Clicking "Abrir ipg" while collapsed still triggers onOpenSession.
  await evaluate("document.querySelector('.chat-handoff-card > footer button').click()");
  assert.deepEqual(await evaluate("window.__opened"), ["codex:ipg"]);

  // Clicking the header expands it again and keeps it open.
  await evaluate("document.querySelector('.handoff-header-toggle').click()");
  await wait("Boolean(document.querySelector('.handoff-instruction'))");
  await delay(420);
  assert.equal(await evaluate("Boolean(document.querySelector('.handoff-instruction'))"), true, "manually expanded card stays open");

  // 2. Pending confirmation card: clicking "Editar" when collapsed opens the textarea inside the body.
  await evaluate(`window.__mountCard({
    id: "handoff:2",
    sourceSessionId: "claude:1",
    sourceName: "Claude",
    sourceSeed: "claude:1",
    targetSessionId: "codex:ipg",
    targetName: "ipg",
    targetSeed: "codex:ipg",
    instruction: "Revisar PR",
    status: "pending_confirmation",
    direct: false,
    chainDepth: 1,
    createdAt: Date.now(),
    updatedAt: Date.now(),
  }, 180)`);
  await wait("!document.querySelector('.handoff-instruction')");
  await evaluate("[...document.querySelectorAll('.chat-handoff-card > footer button')].find((b) => b.textContent.trim() === 'Editar').click()");
  await wait("Boolean(document.querySelector('.handoff-edit-input'))");
  assert.equal(await evaluate("document.querySelector('.handoff-edit-input').value"), "Revisar PR");

  assert.deepEqual(failures, []);
  console.log("chat-handoff-card-ui: ok");
} finally {
  socket?.close();
  browser.kill("SIGKILL");
  server.close();
}
