// Browser test of the phone's Automations and Notes screens, in the real app: only the start-up and the commands that
// reach the computer are replaced, by a small computer kept in the page. Set LUME_TEST_BROWSER for Chromium.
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
  MobileClient.prototype.command = (command, options) => window.__command(command, options);
</script>
<App />`;

function fixture() {
  const now = Date.now();
  const task = (id, change) => ({
    id, name: id, prompt: "Olhe os testes", enabled: true, targetKind: "new_session", agent: "claude_code", workingDirectory: "/home/ana/loja", sessionId: null,
    scheduleKind: "daily", intervalMinutes: 60, timeOfDay: "09:00", weekdays: [1, 2, 3, 4, 5], runAt: null, timezoneOffsetMinutes: 0,
    notifyMobile: true, notifyDesktop: true, createdAt: now, updatedAt: now, lastRunAt: null, lastRunStatus: null, lastSessionId: null, nextRunAt: now + 7_200_000, ...change,
  });
  const note = (id, change) => ({ id, title: id, body: "", kind: "note", pinned: false, createdAt: now, updatedAt: now - 60_000, revision: "1", tags: [], project: "/home/ana/loja", ...change });
  const computer = () => ({
    tasks: [
      task("testes", { name: "Vigiar os testes", lastRunAt: now - 3_600_000, lastRunStatus: "failed" }),
      task("revisar", { name: "Revisar os pull requests", scheduleKind: "interval", intervalMinutes: 120, nextRunAt: now + 10_800_000 }),
      task("resumo", { name: "Resumo da semana", agent: "codex", scheduleKind: "weekly", weekdays: [5], enabled: false, nextRunAt: null }),
    ],
    runs: [
      { id: "r2", taskId: "testes", taskName: "", status: "failed", summary: "O Claude não respondeu", sessionId: null, startedAt: now - 3_600_000, finishedAt: now },
      { id: "r1", taskId: "testes", taskName: "", status: "triggered", summary: "Prompt enviado", sessionId: "claude:1", startedAt: now - 90_000_000, finishedAt: now },
    ],
    notes: [
      note("plano", { title: "Plano do checkout", kind: "plan", pinned: true, tags: ["pagamento"], agent: "claude_code", nativeSessionId: "1", promptExcerpt: "planeje o checkout", body: "# Etapas\n\n- [x] Criar a tabela\n- [ ] Ligar o Pix\n- [ ] Testar o estorno\n\nO **Pix** fica por último." }),
      note("ideias", { title: "Ideias soltas", tags: ["ideia"], project: "/home/ana/site", body: "Trocar a capa e rever os textos da página inicial antes do lançamento." }),
    ],
  });
  const computers = window.__computers = { casa: computer(), trabalho: { tasks: [], runs: [], notes: [] } };
  window.__sent = [];
  window.__failures = {};
  const listed = ({ body, ...rest }) => {
    const items = body.match(/^- \[[ x]\]/gm) ?? [];
    return { ...rest, body: body.slice(0, 240), ...(items.length ? { tasks: { done: items.filter((item) => item.includes("x")).length, total: items.length } } : {}) };
  };
  const answers = {
    list_automations: (mine) => ({ tasks: mine.tasks, runs: mine.runs, agents: [{ kind: "claude_code", label: "Claude Code" }, { kind: "codex", label: "Codex" }], timezoneOffsetMinutes: 330 }),
    save_automation: (mine, { task: draft }) => {
      if (draft.workingDirectory === "/nada") throw new Error("folder_missing: /nada");
      const saved = { ...draft, id: draft.id || "nova", nextRunAt: draft.enabled ? now + 3_600_000 : null };
      mine.tasks = [saved, ...mine.tasks.filter((item) => item.id !== saved.id)];
      return saved;
    },
    toggle_automation: (mine, { taskId, enabled }) => Object.assign(mine.tasks.find((item) => item.id === taskId), { enabled, nextRunAt: enabled ? now + 3_600_000 : null }),
    delete_automation: (mine, { taskId }) => { mine.tasks = mine.tasks.filter((item) => item.id !== taskId); return null; },
    run_automation: () => ({ status: "triggered", summary: "" }),
    browse_notes: (mine, { query, kind, project }) => {
      const found = mine.notes.filter((item) => (!kind || item.kind === kind) && (!project || item.project === project) && `${item.title} ${item.body}`.toLowerCase().includes(query.toLowerCase()));
      return { notes: found.map(listed), total: found.length, projects: [...new Set(mine.notes.map((item) => item.project).filter(Boolean))] };
    },
    get_note: (mine, { noteId }) => {
      const found = mine.notes.find((item) => item.id === noteId);
      if (!found) throw new Error("This note no longer exists");
      return found;
    },
    save_note: (mine, { noteId, expectedRevision, project, title, body, kind, pinned, tags }) => {
      const current = mine.notes.find((item) => item.id === noteId);
      if (current && expectedRevision && expectedRevision !== current.revision) throw new Error("note_conflict: changed");
      const saved = { ...(current ?? note("nova", { project })), title: title || body.split("\n")[0], body, kind, pinned, tags, updatedAt: Date.now(), revision: String(Number(current?.revision ?? 0) + 1) };
      mine.notes = [saved, ...mine.notes.filter((item) => item.id !== saved.id)];
      return saved;
    },
    delete_note: (mine, { noteId }) => { mine.notes = mine.notes.filter((item) => item.id !== noteId); return null; },
  };
  window.__command = async (command, options) => {
    window.__sent.push({ ...command, computerId: options?.computerId });
    await new Promise((resolve) => setTimeout(resolve, 60));
    if (window.__failures[command.type]) throw new Error(window.__failures[command.type]);
    const answer = answers[command.type];
    if (!answer) return { ok: true, data: [] };
    const data = structuredClone(answer(computers[options.computerId ?? "casa"], JSON.parse(JSON.stringify(command))) ?? null);
    return { ok: true, data };
  };
  const snapshot = (features) => ({
    protocolVersion: 1, desktopVersion: "", generatedAt: Date.now(), features, workflowGroups: [], workflowHistory: [],
    sessions: [{
      id: "claude:1", agent: "claude_code", agentLabel: "Claude Code", project: "loja", title: "Checkout", source: "desktop", controlOrigin: "lume", status: "completed", statusLabel: "",
      startedAt: "", updatedAt: now, nativeSessionId: "1", workingDirectory: "/home/ana/loja", permissionProfile: {}, results: [], activities: [], activityTotal: 0, workSummary: { tasks: [] },
      capabilities: { canPrompt: true, promptDeliveries: ["new_turn"] },
    }],
  });
  window.__features = (...features) => { window.__client.snapshot = snapshot(features); };
  window.__connect = (client) => {
    const online = { status: "online", transport: "lan", label: "" };
    client.savedComputers = [{ id: "casa", name: "Casa" }, { id: "trabalho", name: "Trabalho" }];
    client.activeComputerId = "casa";
    client.monitoredComputerIds = ["casa"];
    client.computerStatuses = { casa: online, trabalho: online };
    client.computerDevices = { casa: { id: "1", scopes: ["monitor", "prompt"] }, trabalho: { id: "2", scopes: ["monitor", "prompt"] } };
    client.connection = { state: "online", label: "" };
    client.phase = "app";
    window.__features("automations", "notes");
  };
  window.__event = (type) => window.__client.announceEvents([{ sequence: 1, event: { type }, type }], "casa");
  window.__asked = [];
  window.__confirm = true;
  window.confirm = (text) => { window.__asked.push(text); return window.__confirm; };
}

await onMobilePage({ name: "automations-notes", harness, fixture }, async ({ call, evaluate, wait, delay, screenshot }) => {
  const text = (selector) => `(document.querySelector(${JSON.stringify(selector)})?.innerText ?? "").replace(/\\s+/g, " ").trim()`;
  const button = (label, scope = ".mobile-app") => `[...document.querySelectorAll(${JSON.stringify(`${scope} button`)})].find((item) => (item.getAttribute("aria-label") ?? item.textContent).replace(/\\s+/g, " ").trim().startsWith(${JSON.stringify(label)}))`;
  const press = async (label, scope) => { await wait(`Boolean(${button(label, scope)}) && !${button(label, scope)}.disabled`); await evaluate(`${button(label, scope)}.click()`); };
  const fill = (selector, value) => evaluate(`(() => { const input = document.querySelector(${JSON.stringify(selector)}); input.value = ${JSON.stringify(value)}; input.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  const sent = (type) => evaluate(`window.__sent.filter((item) => item.type === ${JSON.stringify(type)})`);
  const closed = () => wait("!document.querySelector('.detail-layer')");
  const layer = ".detail-layer";

  // ------------------------------------------------------------------ automations
  await press("Automações", "nav");
  await wait("document.querySelectorAll('.card .open').length === 3");
  assert.match(await evaluate(text(".next")), /Próxima Vigiar os testes em (2h|1h)/);
  assert.match(await evaluate(text(".list")), /Todo dia às 09:00.*a última falhou/);
  assert.equal(await evaluate("document.fonts.load('650 11px Lume Inter').then((found) => found.length > 0)"), true, "in the app's own font");
  for (const width of [320, 360, 390]) {
    await call("Emulation.setDeviceMetricsOverride", { width, height: 780, deviceScaleFactor: 2, mobile: true });
    await wait(`innerWidth === ${width}`);
    assert.deepEqual(await evaluate("[...document.querySelectorAll('nav .label')].filter((label) => label.scrollWidth > label.clientWidth).map((label) => label.textContent)"), [], `no tab name is cut on a screen of ${width} px`);
  }
  await screenshot("automations");

  // The switch pauses at once and tells the computer; a refusal puts it back.
  const first = "document.querySelector('.card .toggle')";
  await evaluate(`${first}.click()`);
  await wait("document.querySelectorAll('.card.paused').length === 2");
  await wait("window.__computers.casa.tasks[0].enabled === false");
  await evaluate("window.__failures.toggle_automation = 'busy'");
  await evaluate(`${first}.click()`);
  await wait("window.__client.banner?.message === 'busy' && document.querySelectorAll('.card.paused').length === 2");
  await evaluate("window.__failures = {}; window.__client.hideBanner()");
  await press("Vigiar os testes: ligada");
  await wait("document.querySelectorAll('.card.paused').length === 1 && window.__computers.casa.tasks[0].enabled");

  // Something changed on the computer: the list follows.
  await evaluate("window.__computers.casa.tasks[0].name = 'Testes da noite'; window.__event('automations_changed')");
  await wait(`/Testes da noite/.test(${text(".list")})`);

  // Editing asks before losing the changes, and keeps what the computer changed meanwhile.
  await press("Testes da noite");
  await wait(`/O Claude não respondeu/.test(${text(layer)})`);
  await delay(350);
  await screenshot("automation");
  assert.match(await evaluate(text(layer)), /No horário do computador \(UTC\+5:30\)/);
  await fill(".detail-layer textarea", "Rode os testes e conserte o que falhar");
  await wait(`${button("Rodar agora", layer)}.disabled`);
  await evaluate("window.__confirm = false");
  await press("Voltar", layer);
  await wait("window.__asked.length === 1");
  await delay(150);
  assert.equal(await evaluate("document.querySelector('.detail-layer textarea').value"), "Rode os testes e conserte o que falhar", "staying keeps the edits");
  await evaluate("window.__computers.casa.tasks[0].enabled = false; window.__event('automations_changed')");
  await wait(`/Pausada/.test(${text(".detail-layer .status")})`);
  await press("Salvar", layer);
  await closed();
  assert.equal(await evaluate("window.__asked.length"), 1, "a saved automation closes without asking");
  const [saved] = await sent("save_automation");
  assert.equal(saved.task.prompt, "Rode os testes e conserte o que falhar");
  assert.equal(saved.task.enabled, false, "the pause made on the computer is kept");
  assert.equal(saved.computerId, "casa");

  // Running, and a chat opened from the history over the automation.
  await press("Testes da noite");
  await press("Rodar agora", layer);
  await wait("window.__client.banner?.message === 'Automação iniciada.'");
  await press("Abrir chat", layer);
  await wait("document.querySelector('.chat-layer')");
  await evaluate("history.back()");
  await wait("!document.querySelector('.chat-layer')");
  assert.equal(await evaluate("Boolean(document.querySelector('.detail-layer'))"), true, "the automation is still behind the chat");
  await evaluate("history.back()");
  await closed();

  // A new one, from a recipe, in a folder that does not exist and then in one that does.
  await evaluate("window.__client.hideBanner()");
  await press("Nova");
  await wait("document.querySelectorAll('.recipe').length > 3");
  await delay(350);
  await screenshot("recipes");
  await evaluate("document.querySelector('.recipe').click()");
  await press("Outra pasta", layer);
  await press("Criar", layer);
  await wait("window.__client.banner?.message === 'Escolha a pasta do projeto.'");
  await fill(".detail-layer .path", "/nada");
  await press("Criar", layer);
  await wait("window.__client.banner?.message === 'Esta pasta não existe no computador.'");
  await fill(".detail-layer .path", "/home/ana/loja");
  await press("Criar", layer);
  await closed();
  await wait("document.querySelectorAll('.card').length === 4");
  await evaluate("window.__confirm = true");
  await evaluate("document.querySelector('.card .open').click()");
  await press("Excluir automação", layer);
  await closed();
  await wait("document.querySelectorAll('.card').length === 3");

  // ------------------------------------------------------------------ notes
  await evaluate("window.__client.hideBanner()");
  await press("Notas", "nav");
  await wait("document.querySelectorAll('button.note').length === 2");
  assert.match(await evaluate(text("button.note")), /Plano do checkout.*Plano 1\/3 loja #pagamento/);
  await screenshot("notes");
  await press("Planos", ".segmented");
  await wait("document.querySelectorAll('button.note').length === 1");
  await press("Todas", ".segmented");
  await wait("document.querySelectorAll('button.note').length === 2");
  await press("#ideia", ".tags");
  await wait(`document.querySelectorAll('button.note').length === 1 && /Ideias soltas/.test(${text("button.note")})`);
  await press("#ideia", ".tags");
  await fill(".search input", "nada disso");
  await press("Limpar filtros");
  await wait("document.querySelectorAll('button.note').length === 2");

  // Reading: an item is checked with a tap, and the linked chat opens.
  await press("Plano do checkout");
  await wait("document.querySelectorAll('.detail-layer .md-task-box').length === 3");
  await delay(350);
  await screenshot("note");
  await evaluate("document.querySelectorAll('.detail-layer .md-task-box')[1].click()");
  await wait("/\\[x\\] Ligar o Pix/.test(window.__computers.casa.notes[0].body)");
  await wait("document.querySelectorAll('.detail-layer .md-task-box:checked').length === 2");
  // A box is easy to hit with a finger: around it, not only on it.
  assert.equal(await evaluate("(() => { const box = document.querySelectorAll('.detail-layer .md-task-box')[2]; const { left, top } = box.getBoundingClientRect(); return document.elementFromPoint(left - 7, top + 11) === box; })()"), true);
  assert.equal(await evaluate(`Boolean(${button("Abrir chat", layer)})`), true);

  // Edited on both sides: nothing is lost without a choice.
  await press("Editar", layer);
  await fill(".detail-layer textarea", "Minha versão");
  await evaluate("Object.assign(window.__computers.casa.notes[0], { body: 'Versão do computador', revision: '9' }); window.__event('notes_changed')");
  await wait("document.querySelector('.detail-layer .conflict')");
  await screenshot("conflict");
  await press("Manter a minha", layer);
  await wait("window.__computers.casa.notes[0].body === 'Minha versão' && !document.querySelector('.detail-layer .conflict')");
  // Reading, the note follows the computer by itself. A save that arrives late is refused by the computer.
  await evaluate("Object.assign(window.__computers.casa.notes[0], { body: 'Outra do computador', revision: '20' }); window.__event('notes_changed')");
  await wait(`/Outra do computador/.test(${text(".detail-layer .markdown-content")})`);
  await press("Editar", layer);
  await fill(".detail-layer textarea", "Tarde demais");
  await evaluate("Object.assign(window.__computers.casa.notes[0], { body: 'Mais nova', revision: '21' })");
  await press("Salvar", layer);
  await wait("document.querySelector('.detail-layer .conflict')");
  await press("Usar a do computador", layer);
  await wait(`/Mais nova/.test(${text(".detail-layer .markdown-content")})`);
  await press("Voltar", layer);
  await closed();

  // A new note, with tags typed and one project picked; then deleted.
  await press("Nova");
  await wait("document.activeElement?.tagName === 'TEXTAREA'");
  await fill(".detail-layer textarea", "Comprar o domínio\n\nAntes de sexta.");
  await fill(".detail-layer .tags input", "compras urgente");
  await evaluate("(() => { const select = document.querySelector('.detail-layer select'); select.value = '/home/ana/site'; select.dispatchEvent(new Event('change', { bubbles: true })); })()");
  await screenshot("new-note");
  await press("Salvar", layer);
  await wait(`document.querySelector('.detail-layer h1')?.textContent === 'Comprar o domínio'`);
  const created = (await sent("save_note")).at(-1);
  assert.deepEqual([created.noteId, created.project, created.tags], [null, "/home/ana/site", ["compras", "urgente"]]);
  await press("Excluir", layer);
  await closed();
  await wait("document.querySelectorAll('button.note').length === 2 && window.__computers.casa.notes.length === 2");

  // ------------------------------------------------------------------ what this phone and this computer allow
  // Only watching: everything can be read, nothing changed.
  await evaluate("window.__client.computerDevices = { ...window.__client.computerDevices, casa: { id: '1', scopes: ['monitor'] } }");
  await wait(`!${button("Nova", ".screen")}`);
  await evaluate("[...document.querySelectorAll('button.note')].find((item) => /Ideias/.test(item.textContent)).click()");
  await wait(`/Trocar a capa/.test(${text(".detail-layer .markdown-content")}) && !${button("Editar", layer)} && !${button("Excluir", layer)}`);
  await press("Voltar", layer);
  await closed();
  await press("Automações", "nav");
  await wait("document.querySelector('.card .toggle')?.disabled && /só pode acompanhar/.test(document.querySelector('.screen').textContent)");
  await evaluate("document.querySelector('.card .open').click()");
  await wait(`document.querySelector('.detail-layer fieldset')?.disabled && !${button("Rodar agora", layer)} && !${button("Excluir", layer)}`);
  await evaluate("history.back()");
  await closed();

  // Two computers: each with its own things, and commands that go to the one on screen.
  await evaluate("window.__client.monitoredComputerIds = ['casa', 'trabalho']");
  await press("Trabalho", ".computers");
  await wait("/Nenhuma automação ainda/.test(document.querySelector('.screen').textContent)");
  assert.equal((await sent("list_automations")).at(-1).computerId, "trabalho");
  await screenshot("empty");
  await press("Casa", ".computers");
  await wait("document.querySelectorAll('.card .open').length === 3");

  await evaluate("window.__client.appearance = { ...window.__client.appearance, mode: 'light' }");
  await screenshot("automations-light");
  await evaluate("window.__client.appearance = { ...window.__client.appearance, mode: 'dark' }");

  // An older Lume on the computer, and one that is off.
  await evaluate("window.__features('conversation_paging')");
  await wait("/Atualize o Lume no computador/.test(document.querySelector('.screen').textContent)");
  await evaluate("window.__features('automations', 'notes'); window.__client.computerStatuses = { ...window.__client.computerStatuses, trabalho: { status: 'offline', transport: null, label: '' } }");
  await press("Notas", "nav");
  await press("Trabalho", ".computers");
  await wait("/O computador está desconectado/.test(document.querySelector('.screen').textContent)");
});
console.log("Mobile automations and notes: ok");
