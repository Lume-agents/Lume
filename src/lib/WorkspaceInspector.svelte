<script module lang="ts">
  import type { McpServer } from "$lib/lume";

  // The inspector is rebuilt each time it opens; what it already read about a session is kept for the app's lifetime.
  const mcpCache = new Map<string, McpServer[]>();
  const usageRead = new Set<string>();
</script>

<script lang="ts">
  import BrandIcon from "$lib/BrandIcon.svelte";
  import FileTypeIcon from "$lib/FileTypeIcon.svelte";
  import TokenMetrics from "$lib/TokenMetrics.svelte";
  import InspectorNotes from "$lib/InspectorNotes.svelte";
  import type { PromptJumpTarget } from "$lib/tokenUsage";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import McpAddDialog from "$lib/McpAddDialog.svelte";
  import {
    abortMcpLogin,
    beginMcpLogin,
    clearMcpLoginState,
    getMcpLoginState,
    openMcpAuthUrl,
    subscribeMcpChanged,
  } from "$lib/mcpActions.svelte";
  import { canLoginMcpServer, mcpAgentCapabilities } from "$lib/mcpHelpers";
  import LumeSelect, { type LumeSelectOption } from "$lib/LumeSelect.svelte";
  import RepositoryPanel from "$lib/RepositoryPanel.svelte";
  import ChatConfiguration from "$lib/ChatConfiguration.svelte";
  import { fly } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import ThreadAvatar from "$lib/ThreadAvatar.svelte";
  import { transientScrollbar } from "$lib/transientScrollbar";
  import { groupFilesByFolder } from "$lib/fileChanges";
  import FileFolder from "$lib/FileFolder.svelte";
  import type { AgentSession, SessionActivity } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import { displayText } from "$lib/i18n";
  import { listSessionMcpServers, refreshAgentRateLimits } from "$lib/lume";
  import { buildLatestReviewTurn } from "$lib/reviewDiffs";
  import { subagentsForSession } from "$lib/workspaceAgents";
  import { expectedUsageLimitCount, stacksUsageGauges, usageGaugeGroups } from "$lib/usageGauges";
  import { usagePollInterval } from "$lib/usagePolling";

  let {
    session,
    language = "en",
    onClose,
    onOpenReview,
    onOpenCommitFile,
    onOpenWorkingFile,
    variant = "workspace",
    showCloseButton = true,
    section = $bindable("session"),
    sessionOptions = [],
    onSelectSession,
    loading = false,
    onJumpToPrompt,
  } = $props<{
    session: (AgentSession & { activityTotal?: number }) | null;
    language?: Language;
    onClose?: () => void;
    onOpenReview?: (path?: string) => void;
    onOpenCommitFile?: (commit: { oid: string; subject: string }, path: string) => void;
    onOpenWorkingFile?: (path: string) => void;
    variant?: "workspace" | "orb";
    showCloseButton?: boolean;
    section?: "session" | "repository";
    sessionOptions?: LumeSelectOption[];
    onSelectSession?: (sessionId: string) => void;
    loading?: boolean;
    /** Scrolls the session's chat to one of its prompts. */
    onJumpToPrompt?: (target: PromptJumpTarget) => void;
  }>();

  let mcpServers = $state<McpServer[]>([]);
  let mcpProbing = $state(false);
  let mcpLoading = $state(false);
  let mcpAddOpen = $state(false);
  let mcpKey = "";
  const mcpAgents = ["codex", "claude_code", "opencode", "antigravity"];
  const mcpOrder = ["needs_auth", "connected", "failed", "unknown", "disabled"];
  const mcpCaps = $derived(mcpAgentCapabilities(session?.agent));
  $effect(() => {
    const id = session?.id;
    const agent = session?.agent;
    if (!id || !agent || !mcpAgents.includes(agent)) { mcpKey = ""; mcpServers = []; return; }
    if (mcpKey === id) return;
    mcpKey = id;
    const cached = mcpCache.get(id);
    if (cached) { mcpServers = cached; mcpLoading = false; return; }
    mcpServers = [];
    mcpLoading = true;
    void loadMcp(id, agent);
  });
  $effect(() => {
    return subscribeMcpChanged(() => {
      mcpCache.clear();
      if (session?.id && mcpAgents.includes(session.agent)) {
        void loadMcp(session.id, session.agent);
      }
    });
  });
  /** Reads the servers again, ignoring what was read once for this session. */
  function reloadMcp() {
    const id = session?.id;
    const agent = session?.agent;
    if (!id || !agent || !mcpAgents.includes(agent)) return;
    mcpCache.delete(id);
    mcpKey = id;
    mcpServers = [];
    mcpLoading = true;
    void loadMcp(id, agent);
  }
  async function loadMcp(id: string, agent: string) {
    try {
      const configured = await listSessionMcpServers(id, false);
      if (mcpKey !== id) return;
      mcpServers = configured;
      mcpLoading = false;
      if (!mcpAgentCapabilities(agent)?.supportsProbe) { mcpCache.set(id, configured); return; }
      mcpProbing = true;
      const live = await listSessionMcpServers(id, true);
      mcpCache.set(id, live);
      if (mcpKey === id) mcpServers = live;
    } catch { /* The list is informational; the section stays with what was read. */ }
    finally { if (mcpKey === id) { mcpProbing = false; mcpLoading = false; } }
  }
  const sortedMcp = $derived([...mcpServers].sort((a, b) => mcpOrder.indexOf(a.status) - mcpOrder.indexOf(b.status)));
  const mcpNeedsAuthCount = $derived(mcpServers.filter((item) => item.status === "needs_auth").length);
  function mcpStatusLabel(status: string) {
    return ({
      connected: tr("Connected", "Conectado"),
      needs_auth: tr("Needs sign-in", "Precisa de login"),
      failed: tr("Failed", "Falhou"),
      disabled: tr("Disabled", "Desativado"),
    } as Record<string, string>)[status] ?? tr("Not checked", "Não verificado");
  }
  function mcpScopeLabel(scope: string) {
    return ({ user: tr("User", "Usuário"), project: tr("Project", "Projeto"), local: tr("Local", "Local"), account: tr("Account", "Conta") } as Record<string, string>)[scope] ?? scope;
  }

  let noteCount = $state(0);
  let usageRefreshing = $state(false);
  let usageSettledKey = $state("");
  let usagePendingKey = $state("");
  let requestedUsageKey = "";
  // While a prompt runs, only the usage and the metrics follow it live; the changed files and subagents
  // are read once the task stops, so the rest of the Inspector does not redraw on every event.
  let settledView: { id: string; turn: ReturnType<typeof buildLatestReviewTurn>; subagents: ReturnType<typeof subagentsForSession> } | null = null;
  const settled = $derived.by(() => {
    if (!session) return null;
    if (session.status === "running" && settledView?.id === session.id) return settledView;
    settledView = {
      id: session.id,
      turn: buildLatestReviewTurn(session.activities, session.results, session.workingDirectory),
      subagents: subagentsForSession(session),
    };
    return settledView;
  });
  const latestTurn = $derived(settled?.turn ?? null);
  const changes = $derived(latestTurn?.files ?? []);
  const visibleChanges = $derived(changes.slice(0, 6));
  const subagents = $derived(settled?.subagents ?? []);
  const visibleSubagents = $derived([...subagents]
    .sort((left, right) => Number(["running", "waiting"].includes(right.status)) - Number(["running", "waiting"].includes(left.status)) || right.updatedAt - left.updatedAt)
    .slice(0, 5));
  const totalAdded = $derived(changes.reduce((total, file) => total + file.added, 0));
  const totalRemoved = $derived(changes.reduce((total, file) => total + file.removed, 0));
  // The first read of a session's limits is the only wait worth showing; later refreshes keep the last values.
  const usageLoading = $derived(Boolean(session && hasUsage(session.agent) && usagePendingKey !== usageSettledKey && !session.rateLimits?.length));
  const usageGroups = $derived(usageGaugeGroups(session?.rateLimits ?? [], language));
  // Say why the last refresh failed, so empty or stale gauges are not mistaken for current usage.
  const usageError = $derived(usageLoading ? "" : session?.rateLimitsError ?? "");
  const usagePlaceholders = $derived(session ? expectedUsageLimitCount(session.agent) : 0);
  const usageStacked = $derived(session ? stacksUsageGauges(session.agent, session.rateLimits?.length ?? 0) : false);
  const automaticAccess = $derived(session?.permissionProfile.mode !== "full_access" && ["auto_review", "approve_for_me"].includes(session?.permissionProfile.approvalsReviewer?.replaceAll("-", "_") ?? ""));
  const fullAccess = $derived(session?.permissionProfile.mode === "full_access");

  $effect(() => {
    // Claude does not push its limits, so they are refreshed after every turn.
    const key = session && hasUsage(session.agent)
      ? `${session.agent}:${session.nativeSessionId ?? session.id}${session.agent === "claude_code" ? `:${session.status}` : ""}`
      : "";
    if (!key || key === requestedUsageKey) return;
    requestedUsageKey = key;
    if (usageRead.has(key)) { usagePendingKey = usageSettledKey = key; return; }
    usagePendingKey = key;
    void refreshUsage(key);
  });

  // A running task spends the limits as it goes, so they are read again on a timer while it runs.
  $effect(() => {
    const interval = session && hasUsage(session.agent) ? usagePollInterval(session.agent, session.status) : null;
    if (!interval) return;
    const timer = window.setInterval(() => {
      if (!document.hidden) void refreshUsage(usagePendingKey || requestedUsageKey);
    }, interval);
    return () => window.clearInterval(timer);
  });

  // The usage read returns at once (the app reads it in the background), so the icon turns for a moment
  // anyway: the click needs an answer you can see.
  let refreshClicked = $state(false);
  const inspectorRefreshing = $derived(refreshClicked || usageRefreshing || mcpLoading || mcpProbing);
  /** Reads again what the Inspector otherwise reads once per session: the usage and the MCP servers. */
  function refreshInspector() {
    if (!session || inspectorRefreshing) return;
    refreshClicked = true;
    window.setTimeout(() => (refreshClicked = false), 700);
    if (hasUsage(session.agent)) {
      const key = requestedUsageKey || `${session.agent}:${session.nativeSessionId ?? session.id}`;
      usageRead.delete(key);
      void refreshUsage(key);
    }
    reloadMcp();
  }

  function tr(english: string, portuguese: string) {
    return language === "pt-BR" ? portuguese : english;
  }

  function subagentStatus(status: (typeof subagents)[number]["status"]) {
    if (status === "running") return tr("Working", "Executando");
    if (status === "waiting") return tr("Waiting", "Aguardando");
    if (status === "failed") return tr("Failed", "Falhou");
    if (status === "interrupted") return tr("Interrupted", "Interrompido");
    return tr("Finished", "Concluído");
  }

  function hasUsage(agent: AgentSession["agent"]) {
    return expectedUsageLimitCount(agent) > 0;
  }

  async function refreshUsage(key: string) {
    if (!session || !hasUsage(session.agent) || usageRefreshing) {
      if (!session || !hasUsage(session.agent)) usageSettledKey = key;
      return;
    }
    usageRefreshing = true;
    try {
      await refreshAgentRateLimits(session.agent);
      usageRead.add(key);
    } catch { /* Keep the last known usage without adding noisy inspector copy. */ }
    finally {
      usageRefreshing = false;
      usageSettledKey = usagePendingKey;
    }
  }
