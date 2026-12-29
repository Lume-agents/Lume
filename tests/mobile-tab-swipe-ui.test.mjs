// Browser test of the sideways swipe between the phone app's tabs, with real touches on the real app: only the
// connection to the computer is replaced. Set LUME_TEST_BROWSER for Chromium.
import assert from "node:assert/strict";
import { onMobilePage } from "./support/mobile-page.mjs";

const harness = `<script>
  import { MobileClient } from "./client.svelte";
  import App from "./App.svelte";
  MobileClient.prototype.start = async function () {
    window.__client = this;
    this.language = "pt-BR";
    window.__connect(this);
  };
  MobileClient.prototype.command = async (command) => window.__command(command);
</script>
<App />`;

function fixture() {
  const now = Date.now();
  const session = (number) => ({
    id: `claude:${number}`, agent: "claude_code", agentLabel: "Claude Code", project: "loja", title: `Conversa ${number}`, source: "desktop", controlOrigin: "lume", status: "completed", statusLabel: "",
    startedAt: "", updatedAt: now - number, nativeSessionId: String(number), workingDirectory: "/home/ana/loja", permissionProfile: {}, results: [], activities: [], activityTotal: 0, workSummary: { tasks: [] },
    capabilities: { canPrompt: true, promptDeliveries: ["new_turn"] },
  });
  const tags = ["pagamento", "ideia", "checkout", "lançamento", "revisão", "servidor", "cliente"];
  window.__command = async (command) => {
    const data = command.type === "browse_notes"
      ? { notes: [{ id: "a", title: "Ideias soltas", body: "Trocar a capa", kind: "note", pinned: false, createdAt: now, updatedAt: now, revision: "1", tags, project: "/home/ana/loja" }], total: 1, projects: ["/home/ana/loja"] }
      : command.type === "list_automations" ? { tasks: [], runs: [], agents: [], timezoneOffsetMinutes: 0 } : [];
    return { ok: true, data };
  };
  window.__connect = (client) => {
    client.savedComputers = [{ id: "casa", name: "Casa" }];
    client.activeComputerId = "casa";
    client.monitoredComputerIds = ["casa"];
    client.computerStatuses = { casa: { status: "online", transport: "lan", label: "" } };
    client.computerDevices = { casa: { id: "1", scopes: ["monitor", "prompt"] } };
    client.connection = { state: "online", label: "" };
    client.phase = "app";
    client.snapshot = { protocolVersion: 1, desktopVersion: "", generatedAt: now, features: ["automations", "notes"], workflowGroups: [], workflowHistory: [], sessions: Array.from({ length: 14 }, (_, index) => session(index + 1)) };
  };
}

await onMobilePage({ name: "tab-swipe", harness, fixture }, async ({ call, evaluate, wait, delay, screenshot }) => {
  await call("Emulation.setTouchEmulationEnabled", { enabled: true });
  const touch = (type, x, y) => call("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x, y }] });
  /** Drags a finger in small steps; `hold` leaves it on the screen. */
  const drag = async (from, to, { steps = 12, pause = 16, hold = false, rest = 0 } = {}) => {
    await touch("touchStart", ...from);
    for (let step = 1; step <= steps; step += 1) {
      await touch("touchMove", from[0] + ((to[0] - from[0]) * step) / steps, from[1] + ((to[1] - from[1]) * step) / steps);
      await delay(pause);
    }
    if (rest) await delay(rest);
    if (!hold) await touch("touchEnd");
  };
  const active = () => evaluate("document.querySelector('nav [aria-current=page] .label').textContent");
  const views = () => evaluate("[...document.querySelectorAll('.tab-view')].map((view) => ({ title: view.querySelector('h1, strong')?.textContent, left: Math.round(view.getBoundingClientRect().left) }))");
  const settled = async (label) => {
    await wait(`document.querySelectorAll('.tab-view').length === 1 && !document.querySelector('.tab-view').style.transform && document.querySelector('nav [aria-current=page] .label').textContent === ${JSON.stringify(label)}`);
    assert.deepEqual((await views()).map((view) => view.left), [0]);
  };
  await wait("document.querySelectorAll('.row').length === 14");

  // The next tab comes along with the finger, already with its content.
  await drag([330, 400], [150, 405], { hold: true });
  const both = await views();
  assert.equal(both.length, 2);
  assert.ok(both[0].left < -120 && both[0].left > -190, `the tab follows the finger: ${both[0].left}`);
  assert.equal(both[1].left - both[0].left, 390, "side by side");
  assert.equal(await evaluate("document.querySelectorAll('.tab-view')[1].querySelector('h1').textContent"), "Workflows");
  assert.equal(await active(), "Agentes", "the bar changes when the finger lets go");
  await screenshot("half-way");
  await touch("touchEnd");
  await settled("Workflows");
  assert.equal(await evaluate("Boolean(document.querySelector('.chat-layer, .detail-layer'))"), false, "a swipe opens nothing");

  // Back the other way.
  await drag([60, 400], [300, 400]);
  await settled("Agentes");

  // A short, slow one goes back to where it was; a short, quick one goes on.
  await drag([300, 400], [220, 400], { rest: 200 });
  await settled("Agentes");
  await drag([300, 400], [200, 400], { steps: 5, pause: 8 });
  await settled("Workflows");
  await drag([60, 400], [300, 400]);
  await settled("Agentes");

  // Up and down still scrolls, and does not change the tab.
  await drag([200, 600], [190, 250]);
  await wait("document.querySelector('.list').scrollTop > 150");
  await settled("Agentes");

  // On the first tab, to the right is still pinning the agent.
  await evaluate("document.querySelector('.list').scrollTop = 0");
  await delay(300);
  await drag([60, 400], [260, 400]);
  await wait("window.__client.sessions.some((session) => window.__client.isSessionPinned(session.id))");
  await settled("Agentes");

  // Through all of them, up to the last, where there is nothing further.
  for (const label of ["Workflows", "Automações", "Notas"]) {
    await drag([330, 500], [90, 500]);
    await settled(label);
  }
  await wait("document.querySelector('.tags')");
  const chips = await evaluate("(() => { const box = document.querySelector('.tags').getBoundingClientRect(); return { y: box.top + box.height / 2, wide: document.querySelector('.tags').scrollWidth > document.querySelector('.tags').clientWidth }; })()");
  assert.equal(chips.wide, true);
  await drag([330, chips.y], [90, chips.y]);
  await wait("document.querySelector('.tags').scrollLeft > 60");
  await settled("Notas");
  await drag([330, 600], [90, 600]);
  await settled("Ajustes");
  await drag([330, 600], [60, 600]);
  await settled("Ajustes");

  // A tap on the bar still works, also right after a swipe.
  await drag([60, 600], [330, 600]);
  await settled("Notas");
  await evaluate("document.querySelector('nav button').click()");
  await settled("Agentes");

  // With a chat open there is nothing to swipe under it.
  await evaluate("document.querySelector('.row .summary').click()");
  await wait("document.querySelector('.chat-layer')");
  await delay(350);
  await drag([330, 300], [60, 300]);
  await delay(350);
  assert.equal(await active(), "Agentes");
  assert.equal(await evaluate("Boolean(document.querySelector('.chat-layer'))"), true);
});
console.log("mobile-tab-swipe-ui: ok");
