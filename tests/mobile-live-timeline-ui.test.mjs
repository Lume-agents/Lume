// Browser test of the phone's chat while an agent works: each step and message shows as it arrives and in order, also
// when an update is lost on the way. Android hands the page only what changed. Set LUME_TEST_BROWSER for Chromium.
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
  Object.assign(client, { deviceId: "phone", apiBase: "http://computer.invalid", nativeCredentials: true });
  window.__client = client;
  void client.initializeRealtime().then((ready) => (window.__ready = ready));
  const session = $derived(client.sessions[0] ?? null);
  const look = $derived(appearanceAttributes(client.appearancePreferences));
</script>
<div class="mobile-app dark" data-appearance={look.theme} style={look.baseCss} style:--lume-accent={look.accentCss} style:--lume-accent-strong={look.accentCss} style:height="100vh" style:display="grid" style:grid-template-rows="minmax(0, 1fr)">
  <ChatScreen {client} {session} onBack={() => {}} />
</div>`;

function fixture() {
  const listeners = {};
  const start = Date.now();
  const session = (id, activities) => ({
    id, agent: "claude_code", agentLabel: "Claude Code", sessionName: id, project: "app", source: "desktop", controlOrigin: "lume",
    status: "running", statusLabel: "", startedAt: "", updatedAt: 0, nativeSessionId: id, workingDirectory: "/app",
    permissionProfile: {}, results: [], activities, activityTotal: 0, workSummary: { tasks: [] }, capabilities: { canPrompt: true, promptDeliveries: ["queue"] },
  });
  const step = (id, kind, title, detail, seconds, files = []) => ({ id, kind, title, detail, status: "completed", createdAt: start + seconds * 1000, files });
  // The computer's side: what Android has, and what it tells the page.
  let revision = 100;
  let snapshot = {
    protocolVersion: 1, desktopVersion: "", generatedAt: start, features: [], workflowGroups: [], workflowHistory: [],
    sessions: [session("one", [step("ask", "prompt", "", "Arrume a barra", 0), step("read", "read", "AGENTS.md", null, 1)]), session("two", [])],
  };
  window.__fullReads = 0;
  window.__emit = (event, payload) => (listeners[event] ?? []).forEach((listener) => listener(JSON.parse(JSON.stringify(payload))));
  window.__open = () => window.__emit("sessionSnapshot", { isPrimary: true, revision, sequence: 1, cached: false, snapshot });
  window.__step = ([id, kind, title, detail, seconds, files], { lost = false, ...change } = {}) => {
    const item = { ...step(id, kind, title, detail, seconds, files), ...change };
    const [first, second] = snapshot.sessions;
    const activities = [...first.activities.filter((activity) => activity.id !== id), item];
    snapshot = { ...snapshot, sessions: [{ ...first, activities }, second] };
    revision += 1;
    if (lost) return;
    window.__emit("sessionPatch", {
      isPrimary: true, baseRevision: revision - 1, revision, events: [],
      patch: { base: 1, fields: {}, sessionIds: ["one", "two"], sessions: [{ id: "one", fields: {}, lists: { activities: { ids: activities.map((activity) => activity.id), items: [item] } } }] },
    });
  };
  window.Capacitor = {
    getPlatform: () => "android",
    isNativePlatform: () => true,
    Plugins: {
      LumeNative: {
        addListener: async (event, listener) => { (listeners[event] ??= []).push(listener); return { remove: async () => {} }; },
        connect: async () => ({ status: "connected", transport: "relay", credentialsStored: true }),
        getStatus: async () => ({}),
        getSnapshot: async () => { window.__fullReads += 1; return { snapshot: JSON.parse(JSON.stringify(snapshot)), revision }; },
      },
    },
  };
}

await onMobilePage({ name: "timeline", harness, fixture }, async ({ evaluate, wait, screenshot }) => {
  // Each message in order, with the number of trace groups before it.
  const messages = "[...document.querySelectorAll('.feed-content > *')].map((row) => row.matches('.trace') ? 'steps' : row.matches('.row') ? row.querySelector('.message').textContent.trim() : '').filter(Boolean)";
  const shows = (expected) => wait(`JSON.stringify(${messages}) === ${JSON.stringify(JSON.stringify(expected))}`);

  await wait("window.__ready");
  await evaluate("window.__open()");
  await shows(["Arrume a barra", "steps"]);
  await evaluate("window.__other = window.__client.sessions[1]; undefined");

  // Tools and messages alternate, as on the computer.
  await evaluate("window.__step(['say-1', 'message', '', 'Vou ler o componente.', 2])");
  await shows(["Arrume a barra", "steps", "Vou ler o componente."]);
  await evaluate("window.__step(['search', 'search', 'barra', null, 3]); window.__step(['say-2', 'message', '', 'Achei', 4])");
  await evaluate("window.__step(['say-2', 'message', '', 'Achei a causa.', 4])");
  await shows(["Arrume a barra", "steps", "Vou ler o componente.", "steps", "Achei a causa."]);
  assert.equal(await evaluate("window.__fullReads"), 0, "updates that arrive in order do not ask for everything again");
  assert.equal(await evaluate("window.__client.sessions[1] === window.__other"), true, "a chat that did not change is not drawn again");

  // An update that never reached the page: the next one brings everything once.
  await evaluate("window.__step(['run', 'command', 'ls', null, 5], { lost: true }); window.__step(['say-3', 'message', '', 'Corrigi a barra.', 6]); window.__step(['say-4', 'message', '', 'Testando.', 7])");
  await shows(["Arrume a barra", "steps", "Vou ler o componente.", "steps", "Achei a causa.", "steps", "Corrigi a barra.", "Testando."]);
  assert.equal(await evaluate("window.__fullReads"), 1);
  await evaluate("window.__step(['say-5', 'message', '', 'Pronto.', 8])");
  await shows(["Arrume a barra", "steps", "Vou ler o componente.", "steps", "Achei a causa.", "steps", "Corrigi a barra.", "Testando.", "Pronto."]);
  assert.equal(await evaluate("window.__fullReads"), 1);
  await screenshot("timeline");

  // A message that waits for the running one is over the composer, not in the conversation, until its turn comes.
  const conversation = await evaluate(messages);
  await evaluate("window.__step(['claude:one:subagent:a1:say:1', 'subagent_message', 'Revisar o login', 'O cookie vence cedo demais.', 8.02])");
  await evaluate("window.__step(['claude:one:subagent:a1:report:2', 'subagent_report', 'Inspetor simulado S-03, rodada 1', '**Resultado:** o cookie vence cedo.', 8.03])");
  await wait("document.querySelectorAll('.subagent-message').length === 2");
  assert.equal(await evaluate("document.querySelector('.subagent-message .head').innerText.replace(/\\s+/g, ' ').trim()"), "Subagente Revisar o login");
  assert.equal(await evaluate("Boolean(document.querySelector('.user .subagent-message, .user-message .subagent-message'))"), false);
  assert.ok(await evaluate("[...document.querySelectorAll('.subagent-message strong > span')].every((name) => name.scrollWidth <= name.clientWidth)"), "a long name is not cut on a phone");
  await screenshot("subagents");

  // What the agent watches, and its short answers beside what the monitor reported.
  await evaluate("window.__step(['claude:one:monitor:m1', 'monitor', 'jobs da release v1.1.3 no GitHub', JSON.stringify({ expiresAt: Date.now() + 1500000, command: 'gh run view 52580522471' }), 8.04], { status: 'running' })");
  await wait("document.querySelector('.monitor-status')?.innerText.includes('sem avisos ainda')");
  await evaluate("window.__step(['claude:one:monitor:m1:event:e1', 'monitor_event', 'jobs da release v1.1.3 no GitHub', 'Mobile PWA / Build mobile web app: success', 8.05]); window.__step(['said-1', 'message', 'Claude', 'O app web **passou**.', 8.06])");
  await evaluate("window.__step(['claude:one:monitor:m1:event:e2', 'monitor_event', 'jobs da release v1.1.3 no GitHub', 'CI / validate (ubuntu-24.04): success', 8.07]); window.__step(['said-2', 'message', 'Claude', 'O Linux passou; faltam o Windows e o macOS.', 8.075])");
  await wait("document.querySelectorAll('.monitor-event').length === 2 && document.querySelectorAll('.monitor-event .replies').length === 1");
  assert.deepEqual(await evaluate(messages), conversation, "the answers are not loose messages");
  assert.match(await evaluate("document.querySelector('.monitor-status').innerText.replace(/\\s+/g, ' ')"), /2 avisos/);
  assert.equal(await evaluate("document.documentElement.scrollWidth <= innerWidth"), true);
  await new Promise((resolve) => setTimeout(resolve, 400));
  await screenshot("monitor");
  await evaluate("window.__step(['claude:one:monitor:m1', 'monitor', 'jobs da release v1.1.3 no GitHub', '{}', 8.04])");
  await wait("!document.querySelector('.monitor-status')");
  const queue = "(document.querySelector('.queue')?.innerText ?? '').replace(/\\s+/g, ' ').trim()";
  const tidy = "document.documentElement.scrollWidth <= innerWidth && document.querySelector('.composer').getBoundingClientRect().bottom <= innerHeight + 1";
  await evaluate("window.__step(['next', 'queued_prompt', 'Queued prompt', 'Depois rode os testes', 8.1], { status: 'waiting', attachments: [{ name: 'tela-do-erro.log', mimeType: 'text/plain' }] })");
  await wait(`${queue} === '1 Próxima na fila Depois rode os testes tela-do-erro.log'`);
  await evaluate("window.__step(['later', 'queued_prompt', 'Queued prompt', 'E por fim escreva o resumo das mudanças, com uma linha para cada arquivo que mudou e o motivo de cada uma. '.repeat(3), 8.15], { status: 'waiting' })");
  await wait(`${queue}.startsWith('2 Na fila Depois rode os testes')`);
  assert.deepEqual(await evaluate(messages), conversation);
  assert.equal(await evaluate(`${queue}.includes('resumo')`), false, "closed, only the next one shows");
  await new Promise((resolve) => setTimeout(resolve, 300));
  await screenshot("queue");
  await evaluate("document.querySelector('.queue button').click()");
  await wait(`${queue}.includes('1 Depois rode os testes') && ${queue}.includes('2 E por fim escreva o resumo')`);
  assert.equal(await evaluate(tidy), true);
  await screenshot("queue-open");
  await evaluate("window.__step(['next', 'prompt', '', 'Depois rode os testes', 8.1]); window.__step(['later', 'queued_prompt', 'Queued prompt', 'E por fim', 8.15], { status: 'failed' })");
  await wait("!document.querySelector('.queue')");
  await wait(`${messages}.at(-1) === 'Depois rode os testes'`);

  // What the CLI says by itself is a notice, not an answer.
  await evaluate("window.__step(['limit', 'message', '', \"You've hit your 5-hour limit · resets 3:30pm (America/Sao_Paulo)\", 8.2]); window.__step(['few', 'message', '', 'Not enough messages to compact.', 8.4]); window.__step(['failed', 'message', '', \"Error during compaction: You've hit your 5-hour limit · resets 3:30pm (America/Sao_Paulo)\", 8.6])");
  await wait("document.querySelectorAll('.cli-notice').length === 3");
  assert.equal(await evaluate("document.querySelector('.cli-notice').innerText.replace(/\\s+/g, ' ').trim()"), "Limite de 5 horas atingido Volta às 15:30");
  assert.equal(await evaluate("document.documentElement.scrollWidth <= innerWidth"), true);
  await screenshot("cli-notices");

  // An edited file: its row, then its line counts, and then they roll from zero. The page notes when each one changes.
  await evaluate(`window.__edit = (id, path, added, seconds) => window.__step(['claude:' + id, 'file', path, ['--- a/' + path, '+++ b/' + path, '@@ -1,1 +1,' + (added + 1) + ' @@', ' same', ...Array.from({ length: added }, (_, line) => '+line ' + id + line)].join('\\n'), seconds, ['/app/' + path]]);
    window.__counts = (path) => { const node = [...document.querySelectorAll('.file-node')].find((row) => row.dataset.fileKey?.endsWith(path)); const stats = node?.querySelector('.file-node-stats');
      return stats ? { opacity: Number(getComputedStyle(stats).opacity), label: stats.querySelector('.added .rolling').ariaLabel, digits: [...stats.querySelectorAll('.added .strip')].map((strip) => -Math.round(new DOMMatrix(getComputedStyle(strip).transform).f / strip.firstElementChild.getBoundingClientRect().height * 10) / 10 + 0) } : null; };
    window.__watch = (path) => new Promise((resolve) => { const from = performance.now(); const seen = {}; const look = () => { const at = performance.now() - from; const counts = window.__counts(path);
      if (counts) { seen.first ??= counts; if (counts.opacity > 0) seen.shown ??= at; if (String(counts.digits) !== String(seen.first.digits)) seen.rolls ??= at; seen.last = counts; }
      at < 2200 ? requestAnimationFrame(look) : resolve(seen); }; look(); }); undefined`);
  const first = await evaluate("window.__edit('edit-1', 'src/bar.ts', 12, 9); window.__watch('src/bar.ts')");
  assert.deepEqual([first.first.opacity, first.first.digits, first.first.label], [0, [0, 0], "+12"], "the counts wait for the file's row and start from zero");
  assert.ok(first.shown >= 300 && first.rolls >= first.shown + 200, `the counts are there before they roll: ${JSON.stringify(first)}`);
  assert.deepEqual(first.last, { opacity: 1, digits: [1, 2], label: "+12" });

  // The same file again: the counts stay in place, wait a moment and roll on; a new file beside it does the whole arrival.
  const [again, second] = await evaluate("window.__edit('edit-2', 'src/bar.ts', 90, 10); window.__edit('edit-3', 'lib/foo.ts', 7, 11); Promise.all([window.__watch('src/bar.ts'), window.__watch('lib/foo.ts')])");
  assert.equal(again.first.opacity, 1);
  assert.ok(again.rolls >= 250 && again.rolls < second.rolls, `the roll waits a moment after an update, less than for a new file: ${JSON.stringify([again, second])}`);
  assert.deepEqual([again.last.digits, again.last.label], [[1, 0, 2], "+102"]);
  assert.equal(second.first.opacity, 0);
  assert.deepEqual(second.last.digits, [7]);

  // A long task shows its last 40 events; what is already on the screen does not arrive again with each new one.
  await evaluate("for (let index = 0; index < 45; index += 1) window.__edit('many-' + index, 'src/bar.ts', 1, 12 + index); undefined");
  await wait("window.__counts('src/bar.ts').label === '+40' && String(window.__counts('src/bar.ts').digits) === '4,0'");
  await evaluate("window.__edit('one-more', 'src/bar.ts', 3, 60); window.__row = document.querySelector('.file-node'); undefined");
  const long = await evaluate("window.__watch('src/bar.ts')");
  assert.deepEqual([long.first.opacity, long.last.label, long.last.digits], [1, "+42", [4, 2]]);
  assert.equal(await evaluate("window.__row.isConnected"), true);
});
console.log("Mobile live timeline: ok");
