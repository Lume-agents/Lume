// Browser test of the phone's list of agents: one row of filters over the list, whatever the connection is doing, and
// the computers behind the button of the header. Set LUME_TEST_BROWSER for Chromium.
import assert from "node:assert/strict";
import { onMobilePage } from "./support/mobile-page.mjs";

const harness = `<script>
  import { MobileClient } from "./client.svelte";
  import App from "./App.svelte";
  MobileClient.prototype.start = async function () { window.__client = this; this.language = "pt-BR"; window.__connect(this); };
  MobileClient.prototype.toggleMonitoredComputer = async (id) => { window.__toggled.push(id); };
</script>
<App />`;

function fixture() {
  const now = Date.now();
  window.__toggled = [];
  const session = (id, change) => ({
    id, agent: "claude_code", agentLabel: "Claude Code", project: id, title: id, sessionName: id, source: "desktop", controlOrigin: "lume", status: "completed", statusLabel: "Finalizado",
    startedAt: "", updatedAt: now, nativeSessionId: id, workingDirectory: `/home/ana/${id}`, permissionProfile: {}, results: [], activities: [], activityTotal: 0, workSummary: { tasks: [] },
    capabilities: { canPrompt: true, promptDeliveries: ["new_turn"] }, ...change,
  });
  const snapshot = (...sessions) => ({ protocolVersion: 1, desktopVersion: "", generatedAt: now, features: [], workflowGroups: [], workflowHistory: [], sessions });
  window.__connect = (client) => {
    client.savedComputers = [{ id: "casa", name: "pop-os" }, { id: "trabalho", name: "DESKTOP-2EUVG1N" }];
    client.activeComputerId = "casa";
    client.monitoredComputerIds = ["casa", "trabalho"];
    client.computerStatuses = { casa: { status: "online", transport: "relay", label: "Online" }, trabalho: { status: "connecting", transport: "relay", label: "Conectando…" } };
    client.computerDevices = { casa: { id: "1", scopes: ["monitor", "prompt"] }, trabalho: { id: "2", scopes: ["monitor", "prompt"] } };
    client.connection = { state: "online", label: "" };
    client.phase = "app";
    client.snapshot = snapshot(
      session("checkout", { lastResponse: "Consegue, sim: **tela apagada** não atrapalha o `npm test`." }),
      session("menu", { status: "running", statusLabel: "Trabalhando" }),
    );
    client.computerSnapshots = { trabalho: snapshot(session("jogos", { status: "permission_required", statusLabel: "Precisa de aprovação" })) };
  };
}

await onMobilePage({ name: "agents", harness, fixture }, async ({ evaluate, wait, delay, screenshot }) => {
  const text = (selector) => evaluate(`(document.querySelector(${JSON.stringify(selector)})?.innerText ?? "").replace(/\\s+/g, " ").trim()`);
  const rows = () => evaluate("document.querySelectorAll('[data-agent-row]').length");
  const top = () => evaluate("document.querySelector('.list').getBoundingClientRect().top");
  const press = (label) => evaluate(`[...document.querySelectorAll(".sheet-card button")].find((item) => item.textContent.includes(${JSON.stringify(label)})).click()`);
  const openComputers = async () => { await evaluate("document.querySelector('.connection').click()"); await wait("document.querySelector('.sheet-card')"); await delay(300); };

  await wait("document.querySelectorAll('[data-agent-row]').length === 3");
  await delay(400);
  assert.equal(await text(".brand small"), "1 agente ativo");
  assert.equal(await text(".filters"), "Todos Ativos 1 Atenção 1 Concluídos", "only what asks for something is counted");
  assert.equal(await evaluate("document.querySelector('.filters').scrollWidth <= document.querySelector('.filters').clientWidth"), true, "the filters fit without scrolling");
  assert.equal(await text(".reply"), "Consegue, sim: tela apagada não atrapalha o npm test.");
  assert.equal(await evaluate("document.querySelectorAll('.pc-chip').length"), 3);
  const settled = await top();
  await screenshot("all");

  // Connecting is said in the header; the list does not jump.
  await evaluate("window.__client.connection = { state: 'connecting', label: 'Conectando' }");
  await wait("/Conectando/.test(document.querySelector('.brand small').innerText)");
  await delay(300);
  assert.equal(await top(), settled, "connecting moved the list");
  await screenshot("connecting");
  await evaluate("window.__client.connection = { state: 'online', label: '' }");

  await openComputers();
  await screenshot("computers");
  await press("DESKTOP-2EUVG1N");
  await wait("!document.querySelector('.sheet-card')");
  assert.equal(await rows(), 1);
  assert.equal(await text(".connection"), "DESKTOP-2EUVG1N");
  assert.equal(await evaluate("document.querySelectorAll('.pc-chip').length"), 0, "every row is from the computer in the header");
  assert.deepEqual(await evaluate("window.__toggled"), [], "looking at a computer does not stop following it");
  assert.equal(await text(".brand small"), "0 ativos");
  assert.equal(await top(), settled, "a long computer name moved the list");
  await screenshot("one");

  await openComputers();
  await evaluate("document.querySelector('.sheet-card [role=switch]').click()");
  assert.deepEqual(await evaluate("window.__toggled"), ["casa"]);
  await press("Todos os computadores");
  await wait("document.querySelectorAll('[data-agent-row]').length === 3");
});
console.log("mobile agents: ok");
