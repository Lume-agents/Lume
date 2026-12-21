<script lang="ts">
  import { onMount, tick } from "svelte";
  import { fade, fly } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import type {
    GlobalMessageHit,
    RelayLumeNode,
    RemoteLumeNode,
    SessionNote,
    WorkspaceFileHit,
  } from "$lib/domain";
  import type { HubSession } from "$lib/hubProtocol";
  import type { Language } from "$lib/i18n";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import DesktopPlatformIcon from "$lib/DesktopPlatformIcon.svelte";
  import FileTypeIcon from "$lib/FileTypeIcon.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import ThreadAvatar from "$lib/ThreadAvatar.svelte";
  import {
    buildPaletteItems,
    type PaletteCategory,
    type PaletteCommand,
    type PaletteItem,
  } from "$lib/commandPalette";
  import {
    globalSearchMessages,
    listNotes,
    loadRelayLumeNodes,
    loadRemoteLumeNodes,
    searchWorkspaceFiles,
  } from "$lib/lume";

  let {
    language = "en",
    sessions = [],
    commands = [],
    projectDirectories = [],
    sessionNameOf,
    statusLabelOf,
    onSelectChat,
    onSelectMessage,
    onSelectNote,
    onSelectFile,
    onRunCommand,
    onSelectComputer,
    onClose,
  }: {
    language?: Language;
    sessions: HubSession[];
    commands: PaletteCommand[];
    projectDirectories: string[];
    sessionNameOf: (session: HubSession) => string;
    statusLabelOf: (session: HubSession) => string;
    onSelectChat: (session: HubSession, beside: boolean) => void;
    onSelectMessage: (hit: GlobalMessageHit) => void;
    onSelectNote: (note: SessionNote) => void;
    onSelectFile: (file: WorkspaceFileHit) => void;
    onRunCommand: (commandId: string) => void;
    onSelectComputer: (computerId: string) => void;
    onClose: () => void;
  } = $props();

  const pt = $derived(language === "pt-BR");
  const tr = (english: string, portuguese: string) => (pt ? portuguese : english);

  const CATEGORIES: { id: PaletteCategory; labelEn: string; labelPt: string; hint?: string }[] = [
    { id: "all", labelEn: "All", labelPt: "Tudo" },
    { id: "chats", labelEn: "Chats", labelPt: "Chats", hint: "@" },
    { id: "messages", labelEn: "Messages", labelPt: "Mensagens", hint: "?" },
    { id: "notes", labelEn: "Notes", labelPt: "Notas" },
    { id: "files", labelEn: "Files", labelPt: "Arquivos", hint: "#" },
    { id: "commands", labelEn: "Commands", labelPt: "Comandos", hint: ">" },
    { id: "computers", labelEn: "PCs", labelPt: "PCs" },
  ];

  let rawQuery = $state("");
  let activeCategory = $state<PaletteCategory>("all");
  let selectedIndex = $state(0);
  let inputEl = $state<HTMLInputElement | null>(null);
  let listEl = $state<HTMLDivElement | null>(null);

  let notes = $state<SessionNote[]>([]);
  let archivedMessages = $state<GlobalMessageHit[]>([]);
  let files = $state<WorkspaceFileHit[]>([]);
  let lanNodes = $state<RemoteLumeNode[]>([]);
  let relayNodes = $state<RelayLumeNode[]>([]);
  let searchingAsync = $state(false);

  const result = $derived(
    buildPaletteItems({
      rawQuery,
      activeCategory,
      sessions,
      sessionNameOf,
      statusLabelOf,
      archivedMessages,
      notes,
      files,
      commands,
      lanNodes,
      relayNodes,
      pt,
    }),
  );

  const items = $derived(result.items);
  const effectiveCategory = $derived(result.parsed.category);
  const searchTerm = $derived(result.parsed.term);

  // Keep selectedIndex in bounds whenever results change.
  $effect(() => {
    const count = items.length;
    if (count === 0) selectedIndex = 0;
    else if (selectedIndex >= count) selectedIndex = 0;
  });

  // Load notes & remote computers once when palette opens.
  onMount(() => {
    void tick().then(() => inputEl?.focus());
    void Promise.allSettled([
      listNotes(),
      loadRemoteLumeNodes(),
      loadRelayLumeNodes(),
    ]).then(([notesRes, lanRes, relayRes]) => {
      if (notesRes.status === "fulfilled") notes = notesRes.value;
      if (lanRes.status === "fulfilled") lanNodes = lanRes.value;
      if (relayRes.status === "fulfilled") relayNodes = relayRes.value;
    });
  });

  // Debounced backend search for SQLite archived messages and project files.
  let asyncRequest = 0;
  $effect(() => {
    const term = searchTerm;
    const cat = effectiveCategory;
    const dirs = projectDirectories;
    const wantsMessages = (cat === "all" || cat === "messages") && term.length >= 2;
    const wantsFiles =
      (cat === "files" || (cat === "all" && term.length >= 1)) && dirs.length > 0;

    if (!wantsMessages) archivedMessages = [];
    if (!wantsFiles) files = [];
    if (!wantsMessages && !wantsFiles) {
      searchingAsync = false;
      return;
    }

    const requestId = ++asyncRequest;
    searchingAsync = true;
    const timer = window.setTimeout(() => {
      void Promise.allSettled([
        wantsMessages ? globalSearchMessages(term, 20) : Promise.resolve<GlobalMessageHit[]>([]),
        wantsFiles ? searchWorkspaceFiles(dirs.slice(0, 4), term, 24) : Promise.resolve<WorkspaceFileHit[]>([]),
      ]).then(([msgRes, fileRes]) => {
        if (requestId !== asyncRequest) return;
        if (msgRes.status === "fulfilled") archivedMessages = msgRes.value;
        if (fileRes.status === "fulfilled") files = fileRes.value;
        searchingAsync = false;
      });
    }, 120);

    return () => window.clearTimeout(timer);
  });

  function categoryLabel(cat: Exclude<PaletteCategory, "all">): string {
    switch (cat) {
      case "chats": return tr("Chats", "Chats");
      case "messages": return tr("Messages", "Mensagens");
      case "notes": return tr("Notes", "Notas");
      case "files": return tr("Files", "Arquivos");
      case "commands": return tr("Commands", "Comandos");
      case "computers": return tr("Remote PCs", "PCs remotos");
    }
  }

  function formatTimestamp(ms?: number): string {
    if (!ms) return "";
    const diff = Date.now() - ms;
    if (diff < 60_000) return tr("now", "agora");
    if (diff < 3_600_000) return `${Math.floor(diff / 60_000)}m`;
    if (diff < 86_400_000) return `${Math.floor(diff / 3_600_000)}h`;
    return new Date(ms).toLocaleDateString(language, { day: "2-digit", month: "short" });
  }

  function activate(item: PaletteItem, beside = false) {
    onClose();
    if (item.category === "chats" && item.session) {
      onSelectChat(item.session, beside);
    } else if (item.category === "messages" && item.message) {
      onSelectMessage(item.message);
    } else if (item.category === "notes" && item.note) {
      onSelectNote(item.note);
    } else if (item.category === "files" && item.file) {
      onSelectFile(item.file);
    } else if (item.category === "commands" && item.command) {
      onRunCommand(item.command.id);
    } else if (item.category === "computers" && item.computer) {
      onSelectComputer(item.computer.id);
    }
  }

  function scrollSelectedIntoView() {
    void tick().then(() => {
      const el = listEl?.querySelector<HTMLElement>(`[data-palette-idx="${selectedIndex}"]`);
      el?.scrollIntoView({ block: "nearest" });
    });
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onClose();
      return;
    }
    if (event.key === "ArrowDown") {
      event.preventDefault();
      if (items.length) {
        selectedIndex = (selectedIndex + 1) % items.length;
        scrollSelectedIntoView();
      }
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      if (items.length) {
        selectedIndex = (selectedIndex - 1 + items.length) % items.length;
        scrollSelectedIntoView();
      }
      return;
    }
    if (event.key === "Tab") {
      event.preventDefault();
      const idx = CATEGORIES.findIndex((cat) => cat.id === activeCategory);
      const next = (idx + (event.shiftKey ? -1 : 1) + CATEGORIES.length) % CATEGORIES.length;
      activeCategory = CATEGORIES[next].id;
      selectedIndex = 0;
      return;
    }
    if (event.key === "Enter") {
      const current = items[selectedIndex];
      if (current) {
        event.preventDefault();
        activate(current, event.shiftKey);
      }
    }
  }

  const grouped = $derived.by(() => {
    if (effectiveCategory !== "all" || searchTerm) {
      return [{ label: "", entries: items.map((item, idx) => ({ item, idx })) }];
    }
    const order: Exclude<PaletteCategory, "all">[] = [
      "chats",
      "commands",
      "notes",
      "computers",
      "files",
      "messages",
    ];
    const groups: { label: string; entries: { item: PaletteItem; idx: number }[] }[] = [];
    for (const cat of order) {
      const entries = items
        .map((item, idx) => ({ item, idx }))
        .filter((entry) => entry.item.category === cat);
      if (entries.length) {
        groups.push({ label: categoryLabel(cat), entries });
      }
    }
    return groups;
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="palette-scrim"
  role="presentation"
  in:fade={{ duration: 140 }}
  out:fade={{ duration: 110 }}
  onpointerdown={(event) => {
    if (event.target === event.currentTarget) onClose();
  }}
  onkeydown={handleKeydown}
>
  <div
    class="palette-dialog"
    role="dialog"
    aria-modal="true"
    aria-label={tr("Command palette and global search", "Paleta de comandos e busca global")}
    in:fly={{ y: -12, duration: 190, easing: cubicOut }}
    out:fly={{ y: -8, duration: 120, easing: cubicOut }}
  >
    <div class="palette-search">
      <span class="search-icon" aria-hidden="true">
        <LumeIcon name="search" size={17} />
      </span>
      <input
        bind:this={inputEl}
        bind:value={rawQuery}
        type="text"
        autocomplete="off"
        spellcheck="false"
        placeholder={tr(
          "Search chats, messages, notes, files, commands or PCs…",
          "Buscar chats, mensagens, notas, arquivos, comandos ou PCs…",
        )}
        aria-label={tr("Global search", "Busca global")}
      />
      {#if searchingAsync}
        <span class="palette-spinner" aria-hidden="true"></span>
      {/if}
      {#if rawQuery}
        <button
          class="clear-btn"
          type="button"
          aria-label={tr("Clear search", "Limpar busca")}
          onclick={() => {
            rawQuery = "";
            inputEl?.focus();
          }}
        >
          <LumeIcon name="close" size={14} />
        </button>
      {/if}
      <kbd class="esc-chip">Esc</kbd>
    </div>

    <div class="palette-tabs" role="tablist" aria-label={tr("Search scope", "Filtro de busca")}>
      {#each CATEGORIES as cat (cat.id)}
        <button
          type="button"
          role="tab"
          aria-selected={effectiveCategory === cat.id}
          class:active={effectiveCategory === cat.id}
          onclick={() => {
            activeCategory = cat.id;
            selectedIndex = 0;
            inputEl?.focus();
          }}
        >
          <span>{pt ? cat.labelPt : cat.labelEn}</span>
          {#if cat.hint}
            <kbd>{cat.hint}</kbd>
          {/if}
        </button>
      {/each}
    </div>

    <div class="palette-results" bind:this={listEl} role="listbox">
      {#if items.length === 0}
        <div class="palette-empty">
          <LumeIcon name="search" size={22} />
          <strong>
            {searchTerm
              ? tr(`No matches for "${searchTerm}"`, `Nenhum resultado para "${searchTerm}"`)
              : tr("Start typing to search across Lume", "Digite para buscar em todo o Lume")}
          </strong>
          <small>
            {tr(
              "Tip: prefix with > for commands, @ for chats, # for files, or ? for messages.",
              "Dica: use > para comandos, @ para chats, # para arquivos ou ? para mensagens.",
            )}
          </small>
        </div>
      {:else}
        {#each grouped as group (group.label || "flat")}
          {#if group.label}
            <div class="palette-group-label">{group.label}</div>
          {/if}
          {#each group.entries as { item, idx } (item.id)}
            <button
              type="button"
              role="option"
              aria-selected={idx === selectedIndex}
              class="palette-row"
              class:selected={idx === selectedIndex}
              data-palette-idx={idx}
              onmouseenter={() => (selectedIndex = idx)}
              onclick={(event) => activate(item, event.shiftKey)}
            >
              <span class="row-icon" aria-hidden="true">
                {#if item.category === "chats" && item.session}
                  <ThreadAvatar
                    seed={item.session.nativeSessionId || item.session.id}
                    size={26}
                  />
                {:else if item.category === "files" && item.file}
                  <FileTypeIcon path={item.file.path} size={18} />
                {:else if item.category === "computers" && item.computer}
                  <span class="pc-icon-scale"><DesktopPlatformIcon platform={item.computer.platform} /></span>
                {:else if item.category === "commands" && item.agent}
                  <BrandIcon name={item.agent} size={17} />
                {:else if item.category === "notes"}
                  <LumeIcon name="note" size={16} />
                {:else if item.category === "messages"}
                  <LumeIcon name="sources" size={16} />
                {:else}
                  <LumeIcon name={item.icon || "bolt"} size={16} />
                {/if}
              </span>

              <span class="row-copy">
                <strong class="row-title">{item.title}</strong>
                <small class="row-subtitle">{item.subtitle}</small>
              </span>

              <span class="row-trailing">
                {#if effectiveCategory === "all" && searchTerm}
                  <span class="category-pill">{categoryLabel(item.category)}</span>
                {/if}
                {#if item.meta}
                  <span class="meta-pill">{item.meta}</span>
                {/if}
                {#if item.category === "messages" && item.message?.createdAt}
                  <span class="meta-time">{formatTimestamp(item.message.createdAt)}</span>
                {/if}
                {#if item.category === "computers" && item.computer}
                  <span class="status-dot" class:online={item.computer.online}></span>
                {/if}
                {#if item.shortcut}
                  <kbd class="shortcut-chip">{item.shortcut}</kbd>
                {/if}
              </span>
            </button>
          {/each}
        {/each}
      {/if}
    </div>

    <footer class="palette-footer">
      <span><kbd>↵</kbd> {tr("Open", "Abrir")}</span>
      {#if items[selectedIndex]?.category === "chats"}
        <span><kbd>⇧↵</kbd> {tr("Open side by side", "Abrir ao lado")}</span>
      {/if}
      <span><kbd>↑↓</kbd> {tr("Navigate", "Navegar")}</span>
      <span><kbd>Tab</kbd> {tr("Filter", "Filtrar")}</span>
    </footer>
  </div>
</div>

<style>
  .palette-scrim {
    position: fixed;
    inset: 0;
    z-index: 95;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding: min(11vh, 96px) 18px 24px;
    background: rgba(8, 12, 11, 0.44);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
  }

  .palette-dialog {
    width: min(680px, 100%);
    max-height: min(600px, calc(100vh - 140px));
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border-radius: 18px;
    border: 1px solid color-mix(in srgb, var(--workspace-line) 85%, rgba(255, 255, 255, 0.14));
    background: color-mix(in srgb, var(--workspace-surface) 92%, transparent);
    backdrop-filter: blur(22px) saturate(1.25);
    -webkit-backdrop-filter: blur(22px) saturate(1.25);
    box-shadow:
      0 26px 70px rgba(0, 0, 0, 0.42),
      0 2px 10px rgba(0, 0, 0, 0.2),
      inset 0 1px 0 rgba(255, 255, 255, 0.08);
  }

  .palette-search {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 13px 15px;
    border-bottom: 1px solid var(--workspace-line);
  }

  .search-icon {
    display: grid;
    place-items: center;
    color: var(--workspace-muted);
    flex: 0 0 auto;
  }

  .palette-search input {
    min-width: 0;
    flex: 1;
    border: 0;
    outline: 0;
    background: transparent;
    color: var(--workspace-strong);
    font-size: 14.5px;
    font-weight: 500;
    letter-spacing: -0.01em;
  }

  .palette-search input::placeholder {
    color: var(--workspace-faint);
  }

  .palette-spinner {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid color-mix(in srgb, var(--workspace-accent) 26%, transparent);
    border-top-color: var(--workspace-accent);
    animation: palette-spin 650ms linear infinite;
    flex: 0 0 auto;
  }

  @keyframes palette-spin {
    to {
      transform: rotate(360deg);
    }
  }

  .clear-btn {
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 7px;
    display: grid;
    place-items: center;
    background: transparent;
    color: var(--workspace-muted);
    cursor: pointer;
  }

  .clear-btn:hover {
    color: var(--workspace-strong);
    background: var(--workspace-subtle);
  }

  .esc-chip,
  .shortcut-chip,
  .palette-tabs kbd,
  .palette-footer kbd {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 2px 6px;
    border-radius: 6px;
    border: 1px solid var(--workspace-line);
    background: var(--workspace-subtle);
    color: var(--workspace-muted);
    font-family: inherit;
    font-size: 10.5px;
    font-weight: 650;
    line-height: 1.2;
  }

  .palette-tabs {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 8px 13px;
    overflow-x: auto;
    border-bottom: 1px solid color-mix(in srgb, var(--workspace-line) 70%, transparent);
    scrollbar-width: none;
  }

  .palette-tabs::-webkit-scrollbar {
    display: none;
  }

  .palette-tabs button {
    height: 27px;
    padding: 0 10px;
    border: 1px solid transparent;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    background: transparent;
    color: var(--workspace-muted);
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    white-space: nowrap;
    transition: background-color 140ms ease, color 140ms ease, border-color 140ms ease;
  }

  .palette-tabs button:hover {
    color: var(--workspace-strong);
    background: var(--workspace-subtle);
  }

  .palette-tabs button.active {
    color: var(--workspace-accent);
    border-color: color-mix(in srgb, var(--workspace-accent) 34%, transparent);
    background: color-mix(in srgb, var(--workspace-accent) 13%, transparent);
  }

  .palette-tabs button kbd {
    padding: 0 4px;
    font-size: 9.5px;
    opacity: 0.72;
    border-color: transparent;
    background: color-mix(in srgb, currentColor 10%, transparent);
    color: inherit;
  }

  .palette-results {
    min-height: 0;
    flex: 1;
    overflow-y: auto;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .palette-group-label {
    padding: 8px 10px 4px;
    color: var(--workspace-faint);
    font-size: 10.5px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .palette-row {
    width: 100%;
    padding: 9px 10px;
    border: 1px solid transparent;
    border-radius: 11px;
    display: flex;
    align-items: center;
    gap: 11px;
    text-align: left;
    background: transparent;
    color: var(--workspace-text);
    cursor: pointer;
    transition: background-color 100ms ease, border-color 100ms ease, transform 100ms ease;
  }

  .palette-row.selected {
    border-color: color-mix(in srgb, var(--workspace-accent) 28%, transparent);
    background: color-mix(in srgb, var(--workspace-accent) 12%, var(--workspace-subtle));
  }

  .palette-row:active {
    transform: scale(0.994);
  }

  .row-icon {
    width: 30px;
    height: 30px;
    border-radius: 9px;
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    background: var(--workspace-subtle);
    color: var(--workspace-muted);
    overflow: hidden;
  }

  .pc-icon-scale {
    display: inline-grid;
    place-items: center;
    transform: scale(0.76);
  }

  .palette-row.selected .row-icon {
    color: var(--workspace-accent);
  }

  .row-copy {
    min-width: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .row-title {
    color: var(--workspace-strong);
    font-size: 13px;
    font-weight: 620;
    line-height: 1.3;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .row-subtitle {
    color: var(--workspace-muted);
    font-size: 11px;
    line-height: 1.3;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .row-trailing {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex: 0 0 auto;
  }

  .category-pill,
  .meta-pill {
    padding: 2px 7px;
    border-radius: 999px;
    background: var(--workspace-subtle);
    color: var(--workspace-muted);
    font-size: 10px;
    font-weight: 650;
  }

  .meta-time {
    color: var(--workspace-faint);
    font-size: 10.5px;
    font-variant-numeric: tabular-nums;
  }

  .status-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--workspace-faint);
  }

  .status-dot.online {
    background: #3fb97a;
    box-shadow: 0 0 0 3px rgba(63, 185, 122, 0.2);
  }

  .palette-empty {
    padding: 42px 20px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 7px;
    color: var(--workspace-muted);
  }

  .palette-empty strong {
    color: var(--workspace-strong);
    font-size: 13.5px;
    font-weight: 650;
  }

  .palette-empty small {
    max-width: 400px;
    font-size: 11.5px;
    line-height: 1.45;
    color: var(--workspace-faint);
  }

  .palette-footer {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 9px 15px;
    border-top: 1px solid var(--workspace-line);
    background: color-mix(in srgb, var(--workspace-subtle) 65%, transparent);
    color: var(--workspace-muted);
    font-size: 11px;
  }

  .palette-footer span {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
</style>
