<script lang="ts">
  /** The computer's workflows: who takes part, how the last run went and what waits for the person. */
  import { fade } from "svelte/transition";
  import { formatAgentDuration } from "$lib/activityPresentation";
  import { routeOrder, stepVisualState } from "$lib/workflowBoard";
  import { runIsActive } from "$lib/workflowPresence";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import LumeMascot from "$lib/LumeMascot.svelte";
  import WorkflowRoleIcon from "$lib/WorkflowRoleIcon.svelte";
  import type { MobileClient } from "./client.svelte";
  import type { Workflows } from "./workflows.svelte";

  let { client, store, onOpen }: { client: MobileClient; store: Workflows; onOpen: (id: string) => void } = $props();

  const tr = (english: string, portuguese: string) => client.tr(english, portuguese);
  const items = $derived(store.list.map(({ group, run }) => ({ group, run, active: runIsActive(run), steps: routeOrder(group).map((id) => group.steps.find((step) => step.id === id)!) })));
  const showSkeleton = $derived(client.initialLoading && !items.length);
</script>

<section class="screen">
  <header class="top">
    <h1>Workflows</h1>
    {#if store.canEdit && items.length}<button class="new" type="button" onclick={() => onOpen(store.create())}><LumeIcon name="plus" size={18} strokeWidth={2.1} />{tr("New", "Novo")}</button>{/if}
  </header>
  <div class="scroll">
    {#if showSkeleton}
      <div class="list" aria-busy="true" aria-label={tr("Loading workflows", "Carregando workflows")} in:fade={{ duration: 160 }}>
        {#each ["72%", "58%", "66%"] as width (width)}
          <div class="card waiting-data"><span class="skel" style:width style:height="16px"></span><span class="skel" style:width="44%" style:height="36px"></span><span class="skel" style:width="36%" style:height="12px"></span></div>
        {/each}
      </div>
    {:else}
      <div class="list">
        {#each items as { group, run, active, steps } (group.id)}
          <article class="card" class:active data-status={run?.status ?? "none"} in:fade={{ duration: 180 }}>
            <button class="open" type="button" onclick={() => onOpen(group.id)}>
              <strong>{store.title(group.id)}</strong>
              <span class="chain" aria-label={steps.map((step) => store.roleLabel(step)).join(", ")}>
                {#each steps as step, index (step.id)}
                  {#if index}<i></i>{/if}<span class="disc state-{active ? stepVisualState(run, step.id) : 'idle'}" style:--role="var(--role-{step.role})"><WorkflowRoleIcon role={step.role} /></span>
                {/each}
              </span>
              <small>
                {#if run}
                  <b>{store.runLabel(run)}</b> · {active ? tr(`${run.steps.filter((step) => ["completed", "skipped"].includes(step.status)).length} of ${steps.length}`, `${run.steps.filter((step) => ["completed", "skipped"].includes(step.status)).length} de ${steps.length}`) : formatAgentDuration(Math.max(0, run.updatedAt - run.createdAt))}
                {:else}{tr("Not run yet", "Ainda não executado")}{/if}
              </small>
            </button>
            {#if run && store.canEdit && run.status === "waiting_for_approval"}
              <button class="act" type="button" disabled={Boolean(store.acting) || run.recovering} onclick={() => void store.act(group.id, "approve")}><LumeIcon name="check" size={17} strokeWidth={2.3} />{tr("Approve and go on", "Aprovar e seguir")}</button>
            {:else if run && store.canEdit && run.status === "waiting_for_user"}
              <button class="act" type="button" onclick={() => onOpen(group.id)}>{tr("Answer the question", "Responder a pergunta")}</button>
            {/if}
          </article>
        {:else}
          <div class="empty" in:fade={{ duration: 200 }}>
            <LumeMascot status="idle" size={64} />
            <strong>{tr("Agents working in turns", "Agentes trabalhando em sequência")}</strong>
            <p>{tr("One plans, another builds, another reviews. Each starts with what the one before it did.", "Um planeja, outro faz, outro revisa. Cada um começa com o que o anterior fez.")}</p>
            {#if store.canEdit}<button type="button" onclick={() => onOpen(store.create())}><LumeIcon name="plus" size={18} />{tr("Create a workflow", "Criar workflow")}</button>{/if}
          </div>
        {/each}
      </div>
    {/if}
  </div>
</section>

<style>
  .screen { --role-planner: #6aa0d6; --role-implementer: #56bd8a; --role-reviewer: #dba653; --role-tester: #a583d8; --role-researcher: #58b6c5; --role-custom: #93a39b; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
  .top { min-height: calc(var(--safe-top) + 62px); padding: calc(var(--safe-top) + 10px) 14px 6px 18px; display: flex; align-items: center; justify-content: space-between; gap: 10px; }
  .new { min-height: 44px; padding: 0 17px 0 13px; display: inline-flex; align-items: center; gap: 7px; border: 0; border-radius: 14px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 15px; font-weight: 720; }
  h1 { margin: 0; color: var(--workspace-strong); font-size: 24px; font-weight: 760; letter-spacing: -.02em; }
  .scroll { min-height: 0; padding: 6px 12px 24px; overflow-y: auto; overscroll-behavior: contain; }
  .list { display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; }
  .card { --tone: var(--workspace-muted); overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 20px; background: var(--mobile-card); }
  .card.active { border-color: color-mix(in srgb, var(--tone) 48%, var(--workspace-line)); }
  .card[data-status="running"] { --tone: #6ea6d6; }
  .card:is([data-status="waiting_for_approval"], [data-status="waiting_for_user"], [data-status="paused"], [data-status="ready"]) { --tone: #d39a4c; }
  .card[data-status="completed"] { --tone: #57b380; }
  .card:is([data-status="failed"], [data-status="cancelled"]) { --tone: #d76e66; }
  .waiting-data { min-height: 126px; padding: 17px 16px; display: grid; align-content: space-between; }
  .open { width: 100%; padding: 15px 16px; display: grid; grid-template-columns: minmax(0, 1fr); gap: 12px; border: 0; color: inherit; background: transparent; text-align: left; }
  .open strong { display: -webkit-box; overflow: hidden; color: var(--workspace-strong); font-size: 16px; font-weight: 710; line-height: 1.35; overflow-wrap: anywhere; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .open small { color: var(--workspace-muted); font-size: 13px; font-variant-numeric: tabular-nums; }
  .open small b { color: var(--tone); font-weight: 690; }
  .chain { display: flex; flex-wrap: wrap; align-items: center; row-gap: 8px; }
  .chain i { width: 14px; height: 2px; border-radius: 2px; background: color-mix(in srgb, var(--workspace-muted) 45%, transparent); }
  .disc { width: 36px; height: 36px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 12px; color: var(--role); background: color-mix(in srgb, var(--role) 16%, transparent); }
  .disc :global(.workflow-role-icon) { width: 19px; height: 19px; }
  .disc.state-pending { opacity: .5; }
  .disc.state-running { box-shadow: 0 0 0 2px var(--role); }
  .disc.state-failed { box-shadow: 0 0 0 2px #d76e66; }
  .disc.state-waiting { box-shadow: 0 0 0 2px #d39a4c; }
  .act { width: calc(100% - 24px); min-height: 46px; margin: 0 12px 12px; display: flex; align-items: center; justify-content: center; gap: 8px; border: 0; border-radius: 14px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 15px; font-weight: 710; }
  .act:disabled { opacity: .55; }
  .empty { margin: 11vh 16px 0; display: grid; justify-items: center; gap: 10px; color: var(--workspace-muted); text-align: center; }
  .empty strong { margin-top: 6px; color: var(--workspace-strong); font-size: 19px; font-weight: 740; }
  .empty p { max-width: 310px; margin: 0; font-size: 15px; line-height: 1.5; }
  .empty button { min-height: 52px; margin-top: 12px; padding: 0 24px; display: inline-flex; align-items: center; gap: 9px; border: 0; border-radius: 16px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 16px; font-weight: 720; }
</style>
