<script lang="ts">
  import { untrack } from "svelte";
  import { fade, slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import type { AgentKind, ScheduledTask } from "$lib/domain";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import {
    AUTOMATION_PRESETS, INTERVAL_PRESETS, SCHEDULE_KINDS, TIME_PRESETS, automationDiffers, createScheduledTaskDraft, describeSchedule,
    formatAgo, formatNextRun, fromDateTimeLocalValue, intervalLabel, localTimezoneOffsetMinutes, nameFromPrompt, toDateTimeLocalValue,
    toggledWeekdays, weekdayLabel, withEdits, type AutomationPreset,
  } from "$lib/scheduledTasks";
  import type { Automations } from "./automations.svelte";
  import { sessionName, type MobileClient } from "./client.svelte";

  /** One automation, over the whole screen: what it asks, when, where, and how its runs went. */
  let { client, store, task, dirty = $bindable(false), onClose, onOpenChat }: {
    client: MobileClient;
    store: Automations;
    /** Null for a new one, which starts from a recipe. */
    task: ScheduledTask | null;
    dirty?: boolean;
    onClose: () => void;
    onOpenChat: (id: string) => void;
  } = $props();

  const pt = $derived(client.language === "pt-BR");
  const copy = (value: ScheduledTask): ScheduledTask => ({ ...value, weekdays: [...value.weekdays] });

  let draft = $state<ScheduledTask | null>(untrack(() => (task ? copy(task) : null)));
  /** The automation as the draft started from it. */
  let base = $state.raw<ScheduledTask | null>(untrack(() => task));
  let otherFolder = $state(false);
  let saving = $state(false);
  let now = $state(Date.now());

  const saved = $derived(draft?.id ? store.tasks.find((item) => item.id === draft?.id) ?? null : null);
  const changed = $derived(Boolean(draft && base && automationDiffers(draft, base)));
  const runs = $derived(draft?.id ? store.runs.filter((run) => run.taskId === draft?.id).slice(0, 8) : []);
  const agents = $derived(store.agents.length ? store.agents : [
    { kind: "claude_code" as AgentKind, label: "Claude Code" },
    { kind: "codex" as AgentKind, label: "Codex" },
  ]);
  const chats = $derived(store.sessions.filter((session) => session.capabilities.canPrompt));
  const folders = $derived([...new Set([...store.folders, ...store.tasks.map((item) => item.workingDirectory.trim()).filter(Boolean)])].slice(0, 8));
  /** The phone may be in another timezone; the schedule follows the computer's clock. */
  const computerClock = $derived.by(() => {
    const offset = store.data?.timezoneOffsetMinutes;
    if (offset === undefined || offset === localTimezoneOffsetMinutes()) return "";
    const minutes = Math.abs(offset);
    return `UTC${offset < 0 ? "−" : "+"}${Math.floor(minutes / 60)}${minutes % 60 ? `:${String(minutes % 60).padStart(2, "0")}` : ""}`;
  });

  $effect(() => { dirty = changed; });

  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 20_000);
    return () => clearInterval(timer);
  });

  // A change made on the computer shows here, unless the phone has edits of its own.
  $effect(() => {
    const current = saved;
    untrack(() => {
      if (!current || current === base) return;
      if (!changed) draft = copy(current);
      if (!changed || !automationDiffers(current, base!)) base = current;
    });
  });

  function edit(patch: Partial<ScheduledTask>) {
    if (draft) draft = { ...draft, ...patch };
  }

  function start(preset?: AutomationPreset) {
    const fresh = createScheduledTaskDraft({ workingDirectory: folders[0] ?? "", agent: agents[0].kind, preset, language: client.language });
    base = fresh;
    draft = copy(fresh);
  }

  function folderName(path: string) {
    return path.split(/[\\/]/).filter(Boolean).at(-1) ?? path;
  }

  /** What is missing before it can be saved. */
  function missing(value: ScheduledTask): string {
    if (!value.prompt.trim()) return client.tr("Write what the agent should do.", "Escreva o que o agente deve fazer.");
    if (value.targetKind === "existing_session" && !value.sessionId) return client.tr("Choose the chat it continues.", "Escolha o chat que ela continua.");
    if (value.targetKind === "new_session" && !value.workingDirectory.trim()) return client.tr("Choose the project folder.", "Escolha a pasta do projeto.");
    if (value.scheduleKind === "once" && (value.runAt ?? 0) <= Date.now()) return client.tr("Choose a time that has not passed.", "Escolha um horário que ainda não passou.");
    return "";
  }

  async function save() {
    if (!draft || saving) return;
    const problem = missing(draft);
    if (problem) return client.showBanner(problem, "error");
    saving = true;
    const edited = { ...draft, name: draft.name.trim() || nameFromPrompt(draft.prompt) };
    const result = await store.save(saved ? withEdits(saved, edited) : edited);
    saving = false;
    if (!result) return;
    base = result;
    draft = copy(result);
    dirty = false;
    onClose();
  }

  async function remove() {
    if (!saved || !confirm(client.tr(`Delete "${saved.name}"?`, `Excluir "${saved.name}"?`))) return;
    if (!(await store.remove(saved))) return;
    dirty = false;
    onClose();
  }

  /** The open chat of a run, when it is still open. */
  function chatOf(sessionId: string | null | undefined) {
    return sessionId ? store.sessions.find((session) => session.rawSessionId === sessionId) ?? null : null;
  }

  function moment(at: number) {
    return new Date(at).toLocaleString(client.language, { weekday: "short", day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
  }
</script>

<section class="editor">
  <header class="top">
    <button class="back" type="button" aria-label={client.tr("Back", "Voltar")} onclick={onClose}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m14.5 6-6 6 6 6" /></svg></button>
    <strong>{draft?.id ? client.tr("Automation", "Automação") : client.tr("New automation", "Nova automação")}</strong>
    {#if draft && store.canEdit && (changed || !draft.id)}
      <button class="save" type="button" disabled={saving} onclick={() => void save()} in:fade={{ duration: 120 }}>{saving ? client.tr("Saving…", "Salvando…") : draft.id ? client.tr("Save", "Salvar") : client.tr("Create", "Criar")}</button>
    {/if}
  </header>

  <div class="scroll">
    {#if !draft}
      <p class="intro">{client.tr("Start from a recipe or write your own.", "Comece de uma receita ou escreva a sua.")}</p>
      <div class="recipes">
        {#each AUTOMATION_PRESETS as preset (preset.id)}
          <button class="recipe" type="button" onclick={() => start(preset)}>
            <span class="recipe-icon"><LumeIcon name={preset.icon} size={18} /></span>
            <span class="recipe-copy">
              <strong>{pt ? preset.namePt : preset.nameEn}</strong>
              <span>{pt ? preset.promptPt : preset.promptEn}</span>
              <small>{describeSchedule(createScheduledTaskDraft({ preset, language: client.language }), client.language)}</small>
            </span>
          </button>
        {/each}
        <button class="recipe" type="button" onclick={() => start()}>
          <span class="recipe-icon"><LumeIcon name="plus" size={18} /></span>
          <span class="recipe-copy"><strong>{client.tr("From scratch", "Do zero")}</strong><span>{client.tr("Write the prompt and choose when it runs.", "Escreva o prompt e escolha quando roda.")}</span></span>
        </button>
      </div>
    {:else}
      {#if saved}
        <div class="status">
          <span class:on={saved.enabled}><i></i>{saved.enabled ? client.tr("Active", "Ativa") : client.tr("Paused", "Pausada")}</span>
          <small>
            {#if saved.enabled && saved.nextRunAt}{client.tr("next", "próxima")} {formatNextRun(saved.nextRunAt, now, client.language)}{/if}
            {#if saved.lastRunAt}{saved.enabled && saved.nextRunAt ? " · " : ""}<em class:failed={saved.lastRunStatus === "failed"}>{saved.lastRunStatus === "failed" ? client.tr("last run failed", "a última falhou") : client.tr("last ran", "a última rodou")} {formatAgo(saved.lastRunAt, now, client.language)}</em>{/if}
          </small>
        </div>
        {#if store.canEdit}
          <div class="actions">
            <button class="run" type="button" disabled={Boolean(store.runningId) || changed} onclick={() => void store.run(saved)}><LumeIcon name="play" size={14} />{store.runningId === saved.id ? client.tr("Starting…", "Começando…") : client.tr("Run now", "Rodar agora")}</button>
            <button type="button" onclick={() => void store.toggle(saved)}>{saved.enabled ? client.tr("Pause", "Pausar") : client.tr("Turn on", "Ativar")}</button>
          </div>
          {#if changed}<p class="hint">{client.tr("Save the changes to run it with them.", "Salve as alterações para rodar com elas.")}</p>{/if}
        {/if}
      {/if}

      {#if draft.id && store.data && !saved}<p class="hint warn">{client.tr("This automation no longer exists on the computer.", "Esta automação não existe mais no computador.")}</p>{/if}

      <fieldset disabled={!store.canEdit}>
        <h2>{client.tr("What the agent does", "O que o agente faz")}</h2>
        <div class="group">
          <input class="name" type="text" maxlength="120" bind:value={draft.name} placeholder={client.tr("Name (optional)", "Nome (opcional)")} aria-label={client.tr("Automation name", "Nome da automação")} />
          <textarea rows="6" bind:value={draft.prompt} placeholder={client.tr("What should the agent check, fix or summarize?", "O que o agente deve verificar, corrigir ou resumir?")} aria-label={client.tr("Prompt", "Prompt")}></textarea>
        </div>

        <h2>{client.tr("When", "Quando")}</h2>
        <div class="group padded">
          <div class="segmented" role="radiogroup" aria-label={client.tr("Frequency", "Frequência")}>
            {#each SCHEDULE_KINDS as kind (kind.id)}
              <button class:on={draft.scheduleKind === kind.id} type="button" role="radio" aria-checked={draft.scheduleKind === kind.id} onclick={() => edit({ scheduleKind: kind.id })}>{pt ? kind.pt : kind.en}</button>
            {/each}
          </div>
          {#if draft.scheduleKind === "interval"}
            <div class="chips">
              {#each INTERVAL_PRESETS as minutes (minutes)}
                <button class:on={draft.intervalMinutes === minutes} type="button" onclick={() => edit({ intervalMinutes: minutes })}>{intervalLabel(minutes, client.language)}</button>
              {/each}
            </div>
            <label class="line"><span>{client.tr("Every", "A cada")}</span><span class="number"><input type="number" inputmode="numeric" min="5" max="10080" value={draft.intervalMinutes ?? 60} onchange={(event) => { const minutes = Math.round(Number(event.currentTarget.value)); edit({ intervalMinutes: Math.min(10080, Math.max(5, minutes || 60)) }); }} /> min</span></label>
          {:else if draft.scheduleKind === "once"}
            <label class="line"><span>{client.tr("On", "Em")}</span><input type="datetime-local" value={toDateTimeLocalValue(draft.runAt)} onchange={(event) => { const at = fromDateTimeLocalValue(event.currentTarget.value); if (at) edit({ runAt: at }); }} /></label>
          {:else}
            {#if draft.scheduleKind === "weekly"}
              <div class="days">
                {#each [1, 2, 3, 4, 5, 6, 7] as day (day)}
                  <button class:on={draft.weekdays.includes(day)} type="button" aria-pressed={draft.weekdays.includes(day)} onclick={() => draft && edit({ weekdays: toggledWeekdays(draft.weekdays, day) })}>{weekdayLabel(day, client.language)}</button>
                {/each}
              </div>
            {/if}
            <label class="line"><span>{client.tr("At", "Às")}</span><input type="time" value={draft.timeOfDay ?? "09:00"} onchange={(event) => { if (event.currentTarget.value) edit({ timeOfDay: event.currentTarget.value }); }} /></label>
            <div class="chips">
              {#each TIME_PRESETS as time (time)}
                <button class:on={draft.timeOfDay === time} type="button" onclick={() => edit({ timeOfDay: time })}>{time}</button>
              {/each}
            </div>
            {#if computerClock}<p class="hint">{client.tr(`In the computer's time (${computerClock}).`, `No horário do computador (${computerClock}).`)}</p>{/if}
          {/if}
        </div>

        <h2>{client.tr("Where", "Onde")}</h2>
        <div class="group padded">
          <div class="segmented" role="radiogroup" aria-label={client.tr("Chat", "Chat")}>
            <button class:on={draft.targetKind === "new_session"} type="button" role="radio" aria-checked={draft.targetKind === "new_session"} onclick={() => edit({ targetKind: "new_session" })}>{client.tr("New chat each time", "Chat novo a cada vez")}</button>
            <button class:on={draft.targetKind === "existing_session"} type="button" role="radio" aria-checked={draft.targetKind === "existing_session"} onclick={() => edit({ targetKind: "existing_session" })}>{client.tr("An open chat", "Um chat aberto")}</button>
          </div>
          {#if draft.targetKind === "new_session"}
            <span class="label">{client.tr("Agent", "Agente")}</span>
            <div class="chips">
              {#each agents as agent (agent.kind)}
                <button class:on={draft.agent === agent.kind} type="button" onclick={() => edit({ agent: agent.kind })}><BrandIcon name={agent.kind} size={15} />{agent.label}</button>
              {/each}
            </div>
            <span class="label">{client.tr("Project folder", "Pasta do projeto")}</span>
            <div class="options">
              {#each folders as folder (folder)}
                <button class:on={draft.workingDirectory === folder} type="button" onclick={() => { otherFolder = false; edit({ workingDirectory: folder }); }}>
                  <LumeIcon name="folder" size={16} /><span><strong>{folderName(folder)}</strong><small><bdi>{folder}</bdi></small></span>{#if draft.workingDirectory === folder}<LumeIcon name="check" size={16} />{/if}
                </button>
              {/each}
              {#if otherFolder || !folders.includes(draft.workingDirectory)}
                <input class="path" type="text" autocapitalize="off" autocomplete="off" spellcheck="false" bind:value={draft.workingDirectory} placeholder={client.tr("/path/on/the/computer", "/caminho/no/computador")} aria-label={client.tr("Project folder", "Pasta do projeto")} transition:slide={{ duration: 160, easing: cubicOut }} />
              {:else}
                <button type="button" onclick={() => { otherFolder = true; edit({ workingDirectory: "" }); }}><LumeIcon name="folder-plus" size={16} /><span><strong>{client.tr("Another folder", "Outra pasta")}</strong></span></button>
              {/if}
            </div>
          {:else}
            <div class="options">
              {#each chats as chat (chat.id)}
                <button class:on={draft.sessionId === chat.rawSessionId} type="button" onclick={() => edit({ sessionId: chat.rawSessionId })}>
                  <BrandIcon name={chat.agent} size={17} /><span><strong>{sessionName(chat)}</strong><small>{chat.project}</small></span>{#if draft.sessionId === chat.rawSessionId}<LumeIcon name="check" size={16} />{/if}
                </button>
              {:else}
                <p class="hint">{client.tr("No chat Lume can write to is open right now.", "Nenhum chat em que o Lume possa escrever está aberto agora.")}</p>
              {/each}
              {#if draft.sessionId && !chatOf(draft.sessionId)}<p class="hint warn">{client.tr("The chat it was set to continue is closed.", "O chat que ela continuava está fechado.")}</p>{/if}
            </div>
          {/if}
        </div>

        <h2>{client.tr("Let me know on", "Avisar no")}</h2>
        <div class="group">
          <button class="row" type="button" role="switch" aria-checked={draft.notifyMobile} onclick={() => draft && edit({ notifyMobile: !draft.notifyMobile })}><span>{client.tr("Phone", "Celular")}</span><i class:on={draft.notifyMobile} class="switch"></i></button>
          <button class="row" type="button" role="switch" aria-checked={draft.notifyDesktop} onclick={() => draft && edit({ notifyDesktop: !draft.notifyDesktop })}><span>{client.tr("Computer", "Computador")}</span><i class:on={draft.notifyDesktop} class="switch"></i></button>
        </div>
      </fieldset>

      {#if runs.length}
        <h2>{client.tr("History", "Histórico")}</h2>
        <div class="group">
          {#each runs as run (run.id)}
            {@const chat = chatOf(run.sessionId)}
            <div class="run-row" class:failed={run.status === "failed"}>
              <i></i>
              <span><strong>{run.summary}</strong><small>{moment(run.startedAt)}</small></span>
              {#if chat}<button type="button" onclick={() => onOpenChat(chat.id)}>{client.tr("Open chat", "Abrir chat")}</button>{/if}
            </div>
          {/each}
        </div>
      {/if}

      {#if saved && store.canEdit}
        <button class="delete" type="button" onclick={() => void remove()}><LumeIcon name="trash" size={15} />{client.tr("Delete automation", "Excluir automação")}</button>
      {/if}
    {/if}
  </div>
</section>

<style>
  .editor { height: 100%; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
  .top { min-height: calc(var(--safe-top) + 58px); padding: calc(var(--safe-top) + 8px) 12px 8px 6px; display: flex; align-items: center; gap: 6px; border-bottom: 1px solid var(--workspace-line); }
  .top strong { min-width: 0; flex: 1; color: var(--workspace-strong); font-size: 17px; font-weight: 740; }
  .back { width: 40px; height: 40px; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 12px; color: var(--workspace-strong); background: transparent; }
  .back svg { width: 24px; height: 24px; fill: none; stroke: currentColor; stroke-width: 2.2; stroke-linecap: round; stroke-linejoin: round; }
  .save { height: 38px; padding: 0 16px; border: 0; border-radius: 12px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 14px; font-weight: 720; }
  .save:disabled { opacity: .6; }
  .scroll { min-height: 0; padding: 14px 14px calc(var(--safe-bottom) + 28px); overflow-y: auto; overscroll-behavior: contain; }
  fieldset { min-width: 0; margin: 0; padding: 0; border: 0; }
  fieldset:disabled { opacity: .72; }
  h2 { margin: 22px 6px 9px; color: var(--workspace-muted); font-size: 14px; font-weight: 700; letter-spacing: -.005em; }
  .intro { margin: 0 4px 12px; color: var(--workspace-muted); font-size: 14px; }
  .recipes { display: grid; gap: 8px; }
  .recipe { width: 100%; padding: 14px; display: flex; align-items: flex-start; gap: 12px; border: 1px solid var(--workspace-line); border-radius: 18px; color: inherit; background: var(--mobile-card); text-align: left; }
  .recipe-icon { width: 38px; height: 38px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 12px; color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .recipe-copy { min-width: 0; display: grid; gap: 4px; }
  .recipe-copy strong { color: var(--workspace-strong); font-size: 15px; font-weight: 700; }
  .recipe-copy span { display: -webkit-box; overflow: hidden; color: var(--workspace-muted); font-size: 13px; line-height: 1.45; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .recipe-copy small { color: var(--workspace-accent); font-size: 12.5px; font-weight: 650; }
  .status { margin: 0 4px; display: flex; flex-wrap: wrap; align-items: center; gap: 4px 10px; }
  .status > span { display: inline-flex; align-items: center; gap: 6px; color: var(--workspace-muted); font-size: 13.5px; font-weight: 700; }
  .status > span.on { color: #57b380; }
  .status i { width: 8px; height: 8px; border-radius: 50%; background: currentColor; }
  .status small { color: var(--workspace-muted); font-size: 13px; }
  .status em { font-style: normal; }
  .status em.failed { color: #d06e66; }
  .actions { margin-top: 12px; display: flex; gap: 8px; }
  .actions button { height: 44px; padding: 0 16px; display: inline-flex; flex: 1; align-items: center; justify-content: center; gap: 7px; border: 1px solid var(--workspace-line); border-radius: 13px; color: var(--workspace-strong); background: var(--mobile-card); font-size: 14px; font-weight: 700; }
  .actions .run { border-color: transparent; color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .actions button:disabled { opacity: .5; }
  .group { overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 18px; background: var(--mobile-card); }
  .group.padded { padding: 12px; display: grid; gap: 12px; }
  .name { width: 100%; height: 48px; padding: 0 14px; border: 0; border-bottom: 1px solid var(--workspace-line); color: var(--workspace-strong); background: transparent; font-size: 16px; font-weight: 650; }
  .group > :is(input, textarea):focus-visible { outline: 0; }
  textarea { width: 100%; min-height: 128px; padding: 12px 14px; display: block; border: 0; color: var(--workspace-strong); background: transparent; font-size: 16px; line-height: 1.5; resize: none; field-sizing: content; }
  input::placeholder, textarea::placeholder { color: var(--workspace-faint); }
  .segmented { padding: 3px; display: flex; gap: 2px; border-radius: 13px; background: var(--workspace-subtle); }
  .segmented button { min-width: 0; min-height: 38px; padding: 0 6px; flex: 1 1 auto; border: 0; border-radius: 10px; color: var(--workspace-muted); background: transparent; font-size: 13px; font-weight: 680; }
  .segmented button.on { color: var(--workspace-strong); background: var(--workspace-raised); box-shadow: 0 1px 3px rgba(0, 0, 0, .18); }
  .chips { display: flex; flex-wrap: wrap; gap: 7px; }
  .chips button { height: 38px; padding: 0 13px; display: inline-flex; align-items: center; gap: 7px; border: 1px solid var(--workspace-line); border-radius: 999px; color: var(--workspace-muted); background: transparent; font-size: 13.5px; font-weight: 650; }
  .chips button.on, .days button.on { border-color: color-mix(in srgb, var(--workspace-accent) 48%, var(--workspace-line)); color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .days { display: grid; grid-template-columns: repeat(7, minmax(0, 1fr)); gap: 5px; }
  .days button { height: 42px; padding: 0; border: 1px solid var(--workspace-line); border-radius: 12px; color: var(--workspace-muted); background: transparent; font-size: 12.5px; font-weight: 680; }
  .line { min-height: 44px; display: flex; align-items: center; justify-content: space-between; gap: 12px; color: var(--workspace-strong); font-size: 15px; font-weight: 650; }
  .line input { height: 44px; padding: 0 12px; border: 1px solid var(--workspace-line); border-radius: 12px; color: var(--workspace-strong); background: var(--workspace-bg); font-size: 16px; font-variant-numeric: tabular-nums; }
  :global(.mobile-app.dark) .line input { color-scheme: dark; }
  .number { display: inline-flex; align-items: center; gap: 8px; color: var(--workspace-muted); font-size: 14px; }
  .number input { width: 88px; }
  .label { margin-top: 2px; color: var(--workspace-muted); font-size: 13px; font-weight: 680; }
  .options { display: grid; gap: 6px; }
  .options button { min-height: 50px; padding: 7px 12px; display: flex; align-items: center; gap: 11px; border: 1px solid transparent; border-radius: 13px; color: var(--workspace-muted); background: var(--workspace-bg); text-align: left; }
  .options button.on { border-color: color-mix(in srgb, var(--workspace-accent) 48%, var(--workspace-line)); color: var(--workspace-accent); }
  .options span { min-width: 0; display: grid; flex: 1; gap: 1px; }
  .options strong { overflow: hidden; color: var(--workspace-strong); font-size: 14.5px; font-weight: 670; text-overflow: ellipsis; white-space: nowrap; }
  /* A long path loses its start: the last folders tell them apart. */
  .options small { overflow: hidden; color: var(--workspace-muted); font-size: 12px; direction: rtl; text-align: left; text-overflow: ellipsis; white-space: nowrap; }
  .path { width: 100%; height: 48px; padding: 0 12px; border: 1px solid var(--workspace-line); border-radius: 13px; color: var(--workspace-strong); background: var(--workspace-bg); font: 15px var(--lume-font-code, monospace); }
  .hint { margin: 0 2px; color: var(--workspace-muted); font-size: 12.5px; line-height: 1.5; }
  .actions + .hint { margin-top: 8px; }
  .hint.warn { color: #d39a4c; }
  .row { width: 100%; min-height: 54px; padding: 0 14px; display: flex; align-items: center; justify-content: space-between; border: 0; border-bottom: 1px solid var(--workspace-line); color: var(--workspace-strong); background: transparent; font-size: 15px; font-weight: 650; }
  .row:last-child, .run-row:last-child { border-bottom: 0; }
  .switch { position: relative; width: 48px; height: 28px; border-radius: 999px; background: color-mix(in srgb, var(--workspace-muted) 35%, transparent); transition: background 220ms var(--ease-ios); }
  .switch::after { position: absolute; top: 3px; left: 3px; width: 22px; height: 22px; border-radius: 50%; background: #fff; box-shadow: 0 1px 4px rgba(0, 0, 0, .28); content: ""; transition: transform 240ms var(--ease-spring); }
  .switch.on { background: var(--workspace-accent); }
  .switch.on::after { transform: translateX(20px); }
  .run-row { min-height: 56px; padding: 9px 14px; display: flex; align-items: center; gap: 11px; border-bottom: 1px solid var(--workspace-line); }
  .run-row > i { width: 8px; height: 8px; flex: 0 0 auto; border-radius: 50%; background: #57b380; }
  .run-row.failed > i { background: #d06e66; }
  .run-row span { min-width: 0; display: grid; flex: 1; gap: 2px; }
  .run-row strong { color: var(--workspace-strong); font-size: 14px; font-weight: 620; line-height: 1.35; overflow-wrap: anywhere; }
  .run-row small { color: var(--workspace-muted); font-size: 12px; }
  .run-row button { height: 36px; padding: 0 11px; flex: 0 0 auto; border: 0; border-radius: 10px; color: var(--workspace-accent); background: var(--workspace-accent-soft); font-size: 13px; font-weight: 680; }
  .delete { width: 100%; height: 48px; margin-top: 24px; display: inline-flex; align-items: center; justify-content: center; gap: 8px; border: 1px solid color-mix(in srgb, #d0645c 36%, var(--workspace-line)); border-radius: 14px; color: #d76e66; background: transparent; font-size: 14.5px; font-weight: 700; }
</style>
