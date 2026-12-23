<script lang="ts">
  import { getContext, onMount, tick } from "svelte";
  import { fly } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import { shellElapsed, type SessionShell } from "$lib/sessionShells";
  import { copyResolvedColorTokens } from "$lib/floatingTheme";
  import { SYSTEM_BANNER_CONTEXT, type SystemBannerReporter } from "$lib/systemBannerContext";
  import { sessionEnvironments, environmentsForSession, runningEnvironments, environmentElapsed,
    stopSessionEnvironment, refreshSessionEnvironments, dismissedEnvironments, dismissEnvironments, withoutDismissed, type SessionEnvironment } from "$lib/sessionEnvironments";
  import type { Language } from "$lib/i18n";

  let { sessionId, language = "en", variant = "fab", compact = false, shells = [] } = $props<{
    sessionId: string; language?: Language; variant?: "fab" | "sidebar"; compact?: boolean;
    /** The shells the agent runs in the background. */
    shells?: SessionShell[];
  }>();
  const report = getContext<SystemBannerReporter | undefined>(SYSTEM_BANNER_CONTEXT);
  const environments = $derived(withoutDismissed(environmentsForSession($sessionEnvironments, sessionId), $dismissedEnvironments));
  const running = $derived(runningEnvironments(environments));
  const shownShells = $derived(withoutDismissed(shells as SessionShell[], $dismissedEnvironments));
  const runningShells = $derived(shownShells.filter((shell: SessionShell) => shell.status === "running"));
  const servers = $derived(environments.filter((item) => item.kind !== "database"));
  const databases = $derived(environments.filter((item) => item.kind === "database"));
  const busyCount = $derived(running.length + runningShells.length);
  const visible = $derived(variant === "fab" ? environments.length + shownShells.length > 0 : busyCount > 0);
  const databaseOnly = $derived(running.length > 0 && !runningShells.length && running.every((item) => item.kind === "database"));
  const shellsOnly = $derived(!environments.length && shownShells.length > 0);
  let open = $state(false);
  type EnvironmentTab = "servers" | "databases" | "shells";
  const menuId = $props.id();
  const tabs: EnvironmentTab[] = ["servers", "databases", "shells"];
  let activeTab = $state<EnvironmentTab>("servers");
  let panel = $state<HTMLDivElement | null>(null);
  const selectedEnvironments = $derived(activeTab === "servers" ? servers : activeTab === "databases" ? databases : []);
  const finished = $derived(activeTab === "shells" ? shownShells.filter((shell) => shell.status !== "running") : selectedEnvironments.filter((item) => item.status !== "running" && item.status !== "stopping"));
  let trigger = $state<HTMLButtonElement | null>(null);
  let menu = $state<HTMLElement | null>(null);
  let busy = $state<string | null>(null);
  let error = $state("");
  let reducedMotion = $state(false);
  let left = $state(0);
  let top = $state(0);
  let maxHeight = $state(360);
  const tr = (en: string, pt: string) => language === "pt-BR" ? pt : en;
  const tabLabel = (tab: EnvironmentTab) => tab === "servers" ? tr("Servers", "Servidores") : tab === "databases" ? tr("Databases", "Bancos") : "Shells";
  const tabCount = (tab: EnvironmentTab) => tab === "servers" ? servers.length : tab === "databases" ? databases.length : shownShells.length;
  function selectTab(tab: EnvironmentTab) {
    activeTab = tab;
    if (panel) panel.scrollTop = 0;
  }
  async function navigateTabs(event: KeyboardEvent, current: EnvironmentTab) {
    const index = tabs.indexOf(current);
    const next = event.key === "ArrowRight" ? (index + 1) % tabs.length : event.key === "ArrowLeft" ? (index + tabs.length - 1) % tabs.length : event.key === "Home" ? 0 : event.key === "End" ? tabs.length - 1 : -1;
    if (next < 0) return;
    event.preventDefault();
    selectTab(tabs[next]);
    await tick();
    menu?.querySelector<HTMLButtonElement>(`[data-environment-tab="${tabs[next]}"]`)?.focus();
  }
  const label = $derived(busyCount
    ? tr(`${busyCount} running environment${busyCount > 1 ? "s" : ""} and shell${busyCount > 1 ? "s" : ""}`, `${busyCount} ambiente${busyCount > 1 ? "s" : ""} e shell${busyCount > 1 ? "s" : ""} rodando`)
    : tr("Session environments", "Ambientes da sessão"));
  const shellStatus = (shell: SessionShell) => ({
    running: tr("Running", "Rodando"),
    completed: tr("Finished", "Concluído"),
    failed: tr("Failed", "Falhou"),
    interrupted: tr("Stopped", "Parado"),
  })[shell.status];

  function positionMenu() {
    if (!trigger || !menu) return;
    copyResolvedColorTokens(trigger, menu, ["raised", "text", "strong", "muted", "line", "accent", "subtle", "accent-soft", "menu-line", "menu-shade"].map((token) => ({ source: `--workspace-${token}` })));
    const rect = trigger.getBoundingClientRect();
    const width = Math.min(324, window.innerWidth - 24);
    const height = Math.min(menu.scrollHeight, window.innerHeight - 32, 390);
    left = Math.max(12, Math.min(variant === "sidebar" ? rect.right + 10 : rect.left, window.innerWidth - width - 12));
    top = Math.max(12, Math.min(variant === "sidebar" ? rect.top : rect.top - height - 10, window.innerHeight - height - 12));
    maxHeight = Math.min(390, window.innerHeight - top - 12);
  }

  function floatMenu(node: HTMLElement) {
    menu = node;
    const retain = (event: PointerEvent) => event.stopPropagation();
    node.addEventListener("pointerdown", retain);
    document.body.appendChild(node);
    positionMenu();
    const observer = new ResizeObserver(positionMenu);
    observer.observe(node);
    return { destroy() { observer.disconnect(); node.removeEventListener("pointerdown", retain); menu = null; node.remove(); } };
  }

  async function toggle(event: MouseEvent) {
    event.stopPropagation();
    if (!open) window.dispatchEvent(new CustomEvent("lume:environment-menu-open", { detail: trigger }));
    open = !open;
    if (open) {
      error = "";
      activeTab = servers.length ? "servers" : databases.length ? "databases" : "shells";
      await refreshSessionEnvironments();
      await tick();
      positionMenu();
      menu?.focus();
    }
  }
  function close(returnFocus = false) { open = false; if (returnFocus) trigger?.focus(); }
  function showError(value: unknown) {
    error = String(value);
    report?.({ id: `environment-${sessionId}`, message: error, tone: "error" });
  }
  async function stop(environment: SessionEnvironment) {
    busy = environment.id;
    error = "";
    try { await stopSessionEnvironment(sessionId, environment.id); }
    catch (value) { showError(value); }
    finally { busy = null; }
  }
  async function browse(url: string) { try { await openUrl(url); } catch (value) { showError(value); } }
  function status(environment: SessionEnvironment) {
    switch (environment.status) {
      case "running": return environment.id.startsWith("docker-") ? tr("Container running", "Contêiner em execução") : tr("Port open", "Porta aberta");
      case "stopping": return tr("Stopping…", "Parando…");
      case "idle": return tr("No open port", "Sem porta aberta");
      case "stopped": return tr("Stopped", "Parado");
      default: return tr("Status unavailable", "Estado indisponível");
    }
  }
  $effect(() => { if (!visible) open = false; });
  $effect(() => {
    if (!open) return;
    const outside = (event: PointerEvent) => {
      if (!menu?.contains(event.target as Node) && !trigger?.contains(event.target as Node)) close();
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key === "Escape") { event.stopPropagation(); close(true); }
    };
    const scroll = (event: Event) => { if (!menu?.contains(event.target as Node)) positionMenu(); };
    const otherMenu = (event: Event) => { if ((event as CustomEvent).detail !== trigger) close(); };
    document.addEventListener("pointerdown", outside);
    document.addEventListener("keydown", escape, true);
    document.addEventListener("scroll", scroll, true);
    window.addEventListener("resize", positionMenu);
    window.addEventListener("lume:environment-menu-open", otherMenu);
    return () => {
      document.removeEventListener("pointerdown", outside);
      document.removeEventListener("keydown", escape, true);
      document.removeEventListener("scroll", scroll, true);
      window.removeEventListener("resize", positionMenu);
      window.removeEventListener("lume:environment-menu-open", otherMenu);
    };
  });
  onMount(() => { reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches; });
