<script lang="ts" module>
  import type { SettingsPage } from "$lib/settingsIndex";
  import type { SettingsIconName } from "$lib/SettingsIcon.svelte";

  export type SettingsRow = { id: SettingsPage; icon: SettingsIconName; title: string; status: string };
</script>

<script lang="ts">
  import { tick, untrack, type Snippet } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { fade, fly } from "svelte/transition";
  import type { AppearanceTab } from "$lib/appearanceTabs";
  import type { Language } from "$lib/i18n";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import SettingsIcon from "$lib/SettingsIcon.svelte";
  import { findSettings, pageWords, settingsEntries } from "$lib/settingsIndex";

  /** The settings card of the Workspace: a home with every page and its state, a search over all settings, and the pages themselves. */
  let { language, page, groups, busy = false, onopen, onclose, hero, body, footer }: {
    language: Language;
    page: SettingsPage | null;
    groups: Array<{ title: string; rows: SettingsRow[] }>;
    busy?: boolean;
    onopen: (page: SettingsPage | null, tab?: AppearanceTab) => void;
    onclose: () => void;
    hero: Snippet;
    body: Snippet<[SettingsPage]>;
    footer: Snippet;
  } = $props();

  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);
  const appearance = $derived(tr("Appearance", "Aparência"));
  const rows = $derived<SettingsRow[]>([{ id: "appearance", icon: "appearance", title: appearance, status: "" }, ...groups.flatMap((group) => group.rows)]);
  const title = $derived(rows.find(({ id }) => id === page)?.title ?? "");

  const still = typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
  const lasting = (duration: number) => (still ? 0 : duration);

  let card = $state<HTMLElement | null>(null);
  let homeScroll = 0;
  let query = $state("");
  const found = $derived(findSettings([
    ...rows.map((row) => ({ page: row.id, tab: undefined, label: row.title, words: pageWords[row.id], place: "" })),
    ...settingsEntries.map((entry) => ({ page: entry.page, tab: entry.tab, label: tr(entry.label, entry.labelPt), words: entry.words ?? "", place: rows.find(({ id }) => id === entry.page)?.title ?? "" })),
  ], query).slice(0, 12));

  // Moving between the home and a page takes the keyboard along, and coming back lands where the user left. A click needs no focus of its own.
  let byKeyboard = false;
  let before: SettingsPage | null = untrack(() => page);
  $effect(() => {
    const from = before, to = page;
    before = page;
    if (from === to || !byKeyboard) return;
    void tick().then(() => card?.querySelector<HTMLElement>(to ? ".settings-back" : `[data-settings-page="${from}"]`)?.focus({ preventScroll: true }));
  });
  function restoreScroll(node: HTMLElement) {
    node.scrollTop = homeScroll;
    const keep = () => (homeScroll = node.scrollTop);
    node.addEventListener("scroll", keep, { passive: true });
    return { destroy: () => node.removeEventListener("scroll", keep) };
  }

  /** Opens the page a found setting is on and points at it. */
  async function goTo(result: (typeof found)[number]) {
    query = "";
    onopen(result.page, result.tab);
    if (!result.place) return;
    await tick();
    // The page slides in and may still be loading what it shows.
    for (let attempt = 0; attempt < 12; attempt += 1) {
      await new Promise((resolve) => setTimeout(resolve, 80));
      const walker = document.createTreeWalker(card?.querySelector(".settings-page") ?? document.createElement("div"), NodeFilter.SHOW_TEXT);
      let row: HTMLElement | null | undefined;
      while (!row && walker.nextNode()) if (walker.currentNode.textContent?.trim() === result.label) row = walker.currentNode.parentElement?.closest<HTMLElement>("label, [class*='-row'], section, button, div");
      if (!row) continue;
      row.scrollIntoView({ block: "center", behavior: still ? "auto" : "smooth" });
      const glow = "color-mix(in srgb, var(--workspace-accent) 22%, transparent)";
      row.animate([{ backgroundColor: "transparent", borderRadius: "10px" }, { backgroundColor: glow, borderRadius: "10px", offset: .25 }, { backgroundColor: glow, borderRadius: "10px", offset: .6 }, { backgroundColor: "transparent", borderRadius: "10px" }], { duration: 1600, delay: lasting(160) });
      return;
    }
  }
  function onSearchKey(event: KeyboardEvent) {
    if (event.key === "Enter" && found[0]) { event.preventDefault(); byKeyboard = true; void goTo(found[0]); }
    // Leaving the search comes before leaving the settings.
    if (event.key === "Escape" && query) { event.preventDefault(); event.stopPropagation(); query = ""; }
  }
