<script lang="ts">
  import { onDestroy, onMount, tick } from "svelte";
  import { fade, fly, slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import type {
    AgentKind,
    IntegrationStatus,
    ScheduledTask,
    ScheduledTaskRun,
    ScheduleKind,
  } from "$lib/domain";
  import type { HubSession } from "$lib/hubProtocol";
  import type { Language } from "$lib/i18n";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import {
    deleteScheduledTask,
    listScheduledTaskRuns,
    listScheduledTasks,
    runScheduledTaskNow,
    saveScheduledTask,
    toggleScheduledTask,
  } from "$lib/lume";
  import {
    AUTOMATION_PRESETS,
    createScheduledTaskDraft,
    describeSchedule,
    formatAgo,
    formatNextRun,
    fromDateTimeLocalValue,
    localTimezoneOffsetMinutes,
    toDateTimeLocalValue,
    upcomingRuns,
    weekdayLabel,
    type AutomationPreset,
  } from "$lib/scheduledTasks";

  let {
    language = "en",
    defaultProject = "",
    sessions = [],
    integrations = [],
    sessionNameOf,
    onOpenSession,
    onClose,
  }: {
    language?: Language;
    defaultProject?: string;
    sessions: HubSession[];
    integrations: IntegrationStatus[];
    sessionNameOf: (session: HubSession) => string;
    onOpenSession: (sessionId: string) => void;
    onClose: () => void;
  } = $props();

  const pt = $derived(language === "pt-BR");
  const tr = (english: string, portuguese: string) => (pt ? portuguese : english);

  type Token = "when" | "target" | "agent" | "folder" | "chat";

  // The day rail shows the last few hours of runs and what is coming next.
  const RAIL_PAST_MS = 6 * 3_600_000;
  const RAIL_FUTURE_MS = 18 * 3_600_000;

  let tasks = $state<ScheduledTask[]>([]);
  let runs = $state<ScheduledTaskRun[]>([]);
  let loading = $state(true);
  let selectedId = $state<string | null>(null);
  let draft = $state<ScheduledTask | null>(null);
  let picking = $state(false);
  let openToken = $state<Token | null>(null);
  let saving = $state(false);
  let runningId = $state<string | null>(null);
  let confirmingDelete = $state(false);
  let error = $state("");
  let feedback = $state("");
  let nowMs = $state(Date.now());
  let promptField = $state<HTMLTextAreaElement | null>(null);
  let unlisten: UnlistenFn | null = null;
  let tickTimer: ReturnType<typeof setInterval> | null = null;
  let feedbackTimer: ReturnType<typeof setTimeout> | null = null;
  let deleteTimer: ReturnType<typeof setTimeout> | null = null;

  const selectedTask = $derived(tasks.find((task) => task.id === selectedId) ?? null);
  const selectedRuns = $derived(selectedId ? runs.filter((run) => run.taskId === selectedId).slice(0, 8) : []);
  const activeTasks = $derived(
    tasks
      .filter((task) => task.enabled)
      .sort((a, b) => (a.nextRunAt ?? Infinity) - (b.nextRunAt ?? Infinity)),
  );
  const pausedTasks = $derived(tasks.filter((task) => !task.enabled));
  const nextUp = $derived(activeTasks.find((task) => task.nextRunAt) ?? null);

  const launchableAgents = $derived.by(() => {
    const installed = integrations
      .filter((item) => item.installed && item.canLaunch)
      .map((item) => ({
        value: (item.kind === "claude" ? "claude_code" : item.kind) as AgentKind,
        label: item.label,
      }));
    if (installed.length) return installed;
    return [
      { value: "claude_code" as AgentKind, label: "Claude Code" },
      { value: "codex" as AgentKind, label: "Codex" },
      { value: "opencode" as AgentKind, label: "OpenCode" },
      { value: "omp" as AgentKind, label: "Oh My Pi" },
    ];
  });

  const promptableSessions = $derived(sessions.filter((session) => session.capabilities.canPrompt));

  // Folders the user already works in, so a project is one click away.
  const knownFolders = $derived.by(() => {
    const folders = [defaultProject, ...sessions.map((session) => session.workingDirectory ?? ""), ...tasks.map((task) => task.workingDirectory)];
    return [...new Set(folders.map((folder) => folder.trim()).filter(Boolean))].slice(0, 6);
  });

  const intervalPresets = [15, 30, 60, 120, 360];
  const timePresets = ["08:00", "09:00", "12:00", "18:00"];
  const scheduleKinds: { id: ScheduleKind; en: string; pt: string }[] = [
    { id: "daily", en: "Every day", pt: "Todo dia" },
    { id: "weekly", en: "Some days", pt: "Alguns dias" },
    { id: "interval", en: "Repeat", pt: "Repetir" },
    { id: "once", en: "Once", pt: "Uma vez" },
  ];

  const editableKeys = [
    "name", "prompt", "targetKind", "agent", "workingDirectory", "sessionId", "scheduleKind",
    "intervalMinutes", "timeOfDay", "weekdays", "runAt", "notifyMobile", "notifyDesktop",
  ] as const;
  const comparable = (task: ScheduledTask) => JSON.stringify(editableKeys.map((key) => task[key] ?? null));
  const dirty = $derived(Boolean(draft && (!draft.id || !selectedTask || comparable(draft) !== comparable(selectedTask))));

  const railStart = $derived(nowMs - RAIL_PAST_MS);
  const railEnd = $derived(nowMs + RAIL_FUTURE_MS);
  const railPercent = (at: number) => ((at - railStart) / (railEnd - railStart)) * 100;
  const railHours = $derived.by(() => {
    const marks: { at: number; label: string }[] = [];
    const first = new Date(railStart);
    first.setMinutes(0, 0, 0);
    for (let at = first.getTime() + 3_600_000; at < railEnd; at += 3_600_000) {
      const hour = new Date(at).getHours();
      if (hour % 3 === 0 && Math.abs(at - nowMs) > 45 * 60_000) marks.push({ at, label: `${String(hour).padStart(2, "0")}h` });
    }
    return marks;
  });
  const railUpcoming = $derived(
    tasks.flatMap((task) => upcomingRuns(task, nowMs, railEnd, 48).map((at) => ({ task, at }))),
  );
  const railPast = $derived(runs.filter((run) => run.startedAt >= railStart && run.startedAt <= nowMs));

  async function refresh() {
    try {
      const [loadedTasks, loadedRuns] = await Promise.all([listScheduledTasks(), listScheduledTaskRuns(undefined, 60)]);
      tasks = loadedTasks;
      runs = loadedRuns;
      if (selectedId && !loadedTasks.some((task) => task.id === selectedId)) {
        selectedId = null;
        draft = null;
      }
      if (!selectedId && !draft && !picking && loadedTasks.length) {
        const first = [...loadedTasks].sort((a, b) => Number(b.enabled) - Number(a.enabled))[0];
        selectedId = first.id;
        draft = cloneTask(first);
      }
    } catch (reason) {
      showError(reason);
    } finally {
      loading = false;
    }
  }

  function cloneTask(task: ScheduledTask): ScheduledTask {
    return { ...task, weekdays: [...(task.weekdays || [])], timezoneOffsetMinutes: localTimezoneOffsetMinutes() };
  }

  function showError(reason: unknown) {
    error = String(reason).replace(/^Error:\s*/, "");
    feedback = "";
  }

  function showFeedback(message: string) {
    error = "";
    feedback = message;
    if (feedbackTimer) clearTimeout(feedbackTimer);
    feedbackTimer = setTimeout(() => (feedback = ""), 3200);
  }

  function handleKeydown(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "s" && draft) {
      event.preventDefault();
      void handleSave();
    } else if (event.key === "Escape" && openToken) {
      event.stopPropagation();
      openToken = null;
    }
  }

  onMount(() => {
    void refresh();
    tickTimer = setInterval(() => (nowMs = Date.now()), 30_000);
    if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
      void listen("lume://scheduled-tasks-changed", () => void refresh()).then((fn) => (unlisten = fn));
    }
  });

  onDestroy(() => {
    if (tickTimer) clearInterval(tickTimer);
    if (feedbackTimer) clearTimeout(feedbackTimer);
    if (deleteTimer) clearTimeout(deleteTimer);
    unlisten?.();
  });

  function leaveDraft(): boolean {
    return !dirty || !draft?.prompt.trim() || window.confirm(tr("Discard the unsaved changes?", "Descartar as alterações não salvas?"));
  }

  function resetEditor() {
    openToken = null;
    confirmingDelete = false;
    error = "";
  }

  function selectTask(task: ScheduledTask) {
    if (task.id === selectedId && draft) return;
    if (!leaveDraft()) return;
    picking = false;
    selectedId = task.id;
    draft = cloneTask(task);
    resetEditor();
  }

  function showTemplates() {
    if (!leaveDraft()) return;
    picking = true;
    selectedId = null;
    draft = null;
    resetEditor();
  }

  async function startNew(preset?: AutomationPreset) {
    picking = false;
    selectedId = null;
    resetEditor();
    draft = createScheduledTaskDraft({
      workingDirectory: defaultProject || knownFolders[0] || "",
      agent: launchableAgents[0]?.value ?? "claude_code",
      preset,
      language,
    });
    await tick();
    if (!preset) promptField?.focus();
  }

  function discard() {
    if (selectedTask) {
      draft = cloneTask(selectedTask);
      resetEditor();
    } else if (tasks.length) {
      selectTask(tasks[0]);
    } else {
      draft = null;
      picking = true;
    }
  }

  function edit(patch: Partial<ScheduledTask>) {
    if (draft) draft = { ...draft, ...patch };
  }

  function toggleToken(token: Token) {
    openToken = openToken === token ? null : token;
  }

  async function pickFolder() {
    if (!draft) return;
    try {
      const picked = await openDialog({
        directory: true,
        multiple: false,
        defaultPath: draft.workingDirectory || defaultProject || undefined,
      });
      if (typeof picked === "string" && picked.trim()) {
        edit({ workingDirectory: picked.trim() });
        openToken = null;
      }
    } catch {
      // Cancelled, or not running in the desktop app.
    }
  }

  function toggleWeekday(day: number) {
    if (!draft) return;
    const days = new Set(draft.weekdays);
    if (days.has(day)) {
      if (days.size > 1) days.delete(day);
    } else {
      days.add(day);
    }
    edit({ weekdays: [...days].sort((a, b) => a - b) });
  }

  function nameFromPrompt(prompt: string): string {
    const words = prompt.trim().split(/\s+/).slice(0, 6).join(" ");
    return words.length < prompt.trim().length ? `${words}…` : words;
  }

  async function handleSave() {
    if (!draft || saving) return;
    if (!draft.prompt.trim()) {
      showError(tr("Write what the agent should do.", "Escreva o que o agente deve fazer."));
      promptField?.focus();
      return;
    }
    saving = true;
    try {
      const saved = await saveScheduledTask({
        ...draft,
        name: draft.name.trim() || nameFromPrompt(draft.prompt),
        timezoneOffsetMinutes: localTimezoneOffsetMinutes(),
      });
      const created = !draft.id;
      selectedId = saved.id;
      draft = cloneTask(saved);
      openToken = null;
      await refresh();
      showFeedback(created ? tr("Automation created.", "Automação criada.") : tr("Changes saved.", "Alterações salvas."));
    } catch (reason) {
      showError(reason);
    } finally {
      saving = false;
    }
  }

  async function handleToggle(task: ScheduledTask) {
    try {
      const updated = await toggleScheduledTask(task.id, !task.enabled);
      tasks = tasks.map((item) => (item.id === updated.id ? updated : item));
      if (draft && draft.id === updated.id) draft = { ...draft, enabled: updated.enabled, nextRunAt: updated.nextRunAt };
    } catch (reason) {
      showError(reason);
    }
  }

  async function handleRunNow(taskId: string) {
    if (runningId) return;
    runningId = taskId;
    try {
      const run = await runScheduledTaskNow(taskId);
      await refresh();
      if (run.status === "failed") showError(run.summary);
      else showFeedback(tr(`Started: ${run.summary}`, `Disparada: ${run.summary}`));
    } catch (reason) {
      showError(reason);
    } finally {
      runningId = null;
    }
  }

  async function handleDelete(taskId: string) {
    if (!confirmingDelete) {
      confirmingDelete = true;
      if (deleteTimer) clearTimeout(deleteTimer);
      deleteTimer = setTimeout(() => (confirmingDelete = false), 4000);
      return;
    }
    confirmingDelete = false;
    try {
      await deleteScheduledTask(taskId);
      selectedId = null;
      draft = null;
      await refresh();
      if (!tasks.length) picking = true;
      showFeedback(tr("Automation deleted.", "Automação excluída."));
    } catch (reason) {
      showError(reason);
    }
  }

  function formatClock(ms: number): string {
    return new Date(ms).toLocaleTimeString(language, { hour: "2-digit", minute: "2-digit" });
  }

  function formatDay(ms: number): string {
    const date = new Date(ms);
    const today = new Date(nowMs);
    const tomorrow = new Date(nowMs + 86_400_000);
    if (date.toDateString() === today.toDateString()) return tr("today", "hoje");
    if (date.toDateString() === tomorrow.toDateString()) return tr("tomorrow", "amanhã");
    return date.toLocaleDateString(language, { weekday: "short", day: "2-digit", month: "short" });
  }

  function folderBasename(path: string): string {
    return path.split(/[\\/]/).filter(Boolean).pop() || path;
  }

  function agentLabel(agent: AgentKind): string {
    return launchableAgents.find((item) => item.value === agent)?.label ?? agent;
  }

  function sessionLabel(sessionId: string | null | undefined): string {
    const session = promptableSessions.find((item) => item.id === sessionId);
    return session ? sessionNameOf(session) : "";
  }

  function intervalLabel(minutes: number): string {
    if (minutes % 60 === 0) {
      const hours = minutes / 60;
      return pt ? `${hours} ${hours === 1 ? "hora" : "horas"}` : `${hours} ${hours === 1 ? "hour" : "hours"}`;
    }
    return `${minutes} min`;
  }

  function taskRuns(taskId: string): ScheduledTaskRun[] {
    return runs.filter((run) => run.taskId === taskId).slice(0, 5).reverse();
  }

  function railLabel(name: string, at: number): string {
    return `${name} · ${formatDay(at)} ${formatClock(at)}`;
  }
