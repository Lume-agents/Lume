// Browser test of the appearance in the real Workspace: finding it in the settings, the live wallpapers and their options, the
// background image they take the place of, when they stop, and the ready looks next to the user's own. Set LUME_TEST_BROWSER for Chromium; LUME_KEEP_SCREENSHOTS=1 keeps the pictures.
import assert from "node:assert/strict";
import { onPage } from "./support/page.mjs";

function fixture() {
  if (!localStorage.getItem("fixture:ready")) {
    for (const tour of ["workspace", "board", "orb"]) localStorage.setItem(`lume:tour:${tour}:v1`, "seen");
    localStorage.setItem("lume:workflow-board:open", "false");
    localStorage.setItem("lume:workspace-layout:v1", JSON.stringify({ primaryId: "one", secondaryId: null, focusedPaneId: "one", splitRatio: 0.5, inspectorOpen: false }));
    const image = document.createElement("canvas");
    image.width = image.height = 8;
    const paint = image.getContext("2d");
    paint.fillStyle = "#335577"; paint.fillRect(0, 0, 8, 8);
    localStorage.setItem("lume:workspace-background-image:v1", image.toDataURL("image/png"));
    localStorage.setItem("fixture:ready", "yes");
  }
  // Every picture that reaches the Workspace's canvas is counted; the small ones in the settings are not.
  window.__puts = 0;
  const put = CanvasRenderingContext2D.prototype.putImageData;
  CanvasRenderingContext2D.prototype.putImageData = function (...args) { if (this.canvas.closest?.(".workspace-wallpaper")) window.__puts += 1; return put.apply(this, args); };

  const callbacks = new Map(), listeners = new Map(), now = Date.now();
  let nextId = 1;
  const say = (id, kind, offset, detail) => ({ id, kind, title: kind, detail, status: "completed", createdAt: now - offset, files: [], attachments: [] });
  const session = {
    id: "one", nativeSessionId: "native-one", sessionName: "Paisagem", agent: "codex", agentLabel: "Codex", project: "Lume", workingDirectory: "/fixture/lume",
    source: "desktop", controlOrigin: "lume", status: "waiting_for_input", statusLabel: "Esperando", startedAt: new Date(now - 6e5).toISOString(), updatedAt: now,
    results: [], rateLimits: [], promptTokenUsage: [], activityTotal: 2, workSummary: {},
    activities: [say("a1", "prompt", 9e4, "Pinte uma paisagem"), say("a2", "message", 6e4, "Uma resposta com texto de sobra para ocupar a conversa.\n\n".repeat(5))],
    permissionProfile: { canRespondFromLume: true, mode: "full_access", label: "Acesso total", approvalPolicy: "never", availableActions: [] },
    capabilities: { canPrompt: true, canReadResults: true, canTakeControl: false, promptDeliveries: ["new_turn"] },
  };
  const fake = window.__fixture = { saved: [] };
  fake.emit = (event, payload) => { for (const [id, listener] of listeners) if (listener.event === event) callbacks.get(listener.handler)?.({ event, id, payload: structuredClone(payload) }); };
  fake.live = () => fake.saved.at(-1)?.backdrop.live;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_, id) => listeners.delete(id) };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "workspace" }, currentWebview: { label: "workspace" } },
    transformCallback(callback) { const id = nextId++; callbacks.set(id, callback); return id; },
    unregisterCallback(id) { callbacks.delete(id); },
    async invoke(command, args = {}) {
      args = JSON.parse(JSON.stringify(args));
      if (command === "plugin:event|listen") { const id = nextId++; listeners.set(id, args); return id; }
      if (command === "plugin:event|unlisten") { listeners.delete(args.eventId); return; }
      if (command === "plugin:event|emit") return fake.emit(args.event, args.payload);
      if (command === "get_preferences") return { ...structuredClone(window.__defaults), language: "pt-BR", darkMode: true, ...fake.saved.at(-1) };
      if (command === "set_preferences") { fake.saved.push(args.preferences); return; }
      if (command === "get_hub_snapshot") return { protocolVersion: 1, desktopVersion: "1.0.0", generatedAt: Date.now(), features: [], sessions: [session], internalServices: [], workflowGroups: [], workflowHistory: [] };
      if (command === "list_sessions") return [session];
      if (command === "get_hub_session") return session;
      if (command === "get_workspace_prompt_index_page") return { prompts: [], hasMore: false };
      if (command === "get_session_model_settings") return { model: "gpt", reasoningEffort: "medium", serviceTier: null, models: [] };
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
  name: "live-wallpaper", fixture, ready: "document.querySelector('[data-workspace-pane] .conversation-content')", viewport: { width: 1360, height: 820 },
  entry: 'import "./src/app.css"; import { mount } from "svelte"; import Workspace from "./src/lib/WorkspaceWindow.svelte"; import { defaultPreferences } from "./src/lib/lume"; window.__defaults = defaultPreferences; mount(Workspace, { target: document.getElementById("app") });',
  define: { "import.meta.env": '{"DEV":true}' },
}, async ({ call, evaluate, wait, delay, screenshot }) => {
  const canvas = "document.querySelector('.workspace-wallpaper canvas')", live = "window.__fixture.live()";
  // The colors on the canvas, as "red,green,blue" → how many pixels at least that opaque; how many are close to one of them; and the
  // strongest pixel in a part of the picture.
  const colors = (opaque = 120) => evaluate(`(() => { const c = ${canvas}, { data } = c.getContext('2d').getImageData(0, 0, c.width, c.height), found = {}; for (let i = 0; i < data.length; i += 4) if (data[i + 3] > ${opaque}) { const key = data[i] + ',' + data[i + 1] + ',' + data[i + 2]; found[key] = (found[key] ?? 0) + 1; } return found; })()`);
  const near = (found, color) => Object.entries(found).reduce((count, [key, pixels]) => count + (key.split(",").every((channel, index) => Math.abs(channel - color[index]) <= 4) ? pixels : 0), 0);
  const accent = () => evaluate(`(() => { const probe = document.createElement('canvas').getContext('2d'); probe.fillStyle = getComputedStyle(${canvas}).outlineColor; probe.fillRect(0, 0, 1, 1); return [...probe.getImageData(0, 0, 1, 1).data].slice(0, 3); })()`);
  const picture = () => evaluate(`(() => { const c = ${canvas}, { data } = c.getContext('2d').getImageData(0, 0, c.width, c.height); let sum = 0; for (let i = 0; i < data.length; i += 4) sum = (sum * 31 + data[i + 3]) | 0; return sum; })()`);
  const strongest = (selector) => evaluate(`(() => { const c = ${canvas}, box = c.getBoundingClientRect(), area = (${selector}).getBoundingClientRect(), left = Math.max(0, area.left - box.left), top = Math.max(0, area.top - box.top); const { data } = c.getContext('2d').getImageData(left, top, Math.min(area.width, c.width - left), Math.min(area.height, c.height - top)); let most = 0; for (let i = 3; i < data.length; i += 4) most = Math.max(most, data[i]); return most; })()`);
  const pick = (label) => evaluate(`[...document.querySelectorAll('.lw-scenes button')].find((button) => button.textContent.trim() === ${JSON.stringify(label)}).click()`);
  const toggle = (label) => evaluate(`[...document.querySelectorAll('.lw-row')].find((row) => row.textContent.includes(${JSON.stringify(label)})).querySelector('input').click()`);
  const saves = () => evaluate("window.__fixture.saved.length");
  const change = (values) => evaluate(`(async () => { const next = { ...window.__fixture.saved.at(-1), ...${JSON.stringify(values)} }; await window.__TAURI_INTERNALS__.invoke('set_preferences', { preferences: next }); window.__fixture.emit('lume://preferences-changed', next); })()`);
  const settled = async () => { await delay(1300); return picture(); };

  // Until one is chosen the Workspace shows the user's own image and nothing is drawn.
  assert.equal(await evaluate("getComputedStyle(document.querySelector('.workspace-wallpaper')).backgroundImage.startsWith('url(')"), true);
  assert.equal(await evaluate(canvas), null);

  // The settings open on a home with every page. The search knows a setting by other names too and opens the section it is in.
  await evaluate("document.querySelector('[data-tour=settings]').click()");
  await wait("document.querySelector('.settings-search input')");
  assert.deepEqual(await evaluate("[...document.querySelectorAll('.workspace-settings [data-settings-page]')].map((row) => row.dataset.settingsPage).sort()"),
    ["agents", "appearance", "companions", "externalDetectors", "mobileAccess", "preferences", "projectProfiles", "remoteComputers", "shortcuts"]);
  const search = (text) => evaluate(`(() => { const input = document.querySelector('.settings-search input'); input.focus(); input.value = ${JSON.stringify(text)}; input.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  const press = (key) => evaluate(`document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: ${JSON.stringify(key)}, bubbles: true, cancelable: true }))`);
  await search("zzz");
  await wait("document.querySelector('.settings-none')");
  await press("Escape");
  await wait("document.querySelector('.look-hero') && document.querySelector('.settings-search input').value === ''");
  await search("papel de parede");
  await wait("document.querySelector('.settings-row.first')");
  assert.match(await evaluate("document.querySelector('.settings-row.first').textContent"), /Cenário\s*Aparência/);
  await press("Enter");
  await wait("document.querySelectorAll('.lw-scenes canvas').length === 10");
  assert.equal(await evaluate("document.querySelector('.ap-tabs [aria-selected=true]').textContent.trim()"), "Cenário");
  assert.equal(await evaluate("document.activeElement.className.includes('settings-back')"), true, "the keyboard comes along");
  assert.deepEqual(await evaluate("[...document.querySelectorAll('.lw-scenes button')].map((button) => button.textContent.trim())"),
    ["Quarto", "Cidade", "Serra", "Farol", "Acampamento", "Órbita", "Lago das carpas", "Aurora", "Vale perdido", "Relevo", "Sua imagem", "Nenhum"]);
  assert.equal(await evaluate("document.querySelector('.lw-scenes [aria-checked=true]').textContent.trim()"), "Sua imagem");
  assert.equal(await evaluate("document.querySelector('.ap-host').textContent.includes('Transparência da imagem')"), true);
  assert.equal(await evaluate("document.querySelector('.lw-rows')"), null, "no options without a scene");

  // Choosing one saves it, draws it and hides the image, which stays stored.
  await pick("Acampamento");
  await wait(`${live}?.scene === 'camp' && ${canvas}`);
  await wait("window.__puts > 0");
  assert.equal(await evaluate("getComputedStyle(document.querySelector('.workspace-wallpaper')).backgroundImage"), "none");
  assert.equal(await evaluate("Boolean(localStorage.getItem('lume:workspace-background-image:v1'))"), true);
  assert.equal(await evaluate("document.querySelector('.ap-host')"), null, "its options are only there with it");
  await delay(1300);
  const night = await colors();
  assert.ok(near(night, await accent()) > 100, "lights in the accent color");
  assert.ok(near(night, [59, 128, 73]) > 100, "the mascot in its own green");
  const before = await picture();
  let moved = false;
  for (let tries = 0; tries < 20 && !moved; tries += 1) { await delay(200); moved = (await picture()) !== before; }
  assert.equal(moved, true, "it moves");
  await screenshot("camp-dark-settings");

  // The slider shows its value while dragged and saves when released.
  const count = await saves(), slider = "document.querySelector('.lw-row input[type=range]')";
  await evaluate(`(() => { const input = ${slider}; input.value = '35'; input.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await wait("document.querySelector('.lw-row').textContent.includes('35%')");
  assert.equal(await saves(), count);
  await evaluate(`${slider}.dispatchEvent(new Event('change', { bubbles: true }))`);
  await wait(`${live}.strength === 35`);
  await evaluate(`(() => { const input = ${slider}; input.value = '100'; input.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  await wait(`${live}.strength === 100`);

  // Without theme colors only ink and the mascot are left.
  await toggle("Cores do tema");
  await wait(`${live}.themed === false`);
  await delay(300);
  assert.equal(near(await colors(), await accent()), 0);
  await toggle("Cores do tema");
  await wait(`${live}.themed === true`);

  // A still picture stays still.
  await toggle("Movimento");
  await wait(`${live}.motion === false`);
  const still = await settled();
  await delay(1200);
  assert.equal(await picture(), still);
  await evaluate("[...document.querySelectorAll('.lw-segment button')].find((button) => button.textContent === 'Pixels').click()");
  await wait(`${live}.texture === 'pixels'`);
  assert.notEqual(await settled(), still, "square pixels");
  await toggle("Movimento");
  await wait(`${live}.motion === true`);

  // Where there is text the picture steps back.
  await evaluate("document.querySelector('[data-tour=settings]').click()");
  await wait("!document.querySelector('.workspace-settings')");
  await pickInPage("contours");
  await delay(2200);
  const under = await strongest("document.querySelector('.conversation-content > :last-child')"), around = await strongest("document.querySelector('.workspace-wallpaper')");
  assert.ok(under > 0 && under < around * 0.5, `${under} under the text, ${around} around it`);
  await screenshot("contours-dark-chat");

  // Glass panels show it behind the board as well. Behind solid ones nobody sees it there, so it stops; back in the chats it goes on.
  await evaluate("document.querySelector('[data-tour=board]').click()");
  await wait("document.querySelector('.board-chat-layer.covered')");
  await delay(400);
  await wait(`window.__puts > ${await evaluate("window.__puts")}`);
  await change({ panelStyle: "solid" });
  await wait("document.querySelector('.workspace').dataset.panels === 'solid'");
  await delay(400);
  const hidden = await evaluate("window.__puts");
  await delay(900);
  assert.equal(await evaluate("window.__puts"), hidden);
  await evaluate("document.querySelector('[data-tour=board]').click()");
  await wait("!document.querySelector('.board-chat-layer.covered')");
  await wait(`window.__puts > ${hidden}`);

  // A light theme sees the same place by day, in dark ink.
  await change({ darkMode: false });
  await wait("!document.querySelector('.workspace.dark')");
  await delay(1500);
  const inks = Object.entries(await colors(30)).filter(([color]) => Math.max(...color.split(",").map(Number)) < 90).reduce((count, [, pixels]) => count + pixels, 0);
  assert.ok(inks > 500, "drawn in dark ink");
  await screenshot("contours-light-chat");

  // With reduced motion in the system it is a still picture, whatever the switch says.
  await call("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await delay(400);
  const calm = await settled();
  await delay(1200);
  assert.equal(await picture(), calm);
  await call("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "no-preference" }] });

  // A new background image was just asked for, so the wallpaper makes room for it.
  await openTab("Cenário");
  await wait("document.querySelector('.wallpaper-input')");
  await evaluate("(async () => { const image = document.createElement('canvas'); image.width = image.height = 16; image.getContext('2d').fillRect(0, 0, 16, 16); const blob = await new Promise((resolve) => image.toBlob(resolve)); const files = new DataTransfer(); files.items.add(new File([blob], 'new.png', { type: 'image/png' })); const input = document.querySelector('.wallpaper-input'); input.files = files.files; input.dispatchEvent(new Event('change', { bubbles: true })); })()");
  await wait(`${live}.scene === 'none' && !${canvas}`);
  assert.equal(await evaluate("getComputedStyle(document.querySelector('.workspace-wallpaper')).backgroundImage.startsWith('url(')"), true);
  assert.equal(await evaluate(`${live}.texture`), "pixels", "the other choices are kept for the next scene");

  // A look brings its scene, colors and panels at once. What was there before stays next to the ready ones.
  const saved = (field) => evaluate(`window.__fixture.saved.at(-1).${field}`);
  const names = () => evaluate("[...document.querySelectorAll('.ap-look')].map((card) => (card.classList.contains('on') ? '*' : '') + card.textContent.trim())");
  const choose = (name) => evaluate(`[...document.querySelectorAll('.ap-look')].find((card) => card.textContent.trim() === ${JSON.stringify(name)}).click()`);
  await openTab("Visual");
  await wait("document.querySelectorAll('.ap-look').length === 11");
  assert.deepEqual((await names()).filter((name) => name.startsWith("*")), ["*Liso"], "nothing of their own yet");
  await change({ darkMode: true, accentColor: "#3366cc" });
  await wait("document.querySelectorAll('.ap-look').length === 12");
  assert.equal((await names())[0], "*Seu visual");
  await choose("Meia-noite");
  await wait(`${live}.scene === 'skyline' && document.querySelector('.workspace-scenery canvas')`);
  assert.deepEqual([await saved("panelStyle"), await saved("darkBase"), await saved("accentColor"), await saved("backdrop.style"), await saved("backdrop.live.texture")], ["floating", "backdrop", "#a79bff", "linear", "pixels"]);
  assert.equal(await evaluate("document.querySelector('.workspace').dataset.panels"), "floating");
  assert.deepEqual((await names()).filter((name) => name.startsWith("*") || name.startsWith("Seu")), ["Seu visual", "*Meia-noite"]);
  await choose("Seu visual");
  await wait(`${live}.scene === 'none'`);
  assert.deepEqual((await names()).filter((name) => name.startsWith("*")), ["*Seu visual"]);
  assert.deepEqual([await saved("panelStyle"), await saved("accentColor")], ["solid", "#3366cc"]);
  await choose("Farol");
  await wait(`${live}.scene === 'coast'`);
  await delay(400);
  await screenshot("beacon-looks");
  // Back on the home, the look in use has its name on it.
  await evaluate("document.querySelector('.settings-back').click()");
  await wait("document.querySelector('.look-hero strong')?.textContent === 'Farol'");

  // A look can be put on from the command palette too, by its name.
  await evaluate("document.querySelector('[data-tour=settings]').click()");
  await wait("!document.querySelector('.workspace-settings')");
  await evaluate("document.querySelector('.palette-trigger').click()");
  await wait("document.querySelector('.palette-search input')");
  await evaluate("(() => { const input = document.querySelector('.palette-search input'); input.value = 'aurora'; input.dispatchEvent(new Event('input', { bubbles: true })); })()");
  await wait("[...document.querySelectorAll('.palette-row')].some((item) => item.textContent.includes('Visual: Aurora'))");
  await evaluate("[...document.querySelectorAll('.palette-row')].find((item) => item.textContent.includes('Visual: Aurora')).click()");
  await wait(`${live}.scene === 'aurora' && !document.querySelector('.palette-search')`);

  async function openTab(name) {
    if (!(await evaluate("Boolean(document.querySelector('.workspace-settings'))"))) await evaluate("document.querySelector('[data-tour=settings]').click()");
    await wait("document.querySelector('.workspace-settings [data-settings-page=appearance], .ap-tabs')");
    if (!(await evaluate("Boolean(document.querySelector('.ap-tabs'))"))) await evaluate("document.querySelector('.workspace-settings [data-settings-page=appearance]').click()");
    await wait("document.querySelector('.ap-tabs')");
    await evaluate(`[...document.querySelectorAll('.ap-tabs button')].find((tab) => tab.textContent.trim() === ${JSON.stringify(name)}).click()`);
  }
  async function pickInPage(scene) {
    await evaluate(`(async () => { const last = window.__fixture.saved.at(-1), next = { ...last, backdrop: { ...last.backdrop, live: { ...last.backdrop.live, scene: ${JSON.stringify(scene)} } } }; await window.__TAURI_INTERNALS__.invoke('set_preferences', { preferences: next }); window.__fixture.emit('lume://preferences-changed', next); })()`);
    await wait(`document.querySelector('.workspace-wallpaper [data-scene=${scene}]')`);
  }
});
console.log("Appearance browser checks passed (settings, live wallpapers, image, text, board, light theme, reduced motion, looks).");
