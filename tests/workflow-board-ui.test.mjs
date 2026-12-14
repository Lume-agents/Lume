// Browser smoke test of the real Workspace/Board, with native IPC and chat contents stubbed.
// No provider prompt is sent. Uses runner-installed Chrome or the Puppeteer cache; custom environments can set LUME_TEST_BROWSER.
import assert from "node:assert/strict";
import { build, transformSync } from "esbuild";
import { compile, compileModule } from "svelte/compiler";
import { readFileSync, existsSync, readdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { spawn } from "node:child_process";
import { join, dirname, extname, sep } from "node:path";
import { tmpdir } from "node:os";
import { fileURLToPath } from "node:url";
import { once } from "node:events";

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const output = mkdtempSync(join(tmpdir(), "lume-workflow-board-ui-"));
import { executable, browserArguments } from "./support/browser.mjs";
console.log(`Workflow board UI test using Chromium: ${executable}`);
await build({
  stdin: {
    contents: 'import "./src/app.css"; import { mount } from "svelte"; import Workspace from "./src/lib/WorkspaceWindow.svelte"; import { defaultPreferences } from "./src/lib/lume"; window.__fixtureDefaults = defaultPreferences; window.__workspace = mount(Workspace, { target: document.getElementById("app") });',
    resolveDir: root,
  },
  external: ["/fonts/*"],
  define: { "import.meta.env": "{\"DEV\":true}" },
  outfile: join(output, "app.js"), bundle: true, format: "esm", platform: "browser", conditions: ["browser", "svelte"],
  loader: { ".woff2": "file", ".woff": "file", ".png": "file", ".svg": "file" },
  plugins: [{
    name: "svelte-browser-fixture",
    setup(builder) {
      builder.onResolve({ filter: /^\$lib\// }, ({ path }) => {
        const base = join(root, "src/lib", path.slice(5));
        return { path: existsSync(base) ? base : `${base}.ts` };
      });
      builder.onLoad({ filter: /\.svelte\.ts$/ }, ({ path }) => {
        const stripped = transformSync(readFileSync(path, "utf8"), { loader: "ts", sourcefile: path }).code;
        return { contents: compileModule(stripped, { filename: path }).js.code, loader: "js", resolveDir: dirname(path) };
      });
      builder.onLoad({ filter: /\.svelte$/ }, ({ path }) => {
        let source = readFileSync(path, "utf8");
        if (path.endsWith("WorkspaceSessionPane.svelte")) source = '<script>import WorkflowChatStrip from "$lib/WorkflowChatStrip.svelte"; let { session, language, workflow = null, onWorkflowAction, onOpenWorkflow } = $props();</script><section data-workspace-pane={session.id}>{#if workflow}<WorkflowChatStrip presence={workflow} {session} {language} onAction={(action) => onWorkflowAction(workflow, action)} onOpen={() => onOpenWorkflow(workflow.workflowId)} />{/if}<input aria-label="Preserved chat draft" /></section>';
        if (path.endsWith("WorkspaceInspector.svelte") || path.endsWith("WorkspaceReviewCenter.svelte")) source = '<div>Test inspector</div>';
        return { contents: compile(source, { filename: path, css: "injected" }).js.code, loader: "js", resolveDir: dirname(path) };
      });
    },
  }],
});

function nativeFixture() {
  try { localStorage.setItem("lume:tour:workspace:v1", "seen"); localStorage.setItem("lume:tour:board:v1", "seen"); localStorage.setItem("lume:tour:orb:v1", "seen"); } catch {}
  const callbacks = new Map();
  const listeners = new Map();
  let nextId = 1;
  const contract = { instruction: "Trabalhe no papel definido.", expectedInput: "Objetivo e contexto.", producedOutput: "Resultado para a próxima etapa.", completionCondition: "Entregar o resultado revisado." };
  const sessions = ["Pesquisa", "Implementação", "Revisão", "Monitoramento"].map((sessionName, index) => ({
    id: "session-" + index, nativeSessionId: "native-" + index, sessionName, agent: ["codex", "claude_code", "opencode", "omp"][index],
    agentLabel: ["Codex", "Claude Code", "OpenCode", "Oh My Pi"][index], project: "Lume · teste", workingDirectory: "/fixture/lume",
    source: "desktop", controlOrigin: "lume", status: "waiting_for_input", statusLabel: "Esperando ação",
    startedAt: new Date().toISOString(), updatedAt: Date.now(), results: [], activities: [], activityTotal: 0,
    permissionProfile: { canRespondFromLume: true, mode: "full_access" },
    capabilities: { canPrompt: true, canReadResults: true, canTakeControl: false, promptDeliveries: ["new_turn"] },
    workSummary: { files: [], checks: [], todos: [], sources: [] },
  }));
  const steps = sessions.slice(0, 2).map((session, index) => ({ id: "step-" + session.nativeSessionId, sessionNativeId: session.nativeSessionId, role: index ? "implementer" : "planner", customRoleLabel: "", attempt: 0, ...contract }));
  const group = { id: "orb-fixture", terminalGroupId: "orb-fixture-group", steps, connections: [{ id: "connection-fixture", fromStepId: steps[0].id, toStepId: steps[1].id, includeResponse: true, includeFiles: true, includeTests: true, contextPolicy: "standard", contextSelection: { response: true, files: true, checks: true, plan: false, activity: false, diffs: false }, requiresApproval: true, advanceMode: "manual", additionalInstruction: "" }] };
  const fake = window.__fixture = { sessions, runs: {}, starts: 0, saved: 0, calls: [], preferences: null };
  fake.emit = (event, payload) => {
    for (const [id, listener] of listeners) if (listener.event === event) callbacks.get(listener.handler)?.({ event, id, payload: structuredClone(payload) });
  };
  fake.status = (status, patch = {}) => {
    const current = fake.runs["orb-fixture"];
    const next = { ...current, status, updatedAt: Math.max(Date.now(), current.updatedAt + 1), ...(status === "completed" ? { steps: current.steps.map(step => ({ ...step, status: "completed" })) } : {}), ...patch };
    fake.runs[next.workflowId] = next;
    fake.emit("lume://workflow-run-changed", next);
    return structuredClone(next);
  };
  // Keep the draft on the same chat that the board's first card opens. Without an
  // explicit layout, equal-status fixture sessions are ordered by their timestamps
  // and opening another card legitimately replaces the focused pane.
  const restoreLayout = new URLSearchParams(location.search).has("restore-layout");
  localStorage.setItem("lume:workspace-layout:v1", JSON.stringify(restoreLayout ? {
    primaryId: "old-2", secondaryId: "old-0", tertiaryId: "old-1", focusedPaneId: "old-0",
    splitRatio: .42, tertiaryRatio: .28,
    references: { "old-2": { agent: "opencode", nativeSessionId: "native-2" }, "old-0": { agent: "codex", nativeSessionId: "native-0" }, "old-1": { agent: "claude_code", nativeSessionId: "native-1" } },
  } : { primaryId: "session-0", focusedPaneId: "session-0" }));
  localStorage.setItem("lume:workflow-board:open", restoreLayout ? "false" : "true");
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_, id) => listeners.delete(id) };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "workspace" }, currentWebview: { label: "workspace" } },
    transformCallback(callback) { const id = nextId++; callbacks.set(id, callback); return id; },
    unregisterCallback(id) { callbacks.delete(id); },
    async invoke(command, args = {}) {
      // Match Tauri's JSON boundary, including proxied Svelte state in event payloads.
      args = JSON.parse(JSON.stringify(args));
      fake.calls.push(command);
      if (command === "plugin:event|listen") { const id = nextId++; listeners.set(id, args); return id; }
      if (command === "plugin:event|unlisten") { listeners.delete(args.eventId); return; }
      if (command === "plugin:event|emit") { fake.emit(args.event, args.payload); return; }
      if (command === "get_preferences") {
        fake.preferences ??= JSON.parse(localStorage.getItem("fixture:preferences") || "null") || { ...structuredClone(window.__fixtureDefaults), language: "pt-BR", darkMode: true, workflowGroups: [group] };
        return structuredClone(fake.preferences);
      }
      if (command === "set_preferences") { fake.preferences = args.preferences; localStorage.setItem("fixture:preferences", JSON.stringify(fake.preferences)); fake.saved++; return; }
      if (command === "get_hub_session") return structuredClone(sessions.find((session) => session.id === args.sessionId) ?? null);
      if (command === "get_hub_snapshot") return { protocolVersion: 1, desktopVersion: "0.15.3", generatedAt: Date.now(), features: [], sessions, internalServices: [], workflowGroups: [group], workflowHistory: [] };
      if (command === "get_workflow_role_contract") return { ...contract, instruction: "Papel: " + args.role };
      if (command === "get_workflow_run") return structuredClone(fake.runs[args.workflowId] ?? null);
      if (command === "start_workflow_run") {
        assertSaved();
        fake.starts++;
        const now = Date.now();
        const run = { id: "run-" + fake.starts, workflowId: args.group.id, objective: args.objective, status: "running", currentStepId: args.group.steps[0].id, steps: args.group.steps.map((step, index) => ({ stepId: step.id, status: index ? "pending" : "running", attempt: 1 })), handoffApproved: false, recovering: false, transitionCount: 0, createdAt: now, updatedAt: now };
        fake.runs[run.workflowId] = run;
        return structuredClone(run);
        function assertSaved() {
          if (!fake.preferences.workflowGroups.some((saved) => JSON.stringify(saved) === JSON.stringify(args.group))) throw new Error("Execution began before saving the definition");
        }
      }
      const actions = { pause_workflow_run: "paused", resume_workflow_run: "running", approve_workflow_handoff: "ready", answer_workflow_question: "running", advance_workflow_run: "running", retry_workflow_step: "running", skip_workflow_step: "ready", cancel_workflow_run: "cancelled" };
      if (actions[command]) return fake.status(actions[command]);
      if (command === "preview_workflow_context") return { markdown: "# Contexto do teste\n\nResposta e arquivos selecionados.", estimatedTokens: 42, files: [], checks: [], redactions: [] };
      if (command.includes("version")) return "0.15.3";
      if (command.includes("scale_factor")) return 1;
      if (command.includes("position")) return { x: 0, y: 0 };
      if (command.includes("is_maximized")) return false;
      if (command === "get_shortcut_registration_error") return null;
      return [];
    },
  };
}

