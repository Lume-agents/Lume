// Browser test of holding an agent and dragging it to another place in the phone's list, with real touches on the real
// app. Set LUME_TEST_BROWSER for Chromium.
import assert from "node:assert/strict";
import { onMobilePage } from "./support/mobile-page.mjs";

const harness = `<script>
  import { MobileClient } from "./client.svelte";
  import App from "./App.svelte";
  MobileClient.prototype.start = async function () { window.__client = this; this.language = "pt-BR"; window.__connect(this); };
</script>
<App />`;

function fixture() {
  const now = Date.now();
  // Of different heights, as a reply under some of them makes them.
  const session = (id, index) => ({
    id, agent: "claude_code", agentLabel: "Claude Code", project: id, title: id, sessionName: id, source: "desktop", controlOrigin: "lume", status: "completed", statusLabel: "Finalizado",
    startedAt: "", updatedAt: now, nativeSessionId: id, workingDirectory: `/home/ana/${id}`, permissionProfile: {}, results: [], activities: [], activityTotal: 0, workSummary: { tasks: [] },
    capabilities: { canPrompt: true, promptDeliveries: ["new_turn"] }, lastResponse: index % 2 ? "Uma resposta comprida o bastante para ocupar duas linhas inteiras do cartão, com sobra para ser cortada no fim." : "",
  });
  const snapshot = (ids) => ({ protocolVersion: 1, desktopVersion: "", generatedAt: now, features: [], workflowGroups: [], workflowHistory: [], sessions: ids.map((id) => session(id, id.charCodeAt(0) - 97)) });
  window.__cancelled = 0;
  document.addEventListener("pointercancel", () => { window.__cancelled += 1; }, true);
  window.__show = (...ids) => { window.__client.snapshot = snapshot(ids); };
  window.__connect = (client) => {
    client.savedComputers = [{ id: "casa", name: "casa" }];
    client.activeComputerId = "casa";
    client.monitoredComputerIds = ["casa"];
    client.computerStatuses = { casa: { status: "online", transport: "lan", label: "" } };
    client.connection = { state: "online", label: "" };
    client.phase = "app";
    window.__show(..."abcdefghijkl");
  };
}

await onMobilePage({ name: "agent-drag", harness, fixture }, async ({ call, evaluate, wait, delay, screenshot }) => {
  await call("Emulation.setTouchEmulationEnabled", { enabled: true });
  const touch = (type, x, y) => call("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" || type === "touchCancel" ? [] : [{ x, y }] });
  const order = () => evaluate("window.__client.orderedSessions.map((session) => session.id).join('')");
  const drawn = () => evaluate("[...document.querySelectorAll('[data-agent-row]')].map((row) => ({ id: row.dataset.agentRow, top: row.getBoundingClientRect().top })).sort((a, b) => a.top - b.top).map((row) => row.id).join('')");
  const box = (id) => evaluate(`(() => { const { top, height } = document.querySelector('[data-agent-row="${id}"]').getBoundingClientRect(); return { top, height, middle: top + height / 2 }; })()`);
  const lift = async (id) => {
    const y = Math.round((await box(id)).middle);
    await touch("touchStart", 180, y);
    await wait("document.querySelector('.is-dragging')");
    return y;
  };
  const move = async (from, to, { steps = 14, each } = {}) => {
    for (let step = 1; step <= steps; step += 1) {
      const y = from + ((to - from) * step) / steps;
      await touch("touchMove", 180, y);
      await delay(16);
      await each?.(y);
    }
  };
  const rest = () => wait("!document.querySelector('.dragging-list')");
  await wait("document.querySelectorAll('[data-agent-row]').length === 12");
  await delay(400);

  // The row stays under the finger all the way, through rows of other heights.
  let y = await lift("a");
  const held = (await box("a")).top - y;
  const goal = Math.round((await box("d")).middle);
  let seen = [];
  await move(y, goal, { each: async (now) => {
    assert.ok(Math.abs((await box("a")).top - now - held) < 1.5, `it slipped from the finger at ${now}`);
    seen.push(await evaluate("[...document.querySelectorAll('[data-agent-row]')].map((row) => Number(row.style.transform.match(/, (-?[\\d.]+)px/)?.[1] ?? 0) < 0 && !row.classList.contains('is-dragging')).filter(Boolean).length"));
  } });
  assert.equal(await evaluate("window.__cancelled"), 0, "the browser took the finger for a scroll");
  assert.equal(await evaluate("document.querySelector('.list').scrollTop"), 0);
  assert.deepEqual(seen, [...seen].sort((left, right) => left - right), `rows went back and forth: ${seen}`);
  await delay(230);
  await screenshot("lifted");

  // Held still, nothing trembles, not even when the computer sends the list in another order.
  const still = await drawn();
  await evaluate("window.__show(...'lkjihgfedcba')");
  for (let check = 0; check < 6; check += 1) { await delay(40); assert.equal(await drawn(), still); }
  await evaluate("window.__show(...'abcdefghijkl')");

  // Let go, it slides into its place and the order is that one, with no jump when it is kept.
  await touch("touchEnd");
  await delay(190);
  const landed = (await box("a")).top;
  await rest();
  await delay(40);
  assert.ok(Math.abs((await box("a")).top - landed) < 3, "it jumped when the order was kept");
  assert.equal(await order(), "bcdaefghijkl");
  assert.equal(await drawn(), "bcdaefghijkl");
  assert.equal(await evaluate("Boolean(document.querySelector('.chat-layer'))"), false, "letting go opened the chat");

  // Up again, and quickly.
  y = await lift("a");
  await move(y, 150, { steps: 4 });
  await touch("touchEnd");
  await rest();
  assert.equal(await order(), "abcdefghijkl");

  // To the bottom of the screen the list follows, and the last place is within reach.
  y = await lift("b");
  await move(y, 690);
  await wait("document.querySelector('.list').scrollTop > 300 && document.querySelector('[data-agent-row=l]').getBoundingClientRect().bottom < document.querySelector('.list').getBoundingClientRect().bottom - 120");
  await delay(250);
  assert.equal(await drawn(), "acdefghijklb");
  await touch("touchEnd");
  await rest();
  assert.equal(await order(), "acdefghijklb");
  await evaluate("document.querySelector('.list').scrollTop = 0");
  await delay(100);

  // Pinned ones change places only among themselves.
  await evaluate("window.__client.togglePinSession('d'); window.__client.togglePinSession('c')");
  await delay(400);
  assert.equal(await order(), "cdaefghijklb");
  y = await lift("c");
  await move(y, 600);
  await touch("touchEnd");
  await rest();
  assert.equal(await order(), "dcaefghijklb");

  // A chat that closes meanwhile puts the lifted one back; the list keeps working.
  y = await lift("a");
  await move(y, y + 120);
  await evaluate("window.__show(...'bcdefghijkl')");
  await rest();
  await touch("touchEnd");
  assert.equal(await order(), "dcefghijklb");

  // Without holding, up and down is still the scroll of the list.
  await touch("touchStart", 180, 600);
  await move(600, 300, { steps: 8 });
  await touch("touchEnd");
  await wait("document.querySelector('.list').scrollTop > 100");
  assert.equal(await evaluate("Boolean(document.querySelector('.is-dragging'))"), false);
});
console.log("mobile agent drag: ok");
