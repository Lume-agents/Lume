// Browser test of a phone whose permissions fail to load while the live connection works: it must ask again by itself
// and never say prompts are turned off on the computer. Set LUME_TEST_BROWSER for Chromium.
import assert from "node:assert/strict";
import { onMobilePage } from "./support/mobile-page.mjs";

const harness = `<script>
  import { MobileClient } from "./client.svelte";
  import ChatScreen from "./ChatScreen.svelte";
  const client = new MobileClient();
  client.language = "pt-BR";
  client.token = "token";
  client.command = async () => ({ ok: true, data: [] });
  const now = Date.now();
  const session = {
    id: "one", agent: "claude_code", agentLabel: "Claude Code", sessionName: "barra", project: "app", source: "desktop", controlOrigin: "lume",
    status: "completed", statusLabel: "", startedAt: "", updatedAt: now, nativeSessionId: "one", workingDirectory: "/home/dev/app",
    permissionProfile: { mode: "default" }, results: [], workSummary: { tasks: [] }, capabilities: { canPrompt: true, promptDeliveries: ["queue"] },
    activities: [], rateLimits: [], promptTokenUsage: [],
  };
  window.__asked = 0;
  window.__scopes = null;
  client.api = async (path) => {
    if (path !== "/api/v1/me") throw new Error("the list of chats is late");
    window.__asked += 1;
    if (!window.__scopes) throw new Error("timed out");
    return { id: "phone", name: "phone", scopes: window.__scopes };
  };
  window.__client = client;
  window.__live = () => client.applyRealtimeSnapshot({ sessions: [session] });
</script>
<div class="mobile-app dark" style:height="100vh" style:display="grid" style:grid-template-rows="minmax(0, 1fr)">
  <ChatScreen {client} {session} onBack={() => {}} />
</div>`;

await onMobilePage({ name: "permissions", harness }, async ({ evaluate, wait }) => {
  const notice = "document.querySelector('.composer .unavailable')?.textContent ?? ''";

  await wait("document.querySelector('.composer .unavailable')");
  await evaluate("window.__client.refresh({ silentConnecting: true })");
  await evaluate("window.__live()");
  assert.match(await evaluate(notice), /Consultando no computador/);
  const asked = await evaluate("window.__asked");
  assert.ok(asked >= 1 && asked <= 2, `asked ${asked} times`);
  await evaluate("window.__live(); window.__live()");
  assert.equal(await evaluate("window.__asked"), asked, "each new snapshot does not ask again at once");

  // The next update after the wait brings the permissions, with the list of chats still failing.
  await evaluate("window.__scopes = ['monitor', 'prompt']; window.__client.deviceAskedAt = 0; window.__live()");
  await wait("document.querySelector('.composer form .send')");
  assert.equal(await evaluate(notice), "");

  // Only an answer from the computer may say that they are off.
  await evaluate("window.__client.device = { id: 'phone', name: 'phone', scopes: ['monitor'] }; window.__client.computerDevices = {}");
  await wait("/desligados para este celular/.test(" + notice + ")");
});