</script>

<aside class="workspace-inspector" class:has-session={Boolean(session)} class:orb-inspector={variant === "orb"} aria-label={tr("Session inspector", "Inspector da sessão")}>
  <header>
    {#if session}
      <span class="agent-icon"><BrandIcon name={session.agent} size={21} /></span>
      <span class="header-copy">
        {#if variant === "orb" && onSelectSession && sessionOptions.length}
          <LumeSelect
            value={session.id}
            options={sessionOptions}
            ariaLabel={tr("Session to inspect", "Sessão para inspecionar")}
            minWidth={0}
            menuMinWidth={260}
            variant="heading"
            onValueChange={onSelectSession}
          />
        {:else}
          <strong>{session.sessionName?.trim() || session.project || session.agentLabel}</strong>
        {/if}
        <small>{tr("Inspector", "Inspector")} · {displayText(language, session.statusLabel)}</small>
      </span>
      {#if automaticAccess}
        <span class="inspector-access-badge auto-review">
          <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M6.8.8 2.9 6.3h2.5L4.9 11l4.2-5.7H6.5Z" /></svg>
          <span>{tr("Approve for me", "Aprovar por mim")}</span>
        </span>
      {:else if fullAccess}
        <span class="inspector-access-badge full-access">
          <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M3 5V3.7a3 3 0 0 1 5.6-1.5M2.2 5.2h7.6v5.5H2.2Z" /></svg>
          <span>{tr("Full access", "Acesso total")}</span>
        </span>
      {/if}
    {:else}
      <span class="header-copy"><strong>{tr("Inspector", "Inspector")}</strong><small>{tr("No session selected", "Nenhuma sessão selecionada")}</small></span>
    {/if}
    {#if session}
      <button class="inspector-refresh" class:spinning={inspectorRefreshing} type="button" disabled={inspectorRefreshing} aria-label={tr("Refresh inspector", "Atualizar inspector")} title={tr("Refresh usage and MCP servers", "Atualizar o uso e os servidores MCP")} onclick={refreshInspector}>
        <LumeIcon name="refresh" size={16} />
      </button>
    {/if}
    {#if showCloseButton}
      <button type="button" aria-label={tr("Close inspector", "Fechar inspector")} title={tr("Close inspector", "Fechar inspector")} onclick={() => onClose?.()}>
        <LumeIcon name="close" size={16} />
      </button>
    {/if}
  </header>

  {#if session}
    <nav class="inspector-tabs" aria-label={tr("Inspector sections", "Seções do Inspector")}>
      <button type="button" class:active={section === "session"} aria-pressed={section === "session"} onclick={() => (section = "session")}><LumeIcon name="inspector" size={14} />{tr("Chat overview", "Visão do chat")}</button>
      <button type="button" class:active={section === "repository"} aria-pressed={section === "repository"} onclick={() => (section = "repository")}><LumeIcon name="repository" size={14} />{tr("Repository", "Repositório")}</button>
    </nav>
    {#if section === "repository"}
      <div class="inspector-scroll" use:transientScrollbar in:fly={{ y: 8, duration: 200, easing: cubicOut }}><RepositoryPanel {session} {language} compact {onOpenCommitFile} {onOpenWorkingFile} /></div>
    {:else}
    <div class="inspector-scroll" use:transientScrollbar in:fly={{ y: 8, duration: 200, easing: cubicOut }}>
      {#if hasUsage(session.agent)}
        <section class="usage-section" class:stacked={usageStacked} aria-label={tr(`${session.agentLabel} usage`, `Uso do ${session.agentLabel}`)}>
          <div class="usage-gauges" class:loading={usageRefreshing && !usageGroups.length} aria-busy={usageLoading}>
            {#each usageGroups as group (group.label)}
              <div class="usage-group" role={group.label ? "group" : undefined} aria-label={group.label || undefined}>
                <div class="usage-group-gauges">
                  {#each group.gauges as gauge (gauge.id)}
                    <div class="usage-gauge" style:--usage-remaining={gauge.remaining} role="img" aria-label={gauge.title} title={gauge.title}>
                      <svg viewBox="0 0 60 39" aria-hidden="true">
                        <path class="gauge-track" pathLength="100" d="M7 33a23 23 0 0 1 46 0" />
                        <path class="gauge-progress" pathLength="100" d="M7 33a23 23 0 0 1 46 0" style:stroke-dasharray={`${gauge.remaining} 100`} />
                      </svg>
                      <strong aria-hidden="true">{gauge.remaining}<small>%</small></strong>
                      <em aria-hidden="true">{gauge.window}</em>
                    </div>
                  {/each}
                </div>
                {#if group.label}<span class="usage-group-label">{group.label}</span>{/if}
              </div>
            {:else}
              {#each { length: usagePlaceholders }, index (index)}<i></i>{/each}
            {/each}
          </div>
          {#if usageError}
            <p class="usage-error" role="status"><strong>{tr("Usage unavailable", "Uso indisponível")}</strong> {usageError}</p>
          {/if}
        </section>
      {/if}

      {#if session.promptTokenUsage?.length}
        <details class="inspector-section metrics-section" open>
          <summary><svg class="metrics-icon" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20V10M10 20V4M16 20v-7M22 20H2" /></svg><span>{tr("Metrics", "Métricas")}</span><em>{session.promptTokenUsage.length}</em></summary>
          <TokenMetrics samples={session.promptTokenUsage} agent={session.agent} {language} onJump={onJumpToPrompt} />
        </details>
      {/if}

      {#if mcpAgents.includes(session.agent) && mcpLoading && !mcpServers.length}
        <section class="mcp-loading" role="status" aria-busy="true" aria-label={tr("Loading MCP servers", "Carregando servidores MCP")}>
          <div class="mcp-skel-header">
            <span class="lume-skel" style="width: 14px; height: 14px; border-radius: 4px;"></span>
            <span class="lume-skel" style="width: 48px; height: 11px;"></span>
          </div>
          <div class="mcp-skel-rows" aria-hidden="true">
            {#each [0, 1, 2] as idx (idx)}
              <div class="mcp-skel-row" style={`--skel-delay: ${idx * 65}ms`}>
                <span class="lume-skel lume-skel-circle" style="width: 8px; height: 8px;"></span>
                <span class="mcp-skel-copy">
                  <span class="lume-skel" style={`width: ${52 + idx * 14}%; height: 10px;`}></span>
                  <span class="lume-skel" style={`width: ${76 - idx * 10}%; height: 8px;`}></span>
                </span>
                <span class="lume-skel lume-skel-pill" style="width: 36px; height: 14px;"></span>
              </div>
            {/each}
          </div>
        </section>
      {:else if mcpAgents.includes(session.agent) && (mcpServers.length || mcpProbing || mcpCaps?.supportsAdd)}
        <details class="inspector-section mcp-section" open={mcpNeedsAuthCount > 0}>
          <summary>
            <LumeIcon name="server" size={14} />
            <span>MCP</span>
            {#if mcpNeedsAuthCount > 0}
              <span class="mcp-auth-pill" title={tr(`${mcpNeedsAuthCount} needing sign-in`, `${mcpNeedsAuthCount} precisando de login`)}>{mcpNeedsAuthCount} {tr("login", "login")}</span>
            {/if}
            <em>{mcpServers.length}</em>
          </summary>
          <div class="mcp-section-bar">
            <p class="section-description">{mcpProbing ? tr("Checking connections…", "Verificando conexões…") : tr("Tool servers this agent can use", "Servidores de ferramentas que este agente pode usar")}</p>
            {#if mcpCaps?.supportsAdd}
              <button class="mcp-add-inline" type="button" title={tr("Connect new MCP server", "Conectar novo servidor MCP")} onclick={() => (mcpAddOpen = true)}>
                <LumeIcon name="plus" size={11} />
                <span>{tr("Add", "Novo")}</span>
              </button>
            {/if}
          </div>
          {#if sortedMcp.length}
            <ul class="mcp-list">
              {#each sortedMcp as item (`${item.scope}:${item.name}`)}
                {@const loginState = getMcpLoginState(session.agent, item.name)}
                {@const loggingIn = loginState?.status === "starting" || loginState?.status === "waiting_browser"}
                {@const canLogin = canLoginMcpServer(session.agent, item)}
                <li class:disabled={item.status === "disabled"}>
                  <div class="mcp-li-row">
                    <i class="mcp-dot status-{item.status}" class:checking={mcpProbing && item.status === "unknown"} title={mcpStatusLabel(item.status)}></i>
                    <span class="mcp-copy"><strong>{item.name}</strong><small title={item.target}>{item.target || item.transport}</small></span>
                    {#if item.status === "needs_auth" && canLogin && !loggingIn}
                      <button
                        class="mcp-login-pill"
                        type="button"
                        title={tr(`Sign in to ${item.name}`, `Fazer login em ${item.name}`)}
                        onclick={() => void beginMcpLogin(session.agent, item.name, session.workingDirectory)}
                      >
                        {tr("Sign in", "Conectar")}
                      </button>
                    {:else if loggingIn}
                      <button
                        class="mcp-login-pill waiting"
                        type="button"
                        title={tr("Cancel sign-in", "Cancelar login")}
                        onclick={() => void abortMcpLogin(session.agent, item.name)}
                      >
                        <span class="mcp-inline-spin" aria-hidden="true"></span>
                        {tr("Cancel", "Cancelar")}
                      </button>
                    {:else}
                      <span class="mcp-meta"><b>{item.transport === "stdio" ? "stdio" : "HTTP"}</b><em>{mcpScopeLabel(item.scope)}</em></span>
                    {/if}
                  </div>
                  {#if loginState}
                    <div class="mcp-inline-status status-{loginState.status}" role="status">
                      {#if loginState.status === "starting" || loginState.status === "waiting_browser"}
                        <span>{tr("Finish sign-in in your browser…", "Conclua o login no navegador…")}</span>
                        {#if loginState.authUrl}
                          <button type="button" onclick={() => void openMcpAuthUrl(loginState.authUrl!)}>{tr("Open link", "Abrir link")}</button>
                        {/if}
                      {:else if loginState.status === "succeeded"}
                        <span>{tr("Connected!", "Conectado!")}</span>
                      {:else if loginState.status === "failed"}
                        <span>{loginState.message || tr("Sign-in failed.", "Falha no login.")}</span>
                        <button type="button" onclick={() => void beginMcpLogin(session.agent, item.name, session.workingDirectory)}>{tr("Retry", "Tentar")}</button>
                        <button type="button" aria-label={tr("Dismiss", "Fechar")} onclick={() => clearMcpLoginState(session.agent, item.name)}>×</button>
                      {/if}
                    </div>
                  {/if}
                </li>
              {/each}
            </ul>
          {:else if !mcpProbing}
            <p class="empty-section">{tr("No MCP servers configured yet.", "Nenhum servidor MCP configurado ainda.")}</p>
          {/if}
        </details>
      {/if}

      {#if session.nativeSessionId}
        <details class="inspector-section notes-section">
          <summary><LumeIcon name="bookmark" size={14} /><span>{tr("Notes", "Notas")}</span>{#if noteCount}<em>{noteCount}</em>{/if}</summary>
          <InspectorNotes sessionId={session.id} {language} onJump={onJumpToPrompt} onCount={(count) => (noteCount = count)} />
        </details>
      {/if}

      <ChatConfiguration {session} {language} />

      {#if subagents.length}
        <details class="inspector-section" open>
          <summary><span>{tr("Subagents", "Subagentes")}</span><em>{subagents.length}</em></summary>
          <div class="subagent-list">
            {#each visibleSubagents as agent (agent.id)}
              <div>
                <ThreadAvatar seed={`${session.id}:inspector:${agent.id}`} label={agent.label} size={24} />
                <span><strong>{agent.label}</strong><small class="status-{agent.status}">{subagentStatus(agent.status)}</small></span>
              </div>
            {/each}
          </div>
        </details>
      {/if}

      <details class="inspector-section" open>
        <summary><span>{tr("Changed files", "Arquivos alterados")}</span><em>{changes.length}</em></summary>
        {#if changes.length}
          <div class="files-toolbar">
            <span><strong>{changes.length} {changes.length === 1 ? tr("file", "arquivo") : tr("files", "arquivos")}</strong><small><b>+{totalAdded}</b><i>−{totalRemoved}</i></small></span>
            {#if onOpenReview}<button type="button" onclick={() => onOpenReview?.()}><LumeIcon name="diff" size={13} /><span>{tr("Review", "Revisar")}</span></button>{/if}
          </div>
          <div class="inspector-files">
            {#each groupFilesByFolder(visibleChanges, (file) => file.path, session.workingDirectory ? [session.workingDirectory] : []) as group (group.key)}
              <FileFolder label={group.folder}>
                {#each group.files as { file, name } (file.path)}
                  {#if onOpenReview}
                    <button type="button" title={file.path} onclick={() => onOpenReview?.(file.path)}>
                      <FileTypeIcon path={file.path} size={15} />
                      <span>{name}</span>
                      <small><b>+{file.added}</b><i>−{file.removed}</i></small>
                    </button>
                  {:else}
                    <div class="inspector-file-entry" title={file.path}>
                      <FileTypeIcon path={file.path} size={15} />
                      <span>{name}</span>
                      <small><b>+{file.added}</b><i>−{file.removed}</i></small>
                    </div>
                  {/if}
                {/each}
              </FileFolder>
            {/each}
          </div>
          {#if changes.length > visibleChanges.length && onOpenReview}<button class="review-more" type="button" onclick={() => onOpenReview?.()}>{tr(`View all ${changes.length} files`, `Ver todos os ${changes.length} arquivos`)}</button>{/if}
        {:else}
          <p class="empty-section">{tr("No changed files in the latest turn.", "Nenhum arquivo alterado no último turno.")}</p>
        {/if}
      </details>

    </div>
    {/if}
  {:else}
    {#if loading}
      <div class="inspector-scroll inspector-loading" role="status" aria-busy="true" aria-label={tr("Loading inspector", "Carregando o inspector")}>
        <section class="usage-section">
          <div class="usage-gauges loading"><i></i><i></i></div>
        </section>
        <div class="loading-rows" aria-hidden="true">
          <span class="lume-skel" style="width: 100%; height: 12px;"></span>
          <span class="lume-skel" style="width: 78%; height: 12px; animation-delay: 60ms;"></span>
          <span class="lume-skel" style="width: 56%; height: 12px; animation-delay: 120ms;"></span>
        </div>
      </div>
    {:else}
    <div class="inspector-empty"><BrandIcon name="lume" size={30} /><span>{tr("Select an agent to inspect its work.", "Selecione um agente para inspecionar o trabalho.")}</span></div>
    {/if}
  {/if}
</aside>

{#if session}
  <McpAddDialog
    open={mcpAddOpen}
    agent={session.agent}
    agentLabel={session.agentLabel}
    cwd={session.workingDirectory}
    {language}
    onClose={() => (mcpAddOpen = false)}
    onAdded={() => reloadMcp()}
  />
{/if}

<style>
  .workspace-inspector { min-width: 0; height: 100%; display: grid; grid-template-rows: auto minmax(0, 1fr); overflow: hidden; border-left: 1px solid var(--workspace-line); color: var(--workspace-text); background: var(--workspace-bar, var(--workspace-sidebar)); }
  :global([data-panels="floating"]) .workspace-inspector { border: 1px solid var(--workspace-line); border-radius: 18px; }
  .workspace-inspector.has-session { grid-template-rows: auto auto minmax(0, 1fr); }
  .inspector-tabs { display: flex; gap: 3px; margin: 12px 12px 0; padding: 3px; border-radius: 9px; background: var(--workspace-subtle); }
  .inspector-tabs > button { min-width: 0; flex: 1; min-height: 31px; display: flex; align-items: center; justify-content: center; gap: 6px; padding: 0 5px; border: 0; border-radius: 7px; color: var(--workspace-muted); background: transparent; font: inherit; font-size: 11px; cursor: pointer; transition: color 150ms ease, background-color 180ms var(--lume-ease-apple), box-shadow 180ms ease, scale 140ms var(--lume-ease-spring); }
  .inspector-tabs > button.active { color: var(--workspace-strong); background: var(--workspace-pane); box-shadow: 0 1px 3px rgba(15, 32, 24, .12); }
  .inspector-tabs > button.active :global(svg) { color: var(--workspace-accent); }
  .inspector-tabs > button:hover:not(.active) { color: var(--workspace-strong); }
  .inspector-tabs > button:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: -2px; }
  .workspace-inspector.orb-inspector { --workspace-pane: var(--lume-surface-light); --workspace-accent: #397b5c; --workspace-accent-soft: rgba(57, 123, 92, .11); --workspace-faint: #87968e; --workspace-line: rgba(92, 114, 103, .15); --workspace-muted: var(--lume-ink-muted-light); --workspace-raised: rgba(255, 255, 255, .44); --workspace-scroll-thumb: #cad2ce; --workspace-sidebar: transparent; --workspace-strong: #34473d; --workspace-subtle: rgba(74, 108, 90, .07); --workspace-text: #526158; border-left: 0; }
  :global(.overlay-shell.dark) .workspace-inspector.orb-inspector { --workspace-pane: var(--lume-surface-dark); --workspace-accent: #83c29f; --workspace-accent-soft: rgba(100, 180, 143, .11); --workspace-faint: #8b9a92; --workspace-line: rgba(199, 218, 207, .11); --workspace-muted: #a0b0a7; --workspace-raised: rgba(206, 228, 216, .045); --workspace-scroll-thumb: rgba(199, 218, 207, .32); --workspace-strong: #e0e9e4; --workspace-subtle: rgba(206, 228, 216, .055); --workspace-text: #c5d2cb; }
  .workspace-inspector > header { min-height: 50px; padding: 7px 8px; display: flex; align-items: center; gap: 9px; border-bottom: 1px solid var(--workspace-line); }
  .header-copy { min-width: 0; display: grid; gap: 2px; flex: 1; }.header-copy strong, .header-copy small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.header-copy strong { color: var(--workspace-strong); font-size: 11px; letter-spacing: -.015em; }.header-copy small { color: var(--workspace-muted); font-size: 10px; }
  .header-copy :global(.lume-select.heading) { margin: -2px -4px; }
  .agent-icon { width: 31px; height: 31px; display: grid; place-items: center; flex: 0 0 auto; color: var(--workspace-accent); }
  .inspector-access-badge { min-height: 21px; padding: 0 6px; display: inline-flex; align-items: center; gap: 3px; flex: 0 0 auto; border-radius: 999px; font-size: 10px; font-weight: 780; line-height: 1; white-space: nowrap; }.inspector-access-badge svg { width: 9px; height: 9px; flex: 0 0 auto; fill: none; stroke: currentColor; stroke-width: 1.35; }.inspector-access-badge.auto-review { color: #315f86; background: #cbdff0; }.inspector-access-badge.auto-review svg { fill: currentColor; stroke: none; }.inspector-access-badge.full-access { color: #764c2e; background: #e8ceb1; }
  :global(.workspace.dark) .inspector-access-badge.auto-review { color: #b4d3ee; background: #29445d; }:global(.workspace.dark) .inspector-access-badge.full-access { color: #e4b88f; background: #543b29; }
  .workspace-inspector > header button { width: 29px; height: 29px; padding: 0; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 8px; color: var(--workspace-muted); background: transparent; cursor: pointer; }.workspace-inspector > header button:hover { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .inspector-scroll { min-height: 0; padding: 0 12px 16px; overflow-y: auto; overscroll-behavior: contain; scrollbar-width: thin; scrollbar-color: transparent transparent; }
  .inspector-scroll:global(.is-scrolling) { scrollbar-color: var(--workspace-scroll-thumb) transparent; }
  .inspector-scroll::-webkit-scrollbar { width: 5px; }
  .inspector-scroll::-webkit-scrollbar-thumb { border-radius: 5px; background: transparent; }
  .inspector-scroll:global(.is-scrolling)::-webkit-scrollbar-thumb { background: var(--workspace-scroll-thumb); }
  .usage-section { min-height: 72px; margin: 13px 0 3px; display: grid; grid-template-columns: minmax(0, 1fr); align-items: center; gap: 12px; }.usage-section.stacked { grid-template-columns: minmax(0, 1fr); gap: 10px; }
  .usage-gauges { min-width: 0; display: flex; align-items: center; justify-content: center; gap: 5px; }
  .usage-section.stacked .usage-gauges { justify-content: space-evenly; gap: 10px; }
  .usage-group { min-width: 0; display: grid; grid-template-columns: minmax(0, 1fr); justify-items: center; gap: 2px; }
  .usage-group-label { max-width: 100%; overflow: hidden; color: var(--workspace-muted); font-size: 10px; font-weight: 720; line-height: 1.2; text-overflow: ellipsis; white-space: nowrap; }
  .usage-group-gauges { width: 100%; min-width: 0; display: flex; align-items: center; justify-content: center; gap: 5px; }
  .usage-gauge { position: relative; min-width: 0; width: 62px; height: 51px; flex: 0 1 62px; --usage-color: color-mix(in srgb, #43a873 calc(var(--usage-remaining) * 1%), #ca605c); }
  .usage-gauge svg { position: absolute; inset: 0; width: 100%; height: 100%; overflow: visible; fill: none; stroke-linecap: round; }
  .gauge-track { stroke: var(--workspace-line); stroke-width: 5.5; }
  .gauge-progress { stroke: var(--usage-color); stroke-width: 5.5; transition: stroke-dasharray 360ms cubic-bezier(.16, 1, .3, 1); }
  .usage-gauge strong { position: absolute; right: 0; bottom: 3px; left: 0; color: var(--workspace-strong); font-size: 15px; font-variant-numeric: tabular-nums; line-height: 1; text-align: center; }
  /* The number is what remains of the window, as the terminal shows it. */
  .usage-gauge strong small { margin-left: 1px; font-size: 10px; font-weight: 700; opacity: .7; }
  .usage-gauge em { position: absolute; top: 1px; right: 2px; max-width: 45%; overflow: hidden; color: var(--workspace-strong); font-size: 10px; font-style: normal; font-weight: 780; line-height: 1; text-overflow: ellipsis; white-space: nowrap; }
  .usage-error { grid-column: 1 / -1; margin: 0; color: var(--workspace-muted); font-size: 10px; line-height: 1.35; overflow-wrap: anywhere; }.usage-error strong { color: var(--workspace-strong); font-weight: 720; }
  .usage-gauges > i { width: 56px; min-width: 0; flex: 0 1 56px; height: 30px; border: 5px solid var(--workspace-line); border-bottom: 0; border-radius: 32px 32px 0 0; opacity: .5; }
  .usage-gauges.loading > i { animation: usage-pulse 1.2s ease-in-out infinite alternate; }
  :global(.inspector-section) { border-bottom: 1px solid var(--workspace-line); }:global(.inspector-section > summary) { min-height: 40px; display: flex; align-items: center; gap: 7px; color: var(--workspace-strong); font-size: 11px; font-weight: 600; list-style: none; cursor: pointer; }:global(.inspector-section > summary::-webkit-details-marker) { display: none; }:global(.inspector-section > summary::after) { width: 6px; height: 6px; margin-left: auto; border-right: 1.5px solid currentColor; border-bottom: 1.5px solid currentColor; content: ""; opacity: .5; transform: rotate(45deg); transition: transform 160ms ease; }:global(.inspector-section[open] > summary::after) { transform: rotate(225deg); }:global(.inspector-section > summary em) { min-width: 19px; height: 19px; display: grid; place-items: center; border-radius: 6px; color: var(--workspace-muted); background: var(--workspace-subtle); font-size: 10px; font-style: normal; }:global(.inspector-section[open]) { padding-bottom: 13px; }
  .subagent-list { display: grid; gap: 3px; }.subagent-list > div { min-width: 0; min-height: 36px; padding: 4px 5px; display: flex; align-items: center; gap: 8px; border-radius: 8px; }.subagent-list > div:hover { background: var(--workspace-subtle); }.subagent-list > div > span { min-width: 0; display: grid; gap: 2px; }.subagent-list strong { overflow: hidden; color: var(--workspace-text); font-size: 10px; text-overflow: ellipsis; white-space: nowrap; }.subagent-list small { color: var(--workspace-faint); font-size: 10px; }.subagent-list small.status-running { color: #4e98ca; }.subagent-list small.status-failed { color: #c66762; }.subagent-list small.status-completed { color: #50aa79; }
  .files-toolbar { min-height: 40px; margin-bottom: 4px; padding-bottom: 8px; display: flex; align-items: center; gap: 8px; border-bottom: 1px solid color-mix(in srgb, var(--workspace-line) 65%, transparent); }.files-toolbar > span { min-width: 0; display: grid; gap: 2px; flex: 1; }.files-toolbar > span > strong { color: var(--workspace-text); font-size: 10px; }.files-toolbar > span small { display: flex; gap: 5px; font-size: 10px; }.files-toolbar b, .inspector-files b { color: #43a873; }.files-toolbar i, .inspector-files i { color: #c16660; font-style: normal; }.files-toolbar button { min-height: 28px; padding: 0 8px; display: inline-flex; align-items: center; gap: 5px; border: 1px solid color-mix(in srgb, var(--workspace-accent) 28%, var(--workspace-line)); border-radius: 7px; color: var(--workspace-accent); background: var(--workspace-accent-soft); font-size: 10px; font-weight: 740; cursor: pointer; }.files-toolbar button:hover { border-color: color-mix(in srgb, var(--workspace-accent) 52%, var(--workspace-line)); }
  .inspector-files { display: grid; gap: 1px; font-size: 10px; }.inspector-files button, .inspector-files .inspector-file-entry { width: 100%; min-width: 0; min-height: 31px; padding: 0 5px; display: flex; align-items: center; gap: 7px; border: 0; border-radius: 7px; color: var(--workspace-text); background: transparent; font-size: 10px; text-align: left; }.inspector-files button { cursor: pointer; }.inspector-files button:hover { background: var(--workspace-subtle); }.inspector-files button > span, .inspector-file-entry > span { min-width: 0; flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }.inspector-files button > small, .inspector-file-entry > small { display: flex; gap: 4px; flex: 0 0 auto; font-size: 10px; }.review-more { margin: 5px 0 0 4px; padding: 3px 0; border: 0; color: var(--workspace-accent); background: transparent; font-size: 10px; font-weight: 720; cursor: pointer; }
  .mcp-auth-pill { padding: 2px 6px; border-radius: 999px; color: #b57e1a; background: color-mix(in srgb, #d0a142 16%, transparent); font-size: 9.5px; font-weight: 740; line-height: 1.2; }
  :global(.workspace.dark) .mcp-auth-pill { color: #e8be63; }
  .mcp-section-bar { margin: -1px 0 4px; display: flex; align-items: center; gap: 8px; }
  .mcp-section-bar .section-description { margin: 0; flex: 1; }
  .mcp-add-inline { height: 22px; padding: 0 7px; display: inline-flex; align-items: center; gap: 4px; flex: 0 0 auto; border: 1px solid color-mix(in srgb, var(--workspace-accent) 30%, var(--workspace-line)); border-radius: 6px; color: var(--workspace-accent); background: var(--workspace-accent-soft); font: 700 10px/1 var(--lume-font-ui, Inter, sans-serif); cursor: pointer; }
  .mcp-add-inline:hover { border-color: color-mix(in srgb, var(--workspace-accent) 55%, var(--workspace-line)); }
  .mcp-list { margin: 0; padding: 0; display: grid; gap: 1px; list-style: none; }
  .mcp-list li { min-width: 0; padding: 7px 0; display: grid; gap: 5px; }
  .mcp-list li + li { border-top: 1px solid var(--workspace-line); }
  .mcp-list li.disabled { opacity: .55; }
  .mcp-li-row { min-width: 0; display: flex; align-items: center; gap: 9px; }
  .mcp-dot { width: 8px; height: 8px; flex: 0 0 auto; border-radius: 50%; background: var(--workspace-faint); }
  .mcp-dot.status-connected { background: #3f9b69; box-shadow: 0 0 0 3px color-mix(in srgb, #3f9b69 22%, transparent); }
  .mcp-dot.status-failed { background: #c0554f; }
  .mcp-dot.status-needs_auth { background: #d0a142; box-shadow: 0 0 0 3px color-mix(in srgb, #d0a142 22%, transparent); }
  .mcp-dot.checking { animation: usage-pulse 1.1s ease-in-out infinite alternate; }
  .mcp-copy { min-width: 0; flex: 1; display: grid; gap: 1px; }
  .mcp-copy strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--workspace-strong); font-size: 11px; font-weight: 650; }
  .mcp-copy small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--workspace-faint); font-size: 10px; }
  .mcp-meta { flex: 0 0 auto; display: grid; justify-items: end; gap: 1px; }
  .mcp-meta b { color: var(--workspace-muted); font-size: 10px; font-weight: 700; }
  .mcp-meta em { color: var(--workspace-faint); font-size: 10px; font-style: normal; }
  .mcp-login-pill { height: 22px; padding: 0 8px; display: inline-flex; align-items: center; gap: 5px; flex: 0 0 auto; border: 1px solid color-mix(in srgb, #d0a142 46%, transparent); border-radius: 7px; color: #b57e1a; background: color-mix(in srgb, #d0a142 14%, transparent); font: 700 10px/1 var(--lume-font-ui, Inter, sans-serif); cursor: pointer; }
  .mcp-login-pill:hover { background: color-mix(in srgb, #d0a142 22%, transparent); }
  .mcp-login-pill.waiting { border-color: var(--workspace-line); color: var(--workspace-muted); background: var(--workspace-subtle); }
  :global(.workspace.dark) .mcp-login-pill:not(.waiting) { color: #e8be63; }
  .mcp-inline-spin { width: 9px; height: 9px; border: 1.5px solid color-mix(in srgb, currentColor 25%, transparent); border-top-color: currentColor; border-radius: 50%; animation: spin 720ms linear infinite; }
  .mcp-inline-status { margin-left: 17px; padding: 5px 8px; display: flex; flex-wrap: wrap; align-items: center; gap: 6px; border-radius: 7px; background: var(--workspace-subtle); color: var(--workspace-muted); font: 600 10px/1.35 var(--lume-font-ui, Inter, sans-serif); }
  .mcp-inline-status.status-succeeded { color: #3f9b69; background: color-mix(in srgb, #3f9b69 12%, transparent); }
  .mcp-inline-status.status-failed { color: #c66762; background: color-mix(in srgb, #c66762 12%, transparent); }
  .mcp-inline-status span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .mcp-inline-status button { padding: 1px 6px; border: 1px solid currentColor; border-radius: 5px; color: inherit; background: transparent; font: 700 9.5px/1.3 var(--lume-font-ui, Inter, sans-serif); cursor: pointer; }
  .section-description { margin: -1px 0 3px; color: var(--workspace-muted); font-size: 10px; line-height: 1.45; }
  .empty-section { margin: 0; padding: 0 0 5px; color: var(--workspace-faint); font-size: 10px; line-height: 1.45; }
  .inspector-empty { margin: auto; padding: 24px; display: grid; justify-items: center; gap: 10px; color: var(--workspace-faint); font-size: 10px; text-align: center; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .inspector-loading { padding-top: 1px; }
  .mcp-loading { padding: 10px 0 12px; border-bottom: 1px solid var(--workspace-line); display: grid; gap: 8px; }
  .mcp-skel-header { display: flex; align-items: center; gap: 7px; min-height: 22px; }
  .mcp-skel-rows { display: grid; gap: 8px; }
  .mcp-skel-row { display: flex; align-items: center; gap: 9px; padding: 3px 0; }
  .mcp-skel-row .lume-skel { animation-delay: var(--skel-delay, 0ms); }
  .mcp-skel-copy { flex: 1; min-width: 0; display: grid; gap: 5px; }
  .loading-rows { margin-top: 18px; display: grid; gap: 10px; }
  @keyframes usage-pulse { to { opacity: .9; } }
  @media (prefers-reduced-motion: reduce) { .inspector-section > summary::after, .gauge-progress { transition: none; }.usage-gauges.loading > i { animation: none; } }
  .inspector-refresh.spinning :global(svg) { animation: inspector-spin 700ms linear infinite; }
  .inspector-refresh:disabled { cursor: default; }
  @keyframes inspector-spin { to { transform: rotate(360deg); } }
  @media (prefers-reduced-motion: reduce) { .inspector-refresh.spinning :global(svg) { animation: none; } }
</style>
