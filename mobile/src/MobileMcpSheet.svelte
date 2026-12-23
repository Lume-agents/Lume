<script lang="ts">
  import { fade, fly, slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import type { HubSession } from "$lib/hubProtocol";
  import type { McpServer } from "$lib/lume";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import {
    canLoginMcpServer,
    canLogoutMcpServer,
    canRemoveMcpServer,
    mcpAgentCapabilities,
    parseCommandLine,
    suggestMcpName,
  } from "$lib/mcpHelpers";
  import type { MobileClient } from "./client.svelte";

  let {
    client,
    session,
    onClose,
  }: {
    client: MobileClient;
    session: HubSession;
    onClose: () => void;
  } = $props();

  const statusOrder = ["needs_auth", "connected", "failed", "unknown", "disabled"];
  const caps = $derived(mcpAgentCapabilities(session.agent));

  let servers = $state<McpServer[]>([]);
  let loading = $state(true);
  let errorText = $state("");
  let expanded = $state<string[]>([]);
  let busyKey = $state("");
  let confirmRemoveKey = $state("");
  let activeLogins = $state<Record<string, string>>({});

  // Add MCP form state
  let adding = $state(false);
  let addTransport = $state<"http" | "sse" | "stdio">("http");
  let addName = $state("");
  let addUrl = $state("");
  let addCommand = $state("");
  let addScope = $state<"local" | "user" | "project">("user");
  let addHeadersText = $state("");
  let addEnvText = $state("");
  let addBusy = $state(false);
  let addError = $state("");

  const sortedServers = $derived(
    [...servers].sort((a, b) => {
      const diff = statusOrder.indexOf(a.status) - statusOrder.indexOf(b.status);
      return diff !== 0 ? diff : a.name.localeCompare(b.name);
    }),
  );

  function statusLabel(status: string) {
    return (
      {
        connected: client.tr("Connected", "Conectado"),
        needs_auth: client.tr("Needs sign-in", "Precisa de login"),
        failed: client.tr("Failed", "Falhou"),
        disabled: client.tr("Disabled", "Desativado"),
      } as Record<string, string>
    )[status] ?? client.tr("Not checked", "Não verificado");
  }

  function scopeLabel(scope: string) {
    return (
      {
        user: client.tr("user", "usuário"),
        project: client.tr("project", "projeto"),
        local: client.tr("local", "local"),
        account: client.tr("account", "conta"),
        plugin: client.tr("plugin", "plugin"),
      } as Record<string, string>
    )[scope] ?? scope;
  }

  let loadSeq = 0;
  async function loadServers(probe = true) {
    const seq = ++loadSeq;
    loading = true;
    errorText = "";
    try {
      const fast = await client.listMcpServers(session.id, false);
      if (seq !== loadSeq) return;
      servers = fast;
      if (probe && caps?.supportsProbe) {
        const live = await client.listMcpServers(session.id, true);
        if (seq !== loadSeq) return;
        servers = live;
      }
    } catch (error) {
      if (seq === loadSeq) {
        errorText = (error as Error)?.message || client.tr("Could not load MCP servers.", "Não foi possível carregar os servidores MCP.");
      }
    } finally {
      if (seq === loadSeq) loading = false;
    }
  }

  $effect(() => {
    void session.id;
    void loadServers(true);
  });

  function toggleExpanded(key: string) {
    confirmRemoveKey = "";
    expanded = expanded.includes(key) ? expanded.filter((item) => item !== key) : [...expanded, key];
  }

  async function handleLogin(server: McpServer, event?: Event) {
    event?.stopPropagation();
    const key = server.name;
    busyKey = `login:${key}`;
    errorText = "";
    try {
      const result = await client.startMcpLogin(session.id, server.name);
      if (result.loginId) {
        activeLogins = { ...activeLogins, [key]: result.loginId };
      }
      client.showBanner(
        client.tr(
          `Sign-in started on your computer for ${server.name}. Finish in the computer browser, then tap Refresh.`,
          `Login iniciado no computador para ${server.name}. Conclua no navegador do PC e toque em Atualizar.`,
        ),
        "info",
        "mcp-login",
      );
    } catch (error) {
      errorText = (error as Error)?.message || client.tr("Could not start sign-in.", "Não foi possível iniciar o login.");
    } finally {
      busyKey = "";
    }
  }

  async function handleCancelLogin(server: McpServer, event?: Event) {
    event?.stopPropagation();
    const loginId = activeLogins[server.name];
    if (!loginId) return;
    try {
      await client.cancelMcpLogin(loginId, session.id);
    } finally {
      const next = { ...activeLogins };
      delete next[server.name];
      activeLogins = next;
    }
  }

  async function handleLogout(server: McpServer, key: string) {
    if (busyKey) return;
    busyKey = `logout:${key}`;
    errorText = "";
    try {
      const res = await client.logoutMcpServer(session.id, server.name);
      if (!res.ok) errorText = res.message || client.tr("Could not sign out.", "Não foi possível sair.");
      else await loadServers(true);
    } catch (error) {
      errorText = (error as Error)?.message || client.tr("Could not sign out.", "Não foi possível sair.");
    } finally {
      busyKey = "";
    }
  }

  async function handleToggle(server: McpServer, key: string) {
    if (busyKey) return;
    busyKey = `toggle:${key}`;
    errorText = "";
    try {
      const res = await client.toggleMcpServer(session.id, server.name, server.status === "disabled");
      if (!res.ok) errorText = res.message || client.tr("Could not update server.", "Não foi possível atualizar o servidor.");
      else await loadServers(false);
    } catch (error) {
      errorText = (error as Error)?.message || client.tr("Could not update server.", "Não foi possível atualizar o servidor.");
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
    errorText = "";
    try {
      const res = await client.removeMcpServer(session.id, server.name, server.scope);
      if (!res.ok) {
        errorText = res.message || client.tr("Could not remove server.", "Não foi possível remover o servidor.");
      } else {
        expanded = expanded.filter((item) => item !== key);
        await loadServers(false);
      }
    } catch (error) {
      errorText = (error as Error)?.message || client.tr("Could not remove server.", "Não foi possível remover o servidor.");
    } finally {
      busyKey = "";
    }
  }

  function openAddForm() {
    addTransport = "http";
    addName = "";
    addUrl = "";
    addCommand = "";
    addScope = caps?.scopes[0] ?? "user";
    addHeadersText = "";
    addEnvText = "";
    addError = "";
    adding = true;
  }

  function maybeSuggestName(source: string) {
    if (!addName.trim()) {
      const suggested = suggestMcpName(source);
      if (suggested) addName = suggested;
    }
  }

  async function submitAdd(event: SubmitEvent) {
    event.preventDefault();
    if (addBusy) return;
    addError = "";
    const name = addName.trim();
    if (!name) {
      addError = client.tr("Enter a name for the server.", "Informe um nome para o servidor.");
      return;
    }
    const headers = addHeadersText.split("\n").map((line) => line.trim()).filter(Boolean);
    const env = addEnvText.split("\n").map((line) => line.trim()).filter(Boolean);
    let url: string | undefined;
    let command: string | undefined;
    let args: string[] = [];

    if (addTransport === "stdio") {
      const parsed = parseCommandLine(addCommand.trim());
      if (!parsed.command) {
        addError = client.tr("Enter the command to start the server.", "Informe o comando para iniciar o servidor.");
        return;
      }
      // The computer runs this command, so it takes the same permission as approving one.
      if (!client.scopesForSession(session).includes("approve")) {
        addError = client.tr("This phone needs the \"Manage approvals\" permission to add a command. Turn it on in Lume on the computer, or add a server by URL.", "Este celular precisa da permissão \"Gerenciar aprovações\" para adicionar um comando. Ative no Lume do computador ou adicione um servidor por URL.");
        return;
      }
      command = parsed.command;
      args = parsed.args;
    } else {
      const cleanUrl = addUrl.trim();
      if (!/^https?:\/\//i.test(cleanUrl)) {
        addError = client.tr("Enter a valid http:// or https:// URL.", "Informe uma URL http:// ou https:// válida.");
        return;
      }
      url = cleanUrl;
    }

    addBusy = true;
    try {
      const res = await client.addMcpServer(session.id, {
        name,
        transport: addTransport,
        url,
        command,
        args,
        scope: addScope,
        headers,
        env,
      });
      if (!res.ok) {
        addError = res.message || client.tr("Could not add MCP server.", "Não foi possível adicionar o servidor MCP.");
        return;
      }
      adding = false;
      client.showBanner(client.tr(`Added MCP server ${name}.`, `Servidor MCP ${name} adicionado.`), "success");
      await loadServers(true);
    } catch (error) {
      addError = (error as Error)?.message || client.tr("Could not add MCP server.", "Não foi possível adicionar o servidor MCP.");
    } finally {
      addBusy = false;
    }
  }
</script>

<div class="sheet-backdrop" transition:fade={{ duration: 160 }} onclick={(event) => { if (event.target === event.currentTarget) onClose(); }} role="presentation">
  <div class="sheet" role="dialog" aria-modal="true" aria-labelledby="mobile-mcp-title" transition:fly={{ y: 48, duration: 260, easing: cubicOut }}>
    <span class="grabber" aria-hidden="true"></span>
    <header class="head">
      <div class="title-group">
        <strong id="mobile-mcp-title">MCP</strong>
        <small>
          {loading
            ? client.tr("Checking connections…", "Verificando conexões…")
            : client.tr(`${servers.length} server${servers.length === 1 ? "" : "s"}`, `${servers.length} servidor${servers.length === 1 ? "" : "es"}`)}
        </small>
      </div>
      <div class="head-actions">
        {#if caps?.supportsAdd && !adding}
          <button class="add-pill" type="button" onclick={openAddForm}>
            <LumeIcon name="plus" size={14} />
            <span>{client.tr("Add", "Adicionar")}</span>
          </button>
        {/if}
        <button class="icon-btn" class:spinning={loading} type="button" disabled={loading} aria-label={client.tr("Refresh", "Atualizar")} onclick={() => void loadServers(true)}>
          <LumeIcon name="refresh" size={16} />
        </button>
        <button class="icon-btn" type="button" aria-label={client.tr("Close", "Fechar")} onclick={onClose}>
          <LumeIcon name="close" size={16} />
        </button>
      </div>
    </header>

    <div class="body">
      {#if errorText}
        <div class="alert" role="alert">
          <LumeIcon name="warning" size={15} />
          <span>{errorText}</span>
        </div>
      {/if}

      {#if adding}
        <form class="add-form" onsubmit={(event) => void submitAdd(event)} transition:slide={{ duration: 180, easing: cubicOut }}>
          <div class="add-header">
            <strong>{client.tr("Connect new MCP server", "Conectar novo servidor MCP")}</strong>
            <button type="button" onclick={() => (adding = false)}>{client.tr("Cancel", "Cancelar")}</button>
          </div>

          <div class="segmented" role="group" aria-label={client.tr("Transport", "Transporte")}>
            <button class:on={addTransport === "http"} type="button" onclick={() => (addTransport = "http")}>HTTP</button>
            {#if caps?.supportsSse}
              <button class:on={addTransport === "sse"} type="button" onclick={() => (addTransport = "sse")}>SSE</button>
            {/if}
            <button class:on={addTransport === "stdio"} type="button" onclick={() => (addTransport = "stdio")}>stdio</button>
          </div>

          {#if addTransport === "stdio"}
            <label class="field-group">
              <span>{client.tr("Command", "Comando")}</span>
              <input
                type="text"
                bind:value={addCommand}
                placeholder="npx -y @modelcontextprotocol/server-github"
                onblur={() => maybeSuggestName(addCommand)}
              />
            </label>
          {:else}
            <label class="field-group">
              <span>URL</span>
              <input
                type="url"
                bind:value={addUrl}
                placeholder="https://mcp.linear.app/mcp"
                onblur={() => maybeSuggestName(addUrl)}
              />
            </label>
          {/if}

          <label class="field-group">
            <span>{client.tr("Name", "Nome")}</span>
            <input type="text" bind:value={addName} placeholder="linear" />
          </label>

          {#if (caps?.scopes.length ?? 0) > 1}
            <div class="field-group">
              <span>{client.tr("Scope", "Escopo")}</span>
              <div class="segmented">
                {#each caps?.scopes ?? [] as scopeOption (scopeOption)}
                  <button class:on={addScope === scopeOption} type="button" onclick={() => (addScope = scopeOption)}>{scopeLabel(scopeOption)}</button>
                {/each}
              </div>
            </div>
          {/if}

          {#if addTransport !== "stdio" && caps?.supportsHttpHeaders}
            <label class="field-group">
              <span>{client.tr("Headers (optional, one per line)", "Headers (opcional, um por linha)")}</span>
              <textarea rows="2" bind:value={addHeadersText} placeholder="Authorization: Bearer ..."></textarea>
            </label>
          {/if}

          {#if addTransport === "stdio"}
            <label class="field-group">
              <span>{client.tr("Env vars (optional, KEY=VALUE per line)", "Variáveis (opcional, CHAVE=VALOR por linha)")}</span>
              <textarea rows="2" bind:value={addEnvText} placeholder="GITHUB_TOKEN=..."></textarea>
            </label>
          {/if}

          {#if addError}<p class="form-error">{addError}</p>{/if}

          <button class="submit-btn" type="submit" disabled={addBusy}>
            {addBusy ? client.tr("Connecting…", "Conectando…") : client.tr("Connect server", "Conectar servidor")}
          </button>
        </form>
      {:else if loading && !servers.length}
        <div class="skel-list" aria-busy="true">
          {#each [0, 1, 2] as idx (idx)}
            <div class="skel-card">
              <span class="skel skel-circle" style="width: 10px; height: 10px;"></span>
              <div class="skel-copy">
                <span class="skel" style={`width: ${46 + idx * 14}%; height: 13px;`}></span>
                <span class="skel" style={`width: ${72 - idx * 8}%; height: 10px;`}></span>
              </div>
              <span class="skel skel-pill" style="width: 68px; height: 22px;"></span>
            </div>
          {/each}
        </div>
      {:else if !sortedServers.length}
        <div class="empty">
          <LumeIcon name="server" size={28} />
          <strong>{client.tr("No MCP servers configured", "Nenhum servidor MCP configurado")}</strong>
          <p>{client.tr("Servers configured for this agent appear here.", "Servidores configurados para este agente aparecem aqui.")}</p>
        </div>
      {:else}
        <div class="server-list">
          {#each sortedServers as item (`${item.scope}:${item.name}`)}
            {@const key = `${item.scope}:${item.name}`}
            {@const isOpen = expanded.includes(key)}
            {@const canLogin = canLoginMcpServer(session.agent, item)}
            {@const canLogout = canLogoutMcpServer(session.agent, item)}
            {@const canRemove = canRemoveMcpServer(session.agent, item)}
            {@const loggingIn = Boolean(activeLogins[item.name])}
            <div class="server-card" class:open={isOpen}>
              <div class="server-head">
                <button class="server-row" type="button" aria-expanded={isOpen} onclick={() => toggleExpanded(key)}>
                  <i class="dot status-{item.status}" class:checking={loading && item.status === "unknown"}></i>
                  <span class="server-copy">
                    <strong>{item.name}</strong>
                    <small>{item.target || item.transport}</small>
                  </span>
                  <span class="server-meta">
                    <b class:warn={item.status === "needs_auth"}>
                      {item.tools.length
                        ? client.tr(`${item.tools.length} tools`, `${item.tools.length} tools`)
                        : statusLabel(item.status)}
                    </b>
                    <em>{item.transport === "stdio" ? "stdio" : item.transport.toUpperCase()} · {scopeLabel(item.scope)}</em>
                  </span>
                  <span class="chevron" class:rotated={isOpen}><LumeIcon name="chevron-down" size={14} /></span>
                </button>

                {#if item.status === "needs_auth" && canLogin && !loggingIn}
                  <button
                    class="quick-login"
                    type="button"
                    disabled={Boolean(busyKey)}
                    onclick={(event) => void handleLogin(item, event)}
                  >
                    {client.tr("Sign in", "Conectar")}
                  </button>
                {:else if loggingIn}
                  <button
                    class="quick-login waiting"
                    type="button"
                    onclick={(event) => void handleCancelLogin(item, event)}
                  >
                    {client.tr("Cancel", "Cancelar")}
                  </button>
                {/if}
              </div>

              {#if loggingIn}
                <div class="login-strip" transition:slide={{ duration: 150, easing: cubicOut }}>
                  <span class="mini-spin" aria-hidden="true"></span>
                  <span>{client.tr("Finish sign-in on your computer, then refresh.", "Conclua o login no computador e atualize.")}</span>
                  <button type="button" onclick={() => void loadServers(true)}>{client.tr("Refresh", "Atualizar")}</button>
                </div>
              {/if}

              {#if isOpen}
                <div class="drawer" transition:slide={{ duration: 150, easing: cubicOut }}>
                  <ul class="tools-list">
                    {#each item.tools as tool (tool.name)}
                      <li><code>{tool.name}</code>{#if tool.description}<span>{tool.description}</span>{/if}</li>
                    {:else}
                      <li class="no-tools">
                        {#if item.status === "connected"}
                          {client.tr("This server did not list its tools.", "Este servidor não listou suas ferramentas.")}
                        {:else if item.status === "needs_auth"}
                          {client.tr("Sign in to connect this server and load its tools.", "Faça login para conectar este servidor e carregar as ferramentas.")}
                        {:else}
                          {client.tr("Tools appear once the server is connected.", "As ferramentas aparecem quando o servidor estiver conectado.")}
                        {/if}
                      </li>
                    {/each}
                  </ul>

                  {#if canLogin || canLogout || caps?.supportsToggle || canRemove}
                    <div class="drawer-actions">
                      {#if canLogin && !loggingIn}
                        <button class="action-btn primary" type="button" disabled={Boolean(busyKey)} onclick={() => void handleLogin(item)}>
                          {item.status === "connected" ? client.tr("Reconnect", "Reconectar") : client.tr("Sign in", "Conectar")}
                        </button>
                      {/if}
                      {#if canLogout}
                        <button class="action-btn" type="button" disabled={Boolean(busyKey)} onclick={() => void handleLogout(item, key)}>
                          {busyKey === `logout:${key}` ? "…" : client.tr("Sign out", "Sair")}
                        </button>
                      {/if}
                      {#if caps?.supportsToggle}
                        <button class="action-btn" type="button" disabled={Boolean(busyKey)} onclick={() => void handleToggle(item, key)}>
                          {item.status === "disabled" ? client.tr("Enable", "Ativar") : client.tr("Disable", "Desativar")}
                        </button>
                      {/if}
                      {#if canRemove}
                        <button
                          class="action-btn danger"
                          class:confirming={confirmRemoveKey === key}
                          type="button"
                          disabled={Boolean(busyKey)}
                          onclick={() => void handleRemove(item, key)}
                        >
                          {confirmRemoveKey === key ? client.tr("Confirm remove", "Confirmar") : client.tr("Remove", "Remover")}
                        </button>
                      {/if}
                    </div>
                  {/if}
                </div>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .sheet-backdrop { position: fixed; z-index: 40; inset: 0; display: grid; align-items: end; background: rgba(4, 9, 6, .56); backdrop-filter: blur(8px); -webkit-backdrop-filter: blur(8px); }
  .sheet { max-height: 84vh; display: grid; grid-template-rows: auto auto minmax(0, 1fr); border: 1px solid var(--workspace-line); border-bottom: 0; border-radius: 24px 24px 0 0; background: var(--workspace-bg); box-shadow: 0 -18px 46px rgba(0, 0, 0, .38); }
  .grabber { width: 38px; height: 4.5px; margin: 9px auto 2px; border-radius: 999px; background: color-mix(in srgb, var(--workspace-muted) 38%, transparent); }
  .head { padding: 8px 12px 12px 18px; display: flex; align-items: center; justify-content: space-between; gap: 10px; border-bottom: 1px solid var(--workspace-line); }
  .title-group { display: grid; gap: 1px; }
  .title-group strong { color: var(--workspace-strong); font-size: 17px; font-weight: 760; }
  .title-group small { color: var(--workspace-muted); font-size: 12px; }
  .head-actions { display: flex; align-items: center; gap: 6px; }
  .add-pill { height: 34px; padding: 0 12px; display: inline-flex; align-items: center; gap: 5px; border: 0; border-radius: 999px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 12.5px; font-weight: 700; }
  .icon-btn { width: 36px; height: 36px; display: grid; place-items: center; border: 0; border-radius: 11px; color: var(--workspace-muted); background: var(--workspace-subtle); }
  .icon-btn.spinning :global(svg) { animation: mcp-spin 780ms linear infinite; }

  .body { min-height: 0; padding: 14px 14px calc(var(--safe-bottom) + 20px); display: grid; align-content: start; gap: 10px; overflow-y: auto; overscroll-behavior: contain; }
  .alert { padding: 10px 12px; display: flex; align-items: center; gap: 8px; border: 1px solid color-mix(in srgb, #d0645c 40%, var(--workspace-line)); border-radius: 13px; color: #e2867e; background: color-mix(in srgb, #d0645c 10%, var(--workspace-raised)); font-size: 13px; }
  .skel-list { display: grid; gap: 8px; }
  .skel-card { padding: 14px; display: flex; align-items: center; gap: 12px; border: 1px solid var(--workspace-line); border-radius: 16px; background: var(--workspace-raised); }
  .skel-copy { flex: 1; display: grid; gap: 7px; }
  .empty { padding: 36px 18px; display: grid; justify-items: center; gap: 8px; color: var(--workspace-muted); text-align: center; }
  .empty strong { color: var(--workspace-strong); font-size: 15.5px; }
  .empty p { margin: 0; max-width: 260px; font-size: 13.5px; line-height: 1.45; }

  .server-list { display: grid; gap: 8px; }
  .server-card { border: 1px solid var(--workspace-line); border-radius: 16px; background: var(--workspace-raised); overflow: hidden; }
  .server-head { display: flex; align-items: center; gap: 6px; padding-right: 10px; }
  .server-row { min-width: 0; flex: 1; padding: 12px; display: flex; align-items: center; gap: 10px; border: 0; color: inherit; background: transparent; text-align: left; }
  .dot { width: 9px; height: 9px; flex: 0 0 auto; border-radius: 50%; background: var(--workspace-faint); }
  .dot.status-connected { background: #4fb37f; box-shadow: 0 0 0 3px rgba(79, 179, 127, .18); }
  .dot.status-needs_auth { background: #e0a040; box-shadow: 0 0 0 3px rgba(224, 160, 64, .18); }
  .dot.status-failed { background: #d0645c; }
  .dot.checking { animation: mcp-pulse 1.1s ease-in-out infinite; }
  .server-copy { min-width: 0; flex: 1; display: grid; gap: 2px; }
  .server-copy strong { color: var(--workspace-strong); font-size: 14.5px; font-weight: 720; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .server-copy small { color: var(--workspace-muted); font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .server-meta { display: grid; justify-items: end; gap: 2px; flex: 0 0 auto; }
  .server-meta b { color: var(--workspace-strong); font-size: 11.5px; font-weight: 700; }
  .server-meta b.warn { color: #e0a040; }
  .server-meta em { color: var(--workspace-faint); font-style: normal; font-size: 10.5px; }
  .chevron { display: grid; place-items: center; color: var(--workspace-faint); transition: transform 200ms var(--ease-ios); }
  .chevron.rotated { transform: rotate(180deg); }
  .quick-login { height: 32px; padding: 0 11px; flex: 0 0 auto; border: 0; border-radius: 10px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 12px; font-weight: 720; }
  .quick-login.waiting { color: var(--workspace-strong); background: var(--workspace-subtle); }

  .login-strip { padding: 9px 12px; display: flex; align-items: center; gap: 8px; border-top: 1px solid var(--workspace-line); background: color-mix(in srgb, var(--workspace-accent) 9%, var(--workspace-bg)); font-size: 12.5px; color: var(--workspace-strong); }
  .login-strip span { flex: 1; }
  .login-strip button { height: 30px; padding: 0 10px; border: 1px solid var(--workspace-line); border-radius: 9px; color: var(--workspace-accent); background: var(--workspace-raised); font-size: 12px; font-weight: 700; }
  .mini-spin { width: 13px; height: 13px; flex: 0 0 auto; border: 2px solid color-mix(in srgb, var(--workspace-accent) 28%, transparent); border-top-color: var(--workspace-accent); border-radius: 50%; animation: mcp-spin 760ms linear infinite; }

  .drawer { padding: 10px 12px 12px; display: grid; gap: 10px; border-top: 1px solid var(--workspace-line); background: color-mix(in srgb, var(--workspace-bg) 75%, var(--workspace-raised)); }
  .tools-list { margin: 0; padding: 0; list-style: none; display: grid; gap: 6px; max-height: 220px; overflow-y: auto; }
  .tools-list li { display: grid; gap: 2px; padding: 6px 8px; border-radius: 10px; background: var(--workspace-raised); }
  .tools-list code { color: var(--workspace-accent); font: 680 12.5px var(--lume-font-code, monospace); word-break: break-word; }
  .tools-list span { color: var(--workspace-muted); font-size: 12px; line-height: 1.4; }
  .tools-list .no-tools { padding: 4px 2px; background: transparent; color: var(--workspace-muted); font-size: 12.5px; }
  .drawer-actions { display: flex; flex-wrap: wrap; gap: 6px; }
  .action-btn { height: 36px; padding: 0 12px; border: 1px solid var(--workspace-line); border-radius: 10px; color: var(--workspace-strong); background: var(--workspace-raised); font-size: 12.5px; font-weight: 700; }
  .action-btn.primary { border-color: transparent; color: var(--workspace-on-accent); background: var(--workspace-accent); }
  .action-btn.danger { color: #d8746c; }
  .action-btn.danger.confirming { border-color: transparent; color: #fff; background: #cf5c55; }

  .add-form { padding: 14px; display: grid; gap: 11px; border: 1px solid var(--workspace-line); border-radius: 18px; background: var(--workspace-raised); }
  .add-header { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .add-header strong { color: var(--workspace-strong); font-size: 15px; }
  .add-header button { border: 0; background: transparent; color: var(--workspace-muted); font-size: 13px; font-weight: 650; }
  .segmented { display: flex; gap: 4px; padding: 3px; border-radius: 12px; background: var(--workspace-subtle); }
  .segmented button { height: 34px; flex: 1; border: 0; border-radius: 9px; color: var(--workspace-muted); background: transparent; font-size: 12.5px; font-weight: 700; }
  .segmented button.on { color: var(--workspace-strong); background: var(--workspace-raised); box-shadow: 0 1px 3px rgba(0, 0, 0, .18); }
  .field-group { display: grid; gap: 5px; }
  .field-group span { color: var(--workspace-muted); font-size: 12px; font-weight: 680; }
  .field-group input, .field-group textarea { width: 100%; padding: 10px 12px; border: 1px solid var(--workspace-line); border-radius: 12px; color: var(--workspace-strong); background: var(--workspace-bg); font-size: 15px; }
  .field-group textarea { resize: vertical; font-family: var(--lume-font-code, monospace); font-size: 13px; }
  .form-error { margin: 0; color: #e2867e; font-size: 12.5px; }
  .submit-btn { height: 44px; border: 0; border-radius: 13px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 14.5px; font-weight: 740; }
  .submit-btn:disabled { opacity: .5; }

  @keyframes mcp-spin { to { transform: rotate(360deg); } }
  @keyframes mcp-pulse { 0%, 100% { opacity: .45; } 50% { opacity: 1; } }
</style>
