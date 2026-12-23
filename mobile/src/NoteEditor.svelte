<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { fade } from "svelte/transition";
  import type { SessionNote } from "$lib/domain";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import { renderSafeMarkdown } from "$lib/markdown.js";
  import { parseNoteTags, projectLabel, toggleTask } from "$lib/notes";
  import type { MobileClient } from "./client.svelte";
  import type { NoteDraft, NotePreview, Notes } from "./notes.svelte";
  import ScreenNotice from "./ScreenNotice.svelte";

  /** One note, over the whole screen: read as Markdown, or edited. */
  let { client, store, preview, dirty = $bindable(false), onClose, onOpenChat }: {
    client: MobileClient;
    store: Notes;
    /** The note as the list has it; null for a new one. */
    preview: NotePreview | null;
    dirty?: boolean;
    onClose: () => void;
    onOpenChat: (id: string) => void;
  } = $props();

  /** The note as the computer has it; null while it loads and for a new one. */
  let note = $state.raw<SessionNote | null>(null);
  let draft = $state<NoteDraft | null>(null);
  let editing = $state(false);
  let saving = $state(false);
  let error = $state("");
  /** The note changed on the computer while it was edited here. */
  let conflict = $state(false);
  let tagText = $state("");
  let bodyInput = $state<HTMLTextAreaElement | null>(null);

  const edited = $derived(Boolean(draft && (note
    ? draft.title !== note.title || draft.body !== note.body || draft.pinned !== note.pinned || draft.tags.join() !== (note.tags ?? []).join() || tagText.trim()
    : draft.title.trim() || draft.body.trim())));
  const chat = $derived(note?.nativeSessionId ? store.sessions.find((session) => session.nativeSessionId === note?.nativeSessionId) ?? null : null);
  const projects = $derived([...new Set([...(store.data?.projects ?? []), ...store.folders])]);

  $effect(() => { dirty = edited; });

  // A note in a file has a revision; one saved from a chat is told apart by its time.
  const version = (value: SessionNote) => value.revision ?? String(value.updatedAt);

  function show(value: SessionNote) {
    note = value;
    draft = { id: value.id, title: value.title, body: value.body, kind: value.kind, pinned: value.pinned, tags: [...(value.tags ?? [])], revision: value.revision };
    tagText = "";
    conflict = false;
  }

  async function load() {
    if (!preview) return;
    error = "";
    try {
      show(await store.open(preview.id));
    } catch (reason) {
      error = (reason as Error).message;
    }
  }

  /** Something changed on the computer: this note follows it, unless it has edits of its own. */
  async function follow() {
    if (!note || saving) return;
    try {
      const current = await store.open(note.id);
      if (saving || !note || version(current) === version(note)) return;
      if (edited) conflict = true;
      else show(current);
    } catch {
      // Deleted there, or offline: what is on screen stays.
    }
  }

  onMount(() => {
    if (preview) void load();
    else {
      draft = { title: "", body: "", kind: "note", pinned: false, tags: untrack(() => (store.tag ? [store.tag] : [])), project: untrack(() => store.project) };
      void edit();
    }
    return client.onEvent((event, computerId) => {
      if (computerId === store.id && event.type === "notes_changed") void follow();
    });
  });

  async function edit() {
    editing = true;
    await tick();
    bodyInput?.focus();
  }

  function commitTags() {
    if (draft && tagText.trim()) draft.tags = parseNoteTags(`${draft.tags.join(" ")} ${tagText}`);
    tagText = "";
  }

  async function save(overwrite = false) {
    if (!draft || saving) return;
    commitTags();
    if (!draft.body.trim()) return client.showBanner(client.tr("Write something first.", "Escreva alguma coisa primeiro."), "error");
    saving = true;
    const result = await store.save($state.snapshot(draft), overwrite);
    saving = false;
    if (result === "conflict") conflict = true;
    else if (result) {
      show(result);
      editing = false;
    }
  }

  /** The note of the computer again, without the edits made here. */
  async function reload() {
    if (!note) return;
    try {
      show(await store.open(note.id));
      editing = false;
    } catch (reason) {
      client.showBanner((reason as Error).message, "error");
    }
  }

  /** A checklist item touched while reading is saved at once. */
  async function touch(event: MouseEvent) {
    const box = event.target;
    if (!(box instanceof HTMLInputElement) || !box.classList.contains("md-task-box") || !draft) return;
    if (!store.canEdit || saving) return event.preventDefault();
    const before = draft.body;
    draft.body = toggleTask(before, Number(box.dataset.task));
    await save();
    if (edited && !conflict) draft.body = before;
  }

  async function togglePin() {
    if (!draft || saving) return;
    draft.pinned = !draft.pinned;
    if (!note || editing) return;
    await save();
    if (edited && !conflict && note) draft.pinned = note.pinned;
  }

  async function remove() {
    if (!note || !confirm(client.tr(`Delete "${note.title}"?`, `Excluir "${note.title}"?`))) return;
    if (!(await store.remove(note.id))) return;
    dirty = false;
    note = null;
    draft = null;
    onClose();
  }
