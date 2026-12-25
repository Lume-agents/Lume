// Browser test of the image viewer on the phone: two fingers and a double tap zoom, one finger moves the zoomed image,
// and a tap still closes it. The photo of a prompt opens with its whole file. Set LUME_TEST_BROWSER for Chromium.
import assert from "node:assert/strict";
import { onMobilePage } from "./support/mobile-page.mjs";

const harness = `<script>
  import { MobileClient } from "./client.svelte";
  import ChatScreen from "./ChatScreen.svelte";
  import { goBack } from "./backStack";
  import { appearanceAttributes } from "$lib/appearance";
  const client = new MobileClient();
  client.language = "pt-BR";
  client.device = { id: "phone", scopes: ["monitor"] };
  client.command = async (command) => {
    if (command.type !== "download_response_file") return { ok: true, data: [] };
    window.__downloads.push(command.attachmentId);
    return { ok: true, data: { name: "tela.svg", mimeType: "image/svg+xml", dataBase64: btoa(window.__photo(1600, 1200)) } };
  };
  client.snapshot = window.__snapshot;
  window.__client = client;
  window.__back = goBack;
  const session = $derived(client.sessions[0] ?? null);
  const look = $derived(appearanceAttributes(client.appearancePreferences));
</script>
<div class="mobile-app dark" data-appearance={look.theme} style={look.baseCss} style:--lume-accent={look.accentCss} style:--lume-accent-strong={look.accentCss} style:height="100vh" style:display="grid" style:grid-template-rows="minmax(0, 1fr)">
  <ChatScreen {client} {session} onBack={() => {}} />
</div>`;

function fixture() {
  const now = Date.now();
  window.__downloads = [];
  window.__photo = (width, height) => `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 160 120"><rect width="160" height="120" fill="#24506b"/><circle cx="40" cy="30" r="14" fill="#ffc068"/><path d="M0 120 60 50 100 90 125 65 160 120Z" fill="#0e2433"/></svg>`;
  window.__snapshot = {
    protocolVersion: 1, desktopVersion: "", generatedAt: now, features: [], workflowGroups: [], workflowHistory: [],
    sessions: [{
      id: "one", agent: "claude_code", agentLabel: "Claude Code", sessionName: "one", project: "app", source: "desktop", controlOrigin: "lume", status: "completed", statusLabel: "",
      startedAt: "", updatedAt: now, nativeSessionId: "one", workingDirectory: "/app", permissionProfile: {}, results: [], activityTotal: 0, workSummary: { tasks: [] }, capabilities: { canPrompt: true, promptDeliveries: ["queue"] },
      activities: [{
        id: "ask", kind: "prompt", title: "", detail: "Olha essa tela", status: "completed", createdAt: now, files: [],
        attachments: [{ id: "photo", name: "tela.svg", mimeType: "image/svg+xml", path: "/cache/tela.svg", previewDataUrl: "data:image/svg+xml;base64," + btoa(window.__photo(320, 240)) }],
      }],
    }],
  };
}

await onMobilePage({ name: "image-zoom", harness, fixture }, async ({ call, evaluate, wait, delay, screenshot }) => {
  await call("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 2 });
  const touch = async (type, ...points) => {
    await call("Input.dispatchTouchEvent", { type, touchPoints: points.map(([x, y], id) => ({ x, y, id })) });
    if (type === "touchMove") await delay(40); // The page hears of moves once per frame.
  };
  const tap = async (x, y) => { await touch("touchStart", [x, y]); await touch("touchEnd"); };
  const box = () => evaluate("(({ left, top, width, height }) => ({ left, top, width, height }))(document.querySelector('.image-lightbox img').getBoundingClientRect())");
  const open = async () => {
    await evaluate("document.querySelector('.thumb').click()");
    await wait("document.querySelector('.image-lightbox img')?.naturalWidth === 1600");
    await delay(300);
  };
  const closed = "!document.querySelector('.image-lightbox')";
  const near = (value, expected, message) => assert.ok(Math.abs(value - expected) < 2, `${message}: ${value}, expected ${expected}`);

  await wait("document.querySelector('.thumb')");
  assert.deepEqual(await evaluate("window.__downloads"), [], "the whole file is only read when the photo is opened");
  await open();
  assert.deepEqual(await evaluate("window.__downloads"), ["photo"]);
  const rest = await box();

  // Two fingers opening from 100 to 300 apart: three times the size, with what was between them still there.
  const [x, y] = [rest.left + rest.width / 4, rest.top + rest.height / 4];
  await touch("touchStart", [x - 50, y], [x + 50, y]);
  for (const spread of [80, 110, 150]) await touch("touchMove", [x - spread, y], [x + spread, y]);
  const zoomed = await box();
  near(zoomed.width, rest.width * 3, "width");
  near((x - zoomed.left) / zoomed.width, 0.25, "the point between the fingers");
  near(zoomed.left + zoomed.width / 4, x, "the point stays under the fingers");
  await touch("touchEnd");
  await delay(300);
  await screenshot("zoomed");

  // One finger moves it, and stops at its edge.
  const before = await box();
  await touch("touchStart", [200, 400]);
  for (const to of [180, 150, 120]) await touch("touchMove", [to, 400]);
  near((await box()).left, before.left - 60, "one finger moves the image"); // The first 20 only tell it is no tap.
  for (const to of [60, -400, -2000]) await touch("touchMove", [to, 400]);
  await touch("touchEnd");
  await delay(300);
  const edge = await box();
  near(edge.left + edge.width, 390, "the image does not leave the screen");

  // A tap on the zoomed image does not close it; two put it back.
  await tap(195, 390);
  await delay(500);
  assert.equal(await evaluate(closed), false);
  near((await box()).width, edge.width, "one tap changes nothing");
  await tap(195, 390); await tap(195, 390);
  await delay(400);
  near((await box()).width, rest.width, "two taps put it back");
  near((await box()).left, rest.left, "in its place");
  await tap(195, 390); await tap(195, 390);
  await delay(400);
  near((await box()).width, rest.width * 2.5, "and zoom in again");

  // Closing the fingers beyond its size springs back.
  await touch("touchStart", [45, 390], [345, 390]);
  for (const spread of [100, 40, 10]) await touch("touchMove", [195 - spread, 390], [195 + spread, 390]);
  await touch("touchEnd");
  await delay(400);
  near((await box()).width, rest.width, "never smaller than its size");
  assert.equal(await evaluate(closed), false, "a pinch is no tap");

  // A tap closes it, as does Android's back button.
  await tap(195, 390);
  await wait(closed);
  await open();
  await tap(195, 40);
  await wait(closed);
  await open();
  assert.equal(await evaluate("window.__back()"), true);
  await wait(closed);
  assert.equal(await evaluate("window.__back()"), false);
});
console.log("mobile image zoom: ok");
