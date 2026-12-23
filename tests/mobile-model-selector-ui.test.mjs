// Browser test of the phone's model and effort selector: it stays on screen while the agent writes, asks the computer
// only when something can have changed, and is locked while Claude works. Set LUME_TEST_BROWSER for Chromium.
import assert from "node:assert/strict";
import { onMobilePage } from "./support/mobile-page.mjs";

// The real client and composer; only the command that reaches the computer is replaced.
const harness = `<script>
  import { MobileClient } from "./client.svelte";
  import Composer from "./Composer.svelte";
  import { appearanceAttributes } from "$lib/appearance";
  const client = new MobileClient();
  client.language = "pt-BR";
  client.device = { id: "phone", scopes: ["monitor", "prompt"] };
  client.command = window.__command;
  window.__client = client;
  window.__banner = () => client.banner?.message ?? "";
  const session = $derived(client.sessions[0]);
  const look = $derived(appearanceAttributes(client.appearancePreferences));
</script>
<div class="mobile-app dark" data-appearance={look.theme} style={look.baseCss} style:--lume-accent={look.accentCss} style:--lume-accent-strong={look.accentCss}>
  {#if session}<Composer {client} {session} />{/if}
</div>`;

function fixture() {
  const efforts = (...values) => values.map((value) => ({ value, description: "" }));
  const settings = window.__settings = {
    model: "claude-opus", reasoningEffort: "high",
    models: [
      { model: "claude-opus", displayName: "Opus", description: "", isDefault: true, defaultReasoningEffort: "high", supportedReasoningEfforts: efforts("low", "medium", "high", "max") },
      { model: "claude-haiku", displayName: "Haiku", description: "", isDefault: false, defaultReasoningEffort: "", supportedReasoningEfforts: [] },
    ],
  };
  window.__reads = 0;
  window.__saved = [];
  window.__failures = 0;
  window.__command = async (command) => {
    await new Promise((resolve) => setTimeout(resolve, 80));
    if (command.type === "get_model_settings") {
      window.__reads += 1;
      if (window.__failures > 0) { window.__failures -= 1; throw new Error("busy"); }
      return { ok: true, data: structuredClone(settings) };
    }
    if (command.type === "set_model_settings") {
      window.__saved.push([command.model, command.effort]);
      Object.assign(settings, { model: command.model, reasoningEffort: command.effort || null });
      return { ok: true, data: structuredClone(settings) };
    }
    return { ok: true, data: [] };
  };
  // A new snapshot, as each update of the conversation brings.
  window.__push = (change = {}) => {
    const current = window.__client.snapshot?.sessions[0] ?? {
      id: "claude:1", agent: "claude_code", agentLabel: "Claude Code", project: "app", source: "desktop", controlOrigin: "lume",
      status: "completed", statusLabel: "", startedAt: "", updatedAt: 0, nativeSessionId: "1", workingDirectory: "/app",
      permissionProfile: {}, results: [], activities: [], activityTotal: 0,
      capabilities: { canPrompt: true, promptDeliveries: ["new_turn", "queue", "steer"] },
    };
    const next = { ...JSON.parse(JSON.stringify(current)), updatedAt: Date.now(), ...change };
    window.__client.snapshot = { protocolVersion: 1, desktopVersion: "", generatedAt: Date.now(), features: [], sessions: [next], workflowGroups: [], workflowHistory: [] };
  };
}

