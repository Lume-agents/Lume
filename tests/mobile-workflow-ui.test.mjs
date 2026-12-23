// Browser test of the phone's workflows, in the real app: build one, change its order, roles and handoffs, then run it.
// Only the start-up and the commands that reach the computer are replaced. Set LUME_TEST_BROWSER for Chromium.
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
  // A page served without https has no randomUUID.
  Object.defineProperty(crypto, "randomUUID", { value: undefined });
  const chat = (id, name, agent, agentLabel, change) => ({
    id: `${agent}:${id}`, agent, agentLabel, project: "loja", sessionName: name, title: name, source: "desktop", controlOrigin: "lume", status: "completed", statusLabel: "Completed",
    startedAt: "", updatedAt: now - Number(id) * 1000, nativeSessionId: id, workingDirectory: "/home/ana/loja", permissionProfile: {}, results: [], activities: [], activityTotal: 0, workSummary: { tasks: [] },
    capabilities: { canPrompt: true, promptDeliveries: ["new_turn"] }, ...change,
  });
  let state = window.__state = {
    sessions: [
      chat("1", "Planejar o checkout", "claude_code", "Claude Code"), chat("2", "Checkout com Pix", "codex", "Codex"), chat("3", "Revisão geral", "claude_code", "Claude Code"),
      chat("4", "Testes de compra", "opencode", "OpenCode"), chat("5", "No terminal", "codex", "Codex", { controlOrigin: "external", capabilities: { canPrompt: false, promptDeliveries: [] } }),
    ],
    groups: [], history: [],
  };
  const push = window.__push = () => {
    window.__client.snapshot = structuredClone({ protocolVersion: 1, desktopVersion: "", generatedAt: Date.now(), features: [], sessions: state.sessions, workflowGroups: state.groups, workflowHistory: state.history });
  };
  const runOf = (id) => state.history.find((item) => item.run.workflowId === id).run;
  const change = window.__change = (id, patch, steps = []) => {
    const run = runOf(id);
    Object.assign(run, patch, { updatedAt: Math.max(Date.now(), run.updatedAt + 1) });
    for (const [index, step] of steps.entries()) if (step) Object.assign(run.steps[index], step);
    push();
    return run;
  };
  const role = (name) => ({ instruction: `Instrução: ${name}`, expectedInput: `Recebe: ${name}`, producedOutput: `Entrega: ${name}`, completionCondition: `Termina: ${name}` });
  const settings = { model: "opus", reasoningEffort: "high", models: [{ model: "opus", displayName: "Opus", description: "", isDefault: true, defaultReasoningEffort: "high", supportedReasoningEfforts: ["low", "high", "max"].map((value) => ({ value, description: "" })) }] };
  window.__sent = [];
  window.__failures = {};
  const answers = {
    get_workflow_role_contract: ({ role: name }) => role(name),
    save_workflow_group: ({ group }) => { state.groups = [...state.groups.filter((item) => item.id !== group.id), group]; push(); return group; },
    delete_workflow_group: ({ workflowId }) => { state.groups = state.groups.filter((item) => item.id !== workflowId); push(); return null; },
    preview_workflow_context: () => ({ estimatedTokens: 1234, redactions: [{ kind: "token", summary: "token oculto", count: 1 }], markdown: "# Objetivo\n\nPôr o Pix no checkout" }),
    start_workflow: ({ workflowId, objective }) => {
      const group = state.groups.find((item) => item.id === workflowId);
      const run = {
        id: `run-${state.history.length}`, workflowId, objective, status: "running", currentStepId: group.steps[0].id, handoffApproved: false, recovering: false, transitionCount: 0, createdAt: Date.now() - 65_000, updatedAt: Date.now(),
        steps: group.steps.map((step, index) => ({ stepId: step.id, status: index ? "pending" : "running", attempt: 1, startedAt: index ? undefined : Date.now() - 65_000 })),
      };
      state.history = [{ run, group, events: [], steps: [] }, ...state.history.filter((item) => item.run.workflowId !== workflowId)];
      push();
      return run;
    },
    approve_workflow_handoff: ({ workflowId }) => change(workflowId, { status: "running", pendingConnectionId: undefined }, [null, { status: "running", startedAt: Date.now() }]),
    answer_workflow_question: ({ workflowId }) => change(workflowId, { status: "running", question: undefined }, [null, { status: "running" }]),
    pause_workflow: ({ workflowId }) => change(workflowId, { status: "paused" }),
    resume_workflow: ({ workflowId }) => change(workflowId, { status: "running" }),
    retry_workflow_step: ({ workflowId }) => change(workflowId, { status: "running", error: undefined }, [null, { status: "running", error: undefined }]),
    skip_workflow_step: ({ workflowId }) => change(workflowId, { status: "running" }),
    cancel_workflow: ({ workflowId }) => change(workflowId, { status: "cancelled" }),
    get_model_settings: () => settings,
  };
  window.__command = async (command) => {
    window.__sent.push(JSON.parse(JSON.stringify(command)));
    await new Promise((resolve) => setTimeout(resolve, 50));
    if (window.__failures[command.type]) throw new Error(window.__failures[command.type]);
    const answer = answers[command.type];
    return { ok: true, data: answer ? structuredClone(answer(JSON.parse(JSON.stringify(command))) ?? null) : [] };
  };
  window.__connect = (client) => {
    client.device = { id: "1", scopes: ["monitor", "prompt"] };
    client.connection = { state: "online", label: "" };
    client.phase = "app";
    push();
  };
}

