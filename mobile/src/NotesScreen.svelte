<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { fade } from "svelte/transition";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import { filterNotes, noteExcerpt, noteTags, projectLabel } from "$lib/notes";
  import type { MobileClient } from "./client.svelte";
  import ComputerChips from "./ComputerChips.svelte";
  import type { NotePreview, Notes } from "./notes.svelte";
  import ScreenNotice from "./ScreenNotice.svelte";

  /** The computer's notes and saved plans, by kind, project, tag and text. */
  let { client, store, onOpen }: { client: MobileClient; store: Notes; onOpen: (note: NotePreview | null) => void } = $props();

  const listed = $derived(store.data?.notes ?? []);
  const shown = $derived(filterNotes(listed, { tag: store.tag }) as NotePreview[]);
  const tags = $derived([...new Set([...(store.tag ? [store.tag] : []), ...noteTags(listed)])].slice(0, 14));
  const kinds = $derived([
    { value: "" as const, label: client.tr("All", "Todas") },
    { value: "note" as const, label: client.tr("Notes", "Notas") },
    { value: "plan" as const, label: client.tr("Plans", "Planos") },
  ]);

  // The computer narrows by kind, project and text. Typing waits for a pause; the rest asks at once.
  let searched = "";
  $effect(() => {
    void store.id; void store.kind; void store.project;
    const query = store.query.trim();
    if (!store.online || !store.supported) return;
    const timer = setTimeout(() => { searched = query; untrack(() => void store.load()); }, query === searched ? 0 : 250);
    return () => clearTimeout(timer);
  });

  onMount(() => client.onEvent((event, computerId) => {
    if (computerId === store.id && event.type === "notes_changed") void store.load();
  }));

  function when(at: number) {
    const date = new Date(at);
    const today = date.toDateString() === new Date().toDateString();
    return date.toLocaleString(client.language, today ? { hour: "2-digit", minute: "2-digit" } : { day: "2-digit", month: "short" });
  }

  function clearFilters() {
    store.query = "";
    store.kind = "";
    store.project = "";
    store.tag = "";
  }
</script>