</script>

<div class="settings-scrim" class:clear={page === "appearance"} role="presentation" in:fade={{ duration: lasting(160) }} out:fade={{ duration: lasting(130) }}
  onclick={(event) => { if (event.target === event.currentTarget) onclose(); }}>
  <aside bind:this={card} class="workspace-settings" aria-label={tr("Lume settings", "Ajustes do Lume")} aria-busy={busy} onclickcapture={(event) => (byKeyboard = !event.detail)} in:fly={{ x: 36, duration: lasting(280), easing: cubicOut }} out:fly={{ x: 24, duration: lasting(140), easing: cubicOut }}>
    <header>
      {#if page}
        <button class="settings-back" type="button" aria-label={tr("Back to all settings", "Voltar para todos os ajustes")} in:fly={{ x: 8, duration: lasting(180) }} onclick={() => onopen(null)}><LumeIcon name="chevron-down" size={17} /></button>
      {/if}
      {#key page}<h2 in:fly={{ x: page ? 14 : -10, duration: lasting(220), easing: cubicOut }}>{page ? title : tr("Settings", "Ajustes")}</h2>{/key}
      <button type="button" aria-label={tr("Close settings", "Fechar ajustes")} onclick={onclose}><LumeIcon name="close" size={16} /></button>
    </header>
    <div class="settings-stage">
      {#key page}
        {#if page}
          <div class="settings-content settings-page" data-page={page} in:fly={{ x: 34, duration: lasting(260), easing: cubicOut }} out:fly={{ x: 34, duration: lasting(130), easing: cubicOut }}>{@render body(page)}</div>
        {:else}
          <div class="settings-content" use:restoreScroll in:fly={{ x: -26, duration: lasting(260), easing: cubicOut }} out:fly={{ x: -26, duration: lasting(130), easing: cubicOut }}>
            <label class="settings-search">
              <LumeIcon name="search" size={15} />
              <input type="search" bind:value={query} placeholder={tr("Search settings", "Buscar nos ajustes")} aria-label={tr("Search settings", "Buscar nos ajustes")} autocomplete="off" spellcheck="false" onkeydown={onSearchKey} />
            </label>
            {#if query.trim()}
              <div class="settings-list" aria-live="polite">
                {#each found as result, index (`${result.page}:${result.tab ?? ""}:${result.label}`)}
                  {@const row = rows.find(({ id }) => id === result.page)}
                  <button class="settings-row" class:first={!index} type="button" onclick={() => void goTo(result)}>
                    <span class="settings-tile">{#if row}<SettingsIcon name={row.icon} size={18} />{/if}</span>
                    <span class="settings-copy"><strong>{result.label}</strong>{#if result.place}<small>{result.place}</small>{/if}</span>
                  </button>
                {:else}
                  <p class="settings-none">{tr("No setting with this name.", "Nenhum ajuste com esse nome.")}</p>
                {/each}
              </div>
            {:else}
              {@render hero()}
              {#each groups as group (group.title)}
                <section class="settings-section">
                  <h3>{group.title}</h3>
                  <div class="settings-list">
                    {#each group.rows as row (row.id)}
                      <button class="settings-row" type="button" data-settings-page={row.id} onclick={() => onopen(row.id)}>
                        <span class="settings-tile"><SettingsIcon name={row.icon} size={18} /></span>
                        <span class="settings-copy"><strong>{row.title}</strong><small>{row.status}</small></span>
                        <span class="settings-chevron"><LumeIcon name="chevron-down" size={14} /></span>
                      </button>
                    {/each}
                  </div>
                </section>
              {/each}
              {@render footer()}
            {/if}
          </div>
        {/if}
      {/key}
    </div>
  </aside>
</div>

<style>
  .settings-scrim { position: fixed; z-index: 30; inset: 0; padding: 12px; display: flex; justify-content: flex-end; background: rgba(3, 7, 10, .3); transition: background 280ms ease; }
  /* The window behind is the preview of what is being changed, so nothing covers it. */
  .settings-scrim.clear { background: transparent; }
  .workspace-settings {
    --settings-panel: color-mix(in srgb, var(--workspace-background-color) 42%, var(--workspace-raised));
    --settings-card: color-mix(in srgb, var(--workspace-strong) 4%, transparent);
    --ap-panel: var(--settings-panel);
    /* What is shared with the Orb reads its sizes from here. */
    --settings-font: 12.5px; --settings-small: 11.5px; --settings-radius: 16px; --settings-pad: 12px 13px; --settings-switch: 21px; --select-font: 12px; --agent-setup-font: 12.5px; --update-gap: 0;
    width: min(472px, 100%); min-height: 0; box-sizing: border-box; display: grid; grid-template-rows: auto minmax(0, 1fr); overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 22px; color: var(--workspace-text); background: var(--settings-panel); box-shadow: 0 26px 80px rgba(0, 0, 0, .34), 0 4px 16px rgba(0, 0, 0, .16);
  }
  header { min-height: 58px; padding: 10px 12px 6px 20px; display: flex; align-items: center; gap: 8px; }
  h2 { min-width: 0; margin: 0; flex: 1; overflow: hidden; color: var(--workspace-strong); font-size: 17px; font-weight: 720; letter-spacing: -.02em; text-overflow: ellipsis; white-space: nowrap; }
  header button { width: 32px; height: 32px; padding: 0; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 10px; color: var(--workspace-muted); background: transparent; cursor: pointer; transition: color 140ms ease, background 140ms ease; }
  header button:hover { color: var(--workspace-strong); background: var(--settings-card); }
  .settings-back { margin-left: -10px; }
  .settings-back :global(svg) { transform: rotate(90deg); }
  .settings-stage { min-height: 0; display: grid; overflow: hidden; }
  .settings-content { grid-area: 1 / 1; min-width: 0; min-height: 0; padding: 6px 20px 22px; display: grid; align-content: start; gap: 20px; overflow-x: hidden; overflow-y: auto; overscroll-behavior: contain; scrollbar-gutter: stable; scrollbar-width: thin; scrollbar-color: var(--workspace-scroll-thumb) transparent; }
  .settings-content::-webkit-scrollbar { width: 8px; }
  .settings-content::-webkit-scrollbar-track { background: transparent; }
  .settings-content::-webkit-scrollbar-thumb { border: 2px solid transparent; border-radius: 8px; background: var(--workspace-scroll-thumb); background-clip: content-box; }
  .settings-search { height: 38px; padding: 0 12px; display: flex; align-items: center; gap: 9px; border: 1px solid var(--workspace-line); border-radius: 12px; color: var(--workspace-muted); background: var(--settings-card); transition: border-color 140ms ease; }
  .settings-search:focus-within { border-color: var(--workspace-accent); }
  .settings-search input { min-width: 0; flex: 1; border: 0; outline: 0; color: var(--workspace-strong); background: transparent; font: inherit; font-size: 13px; appearance: none; }
  .settings-search input::placeholder { color: var(--workspace-muted); }
  .settings-search input::-webkit-search-cancel-button { display: none; }
  .settings-section { min-width: 0; display: grid; gap: 9px; }
  h3 { margin: 0 2px; color: var(--workspace-muted); font-size: 12px; font-weight: 650; }
  .settings-list { min-width: 0; overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 16px; background: var(--settings-card); }
  .settings-row { position: relative; width: 100%; min-height: 54px; padding: 8px 13px 8px 11px; display: flex; align-items: center; gap: 12px; border: 0; color: var(--workspace-strong); background: transparent; font: inherit; text-align: left; cursor: pointer; transition: background 140ms ease; }
  .settings-row + .settings-row::before { position: absolute; top: 0; right: 0; left: 55px; height: 1px; background: var(--workspace-line); content: ""; }
  .settings-row:hover, .settings-row.first { background: color-mix(in srgb, var(--workspace-accent) 8%, transparent); }
  .settings-row:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: -3px; border-radius: 15px; }
  .settings-tile { width: 32px; height: 32px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 10px; color: var(--workspace-accent); background: color-mix(in srgb, var(--workspace-accent) 14%, transparent); }
  .settings-copy { min-width: 0; flex: 1; display: grid; gap: 2px; }
  .settings-copy strong { font-size: 13px; font-weight: 650; }
  .settings-copy small { overflow: hidden; color: var(--workspace-muted); font-size: 11.5px; text-overflow: ellipsis; white-space: nowrap; }
  .settings-chevron { color: var(--workspace-faint); transition: transform 200ms cubic-bezier(.16, 1, .3, 1), color 140ms ease; }
  .settings-chevron :global(svg) { display: block; transform: rotate(-90deg); }
  .settings-row:hover .settings-chevron { color: var(--workspace-accent); transform: translateX(2px); }
  .settings-none { margin: 0; padding: 18px; color: var(--workspace-muted); font-size: 12.5px; text-align: center; }
  @media (prefers-reduced-motion: reduce) { * { transition: none !important; } }
</style>
