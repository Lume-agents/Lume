// Browser test of the phone's chat when the account limit ends: the warning, and the Inspector opened from the
// usage ring. Set LUME_TEST_BROWSER for Chromium.
import assert from "node:assert/strict";
import { onMobilePage } from "./support/mobile-page.mjs";

const harness = `<script>
  import { MobileClient } from "./client.svelte";
  import ChatScreen from "./ChatScreen.svelte";
  import { appearanceAttributes } from "$lib/appearance";
  const client = new MobileClient();
  client.language = "pt-BR";
  client.device = { id: "phone", scopes: ["monitor"] };
  client.command = async () => ({ ok: true, data: [] });
  window.__client = client;
  const now = Date.now();
  const prompt = (id, seconds) => ({ turnId: id, totalTokens: 24000, inputTokens: 21000, outputTokens: 3000, contextTokens: 90000, contextWindow: 200000, createdAt: now - seconds * 1000 });
  let session = $state({
    id: "one", computerId: "pc", agent: "claude_code", agentLabel: "Claude Code", sessionName: "barra", project: "app", source: "desktop", controlOrigin: "lume",
    status: "completed", statusLabel: "", startedAt: "", updatedAt: now - 60000, nativeSessionId: "one", workingDirectory: "/home/dev/app",
    permissionProfile: { mode: "default" }, results: [], workSummary: { tasks: [] }, capabilities: { canPrompt: true, promptDeliveries: ["queue"] },
    activities: [
      { id: "ask", kind: "prompt", title: "", detail: "Arrume a barra", status: "completed", createdAt: now - 90000, files: [] },
      { id: "edit", kind: "file", title: "src/Bar.svelte", detail: "", status: "completed", createdAt: now - 80000, files: ["src/Bar.svelte"] },
      { id: "done", kind: "message", title: "", detail: "Pronto.", status: "completed", createdAt: now - 70000, files: [] },
    ],
    rateLimits: [
      { id: "five", label: "5h", usedPercent: 100, resetsAt: now + 7500000, windowMinutes: 300 },
      { id: "week", label: "7d", usedPercent: 40, resetsAt: now + 200000000, windowMinutes: 10080 },
    ],
    promptTokenUsage: [prompt("a", 300), prompt("b", 200), prompt("c", 100)],
  });
  window.__free = () => (session = { ...session, rateLimits: session.rateLimits.map((limit) => ({ ...limit, usedPercent: 10 })) });
  const look = $derived(appearanceAttributes(client.appearancePreferences));
</script>
<div class="mobile-app dark" data-appearance={look.theme} style={look.baseCss} style:--lume-accent={look.accentCss} style:--lume-accent-strong={look.accentCss} style:height="100vh" style:display="grid" style:grid-template-rows="minmax(0, 1fr)">
  <ChatScreen {client} {session} onBack={() => {}} />
</div>`;

await onMobilePage({ name: "chat-inspector", harness }, async ({ evaluate, wait, screenshot }) => {
  const text = (selector) => evaluate(`document.querySelector(${JSON.stringify(selector)})?.textContent.replace(/\\s+/g, " ").trim() ?? ""`);

  await wait("document.querySelector('.usage-notice .usage-row')");
  const notice = await text(".usage-notice");
  assert.match(notice, /Limite atingido/);
  assert.match(notice, /5h · redefine em 2h/);
  assert.equal(await evaluate("document.querySelector('.usage-close') === null"), true, "an ended limit cannot be dismissed");
  assert.equal(await text(".inspect"), "0");
  await screenshot("chat");

  await evaluate("document.querySelector('.inspect').click()");
  await wait("document.querySelector('.inspector .token-metrics')");
  const inspector = await text(".inspector");
  for (const expected of [/Limite atingido/, /60% restante/, /redefine em 2d/, /Contexto agora/, /Bar\.svelte/, /Pede permissão/, /\/home\/dev\/app/]) assert.match(inspector, expected);
  assert.equal(await evaluate("(() => { const body = document.querySelector('.inspector').parentElement; return body.scrollWidth <= body.clientWidth; })()"), true, "nothing overflows sideways");
  await new Promise((resolve) => setTimeout(resolve, 500));
  await screenshot("inspector");
  await evaluate("document.querySelector('.inspector').parentElement.scrollTo(0, 9999)");
  await screenshot("inspector-end");

  await evaluate("document.querySelector('.sheet header button').click()");
  await wait("!document.querySelector('.inspector')");
  await evaluate("window.__free()");
  await wait("!document.querySelector('.usage-notice')");
  assert.equal(await text(".inspect"), "90");
});
