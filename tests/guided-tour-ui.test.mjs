// Browser test of the guides in the real Workspace: every step points at something that is there, the composer's symbols
// are the ones in use, and each gesture is drawn. Set LUME_TEST_BROWSER for Chromium; LUME_KEEP_SCREENSHOTS=1 keeps the pictures.
import assert from "node:assert/strict";
import { onPage } from "./support/page.mjs";

function fixture() {
  localStorage.setItem("lume:workflow-board:open", "false");
  const callbacks = new Map();
  let nextId = 1;
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label: "workspace" }, currentWebview: { label: "workspace" } },
    transformCallback(callback) { const id = nextId++; callbacks.set(id, callback); return id; },
    unregisterCallback(id) { callbacks.delete(id); },
    async invoke(command) {
      if (command === "plugin:event|listen") return nextId++;
      if (command === "get_preferences") return { ...structuredClone(window.__defaults), language: "pt-BR", darkMode: true, composerTriggers: { chats: "@", files: "!", commands: "/" } };
      if (command === "get_hub_snapshot") return { protocolVersion: 1, desktopVersion: "1.0.0", generatedAt: Date.now(), features: [], sessions: [], internalServices: [], workflowGroups: [], workflowHistory: [] };
      if (command === "get_workspace_prompt_index_page") return { prompts: [], hasMore: false };
      if (command === "get_claude_session_model_settings") return { model: "opus", reasoningEffort: "medium", models: [] };
      if (command === "get_session_permission_mode") return { mode: "default", modes: ["default"] };
      if (command === "get_session_collaboration_mode") return "default";
      if (command.includes("version")) return "1.0.0";
      if (command.includes("scale_factor")) return 1;
      if (command.includes("position")) return { x: 0, y: 0 };
      if (command.includes("is_maximized") || command.includes("is_fullscreen")) return false;
      if (["get_shortcut_registration_error", "get_session_repository", "get_workflow_run", "get_hub_session"].includes(command)) return null;
      return [];
    },
  };
}

await onPage({
  name: "guided-tour", fixture, ready: "document.querySelector('.tour-card')", viewport: { width: 1280, height: 800 },
  entry: 'import "./src/app.css"; import { mount } from "svelte"; import Workspace from "./src/lib/WorkspaceWindow.svelte"; import { defaultPreferences } from "./src/lib/lume"; import * as tours from "./src/lib/tours"; window.__defaults = defaultPreferences; window.__tours = tours; mount(Workspace, { target: document.getElementById("app") });',
  define: { "import.meta.env": '{"DEV":true}' },
}, async ({ evaluate, wait, screenshot }) => {
  const pictures = Boolean(process.env.LUME_KEEP_SCREENSHOTS);
  async function walk(steps, name) {
    for (const [index, step] of steps.entries()) {
      await wait(`document.querySelector(".tour-count")?.textContent === "${index + 1} / ${steps.length}" && document.querySelector("#tour-title").textContent === ${JSON.stringify(step.title[1])}`);
      // An empty board has no run bar yet; there the card stands alone.
      if (step.targets.length && step.id !== "board-run") await wait("document.querySelector('.spotlight')");
      else assert.equal(await evaluate("Boolean(document.querySelector('.spotlight'))"), false);
      // The card slides to its place; it has to end up whole on the screen.
      await wait("(() => { const box = document.querySelector('.tour-card').getBoundingClientRect(); return box.left >= 0 && box.top >= 0 && box.right <= innerWidth && box.bottom <= innerHeight; })()");
      if (step.demo) {
        assert.equal(await evaluate(`Boolean(document.querySelector(".demo-${step.demo}"))`), true);
        // Halfway through, when the gesture shows.
        if (pictures) await evaluate("document.querySelector('.demo').getAnimations({ subtree: true }).forEach((animation) => { animation.pause(); animation.currentTime = animation.effect.getTiming().duration * .6; })");
      }
      if (pictures && (step.demo || step.id === "composer")) await screenshot(`${name}-${step.id}`);
      if (step.id === "composer") assert.match(await evaluate("document.querySelector('.tour-copy p').textContent"), /Digite ! para citar arquivos e pastas, @ para chamar outro chat e \//);
      await evaluate("document.querySelector('.tour-card .primary').click()");
    }
    await wait("!document.querySelector('.tour-card')");
  }

  // Drawing the example chat over and over is most of the time this takes; only the pictures need it.
  if (!pictures) await evaluate("document.head.append(Object.assign(document.createElement('style'), { textContent: '.demo, .demo *, .workspace-window *::before { animation: none !important; } .spotlight { box-shadow: none !important; }' }))");
  await walk(await evaluate("window.__tours.workspaceTour()"), "workspace");
  // The board's own tour comes the first time the board opens.
  await evaluate("document.querySelector('[data-tour=board]').click()");
  await wait("document.querySelector('.tour-card')");
  await walk(await evaluate("window.__tours.boardTour"), "board");
});
