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
  await wait(`${button("Aplicar")}?.disabled && /Espere o Claude terminar/.test(document.querySelector('.sheet').textContent)`);
  await screenshot("locked");
  await evaluate("window.__push({ status: 'completed' })");
  await wait(`${button("Aplicar")} && !${button("Aplicar")}.disabled && !/Espere o Claude/.test(document.querySelector('.sheet').textContent)`);

  // Effort, then a model without effort levels.
  await evaluate("(() => { const input = document.querySelector('.effort-track input'); input.value = '3'; input.dispatchEvent(new Event('input', { bubbles: true })); })()");
  await screenshot("sheet");
  await evaluate(`${button("Aplicar")}.click()`);
  await wait(`!document.querySelector('.sheet') && ${chip} === 'Opus Máximo'`);
  await evaluate("document.querySelector('.model-chip').click()");
  await wait(button("Haiku"));
  await evaluate(`${button("Haiku")}.click()`);
  await wait("!document.querySelector('.effort-track')");
  await evaluate(`${button("Aplicar")}.click()`);
  await wait(`!document.querySelector('.sheet') && ${chip} === 'Haiku'`);
  assert.deepEqual(await evaluate("window.__saved"), [["claude-opus", "max"], ["claude-haiku", ""]]);

  // A change made on the computer shows when the selector is opened.
  await evaluate("Object.assign(window.__settings, { model: 'claude-opus', reasoningEffort: 'low' }); document.querySelector('.model-chip').click()");
  await wait(`${chip} === 'Opus Baixo' && document.querySelector('.model-list .on')?.textContent.includes('Opus') && document.querySelector('.effort-value')?.textContent === 'Baixo'`);
});
console.log("Mobile model selector: ok");