<section class="screen">
  <header class="top">
    <h1>{client.tr("Notes", "Notas")}</h1>
    {#if store.supported && store.canEdit}
      <button class="new" type="button" onclick={() => onOpen(null)}><LumeIcon name="plus" size={16} />{client.tr("New", "Nova")}</button>
    {/if}
  </header>
  <div class="scroll">
    <ComputerChips {client} selected={store.id} onSelect={(id) => store.choose(id)} />
    {#if store.supported && store.data && (store.data.projects.length || store.data.total || store.filtered)}
      <div class="filters">
        <label class="search"><LumeIcon name="search" size={16} /><input type="search" enterkeyhint="search" bind:value={store.query} placeholder={client.tr("Search notes", "Buscar notas")} aria-label={client.tr("Search notes", "Buscar notas")} /></label>
        <div class="line">
          <div class="segmented" role="tablist" aria-label={client.tr("Kind", "Tipo")}>
            {#each kinds as item (item.value)}
              <button class:on={store.kind === item.value} type="button" role="tab" aria-selected={store.kind === item.value} onclick={() => (store.kind = item.value)}>{item.label}</button>
            {/each}
          </div>
          {#if store.data.projects.length > 1 || store.project}
            <select class:on={Boolean(store.project)} bind:value={store.project} aria-label={client.tr("Project", "Projeto")}>
              <option value="">{client.tr("Every project", "Todos os projetos")}</option>
              {#each store.data.projects as project (project)}<option value={project}>{projectLabel(project)}</option>{/each}
            </select>
          {/if}
        </div>
        {#if tags.length}
          <div class="tags" role="group" aria-label={client.tr("Tags", "Tags")}>
            {#each tags as tag (tag)}
              <button class:on={store.tag === tag} type="button" aria-pressed={store.tag === tag} onclick={() => (store.tag = store.tag === tag ? "" : tag)}>#{tag}</button>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
    <div class="content">
      {#if !store.supported}
        <ScreenNotice title={client.tr("Update Lume on your computer", "Atualize o Lume no computador")} text={client.tr("The version there does not show notes on the phone yet.", "A versão de lá ainda não mostra as notas no celular.")} />
      {:else if !store.data && store.offline}
        <ScreenNotice title={client.tr("The computer is offline", "O computador está desconectado")} text={client.tr("This list comes from Lume on your computer. It shows up as soon as the phone connects again.", "Esta lista vem do Lume no computador. Ela aparece assim que o celular conectar de novo.")} />
      {:else if !store.data && store.error && !store.loading}
        <ScreenNotice title={client.tr("Could not load the notes", "Não foi possível carregar as notas")} text={store.error} action={client.tr("Try again", "Tentar de novo")} onAction={() => void store.load()} />
      {:else if !store.data}
        <div class="list" aria-busy="true" aria-label={client.tr("Loading notes", "Carregando notas")}>
          {#each [54, 68, 42, 60] as width (width)}
            <div class="note waiting"><span class="skel" style:width="{width}%" style:height="14px"></span><span class="skel" style:width="94%" style:height="11px"></span><span class="skel" style:width="34%" style:height="10px"></span></div>
          {/each}
        </div>
      {:else if shown.length}
        <div class="list">
          {#each shown as note (note.id)}
            <button class="note" type="button" onclick={() => onOpen(note)} in:fade={{ duration: 160 }}>
              <span class="title">
                {#if note.agent}<BrandIcon name={note.agent} size={15} />{/if}
                <strong>{note.title}</strong>
                {#if note.pinned}<LumeIcon name="pin" size={13} />{/if}
              </span>
              <span class="excerpt">{noteExcerpt(note.body, 160)}</span>
              <span class="meta">
                {#if note.kind === "plan"}<b class="plan">{client.tr("Plan", "Plano")}</b>{/if}
                {#if note.tasks}<b class="tasks" class:complete={note.tasks.done === note.tasks.total}><LumeIcon name="check" size={11} />{note.tasks.done}/{note.tasks.total}</b>{/if}
                {#if note.project}<em>{projectLabel(note.project)}</em>{/if}
                {#each (note.tags ?? []).slice(0, 2) as tag (tag)}<em class="tag">#{tag}</em>{/each}
                <time>{when(note.updatedAt)}</time>
              </span>
            </button>
          {/each}
        </div>
        {#if store.data.total > listed.length}
          <p class="hint">{client.tr(`Showing the latest ${listed.length} of ${store.data.total}. Search to find the others.`, `Mostrando as ${listed.length} mais recentes de ${store.data.total}. Use a busca para achar as outras.`)}</p>
        {/if}
      {:else if store.filtered}
        <ScreenNotice title={client.tr("No notes match", "Nenhuma nota encontrada")} text={client.tr("Try other words or fewer filters.", "Tente outras palavras ou menos filtros.")} action={client.tr("Clear filters", "Limpar filtros")} onAction={clearFilters} />
      {:else}
        <ScreenNotice title={client.tr("No notes yet", "Nenhuma nota ainda")} text={client.tr("Write one here, or save an answer from a chat on the computer.", "Escreva uma aqui ou salve a resposta de um chat no computador.")} action={store.canEdit ? client.tr("New note", "Nova nota") : undefined} onAction={() => onOpen(null)} />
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
  .filters { padding: 4px 12px 6px; display: grid; grid-template-columns: minmax(0, 1fr); gap: 9px; }
  .search { height: 44px; padding: 0 13px; display: flex; align-items: center; gap: 9px; border: 1px solid var(--workspace-line); border-radius: 14px; color: var(--workspace-faint); background: var(--mobile-card); }
  .search:focus-within { border-color: color-mix(in srgb, var(--workspace-accent) 60%, var(--workspace-line)); }
  .search input { min-width: 0; height: 100%; flex: 1; border: 0; color: var(--workspace-strong); background: transparent; font-size: 16px; }
  .search input:focus-visible { outline: 0; }
  .search input::placeholder { color: var(--workspace-faint); }
  .line { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .segmented { padding: 3px; display: inline-flex; flex: 0 0 auto; gap: 2px; border-radius: 12px; background: var(--mobile-card); }
  .segmented button { height: 34px; padding: 0 12px; border: 0; border-radius: 9px; color: var(--workspace-muted); background: transparent; font-size: 13px; font-weight: 680; }
  .segmented button.on { color: var(--workspace-strong); background: var(--workspace-raised); box-shadow: 0 1px 3px rgba(0, 0, 0, .18); }
  select { min-width: 0; height: 40px; padding: 0 10px; flex: 0 1 auto; border: 1px solid var(--workspace-line); border-radius: 12px; color: var(--workspace-muted); background: var(--mobile-card); font-size: 13px; font-weight: 650; text-overflow: ellipsis; }
  select.on { border-color: color-mix(in srgb, var(--workspace-accent) 48%, var(--workspace-line)); color: var(--workspace-accent); }
  .tags { margin: 0 -12px; padding: 0 12px; display: flex; gap: 6px; overflow-x: auto; scrollbar-width: none; }
  .tags button { height: 32px; padding: 0 11px; flex: 0 0 auto; border: 1px solid var(--workspace-line); border-radius: 999px; color: var(--workspace-muted); background: var(--mobile-quiet); font-size: 12.5px; font-weight: 650; }
  .tags button.on { border-color: color-mix(in srgb, var(--workspace-accent) 48%, var(--workspace-line)); color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .content { padding: 4px 12px 24px; }
  .list { display: grid; grid-template-columns: minmax(0, 1fr); gap: 8px; }
  .note { width: 100%; padding: 13px 14px; display: grid; grid-template-columns: minmax(0, 1fr); gap: 6px; border: 1px solid var(--workspace-line); border-radius: 18px; color: inherit; background: var(--mobile-card); text-align: left; }
  .waiting { gap: 9px; }
  .title { min-width: 0; display: flex; align-items: center; gap: 7px; color: var(--workspace-accent); }
  .title strong { min-width: 0; flex: 1; overflow: hidden; color: var(--workspace-strong); font-size: 15px; font-weight: 700; text-overflow: ellipsis; white-space: nowrap; }
  .excerpt { display: -webkit-box; overflow: hidden; color: var(--workspace-muted); font-size: 13px; line-height: 1.45; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow-wrap: anywhere; }
  .excerpt:empty { display: none; }
  .meta { min-width: 0; display: flex; align-items: center; gap: 7px; overflow: hidden; color: var(--workspace-faint); font-size: 12px; white-space: nowrap; }
  .meta em { min-width: 0; overflow: hidden; font-style: normal; text-overflow: ellipsis; }
  .meta .tag { flex: 0 1 auto; color: var(--workspace-accent); }
  .meta time { margin-left: auto; flex: 0 0 auto; font-variant-numeric: tabular-nums; }
  .meta b { padding: 2px 7px; display: inline-flex; align-items: center; gap: 3px; flex: 0 0 auto; border-radius: 7px; font-size: 11px; font-weight: 720; }
  .meta .plan { color: #6ea6d6; background: rgba(110, 166, 214, .16); }
  .meta .tasks { color: var(--workspace-muted); background: var(--workspace-subtle); font-variant-numeric: tabular-nums; }
  .meta .tasks.complete { color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .hint { margin: 14px 6px 0; color: var(--workspace-muted); font-size: 12.5px; line-height: 1.5; text-align: center; }
</style>