</script>

<section class="editor">
  <header class="top">
    <button class="icon" type="button" aria-label={client.tr("Back", "Voltar")} onclick={onClose}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m14.5 6-6 6 6 6" /></svg></button>
    <strong>{note || preview ? (note ?? preview)?.kind === "plan" ? client.tr("Plan", "Plano") : client.tr("Note", "Nota") : client.tr("New note", "Nova nota")}</strong>
    {#if draft && store.canEdit}
      <button class="icon" class:on={draft.pinned} type="button" aria-pressed={draft.pinned} aria-label={draft.pinned ? client.tr("Unpin", "Desafixar") : client.tr("Pin to the top", "Fixar no topo")} onclick={() => void togglePin()}><LumeIcon name={draft.pinned ? "pin-off" : "pin"} size={18} /></button>
      {#if note}<button class="icon danger" type="button" aria-label={client.tr("Delete", "Excluir")} onclick={() => void remove()}><LumeIcon name="trash" size={18} /></button>{/if}
      {#if editing}
        <button class="save" type="button" disabled={saving} onclick={() => void save()}>{saving ? client.tr("Saving…", "Salvando…") : client.tr("Save", "Salvar")}</button>
      {:else}
        <button class="save quiet" type="button" onclick={() => void edit()}>{client.tr("Edit", "Editar")}</button>
      {/if}
    {/if}
  </header>

  {#if conflict}
    <div class="conflict" role="alert">
      <span>{client.tr("This note changed on the computer while you edited it here.", "Esta nota mudou no computador enquanto você editava aqui.")}</span>
      <button type="button" onclick={() => void reload()}>{client.tr("Use the computer's", "Usar a do computador")}</button>
      <button type="button" onclick={() => void save(true)}>{client.tr("Keep mine", "Manter a minha")}</button>
    </div>
  {/if}

  {#if error}
    <div class="scroll"><ScreenNotice title={client.tr("Could not open the note", "Não foi possível abrir a nota")} text={error} action={client.tr("Try again", "Tentar de novo")} onAction={() => void load()} /></div>
  {:else if !draft}
    <div class="scroll" aria-busy="true">
      <h1>{preview?.title}</h1>
      <div class="loading">{#each [92, 78, 86, 60, 74] as width (width)}<span class="skel" style:width="{width}%"></span>{/each}</div>
    </div>
  {:else if editing}
    <div class="form">
      <input class="title" type="text" maxlength="120" bind:value={draft.title} placeholder={client.tr("Title", "Título")} aria-label={client.tr("Title", "Título")} />
      <div class="tags">
        {#each draft.tags as tag (tag)}
          <button type="button" aria-label={client.tr(`Remove tag ${tag}`, `Remover a tag ${tag}`)} onclick={() => { if (draft) draft.tags = draft.tags.filter((item) => item !== tag); }}>#{tag}<LumeIcon name="close" size={11} /></button>
        {/each}
        <input
          type="text"
          autocapitalize="off"
          enterkeyhint="done"
          bind:value={tagText}
          oninput={() => { if (/[\s,]$/.test(tagText)) commitTags(); }}
          onkeydown={(event) => { if (event.key === "Enter") { event.preventDefault(); commitTags(); } }}
          onblur={commitTags}
          placeholder={client.tr("Add tags", "Adicionar tags")}
          aria-label={client.tr("Tags", "Tags")}
        />
      </div>
      {#if !note && projects.length}
        <label class="project"><LumeIcon name="folder" size={15} />
          <select bind:value={draft.project} aria-label={client.tr("Project", "Projeto")}>
            <option value="">{client.tr("No project", "Sem projeto")}</option>
            {#each projects as project (project)}<option value={project}>{projectLabel(project)}</option>{/each}
          </select>
        </label>
      {/if}
      <textarea bind:this={bodyInput} bind:value={draft.body} placeholder={client.tr("Write in Markdown…", "Escreva em Markdown…")} aria-label={client.tr("Note", "Nota")}></textarea>
    </div>
  {:else if note}
    <div class="scroll" in:fade={{ duration: 140 }}>
      <h1>{draft.title}</h1>
      <p class="facts">
        {#if note.project}<span>{projectLabel(note.project)}</span>{/if}
        {#each draft.tags as tag (tag)}<span class="tag">#{tag}</span>{/each}
        <span>{new Date(note.updatedAt).toLocaleString(client.language, { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" })}</span>
      </p>
      {#if note.promptExcerpt || note.nativeSessionId}
        <div class="linked">
          <span>{note.promptExcerpt ? client.tr(`From the prompt “${note.promptExcerpt}”`, `Do prompt “${note.promptExcerpt}”`) : client.tr("Saved from a chat", "Salva a partir de um chat")}</span>
          {#if chat}<button type="button" onclick={() => onOpenChat(chat.id)}>{client.tr("Open chat", "Abrir chat")}</button>{/if}
        </div>
      {/if}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="markdown-content" onclick={(event) => void touch(event)}>{@html renderSafeMarkdown(draft.body, { interactiveTasks: store.canEdit })}</div>
    </div>
  {/if}
</section>

<style>
  .editor { height: 100%; display: flex; flex-direction: column; }
  .top { min-height: calc(var(--safe-top) + 58px); padding: calc(var(--safe-top) + 8px) 12px 8px 6px; display: flex; flex: 0 0 auto; align-items: center; gap: 4px; border-bottom: 1px solid var(--workspace-line); }
  .top strong { min-width: 0; margin-left: 2px; flex: 1; overflow: hidden; color: var(--workspace-strong); font-size: 17px; font-weight: 740; text-overflow: ellipsis; white-space: nowrap; }
  .icon { width: 40px; height: 40px; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 12px; color: var(--workspace-muted); background: transparent; }
  .icon.on { color: var(--workspace-accent); }
  .icon.danger { color: #d76e66; }
  .icon > svg { width: 24px; height: 24px; fill: none; stroke: var(--workspace-strong); stroke-width: 2.2; stroke-linecap: round; stroke-linejoin: round; }
  .save { height: 38px; margin-left: 5px; padding: 0 15px; flex: 0 0 auto; border: 0; border-radius: 12px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 14px; font-weight: 720; }
  .save.quiet { color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .save:disabled { opacity: .6; }
  .conflict { padding: 11px 14px; display: flex; flex: 0 0 auto; flex-wrap: wrap; gap: 8px; color: var(--workspace-strong); background: color-mix(in srgb, #d49a2a 16%, transparent); font-size: 13.5px; line-height: 1.4; }
  .conflict span { width: 100%; }
  .conflict button { height: 38px; padding: 0 13px; flex: 1; border: 1px solid var(--workspace-line); border-radius: 11px; color: var(--workspace-strong); background: var(--workspace-raised); font-size: 13px; font-weight: 700; }
  .scroll { min-height: 0; padding: 18px 18px calc(var(--safe-bottom) + 32px); flex: 1; overflow-y: auto; overscroll-behavior: contain; }
  h1 { margin: 0; color: var(--workspace-strong); font-size: 22px; font-weight: 760; line-height: 1.25; letter-spacing: -.02em; overflow-wrap: anywhere; }
  .loading { margin-top: 18px; display: grid; gap: 12px; }
  .loading .skel { height: 13px; }
  .facts { margin: 8px 0 16px; display: flex; flex-wrap: wrap; gap: 4px 10px; color: var(--workspace-muted); font-size: 12.5px; }
  .facts .tag { color: var(--workspace-accent); font-weight: 650; }
  .linked { min-height: 44px; margin-bottom: 16px; padding: 8px 8px 8px 13px; display: flex; align-items: center; gap: 10px; border-radius: 13px; color: var(--workspace-muted); background: var(--workspace-subtle); font-size: 13px; line-height: 1.4; }
  .linked span { min-width: 0; display: -webkit-box; flex: 1; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .linked button { height: 34px; padding: 0 11px; flex: 0 0 auto; border: 0; border-radius: 10px; color: var(--workspace-accent); background: var(--workspace-raised); font-size: 13px; font-weight: 700; }
  .markdown-content { color: var(--workspace-text); }
  .markdown-content :global(:is(h1, h2, h3, h4)) { margin: 1.1em 0 .45em; color: var(--workspace-strong); font-size: 16px; font-weight: 740; line-height: 1.3; }
  .markdown-content :global(h1) { font-size: 20px; }
  .markdown-content :global(h2) { font-size: 18px; }
  .markdown-content :global(:first-child) { margin-top: 0; }
  .markdown-content :global(.md-task) { padding: 5px 0; list-style: none; }
  .markdown-content :global(.md-task-box) { position: relative; width: 22px; height: 22px; margin: 0 9px 0 -28px; border: 2px solid var(--workspace-faint); border-radius: 7px; background: transparent; vertical-align: -5px; appearance: none; transition: background 140ms var(--ease-ios), border-color 140ms var(--ease-ios); }
  .markdown-content :global(.md-task-box::before) { position: absolute; inset: -11px; content: ""; }
  .markdown-content :global(.md-task-box::after) { position: absolute; top: 2px; left: 6px; width: 4px; height: 9px; border: solid #fff; border-width: 0 2.2px 2.2px 0; content: ""; opacity: 0; transform: rotate(43deg); }
  .markdown-content :global(.md-task-box:checked) { border-color: var(--workspace-accent); background: var(--workspace-accent); }
  .markdown-content :global(.md-task-box:checked::after) { opacity: 1; }
  .form { min-height: 0; padding: 10px 0 var(--safe-bottom); display: flex; flex: 1; flex-direction: column; }
  .form > * { flex: 0 0 auto; }
  /* The caret says where the writing goes; a ring around a field as wide as the screen would cut it in two. */
  .form :is(input, textarea):focus-visible { outline: 0; }
  .title { height: 46px; padding: 0 18px; border: 0; color: var(--workspace-strong); background: transparent; font-size: 20px; font-weight: 740; letter-spacing: -.015em; }
  .tags { padding: 0 18px 8px; display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .tags button { height: 30px; padding: 0 9px 0 11px; display: inline-flex; align-items: center; gap: 5px; border: 0; border-radius: 999px; color: var(--workspace-accent); background: var(--workspace-accent-soft); font-size: 13px; font-weight: 650; }
  .tags input { min-width: 120px; height: 34px; padding: 0; flex: 1; border: 0; color: var(--workspace-strong); background: transparent; font-size: 16px; }
  .project { height: 40px; margin: 0 18px 8px; padding: 0 12px; display: flex; align-items: center; gap: 8px; border-radius: 12px; color: var(--workspace-muted); background: var(--workspace-subtle); }
  .project select { min-width: 0; height: 100%; flex: 1; border: 0; color: var(--workspace-strong); background: transparent; font-size: 14px; font-weight: 650; outline: 0; }
  .project option { color: var(--workspace-strong); background: var(--workspace-raised); }
  textarea { min-height: 0; padding: 14px 18px 24px; flex: 1 1 auto; border: 0; border-top: 1px solid var(--workspace-line); color: var(--workspace-text); background: transparent; font: inherit; font-size: 16px; line-height: 1.6; resize: none; }
  .form > textarea { flex: 1 1 0; }
  input::placeholder, textarea::placeholder { color: var(--workspace-faint); }
</style>
