<script lang="ts">
  /** The run, always at the bottom of a workflow: what to ask, then how it goes and what it waits for. */
  import { onMount, untrack } from "svelte";
  import { slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import type { WorkflowGroupDefinition, WorkflowRun, WorkflowStepDefinition } from "$lib/domain";
  import { formatAgentDuration } from "$lib/activityPresentation";
  import { stepVisualState } from "$lib/workflowBoard";
  import { runIsActive } from "$lib/workflowPresence";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import type { MobileClient } from "./client.svelte";
  import type { RunAction, RunBlock, Workflows } from "./workflows.svelte";

  let { client, store, group, run, steps, block, now, onRepair }: {
    client: MobileClient;
    store: Workflows;
    group: WorkflowGroupDefinition;
    run: WorkflowRun | null;
    /** In the order they run. */
    steps: WorkflowStepDefinition[];
    block: RunBlock | null;
    now: number;
    onRepair: () => void;
  } = $props();

  const tr = (english: string, portuguese: string) => client.tr(english, portuguese);
  const active = $derived(runIsActive(run));
  const stepOf = (id: string | undefined) => steps.find((step) => step.id === id);
  const busy = $derived(Boolean(store.acting));
  /** What moves the run forward from where it stopped. */
  const next = $derived.by((): { action: RunAction; label: string } | null => {
    if (run?.status === "waiting_for_approval") {
      const to = stepOf(group.connections.find((item) => item.id === run.pendingConnectionId)?.toStepId);
      return { action: "approve", label: to ? tr(`Approve and pass to: ${store.roleLabel(to)}`, `Aprovar e passar para: ${store.roleLabel(to)}`) : tr("Approve", "Aprovar") };
    }
    if (run?.status === "ready") return { action: "advance", label: tr("Start the next step", "Começar a próxima etapa") };
    if (run?.status === "paused") return { action: "resume", label: tr("Resume", "Retomar") };
    if (run?.status === "failed") return { action: "retry", label: tr("Try this step again", "Tentar esta etapa de novo") };
    return null;
  });

  let objective = $state(untrack(() => store.objective(group.id)));
  let answer = $state("");
  let stopping = $state(false);
  let stopTimer: ReturnType<typeof setTimeout> | undefined;
  onMount(() => () => clearTimeout(stopTimer));

  async function start() {
    const text = objective.trim();
    if (!text || block || busy) return;
    (document.activeElement as HTMLElement | null)?.blur();
    await store.act(group.id, "start", text);
  }

  async function reply() {
    const text = answer.trim();
    if (text && await store.act(group.id, "answer", text)) answer = "";
  }

  function stop() {
    clearTimeout(stopTimer);
    if (stopping) { stopping = false; void store.act(group.id, "cancel"); return; }
    stopping = true;
    stopTimer = setTimeout(() => (stopping = false), 4000);
  }
</script>

<footer class="dock" data-status={run?.status ?? "none"}>
  {#if active && run}
    <div class="state" role="status">
      <strong>{store.runLabel(run)}</strong>
      <small>{formatAgentDuration(Math.max(0, now - run.createdAt))}</small>
    </div>
    <div class="track" aria-hidden="true">{#each steps as step (step.id)}<i class={stepVisualState(run, step.id)}></i>{/each}</div>
    {#if run.error}<p class="error">{run.error}</p>{/if}
    {#if run.recovering}<p class="hint">{tr("Waiting for the agent that was working to come back.", "Esperando o agente que estava trabalhando voltar.")}</p>{/if}

    {#if run.question && run.status === "waiting_for_user"}
      {@const asker = stepOf(run.question.originStepId)}
      <section class="question">
        <strong>{asker ? tr(`Question from: ${store.roleLabel(asker)}`, `Pergunta de: ${store.roleLabel(asker)}`) : tr("A question for you", "Uma pergunta para você")}</strong>
        <p>{run.question.text}</p>
        {#if store.canEdit}
          <div class="ask">
            <textarea rows="1" maxlength="8000" bind:value={answer} aria-label={tr("Your answer", "Sua resposta")} placeholder={tr("Your answer", "Sua resposta")}></textarea>
            <button class="send" type="button" aria-label={tr("Answer", "Responder")} disabled={busy || !answer.trim()} onclick={() => void reply()}><LumeIcon name="arrow-up" size={21} strokeWidth={2.2} /></button>
          </div>
        {/if}
      </section>
    {:else}
      {#if run.question && run.question.route !== "to_user" && ["ready", "running"].includes(run.status)}
        <p class="hint">{run.question.route === "to_origin" ? tr("The first agent answered a question; the answer is on its way.", "O primeiro agente respondeu uma dúvida; a resposta está a caminho.") : tr("One agent has a question; another is answering it.", "Um agente tem uma dúvida; outro está respondendo.")}</p>
      {/if}
      <p class="asked">{run.objective}</p>
    {/if}

    {#if store.canEdit}
      {#if next}<button class="go" type="button" disabled={busy || run.recovering} onclick={() => void store.act(group.id, next.action)}>{store.acting === next.action ? tr("One moment…", "Um momento…") : next.label}</button>{/if}
      <div class="pair">
        {#if run.status === "failed"}<button type="button" disabled={busy || run.recovering} onclick={() => void store.act(group.id, "skip")}>{tr("Skip the step", "Pular a etapa")}</button>{/if}
        {#if ["running", "ready", "waiting_for_approval"].includes(run.status)}<button type="button" disabled={busy} onclick={() => void store.act(group.id, "pause")}>{tr("Pause", "Pausar")}</button>{/if}
        <button class="stop" class:sure={stopping} type="button" disabled={busy} onclick={stop}>{stopping ? tr("Tap again to stop", "Toque de novo para parar") : tr("Stop", "Parar")}</button>
      </div>
    {/if}
  {:else}
    {#if run}
      <div class="state"><strong>{store.runLabel(run)}</strong><small>{formatAgentDuration(Math.max(0, run.updatedAt - run.createdAt))}</small></div>
      {#if run.error}<p class="error">{run.error}</p>{/if}
    {/if}
    {#if store.canEdit}
      {#if block}
        <button class="problem" type="button" transition:slide={{ duration: 180, easing: cubicOut }} onclick={onRepair}><LumeIcon name="warning" size={17} /><span>{block.text}</span><b>{block.repair === "join" ? tr("Connect them", "Ligar em sequência") : tr("See", "Ver")}</b></button>
      {/if}
      <div class="ask">
        <textarea rows="1" maxlength="4000" bind:value={objective} oninput={() => store.setObjective(group.id, objective)} aria-label={tr("What they should do", "O que eles devem fazer")} placeholder={tr("What should they do?", "O que eles devem fazer?")}></textarea>
        <button class="send" type="button" aria-label={run ? tr("Run again", "Executar de novo") : tr("Run", "Executar")} disabled={busy || Boolean(block) || !objective.trim()} onclick={() => void start()}>
          {#if store.acting === "start"}<span class="spin" aria-hidden="true"></span>{:else}<LumeIcon name="play" size={20} />{/if}
        </button>
      </div>
    {:else}<p class="hint">{tr("Prompts are off for this phone, so it can only watch.", "Os prompts estão desligados para este celular, então ele só acompanha.")}</p>{/if}
  {/if}
</footer>

<style>
  .dock { --tone: var(--workspace-muted); max-height: 62vh; padding: 12px 14px calc(var(--safe-bottom) + 12px); display: grid; gap: 10px; overflow-y: auto; border-top: 1px solid var(--workspace-line); background: var(--workspace-raised); }
  .dock[data-status="running"] { --tone: #6ea6d6; }
  .dock:is([data-status="waiting_for_approval"], [data-status="waiting_for_user"], [data-status="paused"], [data-status="ready"]) { --tone: #d39a4c; }
  .dock[data-status="completed"] { --tone: #57b380; }
  .dock:is([data-status="failed"], [data-status="cancelled"]) { --tone: #d76e66; }
  .state { display: flex; align-items: baseline; justify-content: space-between; gap: 10px; }
  .state strong { color: var(--tone); font-size: 15px; font-weight: 720; }
  .state small { color: var(--workspace-muted); font-size: 13px; font-variant-numeric: tabular-nums; }
  .track { display: flex; gap: 5px; }
  .track i { height: 5px; flex: 1; border-radius: 3px; background: color-mix(in srgb, var(--workspace-muted) 24%, transparent); }
  .track :is(.completed, .skipped) { background: #57b380; }
  .track .skipped { opacity: .45; }
  .track .running { background: #6ea6d6; animation: breathe 1.4s ease-in-out infinite alternate; }
  .track .failed { background: #d76e66; }
  .track .waiting { background: #d39a4c; }
  p { margin: 0; }
  .asked { display: -webkit-box; overflow: hidden; color: var(--workspace-muted); font-size: 13.5px; line-height: 1.45; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .hint { color: var(--workspace-muted); font-size: 13.5px; line-height: 1.45; }
  .error { padding: 10px 12px; border-radius: 12px; color: #d76e66; background: color-mix(in srgb, #d0645c 11%, transparent); font-size: 13.5px; line-height: 1.4; overflow-wrap: anywhere; }
  .question { display: grid; gap: 8px; }
  .question strong { color: var(--workspace-strong); font-size: 14.5px; }
  .question p { max-height: 26vh; overflow-y: auto; color: var(--workspace-text); font-size: 15px; line-height: 1.5; overflow-wrap: anywhere; white-space: pre-wrap; }
  .problem { width: 100%; min-height: 48px; padding: 8px 13px; display: flex; align-items: center; gap: 10px; border: 0; border-radius: 14px; color: #d39a4c; background: color-mix(in srgb, #d39a4c 13%, transparent); font-size: 13.5px; line-height: 1.35; text-align: left; }
  .problem :global(svg) { flex: 0 0 auto; }
  .problem span { flex: 1; }
  .problem b { flex: 0 0 auto; font-weight: 740; }
  .ask { padding: 5px 5px 5px 15px; display: flex; align-items: flex-end; gap: 8px; border: 1px solid var(--workspace-line); border-radius: 24px; background: var(--workspace-bg); }
  .ask:focus-within { border-color: color-mix(in srgb, var(--workspace-accent) 65%, var(--workspace-line)); }
  .ask textarea { min-width: 0; min-height: 44px; max-height: 24vh; padding: 11px 0; flex: 1; border: 0; outline: 0; color: var(--workspace-strong); background: transparent; font-size: 16px; line-height: 1.4; resize: none; field-sizing: content; }
  :global(.mobile-app) .ask textarea:focus-visible { outline: 0; }
  .send { width: 44px; height: 44px; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 50%; color: var(--workspace-on-accent); background: var(--workspace-accent); }
  .send:disabled { color: var(--workspace-muted); background: var(--workspace-subtle); }
  .spin { width: 18px; height: 18px; border: 2.4px solid currentColor; border-right-color: transparent; border-radius: 50%; animation: turn .8s linear infinite; }
  .go { width: 100%; min-height: 52px; padding: 8px 16px; border: 0; border-radius: 16px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 16px; font-weight: 720; }
  .pair { display: flex; gap: 8px; }
  .pair button { min-height: 46px; padding: 0 12px; flex: 1; border: 1px solid var(--workspace-line); border-radius: 14px; color: var(--workspace-strong); background: transparent; font-size: 14.5px; font-weight: 680; }
  .pair .stop { color: #d76e66; }
  .pair .sure { border-color: transparent; color: #fff; background: #bd4f47; }
  .dock button:disabled:not(.send) { opacity: .55; }
  @keyframes breathe { to { opacity: .45; } }
  @keyframes turn { to { transform: rotate(1turn); } }
  @media (prefers-reduced-motion: reduce) { .track .running, .spin { animation: none; } }
</style>
