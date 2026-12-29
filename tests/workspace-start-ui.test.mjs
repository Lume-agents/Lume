// Browser test of the Workspace without chats, in the real window: the start page offers the agents of this computer and
// opens the chat they start; and of a message from another session, which is not shown as the user's.
import assert from "node:assert/strict";
import { onPage } from "./support/page.mjs";

function fixture() {
  for (const tour of ["workspace", "board", "orb"]) localStorage.setItem(`lume:tour:${tour}:v1`, "seen");
  localStorage.setItem("lume:workflow-board:open", "false");
  const callbacks = new Map(), listeners = new Map(), now = Date.now();
  let nextId = 1;
  const fake = window.__fixture = { sessions: [], asked: [], picked: "/fixture/loja", dark: true };
  const say = (id, kind, offset, detail, title = kind) => ({ id, kind, title, detail, status: "completed", createdAt: now - offset, files: [], attachments: [] });
  fake.open = () => fake.sessions.push({
    id: "one", nativeSessionId: "native-one", sessionName: "Loja", agent: "claude_code", agentLabel: "Claude Code", project: "loja", workingDirectory: "/fixture/loja",
    source: "desktop", controlOrigin: "lume", status: "waiting_for_input", statusLabel: "Esperando", startedAt: new Date(now).toISOString(), updatedAt: now,
    results: [], rateLimits: [], promptTokenUsage: [], activityTotal: 3, workSummary: {},
    activities: [say("a1", "prompt", 9e4, "Arrume o frete"), say("a2", "peer_message", 6e4, "Posso mexer no carrinho?\n\nEu mudaria **só o total**.", "src-25"), say("a3", "message", 3e4, "Pode, eu fico no frete.")],
    permissionProfile: { canRespondFromLume: true, mode: "full_access", label: "Acesso total", approvalPolicy: "never", availableActions: [] },
    capabilities: { canPrompt: true, canReadResults: true, canTakeControl: false, promptDeliveries: ["new_turn"] },
  });
  fake.emit = (event, payload) => { for (const [id, listener] of listeners) if (listener.event === event) callbacks.get(listener.handler)?.({ event, id, payload: structuredClone(payload) }); };
  const agent = (kind, label, installed = true) => ({ kind, label, installed, configured: installed, canConfigure: true, canLaunch: true, directPermissions: true, detail: "" });
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_, id) => listeners.delete(id) };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "workspace" }, currentWebview: { label: "workspace" } },
    transformCallback(callback) { const id = nextId++; callbacks.set(id, callback); return id; },
    unregisterCallback(id) { callbacks.delete(id); },
    async invoke(command, args = {}) {
      if (command === "plugin:event|listen") { const id = nextId++; listeners.set(id, args); return id; }
      if (command === "plugin:event|unlisten") { listeners.delete(args.eventId); return; }
      if (command === "plugin:event|emit") return fake.emit(args.event, args.payload);
      if (command === "integration_statuses" || command === "launch_session" || command === "list_resumable_sessions") fake.asked.push([command, structuredClone(args)]);
      if (command === "integration_statuses") return [agent("codex", "Codex"), agent("claude", "Claude Code"), agent("grok", "Grok", false)];
      if (command === "plugin:dialog|open") return fake.picked;
      if (command === "launch_session") { fake.open(); setTimeout(() => fake.emit("lume://sessions-changed", {}), 50); return; }
      if (command === "get_preferences") return { ...structuredClone(window.__defaults), language: "pt-BR", panelStyle: "floating", darkMode: fake.dark };
      if (command === "get_hub_snapshot") return { protocolVersion: 1, desktopVersion: "1.0.0", generatedAt: Date.now(), features: [], sessions: structuredClone(fake.sessions), internalServices: [], workflowGroups: [], workflowHistory: [] };
      if (command === "list_sessions") return structuredClone(fake.sessions);
      if (command === "get_hub_session") return structuredClone(fake.sessions[0] ?? null);
      if (command === "get_workspace_prompt_index_page") return { prompts: [], hasMore: false };
      if (command === "get_claude_session_model_settings") return { model: "opus", reasoningEffort: "medium", models: [] };
      if (command === "get_session_permission_mode") return { mode: "default", modes: ["default"] };
      if (command === "get_session_collaboration_mode") return "default";
      if (command.includes("version")) return "1.0.0";
      if (command.includes("scale_factor")) return 1;
      if (command.includes("position")) return { x: 0, y: 0 };
      if (command.includes("is_maximized") || command.includes("is_fullscreen")) return false;
      if (["get_shortcut_registration_error", "get_session_repository", "get_workflow_run"].includes(command)) return null;
      return [];
    },
  };
}

