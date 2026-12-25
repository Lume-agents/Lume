<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { flip } from "svelte/animate";
  import { cubicOut } from "svelte/easing";
  import { fade } from "svelte/transition";
  import type { HubSession, WorkItem } from "$lib/hubProtocol";
  import type { Language } from "$lib/i18n";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import LumeMascot from "$lib/LumeMascot.svelte";
  import WorkspaceBookmarkIcon from "$lib/WorkspaceBookmarkIcon.svelte";
  import { renderSafeMarkdown } from "$lib/markdown.js";
  import { promptIntentLabel } from "$lib/promptIntent";

  type WorkKind = "goal" | "plan" | "todo";
  type TodoEntry = { item: WorkItem; key: string };
  /** The rail fits in the margin the messages leave at the right, so it never covers them. */
  const RAIL_WIDTH = 28;
  const PANEL_GAP = 8;
  const CLOSE_MS = 240;

  let { session, language = "en", hasSubagents = false, top = hasSubagents ? 154 : 74, bottom = 118 } = $props<{
    session: HubSession;
    language?: Language;
    hasSubagents?: boolean;
    /** Room left for what is above and below the conversation, in pixels. */
    top?: number;
    bottom?: number;
  }>();

  let open = $state(false);
  let selected = $state<WorkKind>("todo");
  let pullProgress = $state(0);
  let pointerId = $state<number | null>(null);
  let pointerKind: WorkKind | null = null;
  let pointerStartX = 0;
  let pointerMoved = false;
  let suppressClick = false;
  let openedTodoSignature = "";
  let dismissedTodoSignature = "";
  let activeSessionId = "";
  let parkedTodoKeys = $state<string[]>([]);
  let settlingTodoKeys = $state<string[]>([]);
  let announcement = $state("");
  let containerWidth = $state(480);
  /** What the panel shows leaves a moment after it closes, so nothing keeps moving behind the chat. */
  let shown = $state(false);
  let readingPlan = $state(false);
  let panelBody = $state<HTMLElement | null>(null);
  let now = $state(Date.now());
  let observedTodoUpdatedAt = 0;
  const todoTimers = new Map<string, number>();

  const savedPlan = $derived(session.workSummary.plan?.content ? session.workSummary.plan : null);
  const todo = $derived(session.workSummary.todo ?? (!session.workSummary.plan?.content ? session.workSummary.plan : null));
  const goal = $derived(session.workSummary.goal ?? null);
  const todoItems: WorkItem[] = $derived(todo?.items ?? []);
  const todoEntries = $derived(todoItems.map((item, index, all): TodoEntry => ({
    item,
    key: `${item.label}:${all.slice(0, index).filter((candidate) => candidate.label === item.label).length}`,
  })));
  const orderedTodoEntries = $derived([
    ...todoEntries.filter((entry) => !parkedTodoKeys.includes(entry.key)),
    ...parkedTodoKeys
      .map((key) => todoEntries.find((entry) => entry.key === key))
      .filter((entry): entry is TodoEntry => Boolean(entry)),
  ]);
  const completedTodos = $derived(todoItems.filter((item: WorkItem) => item.status === "completed").length);
  /** The step under way, or the next one. */
  const currentTodo = $derived(todoItems.find((item) => item.status === "in_progress") ?? todoItems.find((item) => item.status !== "completed") ?? null);
  /** How much of the way to the goal is behind: the finished tasks, and half of the one under way. */
  const goalWay = $derived(goal?.status === "complete"
    ? 1
    : todoItems.length
      ? Math.min(1, (completedTodos + (currentTodo?.status === "in_progress" ? .5 : 0)) / todoItems.length)
      : 0);
  const goalMascot = $derived(goal?.status === "complete"
    ? "completed" as const
    : goal?.status === "blocked"
      ? "permission_required" as const
      : session.status === "running" ? "running" as const : "idle" as const);
  const planTitle = $derived(savedPlan?.content?.match(/^#\s+(.+?)\s*#*$/m)?.[1].replace(/[*_`]/g, "").trim() ?? "");
  const planDone = $derived(savedPlan?.items.filter((item: WorkItem) => item.status === "completed").length ?? 0);
  /** Only a plan that marks its own steps says which one is next. */
  const planNext = $derived(planDone && savedPlan ? savedPlan.items.findIndex((item: WorkItem) => item.status !== "completed") : -1);
  const activeTodoSignature = $derived.by(() => {
    const active = todoItems.filter((item: WorkItem) => item.status === "in_progress");
    const visible = active.length
      ? active
      : session.status === "running"
        ? todoItems.filter((item: WorkItem) => item.status !== "completed").slice(0, 1)
        : [];
    return visible.map((item: WorkItem) => item.label).join("\n");
  });
  const available = $derived([
    goal ? "goal" as const : null,
    savedPlan ? "plan" as const : null,
    todoItems.length ? "todo" as const : null,
  ].filter((kind): kind is WorkKind => kind !== null));
  const drawerProgress = $derived(open ? 1 : pullProgress);
  const panelWidth = $derived(Math.max(0, Math.min(selected === "plan" && readingPlan ? 440 : 318, containerWidth - RAIL_WIDTH - PANEL_GAP)));

  function sameKeys(left: string[], right: string[]) {
    return left.length === right.length && left.every((key, index) => key === right[index]);
  }

  $effect(() => {
    if (activeSessionId === session.id) return;
    for (const timer of todoTimers.values()) window.clearTimeout(timer);
    todoTimers.clear();
    activeSessionId = session.id;
    open = false;
    selected = available[0] ?? "todo";
    openedTodoSignature = "";
    dismissedTodoSignature = "";
    parkedTodoKeys = todoEntries.filter((entry) => entry.item.status === "completed").map((entry) => entry.key);
    settlingTodoKeys = [];
    readingPlan = false;
    observedTodoUpdatedAt = todo?.updatedAt ?? 0;
  });

  $effect(() => {
    if (drawerProgress > 0) {
      shown = true;
      return;
    }
    const timer = window.setTimeout(() => (shown = false), CLOSE_MS);
    return () => window.clearTimeout(timer);
  });

  $effect(() => {
    if (!open || selected !== "goal" || goal?.status !== "active" || session.status !== "running") return;
    now = Date.now();
    const timer = window.setInterval(() => (now = Date.now()), 30_000);
    return () => window.clearInterval(timer);
  });

  $effect(() => {
    const entries = todoEntries;
    const validKeys = new Set(entries.map((entry) => entry.key));
    const validParkedKeys = parkedTodoKeys.filter((key) => validKeys.has(key));
    const validSettlingKeys = settlingTodoKeys.filter((key) => validKeys.has(key));
    if (!sameKeys(validParkedKeys, parkedTodoKeys)) parkedTodoKeys = validParkedKeys;
    if (!sameKeys(validSettlingKeys, settlingTodoKeys)) settlingTodoKeys = validSettlingKeys;

    for (const entry of entries) {
      const done = entry.item.status === "completed";
      const parked = parkedTodoKeys.includes(entry.key);
      const pending = todoTimers.has(entry.key);
      if (done && !parked && !pending) {
        selected = "todo";
        open = true;
        dismissedTodoSignature = "";
        settlingTodoKeys = [...settlingTodoKeys, entry.key];
        announcement = tr(`${entry.item.label} completed`, `${entry.item.label} concluída`);
        const timer = window.setTimeout(() => {
          todoTimers.delete(entry.key);
          if (!parkedTodoKeys.includes(entry.key)) parkedTodoKeys = [...parkedTodoKeys, entry.key];
          settlingTodoKeys = settlingTodoKeys.filter((key) => key !== entry.key);
        }, 980);
        todoTimers.set(entry.key, timer);
      } else if (!done && parked && !pending) {
        announcement = tr(`${entry.item.label} reopened`, `${entry.item.label} reaberta`);
        const timer = window.setTimeout(() => {
          todoTimers.delete(entry.key);
          parkedTodoKeys = parkedTodoKeys.filter((key) => key !== entry.key);
        }, 520);
        todoTimers.set(entry.key, timer);
      }
    }
  });

  $effect(() => {
    const updatedAt = todo?.updatedAt ?? 0;
    if (!updatedAt || updatedAt <= observedTodoUpdatedAt) return;
    observedTodoUpdatedAt = updatedAt;
    selected = "todo";
    open = true;
    dismissedTodoSignature = "";
  });

  $effect(() => {
    const signature = activeTodoSignature;
    if (!signature || signature === openedTodoSignature || signature === dismissedTodoSignature) return;
    selected = "todo";
    open = true;
    openedTodoSignature = signature;
  });

  $effect(() => {
    if (!available.length) {
      open = false;
      return;
    }
    if (!available.includes(selected)) selected = available[0];
  });

  onDestroy(() => {
    for (const timer of todoTimers.values()) window.clearTimeout(timer);
  });

  function tr(english: string, portuguese: string) {
    return language === "pt-BR" ? portuguese : english;
  }

  function kindLabel(kind: WorkKind) {
    return promptIntentLabel(kind === "plan" ? "planning" : kind, language === "pt-BR");
  }

  const outOf = (done: number, total: number) => tr(`${done} of ${total}`, `${done} de ${total}`);

  /** What the bookmark says at a glance, beside its name. */
  function kindDetail(kind: WorkKind) {
    if (kind === "todo") return outOf(completedTodos, todoItems.length);
    if (kind === "goal") return goalState();
    const steps = savedPlan?.items.length ?? 0;
    if (planDone) return outOf(planDone, steps);
    return steps > 1 ? tr(`${steps} steps`, `${steps} etapas`) : "";
  }

  function goalState() {
    if (goal?.status === "complete") return tr("Done", "Concluído");
    if (goal?.status === "blocked") return tr("Blocked", "Travado");
    return session.status === "running" ? tr("In progress", "Em andamento") : tr("Open", "Em aberto");
  }

  /** Time spent on the goal; one left open while nobody works on it has none to show. */
  function goalTime() {
    if (!goal || (goal.status === "active" && session.status !== "running")) return "";
    const minutes = Math.floor(((goal.status === "active" ? now : goal.updatedAt) - goal.startedAt) / 60_000);
    if (minutes < 1) return "";
    const hours = Math.floor(minutes / 60);
    if (hours >= 24) return tr(`${Math.floor(hours / 24)} d`, `${Math.floor(hours / 24)} d`);
    return hours ? `${hours} h${minutes % 60 ? ` ${minutes % 60} min` : ""}` : `${minutes} min`;
  }

  /** Bookmark's own bar: how much of it is done. */
  function kindProgress(kind: WorkKind) {
    if (kind === "goal") return goalWay;
    if (kind === "plan") return savedPlan?.items.length ? planDone / savedPlan.items.length : 0;
    return todoItems.length ? completedTodos / todoItems.length : 0;
  }

  /** Opens the whole plan, at the part a step names. */
  async function readPlan(label = "") {
    readingPlan = true;
    await tick();
    if (!panelBody) return;
    const part = label && [...panelBody.querySelectorAll<HTMLElement>("h1, h2, h3, h4, li")].find((node) => node.textContent?.trim().startsWith(label));
    panelBody.scrollTop = part ? part.offsetTop - 10 : 0;
  }

  async function showSteps() {
    readingPlan = false;
    await tick();
    if (panelBody) panelBody.scrollTop = 0;
  }

  function toggle(kind: WorkKind) {
    if (suppressClick) return;
    if (open && selected === kind) {
      closeDrawer();
      return;
    }
    selected = kind;
    open = true;
  }

  function closeDrawer() {
    if (selected === "todo" && activeTodoSignature) dismissedTodoSignature = activeTodoSignature;
    open = false;
    pullProgress = 0;
  }

  function startPull(event: PointerEvent, kind: WorkKind) {
    if (event.button !== 0) return;
    pointerKind = kind;
    pointerId = event.pointerId;
    pointerStartX = event.clientX;
    pointerMoved = false;
    event.currentTarget instanceof HTMLElement && event.currentTarget.setPointerCapture(event.pointerId);
  }

  function movePull(event: PointerEvent) {
    if (pointerId !== event.pointerId || open) return;
    const distance = Math.max(0, pointerStartX - event.clientX);
    pointerMoved ||= distance > 4;
    if (pointerMoved && pointerKind) selected = pointerKind;
    pullProgress = Math.min(1, distance / Math.max(panelWidth, 1));
  }

  function finishPull(event: PointerEvent) {
    if (pointerId !== event.pointerId) return;
    pointerId = null;
    if (!pointerMoved) {
      pointerKind = null;
      pullProgress = 0;
      return;
    }
    suppressClick = true;
    open = pullProgress >= .22;
    pullProgress = 0;
    pointerKind = null;
    window.setTimeout(() => (suppressClick = false), 0);
  }
</script>

{#if available.length}
  <section
    bind:clientWidth={containerWidth}
    class:open
    class:pulling={pointerId !== null}
    class="work-bookmarks"
    style={`--rail-width:${RAIL_WIDTH}px;--panel-gap:${PANEL_GAP}px;--work-bookmark-top:${top}px;--work-bookmark-bottom:${bottom}px;--panel-width:${panelWidth}px;--panel-shown:${drawerProgress}`}
    aria-label={tr("Agent work", "Trabalho do agente")}
  >
    <nav class="bookmark-rail" aria-label={tr("Work bookmarks", "Marcadores de trabalho")}>
      {#each available as kind (kind)}
        {@const detail = kindDetail(kind)}
        <button
          class:active={open && selected === kind}
          class="bookmark-trigger kind-{kind}"
          style:--done={kindProgress(kind)}
          type="button"
          aria-expanded={open && selected === kind}
          aria-controls={`work-bookmark-panel-${session.id}`}
          aria-label={[kindLabel(kind), detail].filter(Boolean).join(", ")}
          onclick={() => toggle(kind)}
          onpointerdown={(event) => startPull(event, kind)}
          onpointermove={movePull}
          onpointerup={finishPull}
          onpointercancel={finishPull}
        >
          <WorkspaceBookmarkIcon name={kind} size={16} />
          <span class="bookmark-name" aria-hidden="true"><b>{kindLabel(kind)}</b>{#if detail}<small>{detail}</small>{/if}</span>
        </button>
      {/each}
    </nav>

    <aside id={`work-bookmark-panel-${session.id}`} class="bookmark-panel kind-{selected}" aria-label={kindLabel(selected)} aria-hidden={!open} inert={!open}>
      {#if shown}
        {#key selected}
          <header class="panel-head" in:fade={{ duration: 120 }}>
            {#if selected === "plan" && readingPlan}
              <button class="panel-back" type="button" onclick={() => void showSteps()}><span class="turn back"><LumeIcon name="chevron-down" size={13} /></span>{tr("Steps", "Etapas")}</button>
            {:else}
              <strong>{kindLabel(selected)}</strong>
            {/if}
            {#if selected === "goal" && goal}
              <span class="goal-state status-{goal.status}" class:live={goal.status === "active" && session.status === "running"}><i></i>{goalState()}</span>
              {#if goalTime()}<small>{goalTime()}</small>{/if}
            {:else if kindDetail(selected)}
              <small>{kindDetail(selected)}</small>
            {/if}
          </header>
          <div class="panel-content" bind:this={panelBody} in:fade={{ duration: 120 }}>
            {#if selected === "todo"}
              <ul class="task-list" aria-label={tr("Current tasks", "Tarefas atuais")}>
                {#each orderedTodoEntries as entry (entry.key)}
                  <li class:done={entry.item.status === "completed"} class:doing={entry.item.status === "in_progress"} class:settling={settlingTodoKeys.includes(entry.key)} animate:flip={{ duration: 260, easing: cubicOut }}>
                    <svg class="task-check" viewBox="0 0 24 24" aria-hidden="true">
                      <circle class="check-ring" cx="12" cy="12" r="11" />
                      <circle class="check-fill" cx="12" cy="12" r="12" />
                      <path class="check-tick" d="M7.4 12.4 10.6 15.5 16.6 8.9" pathLength="1" />
                    </svg>
                    <span><span class="task-label">{entry.item.label}</span></span>
                  </li>
                {/each}
                <li class="sr-only" role="status" aria-live="polite">{announcement}</li>
              </ul>
            {:else if selected === "plan" && savedPlan}
              {#if readingPlan || savedPlan.items.length < 2}
                <div class="plan-document">{@html renderSafeMarkdown(savedPlan.content ?? "")}</div>
              {:else}
                {#if planTitle}<p class="plan-title">{planTitle}</p>{/if}
                <ol class="plan-route">
                  {#each savedPlan.items as item, index}
                    <li class:done={item.status === "completed"} class:next={index === planNext}>
                      <button type="button" title={tr("Read this part", "Ler esta parte")} onclick={() => void readPlan(item.label)}><i aria-hidden="true"></i><span>{item.label}</span></button>
                    </li>
                  {/each}
                </ol>
                <button class="plan-read" type="button" onclick={() => void readPlan()}>{tr("Read the whole plan", "Ler o plano inteiro")}<span class="turn"><LumeIcon name="chevron-down" size={13} /></span></button>
              {/if}
            {:else if selected === "goal" && goal}
              <div class="goal-detail status-{goal.status}">
                <p>{goal.objective}</p>
                {#if todoItems.length || goal.status !== "active"}
                  <div class="goal-trail" style:--way={goalWay} role="img" aria-label={todoItems.length ? tr(`${completedTodos} of ${todoItems.length} tasks done`, `${completedTodos} de ${todoItems.length} tarefas concluídas`) : goalState()}>
                    <span class="trail-dots"></span>
                    <span class="trail-dots walked"></span>
                    <span class="trail-mascot"><LumeMascot status={goalMascot} awake size={36} /></span>
                    <svg class="trail-flag" viewBox="0 0 8 11" width="16" height="22" shape-rendering="crispEdges" aria-hidden="true"><path class="pole" d="M0 0h1v11H0z" /><path d="M1 1h3v1h3v4H4V5H1z" /></svg>
                  </div>
                  {#if goal.status !== "complete" && todoItems.length}
                    <div class="goal-now">
                      {#if currentTodo}<span title={currentTodo.label}>{currentTodo.label}</span>{:else}<span>{tr("All tasks done", "Todas as tarefas concluídas")}</span>{/if}
                      <small>{outOf(completedTodos, todoItems.length)}</small>
                    </div>
                  {/if}
                {/if}
              </div>
            {/if}
          </div>
        {/key}
      {/if}
    </aside>
  </section>
{/if}

<style>
  .work-bookmarks { position: absolute; z-index: 6; top: var(--work-bookmark-top); right: 0; bottom: var(--work-bookmark-bottom); width: min(480px, calc(100% - 10px)); pointer-events: none; }
  .kind-goal { --bookmark-tone: #c28a48; }.kind-plan { --bookmark-tone: #718fc8; }.kind-todo { --bookmark-tone: var(--workspace-accent); }

  .bookmark-rail { position: absolute; z-index: 4; top: 0; right: 0; width: var(--rail-width); box-sizing: border-box; padding: 3px 0 3px 3px; display: grid; gap: 1px; border: 1px solid var(--workspace-menu-line, var(--workspace-line)); border-right: 0; border-radius: 10px 0 0 10px; background: var(--workspace-raised); box-shadow: 0 6px 16px -8px var(--workspace-menu-shade, rgba(8, 22, 16, .3)); pointer-events: auto; }
  .bookmark-trigger { position: relative; width: 100%; height: 32px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 7px 0 0 7px; color: color-mix(in srgb, var(--bookmark-tone) 82%, var(--workspace-muted)); background: transparent; cursor: pointer; touch-action: none; transition: color 140ms ease, background-color 140ms ease; }
  /* A finger needs more room than the rail has. */
  .bookmark-trigger::before { position: absolute; inset: -1px 0 -1px -10px; content: ""; }
  /* How much of it is done, filling up along the edge of the page. */
  .bookmark-trigger::after { position: absolute; top: 6px; right: 0; bottom: 6px; width: 2px; border-radius: 2px 0 0 2px; background: linear-gradient(var(--bookmark-tone), var(--bookmark-tone)) top / 100% calc(var(--done) * 100%) no-repeat, color-mix(in srgb, var(--workspace-muted) 26%, transparent); transition: background-size 420ms cubic-bezier(.22, 1, .36, 1); content: ""; }
  .bookmark-trigger:is(:hover, :focus-visible) { color: var(--bookmark-tone); background: color-mix(in srgb, var(--bookmark-tone) 12%, transparent); }
  .bookmark-trigger.active { color: var(--bookmark-tone); background: color-mix(in srgb, var(--bookmark-tone) 20%, transparent); }
  .bookmark-trigger:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: -2px; }
  .bookmark-name { position: absolute; top: 50%; right: calc(100% + 11px); padding: 6px 9px; display: flex; align-items: baseline; gap: 6px; border: 1px solid var(--workspace-menu-line, var(--workspace-line)); border-radius: 9px; color: var(--workspace-strong); background: var(--workspace-raised); font-size: 11.5px; line-height: 1.2; white-space: nowrap; opacity: 0; pointer-events: none; transform: translate(5px, -50%); transition: opacity 120ms ease, transform 180ms cubic-bezier(.22, 1, .36, 1); }
  .bookmark-name b { font-weight: 680; }.bookmark-name small { color: var(--workspace-muted); font-size: 11px; font-variant-numeric: tabular-nums; }
  .work-bookmarks:not(.open, .pulling) .bookmark-trigger:focus-visible .bookmark-name { opacity: 1; transform: translate(0, -50%); }
  /* A finger leaves the button hovered after it lifts, and the name would stay there. */
  @media (hover: hover) { .work-bookmarks:not(.open, .pulling) .bookmark-trigger:hover .bookmark-name { opacity: 1; transform: translate(0, -50%); } }
  @media (pointer: coarse) { .bookmark-trigger { height: 40px; }.bookmark-trigger::after { top: 9px; bottom: 9px; } }

  .bookmark-panel { position: absolute; z-index: 3; top: 0; right: calc(var(--rail-width) + var(--panel-gap)); width: var(--panel-width); max-height: min(470px, 100%); box-sizing: border-box; display: flex; flex-direction: column; overflow: hidden; border: 1px solid var(--workspace-menu-line, var(--workspace-line)); border-radius: 14px; color: var(--workspace-text); background: var(--workspace-raised); box-shadow: 0 18px 44px -12px var(--workspace-menu-shade, rgba(4, 18, 12, .3)); opacity: var(--panel-shown); visibility: hidden; pointer-events: none; transform: translateX(calc((1 - var(--panel-shown)) * 26px)); transition: transform 240ms cubic-bezier(.22, 1, .36, 1), opacity 160ms ease, width 240ms cubic-bezier(.22, 1, .36, 1), visibility 0s 240ms; }
  .work-bookmarks:is(.open, .pulling) .bookmark-panel { visibility: visible; transition-delay: 0s; }
  .work-bookmarks.pulling .bookmark-panel { transition: none; }
  .work-bookmarks.open .bookmark-panel { pointer-events: auto; }
  .panel-head { min-height: 20px; padding: 11px 13px 3px; display: flex; align-items: center; gap: 8px; }
  .panel-head > strong { color: var(--workspace-strong); font-size: 12px; font-weight: 700; }
  .panel-head > small { margin-left: auto; color: var(--workspace-muted); font-size: 11px; font-weight: 600; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .panel-back { margin: -3px 0 -3px -6px; padding: 3px 8px 3px 4px; display: inline-flex; align-items: center; gap: 3px; border: 0; border-radius: 7px; color: var(--workspace-strong); background: transparent; font: inherit; font-size: 12px; font-weight: 700; cursor: pointer; }
  .panel-back:is(:hover, :focus-visible) { background: var(--workspace-subtle); }
  .turn { display: grid; transform: rotate(-90deg); }.turn.back { transform: rotate(90deg); }
  .panel-content { position: relative; min-height: 0; padding: 7px 9px 10px; overflow-y: auto; overscroll-behavior: contain; scrollbar-width: thin; scrollbar-color: var(--workspace-scroll-thumb) transparent; }

  .task-list { margin: 0; padding: 0; display: flex; flex-direction: column; align-items: stretch; gap: 6px; list-style: none; }
  .task-list li:not(.sr-only) { --task-accent: var(--workspace-accent); box-sizing: border-box; width: fit-content; max-width: 100%; min-width: 0; min-height: 36px; padding: 6px 9px; display: grid; grid-template-columns: 19px minmax(0, 1fr); align-items: start; gap: 8px; border-radius: 11px; color: var(--workspace-strong); background: color-mix(in srgb, var(--workspace-raised) 76%, var(--workspace-subtle)); font-size: 10px; font-weight: 650; line-height: 19px; transition: color 300ms ease, background-color 220ms ease, filter 160ms ease, box-shadow 220ms ease; }
  .task-list li:not(.sr-only) > span { min-width: 0; overflow-wrap: anywhere; word-break: break-word; }
  .task-list li:not(.sr-only):hover { filter: brightness(1.035); }.task-list li.doing { color: var(--workspace-strong); background: color-mix(in srgb, var(--workspace-accent-soft) 74%, var(--workspace-raised)); box-shadow: inset 2px 0 var(--workspace-accent); }
  .task-check { width: 19px; height: 19px; overflow: visible; color: color-mix(in srgb, var(--workspace-muted) 58%, transparent); }
  .check-ring { fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-dasharray: 1 4.316; transition: opacity 240ms cubic-bezier(.22, 1, .36, 1); }
  .check-fill { fill: var(--task-accent); transform: scale(0); transform-box: fill-box; transform-origin: center; transition: transform 240ms cubic-bezier(.22, 1, .36, 1); }
  .check-tick { fill: none; stroke: white; stroke-width: 2.2; stroke-linecap: round; stroke-linejoin: round; stroke-dasharray: 1; stroke-dashoffset: 1; opacity: 0; transition: stroke-dashoffset 220ms cubic-bezier(.22, 1, .36, 1) 60ms, opacity 120ms ease 60ms; }
  .task-label { color: inherit; overflow-wrap: anywhere; word-break: break-word; background-image: linear-gradient(currentColor, currentColor); background-repeat: no-repeat; background-position: 0 52%; background-size: 0 1.5px; box-decoration-break: clone; -webkit-box-decoration-break: clone; transition: background-size 380ms cubic-bezier(.65, 0, .35, 1), color 300ms ease; }
  .task-list li.done { color: var(--workspace-faint); }.done .check-ring { opacity: 0; }.done .check-fill { transform: scale(1); }.done .check-tick { stroke-dashoffset: 0; opacity: 1; }.done .task-label { background-size: 100% 1.5px; }
  .task-list li.settling { animation: task-nudge 300ms cubic-bezier(.22, 1, .36, 1) 680ms both; }.settling .task-check { animation: task-pop 340ms cubic-bezier(.22, 1, .36, 1) both; }
  .doing .check-ring { color: var(--workspace-accent); }

  .plan-title { margin: 0; padding: 1px 4px 8px; color: var(--workspace-strong); font-size: 13.5px; font-weight: 660; line-height: 1.4; overflow-wrap: anywhere; }
  .plan-route { margin: 0; padding: 0; display: grid; list-style: none; }
  .plan-route li { position: relative; min-width: 0; }
  /* The road between two stops, behind them. */
  .plan-route li:not(:last-child)::after { position: absolute; top: 24px; bottom: -8px; left: 12px; width: 2px; border-radius: 2px; background: color-mix(in srgb, var(--bookmark-tone) 30%, var(--workspace-line)); content: ""; }
  .plan-route li.done:not(:last-child)::after { background: var(--bookmark-tone); }
  .plan-route button { width: 100%; min-width: 0; padding: 7px 8px 7px 6px; display: grid; grid-template-columns: 14px minmax(0, 1fr); align-items: start; gap: 11px; border: 0; border-radius: 9px; color: var(--workspace-text); background: transparent; font: inherit; font-size: 12px; font-weight: 580; line-height: 18px; text-align: left; cursor: pointer; transition: background-color 120ms ease; }
  .plan-route button:is(:hover, :focus-visible) { background: color-mix(in srgb, var(--bookmark-tone) 11%, transparent); }
  .plan-route i { position: relative; z-index: 1; width: 10px; height: 10px; margin: 4px 0 0 2px; box-sizing: border-box; border: 2px solid var(--bookmark-tone); border-radius: 50%; background: var(--workspace-raised); }
  .plan-route .done i { background: var(--bookmark-tone); }
  .plan-route .next i { box-shadow: 0 0 0 4px color-mix(in srgb, var(--bookmark-tone) 24%, transparent); }
  .plan-route span { min-width: 0; overflow-wrap: anywhere; }
  .plan-route .done button { color: var(--workspace-muted); }.plan-route .next button { color: var(--workspace-strong); font-weight: 680; }
  .plan-read { width: 100%; margin-top: 7px; padding: 8px 10px; display: flex; align-items: center; justify-content: center; gap: 5px; border: 0; border-radius: 9px; color: var(--workspace-strong); background: var(--workspace-subtle); font: inherit; font-size: 12px; font-weight: 640; cursor: pointer; transition: background-color 120ms ease; }
  .plan-read:is(:hover, :focus-visible) { background: color-mix(in srgb, var(--bookmark-tone) 16%, var(--workspace-subtle)); }
  .plan-document { padding: 2px 5px 4px; color: var(--workspace-text); font-size: 12.5px; line-height: 1.6; overflow-wrap: anywhere; }
  .plan-document :global(:is(h1, h2, h3, h4)) { margin: 16px 0 6px; color: var(--workspace-strong); font-size: 13px; line-height: 1.35; }
  .plan-document :global(h1) { font-size: 15px; }.plan-document :global(:first-child) { margin-top: 0; }
  .plan-document :global(:is(p, ul, ol, pre, blockquote, table)) { margin: 0 0 9px; }
  .plan-document :global(:is(ul, ol)) { padding-left: 18px; }.plan-document :global(li) { margin: 3px 0; }
  .plan-document :global(code) { padding: 1px 4px; border-radius: 4px; background: var(--workspace-subtle); font-size: 11.5px; }
  .plan-document :global(pre) { padding: 9px 11px; border-radius: 9px; background: var(--workspace-subtle); overflow-x: auto; }.plan-document :global(pre code) { padding: 0; background: transparent; }
  .plan-document :global(a) { color: var(--workspace-accent); }
  .plan-document :global(table) { display: block; overflow-x: auto; border-collapse: collapse; }.plan-document :global(:is(td, th)) { padding: 4px 8px; border: 1px solid var(--workspace-line); text-align: left; }

  .goal-state { height: 18px; padding: 0 8px 0 7px; display: inline-flex; align-items: center; gap: 5px; border-radius: 99px; color: color-mix(in srgb, var(--state-tone) 72%, var(--workspace-strong)); background: color-mix(in srgb, var(--state-tone) 15%, transparent); font-size: 10.5px; font-weight: 680; white-space: nowrap; }
  .goal-state i { width: 6px; height: 6px; border-radius: 50%; background: var(--state-tone); }
  .status-active { --state-tone: #c28a48; }.status-complete { --state-tone: var(--workspace-accent); }.status-blocked { --state-tone: #c66762; }
  .goal-state.live i { animation: goal-breathe 1.8s steps(3) infinite; }
  .goal-detail { padding: 3px 4px 4px; }
  .goal-detail p { margin: 0; color: var(--workspace-strong); font-size: 13.5px; font-weight: 600; line-height: 1.5; overflow-wrap: anywhere; }
  /* The way to the goal, in the mascot's own pixels: dots walked and to walk, and a flag at the end. */
  .goal-trail { position: relative; height: 46px; margin: 12px 0 0; --road: calc(100% - 46px); }
  .trail-dots { position: absolute; left: 0; bottom: 4px; width: calc(100% - 20px); height: 4px; background: repeating-linear-gradient(90deg, var(--workspace-muted) 0 4px, transparent 4px 8px); opacity: .3; }
  .trail-dots.walked { background: repeating-linear-gradient(90deg, var(--state-tone) 0 4px, transparent 4px 8px); opacity: 1; width: calc(var(--road) * var(--way) + 14px); transition: width 620ms cubic-bezier(.22, 1, .36, 1); }
  .status-complete .trail-dots.walked { width: calc(100% - 20px); }
  .trail-mascot { position: absolute; bottom: 7px; left: calc(var(--road) * var(--way)); width: 36px; height: 36px; margin-left: -5px; display: grid; place-items: end center; transition: left 620ms cubic-bezier(.22, 1, .36, 1); }
  .trail-flag { position: absolute; right: 0; bottom: 4px; fill: var(--state-tone); }.trail-flag .pole { fill: var(--workspace-muted); }
  .goal-now { margin-top: 8px; display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: baseline; gap: 10px; color: var(--workspace-text); font-size: 11.5px; font-weight: 580; }
  .goal-now span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.goal-now small { color: var(--workspace-muted); font-size: 11px; font-variant-numeric: tabular-nums; }
  .sr-only { position: absolute; width: 1px; height: 1px; padding: 0; overflow: hidden; clip: rect(0, 0, 0, 0); white-space: nowrap; border: 0; }

  @keyframes task-pop { 0%, 100% { transform: scale(1); } 40% { transform: scale(1.08); } }
  @keyframes task-nudge { 0% { transform: translateX(0); } 35% { transform: translateX(8px); } 70% { transform: translateX(-2px); } 100% { transform: translateX(0); } }
  @keyframes goal-breathe { 50% { opacity: .35; } }
  @media (prefers-reduced-motion: reduce) { .bookmark-panel { transition: opacity 100ms ease; transform: none; }.bookmark-name, .bookmark-trigger, .bookmark-trigger::after, .trail-mascot, .trail-dots.walked { transition-duration: 80ms; }.task-list li.settling, .settling .task-check, .goal-state.live i { animation: none; }.task-list li:not(.sr-only), .check-ring, .check-fill, .check-tick, .task-label { transition-duration: 80ms; } }
</style>