await onMobilePage({ name: "model", harness, fixture }, async ({ evaluate, wait, delay, screenshot }) => {
  const chip = "document.querySelector('.model-chip')?.textContent.replace(/\\s+/g, ' ').trim()";
  const button = (text) => `[...document.querySelectorAll('.sheet button')].find((item) => item.textContent.includes(${JSON.stringify(text)}))`;

  // The first answer can fail, as when Claude is slow to list its models: the phone asks again.
  await evaluate("window.__failures = 1; window.__push()");
  await wait(`${chip} === 'Opus Alto'`);

  // Updates while the agent writes neither hide the selector nor ask the computer again.
  await evaluate("window.__push({ status: 'running' })");
  await delay(250);
  const reads = await evaluate("window.__reads");
  const missing = await evaluate(`(async () => {
    let missing = 0;
    for (let index = 0; index < 20; index += 1) {
      window.__push({ statusLabel: String(index) });
      await new Promise((resolve) => setTimeout(resolve, 30));
      if (!document.querySelector('.model-chip')) missing += 1;
    }
    return missing;
  })()`);
  assert.equal(missing, 0, "the selector stays on screen while the agent writes");
  assert.equal(await evaluate("window.__reads"), reads, "updates of the conversation do not ask for the models again");

  // Claude does not change models in the middle of a task: the sheet says so instead of failing after the tap.
  await evaluate("document.querySelector('.model-chip').click()");
  await wait("/Espere o Claude terminar/.test(document.querySelector('.sheet')?.textContent) && [...document.querySelectorAll('.models button')].every((item) => item.disabled) && document.querySelector('.effort-stage input').disabled");
  await delay(400);
  await screenshot("locked");
  await evaluate("window.__push({ status: 'completed' })");
  await wait("!/Espere o Claude/.test(document.querySelector('.sheet').textContent) && !document.querySelector('.models button').disabled");

  // Nothing to apply until something changes; then the button says what will be used.
  const apply = "document.querySelector('.sheet .apply')";
  assert.equal(await evaluate(`${apply}.disabled && ${apply}.textContent.trim()`), "Já está em uso");
  const slide = (step) => evaluate(`(() => { const input = document.querySelector('.effort-stage input'); input.value = '${step}'; input.dispatchEvent(new Event('input', { bubbles: true })); })()`);
  await slide(3);
  await wait(`!${apply}.disabled && ${apply}.textContent.replace(/\\s+/g, ' ').trim() === 'Usar Opus · Máximo'`);
  await delay(450);
  await screenshot("sheet");
  // Everything a finger touches is large enough, and nothing leaves the screen.
  const small = await evaluate(`[...document.querySelectorAll('.sheet button')].filter((item) => { const box = item.getBoundingClientRect(); return box.height < 34 || box.width < 34 || box.left < 0 || box.right > innerWidth; }).map((item) => item.textContent.trim())`);
  assert.deepEqual(small, []);
  await evaluate(`${apply}.click()`);
  await wait(`!document.querySelector('.sheet') && ${chip} === 'Opus Máximo'`);

  // A model without effort levels.
  await evaluate("document.querySelector('.model-chip').click()");
  await wait(button("Haiku"));
  await evaluate(`${button("Haiku")}.click()`);
  await wait(`!document.querySelector('.effort-stage') && ${apply}.textContent.replace(/\\s+/g, ' ').trim() === 'Usar Haiku'`);
  await evaluate(`${apply}.click()`);
  await wait(`!document.querySelector('.sheet') && ${chip} === 'Haiku'`);
  assert.deepEqual(await evaluate("window.__saved"), [["claude-opus", "max"], ["claude-haiku", ""]]);

  // A change made on the computer shows when the selector is opened.
  await evaluate("Object.assign(window.__settings, { model: 'claude-opus', reasoningEffort: 'low' }); document.querySelector('.model-chip').click()");
  await wait(`${chip} === 'Opus Baixo' && document.querySelector('.models .on')?.textContent.includes('Opus') && document.querySelector('.effort-steps .active')?.textContent === 'Baixo'`);

  // Dragging the sheet down closes it.
  await delay(350);
  await evaluate(`(() => {
    const handle = document.querySelector('.sheet .handle');
    handle.setPointerCapture = () => {};
    const box = handle.getBoundingClientRect();
    for (const [type, y] of [["pointerdown", 0], ["pointermove", 80], ["pointermove", 160], ["pointerup", 160]]) handle.dispatchEvent(new PointerEvent(type, { bubbles: true, pointerId: 7, clientX: 100, clientY: box.top + 5 + y }));
  })()`);
  await wait("!document.querySelector('.sheet')");

  // An agent with dozens of models gets a search.
  await evaluate(`(() => {
    const many = Array.from({ length: 30 }, (_, index) => ({ model: 'm' + index, displayName: 'Modelo ' + index, description: '', isDefault: false, defaultReasoningEffort: '', supportedReasoningEfforts: [] }));
    window.__settings.models = [...window.__settings.models, ...many];
    document.querySelector('.model-chip').click();
  })()`);
  await wait("document.querySelector('.search input')");
  await evaluate("(() => { const input = document.querySelector('.search input'); input.value = 'modelo 27'; input.dispatchEvent(new Event('input', { bubbles: true })); })()");
  await wait("document.querySelectorAll('.models button').length === 1");
  await screenshot("search");
});
console.log("Mobile model selector: ok");
