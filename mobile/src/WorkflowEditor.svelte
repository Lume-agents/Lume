<script lang="ts">
  /**
   * A workflow on the phone: its steps in a column, from the first to the last, with how each one passes its work on
   * between them. Everything is changed in sheets, and the run stays at the bottom, under the thumb.
   */
  import { onMount, untrack } from "svelte";
  import { fade, slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import type { WorkflowConnectionDefinition } from "$lib/domain";
  import { latestSpeech, stepActivity } from "$lib/boardActivity";
  import { formatAgentDuration } from "$lib/activityPresentation";
  import { connectionWaitsForApproval, routeOrder, stepVisualState } from "$lib/workflowBoard";
  import { runIsActive } from "$lib/workflowPresence";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import LumeMascot from "$lib/LumeMascot.svelte";
  import ThreadAvatar from "$lib/ThreadAvatar.svelte";
  import WorkflowRoleIcon from "$lib/WorkflowRoleIcon.svelte";
  import WorkflowTimeline from "$lib/WorkflowTimeline.svelte";
  import ModelSheet from "./ModelSheet.svelte";
  import WorkflowChatPicker from "./WorkflowChatPicker.svelte";
  import WorkflowHandoffSheet from "./WorkflowHandoffSheet.svelte";
  import WorkflowMenuSheet from "./WorkflowMenuSheet.svelte";
  import WorkflowRunDock from "./WorkflowRunDock.svelte";
  import WorkflowStepSheet from "./WorkflowStepSheet.svelte";
  import type { MobileClient } from "./client.svelte";
  import type { MobileSession } from "./multiComputer";
  import type { Workflows } from "./workflows.svelte";

  let { client, store, id: opened, onClose, onOpenChat }: {
    client: MobileClient;
    store: Workflows;
    id: string;
    onClose: () => void;
    onOpenChat: (sessionId: string) => void;
  } = $props();

  // Read once: the app forgets what was open while this still slides away.
  const id = untrack(() => opened);

  type Picking = { kind: "append" } | { kind: "insert"; connectionId: string } | { kind: "replace"; stepId: string };
  type OpenSheet = { kind: "step"; id: string } | { kind: "handoff"; id: string } | { kind: "menu" };
  let sheet = $state.raw<OpenSheet | null>(null);
  let picking = $state.raw<Picking | null>(null);
  let modelOf = $state.raw<MobileSession | null>(null);
  let timelineOpen = $state(false);

  const tr = (english: string, portuguese: string) => client.tr(english, portuguese);
  const group = $derived(store.groupOf(id));
  const run = $derived(store.runOf(id));
  const active = $derived(runIsActive(run));
  const locked = $derived(store.locked(id));
  const order = $derived(group ? routeOrder(group) : []);
  const steps = $derived(order.map((stepId) => group!.steps.find((step) => step.id === stepId)!));
  const block = $derived(group?.steps.length ? store.block(group) : null);

  // The time of a working step ticks once a second, only while there is one.
  let now = $state(Date.now());
  const ticking = $derived(Boolean(run?.steps.some((step) => step.status === "running")));
  $effect(() => {
    if (!ticking) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  onMount(() => () => { store.forgetEmpty(id); void store.save(id); });
  let left = false;
  function leave() {
    if (left) return;
    left = true;
    onClose();
  }
  // Also when it was deleted on the computer while it was open here.
  $effect(() => { if (!group) leave(); });
  function openChat(sessionId: string) {
    sheet = null;
    onOpenChat(sessionId);
  }

  /** What is being changed can go away: a step removed on the computer, a chat replaced here. */
  const openStep = $derived(sheet?.kind === "step" ? group?.steps.find((step) => step.id === (sheet as { id: string }).id) : undefined);
  const openHandoff = $derived(sheet?.kind === "handoff" ? group?.connections.find((item) => item.id === (sheet as { id: string }).id) : undefined);

  const between = (from: string, to: string | undefined) => group?.connections.find((item) => item.fromStepId === from && item.toStepId === to);
  const asks = (connection: WorkflowConnectionDefinition) => connection.requiresApproval || connection.advanceMode !== "automatic";
  function cargo(connection: WorkflowConnectionDefinition) {
    return { minimal: tr("answer only", "só a resposta"), standard: tr("answer, files and checks", "resposta, arquivos e testes"), detailed: tr("everything", "tudo"), custom: tr("chosen by you", "escolhido por você") }[connection.contextPolicy];
  }

  async function pick(chats: MobileSession[]) {
    const { kind, ...target } = picking ?? { kind: "append" as const };
    picking = null;
    if (kind === "append") await store.append(id, chats);
    else if (kind === "insert") { sheet = null; await store.insert(id, (target as { connectionId: string }).connectionId, chats[0]); }
    else { store.replaceChat(id, (target as { stepId: string }).stepId, chats[0]); sheet = { kind: "step", id: `step-${chats[0].nativeSessionId}` }; }
  }

  function repair() {
    if (block?.repair === "join") store.reorder(id, order);
    else if (block?.stepId) sheet = { kind: "step", id: block.stepId };
  }

  // ─── reordering: a card held by its grip swaps places with the others, which slide out of its way ───

  let scroller = $state<HTMLElement | null>(null);
  let drag = $state.raw<{ id: string; pointerId: number; startY: number; startScroll: number; tops: number[]; from: number; to: number; dy: number } | null>(null);
  let pointerY = 0;
  let frame = 0;

  function grab(event: PointerEvent, stepId: string) {
    if (locked || event.button !== 0 || !scroller || drag) return;
    (event.currentTarget as Element).setPointerCapture(event.pointerId);
    const tops = [...scroller.querySelectorAll<HTMLElement>("[data-step]")].map((node) => node.getBoundingClientRect().top + scroller!.scrollTop);
    const from = order.indexOf(stepId);
    pointerY = event.clientY;
    drag = { id: stepId, pointerId: event.pointerId, startY: event.clientY, startScroll: scroller.scrollTop, tops, from, to: from, dy: 0 };
    navigator.vibrate?.(8);
    frame = requestAnimationFrame(follow);
  }

  function follow() {
    if (!drag || !scroller) return;
    // Near an edge the list moves by itself.
    const box = scroller.getBoundingClientRect();
    const pull = pointerY < box.top + 70 ? pointerY - box.top - 70 : pointerY > box.bottom - 70 ? pointerY - box.bottom + 70 : 0;
    if (pull) scroller.scrollTop += pull / 9;
    const dy = pointerY - drag.startY + scroller.scrollTop - drag.startScroll;
    const top = drag.tops[drag.from] + dy;
    const to = drag.tops.reduce((best, value, index) => (Math.abs(value - top) < Math.abs(drag!.tops[best] - top) ? index : best), 0);
    if (to !== drag.to) navigator.vibrate?.(5);
    if (to !== drag.to || dy !== drag.dy) drag = { ...drag, dy, to };
    frame = requestAnimationFrame(follow);
  }

  function letGo(event: PointerEvent) {
    if (!drag || drag.pointerId !== event.pointerId) return;
    cancelAnimationFrame(frame);
    const { from, to } = drag;
    drag = null;
    if (event.type === "pointerup" && from !== to) move(from, to);
  }

  function move(from: number, to: number) {
    if (to < 0 || to >= order.length) return;
    const next = [...order];
    next.splice(to, 0, ...next.splice(from, 1));
    store.reorder(id, next);
  }

  function shiftOf(index: number): number {
    if (!drag) return 0;
    const { from, to, tops, dy } = drag;
    if (index === from) return dy;
    const place = from < to && index > from && index <= to ? index - 1 : to < from && index >= to && index < from ? index + 1 : index;
    return tops[place] - tops[index];
  }

  onMount(() => () => cancelAnimationFrame(frame));
</script>

<section class="editor">
  <header class="top">
    <button class="icon" type="button" aria-label={tr("Back", "Voltar")} onclick={leave}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m15 5-7 7 7 7" /></svg></button>
    <span class="heading">
      <strong>{store.title(id)}</strong>
      <small aria-live="polite">
        {#if store.saveFailed}<button type="button" onclick={() => void store.save(id)}>{tr("Not saved. Try again", "Não salvo. Tentar de novo")}</button>
        {:else if store.saving}{tr("Saving…", "Salvando…")}
        {:else if steps.length}{steps.length === 1 ? tr("1 step", "1 etapa") : tr(`${steps.length} steps`, `${steps.length} etapas`)}{/if}
      </small>
    </span>
    <button class="icon" type="button" aria-label={tr("Workflow options", "Opções do workflow")} onclick={() => (sheet = { kind: "menu" })}><svg viewBox="0 0 24 24" aria-hidden="true"><path class="dots" d="M5 12h.01M12 12h.01M19 12h.01" /></svg></button>
  </header>

  <div class="scroll" bind:this={scroller}>
    {#if steps.length}
      <ol class="route" class:sorting={Boolean(drag)}>
        {#each steps as step, index (step.id)}
          {@const chat = store.chatOf(step)}
          {@const state = stepVisualState(run, step.id)}
          {@const live = stepActivity(active ? chat : undefined, active || state === "completed" ? run?.steps.find((item) => item.stepId === step.id) : undefined, client.language, now)}
          {@const speech = active && state === "running" ? latestSpeech(chat, 160) : null}
          {@const handoff = between(step.id, steps[index + 1]?.id)}
          {@const waiting = handoff ? connectionWaitsForApproval(run, handoff.id) : false}
          <li class="role-{step.role} state-{state}" in:fade={{ duration: 200 }}>
            <div class="card" class:held={drag?.id === step.id} class:wrong={!chat || block?.stepId === step.id} data-step={step.id} style:translate={shiftOf(index) ? `0 ${shiftOf(index)}px` : undefined}>
              <button class="open" type="button" onclick={() => (sheet = { kind: "step", id: step.id })}>
                <span class="disc"><WorkflowRoleIcon role={step.role} /><b>{index + 1}</b></span>
                <span class="copy">
                  <span class="line"><strong>{store.roleLabel(step)}</strong><em>{[store.stepLabel(run, step), live.elapsed].filter(Boolean).join(" · ")}</em></span>
                  <span class="chat"><ThreadAvatar seed={step.sessionNativeId} label="" size={20} /><span>{store.chatName(step)}</span>{#if chat}<BrandIcon name={chat.agent} size={13} />{/if}</span>
                  {#if speech || live.line}<span class="now">{speech ?? live.line}</span>{/if}
                </span>
              </button>
              {#if live.attention && chat}
                <button class="attention" type="button" onclick={() => openChat(chat.id)}><LumeIcon name="warning" size={15} />{live.attention.kind === "permission" ? tr("Approve in the chat", "Aprovar no chat") : tr("Answer in the chat", "Responder no chat")}</button>
              {/if}
              {#if live.progress}<span class="progress" role="progressbar" aria-valuemin={0} aria-valuemax={live.progress.total} aria-valuenow={live.progress.done} aria-label={tr("Plan", "Plano")}><i style:width={`${(live.progress.done / live.progress.total) * 100}%`}></i></span>{/if}
              {#if !locked && steps.length > 1}
                <button class="grip" type="button" aria-label={tr(`Move ${store.roleLabel(step)}`, `Mover ${store.roleLabel(step)}`)} title={tr("Drag to change the order", "Arraste para mudar a ordem")}
                  onpointerdown={(event) => grab(event, step.id)} onpointermove={(event) => { if (drag?.pointerId === event.pointerId) pointerY = event.clientY; }} onpointerup={letGo} onpointercancel={letGo}
                  onkeydown={(event) => { const by = event.key === "ArrowUp" ? -1 : event.key === "ArrowDown" ? 1 : 0; if (by) { event.preventDefault(); move(index, index + by); } }}><LumeIcon name="grip" size={18} /></button>
              {/if}
            </div>
            {#if handoff}
              <button class="handoff" class:waiting type="button" onclick={() => (sheet = { kind: "handoff", id: handoff.id })}>
                <i aria-hidden="true"></i>
                <span class="pass">
                  <LumeIcon name={asks(handoff) ? "shield" : "arrow-down"} size={14} />
                  <span><b>{waiting ? tr("Waiting for your OK", "Esperando seu OK") : asks(handoff) ? tr("Asks for your OK", "Pede seu OK") : tr("Goes on by itself", "Segue sozinho")}</b>{#if !waiting}{` · ${cargo(handoff)}`}{/if}</span>
                </span>
              </button>
            {:else if index < steps.length - 1}
              <span class="handoff broken"><i aria-hidden="true"></i><span class="pass">{tr("Not connected", "Sem ligação")}</span></span>
            {/if}
          </li>
        {/each}
      </ol>
      {#if !locked}
        <button class="add" type="button" onclick={() => (picking = { kind: "append" })}><span><LumeIcon name="plus" size={18} /></span>{tr("Add a step", "Adicionar etapa")}</button>
      {/if}
      {#if run && group}
        <button class="more" class:open={timelineOpen} type="button" aria-expanded={timelineOpen} onclick={() => (timelineOpen = !timelineOpen)}><LumeIcon name="clock" size={16} /><span>{tr("Timeline", "Linha do tempo")}</span><small>{formatAgentDuration(Math.max(0, (active ? now : run.updatedAt) - run.createdAt))}</small><LumeIcon name="chevron-down" size={16} /></button>
        {#if timelineOpen}
          <div class="timeline" transition:slide={{ duration: 220, easing: cubicOut }}>
            <WorkflowTimeline {run} steps={group.steps} {order} connections={group.connections} language={client.language}
              activitiesFor={(step) => store.chatOf(step)?.activities ?? []}
              labelFor={(step) => ({ title: store.roleLabel(step), subtitle: store.chatName(step), agent: store.chatOf(step)?.agentLabel })}
              onOpenStep={(step) => { const chat = store.chatOf(step); if (chat) openChat(chat.id); }} />
          </div>
        {/if}
      {/if}
    {:else}
      <div class="empty" in:fade={{ duration: 200 }}>
        <LumeMascot status="idle" size={64} />
        <strong>{tr("Who works first?", "Quem trabalha primeiro?")}</strong>
        <p>{tr("Choose the chats in the order they should work. Each one starts with what the one before it did.", "Escolha os chats na ordem em que devem trabalhar. Cada um começa com o que o anterior fez.")}</p>
        {#if store.canEdit}
          <button type="button" onclick={() => (picking = { kind: "append" })}><LumeIcon name="plus" size={17} />{tr("Choose chats", "Escolher chats")}</button>
        {:else}<small>{tr("Prompts are off for this phone, so it can only watch.", "Os prompts estão desligados para este celular, então ele só acompanha.")}</small>{/if}
      </div>
    {/if}
  </div>

  {#if group && steps.length}
    <WorkflowRunDock {client} {store} {group} {run} {steps} {block} {now} onRepair={repair} />
  {/if}
</section>

{#if sheet?.kind === "menu"}
  <WorkflowMenuSheet {client} {store} {id} canDelete={!locked} onClose={() => (sheet = null)} onDeleted={() => { sheet = null; leave(); }} />
{:else if openStep && group}
  <WorkflowStepSheet {client} {store} {group} step={openStep} {run} {locked} {now} onClose={() => (sheet = null)} onOpenChat={openChat}
    onReplace={() => (picking = { kind: "replace", stepId: openStep.id })} onModel={(session) => (modelOf = session)} />
{:else if openHandoff && group}
  <WorkflowHandoffSheet {client} {store} {group} connection={openHandoff} {run} {locked} onClose={() => (sheet = null)} onInsert={() => (picking = { kind: "insert", connectionId: openHandoff.id })} />
{/if}
{#if modelOf}
  <ModelSheet {client} session={modelOf} lockedNote={active ? tr("The workflow is running. Wait for it or stop it to change the model.", "O workflow está em execução. Espere terminar ou pare para mudar o modelo.") : ""} onClose={() => (modelOf = null)} />
{/if}
{#if picking && group}
  <WorkflowChatPicker {client} {store} {group} several={picking.kind === "append"}
    title={picking.kind === "append" ? tr("Add steps", "Adicionar etapas") : picking.kind === "insert" ? tr("Who comes in between?", "Quem entra no meio?") : tr("Who takes this step?", "Quem assume esta etapa?")}
    onPick={(chats) => void pick(chats)} onClose={() => (picking = null)} />
{/if}

<style>
  .editor { --role-planner: #6aa0d6; --role-implementer: #56bd8a; --role-reviewer: #dba653; --role-tester: #a583d8; --role-researcher: #58b6c5; --role-custom: #93a39b; height: 100%; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr) auto; }
  .top { min-height: calc(var(--safe-top) + 58px); padding: calc(var(--safe-top) + 7px) 6px 7px; display: flex; align-items: center; gap: 4px; border-bottom: 1px solid var(--workspace-line); }
  .icon { width: 44px; height: 44px; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 13px; color: var(--workspace-strong); background: transparent; }
  .icon svg { width: 24px; height: 24px; fill: none; stroke: currentColor; stroke-width: 2.2; stroke-linecap: round; stroke-linejoin: round; }
  .icon .dots { stroke-width: 3.4; }
  .heading { min-width: 0; flex: 1; display: grid; gap: 1px; }
  .heading strong { overflow: hidden; color: var(--workspace-strong); font-size: 17px; font-weight: 740; text-overflow: ellipsis; white-space: nowrap; }
  .heading small { color: var(--workspace-muted); font-size: 12.5px; }
  .heading small button { margin: -8px; padding: 8px; border: 0; color: #d76e66; background: transparent; font-weight: 700; }
  .scroll { min-height: 0; padding: 16px 14px 24px; overflow-y: auto; overscroll-behavior: contain; }

  .route { margin: 0; padding: 0; list-style: none; }
  li { --role: var(--role-custom); display: grid; grid-template-columns: minmax(0, 1fr); }
  .role-planner { --role: var(--role-planner); }
  .role-implementer { --role: var(--role-implementer); }
  .role-reviewer { --role: var(--role-reviewer); }
  .role-tester { --role: var(--role-tester); }
  .role-researcher { --role: var(--role-researcher); }

  .card { position: relative; overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 20px; background: var(--mobile-card); }
  .sorting .card { transition: translate 220ms var(--ease-ios), scale 160ms ease, box-shadow 160ms ease; }
  .card.held { z-index: 3; border-color: color-mix(in srgb, var(--role) 55%, var(--workspace-line)); background: var(--workspace-raised); box-shadow: 0 16px 34px rgba(0, 0, 0, .34); scale: 1.02; transition: scale 160ms ease, box-shadow 160ms ease; }
  .open { width: 100%; min-height: 76px; padding: 13px 56px 13px 13px; display: flex; align-items: center; gap: 13px; border: 0; color: inherit; background: transparent; text-align: left; }
  .open:last-child { padding-right: 14px; }
  :global(.mobile-app) .open:not(:disabled):active { transform: none; }
  .disc { position: relative; width: 46px; height: 46px; display: grid; place-items: center; align-self: flex-start; flex: 0 0 auto; border-radius: 15px; color: var(--role); background: color-mix(in srgb, var(--role) 16%, transparent); }
  .disc :global(.workflow-role-icon) { width: 23px; height: 23px; }
  .disc b { position: absolute; right: -4px; bottom: -4px; min-width: 19px; height: 19px; padding: 0 4px; display: grid; place-items: center; border: 2px solid var(--workspace-raised); border-radius: 999px; color: var(--workspace-raised); background: var(--role); font-size: 11px; font-weight: 800; line-height: 1; }
  .copy { min-width: 0; flex: 1; display: grid; gap: 5px; }
  .line { display: flex; align-items: baseline; gap: 8px; }
  .line strong { overflow: hidden; color: var(--workspace-strong); font-size: 16px; font-weight: 720; text-overflow: ellipsis; white-space: nowrap; }
  .line em { flex: 0 0 auto; color: var(--workspace-muted); font-size: 12.5px; font-style: normal; font-variant-numeric: tabular-nums; }
  .chat { min-width: 0; display: flex; align-items: center; gap: 7px; color: var(--workspace-muted); font-size: 13.5px; }
  .chat > span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chat :global(svg) { flex: 0 0 auto; }
  .now { display: -webkit-box; overflow: hidden; color: var(--workspace-text); font-size: 13px; line-height: 1.4; overflow-wrap: anywhere; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .grip { position: absolute; top: 50%; right: 4px; width: 48px; height: 56px; margin-top: -28px; display: grid; place-items: center; border: 0; color: var(--workspace-faint); background: transparent; touch-action: none; }
  .attention { width: calc(100% - 26px); min-height: 44px; margin: 0 13px 13px; display: flex; align-items: center; justify-content: center; gap: 8px; border: 0; border-radius: 13px; color: #1e1503; background: #e3ae5b; font-size: 14px; font-weight: 720; }
  .progress { position: absolute; right: 0; bottom: 0; left: 0; height: 3px; background: color-mix(in srgb, var(--role) 18%, transparent); }
  .progress i { height: 100%; display: block; background: var(--role); transition: width 300ms ease; }

  .state-running .card { border-color: color-mix(in srgb, var(--role) 60%, var(--workspace-line)); box-shadow: 0 0 0 3px color-mix(in srgb, var(--role) 16%, transparent); }
  .state-running .line em { color: var(--role); font-weight: 700; }
  .state-running .disc::after { position: absolute; inset: -3px; border: 2px solid var(--role); border-radius: 18px; content: ""; animation: working 1.5s ease-out infinite; }
  .state-completed .line em { color: #57b380; }
  .state-failed .card, .card.wrong { border-color: color-mix(in srgb, #d0645c 55%, var(--workspace-line)); }
  .state-failed .line em, .card.wrong .line em { color: #d76e66; }
  .state-waiting .card { border-color: color-mix(in srgb, #d39a4c 60%, var(--workspace-line)); }
  .state-waiting .line em { color: #d39a4c; }
  .state-skipped .card { opacity: .62; }

  .handoff { width: 100%; min-height: 52px; padding: 0 0 0 35px; display: flex; align-items: center; gap: 14px; border: 0; color: var(--workspace-muted); background: transparent; font-size: 12.5px; text-align: left; }
  .handoff > i { width: 2px; align-self: stretch; flex: 0 0 auto; border-radius: 2px; background: color-mix(in srgb, var(--role) 48%, var(--workspace-line)); }
  .pass { min-width: 0; min-height: 34px; padding: 5px 12px 5px 10px; display: inline-flex; align-items: center; gap: 7px; border: 1px solid var(--workspace-line); border-radius: 12px; background: var(--mobile-quiet); line-height: 1.3; }
  .pass :global(svg) { flex: 0 0 auto; }
  .pass b { color: var(--workspace-strong); font-weight: 680; }
  .handoff.waiting .pass { border-color: #d39a4c; color: #d39a4c; background: color-mix(in srgb, #d39a4c 12%, transparent); }
  .handoff.waiting .pass b { color: inherit; }
  .handoff.broken > i { background: repeating-linear-gradient(var(--workspace-muted) 0 4px, transparent 4px 9px); }
  .handoff.broken .pass { border-style: dashed; }
  .sorting .handoff { opacity: .35; }

  .add { width: 100%; min-height: 60px; margin-top: 14px; padding: 0 13px; display: flex; align-items: center; gap: 13px; border: 1.5px dashed color-mix(in srgb, var(--workspace-muted) 42%, transparent); border-radius: 20px; color: var(--workspace-strong); background: transparent; font-size: 15px; font-weight: 690; }
  .add span { width: 46px; display: grid; place-items: center; color: var(--workspace-accent); }
  .more { width: 100%; min-height: 48px; margin-top: 14px; padding: 0 12px; display: flex; align-items: center; gap: 10px; border: 0; border-radius: 14px; color: var(--workspace-muted); background: transparent; font-size: 14px; font-weight: 650; text-align: left; }
  .more span { flex: 1; }
  .more small { font-size: 12.5px; font-variant-numeric: tabular-nums; }
  .more :global(svg:last-child) { transition: transform 220ms var(--ease-ios); }
  .more.open :global(svg:last-child) { transform: rotate(180deg); }
  .timeline { padding-top: 4px; }

  .empty { margin: 9vh 12px 0; display: grid; justify-items: center; gap: 10px; color: var(--workspace-muted); text-align: center; }
  .empty strong { margin-top: 6px; color: var(--workspace-strong); font-size: 20px; font-weight: 750; }
  .empty p { max-width: 310px; margin: 0; font-size: 15px; line-height: 1.5; }
  .empty button { min-height: 52px; margin-top: 12px; padding: 0 24px; display: inline-flex; align-items: center; gap: 9px; border: 0; border-radius: 16px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 16px; font-weight: 720; }
  .empty small { font-size: 13.5px; }
  @keyframes working { from { opacity: .8; } to { opacity: 0; transform: scale(1.18); } }
  @media (prefers-reduced-motion: reduce) { .state-running .disc::after { animation: none; } .sorting .card { transition: none; } }
</style>