</script>

{#if visible}
  <button bind:this={trigger} class="environment-trigger" class:fab={variant === "fab"} class:compact class:active={busyCount > 0} class:open
    type="button" aria-label={label} data-tooltip={label} aria-haspopup="dialog" aria-expanded={open}
    onclick={toggle} onpointerdown={(event) => event.stopPropagation()} draggable="false">
    <LumeIcon name={shellsOnly ? "terminal" : databaseOnly ? "database" : "server"} size={variant === "fab" ? 20 : 15} />
    {#if variant === "fab" && busyCount > 1}<span class="environment-count">{busyCount}</span>{/if}
  </button>
{/if}

{#if open}
  <div use:floatMenu class="environment-menu" role="dialog" aria-label={tr("Session environments", "Ambientes da sessão")} tabindex="-1"
    style:left={`${left}px`} style:top={`${top}px`} style:max-height={`${maxHeight}px`}
    transition:fly={{ y: variant === "fab" ? 6 : 0, x: variant === "sidebar" ? -4 : 0, duration: reducedMotion ? 0 : 180, easing: cubicOut }}>
    <header><strong>{tr("Environments", "Ambientes")}</strong>{#if finished.length}<button type="button" class="dismiss-finished" onclick={() => dismissEnvironments(finished.map((item) => item.id))}>{tr("Clear stopped", "Limpar parados")}</button>{/if}<button type="button" aria-label={tr("Close environments", "Fechar ambientes")} onclick={() => close(true)}><LumeIcon name="close" size={15} /></button></header>
    <div class="environment-tabs" role="tablist" aria-label={tr("Environment type", "Tipo de ambiente")}>
      {#each tabs as tab (tab)}
        <button type="button" role="tab" id={`${menuId}-${tab}`} data-environment-tab={tab} aria-label={`${tabLabel(tab)} (${tabCount(tab)})`} aria-selected={activeTab === tab} aria-controls={`${menuId}-panel`} tabindex={activeTab === tab ? 0 : -1} onclick={() => selectTab(tab)} onkeydown={(event) => void navigateTabs(event, tab)}>
          <span>{tabLabel(tab)}</span><span class="tab-count">{tabCount(tab)}</span>
        </button>
      {/each}
    </div>
    <div class="environment-panel" bind:this={panel} role="tabpanel" id={`${menuId}-panel`} aria-labelledby={`${menuId}-${activeTab}`} tabindex="0">
    {#if activeTab !== "shells"}
    <div class="environment-list">
      {#each selectedEnvironments as environment (environment.id)}
        <article class="environment-row" class:stopped={environment.status === "stopped"}>
          <div class="environment-head">
            <span class="environment-mark"><LumeIcon name={environment.kind === "database" ? "database" : "server"} size={19} /></span>
            <div class="environment-name"><strong>{environment.name}</strong><div class="environment-state"><i class:live={environment.status === "running"}></i><span>{status(environment)}</span></div></div>
            <time>{environmentElapsed(environment)}</time>
          </div>
          <div class="environment-foot">
            <div class="environment-ports">
              {#each environment.ports as port (`${port.address}:${port.port}`)}
                {#if port.url && environment.status === "running"}
                  <button type="button" class="port-link" data-tooltip={tr("Open in browser", "Abrir no navegador")} onclick={() => void browse(port.url!)}><span>:{port.port}</span><LumeIcon name="external" size={11} /></button>
                {:else}<span class="port-label">:{port.port}</span>{/if}
              {/each}
              <span class="environment-pid">{environment.id.startsWith("docker-") ? tr("Docker · read-only", "Docker · somente leitura") : `PID ${environment.processId}`}</span>
            </div>
            {#if environment.status !== "running" && environment.status !== "stopping"}
              <button class="dismiss-environment" type="button" aria-label={tr(`Hide ${environment.name}`, `Ocultar ${environment.name}`)} title={tr("Hide from this list", "Ocultar desta lista")} onclick={() => dismissEnvironments([environment.id])}><LumeIcon name="close" size={12} />{tr("Dismiss", "Dispensar")}</button>
            {/if}
            {#if environment.status !== "stopped" && !environment.id.startsWith("docker-")}
              <button class="stop-environment" type="button" disabled={!environment.canStop || busy === environment.id}
                aria-label={tr(`Stop ${environment.name}`, `Parar ${environment.name}`)} title={tr("Stop this process", "Parar este processo")}
                onclick={() => void stop(environment)}>
                {#if busy === environment.id || environment.status === "stopping"}<LumeIcon name="refresh" size={13} />{tr("Stopping", "Parando")}{:else}<LumeIcon name="stop" size={13} />{tr("Stop", "Parar")}{/if}
              </button>
            {/if}
          </div>
        </article>
      {/each}
    </div>
    {#if !selectedEnvironments.length}<p class="environment-empty">{activeTab === "servers" ? tr("No servers in this session.", "Nenhum servidor nesta sessão.") : tr("No databases in this session.", "Nenhum banco nesta sessão.")}</p>{/if}
    {:else}
      <div class="environment-list">
        {#each shownShells as shell (shell.id)}
          <article class="environment-row shell-row" class:stopped={shell.status !== "running"}>
            <div class="environment-head">
              <span class="environment-mark"><LumeIcon name="terminal" size={18} /></span>
              <div class="environment-name"><strong title={shell.title}>{shell.title}</strong><div class="environment-state"><i class:live={shell.status === "running"} class:failed={shell.status === "failed"}></i><span>{shellStatus(shell)}</span></div></div>
              {#if shell.status === "running"}<time>{shellElapsed(shell)}</time>{:else}<button class="dismiss-environment" type="button" aria-label={tr(`Hide ${shell.title}`, `Ocultar ${shell.title}`)} title={tr("Hide from this list", "Ocultar desta lista")} onclick={() => dismissEnvironments([shell.id])}><LumeIcon name="close" size={12} /></button>{/if}
            </div>
            {#if shell.command !== shell.title}<code class="shell-command" title={shell.command}>{shell.command}</code>{/if}
          </article>
        {/each}
      </div>
      {#if !shownShells.length}<p class="environment-empty">{tr("No background shells in this session.", "Nenhum shell em segundo plano nesta sessão.")}</p>{/if}
    {/if}
    </div>
    {#if error || $sessionEnvironments.error}<p class="environment-error" role="alert">{error || $sessionEnvironments.error}</p>{/if}
  </div>
{/if}

<style>
  .environment-trigger { position: relative; width: 24px; height: 24px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 7px; color: var(--workspace-muted); background: transparent; cursor: pointer; transition: color 140ms ease, background 140ms ease; }
  .environment-trigger.active { color: var(--workspace-accent); }
  .environment-trigger:hover, .environment-trigger.open { color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .environment-trigger.fab { width: 38px; height: 38px; border-radius: 13px; color: var(--workspace-text); background: linear-gradient(180deg, color-mix(in srgb, var(--workspace-raised) 82%, #fff) 0%, var(--workspace-raised) 55%, color-mix(in srgb, var(--workspace-raised) 90%, #000) 100%); box-shadow: inset 0 1px 0 color-mix(in srgb, #fff 70%, transparent), inset 0 -2px 0 color-mix(in srgb, #000 12%, transparent), 0 2px 0 color-mix(in srgb, var(--workspace-line) 90%, #000), 0 7px 14px rgba(17, 35, 27, .22); transition: color 140ms ease, transform 120ms ease, box-shadow 120ms ease; }
  .environment-trigger.fab.active { color: var(--workspace-accent); }
  .environment-trigger.fab:hover, .environment-trigger.fab.open { transform: translateY(-1px); box-shadow: inset 0 1px 0 color-mix(in srgb, #fff 70%, transparent), inset 0 -2px 0 color-mix(in srgb, #000 12%, transparent), 0 3px 0 color-mix(in srgb, var(--workspace-line) 90%, #000), 0 10px 18px rgba(17, 35, 27, .26); }
  .environment-trigger.fab:active { transform: translateY(2px); box-shadow: inset 0 1px 2px color-mix(in srgb, #000 20%, transparent), 0 0 0 color-mix(in srgb, var(--workspace-line) 90%, #000), 0 2px 5px rgba(17, 35, 27, .2); }
  .environment-trigger.compact { width: 24px; height: 24px; border-radius: 7px; background: var(--workspace-sidebar); }
  .environment-trigger:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: 3px; }
  .environment-count { position: absolute; top: -3px; right: -3px; min-width: 15px; height: 15px; padding: 0 3px; display: grid; place-items: center; border-radius: 8px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 10px; font-weight: 750; font-variant-numeric: tabular-nums; }
  .environment-menu { position: fixed; z-index: 300; width: min(324px, calc(100vw - 24px)); padding: 8px; display: flex; flex-direction: column; overflow: hidden; box-sizing: border-box; border: 1px solid var(--workspace-menu-line, color-mix(in srgb, var(--workspace-strong) 24%, var(--workspace-raised))); border-radius: 14px; color: var(--workspace-text); background: var(--workspace-raised); box-shadow: 0 14px 42px var(--workspace-menu-shade, rgba(8, 18, 13, .3)); font-family: inherit; outline: none; }
  .environment-menu header { display: flex; align-items: center; justify-content: space-between; padding: 4px 5px 9px; }
  .environment-menu header > strong { color: var(--workspace-strong); font-size: 12px; font-weight: 700; }
  .environment-menu button { border: 0; padding: 0; color: var(--workspace-muted); background: transparent; cursor: pointer; }
  .environment-menu button:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: 2px; }
  .environment-tabs { display: flex; gap: 4px; flex: 0 0 auto; padding: 0 2px 7px; border-bottom: 1px solid var(--workspace-line); }
  .environment-menu .environment-tabs button { min-width: 0; min-height: 30px; flex: 1 1 0; display: flex; align-items: center; justify-content: center; gap: 5px; border-radius: 7px; font-size: 10px; font-weight: 700; transition: color 140ms ease, background 140ms ease; }
  .environment-menu .environment-tabs button:hover { color: var(--workspace-strong); background: var(--workspace-subtle); }
  .environment-menu .environment-tabs button[aria-selected="true"] { color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .tab-count { font-size: 9px; font-variant-numeric: tabular-nums; opacity: .75; }
  .environment-panel { min-height: 0; padding-top: 8px; overflow: auto; overscroll-behavior: contain; scrollbar-width: thin; scrollbar-color: var(--workspace-line) transparent; }
  .environment-panel:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: -2px; border-radius: 8px; }
  .environment-empty { margin: 0; padding: 22px 10px; color: var(--workspace-muted); font-size: 11px; line-height: 1.45; text-align: center; }
  .environment-menu header > button { width: 24px; height: 24px; display: grid; place-items: center; border-radius: 6px; }
  .environment-menu button:hover:not(:disabled) { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .environment-list { display: grid; gap: 7px; }
  .environment-row { min-width: 0; display: grid; gap: 9px; padding: 10px; border: 1px solid var(--workspace-line); border-radius: 11px; background: var(--workspace-subtle); }
  .environment-head { min-width: 0; display: flex; align-items: center; gap: 9px; }
  .environment-mark { display: grid; place-items: center; width: 32px; height: 32px; flex: 0 0 auto; border-radius: 9px; color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .environment-row.stopped .environment-mark { color: var(--workspace-muted); background: transparent; border: 1px solid var(--workspace-line); }
  .environment-name { flex: 1; min-width: 0; display: grid; gap: 3px; }
  .environment-name strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--workspace-strong); font-size: 12px; font-weight: 700; }
  .environment-head time { align-self: flex-start; color: var(--workspace-muted); font-size: 10px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .environment-state { display: flex; align-items: center; gap: 5px; color: var(--workspace-muted); font-size: 10px; }
  .environment-state i { width: 6px; height: 6px; border-radius: 50%; background: var(--workspace-muted); }
  .shell-command { min-width: 0; overflow: hidden; padding: 5px 7px; border-radius: 6px; color: var(--workspace-text); background: var(--workspace-raised); font: 10.5px/1.4 var(--lume-font-code, ui-monospace, monospace); text-overflow: ellipsis; white-space: nowrap; }
  .environment-state i.failed { background: #c0554f; }
  .environment-state i.live { background: #3f9b69; box-shadow: 0 0 0 3px color-mix(in srgb, #3f9b69 22%, transparent); }
  .environment-foot { min-width: 0; display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .environment-ports { min-width: 0; display: flex; flex-wrap: wrap; align-items: center; gap: 5px; }
  .environment-pid { color: var(--workspace-muted); font-size: 10px; font-variant-numeric: tabular-nums; }
  .environment-menu .port-link, .port-label { display: inline-flex; align-items: center; gap: 5px; padding: 3px 7px; border-radius: 6px; color: var(--workspace-accent); background: var(--workspace-raised); border: 1px solid var(--workspace-line); font-size: 10px; font-variant-numeric: tabular-nums; }
  .port-label { color: var(--workspace-muted); }
  .environment-menu header > button.dismiss-finished { width: auto; height: 24px; margin: 0 4px 0 auto; padding: 0 9px; border: 0; color: var(--workspace-muted); background: transparent; font-size: 10px; font-weight: 700; cursor: pointer; }
  .environment-menu header > button.dismiss-finished:hover { color: var(--workspace-strong); background: var(--workspace-subtle); }
  .environment-menu .dismiss-environment { height: 26px; min-width: 26px; padding: 0 9px 0 7px; display: inline-flex; align-items: center; justify-content: center; gap: 5px; flex: 0 0 auto; border: 0; border-radius: 7px; color: var(--workspace-muted); background: transparent; font-size: 10px; font-weight: 700; cursor: pointer; }
  .environment-menu .shell-row .dismiss-environment { padding: 0; width: 24px; height: 24px; min-width: 0; border-radius: 50%; }
  .environment-menu .dismiss-environment:hover { color: var(--workspace-strong); background: var(--workspace-subtle); }
  .environment-menu .dismiss-environment:focus-visible, .environment-menu header > button.dismiss-finished:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: 1px; }
  .environment-menu .stop-environment { height: 26px; padding: 0 10px 0 8px; display: inline-flex; align-items: center; gap: 5px; flex: 0 0 auto; border: 1px solid color-mix(in srgb, #c0554f 55%, transparent); border-radius: 7px; color: #c0554f; background: color-mix(in srgb, #c0554f 10%, transparent); font-size: 10px; font-weight: 750; transition: color 120ms ease, background 120ms ease; }
  .environment-menu .stop-environment:hover:not(:disabled) { color: #fff; background: #c0554f; }
  .environment-menu .stop-environment:disabled { opacity: .5; cursor: default; }
  .environment-error { margin: 5px; padding: 8px; border-radius: 7px; color: var(--workspace-text); background: var(--workspace-subtle); font-size: 11px; line-height: 1.5; overflow-wrap: anywhere; }
  @media (prefers-reduced-motion: reduce) { .environment-trigger, .environment-trigger.fab { transition: none; } }
</style>
