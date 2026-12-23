<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { fade } from "svelte/transition";
  import type { ScheduledTask } from "$lib/domain";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import { describeSchedule, formatNextRun } from "$lib/scheduledTasks";
  import type { Automations } from "./automations.svelte";
  import type { MobileClient } from "./client.svelte";
  import ComputerChips from "./ComputerChips.svelte";
  import ScreenNotice from "./ScreenNotice.svelte";

  /** The computer's scheduled automations: what runs next, and a switch for each one. */
  let { client, store, onOpen }: { client: MobileClient; store: Automations; onOpen: (task: ScheduledTask | null) => void } = $props();

  let now = $state(Date.now());

  const active = $derived(store.tasks.filter((task) => task.enabled).sort((left, right) => (left.nextRunAt ?? Infinity) - (right.nextRunAt ?? Infinity)));
  const groups = $derived([
    { id: "active", label: client.tr("Active", "Ativas"), tasks: active },
    { id: "paused", label: client.tr("Paused", "Pausadas"), tasks: store.tasks.filter((task) => !task.enabled) },
  ].filter((group) => group.tasks.length));
  /** The one that runs first, when there is more than one to compare. */
  const next = $derived(active.length > 1 ? active.find((task) => task.nextRunAt) ?? null : null);

  // Read when the screen opens, when another computer is chosen and when the connection comes back.
  $effect(() => {
    void store.id;
    if (store.online && store.supported) untrack(() => void store.load());
  });

  onMount(() => {
    const timer = setInterval(() => (now = Date.now()), 20_000);
    const stop = client.onEvent((event, computerId) => {
      if (computerId === store.id && (event.type === "automations_changed" || event.type === "scheduled_task")) void store.load();
    });
    return () => { clearInterval(timer); stop(); };
  });

  /** The last runs, oldest first, as the dots under the schedule. */
  function trail(task: ScheduledTask) {
    return store.runs.filter((run) => run.taskId === task.id).slice(0, 5).reverse();
  }
</script>