await onMobilePage({ name: "workflow", harness, fixture }, async ({ call, evaluate, wait, delay, screenshot }) => {
  const text = (selector) => evaluate(`(document.querySelector(${JSON.stringify(selector)})?.innerText ?? "").replace(/\\s+/g, " ").trim()`);
  const button = (label, scope = ".mobile-app") => `[...document.querySelectorAll(${JSON.stringify(scope)} + " button")].filter((item) => !item.closest("[inert]")).find((item) => (item.getAttribute("aria-label") ?? item.textContent).replace(/\\s+/g, " ").trim().startsWith(${JSON.stringify(label)}))`;
  const press = async (label, scope) => { await wait(`Boolean(${button(label, scope)}) && !${button(label, scope)}.disabled`); await evaluate(`${button(label, scope)}.click()`); };
  const fill = (selector, value) => evaluate(`(() => { const input = document.querySelector(${JSON.stringify(selector)}); input.value = ${JSON.stringify(value)}; input.dispatchEvent(new Event("input", { bubbles: true })); })()`);
  const saved = () => evaluate("window.__state.groups[0]");
  const route = () => evaluate("[...document.querySelectorAll('[data-step]')].map((item) => item.dataset.step.replace('step-', '')).join(' ')");
  const roles = () => evaluate("[...document.querySelectorAll('[data-step] .line strong')].map((item) => item.textContent)");
  const sheet = ".sheet";
  const noSheet = () => wait("!document.querySelector('.sheet')");
  /** Everything to touch is big enough, inside the screen and with its text whole. */
  const fits = async (where, scope) => {
    await delay(340);
    const found = await evaluate(`(() => {
      const problems = [];
      for (const item of document.querySelectorAll(${JSON.stringify(scope)} + " :is(button, input, textarea)")) {
        const box = item.getBoundingClientRect();
        if (!box.width || item.closest(".timeline")) continue; // a chart, not controls
        const name = item.getAttribute("aria-label") ?? item.textContent.trim().slice(0, 40);
        if (box.height < 43.5 || box.width < 43.5) problems.push([name, "small", Math.round(box.width), Math.round(box.height)]);
        if (box.left < -1 || box.right > innerWidth + 1) problems.push([name, "off screen", Math.round(box.left), Math.round(box.right)]);
        if (item.scrollWidth > item.clientWidth + 1) problems.push([name, "cut", item.scrollWidth, item.clientWidth]);
      }
      return problems;
    })()`);
    assert.deepEqual(found, [], where);
  };

  // ------------------------------------------------------------------ a new one, from the empty screen
  await press("Workflows", "nav");
  await wait("document.querySelector('.empty')");
  await screenshot("1-empty-list");
  await press("Criar workflow");
  await wait("document.querySelector('.editor .empty')");
  await fits("the empty workflow", ".editor");
  await screenshot("2-empty");
  await press("Escolher chats");
  await wait("document.querySelectorAll('.chats button').length === 5");
  assert.equal(await evaluate("[...document.querySelectorAll('.chats button')].at(-1).disabled && /Assuma o controle/.test([...document.querySelectorAll('.chats button')].at(-1).innerText)"), true, "a chat Lume does not control says how to use it, at the end");
  for (const name of ["Planejar o checkout", "Revisão geral", "Checkout com Pix"]) await press(name, ".chats");
  assert.deepEqual(await evaluate("[...document.querySelectorAll('.chats button')].map((item) => item.querySelector('i')?.textContent ?? '-')"), ["1", "3", "2", "", "-"], "numbered as tapped");
  await fits("the chats", sheet);
  await screenshot("3-chats");
  await press("Adicionar 3 etapas");
  await wait("document.querySelectorAll('[data-step]').length === 3");
  await noSheet();
  assert.equal(await route(), "1 3 2");
  assert.deepEqual(await roles(), ["Planejador", "Implementador", "Revisor"]);
  await wait("window.__state.groups[0]?.connections.length === 2");
  assert.equal((await saved()).steps[0].instruction, "Instrução: planner");
  await fits("the workflow", ".editor");
  await screenshot("4-route");

  // ------------------------------------------------------------------ order: by the grip, with a finger, and by the keyboard
  const grip = (index) => evaluate(`(() => { const box = document.querySelectorAll('.grip')[${index}].getBoundingClientRect(); return { x: box.x + box.width / 2, y: box.y + box.height / 2 }; })()`);
  const [from, to] = [await grip(2), await grip(1)];
  const touch = (type, y) => call("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x: from.x, y }] });
  await touch("touchStart", from.y);
  for (let step = 1; step <= 6; step += 1) { await touch("touchMove", from.y + ((to.y - from.y) * step) / 6); await delay(30); }
  await delay(260);
  assert.equal(await evaluate("document.querySelector('.card.held')?.dataset.step"), "step-2", "the card follows the finger");
  await screenshot("5-moving");
  await touch("touchEnd");
  await wait("document.querySelectorAll('[data-step]')[1].dataset.step === 'step-2'");
  assert.equal(await route(), "1 2 3");
  await wait("window.__state.groups[0].steps.map((step) => step.sessionNativeId).join() === '1,2,3'");
  assert.deepEqual((await saved()).connections.map((item) => `${item.fromStepId}>${item.toStepId}`), ["step-1>step-2", "step-2>step-3"], "still one sequence");
  await evaluate("document.querySelectorAll('.grip')[2].dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }))");
  await wait("document.querySelectorAll('[data-step]')[1].dataset.step === 'step-3'");
  await evaluate("document.querySelectorAll('.grip')[1].dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }))");
  await wait("document.querySelectorAll('[data-step]')[1].dataset.step === 'step-2'");

  // ------------------------------------------------------------------ a step
  await evaluate("document.querySelectorAll('[data-step] .open')[1].click()");
  await wait("document.querySelector('.roles')");
  await fits("a step", sheet);
  await screenshot("6-step");
  await press("Implementador", ".roles");
  await wait("document.querySelector('.roles .on')?.textContent.trim() === 'Implementador'");
  await press("Instruções do papel", sheet);
  await wait("document.querySelector('.told textarea')?.value === 'Instrução: implementer'");
  await fill(".told textarea", "Só o Pix");
  await press("Personalizado", ".roles");
  await wait("document.querySelector('.sheet .field input')");
  await fill(".sheet .field input", "Mão na massa");
  await wait("window.__state.groups[0].steps[1].customRoleLabel === 'Mão na massa'");
  assert.deepEqual(await evaluate("(({ instruction, producedOutput }) => [instruction, producedOutput])(window.__state.groups[0].steps[1])"), ["Só o Pix", "Entrega: custom"], "a new role keeps only what the person wrote");
  await press("Modelo e esforço", sheet);
  await wait("document.querySelectorAll('.sheet').length === 2 && document.querySelector('.models button')");
  await delay(340);
  await screenshot("7-model");
  await evaluate("[...document.querySelectorAll('.sheet')].at(-1).querySelector('header button').click()");
  await wait("document.querySelectorAll('.sheet').length === 1");
  await press("Usar outro chat", sheet);
  await wait("document.querySelector('.chats')");
  await press("Testes de compra", ".chats");
  await wait("window.__state.groups[0].steps[1].sessionNativeId === '4'");
  await wait("document.querySelectorAll('.sheet').length === 1");
  assert.equal(await text(".sheet header strong"), "Mão na massa", "the step stays open, now with the other chat");
  assert.match(await text(".sheet header small"), /Testes de compra/);
  await press("Fechar", sheet);
  await noSheet();

  // ------------------------------------------------------------------ a handoff
  assert.match(await text(".handoff"), /Pede seu OK · resposta, arquivos e testes/);
  await evaluate("document.querySelectorAll('.handoff')[1].click()");
  await wait("document.querySelector('.ways')");
  await press("Seguir sozinho", sheet);
  await press("Mudanças no código", sheet);
  await wait("window.__state.groups[0].connections[1].contextSelection.diffs");
  assert.deepEqual(await evaluate("(({ requiresApproval, advanceMode, contextPolicy }) => [requiresApproval, advanceMode, contextPolicy])(window.__state.groups[0].connections[1])"), [false, "automatic", "custom"]);
  await press("Arquivos alterados", sheet);
  await wait("!window.__state.groups[0].connections[1].contextSelection.files");
  assert.equal(await evaluate("window.__state.groups[0].connections[1].contextSelection.diffs"), false, "no diffs without their files");
  await fits("a handoff", sheet);
  await screenshot("8-handoff");
  await press("Ver exatamente", sheet);
  assert.match(await text(".preview"), /Primeiro escreva/);
  await press("Colocar uma etapa no meio", sheet);
  await wait("document.querySelector('.chats')");
  await press("Checkout com Pix", ".chats");
  await wait("document.querySelectorAll('[data-step]').length === 4");
  await noSheet();
  assert.equal(await route(), "1 4 2 3");
  assert.deepEqual(await evaluate("[...document.querySelectorAll('.handoff b')].map((item) => item.textContent)"), ["Pede seu OK", "Segue sozinho", "Segue sozinho"]);

  // ------------------------------------------------------------------ removing asks twice
  await evaluate("document.querySelectorAll('[data-step] .open')[2].click()");
  await press("Remover esta etapa", sheet);
  assert.equal(await route(), "1 4 2 3");
  await press("Toque de novo", sheet);
  await wait("window.__state.groups[0].steps.length === 3 && window.__state.groups[0].connections.length === 2");
  await noSheet();

  // ------------------------------------------------------------------ one out of order, as the computer's board can leave it
  await evaluate("window.__state.groups[0].connections.pop(); window.__push()");
  await wait("document.querySelector('.problem')");
  assert.match(await text(".problem"), /não estão em uma sequência.*Ligar em sequência/);
  assert.match(await text(".handoff.broken"), /Sem ligação/);
  await fits("steps not connected", ".editor");
  await press("Estas etapas", ".dock");
  await wait("window.__state.groups[0].connections.length === 2 && !document.querySelector('.problem')");

  // ------------------------------------------------------------------ the run
  assert.equal(await evaluate(`${button("Executar", ".dock")}.disabled`), true, "nothing to ask yet");
  await fill(".dock textarea", "Pôr o Pix no checkout");
  await evaluate("window.__failures.start_workflow = 'O computador está ocupado'");
  await press("Executar", ".dock");
  await wait("/ocupado/.test(document.body.innerText)");
  await evaluate("window.__failures = {}");
  await press("Executar", ".dock");
  await wait("document.querySelector('.dock .track')");
  assert.equal(await evaluate("/ocupado/.test(document.body.innerText)"), false, "the old error is gone");
  assert.equal(await evaluate("window.__sent.findLast((item) => item.type === 'start_workflow').objective"), "Pôr o Pix no checkout");
  assert.match(await text(".dock"), /Trabalhando 1m/);
  assert.equal(await evaluate("document.querySelectorAll('.grip, .add').length"), 0, "nothing moves while it runs");
  const id = (await saved()).id;
  await evaluate(`Object.assign(window.__state.sessions[0], { status: "running", activities: [{ id: "a", kind: "message", title: "", detail: "Vou **olhar** o carrinho primeiro.", files: [], status: "completed", createdAt: Date.now() }], activityTotal: 1 }); window.__push()`);
  await wait("document.querySelector('.now')");
  assert.equal(await text(".now"), "Vou olhar o carrinho primeiro.");
  await fits("a run", ".editor");
  await screenshot("9-running");
  await evaluate("window.__state.sessions[0].pendingPermission = { id: 'p', summary: 'npm test' }; window.__push()");
  await press("Aprovar no chat");
  await wait("document.querySelector('.chat-layer')");
  await evaluate("history.back()");
  await wait("!document.querySelector('.chat-layer')");
  await evaluate("delete window.__state.sessions[0].pendingPermission; window.__push()");
  assert.equal(await evaluate("Boolean(document.querySelector('.editor'))"), true, "back from the chat to the workflow");

  const between = (await saved()).connections[0].id;
  await evaluate(`window.__state.sessions[0].status = "completed"; window.__change(${JSON.stringify(id)}, { status: "waiting_for_approval", pendingConnectionId: ${JSON.stringify(between)} }, [{ status: "completed", completedAt: Date.now() }])`);
  await wait("document.querySelector('.handoff.waiting')");
  assert.match(await text(".dock .go"), /Aprovar e passar para: Mão na massa/);
  await fits("waiting for approval", ".editor");
  await screenshot("10-approval");
  await press("Voltar", ".editor");
  await wait("!document.querySelector('.editor')");
  assert.match(await text(".card"), /Pôr o Pix no checkout.*Esperando sua aprovação · 1 de 3.*Aprovar e seguir/);
  await fits("the list", ".tab-view");
  await screenshot("11-list");
  await press("Aprovar e seguir", ".card");
  await wait("/Trabalhando/.test(document.querySelector('.card').innerText)");
  await evaluate("document.querySelector('.card .open').click()");
  await wait("document.querySelector('.editor')");

  await evaluate(`window.__change(${JSON.stringify(id)}, { status: "waiting_for_user", question: { originStepId: "step-4", stepId: "step-4", route: "to_user", text: "O Pix aceita parcelamento?", createdAt: 0 } }, [null, { status: "waiting" }])`);
  await wait("document.querySelector('.question')");
  await fits("a question", ".editor");
  await screenshot("12-question");
  await fill(".question textarea", "Não, só à vista");
  await press("Responder", ".question");
  await wait("!document.querySelector('.question')");
  assert.equal(await evaluate("window.__sent.findLast((item) => item.type === 'answer_workflow_question').answer"), "Não, só à vista");

  await press("Pausar", ".dock");
  await press("Retomar", ".dock");
  await wait("/Trabalhando/.test(document.querySelector('.dock').innerText)");
  await evaluate(`window.__change(${JSON.stringify(id)}, { status: "failed", error: "O agente parou no meio" }, [null, { status: "failed", error: "O agente parou no meio" }])`);
  await wait("document.querySelector('.dock .error')");
  await fits("a failure", ".editor");
  await screenshot("13-failed");
  await press("Tentar esta etapa de novo", ".dock");
  await wait("!document.querySelector('.dock .error')");
  await press("Parar", ".dock");
  assert.equal(await evaluate("window.__sent.some((item) => item.type === 'cancel_workflow')"), false, "one tap does not stop it");
  await press("Toque de novo", ".dock");
  await wait("/Interrompido/.test(document.querySelector('.dock').innerText) && document.querySelector('.add')");
  assert.equal(await evaluate("document.querySelectorAll('.state-running').length"), 0, "no step seems to work after it stopped");
  await press("Linha do tempo", ".editor");
  await delay(400);
  await evaluate("document.querySelector('.editor .scroll').scrollTo(0, 1e6)");
  await screenshot("14-timeline");

  // ------------------------------------------------------------------ a closed chat, a save that fails
  await evaluate("window.__state.sessions = window.__state.sessions.filter((item) => item.nativeSessionId !== '4'); window.__push()");
  await wait("/fechado/.test(document.querySelector('.problem')?.innerText ?? '')");
  await press("O chat", ".dock");
  await wait("document.querySelector('.sheet')");
  await evaluate("window.__failures.save_workflow_group = 'Sem espaço'");
  await press("Escolher outro chat", sheet);
  await wait("document.querySelector('.chats')");
  await press("Checkout com Pix", ".chats");
  await wait("/Não salvo/.test(document.querySelector('.editor .top').innerText)");
  await evaluate("window.__failures = {}");
  await press("Fechar", sheet);
  await noSheet();
  assert.equal(await route(), "1 2 3", "the change is still on screen");
  await press("Não salvo", ".editor");
  await wait("window.__state.groups[0].steps[1].sessionNativeId === '2' && !/Não salvo/.test(document.querySelector('.editor .top').innerText)");

  // ------------------------------------------------------------------ small screen, light look, name, delete
  await call("Emulation.setDeviceMetricsOverride", { width: 320, height: 568, deviceScaleFactor: 2, mobile: true });
  await evaluate("window.__client.appearance = { ...window.__client.appearance, mode: 'light' }");
  await fits("on a small screen", ".editor");
  await screenshot("15-small-light");
  await evaluate("document.querySelector('[data-step] .open').click()");
  await wait("document.querySelector('.roles')");
  await fits("a step on a small screen", sheet);
  await press("Fechar", sheet);
  await noSheet();
  await evaluate("document.querySelector('.handoff').click()");
  await wait("document.querySelector('.ways')");
  await fits("a handoff on a small screen", sheet);
  await press("Fechar", sheet);
  await noSheet();
  await press("Opções do workflow", ".editor");
  await wait("document.querySelector('.sheet input')");
  await fill(".sheet input", "Entrega do Pix");
  await wait("document.querySelector('.editor .heading strong').textContent === 'Entrega do Pix'");
  await fits("the options", sheet);
  await screenshot("16-options");
  await press("Excluir workflow", sheet);
  await press("Toque de novo", sheet);
  await wait("!document.querySelector('.editor') && document.querySelector('.tab-view .empty')");
  assert.equal(await evaluate("window.__state.groups.length"), 0);

  // ------------------------------------------------------------------ nothing is left of one that was never filled
  const before = await evaluate("window.__sent.length");
  await press("Criar workflow");
  await wait("document.querySelector('.editor .empty')");
  await press("Voltar", ".editor");
  await wait("!document.querySelector('.editor')");
  await delay(200);
  assert.equal(await evaluate("window.__sent.length"), before);

  // ------------------------------------------------------------------ a phone that only watches
  await evaluate("window.__client.device = { id: '1', scopes: ['monitor'] }");
  await wait("document.querySelector('.empty') && !document.querySelector('.empty button')");
});
console.log("Mobile workflows passed.");