</script>

<svelte:window onkeydown={handleKeydown} />

{#snippet phoneIcon()}
  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><rect x="6" y="2.5" width="12" height="19" rx="3" /><path d="M11 18.5h2" /></svg>
{/snippet}

{#snippet desktopIcon()}
  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><rect x="2.5" y="4" width="19" height="13" rx="2.5" /><path d="M9 21h6M12 17v4" /></svg>
{/snippet}

<section class="automations-stage" aria-label={tr("Scheduled automations", "Automações agendadas")} in:fade={{ duration: 160 }}>
  <header class="automations-header">
    <div class="header-title">
      <span class="header-badge"><LumeIcon name="clock" size={15} /></span>
      <h2>{tr("Automations", "Automações")}</h2>
      {#if nextUp?.nextRunAt}
        <button class="next-up" type="button" onclick={() => selectTask(nextUp)}>
          <span class="pulse"></span>
          <span class="next-up-copy">
            {tr("Next", "Próxima")} <strong>{nextUp.name}</strong>
          </span>
          <span class="next-up-when">{formatNextRun(nextUp.nextRunAt, nowMs, language)}</span>
        </button>
      {/if}
    </div>
    <div class="header-actions">
      <button class="new-btn" type="button" class:on={picking} onclick={showTemplates}>
        <LumeIcon name="plus" size={14} />
        <span>{tr("New", "Nova")}</span>
      </button>
      <button class="icon-btn" type="button" aria-label={tr("Close automations", "Fechar automações")} onclick={onClose}>
        <LumeIcon name="close" size={16} />
      </button>
    </div>
  </header>

  {#if tasks.length}
    <div class="day-rail" aria-label={tr("Runs in the last 6 hours and the next 18", "Execuções das últimas 6 horas e das próximas 18")}>
      <div class="rail-track">
        <div class="rail-past" style:width="{railPercent(nowMs)}%"></div>
        {#each railHours as mark (mark.at)}
          <span class="rail-hour" style:left="{railPercent(mark.at)}%">{mark.label}</span>
        {/each}
        <span class="rail-now" style:left="{railPercent(nowMs)}%"><span>{tr("now", "agora")}</span></span>
        {#each railPast as run (run.id)}
          <button
            type="button"
            class="rail-dot past"
            class:failed={run.status === "failed"}
            class:mine={run.taskId === selectedId}
            style:left="{railPercent(run.startedAt)}%"
            title={railLabel(run.taskName, run.startedAt)}
            aria-label={railLabel(run.taskName, run.startedAt)}
            onclick={() => { const task = tasks.find((item) => item.id === run.taskId); if (task) selectTask(task); }}
          ></button>
        {/each}
        {#each railUpcoming as item (item.task.id + item.at)}
          <button
            type="button"
            class="rail-dot next"
            class:mine={item.task.id === selectedId}
            style:left="{railPercent(item.at)}%"
            title={railLabel(item.task.name, item.at)}
            aria-label={railLabel(item.task.name, item.at)}
            onclick={() => selectTask(item.task)}
          ></button>
        {/each}
      </div>
    </div>
  {/if}

  <div class="automations-body" class:solo={!tasks.length}>
    {#if tasks.length}
      <aside class="tasks-list">
        {#each [{ key: "active", label: tr("Active", "Ativas"), items: activeTasks }, { key: "paused", label: tr("Paused", "Pausadas"), items: pausedTasks }] as group (group.key)}
          {#if group.items.length}
            <div class="group-label">{group.label} <span>{group.items.length}</span></div>
            {#each group.items as task (task.id)}
              <div class="task-row" class:selected={selectedId === task.id} class:paused={!task.enabled}>
                <button class="task-select" type="button" onclick={() => selectTask(task)}>
                  <span class="agent-tile"><BrandIcon name={task.agent} size={16} /></span>
                  <span class="task-copy">
                    <strong>{task.name}</strong>
                    <small>{describeSchedule(task, language)}</small>
                    {#if taskRuns(task.id).length}
                      <span class="run-trail" aria-hidden="true">
                        {#each taskRuns(task.id) as run (run.id)}
                          <i class:failed={run.status === "failed"}></i>
                        {/each}
                      </span>
                    {/if}
                  </span>
                  <span class="task-when" class:soon={task.enabled && task.nextRunAt && task.nextRunAt - nowMs < 3_600_000}>
                    {task.enabled ? formatNextRun(task.nextRunAt, nowMs, language) : ""}
                  </span>
                </button>
                <button
                  type="button"
                  role="switch"
                  aria-checked={task.enabled}
                  aria-label={task.enabled ? tr("Pause automation", "Pausar automação") : tr("Enable automation", "Ativar automação")}
                  class="ios-switch"
                  class:on={task.enabled}
                  onclick={() => void handleToggle(task)}
                >
                  <span class="thumb"></span>
                </button>
              </div>
            {/each}
          {/if}
        {/each}
      </aside>
    {/if}

    <main class="task-workspace">
      {#if loading}
        <div class="loading">{tr("Loading…", "Carregando…")}</div>
      {:else if !draft}
        <div class="templates" in:fly={{ y: 8, duration: 200, easing: cubicOut }}>
          <div class="templates-intro">
            {#if !tasks.length}
              <span class="intro-orb"><LumeIcon name="clock" size={22} /></span>
              <h3>{tr("Let your agents work on a schedule", "Deixe seus agentes trabalharem sozinhos")}</h3>
              <p>{tr("Pick a recipe or write your own. It runs on this computer while Lume is open and pings your phone when it fires.", "Escolha uma receita ou escreva a sua. Ela roda neste computador enquanto o Lume estiver aberto e avisa no celular quando disparar.")}</p>
            {:else}
              <h3>{tr("New automation", "Nova automação")}</h3>
              <p>{tr("Start from a recipe or from scratch.", "Comece de uma receita ou do zero.")}</p>
            {/if}
          </div>
          <div class="recipe-grid">
            {#each AUTOMATION_PRESETS as preset, index (preset.id)}
              <button class="recipe" type="button" style:--delay="{index * 40}ms" onclick={() => void startNew(preset)}>
                <span class="recipe-icon"><LumeIcon name={preset.icon} size={17} /></span>
                <strong>{pt ? preset.namePt : preset.nameEn}</strong>
                <p>{pt ? preset.promptPt : preset.promptEn}</p>
                <span class="recipe-when"><LumeIcon name="clock" size={11} />{describeSchedule(createScheduledTaskDraft({ preset, language }), language)}</span>
              </button>
            {/each}
            <button class="recipe blank" type="button" style:--delay="{AUTOMATION_PRESETS.length * 40}ms" onclick={() => void startNew()}>
              <span class="recipe-icon"><LumeIcon name="plus" size={17} /></span>
              <strong>{tr("From scratch", "Do zero")}</strong>
              <p>{tr("Write the prompt and pick when it runs.", "Escreva o prompt e escolha quando roda.")}</p>
            </button>
          </div>
          {#if tasks.length}
            <button class="text-btn" type="button" onclick={() => tasks[0] && selectTask(tasks[0])}>{tr("Back to my automations", "Voltar às minhas automações")}</button>
          {/if}
        </div>
      {:else}
        {#key draft.id || "new"}
          <form class="editor" onsubmit={(event) => { event.preventDefault(); void handleSave(); }} in:fly={{ y: 6, duration: 180, easing: cubicOut }}>
            <div class="editor-head">
              <input
                class="title-input"
                type="text"
                bind:value={draft.name}
                aria-label={tr("Automation name", "Nome da automação")}
                placeholder={tr("Untitled automation", "Automação sem nome")}
              />
              {#if draft.id}
                <div class="head-actions">
                  <button class="soft-btn" type="button" disabled={runningId === draft.id} onclick={() => draft?.id && void handleRunNow(draft.id)}>
                    <LumeIcon name="play" size={12} />
                    <span>{runningId === draft.id ? tr("Starting…", "Disparando…") : tr("Run now", "Rodar agora")}</span>
                  </button>
                  {#if selectedTask?.lastSessionId}
                    <button class="icon-btn" type="button" title={tr("Open last chat", "Abrir último chat")} aria-label={tr("Open last chat", "Abrir último chat")} onclick={() => selectedTask?.lastSessionId && onOpenSession(selectedTask.lastSessionId)}>
                      <LumeIcon name="external" size={14} />
                    </button>
                  {/if}
                  <button
                    class="icon-btn danger"
                    class:confirming={confirmingDelete}
                    type="button"
                    title={tr("Delete", "Excluir")}
                    aria-label={confirmingDelete ? tr("Click again to delete", "Clique de novo para excluir") : tr("Delete", "Excluir")}
                    onclick={() => draft?.id && void handleDelete(draft.id)}
                  >
                    <LumeIcon name="trash" size={14} />
                    {#if confirmingDelete}<span transition:fade={{ duration: 120 }}>{tr("Delete?", "Excluir?")}</span>{/if}
                  </button>
                </div>
              {/if}
            </div>

            {#if selectedTask}
              <div class="status-line">
                {#if selectedTask.enabled && selectedTask.nextRunAt}
                  <span class="status on"><i></i>{tr("Active", "Ativa")}</span>
                  <span>{tr("next", "próxima")} <strong>{formatDay(selectedTask.nextRunAt)} {formatClock(selectedTask.nextRunAt)}</strong> · {formatNextRun(selectedTask.nextRunAt, nowMs, language)}</span>
                {:else}
                  <span class="status"><i></i>{tr("Paused", "Pausada")}</span>
                {/if}
                {#if selectedTask.lastRunAt}
                  <span class:failed={selectedTask.lastRunStatus === "failed"}>
                    · {selectedTask.lastRunStatus === "failed" ? tr("last run failed", "última falhou") : tr("last ran", "última")} {formatAgo(selectedTask.lastRunAt, nowMs, language)}
                  </span>
                {/if}
              </div>
            {/if}

            <div class="recipe-card">
              <p class="sentence">
                <button type="button" class="token" class:open={openToken === "when"} onclick={() => toggleToken("when")}>
                  <LumeIcon name="clock" size={13} />{describeSchedule(draft, language)}
                </button><span>,</span>
                {#if draft.targetKind === "new_session"}
                  <button type="button" class="token quiet" class:open={openToken === "target"} onclick={() => toggleToken("target")}>{tr("start a new chat", "abrir um chat novo")}</button>
                  <span>{tr("with", "com")}</span>
                  <button type="button" class="token" class:open={openToken === "agent"} onclick={() => toggleToken("agent")}>
                    <BrandIcon name={draft.agent} size={14} />{agentLabel(draft.agent)}
                  </button>
                  <span>{tr("in", "em")}</span>
                  <button type="button" class="token" class:open={openToken === "folder"} class:missing={!draft.workingDirectory.trim()} onclick={() => toggleToken("folder")} title={draft.workingDirectory}>
                    <LumeIcon name="folder" size={13} />{draft.workingDirectory.trim() ? folderBasename(draft.workingDirectory) : tr("pick a folder", "escolher pasta")}
                  </button>
                {:else}
                  <button type="button" class="token quiet" class:open={openToken === "target"} onclick={() => toggleToken("target")}>{tr("continue the chat", "continuar o chat")}</button>
                  <button type="button" class="token" class:open={openToken === "chat"} class:missing={!sessionLabel(draft.sessionId)} onclick={() => toggleToken("chat")}>
                    {#if sessionLabel(draft.sessionId)}
                      <BrandIcon name={promptableSessions.find((item) => item.id === draft?.sessionId)?.agent ?? "unknown"} size={14} />{sessionLabel(draft.sessionId)}
                    {:else}
                      {tr("pick a chat", "escolher chat")}
                    {/if}
                  </button>
                {/if}
                <span>{tr("and ask:", "e pedir:")}</span>
              </p>

              {#if openToken}
                <div class="token-panel" transition:slide={{ duration: 180, easing: cubicOut }}>
                  {#if openToken === "when"}
                    <div class="pill-tabs" role="radiogroup" aria-label={tr("Frequency", "Frequência")}>
                      {#each scheduleKinds as kind (kind.id)}
                        <button type="button" role="radio" aria-checked={draft.scheduleKind === kind.id} class:active={draft.scheduleKind === kind.id} onclick={() => edit({ scheduleKind: kind.id })}>
                          {pt ? kind.pt : kind.en}
                        </button>
                      {/each}
                    </div>
                    {#if draft.scheduleKind === "interval"}
                      <div class="panel-row">
                        <span class="panel-label">{tr("Every", "A cada")}</span>
                        {#each intervalPresets as minutes (minutes)}
                          <button type="button" class="chip" class:active={draft.intervalMinutes === minutes} onclick={() => edit({ intervalMinutes: minutes })}>{intervalLabel(minutes)}</button>
                        {/each}
                        <label class="inline-number">
                          <input
                            type="number"
                            min="5"
                            max="10080"
                            value={draft.intervalMinutes ?? 60}
                            aria-label={tr("Minutes", "Minutos")}
                            oninput={(event) => {
                              const value = Number((event.currentTarget as HTMLInputElement).value);
                              if (Number.isFinite(value)) edit({ intervalMinutes: Math.max(5, Math.round(value)) });
                            }}
                          />
                          <span>min</span>
                        </label>
                      </div>
                    {:else if draft.scheduleKind === "once"}
                      <div class="panel-row">
                        <span class="panel-label">{tr("On", "Em")}</span>
                        <input
                          class="field"
                          type="datetime-local"
                          value={toDateTimeLocalValue(draft.runAt)}
                          oninput={(event) => {
                            const at = fromDateTimeLocalValue((event.currentTarget as HTMLInputElement).value);
                            if (at) edit({ runAt: at });
                          }}
                        />
                      </div>
                    {:else}
                      {#if draft.scheduleKind === "weekly"}
                        <div class="panel-row">
                          <span class="panel-label">{tr("On", "Em")}</span>
                          <div class="weekdays">
                            {#each [1, 2, 3, 4, 5, 6, 7] as day (day)}
                              <button type="button" class="day" class:active={draft.weekdays.includes(day)} onclick={() => toggleWeekday(day)}>
                                {weekdayLabel(day, language).slice(0, pt ? 3 : 2)}
                              </button>
                            {/each}
                          </div>
                        </div>
                      {/if}
                      <div class="panel-row">
                        <span class="panel-label">{tr("At", "Às")}</span>
                        <input
                          class="field time"
                          type="time"
                          value={draft.timeOfDay ?? "09:00"}
                          oninput={(event) => edit({ timeOfDay: (event.currentTarget as HTMLInputElement).value })}
                        />
                        {#each timePresets as time (time)}
                          <button type="button" class="chip" class:active={draft.timeOfDay === time} onclick={() => edit({ timeOfDay: time })}>{time}</button>
                        {/each}
                      </div>
                    {/if}
                  {:else if openToken === "target"}
                    <div class="choice-grid">
                      <button type="button" class="choice" class:active={draft.targetKind === "new_session"} onclick={() => { edit({ targetKind: "new_session" }); openToken = null; }}>
                        <LumeIcon name="plus" size={15} />
                        <strong>{tr("A new chat each time", "Um chat novo a cada vez")}</strong>
                        <small>{tr("Clean context on every run.", "Contexto limpo em toda execução.")}</small>
                      </button>
                      <button
                        type="button"
                        class="choice"
                        class:active={draft.targetKind === "existing_session"}
                        onclick={() => { edit({ targetKind: "existing_session", sessionId: draft?.sessionId || promptableSessions[0]?.id || null }); openToken = "chat"; }}
                      >
                        <LumeIcon name="steer" size={15} />
                        <strong>{tr("An open chat", "Um chat aberto")}</strong>
                        <small>{tr("Keeps the conversation going.", "Continua a mesma conversa.")}</small>
                      </button>
                    </div>
                  {:else if openToken === "agent"}
                    <div class="option-list">
                      {#each launchableAgents as agent (agent.value)}
                        <button type="button" class="option" class:active={draft.agent === agent.value} onclick={() => { edit({ agent: agent.value }); openToken = null; }}>
                          <BrandIcon name={agent.value} size={16} />
                          <span>{agent.label}</span>
                          {#if draft.agent === agent.value}<LumeIcon name="check" size={13} />{/if}
                        </button>
                      {/each}
                    </div>
                  {:else if openToken === "folder"}
                    <div class="option-list">
                      {#each knownFolders as folder (folder)}
                        <button type="button" class="option" class:active={draft.workingDirectory === folder} onclick={() => { edit({ workingDirectory: folder }); openToken = null; }} title={folder}>
                          <LumeIcon name="folder" size={14} />
                          <span>{folderBasename(folder)}</span>
                          <small>{folder}</small>
                        </button>
                      {/each}
                    </div>
                    <div class="panel-row">
                      <input class="field grow" type="text" bind:value={draft.workingDirectory} placeholder={tr("/path/to/project", "/caminho/do/projeto")} aria-label={tr("Project folder", "Pasta do projeto")} />
                      <button type="button" class="soft-btn" onclick={() => void pickFolder()}>
                        <LumeIcon name="folder" size={13} />
                        <span>{tr("Browse", "Escolher")}</span>
                      </button>
                    </div>
                  {:else if openToken === "chat"}
                    {#if promptableSessions.length}
                      <div class="option-list">
                        {#each promptableSessions as session (session.id)}
                          <button type="button" class="option" class:active={draft.sessionId === session.id} onclick={() => { edit({ sessionId: session.id }); openToken = null; }}>
                            <BrandIcon name={session.agent} size={16} />
                            <span>{sessionNameOf(session)}</span>
                            <small>{session.project}</small>
                          </button>
                        {/each}
                      </div>
                    {:else}
                      <p class="panel-hint">{tr("No chat Lume can write to is open right now.", "Nenhum chat em que o Lume possa escrever está aberto agora.")}</p>
                    {/if}
                  {/if}
                </div>
              {/if}

              <textarea
                bind:this={promptField}
                class="prompt"
                rows="5"
                bind:value={draft.prompt}
                aria-label={tr("Prompt", "Prompt")}
                placeholder={tr("What should the agent check, fix or summarize?", "O que o agente deve verificar, corrigir ou resumir?")}
              ></textarea>

              <div class="notify">
                <span>{tr("Let me know on", "Avisar no")}</span>
                <button type="button" class="notify-chip" class:on={draft.notifyMobile} aria-pressed={draft.notifyMobile} onclick={() => edit({ notifyMobile: !draft?.notifyMobile })}>
                  {@render phoneIcon()}{tr("Phone", "Celular")}
                </button>
                <button type="button" class="notify-chip" class:on={draft.notifyDesktop} aria-pressed={draft.notifyDesktop} onclick={() => edit({ notifyDesktop: !draft?.notifyDesktop })}>
                  {@render desktopIcon()}{tr("Desktop", "Desktop")}
                </button>
              </div>
            </div>

            {#if selectedRuns.length}
              <section class="history" aria-label={tr("Recent runs", "Execuções recentes")}>
                <h4>{tr("History", "Histórico")}</h4>
                <ol>
                  {#each selectedRuns as run (run.id)}
                    <li class:failed={run.status === "failed"}>
                      <i></i>
                      <span class="history-copy">
                        <strong>{run.summary}</strong>
                        <small>{formatDay(run.startedAt)} {formatClock(run.startedAt)} · {formatAgo(run.startedAt, nowMs, language)}</small>
                      </span>
                      {#if run.sessionId}
                        <button type="button" class="text-btn" onclick={() => run.sessionId && onOpenSession(run.sessionId)}>{tr("Open chat", "Abrir chat")}</button>
                      {/if}
                    </li>
                  {/each}
                </ol>
              </section>
            {/if}

            {#if dirty}
              <div class="save-bar" transition:fly={{ y: 14, duration: 180, easing: cubicOut }}>
                <span>{draft.id ? tr("Unsaved changes", "Alterações não salvas") : tr("New automation", "Nova automação")}</span>
                <kbd>{navigator.platform.includes("Mac") ? "⌘S" : "Ctrl S"}</kbd>
                <button type="button" class="text-btn" onclick={discard}>{draft.id ? tr("Discard", "Descartar") : tr("Cancel", "Cancelar")}</button>
                <button type="submit" class="save-btn" disabled={saving}>
                  <LumeIcon name="check" size={13} />
                  <span>{saving ? tr("Saving…", "Salvando…") : draft.id ? tr("Save", "Salvar") : tr("Create", "Criar")}</span>
                </button>
              </div>
            {/if}
          </form>
        {/key}
      {/if}

      {#if error || feedback}
        <div class="toast" class:error={Boolean(error)} role={error ? "alert" : "status"} transition:fly={{ y: 10, duration: 180 }}>
          <span>{error || feedback}</span>
          {#if error}
            <button type="button" class="icon-btn" aria-label={tr("Dismiss", "Dispensar")} onclick={() => (error = "")}><LumeIcon name="close" size={13} /></button>
          {/if}
        </div>
      {/if}
    </main>
  </div>
</section>

<style>
  .automations-stage {
    --auto-card: color-mix(in srgb, var(--workspace-raised) 70%, var(--workspace-bg));
    --auto-danger: #e05d5d;
    --auto-ok: #3fb97a;
    position: absolute;
    inset: 0;
    z-index: 12;
    display: flex;
    flex-direction: column;
    background: var(--workspace-bg);
    color: var(--workspace-text);
  }

  button {
    font: inherit;
    color: inherit;
  }

  /* Header */
  .automations-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 18px 10px 20px;
  }

  .header-title {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .header-badge {
    width: 28px;
    height: 28px;
    border-radius: 9px;
    display: grid;
    place-items: center;
    background: color-mix(in srgb, var(--workspace-accent) 16%, transparent);
    color: var(--workspace-accent);
    flex: 0 0 auto;
  }

  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 720;
    letter-spacing: -0.02em;
    color: var(--workspace-strong);
  }

  .next-up {
    margin-left: 8px;
    min-width: 0;
    height: 28px;
    padding: 0 11px 0 10px;
    border: 1px solid var(--workspace-line);
    border-radius: 999px;
    background: transparent;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 11.5px;
    color: var(--workspace-muted);
    cursor: pointer;
    transition: border-color 140ms ease, background-color 140ms ease;
  }

  .next-up:hover {
    border-color: color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line));
    background: color-mix(in srgb, var(--workspace-accent) 6%, transparent);
  }

  .next-up-copy {
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .next-up strong {
    color: var(--workspace-strong);
    font-weight: 650;
  }

  .next-up-when {
    color: var(--workspace-accent);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .pulse {
    position: relative;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--workspace-accent);
    flex: 0 0 auto;
  }

  .pulse::after {
    content: "";
    position: absolute;
    inset: -4px;
    border-radius: 50%;
    border: 1.5px solid var(--workspace-accent);
    opacity: 0;
    animation: pulse 2.2s ease-out infinite;
  }

  @keyframes pulse {
    0% { transform: scale(0.4); opacity: 0.8; }
    100% { transform: scale(1.4); opacity: 0; }
  }

  .header-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .new-btn {
    height: 30px;
    padding: 0 12px 0 10px;
    border-radius: 9px;
    border: 0;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    background: var(--workspace-accent);
    color: #fff;
    font-size: 12px;
    font-weight: 680;
    cursor: pointer;
    transition: filter 140ms ease, transform 110ms ease;
  }

  .new-btn:hover { filter: brightness(1.07); }
  .new-btn:active { transform: scale(0.97); }
  .new-btn.on { filter: brightness(0.9); }

  .icon-btn {
    min-width: 30px;
    height: 30px;
    padding: 0 7px;
    border-radius: 9px;
    border: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    background: transparent;
    color: var(--workspace-muted);
    font-size: 11.5px;
    font-weight: 650;
    cursor: pointer;
    transition: background-color 140ms ease, color 140ms ease;
  }

  .icon-btn:hover {
    background: var(--workspace-subtle);
    color: var(--workspace-strong);
  }

  .icon-btn.danger:hover,
  .icon-btn.danger.confirming {
    background: color-mix(in srgb, var(--auto-danger) 14%, transparent);
    color: var(--auto-danger);
  }

  /* Day rail */
  .day-rail {
    padding: 4px 22px 12px;
    border-bottom: 1px solid var(--workspace-line);
  }

  .rail-track {
    position: relative;
    height: 34px;
  }

  .rail-track::before {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    top: 12px;
    height: 2px;
    border-radius: 2px;
    background: var(--workspace-line);
  }

  .rail-past {
    position: absolute;
    left: 0;
    top: 12px;
    height: 2px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--workspace-muted) 45%, transparent);
  }

  .rail-hour {
    position: absolute;
    top: 20px;
    transform: translateX(-50%);
    font-size: 9.5px;
    font-weight: 600;
    color: var(--workspace-faint);
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }

  .rail-hour::before {
    content: "";
    position: absolute;
    left: 50%;
    top: -9px;
    width: 1px;
    height: 5px;
    background: var(--workspace-line);
  }

  .rail-now {
    position: absolute;
    top: 3px;
    width: 2px;
    height: 20px;
    margin-left: -1px;
    border-radius: 2px;
    background: var(--workspace-accent);
    pointer-events: none;
  }

  .rail-now span {
    position: absolute;
    top: 19px;
    left: 50%;
    transform: translateX(-50%);
    font-size: 9.5px;
    font-weight: 750;
    color: var(--workspace-accent);
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  .rail-dot {
    position: absolute;
    top: 13px;
    width: 10px;
    height: 10px;
    margin: -5px 0 0 -5px;
    padding: 0;
    border-radius: 50%;
    cursor: pointer;
    transition: transform 140ms ease, opacity 140ms ease;
  }

  .rail-dot:hover { transform: scale(1.35); z-index: 2; }

  .rail-dot.past {
    border: 2px solid var(--workspace-bg);
    background: var(--auto-ok);
  }

  .rail-dot.past.failed { background: var(--auto-danger); }

  .rail-dot.next {
    border: 2px solid color-mix(in srgb, var(--workspace-accent) 55%, var(--workspace-muted));
    background: var(--workspace-bg);
    opacity: 0.75;
  }

  .rail-dot.next.mine {
    border-color: var(--workspace-accent);
    background: var(--workspace-accent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--workspace-accent) 22%, transparent);
    opacity: 1;
    z-index: 1;
  }

  .rail-dot.past.mine {
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--workspace-muted) 30%, transparent);
    z-index: 1;
  }

  /* Body */
  .automations-body {
    min-height: 0;
    flex: 1;
    display: grid;
    grid-template-columns: 300px minmax(0, 1fr);
  }

  .automations-body.solo { grid-template-columns: minmax(0, 1fr); }

  .tasks-list {
    min-height: 0;
    overflow-y: auto;
    padding: 10px 10px 18px;
    border-right: 1px solid var(--workspace-line);
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .group-label {
    padding: 10px 8px 5px;
    font-size: 10.5px;
    font-weight: 720;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--workspace-faint);
  }

  .group-label span {
    margin-left: 3px;
    color: var(--workspace-muted);
  }

  .task-row {
    position: relative;
    display: flex;
    align-items: center;
    gap: 6px;
    padding-right: 10px;
    border-radius: 12px;
    transition: background-color 140ms ease;
  }

  .task-row:hover { background: color-mix(in srgb, var(--workspace-subtle) 70%, transparent); }

  .task-row.selected {
    background: color-mix(in srgb, var(--workspace-accent) 10%, var(--auto-card));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--workspace-accent) 30%, transparent);
  }

  .task-row.paused .task-select { opacity: 0.6; }

  .task-select {
    min-width: 0;
    flex: 1;
    padding: 10px 0 10px 10px;
    border: 0;
    background: transparent;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: start;
    gap: 10px;
    text-align: left;
    cursor: pointer;
  }

  .agent-tile {
    width: 30px;
    height: 30px;
    border-radius: 9px;
    display: grid;
    place-items: center;
    background: var(--auto-card);
    border: 1px solid var(--workspace-line);
  }

  .task-copy {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .task-copy strong {
    font-size: 12.5px;
    font-weight: 650;
    color: var(--workspace-strong);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .task-copy small {
    font-size: 11px;
    color: var(--workspace-muted);
  }

  .run-trail {
    display: flex;
    gap: 3px;
    margin-top: 3px;
  }

  .run-trail i {
    width: 12px;
    height: 4px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--auto-ok) 75%, transparent);
  }

  .run-trail i.failed { background: var(--auto-danger); }

  .task-when {
    padding-top: 1px;
    font-size: 11px;
    font-weight: 650;
    color: var(--workspace-muted);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }

  .task-when.soon { color: var(--workspace-accent); }

  .ios-switch {
    position: relative;
    width: 30px;
    height: 18px;
    padding: 0;
    border: 0;
    border-radius: 999px;
    background: color-mix(in srgb, var(--workspace-faint) 40%, transparent);
    cursor: pointer;
    flex: 0 0 auto;
    transition: background-color 180ms ease;
  }

  .ios-switch.on { background: var(--workspace-accent); }

  .ios-switch .thumb {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.25);
    transition: transform 200ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .ios-switch.on .thumb { transform: translateX(12px); }

  .task-workspace {
    position: relative;
    min-height: 0;
    overflow-y: auto;
    padding: 22px 28px 96px;
  }

  .loading {
    padding: 40px;
    text-align: center;
    font-size: 12px;
    color: var(--workspace-muted);
  }

  /* Templates */
  .templates {
    max-width: 760px;
    margin: 0 auto;
    display: grid;
    gap: 18px;
  }

  .automations-body.solo .templates { padding-top: 6vh; }

  .templates-intro {
    display: grid;
    gap: 6px;
  }

  .automations-body.solo .templates-intro {
    justify-items: center;
    text-align: center;
    margin-bottom: 8px;
  }

  .intro-orb {
    width: 48px;
    height: 48px;
    margin-bottom: 6px;
    border-radius: 16px;
    display: grid;
    place-items: center;
    color: var(--workspace-accent);
    background: radial-gradient(circle at 30% 25%, color-mix(in srgb, var(--workspace-accent) 30%, transparent), color-mix(in srgb, var(--workspace-accent) 8%, transparent));
    box-shadow: 0 0 0 1px color-mix(in srgb, var(--workspace-accent) 25%, transparent), 0 10px 30px -10px color-mix(in srgb, var(--workspace-accent) 60%, transparent);
  }

  .templates-intro h3 {
    margin: 0;
    font-size: 18px;
    font-weight: 740;
    letter-spacing: -0.02em;
    color: var(--workspace-strong);
  }

  .templates-intro p {
    margin: 0;
    max-width: 520px;
    font-size: 12.5px;
    line-height: 1.55;
    color: var(--workspace-muted);
  }

  .recipe-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 10px;
  }

  .recipe {
    min-height: 150px;
    padding: 14px;
    border-radius: 14px;
    border: 1px solid var(--workspace-line);
    background: var(--auto-card);
    text-align: left;
    display: flex;
    flex-direction: column;
    gap: 7px;
    cursor: pointer;
    animation: rise 320ms cubic-bezier(0.22, 1, 0.36, 1) both;
    animation-delay: var(--delay);
    transition: border-color 160ms ease, transform 160ms ease, box-shadow 160ms ease;
  }

  @keyframes rise {
    from { opacity: 0; transform: translateY(8px); }
  }

  .recipe:hover {
    transform: translateY(-2px);
    border-color: color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line));
    box-shadow: 0 12px 28px -18px color-mix(in srgb, var(--workspace-accent) 70%, transparent);
  }

  .recipe-icon {
    width: 32px;
    height: 32px;
    border-radius: 10px;
    display: grid;
    place-items: center;
    color: var(--workspace-accent);
    background: color-mix(in srgb, var(--workspace-accent) 13%, transparent);
  }

  .recipe strong {
    font-size: 13px;
    font-weight: 680;
    color: var(--workspace-strong);
  }

  .recipe p {
    margin: 0;
    font-size: 11.5px;
    line-height: 1.5;
    color: var(--workspace-muted);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .recipe-when {
    margin-top: auto;
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 10.5px;
    font-weight: 650;
    color: var(--workspace-muted);
  }

  .recipe.blank {
    border-style: dashed;
    background: transparent;
  }

  .recipe.blank .recipe-icon {
    color: var(--workspace-muted);
    background: var(--workspace-subtle);
  }

  .text-btn {
    justify-self: start;
    padding: 5px 8px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--workspace-accent);
    font-size: 11.5px;
    font-weight: 650;
    cursor: pointer;
  }

  .text-btn:hover { background: color-mix(in srgb, var(--workspace-accent) 10%, transparent); }

  /* Editor */
  .editor {
    max-width: 760px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .editor-head {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .title-input {
    min-width: 0;
    flex: 1;
    padding: 4px 0;
    border: 0;
    border-bottom: 1px solid transparent;
    background: transparent;
    color: var(--workspace-strong);
    font: inherit;
    font-size: 21px;
    font-weight: 740;
    letter-spacing: -0.025em;
    outline: 0;
  }

  .title-input:hover { border-bottom-color: var(--workspace-line); }
  .title-input:focus { border-bottom-color: var(--workspace-accent); }
  .title-input::placeholder { color: var(--workspace-faint); }

  .head-actions {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .soft-btn {
    height: 30px;
    padding: 0 11px;
    border-radius: 9px;
    border: 1px solid var(--workspace-line);
    background: var(--auto-card);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--workspace-strong);
    font-size: 12px;
    font-weight: 640;
    cursor: pointer;
    white-space: nowrap;
    transition: border-color 140ms ease, transform 110ms ease;
  }

  .soft-btn:hover { border-color: color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line)); }
  .soft-btn:active { transform: scale(0.97); }
  .soft-btn:disabled { opacity: 0.6; cursor: default; }

  .status-line {
    margin-top: -8px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--workspace-muted);
  }

  .status-line strong { color: var(--workspace-strong); font-weight: 650; }
  .status-line .failed { color: var(--auto-danger); }

  .status {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 8px 2px 7px;
    border-radius: 999px;
    background: var(--workspace-subtle);
    font-weight: 680;
  }

  .status i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--workspace-faint);
  }

  .status.on {
    background: color-mix(in srgb, var(--workspace-accent) 14%, transparent);
    color: var(--workspace-accent);
  }

  .status.on i { background: var(--workspace-accent); }

  .recipe-card {
    padding: 18px 18px 14px;
    border-radius: 16px;
    border: 1px solid var(--workspace-line);
    background: var(--auto-card);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .sentence {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 6px;
    font-size: 16px;
    line-height: 1.5;
    font-weight: 520;
    color: var(--workspace-muted);
  }

  .sentence > span:first-of-type { margin-left: -5px; }

  .token {
    height: 30px;
    padding: 0 10px;
    border: 1px solid color-mix(in srgb, var(--workspace-accent) 30%, var(--workspace-line));
    border-radius: 9px;
    background: color-mix(in srgb, var(--workspace-accent) 9%, transparent);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--workspace-strong);
    font-size: 14.5px;
    font-weight: 650;
    cursor: pointer;
    transition: background-color 140ms ease, border-color 140ms ease, box-shadow 140ms ease;
  }

  .token :global(svg) { flex: 0 0 auto; }

  .token:hover {
    background: color-mix(in srgb, var(--workspace-accent) 15%, transparent);
    border-color: color-mix(in srgb, var(--workspace-accent) 55%, var(--workspace-line));
  }

  .token.open {
    border-color: var(--workspace-accent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--workspace-accent) 18%, transparent);
  }

  .token.quiet {
    border-style: dashed;
    border-color: var(--workspace-line);
    background: transparent;
    color: var(--workspace-text);
    font-weight: 560;
  }

  .token.quiet:hover,
  .token.quiet.open { border-color: color-mix(in srgb, var(--workspace-accent) 55%, var(--workspace-line)); }

  .token.missing {
    border-style: dashed;
    border-color: color-mix(in srgb, #e0a23d 60%, transparent);
    background: color-mix(in srgb, #e0a23d 10%, transparent);
    color: #d69a35;
  }

  .token-panel {
    padding: 12px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--workspace-bg) 70%, transparent);
    border: 1px solid var(--workspace-line);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .pill-tabs {
    align-self: flex-start;
    display: inline-flex;
    gap: 2px;
    padding: 3px;
    border-radius: 10px;
    background: var(--workspace-subtle);
  }

  .pill-tabs button {
    height: 27px;
    padding: 0 12px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--workspace-muted);
    font-size: 11.5px;
    font-weight: 650;
    cursor: pointer;
  }

  .pill-tabs button.active {
    background: var(--workspace-raised);
    color: var(--workspace-strong);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.18);
  }

  .panel-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .panel-label {
    min-width: 34px;
    font-size: 11.5px;
    font-weight: 650;
    color: var(--workspace-muted);
  }

  .chip,
  .day {
    height: 28px;
    padding: 0 10px;
    border-radius: 8px;
    border: 1px solid var(--workspace-line);
    background: transparent;
    color: var(--workspace-muted);
    font-size: 11.5px;
    font-weight: 640;
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition: background-color 120ms ease, border-color 120ms ease, color 120ms ease;
  }

  .chip:hover,
  .day:hover { border-color: color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line)); }

  .chip.active,
  .day.active {
    border-color: transparent;
    background: var(--workspace-accent);
    color: #fff;
  }

  .weekdays { display: flex; gap: 4px; }

  .day {
    width: 38px;
    padding: 0;
    border-radius: 50%;
    height: 38px;
    text-transform: capitalize;
  }

  .field,
  .inline-number input {
    height: 30px;
    padding: 0 10px;
    border-radius: 8px;
    border: 1px solid var(--workspace-line);
    background: var(--workspace-bg);
    color: var(--workspace-strong);
    font: inherit;
    font-size: 12px;
    outline: 0;
  }

  .field:focus,
  .inline-number input:focus { border-color: var(--workspace-accent); }
  .field.time { width: 108px; font-variant-numeric: tabular-nums; }
  .field.grow { min-width: 0; flex: 1; }

  .inline-number {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    margin-left: 4px;
    font-size: 11.5px;
    color: var(--workspace-muted);
  }

  .inline-number input { width: 72px; }

  .choice-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .choice {
    padding: 12px;
    border-radius: 11px;
    border: 1px solid var(--workspace-line);
    background: transparent;
    text-align: left;
    display: grid;
    gap: 3px;
    color: var(--workspace-muted);
    cursor: pointer;
  }

  .choice strong { font-size: 12.5px; color: var(--workspace-strong); }
  .choice small { font-size: 11px; }

  .choice.active,
  .option.active {
    border-color: color-mix(in srgb, var(--workspace-accent) 55%, transparent);
    background: color-mix(in srgb, var(--workspace-accent) 9%, transparent);
    color: var(--workspace-accent);
  }

  .option-list {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 6px;
  }

  .option {
    min-width: 0;
    height: 38px;
    padding: 0 10px;
    border-radius: 10px;
    border: 1px solid var(--workspace-line);
    background: transparent;
    display: flex;
    align-items: center;
    gap: 8px;
    text-align: left;
    color: var(--workspace-muted);
    cursor: pointer;
  }

  .option:hover { border-color: color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line)); }

  .option span {
    font-size: 12px;
    font-weight: 650;
    color: var(--workspace-strong);
    white-space: nowrap;
  }

  .option small {
    min-width: 0;
    flex: 1;
    font-size: 10.5px;
    color: var(--workspace-faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    direction: rtl;
    text-align: left;
  }

  .panel-hint {
    margin: 0;
    font-size: 12px;
    color: var(--workspace-muted);
  }

  .prompt {
    width: 100%;
    min-height: 120px;
    padding: 12px 14px;
    border-radius: 12px;
    border: 1px solid var(--workspace-line);
    border-left: 3px solid color-mix(in srgb, var(--workspace-accent) 60%, transparent);
    background: var(--workspace-bg);
    color: var(--workspace-strong);
    font: inherit;
    font-size: 13px;
    line-height: 1.6;
    resize: vertical;
    outline: 0;
    box-sizing: border-box;
  }

  .prompt:focus { border-color: var(--workspace-accent); }
  .prompt::placeholder { color: var(--workspace-faint); }

  .notify {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: 11.5px;
    color: var(--workspace-muted);
  }

  .notify > span { margin-right: 2px; }

  .notify-chip {
    height: 28px;
    padding: 0 10px;
    border-radius: 999px;
    border: 1px solid var(--workspace-line);
    background: transparent;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--workspace-faint);
    font-size: 11.5px;
    font-weight: 650;
    cursor: pointer;
    text-decoration: line-through;
    text-decoration-color: color-mix(in srgb, var(--workspace-faint) 60%, transparent);
    transition: background-color 140ms ease, color 140ms ease, border-color 140ms ease;
  }

  .notify-chip.on {
    text-decoration: none;
    border-color: color-mix(in srgb, var(--workspace-accent) 40%, transparent);
    background: color-mix(in srgb, var(--workspace-accent) 11%, transparent);
    color: var(--workspace-accent);
  }

  /* History */
  .history h4 {
    margin: 4px 0 8px;
    font-size: 10.5px;
    font-weight: 720;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--workspace-faint);
  }

  .history ol {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
  }

  .history li {
    position: relative;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 7px 4px 7px 0;
  }

  .history li + li::before {
    content: "";
    position: absolute;
    left: 4px;
    top: -9px;
    width: 1px;
    height: 20px;
    background: var(--workspace-line);
  }

  .history li > i {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--auto-ok);
    flex: 0 0 auto;
  }

  .history li.failed > i { background: var(--auto-danger); }

  .history-copy {
    min-width: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .history-copy strong {
    font-size: 12px;
    font-weight: 600;
    color: var(--workspace-strong);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .history li.failed .history-copy strong { color: var(--auto-danger); }

  .history-copy small {
    font-size: 10.5px;
    color: var(--workspace-faint);
  }

  /* Save bar and toast */
  .save-bar {
    position: sticky;
    bottom: 0;
    z-index: 3;
    align-self: center;
    margin-top: 6px;
    padding: 6px 6px 6px 14px;
    border-radius: 14px;
    border: 1px solid var(--workspace-line);
    background: var(--workspace-raised);
    box-shadow: 0 16px 40px -16px rgba(0, 0, 0, 0.45);
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    font-weight: 600;
    color: var(--workspace-strong);
  }

  .save-bar kbd {
    padding: 1px 5px;
    border-radius: 5px;
    border: 1px solid var(--workspace-line);
    font-family: inherit;
    font-size: 10px;
    color: var(--workspace-faint);
  }

  .save-btn {
    height: 30px;
    padding: 0 13px;
    border: 0;
    border-radius: 9px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    background: var(--workspace-accent);
    color: #fff;
    font-size: 12px;
    font-weight: 700;
    cursor: pointer;
  }

  .save-btn:disabled { opacity: 0.7; }

  .toast {
    position: fixed;
    right: 24px;
    bottom: 22px;
    z-index: 20;
    max-width: 420px;
    padding: 9px 8px 9px 14px;
    border-radius: 12px;
    border: 1px solid color-mix(in srgb, var(--workspace-accent) 35%, var(--workspace-line));
    background: var(--workspace-raised);
    box-shadow: 0 14px 36px -16px rgba(0, 0, 0, 0.5);
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    font-weight: 600;
    color: var(--workspace-strong);
  }

  .toast.error {
    border-color: color-mix(in srgb, var(--auto-danger) 45%, transparent);
    color: var(--auto-danger);
  }

  @media (max-width: 860px) {
    .automations-body { grid-template-columns: 1fr; }
    .tasks-list { max-height: 34vh; border-right: 0; border-bottom: 1px solid var(--workspace-line); }
    .choice-grid { grid-template-columns: 1fr; }
    .next-up-copy { display: none; }
  }

  @media (prefers-reduced-motion: reduce) {
    .pulse::after,
    .recipe { animation: none; }
  }
</style>