const server = createServer((request, response) => {
  const path = new URL(request.url, "http://localhost").pathname;
  if (path === "/") {
    response.setHeader("content-type", "text/html");
    response.end('<html><head><link rel="stylesheet" href="/app.css"></head><body><div id="app"></div><script type="module" src="/app.js"></script></body></html>');
  } else {
    const bundled = join(output, path.slice(1));
    const publicAsset = join(root, "static", path.slice(1));
    const file = bundled.startsWith(output + sep) && existsSync(bundled) ? bundled : publicAsset;
    if ((!file.startsWith(output + sep) && !file.startsWith(join(root, "static") + sep)) || !existsSync(file)) { response.writeHead(404).end(); return; }
    const mime = { ".css": "text/css", ".js": "text/javascript", ".png": "image/png", ".svg": "image/svg+xml", ".woff2": "font/woff2", ".woff": "font/woff" };
    response.setHeader("content-type", mime[extname(file)] || "application/octet-stream");
    response.end(readFileSync(file));
  }
});
server.listen(0, "127.0.0.1");
await once(server, "listening");
const browser = spawn(executable, browserArguments(), { stdio: ["ignore", "ignore", "pipe"] });
let socket;
try {
  const endpoint = await new Promise((resolve, reject) => {
    let log = "";
    const timer = setTimeout(() => reject(new Error("Chromium startup timeout: " + log.slice(-1000))), 15000);
    browser.stderr.on("data", (chunk) => { log += chunk; const match = log.match(/DevTools listening on (ws:\/\/\S+)/); if (match) { clearTimeout(timer); resolve(match[1]); } });
    browser.once("exit", (code) => { clearTimeout(timer); reject(new Error("Chromium exited: " + code + " " + log.slice(-1000))); });
  });
  socket = new WebSocket(endpoint);
  await once(socket, "open");
  const pending = new Map();
  let sequence = 0;
  const failures = [];
  socket.addEventListener("message", ({ data }) => {
    const message = JSON.parse(data);
    if (message.id) { const callback = pending.get(message.id); pending.delete(message.id); message.error ? callback.reject(new Error(message.error.message)) : callback.resolve(message.result); }
    if (message.method === "Runtime.exceptionThrown") failures.push(message.params.exceptionDetails.exception?.description || message.params.exceptionDetails.text);
  });
  function send(method, params = {}, sessionId) {
    const id = ++sequence;
    return new Promise((resolve, reject) => { pending.set(id, { resolve, reject }); socket.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) })); });
  }
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  const call = (method, params) => send(method, params, sessionId);
  await call("Runtime.enable");
  await call("Page.enable");
  await call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
  await call("Page.addScriptToEvaluateOnNewDocument", { source: "(" + nativeFixture.toString() + ")()" });
  async function evaluate(expression) {
    const result = await call("Runtime.evaluate", { expression, returnByValue: true, awaitPromise: true });
    if (result.exceptionDetails) throw new Error(result.exceptionDetails.exception?.description || result.exceptionDetails.text);
    return result.result.value;
  }
  const delay = (time = 60) => new Promise((resolve) => setTimeout(resolve, time));
  async function keypress(key, code, windowsVirtualKeyCode) {
    await call("Input.dispatchKeyEvent", { type: "keyDown", key, code, windowsVirtualKeyCode });
    await call("Input.dispatchKeyEvent", { type: "keyUp", key, code, windowsVirtualKeyCode });
    await delay();
  }
  async function checkSemanticContrast(theme) {
    const colors = await evaluate("(() => { const board = getComputedStyle(document.querySelector('.workflow-board')); return { danger: board.getPropertyValue('--board-danger').trim(), warning: board.getPropertyValue('--board-warning').trim(), background: getComputedStyle(document.querySelector('.board-panel')).backgroundColor }; })()");
    const luminance = (color) => {
      const channels = color.startsWith("#") ? color.slice(1).match(/../g).map(value => parseInt(value, 16)) : color.match(/[\d.]+/g).slice(0, 3).map(Number);
      const scale = color.startsWith("color(srgb ") ? 1 : 255;
      const linear = channels.map(value => { const c = value / scale; return c <= .04045 ? c / 12.92 : ((c + .055) / 1.055) ** 2.4; });
      return linear[0] * .2126 + linear[1] * .7152 + linear[2] * .0722;
    };
    for (const tone of ["danger", "warning"]) {
      const a = luminance(colors[tone]), b = luminance(colors.background);
      assert.ok((Math.max(a, b) + .05) / (Math.min(a, b) + .05) >= 4.5, theme + " " + tone + " foreground contrast: " + JSON.stringify(colors));
    }
  }
  async function wait(expression) {
    const deadline = Date.now() + 12000;
    while (Date.now() < deadline) { if (await evaluate(expression)) return; await delay(); }
    await screenshot("failure");
    const state = await evaluate("({ groups: window.__fixture.preferences?.workflowGroups, cards: Array.from(document.querySelectorAll('.board-card')).map(card => ({ id: card.dataset.boardCard, left: card.style.left, top: card.style.top })), canvas: document.querySelector('.board-viewport')?.className, banners: document.querySelector('.system-banner-stack')?.textContent, trace: window.__dragTrace })");
    throw new Error("Timed out: " + expression + "\n" + JSON.stringify(state) + "\n" + failures.join("\n") + "\nScreenshot: " + output);
  }
  const click = async (selector) => { await evaluate("document.querySelector(" + JSON.stringify(selector) + ").click()"); await delay(); };
  async function pointerDrag(source, target, dx = 0, dy = 0) {
    const point = (selector) => evaluate("(() => { const r = document.querySelector(" + JSON.stringify(selector) + ").getBoundingClientRect(); return { x: r.x + r.width/2, y: r.y + r.height/2 }; })()");
    const from = await point(source);
    const to = target ? await point(target) : { x: from.x + dx, y: from.y + dy };
    await evaluate("window.__dragTrace = { from: " + JSON.stringify(from) + ", to: " + JSON.stringify(to) + ", hit: document.elementFromPoint(" + from.x + "," + from.y + ")?.outerHTML.slice(0,400), events: [] }; if (!window.__traceInstalled) { window.__traceInstalled = true; for (const type of ['pointerdown', 'pointermove', 'pointerup', 'gotpointercapture', 'lostpointercapture']) document.addEventListener(type, event => window.__dragTrace?.events.push({ type, x: event.clientX, y: event.clientY, target: event.target.className?.baseVal ?? event.target.className, canvas: document.querySelector('.board-viewport')?.className }), true); }");
    await call("Input.dispatchMouseEvent", { type: "mousePressed", ...from, button: "left", buttons: 1, clickCount: 1 });
    for (let step = 1; step <= 5; step++) {
      await call("Input.dispatchMouseEvent", { type: "mouseMoved", x: from.x + (to.x - from.x) * step / 5, y: from.y + (to.y - from.y) * step / 5, button: "left", buttons: 1 });
      await delay(20);
    }
    await call("Input.dispatchMouseEvent", { type: "mouseReleased", ...to, button: "left", buttons: 0, clickCount: 1 });
    await delay(120);
  }
  async function screenshot(name) {
    await evaluate("document.fonts.ready");
    await delay(240); // Settle the panel's entrance/exit before judging the render.
    const { data } = await call("Page.captureScreenshot", { format: "png" });
    writeFileSync(join(output, name + ".png"), Buffer.from(data, "base64"));
  }
  await call("Page.navigate", { url: "http://127.0.0.1:" + server.address().port });
  await wait("document.querySelectorAll('.board-card').length === 2");
  await wait("document.querySelector('.workflow-board.entered')");
  await wait("getComputedStyle(document.querySelector('.workflow-board')).opacity === '1'"); // the board fades in
  // An Orb workflow with no board layout whose route fits the slots opens in the basic board.
  assert.equal(await evaluate("document.querySelector('[data-board-layout=\"basic\"]').getAttribute('aria-pressed')"), "true", "a fitting workflow opens in the slots");
  assert.deepEqual(await evaluate("Array.from(document.querySelectorAll('[data-slot]')).map(slot => slot.dataset.slotRole + ':' + (slot.querySelector('.board-card')?.dataset.boardCard ?? '-'))"),
    ["planner:step-native-0", "implementer:step-native-1", "reviewer:-"], "each step sits in its role's slot");
  await screenshot("basic-orb-dark");
  await click('[data-board-layout="canvas"]');
  await wait("document.querySelector('.board-viewport') && document.querySelectorAll('.board-card').length === 2");
  assert.equal(await evaluate("parseFloat(document.querySelector('[data-board-card=\"step-native-1\"]').style.left) > parseFloat(document.querySelector('[data-board-card=\"step-native-0\"]').style.left)"), true, "the canvas lays the cards out in chain order");
  await click('[aria-label="Aumentar zoom"]');
  assert.equal(await evaluate("document.querySelector('.zoom-label').textContent"), "120%");
  await click('[aria-label="Restaurar zoom"]');
  assert.equal(await evaluate("document.querySelector('.zoom-label').textContent"), "100%");
  // The wheel zooms around the cursor (it never scrolls the grid), with or without Ctrl.
  const worldBefore = await evaluate("document.querySelector('.board-world').style.transform");
  await evaluate("document.querySelector('.board-viewport').dispatchEvent(new WheelEvent('wheel', { deltaY: -100, clientX: 600, clientY: 400, bubbles: true, cancelable: true }))");
  assert.ok(Number(await evaluate("parseInt(document.querySelector('.zoom-label').textContent)")) > 100, "wheel up zooms in");
  await evaluate("document.querySelector('.board-viewport').dispatchEvent(new WheelEvent('wheel', { deltaY: 300, clientX: 600, clientY: 400, bubbles: true, cancelable: true }))");
  assert.ok(Number(await evaluate("parseInt(document.querySelector('.zoom-label').textContent)")) < 100, "wheel down zooms out");
  assert.notEqual(await evaluate("document.querySelector('.board-world').style.transform"), worldBefore);
  await click('[aria-label="Restaurar zoom"]');
  assert.equal(await evaluate("document.querySelector('.board-chat-layer').inert"), true);
  await evaluate("document.querySelector('[aria-label=\"Preserved chat draft\"]').value = 'rascunho preservado'");
  await evaluate("document.querySelector('.session-row[aria-label=\"Revisão\"]')?.dispatchEvent(new DragEvent('dragstart', { bubbles: true, cancelable: true, dataTransfer: new DataTransfer() }))");
  await evaluate("(() => { const target = document.querySelector('.board-viewport'); const r = target.getBoundingClientRect(); const dataTransfer = new DataTransfer(); dataTransfer.setData('text/x-lume-session', 'session-2'); target.dispatchEvent(new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer, clientX: r.left + 820, clientY: r.top + 270 })); })()");
  await wait("document.querySelector('.board-card.ghost')");
  await screenshot("drag-ghost");
  assert.equal(await evaluate("document.querySelector('.session-drag-preview')"), null, "the floating preview gives way to the board card");
  assert.equal(await evaluate("document.querySelector('.board-card.ghost .agent-badge') !== null"), true, "the card shows the agent type");
  await evaluate("(() => { const target = document.querySelector('.board-viewport'); const r = target.getBoundingClientRect(); const dataTransfer = new DataTransfer(); dataTransfer.setData('text/x-lume-session', 'session-2'); target.dispatchEvent(new DragEvent('drop', { bubbles: true, cancelable: true, dataTransfer, clientX: r.left + 820, clientY: r.top + 270 })); })()");
  await wait("document.querySelectorAll('.board-card').length === 3");
  await click('[aria-label="Fechar painel"]');
  await pointerDrag('[data-board-card="step-native-1"] .port-out', '[data-board-card="step-native-2"] .card-body');
  await wait("window.__fixture.preferences.workflowGroups[0].connections.length === 2");
  await pointerDrag('[data-board-card="step-native-2"] .port-out', '[data-board-card="step-native-0"] .card-body');
  assert.equal(await evaluate("window.__fixture.preferences.workflowGroups[0].connections.length"), 2, "cycle is refused");
  await wait("document.querySelector('.system-banner-stack').textContent.includes('laço')");
  await pointerDrag('[data-board-card="step-native-0"] .card-body', null, 37, 23);
  assert.equal(await evaluate("parseFloat(document.querySelector('[data-board-card=\"step-native-0\"]').style.left)"), 133, "cards do not snap to a grid");
  await click(".settings-button");
  await wait("document.querySelector('.workspace-settings')");
  await evaluate("document.querySelector('[aria-label=\"Fechar ajustes\"]').focus()");
  await keypress("Delete", "Delete", 46);
  assert.equal(await evaluate("window.__fixture.preferences.workflowGroups[0].steps.length"), 3, "settings keys do not delete the underlying workflow selection");
  await keypress("Escape", "Escape", 27);
  await wait("document.querySelector('.settings-button').getAttribute('aria-expanded') === 'false'");
  assert.equal(await evaluate("document.querySelector('.workflow-board').hidden"), false, "settings Escape does not close the board");
  assert.equal(await evaluate("document.querySelector('.board-card.selected')?.dataset.boardCard"), "step-native-0", "settings Escape does not clear the board selection");
  await checkSemanticContrast("dark");
  await click('[aria-label="Fechar painel"]');
  await click(".edge-hub");
  await wait("document.querySelector('.edge-popover .edge-menu')");
  await screenshot("edge-menu");
  assert.equal(await evaluate("document.querySelectorAll('.edge-menu button').length"), 2, "the pipe button offers settings and an intermediate agent");
  assert.equal(await evaluate("(() => { const hub = document.querySelector('.edge-hub').getBoundingClientRect(); const pop = document.querySelector('.edge-popover').getBoundingClientRect(); return pop.top >= hub.bottom - 2 && pop.left < hub.left + hub.width / 2 && pop.right > hub.left + hub.width / 2; })()"), true, "the menu opens under the pipe button");
  await click('[data-edge-action="settings"]');
  await wait("document.querySelector('.edge-popover .bridge .context-policy')");
  await screenshot("edge-settings");
  assert.equal(await evaluate("document.querySelectorAll('.edge-popover .share-options button').length"), 6, "the connection window's context chips");
  assert.equal(await evaluate("document.querySelectorAll('.edge-popover .transition-toggle [role=radio]').length === 2 && !document.querySelector('.edge-popover .approval')"), true, "one handoff choice: approval or automatic");
  await click(".edge-popover .context-policy button:nth-child(3)");
  await wait("window.__fixture.preferences.workflowGroups[0].connections[0].contextPolicy === 'detailed'");
  await click(".edge-popover .share-options button:nth-child(2)");
  await wait("window.__fixture.preferences.workflowGroups[0].connections[0].contextPolicy === 'custom'");
  await evaluate("(() => { const field = document.querySelector('[aria-label=\"Objetivo do workflow\"]'); field.value = 'Teste de encadeamento'; field.dispatchEvent(new Event('input', { bubbles: true })); })()");
  await click(".edge-popover .instruction-toggle:nth-of-type(2)");
  await click(".edge-popover .preview-run");
  await wait("document.querySelector('.bridge-preview')?.textContent.includes('42')");
  await screenshot("desktop-dark");
  await click(".board-run .primary");
  await wait("document.querySelector('.board-run').dataset.status === 'running'");
  assert.match(await evaluate("getComputedStyle(document.querySelector('.board-card.working') || document.body).animationName"), /card-sway/, "the running step's card sways");
  await click(".board-run .run-actions button:not(.primary):not(.danger)");
  await wait("document.querySelector('.board-run').dataset.status === 'paused'");
  await click(".board-run .primary");
  await wait("document.querySelector('.board-run').dataset.status === 'running'");
  await evaluate("window.__fixture.status('waiting_for_approval', { pendingConnectionId: 'connection-fixture' })");
  await wait("document.querySelector('.edge-hub.waiting')");
  // The sidebar follows the same run event: the workflow's own row shows the wait, and its chats name their role.
  assert.equal(await evaluate("document.querySelector('[data-sidebar-tab=\"all\"]').getAttribute('aria-selected')"), "true", "the sidebar opens on every chat");
  assert.equal(await evaluate("document.querySelector('.workflow-row')"), null, "the All tab lists chats only");
  assert.equal(await evaluate("document.querySelector('.session-tree-item:not(.nested) .session-row[aria-label=\"Pesquisa\"] .workflow-role-mark.role-planner') !== null"), true, "a workflow chat stays a plain row in All, naming its role");
  await click('[data-sidebar-tab="workflows"]');
  await wait("document.querySelector('.workflow-row[data-sidebar-workflow=\"orb-fixture\"] .workflow-row-dot.tone-approval')");
  assert.equal(await evaluate("document.querySelector('.workflow-row[data-sidebar-workflow=\"orb-fixture\"] .workflow-row-state').textContent.trim()"), "Aguardando aprovação", "the workflow row says what the run waits for");
  assert.equal(await evaluate("document.querySelector('[data-workflow-member=\"orb-fixture\"] .session-row[aria-label=\"Pesquisa\"] .workflow-role-mark.role-planner') !== null"), true, "a nested chat shows only its role");
  assert.match(await evaluate("document.querySelector('.session-row[aria-label=\"Pesquisa\"] .session-select').getAttribute('aria-label')"), /Etapa 1\/3 · Planejador · .* · Aguardando aprovação/, "the row names its workflow step");
  assert.equal(await evaluate("document.querySelector('.session-row[aria-label=\"Monitoramento\"]')"), null, "the Workflows tab leaves out chats outside workflows");
  await click('[data-sidebar-tab="all"]');
  assert.equal(await evaluate("document.querySelector('.session-row[aria-label=\"Monitoramento\"] .workflow-role-mark')"), null, "chats outside the workflow show no role");
  assert.equal(await evaluate("document.querySelectorAll('.board-card:not(.ghost) .card-orb').length === document.querySelectorAll('.board-card:not(.ghost)').length"), true, "every card carries a status orb");
  assert.equal(await evaluate("document.querySelectorAll('.card-orb.orb-approval').length"), 1, "the step whose result waits for a decision says so");
  await wait("document.querySelector('.edge-approve')");
  await click(".edge-approve"); // the arrow itself lets the handoff through
  await wait("document.querySelector('.board-run').dataset.status === 'ready'");
  assert.equal(await evaluate("document.querySelector('.edge-approve')"), null, "nothing left to approve on the arrow");
  await click(".board-run .primary");
  await wait("document.querySelector('.board-run').dataset.status === 'running'");
  // A doubt the orchestrator cannot answer stops the run before the handoff and asks the person.
  await evaluate("window.__fixture.status('waiting_for_user', { pendingConnectionId: null, question: { originStepId: 'step-fixture-1', stepId: 'step-fixture-0', route: 'to_user', text: 'Qual banco usar?', createdAt: Date.now() } })");
  await wait("document.querySelector('.board-run .run-question')");
  assert.match(await evaluate("document.querySelector('.run-question header').textContent"), /O orquestrador tem uma dúvida/, "the run says the orchestrator has a question");
  assert.equal(await evaluate("document.querySelector('.run-question p').textContent"), "Qual banco usar?");
  assert.equal(await evaluate("document.querySelector('.question-reply .primary').disabled"), true, "an empty answer cannot be sent");
  await screenshot("question");
  await evaluate("(() => { const field = document.querySelector('.question-reply textarea'); field.value = 'Postgres'; field.dispatchEvent(new Event('input', { bubbles: true })); })()");
  await click(".question-reply .primary");
  await wait("window.__fixture.calls.includes('answer_workflow_question')");
  await wait("document.querySelector('.board-run').dataset.status === 'running'");
  // The chat whose result goes out carries the same approval in its strip, and only that action.
  await evaluate("window.__fixture.status('waiting_for_approval', { pendingConnectionId: 'connection-fixture' })");
  await wait("document.querySelector('[data-workspace-pane=\"session-0\"] .workflow-strip [data-workflow-action=\"approve\"]')");
  assert.match(await evaluate("document.querySelector('[data-workspace-pane=\"session-0\"] .workflow-strip').textContent"), /Etapa 1\/3 · Planejador .*Handoff para Implementador aguardando aprovação/, "the strip names the step and the waiting handoff");
  const approvals = await evaluate("window.__fixture.calls.filter(command => command === 'approve_workflow_handoff').length");
  await click('[data-workspace-pane="session-0"] [data-workflow-action="approve"]');
  await wait("window.__fixture.calls.filter(command => command === 'approve_workflow_handoff').length === " + (approvals + 1));
  await wait("document.querySelector('.board-run').dataset.status === 'ready'");
  await wait("document.querySelector('[data-workspace-pane=\"session-0\"] [data-workflow-action=\"advance\"]')");
  await click(".board-run .primary");
  await wait("document.querySelector('.board-run').dataset.status === 'running'");
  await evaluate("window.__fixture.status('failed', { error: 'Falha simulada' })");
  await click(".board-run .primary");
  await wait("document.querySelector('.board-run').dataset.status === 'running'");
  await evaluate("window.__fixture.status('failed', { error: 'Etapa indisponível' })");
  await evaluate("Array.from(document.querySelectorAll('.run-actions button')).find(button => button.textContent.includes('Ignorar')).click()");
  await wait("document.querySelector('.board-run').dataset.status === 'ready'");
  await evaluate("window.__fixture.status('ready', { recovering: true })");
  await wait("document.querySelector('.board-run .primary').disabled");
  await evaluate("window.__fixture.status('ready', { recovering: false })");
  await click(".board-run .danger");
  await wait("document.querySelector('.board-run').dataset.status === 'cancelled'");
  await click(".board-run .primary");
  await wait("window.__fixture.starts === 2");
  await evaluate("window.__fixture.status('completed', { error: undefined })");
  await wait("document.querySelector('.board-run').dataset.status === 'completed'");
  await wait("!document.querySelector('.workflow-strip')");
  await evaluate("(() => { const r = window.__fixture.runs['orb-fixture']; window.__fixture.emit('lume://workflow-run-changed', { ...r, status: 'running', updatedAt: r.updatedAt - 1 }); })()");
  assert.equal(await evaluate("document.querySelector('.board-run').dataset.status"), "completed", "stale events do not rewind the run");
  await click('[data-board-card="step-native-0"] .card-body');
  await evaluate("Array.from(document.querySelectorAll('.panel-actions button')).find(button => button.textContent.includes('Abrir chat')).click()");
  await wait("document.querySelector('.workflow-board').hidden");
  assert.equal(await evaluate("document.querySelector('[aria-label=\"Preserved chat draft\"]').value"), "rascunho preservado", "returning to chats retains drafts");
  await click('[aria-label="Board de workflow"]');
  await wait("!document.querySelector('.workflow-board').hidden");
  await evaluate("(async () => { const p = window.__fixture.preferences; p.darkMode = false; await window.__TAURI_INTERNALS__.invoke('set_preferences', { preferences: p }); window.__fixture.emit('lume://preferences-changed', p); })()");
  await delay(240);
  await screenshot("desktop-light");
  await checkSemanticContrast("light");
  assert.equal(await evaluate("document.documentElement.scrollWidth <= innerWidth"), true, "board does not overflow the window");
  await call("Page.reload");
  await wait("document.querySelectorAll('.board-card').length === 3");
  assert.equal(await evaluate("parseFloat(document.querySelector('[data-board-card=\"step-native-0\"]').style.left)"), 133, "layout survives reopening");
  await click('[data-board-card="step-native-1"] .card-body');
  await evaluate("document.querySelector('.board-viewport').focus()");
  await call("Input.dispatchKeyEvent", { type: "keyDown", key: "Delete", code: "Delete", windowsVirtualKeyCode: 46 });
  await call("Input.dispatchKeyEvent", { type: "keyUp", key: "Delete", code: "Delete", windowsVirtualKeyCode: 46 });
  await wait("window.__fixture.preferences.workflowGroups[0].steps.length === 2");
  assert.equal(await evaluate("window.__fixture.preferences.workflowGroups[0].connections[0].toStepId"), "step-native-2", "removing a middle step reconnects its neighbors");
  await click(".edge-hub");
  await click('[data-edge-action="insert"]');
  await wait("document.querySelector('.edge-popover .agent-options')");
  // The board follows the agents from a throttled copy, so a newly listed agent can take a moment to be offered.
  await wait("Array.from(document.querySelectorAll('.agent-options button')).some(button => button.textContent.includes('Implementação'))");
  await evaluate("Array.from(document.querySelectorAll('.agent-options button')).find(button => button.textContent.includes('Implementação')).click()");
  await wait("window.__fixture.preferences.workflowGroups[0].steps.length === 3");
  assert.equal(await evaluate("window.__fixture.preferences.workflowGroups[0].connections.length"), 2, "an optional intermediate agent splits the arrow");
  // The simulator previews card and pipe states without a real run.
  await wait("document.querySelector('.sim-toggle')");
  await click(".sim-toggle");
  await wait("document.querySelector('.board-sim')");
  assert.equal(await evaluate("document.querySelectorAll('.board-card.working').length"), 1, "the simulated running step sways");
  assert.ok(await evaluate("document.querySelector('.board-card.working .card-activity')?.textContent.length > 3"), "and shows what it is doing");
  assert.match(await evaluate("document.querySelector('.board-card.working .card-speech')?.textContent ?? ''"), /navigation/, "the agent's latest words sit in a bubble beside its card");
  await evaluate("(() => { const select = document.querySelector('.sim-step select[aria-label=\"Precisa de atenção\"]'); select.value = 'permission'; select.dispatchEvent(new Event('change', { bubbles: true })); })()");
  await wait("document.querySelector('.card-attention')");
  await wait("getComputedStyle(document.querySelector('.card-speech')).opacity === '1'");
  await screenshot("simulator");
  assert.equal(await evaluate("document.querySelector('.board-run')"), null, "the real run bar steps aside during a simulation");
  await click('.board-sim [aria-label="Fechar a simulação"]');
  await wait("!document.querySelector('.board-sim') && document.querySelector('.board-run')");
  await click('[data-board-card="step-native-0"] .card-body');
  await call("Emulation.setDeviceMetricsOverride", { width: 1024, height: 720, deviceScaleFactor: 1, mobile: false });
  await wait("document.querySelector('.board-viewport').clientWidth < 800");
  await click('[aria-label="Ajustar à tela"]');
  await delay(200);
  await screenshot("compact-light");
  await evaluate("(async () => { const p = window.__fixture.preferences; p.darkMode = true; await window.__TAURI_INTERNALS__.invoke('set_preferences', { preferences: p }); window.__fixture.emit('lume://preferences-changed', p); })()");
  await screenshot("compact-dark");
  assert.equal(await evaluate("(() => { const canvas = document.querySelector('.board-viewport').getBoundingClientRect(); const panel = document.querySelector('.board-panel').getBoundingClientRect(); return Array.from(document.querySelectorAll('.board-card')).every(card => { const r = card.getBoundingClientRect(); return r.left >= canvas.left && r.right <= panel.left && r.top >= canvas.top + 65; }); })()"), true, "fit keeps cards clear of the editor and toolbar after resizing");
  for (const height of [720, 560]) {
    await call("Emulation.setDeviceMetricsOverride", { width: 1024, height, deviceScaleFactor: 1, mobile: false });
    await wait("document.querySelector('.board-viewport').clientHeight > " + (height - 120));
    await click('[aria-label="Ajustar à tela"]');
    await click(".edge-hub");
    await click('[data-edge-action="settings"]');
    await wait("document.querySelector('.edge-popover .bridge')");
    await click(".edge-popover .instruction-toggle");
    await delay(220);
    assert.equal(await evaluate("(() => { const pop = document.querySelector('.edge-popover'); const bridge = pop.querySelector('.bridge'); const r = pop.getBoundingClientRect(); const board = document.querySelector('.workflow-board').getBoundingClientRect(); return bridge.scrollHeight <= bridge.clientHeight + 1 && r.top >= board.top && r.bottom <= board.bottom; })()"), true, "the connection window fits at " + height + "px without vertical overflow");
    await screenshot("edge-settings-" + height);
    await evaluate("document.querySelector('.help-trigger').focus()");
    await delay(220);
    assert.equal(await evaluate("(() => { const tip = document.querySelector('.help-tooltip'); const pop = document.querySelector('.edge-popover').getBoundingClientRect(); const r = tip.getBoundingClientRect(); const board = document.querySelector('.workflow-board').getBoundingClientRect(); return Number(getComputedStyle(tip).opacity) > .9 && r.height > 250 && r.width >= 250 && tip.scrollHeight <= tip.clientHeight + 1 && r.top >= board.top && r.bottom <= board.bottom && r.left >= board.left && r.right <= board.right && (tip.classList.contains('inside') || r.left >= pop.right - 1 || r.right <= pop.left + 1); })()"), true, "the help is large and fits inside the window at " + height + "px");
    await screenshot("edge-help-" + height);
    await evaluate("document.activeElement.blur()");
    await click('[aria-label="Fechar"]');
  }
  // The sidebar menu builds a workflow without the board: a new one from a chat, then a second chat appended to it.
  await call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
  await click('[aria-label="Board de workflow"]');
  await wait("document.querySelector('.workflow-board').hidden");
  const openMenu = (name) => evaluate("(() => { const row = document.querySelector('.session-row[aria-label=" + JSON.stringify(name).replace(/"/g, '\\"') + "]'); const r = row.getBoundingClientRect(); row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left + 40, clientY: r.top + 20 })); })()");
  const pickWorkflow = async (target) => {
    await wait("document.querySelector('.session-context-workflows [aria-haspopup]')");
    await click(".session-context-workflows [aria-haspopup]");
    await wait("document.querySelector('[data-workflow-target=\"" + target + "\"]')");
    await click('[data-workflow-target="' + target + '"]');
  };
  // The chat's menu, opened at the bottom right corner of the window, stays whole inside it, in a tall and a short window.
  for (const height of [800, 520]) {
    await call("Emulation.setDeviceMetricsOverride", { width: 1280, height, deviceScaleFactor: 1, mobile: false });
    // This fixture stands in for the chat pane, which opens the same menu (`openSessionContextMenu`) at the mouse
    // position when an empty part of the chat is right clicked, so the sidebar row is the way in here.
    await evaluate("document.querySelector('.session-row').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: innerWidth - 3, clientY: innerHeight - 3 }))");
    await wait("document.querySelector('.session-context-menu')");
    await delay(120);
    const box = await evaluate("(() => { const r = document.querySelector('.session-context-menu').getBoundingClientRect(); return { left: r.left, top: r.top, right: r.right, bottom: r.bottom, width: innerWidth, height: innerHeight }; })()");
    assert.ok(box.left >= 0 && box.top >= 0 && box.right <= box.width && box.bottom <= box.height, `the menu stays inside a ${height}px window: ${JSON.stringify(box)}`);
    await keypress("Escape", "Escape", 27);
    await wait("!document.querySelector('.session-context-menu')");
  }
  await call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
  await openMenu("Pesquisa");
  await pickWorkflow("orb-fixture");
  await wait("document.querySelector('.system-banner-stack')?.textContent.includes('já é uma etapa')");
  assert.equal(await evaluate("document.querySelector('.workflow-board').hidden"), true, "a refused addition leaves the board closed");
  await openMenu("Monitoramento");
  await pickWorkflow("new");
  await wait("window.__fixture.preferences.workflowGroups.length === 2 && !document.querySelector('.workflow-board').hidden");
  const created = await evaluate("window.__fixture.preferences.workflowGroups[1].id");
  await openMenu("Pesquisa");
  await pickWorkflow(created);
  await wait("window.__fixture.preferences.workflowGroups[1].steps.length === 2");
  assert.deepEqual(await evaluate("(() => { const g = window.__fixture.preferences.workflowGroups[1]; return { steps: g.steps.map(step => step.sessionNativeId + ':' + step.role), arrows: g.connections.map(c => c.fromStepId + '>' + c.toStepId) }; })()"),
    { steps: ["native-3:planner", "native-0:implementer"], arrows: ["step-native-3>step-native-0"] }, "the menu chains the chat after the end of the route");
  await wait("document.querySelectorAll('.board-card:not(.ghost)').length === 2 && document.querySelector('.workflow-name')?.value === 'Workflow 2'");
  // The sidebar tabs: All lists every chat once; Workflows shows each workflow as a row with its chats nested; Groups
  // holds the chat groups, which can hold workflows too.
  const found = (selector) => "document.querySelector(" + JSON.stringify(selector) + ")";
  const rowOf = (id) => '.workflow-row[data-sidebar-workflow="' + id + '"]';
  const membersOf = (id) => '[data-workflow-member="' + id + '"]';
  const plainRows = () => evaluate("Array.from(document.querySelectorAll('.session-tree-item:not(.nested) .session-row')).map(row => row.getAttribute('aria-label')).sort().join()");
  await click('[aria-label="Board de workflow"]');
  await wait("document.querySelector('.workflow-board').hidden");
  assert.equal(await plainRows(), "Implementação,Monitoramento,Pesquisa,Revisão", "All lists every chat once, workflow members included");
  assert.equal(await evaluate("document.querySelectorAll('.workflow-row').length"), 0);
  await click('[data-sidebar-tab="workflows"]');
  await wait("document.querySelectorAll('.workflow-row').length === 2");
  assert.deepEqual(await evaluate("Array.from(document.querySelectorAll('.workflow-row')).map(row => row.querySelector('strong').textContent + ':' + row.querySelectorAll('.workflow-avatar:not(.workflow-avatar-more)').length)"),
    ["Workflow do Orb 1:3", "Workflow 2:2"], "each workflow row is named and stacks one avatar per chat");
  const nestedNames = (id) => evaluate("Array.from(document.querySelectorAll(" + JSON.stringify(membersOf(id) + " .session-row") + ")).map(row => row.getAttribute('aria-label'))");
  assert.deepEqual(await nestedNames("orb-fixture"), ["Pesquisa", "Implementação", "Revisão"], "the chats hang from their workflow in chain order");
  assert.deepEqual(await nestedNames(created), ["Monitoramento", "Pesquisa"]);
  assert.equal(await plainRows(), "", "Workflows shows chats only under their workflow");
  // Dragging still starts from a nested chat.
  await evaluate(found(membersOf(created) + ' .session-row[aria-label="Monitoramento"]') + ".dispatchEvent(new DragEvent('dragstart', { bubbles: true, cancelable: true, dataTransfer: new DataTransfer() }))");
  await wait(found('.session-row.dragging[aria-label="Monitoramento"]'));
  await evaluate(found(".session-row.dragging") + ".dispatchEvent(new DragEvent('dragend', { bubbles: true }))");
  await wait("!" + found(".session-row.dragging"));
  await screenshot("sidebar-workflows-dark");
  // Clicking the row opens its chats side by side, in chain order.
  await click(rowOf("orb-fixture") + " .workflow-row-select");
  await wait("Array.from(document.querySelectorAll('[data-workspace-pane]')).map(pane => pane.dataset.workspacePane).join() === 'session-0,session-1,session-2'");
  assert.equal(await evaluate(found(rowOf("orb-fixture")) + ".classList.contains('opened')"), true, "the row shows its chats are open");
  // Folding the row hides its chats.
  await click(rowOf("orb-fixture") + " .workflow-row-toggle");
  await wait("!" + found(membersOf("orb-fixture")));
  // The row's menu moves the workflow into a new chat group, where the Groups tab shows it with its chats.
  await click(rowOf("orb-fixture") + " .workflow-row-more");
  await wait(found(".workflow-row-menu"));
  await screenshot("sidebar-workflow-menu-dark");
  await click('.workflow-row-menu [data-workflow-group="new"]');
  await wait("!" + found(".workflow-row-menu"));
  await click('[data-sidebar-tab="groups"]');
  await wait(found(".group-heading .group-rename input"));
  await evaluate(found(".group-heading .group-rename input") + ".blur()");
  await wait("Array.from(document.querySelectorAll('.group-heading, .workflow-row')).map(row => row.getAttribute('aria-label')).join('|') === 'Sem grupo|Workflow 2|Grupo 1|Workflow do Orb 1'");
  assert.equal(await plainRows(), "", "Groups does not repeat a workflow's chats outside it");
  await click(rowOf("orb-fixture") + " .workflow-row-toggle");
  await wait(found(membersOf("orb-fixture")));
  await evaluate("(async () => { const p = window.__fixture.preferences; p.darkMode = false; await window.__TAURI_INTERNALS__.invoke('set_preferences', { preferences: p }); window.__fixture.emit('lume://preferences-changed', p); })()");
  await delay(240);
  await screenshot("sidebar-groups-light");
  await click(rowOf("orb-fixture") + " .workflow-row-toggle");
  await wait("!" + found(membersOf("orb-fixture")));
  // The tab, the folded row and the group survive reopening; a search still reaches the folded chats.
  await call("Page.reload");
  await wait("document.querySelectorAll('.workflow-row').length === 2");
  assert.equal(await evaluate(found('[data-sidebar-tab="groups"]') + ".getAttribute('aria-selected')"), "true", "the tab is remembered");
  assert.equal(await evaluate(found(rowOf("orb-fixture")) + ".classList.contains('expanded') || Boolean(" + found(membersOf("orb-fixture")) + ")"), false, "the folded row stays folded");
  await click(".search-toggle");
  await wait(found(".search-inline input"));
  const search = (text) => evaluate("(() => { const field = document.querySelector('.search-inline input'); field.value = " + JSON.stringify(text) + "; field.dispatchEvent(new Event('input', { bubbles: true })); })()");
  await search("Revis");
  await wait(found(membersOf("orb-fixture") + ' .session-row[aria-label="Revisão"]'));
  assert.equal(await evaluate("document.querySelectorAll('.workflow-row').length"), 1, "only the workflow with a matching chat stays");
  await click('[data-sidebar-tab="all"]');
  await wait("document.querySelectorAll('.session-row').length === 1 && " + found('.session-row[aria-label="Revisão"]'));
  await click('[data-sidebar-tab="workflows"]');
  await wait(found(membersOf("orb-fixture") + ' .session-row[aria-label="Revisão"]'));
  await search("");
  await click('[aria-label="Fechar busca de agentes"]');
  await wait("!" + found(membersOf("orb-fixture")));
  await click(".sidebar-toggle");
  await wait(found(".workspace.sidebar-collapsed"));
  await delay(600);
  await screenshot("sidebar-workflows-collapsed");
  await click(".sidebar-toggle");
  await wait("!" + found(".workspace.sidebar-collapsed"));
  // The menu also opens the same workflow on the board.
  await click('[aria-label="Board de workflow"]');
  await wait("document.querySelector('.workflow-board').hidden");
  await click(rowOf("orb-fixture") + " .workflow-row-more");
  await click('.workflow-row-menu [data-workflow-menu="board"]');
  await wait("!document.querySelector('.workflow-board').hidden && document.querySelector('.workflow-name')?.value === 'Workflow do Orb 1'");
  // The basic board: a workflow whose roles do not fit the slots stays on the canvas; a new one opens in three slots.
  assert.equal(await evaluate(found('[data-board-layout="basic"]') + ".getAttribute('aria-disabled')"), "true", "the Orb workflow's roles do not fit the slots");
  await click('[data-board-layout="basic"]');
  assert.equal(await evaluate(found(".board-basic")), null, "a workflow that does not fit cannot switch");
  await click('[aria-label="Novo workflow"]');
  await wait(found(".board-basic"));
  await click('[aria-label="Fechar painel"]');
  await wait("window.__fixture.preferences.workflowGroups.length === 3");
  const basicId = await evaluate("window.__fixture.preferences.workflowGroups[2].id");
  assert.deepEqual(await evaluate("Array.from(document.querySelectorAll('[data-slot]')).map(slot => slot.querySelector('.slot-placeholder strong').textContent + '|' + (slot.querySelector('.slot-optional')?.textContent ?? ''))"),
    ["Orquestrador|", "Implementador|", "Revisor|Opcional"], "three labelled slots, the third optional");
  assert.ok(await evaluate(found('[data-slot="0"] .workflow-role-icon.orchestrator')), "the orchestrator is drawn as a brain");
  await screenshot("basic-empty");
  const dropOnSlot = (sessionId, index) => evaluate("(() => { const slot = document.querySelector('[data-slot=\"" + index + "\"]'); const r = slot.getBoundingClientRect(); for (const type of ['dragover', 'drop']) { const dataTransfer = new DataTransfer(); dataTransfer.setData('text/x-lume-session', '" + sessionId + "'); slot.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer, clientX: r.left + 20, clientY: r.top + 20 })); } })()");
  const savedBasic = () => evaluate("(() => { const g = window.__fixture.preferences.workflowGroups.find(item => item.id === " + JSON.stringify(basicId) + "); return { steps: g.steps.map(s => s.sessionNativeId + ':' + s.role), arrows: g.connections.map(c => c.fromStepId + '>' + c.toStepId) }; })()");
  const waitSteps = (count) => wait("window.__fixture.preferences.workflowGroups.find(item => item.id === " + JSON.stringify(basicId) + ").steps.length === " + count);
  await dropOnSlot("session-3", 0);
  await waitSteps(1);
  await dropOnSlot("session-1", 1);
  await waitSteps(2);
  assert.deepEqual(await savedBasic(), { steps: ["native-3:planner", "native-1:implementer"], arrows: ["step-native-3>step-native-1"] }, "slots 1 and 2 make an orchestrator → implementer chain");
  // A chat dragged from the sidebar lights the slot under it, then fills the optional third slot as a reviewer.
  await click('[data-sidebar-tab="all"]');
  await evaluate(found('.session-row[aria-label="Revisão"]') + ".dispatchEvent(new DragEvent('dragstart', { bubbles: true, cancelable: true, dataTransfer: new DataTransfer() }))");
  await evaluate("(() => { const slot = document.querySelector('[data-slot=\"2\"]'); const dataTransfer = new DataTransfer(); dataTransfer.setData('text/x-lume-session', 'session-2'); slot.dispatchEvent(new DragEvent('dragover', { bubbles: true, cancelable: true, dataTransfer })); })()");
  await wait(found('[data-slot="2"].drop-over'));
  await screenshot("basic-drop");
  await dropOnSlot("session-2", 2);
  await waitSteps(3);
  assert.deepEqual(await savedBasic(), { steps: ["native-3:planner", "native-1:implementer", "native-2:reviewer"], arrows: ["step-native-3>step-native-1", "step-native-1>step-native-2"] });
  await wait("!" + found(".board-slot.drop-over"));
  // Dragging a card onto another slot swaps the two and reorders the chain.
  await pointerDrag('[data-slot="0"] .card-body', '[data-slot="1"] .slot-head');
  await wait("window.__fixture.preferences.workflowGroups.find(item => item.id === " + JSON.stringify(basicId) + ").steps[0].sessionNativeId === 'native-1'");
  assert.deepEqual(await savedBasic(), { steps: ["native-1:planner", "native-3:implementer", "native-2:reviewer"], arrows: ["step-native-1>step-native-3", "step-native-3>step-native-2"] }, "the swap keeps a valid chain");
  await screenshot("basic-filled");
  // The third slot switches to tester; Delete on a focused slot empties it.
  await click('[data-slot="2"] .slot-third [role="radio"]:nth-child(2)');
  await wait("window.__fixture.preferences.workflowGroups.find(item => item.id === " + JSON.stringify(basicId) + ").steps[2]?.role === 'tester'");
  await evaluate(found('[data-slot="2"]') + ".focus()");
  await keypress("Delete", "Delete", 46);
  await waitSteps(2);
  // Without an orchestrator the run is blocked with the reason.
  await click('[data-slot="0"] .slot-remove');
  await waitSteps(1);
  await wait(found(".board-run .chain-problem") + "?.textContent.includes('orquestrador')");
  await evaluate("(() => { const field = document.querySelector('.board-run textarea'); field.value = 'Objetivo'; field.dispatchEvent(new Event('input', { bubbles: true })); })()");
  assert.equal(await evaluate(found(".board-run .primary") + ".disabled"), true, "an empty required slot blocks the run");
  await dropOnSlot("session-1", 0);
  await waitSteps(2);
  await dropOnSlot("session-2", 2);
  await waitSteps(3);
  assert.deepEqual(await savedBasic(), { steps: ["native-1:planner", "native-3:implementer", "native-2:tester"], arrows: ["step-native-1>step-native-3", "step-native-3>step-native-2"] });
  // Selecting a slot's card opens the step panel, which only offers that slot's roles.
  await click('[data-slot="1"] .card-body');
  await wait(found(".board-panel .role-picker"));
  assert.deepEqual(await evaluate("Array.from(document.querySelectorAll('.role-picker button')).map(button => button.textContent.trim())"), ["Implementador"]);
  await evaluate("(async () => { const p = window.__fixture.preferences; p.darkMode = false; await window.__TAURI_INTERNALS__.invoke('set_preferences', { preferences: p }); window.__fixture.emit('lume://preferences-changed', p); })()");
  await delay(240);
  await screenshot("basic-panel-light");
  await click('[aria-label="Fechar painel"]');
  await screenshot("basic-light");
  await call("Emulation.setDeviceMetricsOverride", { width: 1024, height: 720, deviceScaleFactor: 1, mobile: false });
  await delay(240);
  await screenshot("basic-compact-light");
  await evaluate("(async () => { const p = window.__fixture.preferences; p.darkMode = true; await window.__TAURI_INTERNALS__.invoke('set_preferences', { preferences: p }); window.__fixture.emit('lume://preferences-changed', p); })()");
  await delay(240);
  await screenshot("basic-compact-dark");
  await click('[data-slot="1"] .card-body');
  await wait(found(".board-panel .role-picker"));
  await screenshot("basic-compact-panel-dark");
  await click('[aria-label="Fechar painel"]');
  assert.equal(await evaluate("document.documentElement.scrollWidth <= innerWidth"), true, "the slots do not overflow the window");
  await call("Emulation.setDeviceMetricsOverride", { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
  // Canvas shows the same cards and arrows; a fourth agent there makes the slots unavailable.
  await click('[data-board-layout="canvas"]');
  await wait(found(".board-viewport"));
  assert.deepEqual(await evaluate("Array.from(document.querySelectorAll('.board-viewport .board-card:not(.ghost)')).map(card => card.dataset.boardCard).sort()"), ["step-native-1", "step-native-2", "step-native-3"]);
  assert.equal(await evaluate("document.querySelectorAll('.board-pipe').length"), 2, "the same arrows");
  await click(".add-agent");
  await wait("Array.from(document.querySelectorAll('.agent-options button')).some(button => button.textContent.includes('Pesquisa') && !button.disabled)");
  await evaluate("Array.from(document.querySelectorAll('.agent-options button')).find(button => button.textContent.includes('Pesquisa')).click()");
  await waitSteps(4);
  await wait(found('[data-board-layout="basic"][aria-disabled="true"]'));
  assert.match(await evaluate(found('[data-board-layout="basic"]') + ".title"), /3/, "the reason names the slot limit");
  await click('[data-board-layout="basic"]');
  assert.equal(await evaluate(found(".board-basic")), null, "a 4-step workflow cannot switch to Basic");
  await call("Page.navigate", { url: "http://127.0.0.1:" + server.address().port + "/?restore-layout" });
  await wait("document.querySelectorAll('[data-workspace-pane]').length === 3");
  assert.deepEqual(await evaluate("Array.from(document.querySelectorAll('[data-workspace-pane]')).map(pane => pane.dataset.workspacePane)"), ["session-2", "session-0", "session-1"], "the three panes restore in their original positions by thread identity");
  await wait("document.querySelector('.session-row[aria-label=\"Pesquisa\"] .session-select[aria-current=\"page\"]')");
  await evaluate("window.__fixture.sessions[0].nativeSessionId = 'native-0-final'; window.__fixture.emit('lume://sessions-changed', {})");
  await wait("JSON.parse(localStorage.getItem('lume:workspace-layout:v1')).references?.['session-0']?.nativeSessionId === 'native-0-final'");
  assert.deepEqual(await evaluate("Array.from(document.querySelectorAll('[data-workspace-pane]')).map(pane => pane.dataset.workspacePane)"), ["session-2", "session-0", "session-1"], "thread promotion keeps the existing pane order");
  const snapshotCalls = () => evaluate("window.__fixture.calls.filter(command => command === 'get_hub_snapshot').length");
  // A full reload first, so the per-session update below falls inside its few-second window.
  const snapshotsEarlier = await snapshotCalls();
  await evaluate("window.__fixture.emit('lume://sessions-changed', {})");
  await wait(`window.__fixture.calls.filter(command => command === 'get_hub_snapshot').length > ${snapshotsEarlier}`);
  const snapshotsBefore = await snapshotCalls();
  await evaluate("window.__fixture.sessions[1].sessionName = 'Implementação ao vivo'; window.__fixture.emit('lume://sessions-changed', { sessionId: 'session-1' })");
  await wait("document.querySelector('.session-row[aria-label=\"Implementação ao vivo\"]')");
  assert.equal(await snapshotCalls(), snapshotsBefore, "a change to one chat refetches only that session");
  await evaluate("window.__fixture.emit('lume://sessions-changed', { sessionId: 'session-gone' })");
  await wait(`window.__fixture.calls.filter(command => command === 'get_hub_snapshot').length > ${snapshotsBefore}`);
  assert.deepEqual(failures, [], "no browser exceptions");
  console.log("Workflow board UI passed: Orb import, sidebar drop, arrows, cycle refusal, free drag, preview, zoom, all run controls, recovery, event order, draft/layout persistence, removal, insertion, overlay keyboard ownership, fit, light/dark contrast, sidebar workflow rows, chat strip approval, sidebar menu workflows, basic board slots.");
  console.log("Screenshots: " + output);
} finally {
  socket?.close();
  browser.kill("SIGTERM");
  server.close();
}