await onPage({
  name: "workspace-start", fixture, ready: "document.querySelector('.workspace-start .start-new')", viewport: { width: 1200, height: 760 },
  entry: 'import "./src/app.css"; import { mount } from "svelte"; import Workspace from "./src/lib/WorkspaceWindow.svelte"; import { defaultPreferences } from "./src/lib/lume"; window.__defaults = defaultPreferences; mount(Workspace, { target: document.getElementById("app") });',
  define: { "import.meta.env": '{"DEV":true}' },
}, async ({ call, evaluate, wait, screenshot }) => {
  const asked = (command) => evaluate(`window.__fixture.asked.filter(([name]) => name === ${JSON.stringify(command)}).map(([, args]) => args)`);
  const text = (selector) => evaluate(`document.querySelector(${JSON.stringify(selector)}).innerText.replace(/\\s+/g, " ").trim()`);

  // Only the agents that are installed, asked for once.
  assert.match(await text(".workspace-start h2"), /^(Bom dia|Boa tarde|Boa noite)\. No que vamos trabalhar\?$/);
  assert.deepEqual(await evaluate("[...document.querySelectorAll('.start-new')].map((button) => button.innerText.replace(/\\s+/g, ' ').trim())"), ["Codex Novo chat", "Claude Code Novo chat"]);
  assert.equal((await asked("integration_statuses")).length, 1);
  await screenshot("start");

  // An earlier chat is looked for in the launcher, only when asked.
  assert.deepEqual(await asked("list_resumable_sessions"), []);
  await evaluate("document.querySelectorAll('.start-resume')[1].click()");
  await wait("document.querySelector('#workspace-session-launcher')");
  assert.deepEqual(await asked("list_resumable_sessions"), [{ kind: "claude" }]);
  await evaluate("document.querySelector('[aria-controls=workspace-session-launcher]').click()");
  await wait("!document.querySelector('#workspace-session-launcher')");

  // Without a folder nothing starts, and the page is ready for another try.
  await evaluate("window.__fixture.picked = null; document.querySelectorAll('.start-new')[1].click()");
  await wait("!document.querySelector('.start-new:disabled')");
  assert.deepEqual(await asked("launch_session"), []);

  // With one, the chat opens in the place of the page.
  await evaluate("window.__fixture.picked = '/fixture/loja'; document.querySelectorAll('.start-new')[1].click()");
  await wait("document.querySelector('[data-workspace-pane] .conversation-content') && !document.querySelector('.workspace-start')");
  const [{ request }] = await asked("launch_session");
  assert.deepEqual([request.agent, request.workingDirectory, request.resume], ["claude", "/fixture/loja", false]);

  // The message of another session has its own card, apart from what the user wrote, and opens to all of it.
  await wait("document.querySelector('.peer-message')");
  assert.equal(await evaluate("document.querySelectorAll('.user-row').length"), 1);
  assert.equal(await evaluate("Boolean(document.querySelector('.user-row .peer-message'))"), false);
  assert.match(await text(".peer-message"), /^Mensagem de outra sessão\s?src-25 Posso mexer no carrinho\?$/);
  await evaluate("document.querySelector('.peer-message button').click()");
  await wait("document.querySelector('.peer-message .body strong')?.textContent === 'só o total'");
  await screenshot("peer-message");

  // What subagents say has their face and name, apart from the agent's; what they hand back is a closed card.
  await evaluate(`(() => {
    const { sessions, emit } = window.__fixture;
    const say = (id, kind, title, detail) => ({ id: "claude:n:subagent:" + id, kind, title, detail, status: "completed", createdAt: Date.now() + sessions[0].activities.length, files: [], attachments: [] });
    window.__before = sessions[0].activities;
    sessions[0].activities = [...sessions[0].activities];
    for (const item of [["a1:say:1", "subagent_message", "Revisar o login", "Vou abrir o formulário e ver o **cookie**."], ["a1:say:2", "subagent_message", "Revisar o login", "O cookie vence cedo demais. ".repeat(40)], ["b2:say:1", "subagent_message", "Procurar testes do carrinho", "Não há testes do carrinho."], ["a1:report:3", "subagent_report", "Revisar o login", "**Resultado:** o cookie vence cedo.\\n\\n- Mudar para 30 dias"]]) sessions[0].activities.push(say(...item));
    sessions[0].updatedAt++;
    emit("lume://sessions-changed", {});
  })()`);
  await wait("document.querySelectorAll('.subagent-message').length === 4");
  assert.equal(await evaluate("document.querySelectorAll('.user-row').length"), 1);
  assert.equal(await evaluate("Boolean(document.querySelector('.subagent-message .response-footer, .user-row .subagent-message'))"), false);
  assert.deepEqual(await evaluate("[...document.querySelectorAll('.subagent-message')].map((card) => card.querySelector('.head')?.innerText.replace(/\\s+/g, ' ').trim() ?? null)"), [
    "Subagente Revisar o login", null, "Subagente Procurar testes do carrinho", "Relatório do subagente Revisar o login Resultado: o cookie vence cedo.",
  ]);
  await screenshot("subagents");
  await evaluate("document.querySelector('.subagent-message .more').click(); document.querySelector('.subagent-message.report button').click()");
  await wait("document.querySelector('.subagent-message.report li')?.textContent === 'Mudar para 30 dias' && !document.querySelector('.subagent-message .clamped')");
  await screenshot("subagents-open");
  await evaluate("window.__fixture.sessions[0].activities = window.__before; window.__fixture.sessions[0].updatedAt++; window.__fixture.emit('lume://sessions-changed', {})");
  await wait("!document.querySelector('.subagent-message')");

  // What the agent watches shows at the end of the chat, and its short answers go with what the monitor reported.
  await evaluate(`(() => {
    const { sessions, emit } = window.__fixture;
    window.__results = sessions[0].results;
    const add = (id, kind, title, detail, status, ago) => ({ id: "claude:n:" + id, kind, title, detail, status, createdAt: Date.now() - ago * 1000, files: [], attachments: [] });
    const name = "jobs da release v1.1.3 no GitHub";
    const watch = JSON.stringify({ expiresAt: Date.now() + 1500000, command: "while true; do gh run view 52580522471; sleep 45; done" });
    sessions[0].activities = [...sessions[0].activities.map((item) => ({ ...item, createdAt: item.createdAt - 400000 })),
      add("monitor:m1", "monitor", name, watch, "running", 310),
      add("monitor:m1:event:e1", "monitor_event", name, "Mobile PWA / Build mobile web app: success", "running", 250), add("t:1", "message", "Claude", "O app web do celular já **passou** no GitHub.", "completed", 249),
      add("monitor:m1:event:e2", "monitor_event", name, "Mobile PWA / Publish mobile web app: success\\nRUN Mobile PWA: completed success", "running", 200), add("t:2", "message", "Claude", "O app web do celular já está publicado. Faltam os instaladores e o CI.", "completed", 199)];
    sessions[0].results = sessions[0].activities.filter((item) => item.id.startsWith("claude:n:t:")).map((item) => ({ id: "r" + item.id, response: item.detail, files: [], createdAt: item.createdAt + 1, durationMs: 500 }));
    sessions[0].updatedAt++;
    emit("lume://sessions-changed", {});
  })()`);
  await wait("document.querySelectorAll('.monitor-event').length === 2 && document.querySelector('.monitor-status')");
  const line = (selector) => evaluate(`document.querySelector(${JSON.stringify(selector)}).innerText.replace(/\\s+/g, " ").trim()`);
  assert.match(await line(".monitor-status"), /^Monitorando ?jobs da release v1\.1\.3 no GitHub 5m( \d+s)? · 2 avisos$/);
  assert.deepEqual(await evaluate("[...document.querySelectorAll('.monitor-event')].map((event) => event.classList.contains('open'))"), [false, true], "only the latest is open");
  assert.equal(await evaluate("[...document.querySelectorAll('.monitor-event')].at(-1).querySelector('.replies .markdown-content').innerText.trim()"), "O app web do celular já está publicado. Faltam os instaladores e o CI.");
  assert.equal(await evaluate("[...document.querySelectorAll('.response-footer')].some((footer) => footer.innerText.includes('< 1s'))"), false, "they are not final answers of their own");
  await evaluate("new Promise((done) => setTimeout(done, 400))");
  await screenshot("monitor");
  await evaluate("document.querySelector('.monitor-event button').click(); document.querySelector('.monitor-status button').click()");
  await wait("document.querySelector('.monitor-event strong ~ .happened') && document.querySelectorAll('.monitor-event .replies').length === 2 && document.querySelector('.monitor-status code')");
  await evaluate("new Promise((done) => setTimeout(done, 400))");
  await screenshot("monitor-open");
  await evaluate("(() => { const { sessions, emit } = window.__fixture; sessions[0].activities = sessions[0].activities.map((item) => item.kind === 'monitor' ? { ...item, status: 'completed' } : item); sessions[0].updatedAt++; emit('lume://sessions-changed', {}); })()");
  await wait("!document.querySelector('.monitor-status')");
  assert.equal(await evaluate("document.querySelectorAll('.monitor-event').length"), 2, "what it reported stays in the chat");
  await evaluate("window.__fixture.sessions[0].activities = window.__before; window.__fixture.sessions[0].results = window.__results; window.__fixture.sessions[0].updatedAt++; window.__fixture.emit('lume://sessions-changed', {})");
  await wait("!document.querySelector('.monitor-event')");

  // Floating panels are loose cards: none touches the chat, and closed ones leave no empty strip beside it.
  const gap = (panel) => evaluate(`document.querySelector(".${panel}").getBoundingClientRect().left - document.querySelector(".workbench").getBoundingClientRect().right`);
  const stageLeft = () => evaluate("Math.round(document.querySelector('.workspace-stage').getBoundingClientRect().right - document.querySelector('.workbench').getBoundingClientRect().right)");
  const settle = () => evaluate("new Promise((done) => setTimeout(done, 600))");
  await settle();
  assert.equal(await gap("inspector-shell"), 10);
  await screenshot("floating");
  await evaluate("document.querySelector('.inspector-button').click()");
  await settle();
  assert.equal(await stageLeft(), 0);
  await call("Emulation.setDeviceMetricsOverride", { width: 1000, height: 760, deviceScaleFactor: 1, mobile: false });
  await evaluate("document.querySelector('.inspector-button').click()");
  await settle();
  assert.equal(await stageLeft(), 0, "in a narrow window the inspector opens over the chat");
  await screenshot("floating-narrow");
  await call("Emulation.setDeviceMetricsOverride", { width: 1400, height: 760, deviceScaleFactor: 1, mobile: false });
  await evaluate("window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', code: 'KeyK', ctrlKey: true, bubbles: true }))");
  const review = "[...document.querySelectorAll('.palette-row')].find((row) => row.innerText.includes('Abrir Central de Revisão'))";
  await wait(review);
  await settle();
  await screenshot("palette");
  await evaluate(`${review}.click()`);
  await wait("document.querySelector('.review-center')");
  await settle();
  assert.equal(await gap("review-shell"), 10);
  await screenshot("floating-review");

  // What opens over the chat has an edge that tells it from the chat, by night and by day.
  await evaluate(`(() => {
    const { sessions, emit } = window.__fixture;
    sessions[0].activities.push({ id: "s1", kind: "shell", title: "npm run dev", detail: "npm run dev", status: "running", createdAt: Date.now(), files: [], attachments: [] });
    sessions[0].updatedAt++;
    emit("lume://sessions-changed", {});
  })()`);
  await wait("document.querySelector('.session-pane .environment-trigger')");
  const edge = (menu) => evaluate(`(() => {
    const context = Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", { willReadFrequently: true });
    const style = getComputedStyle(document.querySelector("${menu}"));
    const page = getComputedStyle(document.querySelector(".workspace")).getPropertyValue("--workspace-raised");
    const light = (...colors) => {
      for (const color of colors) { context.fillStyle = color; context.fillRect(0, 0, 1, 1); }
      const [red, green, blue] = [...context.getImageData(0, 0, 1, 1).data].map((channel) => (channel / 255) ** 2.2);
      return .2126 * red + .7152 * green + .0722 * blue + .05;
    };
    const pair = [light(page, style.borderTopColor), light(page)];
    return style.borderTopStyle === "solid" ? Math.max(...pair) / Math.min(...pair) : 0;
  })()`);
  const menus = [[".session-pane .environment-trigger", ".environment-menu"], [".plus-button", ".plus-menu"], [".permission-trigger", ".permission-menu"], [".model-trigger:not(.permission-trigger)", ".agent-controls-popover"]];
  for (const dark of [true, false]) {
    await evaluate(`window.__fixture.dark = ${dark}; window.__fixture.emit("lume://preferences-changed", { ...structuredClone(window.__defaults), language: "pt-BR", panelStyle: "floating", darkMode: ${dark} })`);
    await wait(`document.querySelector(".workspace").classList.contains("dark") === ${dark}`);
    for (const [trigger, menu] of menus) {
      await evaluate(`document.querySelector(${JSON.stringify(trigger)}).click()`);
      await wait(`document.querySelector("${menu}")`);
      await settle();
      const contrast = await edge(menu);
      assert.ok(contrast >= 1.4, `${menu}, ${dark ? "dark" : "light"}: ${contrast.toFixed(2)}`);
      await screenshot(`menu${menu.replace(".", "-")}-${dark ? "dark" : "light"}`);
      await evaluate(`document.querySelector(${JSON.stringify(trigger)}).click()`);
      await wait(`!document.querySelector("${menu}")`);
    }
  }
});
console.log("Workspace start page and peer message browser checks passed.");
