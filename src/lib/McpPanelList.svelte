<script lang="ts">
  import { slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import type { Language } from "$lib/i18n";
  import type { McpServer } from "$lib/lume";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import {
    abortMcpLogin,
    beginMcpLogin,
    clearMcpLoginState,
    getMcpLoginState,
    openMcpAuthUrl,
    performMcpLogout,
    performMcpRemove,
    performMcpToggle,
  } from "$lib/mcpActions.svelte";
  import {
    canLoginMcpServer,
    canLogoutMcpServer,
    canRemoveMcpServer,
    mcpAgentCapabilities,
  } from "$lib/mcpHelpers";

  let {
    servers = [],
    agent,
    cwd = null,
    sessionId = null,
    loading = false,
    language = "en",
    onRefresh,
    onError,
  } = $props<{
    servers: McpServer[];
    agent: string;
    cwd?: string | null;
    sessionId?: string | null;
    loading?: boolean;
    language?: Language;
    onRefresh?: () => void;
    onError?: (message: string) => void;
  }>();

  const statusOrder = ["needs_auth", "connected", "failed", "unknown", "disabled"];
  const sortedServers = $derived(
    [...servers].sort((a, b) => {
      const diff = statusOrder.indexOf(a.status) - statusOrder.indexOf(b.status);
      return diff !== 0 ? diff : a.name.localeCompare(b.name);
    }),
  );
  const caps = $derived(mcpAgentCapabilities(agent));

  let expanded = $state<string[]>([]);
  let busyKey = $state("");
  let confirmRemoveKey = $state("");
  let copiedKey = $state("");

  function tr(english: string, portuguese: string) {
    return language === "pt-BR" ? portuguese : english;
  }

  function statusLabel(status: string) {
    return (
      {
        connected: tr("Connected", "Conectado"),
        needs_auth: tr("Needs sign-in", "Precisa de login"),
        failed: tr("Failed", "Falhou"),
        disabled: tr("Disabled", "Desativado"),
      } as Record<string, string>
    )[status] ?? tr("Not checked", "Não verificado");
  }

  function scopeLabel(scope: string) {
    return (
      {
        user: tr("user", "usuário"),
        project: tr("project", "projeto"),
        local: tr("local", "local"),
        account: tr("account", "conta"),
        plugin: tr("plugin", "plugin"),
      } as Record<string, string>
    )[scope] ?? scope;
  }

  function toggleExpanded(key: string) {
    confirmRemoveKey = "";
    expanded = expanded.includes(key) ? expanded.filter((item) => item !== key) : [...expanded, key];
  }

  async function handleLogin(server: McpServer, event?: Event) {
    event?.stopPropagation();
    try {
      await beginMcpLogin(agent, server.name, cwd, sessionId);
    } catch (error) {
      onError?.(String(error));
    }
  }

  async function handleLogout(server: McpServer, key: string) {
    if (busyKey) return;
    busyKey = `logout:${key}`;
    try {
      const res = await performMcpLogout(agent, server.name, cwd, sessionId);
      if (!res.ok) {
        onError?.(res.message || tr("Could not sign out of this MCP server.", "Não foi possível sair deste servidor MCP."));
      } else {
        onRefresh?.();
      }
    } catch (error) {
      onError?.(String(error));
    } finally {
      busyKey = "";
    }
  }

  async function handleRemove(server: McpServer, key: string) {
    if (busyKey) return;
    if (confirmRemoveKey !== key) {
      confirmRemoveKey = key;
      return;
    }
    confirmRemoveKey = "";
    busyKey = `remove:${key}`;
    try {
      const res = await performMcpRemove(agent, server.name, server.scope, cwd);
      if (!res.ok) {
        onError?.(res.message || tr("Could not remove this MCP server.", "Não foi possível remover este servidor MCP."));
      } else {
        expanded = expanded.filter((item) => item !== key);
        onRefresh?.();
      }
    } catch (error) {
      onError?.(String(error));
    } finally {
      busyKey = "";
    }
  }

  async function handleToggle(server: McpServer, key: string) {
    if (busyKey) return;
    busyKey = `toggle:${key}`;
    try {
      const res = await performMcpToggle(agent, server.name, server.status === "disabled", cwd, sessionId);
      if (!res.ok) {
        onError?.(res.message || tr("Could not update this MCP server.", "Não foi possível atualizar este servidor MCP."));
      } else {
        onRefresh?.();
      }
    } catch (error) {
      onError?.(String(error));
    } finally {
      busyKey = "";
    }
  }

  async function copyUrl(url: string, key: string) {
    try {
      await navigator.clipboard.writeText(url);
      copiedKey = key;
      window.setTimeout(() => {
        if (copiedKey === key) copiedKey = "";
      }, 1800);
    } catch {
      // Clipboard unavailable.
    }
  }
</script>

{#each sortedServers as item (`${item.scope}:${item.name}`)}
  {@const key = `${item.scope}:${item.name}`}
  {@const loginState = getMcpLoginState(agent, item.name)}
  {@const loggingIn = loginState?.status === "starting" || loginState?.status === "waiting_browser"}
  {@const canLogin = canLoginMcpServer(agent, item)}
  {@const canLogout = canLogoutMcpServer(agent, item)}
  {@const canRemove = canRemoveMcpServer(agent, item)}
  <div class:open={expanded.includes(key)} class="mcp-item">
    <div class="mcp-row-shell">
      <button class="mcp-row" type="button" aria-expanded={expanded.includes(key)} onclick={() => toggleExpanded(key)}>
        <i class="mcp-dot status-{item.status}" class:checking={loading && item.status === "unknown"} title={statusLabel(item.status)}></i>
        <span class="mcp-main">
          <strong>{item.name}</strong>
          <small title={item.target}>{item.target || item.transport}</small>
        </span>
        <span class="mcp-side">
          <b class:warn={item.status === "needs_auth"}>
            {item.tools.length ? tr(`${item.tools.length} tools`, `${item.tools.length} ferramentas`) : statusLabel(item.status)}
          </b>
          <em>{item.transport === "stdio" ? "stdio" : item.transport.toUpperCase()} · {scopeLabel(item.scope)}</em>
        </span>
        <LumeIcon name="chevron-down" size={12} />
      </button>

      {#if item.status === "needs_auth" && canLogin && !loggingIn}
        <button
          class="mcp-quick-login"
          type="button"
          title={tr(`Sign in to ${item.name}`, `Fazer login em ${item.name}`)}
          onclick={(e) => void handleLogin(item, e)}
        >
          {tr("Sign in", "Conectar")}
        </button>
      {:else if loggingIn}
        <button
          class="mcp-quick-login waiting"
          type="button"
          title={tr("Cancel sign-in", "Cancelar login")}
          onclick={(e) => { e.stopPropagation(); void abortMcpLogin(agent, item.name); }}
        >
          <span class="mcp-mini-spin" aria-hidden="true"></span>
          {tr("Cancel", "Cancelar")}
        </button>
      {/if}
    </div>

    {#if loginState}
      <div class="mcp-login-banner status-{loginState.status}" role="status" transition:slide={{ duration: 130, easing: cubicOut }}>
        {#if loginState.status === "starting" || loginState.status === "waiting_browser"}
          <span class="mcp-mini-spin" aria-hidden="true"></span>
          <span class="mcp-banner-copy">
            {tr("Waiting for sign-in in your browser…", "Aguardando login no navegador…")}
          </span>
          {#if loginState.authUrl}
            <button class="mcp-banner-btn" type="button" onclick={() => void openMcpAuthUrl(loginState.authUrl!)}>
              <LumeIcon name="external" size={11} />
              {tr("Open link", "Abrir link")}
            </button>
            <button class="mcp-banner-btn" type="button" onclick={() => void copyUrl(loginState.authUrl!, key)}>
              <LumeIcon name="copy" size={11} />
              {copiedKey === key ? tr("Copied", "Copiado") : tr("Copy", "Copiar")}
            </button>
          {/if}
        {:else if loginState.status === "succeeded"}
          <LumeIcon name="check" size={13} />
          <span class="mcp-banner-copy">{tr("Connected! Refreshing tools…", "Conectado! Atualizando ferramentas…")}</span>
        {:else if loginState.status === "failed"}
          <LumeIcon name="warning" size={13} />
          <span class="mcp-banner-copy">{loginState.message || tr("Sign-in did not complete.", "O login não foi concluído.")}</span>
          <button class="mcp-banner-btn" type="button" onclick={() => void handleLogin(item)}>
            {tr("Retry", "Tentar de novo")}
          </button>
          <button class="mcp-banner-dismiss" type="button" aria-label={tr("Dismiss", "Fechar")} onclick={() => clearMcpLoginState(agent, item.name)}>
            <LumeIcon name="close" size={11} />
          </button>
        {/if}
      </div>
    {/if}

    {#if expanded.includes(key)}
      <div class="mcp-drawer" transition:slide={{ duration: 120, easing: cubicOut }}>
        <ul class="mcp-tools">
          {#each item.tools as tool (tool.name)}
            <li><code>{tool.name}</code>{#if tool.description}<span>{tool.description}</span>{/if}</li>
          {:else}
            <li class="mcp-no-tools">
              {#if item.status === "connected"}
                {tr("This server did not list its tools.", "Este servidor não listou suas ferramentas.")}
              {:else if item.status === "needs_auth"}
                {canLogin
                  ? tr("Sign in with your account to connect this server and load its tools.", "Faça login com sua conta para conectar este servidor e carregar as ferramentas.")
                  : tr("Sign in to this server in the agent's CLI to use it.", "Entre neste servidor pela CLI do agente para usá-lo.")}
              {:else}
                {tr("Tools appear once the server is connected.", "As ferramentas aparecem quando o servidor estiver conectado.")}
              {/if}
            </li>
          {/each}
        </ul>

        {#if canLogin || canLogout || canRemove || caps?.supportsToggle}
          <div class="mcp-drawer-actions">
            {#if canLogin && !loggingIn}
              <button
                class="mcp-drawer-btn"
                class:accent={item.status === "needs_auth" || item.status === "failed"}
                type="button"
                disabled={Boolean(busyKey)}
                onclick={() => void handleLogin(item)}
              >
                <LumeIcon name="external" size={11} />
                {item.status === "connected"
                  ? tr("Reconnect", "Reconectar")
                  : tr("Sign in", "Fazer login")}
              </button>
            {/if}
            {#if canLogout}
              <button
                class="mcp-drawer-btn"
                type="button"
                disabled={Boolean(busyKey)}
                onclick={() => void handleLogout(item, key)}
              >
                {busyKey === `logout:${key}` ? tr("Signing out…", "Saindo…") : tr("Sign out", "Sair")}
              </button>
            {/if}
            {#if caps?.supportsToggle}
              <button
                class="mcp-drawer-btn"
                type="button"
                disabled={Boolean(busyKey)}
                onclick={() => void handleToggle(item, key)}
              >
                {item.status === "disabled" ? tr("Enable", "Ativar") : tr("Disable", "Desativar")}
              </button>
            {/if}
            {#if canRemove}
              <button
                class="mcp-drawer-btn danger"
                type="button"
                disabled={Boolean(busyKey)}
                onclick={() => void handleRemove(item, key)}
              >
                <LumeIcon name="trash" size={11} />
                {busyKey === `remove:${key}`
                  ? tr("Removing…", "Removendo…")
                  : confirmRemoveKey === key
                    ? tr("Confirm remove?", "Confirmar remoção?")
                    : tr("Remove", "Remover")}
              </button>
            {/if}
          </div>
        {/if}
      </div>
    {/if}
  </div>
{/each}

<style>
  .mcp-item + .mcp-item {
    border-top: 1px solid color-mix(in srgb, var(--workspace-line, rgba(160, 180, 170, 0.2)) 70%, transparent);
  }
  .mcp-row-shell {
    display: flex;
    align-items: center;
    gap: 6px;
    padding-right: 4px;
  }
  .mcp-row {
    min-width: 0;
    flex: 1;
    height: auto;
    min-height: 40px;
    padding: 6px 8px;
    display: flex;
    align-items: center;
    gap: 9px;
    border: 0;
    border-radius: 8px;
    color: var(--workspace-text, inherit);
    background: transparent;
    text-align: left;
    font: inherit;
    cursor: pointer;
    transition: background-color 140ms ease;
  }
  .mcp-row:hover {
    background: var(--workspace-accent-soft, rgba(67, 168, 115, 0.11));
  }
  .mcp-row > :global(.lume-icon) {
    flex: 0 0 auto;
    color: var(--workspace-muted, #8d9f96);
    transition: transform 160ms ease;
  }
  .mcp-item.open .mcp-row > :global(.lume-icon) {
    transform: rotate(180deg);
  }
  .mcp-dot {
    width: 8px;
    height: 8px;
    flex: 0 0 auto;
    border-radius: 50%;
    background: var(--workspace-faint, #87968e);
  }
  .mcp-dot.status-connected {
    background: #3f9b69;
    box-shadow: 0 0 0 3px color-mix(in srgb, #3f9b69 22%, transparent);
  }
  .mcp-dot.status-failed {
    background: #c0554f;
  }
  .mcp-dot.status-needs_auth {
    background: #d0a142;
    box-shadow: 0 0 0 3px color-mix(in srgb, #d0a142 22%, transparent);
  }
  .mcp-dot.checking {
    animation: mcp-pulse 1s ease-in-out infinite alternate;
  }
  .mcp-main {
    min-width: 0;
    flex: 1;
    display: grid;
    gap: 1px;
  }
  .mcp-main strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--workspace-strong, inherit);
    font-size: var(--workspace-chat-small-size, 11px);
    font-weight: 700;
  }
  .mcp-main small {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--workspace-faint, #87968e);
    font-size: var(--workspace-chat-small-size, 10px);
  }
  .mcp-side {
    flex: 0 0 auto;
    display: grid;
    justify-items: end;
    gap: 1px;
  }
  .mcp-side b {
    color: var(--workspace-muted, #8d9f96);
    font-size: var(--workspace-chat-small-size, 10px);
    font-weight: 700;
  }
  .mcp-side b.warn {
    color: #c89634;
  }
  .mcp-side em {
    color: var(--workspace-faint, #87968e);
    font-size: var(--workspace-chat-small-size, 10px);
    font-style: normal;
  }

  .mcp-quick-login {
    height: 24px;
    padding: 0 9px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    flex: 0 0 auto;
    border: 1px solid color-mix(in srgb, #d0a142 42%, transparent);
    border-radius: 7px;
    color: #c28e27;
    background: color-mix(in srgb, #d0a142 14%, transparent);
    font: 700 10.5px/1 var(--lume-font-ui, Inter, sans-serif);
    cursor: pointer;
    transition: background-color 140ms ease, border-color 140ms ease, transform 140ms ease;
  }
  .mcp-quick-login:hover {
    border-color: color-mix(in srgb, #d0a142 68%, transparent);
    background: color-mix(in srgb, #d0a142 22%, transparent);
  }
  .mcp-quick-login.waiting {
    border-color: var(--workspace-line, rgba(160, 180, 170, 0.22));
    color: var(--workspace-muted, #8d9f96);
    background: var(--workspace-subtle, rgba(150, 170, 160, 0.1));
  }
  :global(.workspace.dark) .mcp-quick-login:not(.waiting),
  :global(.dark) .mcp-quick-login:not(.waiting) {
    color: #e6ba60;
  }

  .mcp-login-banner {
    margin: 2px 8px 8px 25px;
    padding: 7px 9px;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 7px;
    border-radius: 8px;
    border: 1px solid var(--workspace-line, rgba(160, 180, 170, 0.18));
    background: var(--workspace-subtle, rgba(150, 170, 160, 0.08));
    font: 600 10.5px/1.35 var(--lume-font-ui, Inter, sans-serif);
  }
  .mcp-login-banner.status-succeeded {
    color: #3f9b69;
    border-color: color-mix(in srgb, #3f9b69 32%, transparent);
    background: color-mix(in srgb, #3f9b69 10%, transparent);
  }
  .mcp-login-banner.status-failed {
    color: #c66762;
    border-color: color-mix(in srgb, #c66762 34%, transparent);
    background: color-mix(in srgb, #c66762 10%, transparent);
  }
  .mcp-banner-copy {
    min-width: 0;
    flex: 1;
    overflow-wrap: anywhere;
  }
  .mcp-banner-btn {
    height: 22px;
    padding: 0 7px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    border: 1px solid currentColor;
    border-radius: 6px;
    color: inherit;
    background: transparent;
    font: 680 10px/1 var(--lume-font-ui, Inter, sans-serif);
    cursor: pointer;
    opacity: 0.9;
  }
  .mcp-banner-btn:hover {
    opacity: 1;
    background: color-mix(in srgb, currentColor 12%, transparent);
  }
  .mcp-banner-dismiss {
    width: 20px;
    height: 20px;
    padding: 0;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 5px;
    color: inherit;
    background: transparent;
    cursor: pointer;
  }

  .mcp-drawer {
    margin: 0 8px 8px 25px;
    display: grid;
    gap: 8px;
  }
  .mcp-tools {
    margin: 0;
    padding: 0;
    display: grid;
    gap: 5px;
    list-style: none;
  }
  .mcp-tools li {
    min-width: 0;
    display: grid;
    gap: 1px;
  }
  .mcp-tools code {
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--workspace-accent, #43a873);
    font: 700 var(--workspace-chat-tiny-size, 10px) "SFMono-Regular", Consolas, monospace;
  }
  .mcp-tools span,
  .mcp-no-tools {
    color: var(--workspace-muted, #8d9f96);
    font-size: var(--workspace-chat-tiny-size, 10.5px);
    line-height: 1.4;
  }

  .mcp-drawer-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .mcp-drawer-btn {
    height: 24px;
    padding: 0 9px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border: 1px solid var(--workspace-line, rgba(160, 180, 170, 0.2));
    border-radius: 7px;
    color: var(--workspace-strong, inherit);
    background: var(--workspace-raised, rgba(255, 255, 255, 0.04));
    font: 660 10.5px/1 var(--lume-font-ui, Inter, sans-serif);
    cursor: pointer;
  }
  .mcp-drawer-btn:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--workspace-accent, #43a873) 45%, transparent);
    color: var(--workspace-accent, #43a873);
  }
  .mcp-drawer-btn.accent {
    border-color: color-mix(in srgb, var(--workspace-accent, #43a873) 45%, transparent);
    color: var(--workspace-accent, #43a873);
    background: var(--workspace-accent-soft, rgba(67, 168, 115, 0.12));
  }
  .mcp-drawer-btn.danger:hover:not(:disabled) {
    border-color: color-mix(in srgb, #c66762 50%, transparent);
    color: #c66762;
  }
  .mcp-drawer-btn:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .mcp-mini-spin {
    width: 10px;
    height: 10px;
    flex: 0 0 auto;
    border: 1.6px solid color-mix(in srgb, currentColor 25%, transparent);
    border-top-color: currentColor;
    border-radius: 50%;
    animation: mcp-row-spin 720ms linear infinite;
  }
  @keyframes mcp-row-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes mcp-pulse {
    from {
      opacity: 0.4;
    }
    to {
      opacity: 1;
    }
  }
</style>