<section class="screen">
  <header class="top">
    <h1>{client.tr("Automations", "Automações")}</h1>
    {#if store.supported && store.canEdit}
      <button class="new" type="button" onclick={() => onOpen(null)}><LumeIcon name="plus" size={16} />{client.tr("New", "Nova")}</button>
    {/if}
  </header>
  <div class="scroll">
    <ComputerChips {client} selected={store.id} onSelect={(id) => (store.chosen = id)} />
    <div class="content">
      {#if !store.supported}
        <ScreenNotice title={client.tr("Update Lume on your computer", "Atualize o Lume no computador")} text={client.tr("The version there does not show automations on the phone yet.", "A versão de lá ainda não mostra as automações no celular.")} />
      {:else if !store.data && store.offline}
        <ScreenNotice title={client.tr("The computer is offline", "O computador está desconectado")} text={client.tr("This list comes from Lume on your computer. It shows up as soon as the phone connects again.", "Esta lista vem do Lume no computador. Ela aparece assim que o celular conectar de novo.")} />
      {:else if !store.data && store.error && !store.loading}
        <ScreenNotice title={client.tr("Could not load the automations", "Não foi possível carregar as automações")} text={store.error} action={client.tr("Try again", "Tentar de novo")} onAction={() => void store.load()} />
      {:else if !store.data}
        <div class="list" aria-busy="true" aria-label={client.tr("Loading automations", "Carregando automações")}>
          {#each [58, 72, 46] as width (width)}
            <div class="card waiting"><span class="skel tile-skel"></span><span class="copy"><span class="skel" style:width="{width}%" style:height="14px"></span><span class="skel" style:width="38%" style:height="11px"></span></span></div>
          {/each}
        </div>
      {:else if !store.tasks.length}
        <ScreenNotice
          title={client.tr("No automations yet", "Nenhuma automação ainda")}
          text={client.tr("An automation sends a prompt to an agent on a schedule. It runs on the computer while Lume is open there.", "Uma automação envia um prompt a um agente na hora marcada. Ela roda no computador enquanto o Lume estiver aberto nele.")}
          action={store.canEdit ? client.tr("Create the first one", "Criar a primeira") : undefined}
          onAction={() => onOpen(null)}
        />
      {:else}
        {#if next?.nextRunAt}
          <button class="next" type="button" onclick={() => onOpen(next)} in:fade={{ duration: 160 }}>
            <span class="pulse" aria-hidden="true"></span>
            <span class="copy"><small>{client.tr("Next", "Próxima")}</small><strong>{next.name}</strong></span>
            <b>{formatNextRun(next.nextRunAt, now, client.language)}</b>
          </button>
        {/if}
        {#each groups as group (group.id)}
          <h2>{group.label} <span>{group.tasks.length}</span></h2>
          <div class="list">
            {#each group.tasks as task (task.id)}
              <div class="card" class:paused={!task.enabled}>
                <button class="open" type="button" onclick={() => onOpen(task)}>
                  <span class="tile"><BrandIcon name={task.agent} size={19} /></span>
                  <span class="copy">
                    <strong>{task.name}</strong>
                    <small>{describeSchedule(task, client.language)}</small>
                    {#if (task.enabled && task.nextRunAt) || trail(task).length || task.lastRunStatus === "failed"}
                      <span class="facts">
                        {#if task.enabled && task.nextRunAt}<b>{formatNextRun(task.nextRunAt, now, client.language)}</b>{/if}
                        {#if trail(task).length}
                          <span class="trail" aria-hidden="true">{#each trail(task) as run (run.id)}<i class:failed={run.status === "failed"}></i>{/each}</span>
                        {/if}
                        {#if task.lastRunStatus === "failed"}<em>{client.tr("last run failed", "a última falhou")}</em>{/if}
                      </span>
                    {/if}
                  </span>
                </button>
                <button
                  class="toggle"
                  type="button"
                  role="switch"
                  aria-checked={task.enabled}
                  aria-label={client.tr(`${task.name}: on`, `${task.name}: ligada`)}
                  disabled={!store.canEdit}
                  onclick={() => void store.toggle(task)}
                ><i class:on={task.enabled} class="switch"></i></button>
              </div>
            {/each}
          </div>
        {/each}
        {#if !store.canEdit}
          <p class="hint">{client.tr("This phone can only watch. To change automations, allow prompts for it in Lume on your computer, under Mobile access.", "Este celular só pode acompanhar. Para mudar automações, permita prompts para ele no Lume do computador, em Acesso mobile.")}</p>
        {/if}
      {/if}
    </div>
  </div>
</section>

<style>
  .screen { min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
  .top { min-height: calc(var(--safe-top) + 60px); padding: calc(var(--safe-top) + 14px) 18px 8px; display: flex; align-items: center; justify-content: space-between; gap: 10px; }
  h1 { margin: 0; color: var(--workspace-strong); font-size: 24px; font-weight: 760; letter-spacing: -.02em; }
  .new { height: 38px; padding: 0 14px 0 11px; display: inline-flex; align-items: center; gap: 6px; border: 0; border-radius: 12px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 13.5px; font-weight: 700; }
  .scroll { min-height: 0; overflow-y: auto; overscroll-behavior: contain; }
  .content { padding: 4px 12px 24px; }
  h2 { margin: 20px 6px 9px; color: var(--workspace-muted); font-size: 14px; font-weight: 700; letter-spacing: -.005em; }
  h2 span { margin-left: 2px; opacity: .75; }
  .list { display: grid; gap: 8px; }
  .copy { min-width: 0; display: grid; gap: 3px; }
  .copy strong { overflow: hidden; color: var(--workspace-strong); font-size: 15px; font-weight: 700; text-overflow: ellipsis; white-space: nowrap; }
  .copy small { overflow: hidden; color: var(--workspace-muted); font-size: 12.5px; text-overflow: ellipsis; white-space: nowrap; }
  .next { width: 100%; min-height: 62px; padding: 10px 16px; display: flex; align-items: center; gap: 13px; border: 1px solid color-mix(in srgb, var(--workspace-accent) 34%, var(--workspace-line)); border-radius: 18px; color: inherit; background: color-mix(in srgb, var(--workspace-accent) 9%, var(--mobile-card)); text-align: left; }
  .next .copy { flex: 1; }
  .next b { flex: 0 0 auto; color: var(--workspace-accent); font-size: 14px; font-weight: 750; font-variant-numeric: tabular-nums; }
  .pulse { position: relative; width: 8px; height: 8px; flex: 0 0 auto; border-radius: 50%; background: var(--workspace-accent); }
  .pulse::after { position: absolute; inset: -5px; border: 1.5px solid var(--workspace-accent); border-radius: 50%; opacity: 0; animation: pulse 2.2s ease-out infinite; content: ""; }
  @keyframes pulse { 0% { opacity: .8; transform: scale(.4); } 100% { opacity: 0; transform: scale(1.4); } }
  .card { display: flex; align-items: stretch; border: 1px solid var(--workspace-line); border-radius: 18px; background: var(--mobile-card); }
  .open { min-width: 0; padding: 13px 0 13px 13px; display: flex; flex: 1; align-items: center; gap: 12px; border: 0; color: inherit; background: transparent; text-align: left; }
  .tile { width: 40px; height: 40px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 12px; color: var(--workspace-strong); background: var(--workspace-subtle); }
  .paused .tile, .paused .copy { opacity: .62; }
  .facts { min-height: 16px; display: flex; align-items: center; gap: 8px; font-size: 12px; }
  .facts b { color: var(--workspace-accent); font-weight: 720; font-variant-numeric: tabular-nums; }
  .facts em { color: #d06e66; font-style: normal; font-weight: 650; }
  .trail { display: inline-flex; gap: 3px; }
  .trail i { width: 6px; height: 6px; border-radius: 50%; background: #57b380; }
  .trail i.failed { background: #d06e66; }
  .toggle { width: 76px; display: grid; place-items: center; flex: 0 0 auto; border: 0; background: transparent; }
  .toggle:disabled { opacity: .45; }
  .switch { position: relative; width: 48px; height: 28px; border-radius: 999px; background: color-mix(in srgb, var(--workspace-muted) 35%, transparent); transition: background 220ms var(--ease-ios); }
  .switch::after { position: absolute; top: 3px; left: 3px; width: 22px; height: 22px; border-radius: 50%; background: #fff; box-shadow: 0 1px 4px rgba(0, 0, 0, .28); content: ""; transition: transform 240ms var(--ease-spring); }
  .switch.on { background: var(--workspace-accent); }
  .switch.on::after { transform: translateX(20px); }
  .waiting { padding: 13px; align-items: center; gap: 12px; }
  .waiting .copy { flex: 1; gap: 8px; }
  .tile-skel { width: 40px; height: 40px; border-radius: 12px; }
  .hint { margin: 16px 6px 0; color: var(--workspace-muted); font-size: 12.5px; line-height: 1.5; }
  @media (prefers-reduced-motion: reduce) { .pulse::after { animation: none; } .switch, .switch::after { transition: none; } }
</style>
