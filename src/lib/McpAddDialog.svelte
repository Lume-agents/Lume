<script lang="ts">
  import { fade, scale } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import type { Language } from "$lib/i18n";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import { addMcpServer } from "$lib/lume";
  import {
    abortMcpLogin,
    beginMcpLogin,
    getMcpLoginState,
    openMcpAuthUrl,
  } from "$lib/mcpActions.svelte";
  import {
    mcpAgentCapabilities,
    parseCommandLine,
    parseKeyValueLines,
    sanitizeMcpSlug,
    suggestMcpName,
  } from "$lib/mcpHelpers";

  let {
    open = false,
    agent,
    agentLabel = "",
    cwd = null,
    language = "en",
    onClose,
    onAdded,
  } = $props<{
    open?: boolean;
    agent: string;
    agentLabel?: string;
    cwd?: string | null;
    language?: Language;
    onClose: () => void;
    onAdded?: (info: { name: string; transport: "http" | "sse" | "stdio"; startedLogin: boolean }) => void;
  }>();

  const pt = $derived(language === "pt-BR");
  const caps = $derived(mcpAgentCapabilities(agent));
  const resolvedAgentLabel = $derived.by(() => {
    if (agentLabel.trim()) return agentLabel;
    switch (caps?.agent) {
      case "claude":
        return "Claude Code";
      case "codex":
        return "Codex";
      case "antigravity":
        return "Antigravity";
      case "opencode":
        return "OpenCode";
      default:
        return agent;
    }
  });

  let mode = $state<"remote" | "local">("remote");
  let remoteTransport = $state<"http" | "sse">("http");
  let name = $state("");
  let nameTouched = $state(false);
  let url = $state("");
  let commandLine = $state("");
  let scope = $state<"local" | "user" | "project">("user");
  let headersText = $state("");
  let envText = $state("");
  let showAdvanced = $state(false);
  let signInAfterAdd = $state(true);
  let signInTouched = $state(false);
  let submitting = $state(false);
  let error = $state("");
  let waitingServerName = $state("");
  let copiedUrl = $state(false);
  let urlInput = $state<HTMLInputElement | null>(null);
  let commandInput = $state<HTMLInputElement | null>(null);

  const activeLogin = $derived(waitingServerName ? getMcpLoginState(agent, waitingServerName) : null);

  function tr(english: string, portuguese: string) {
    return pt ? portuguese : english;
  }

  function resetForm() {
    mode = "remote";
    remoteTransport = "http";
    name = "";
    nameTouched = false;
    url = "";
    commandLine = "";
    scope = caps?.scopes.includes("local") && cwd ? "local" : "user";
    headersText = "";
    envText = "";
    showAdvanced = false;
    signInAfterAdd = Boolean(caps?.supportsLogin);
    signInTouched = false;
    submitting = false;
    error = "";
    waitingServerName = "";
    copiedUrl = false;
  }

  $effect(() => {
    if (open) {
      resetForm();
      window.setTimeout(() => {
        urlInput?.focus();
      }, 30);
    }
  });

  $effect(() => {
    if (!open || !waitingServerName) return;
    if (activeLogin?.status === "succeeded") {
      const timer = window.setTimeout(() => {
        onClose();
      }, 1100);
      return () => window.clearTimeout(timer);
    }
  });

  function handleUrlInput(value: string) {
    url = value;
    error = "";
    if (!nameTouched) {
      const suggested = suggestMcpName(value);
      if (suggested) name = suggested;
    }
  }

  function handleCommandInput(value: string) {
    commandLine = value;
    error = "";
    if (!nameTouched) {
      const suggested = suggestMcpName(value);
      if (suggested) name = suggested;
    }
  }

  function handleHeadersInput(value: string) {
    headersText = value;
    if (!signInTouched && /authorization\s*:/i.test(value)) {
      signInAfterAdd = false;
    }
  }

  async function submit(event?: Event) {
    event?.preventDefault();
    if (submitting || !caps?.supportsAdd) return;
    error = "";

    const cleanName = sanitizeMcpSlug(name) || suggestMcpName(mode === "remote" ? url : commandLine);
    if (!cleanName) {
      error = tr("Give this MCP server a short name (for example: notion or linear).", "Dê um nome curto para este servidor MCP (por exemplo: notion ou linear).");
      return;
    }
    name = cleanName;

    const transport: "http" | "sse" | "stdio" =
      mode === "local" ? "stdio" : caps.supportsSse ? remoteTransport : "http";

    if (transport === "stdio") {
      const parsed = parseCommandLine(commandLine.trim());
      if (!parsed.command) {
        error = tr("Enter the command to launch this MCP server (for example: npx -y @modelcontextprotocol/server-filesystem .).", "Informe o comando para iniciar o servidor MCP (ex: npx -y @modelcontextprotocol/server-filesystem .).");
        return;
      }
      submitting = true;
      try {
        const result = await addMcpServer({
          agent,
          name: cleanName,
          transport: "stdio",
          command: parsed.command,
          args: parsed.args,
          scope: caps.scopes.length > 1 ? scope : "user",
          env: parseKeyValueLines(envText, "="),
          cwd,
        });
        if (!result.ok) {
          error = result.message || tr("The agent CLI could not add this MCP server.", "A CLI do agente não conseguiu adicionar este servidor MCP.");
          return;
        }
        onAdded?.({ name: cleanName, transport: "stdio", startedLogin: false });
        onClose();
      } catch (err) {
        error = String(err);
      } finally {
        submitting = false;
      }
      return;
    }

    const cleanUrl = url.trim();
    if (!/^https?:\/\/\S+/i.test(cleanUrl)) {
      error = tr("Enter a valid https:// or http:// MCP server URL.", "Informe uma URL https:// ou http:// válida do servidor MCP.");
      return;
    }

    submitting = true;
    try {
      const result = await addMcpServer({
        agent,
        name: cleanName,
        transport,
        url: cleanUrl,
        scope: caps.scopes.length > 1 ? scope : "user",
        headers: caps.supportsHttpHeaders ? parseKeyValueLines(headersText, ":") : [],
        cwd,
      });
      if (!result.ok) {
        error = result.message || tr("The agent CLI could not add this MCP server.", "A CLI do agente não conseguiu adicionar este servidor MCP.");
        return;
      }

      const shouldLogin = Boolean(caps.supportsLogin && signInAfterAdd);
      onAdded?.({ name: cleanName, transport, startedLogin: shouldLogin });

      if (shouldLogin) {
        waitingServerName = cleanName;
        await beginMcpLogin(agent, cleanName, cwd);
      } else {
        onClose();
      }
    } catch (err) {
      error = String(err);
    } finally {
      submitting = false;
    }
  }

  async function copyAuthUrl(value: string) {
    try {
      await navigator.clipboard.writeText(value);
      copiedUrl = true;
      window.setTimeout(() => (copiedUrl = false), 1800);
    } catch {
      // Clipboard unavailable.
    }
  }

  function handleKeydown(event: KeyboardEvent) {
    if (!open || event.key !== "Escape") return;
    event.stopPropagation();
    onClose();
  }
</script>

<svelte:window onkeydown={handleKeydown} />

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="mcp-dialog-backdrop" transition:fade={{ duration: 150 }} onclick={(e) => { if (e.target === e.currentTarget) onClose(); }}>
    <div
      class="mcp-dialog"
      role="dialog"
      aria-modal="true"
      aria-labelledby="mcp-add-dialog-title"
      in:scale={{ start: 0.96, duration: 190, easing: cubicOut }}
      out:scale={{ start: 0.97, duration: 120 }}
    >
      <header class="mcp-dialog-header">
        <span class="mcp-dialog-icon"><LumeIcon name="server" size={16} /></span>
        <span class="mcp-dialog-heading">
          <strong id="mcp-add-dialog-title">{tr("Connect new MCP server", "Conectar novo servidor MCP")}</strong>
          <small>
            <BrandIcon name={agent as never} size={12} />
            <span>{resolvedAgentLabel}</span>
          </small>
        </span>
        <button class="mcp-dialog-close" type="button" aria-label={tr("Close", "Fechar")} onclick={onClose}>
          <LumeIcon name="close" size={14} />
        </button>
      </header>

      {#if waitingServerName}
        <div class="mcp-login-stage" in:fade={{ duration: 150 }}>
          {#if activeLogin?.status === "succeeded"}
            <div class="mcp-stage-badge ok"><LumeIcon name="check" size={20} /></div>
            <h4>{tr(`Connected to ${waitingServerName}`, `Conectado ao ${waitingServerName}`)}</h4>
            <p>{tr("Your account is signed in and ready to use in Lume.", "Sua conta foi autenticada e já está pronta para uso no Lume.")}</p>
          {:else if activeLogin?.status === "failed"}
            <div class="mcp-stage-badge error"><LumeIcon name="warning" size={18} /></div>
            <h4>{tr("Sign-in did not finish", "O login não foi concluído")}</h4>
            <p class="mcp-stage-error">{activeLogin.message || tr("Try again or complete sign-in later from the MCP list.", "Tente novamente ou faça login depois pela lista de MCPs.")}</p>
            <div class="mcp-stage-actions">
              <button class="mcp-btn secondary" type="button" onclick={onClose}>{tr("Done", "Fechar")}</button>
              <button class="mcp-btn primary" type="button" onclick={() => void beginMcpLogin(agent, waitingServerName, cwd)}>
                {tr("Try again", "Tentar de novo")}
              </button>
            </div>
          {:else}
            <div class="mcp-stage-badge waiting"><span class="mcp-spinner" aria-hidden="true"></span></div>
            <h4>{tr(`Finish sign-in for ${waitingServerName}`, `Conclua o login de ${waitingServerName}`)}</h4>
            <p>{tr("Your browser should open automatically so you can authorize access. Lume updates as soon as you finish.", "O navegador deve abrir automaticamente para você autorizar o acesso. O Lume atualiza assim que você concluir.")}</p>
            {#if activeLogin?.authUrl}
              <div class="mcp-auth-url-box">
                <button class="mcp-btn accent-soft" type="button" onclick={() => void openMcpAuthUrl(activeLogin.authUrl!)}>
                  {tr("Open link in browser", "Abrir link no navegador")}
                </button>
                <button class="mcp-btn ghost" type="button" onclick={() => void copyAuthUrl(activeLogin.authUrl!)}>
                  {copiedUrl ? tr("Copied", "Copiado") : tr("Copy link", "Copiar link")}
                </button>
              </div>
            {/if}
            <div class="mcp-stage-actions">
              <button class="mcp-btn secondary" type="button" onclick={() => { void abortMcpLogin(agent, waitingServerName); onClose(); }}>
                {tr("Cancel sign-in", "Cancelar login")}
              </button>
              <button class="mcp-btn ghost" type="button" onclick={onClose}>
                {tr("Continue in background", "Continuar em segundo plano")}
              </button>
            </div>
          {/if}
        </div>
      {:else}
        <form class="mcp-dialog-form" onsubmit={(e) => void submit(e)}>
          <div class="mcp-segmented" role="tablist" aria-label={tr("Connection type", "Tipo de conexão")}>
            <button
              type="button"
              role="tab"
              aria-selected={mode === "remote"}
              class:active={mode === "remote"}
              onclick={() => { mode = "remote"; error = ""; window.setTimeout(() => urlInput?.focus(), 20); }}
            >
              {tr("Remote (URL)", "Remoto (URL)")}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={mode === "local"}
              class:active={mode === "local"}
              onclick={() => { mode = "local"; error = ""; window.setTimeout(() => commandInput?.focus(), 20); }}
            >
              {tr("Local (Command)", "Local (Comando)")}
            </button>
          </div>

          {#if mode === "remote"}
            <label class="mcp-field">
              <span>{tr("Server URL", "URL do servidor")}</span>
              <input
                bind:this={urlInput}
                type="url"
                value={url}
                oninput={(e) => handleUrlInput((e.currentTarget as HTMLInputElement).value)}
                placeholder="https://mcp.notion.com/mcp"
                autocomplete="off"
                spellcheck="false"
                required
              />
            </label>
          {:else}
            <label class="mcp-field">
              <span>{tr("Launch command", "Comando de execução")}</span>
              <input
                bind:this={commandInput}
                type="text"
                value={commandLine}
                oninput={(e) => handleCommandInput((e.currentTarget as HTMLInputElement).value)}
                placeholder="npx -y @modelcontextprotocol/server-filesystem ."
                autocomplete="off"
                spellcheck="false"
                required
              />
            </label>
          {/if}

          <div class="mcp-row-grid">
            <label class="mcp-field">
              <span>{tr("Name", "Nome")}</span>
              <input
                type="text"
                value={name}
                oninput={(e) => { name = (e.currentTarget as HTMLInputElement).value; nameTouched = true; error = ""; }}
                placeholder="notion"
                autocomplete="off"
                spellcheck="false"
                required
              />
            </label>

            {#if mode === "remote" && caps?.supportsSse}
              <div class="mcp-field">
                <span>{tr("Protocol", "Protocolo")}</span>
                <div class="mcp-mini-toggle">
                  <button type="button" class:active={remoteTransport === "http"} onclick={() => (remoteTransport = "http")}>HTTP</button>
                  <button type="button" class:active={remoteTransport === "sse"} onclick={() => (remoteTransport = "sse")}>SSE</button>
                </div>
              </div>
            {/if}
          </div>

          {#if caps && caps.scopes.length > 1}
            <div class="mcp-field">
              <span>{tr("Where to save", "Onde salvar")}</span>
              <div class="mcp-scope-pills">
                {#if cwd}
                  <button type="button" class:active={scope === "local"} onclick={() => (scope = "local")}>
                    {tr("This project", "Este projeto")}
                  </button>
                {/if}
                <button type="button" class:active={scope === "user"} onclick={() => (scope = "user")}>
                  {tr("Global (all projects)", "Global (todos os projetos)")}
                </button>
                {#if cwd}
                  <button type="button" class:active={scope === "project"} onclick={() => (scope = "project")}>
                    {tr("Shared (.mcp.json)", "Compartilhado (.mcp.json)")}
                  </button>
                {/if}
              </div>
            </div>
          {/if}

          {#if mode === "remote" && caps?.supportsLogin}
            <label class="mcp-oauth-row">
              <span class="mcp-oauth-copy">
                <strong>{tr("Sign in with OAuth after adding", "Fazer login (OAuth) após adicionar")}</strong>
                <small>{tr("Opens your browser right away to authorize this MCP server.", "Abre seu navegador logo em seguida para autorizar este servidor MCP.")}</small>
              </span>
              <input
                type="checkbox"
                checked={signInAfterAdd}
                onchange={(e) => { signInAfterAdd = (e.currentTarget as HTMLInputElement).checked; signInTouched = true; }}
              />
            </label>
          {/if}

          {#if (mode === "remote" && caps?.supportsHttpHeaders) || mode === "local"}
            <button class="mcp-advanced-toggle" type="button" aria-expanded={showAdvanced} onclick={() => (showAdvanced = !showAdvanced)}>
              <LumeIcon name="chevron-down" size={12} />
              <span>
                {mode === "remote"
                  ? tr("HTTP headers (optional, e.g. API key)", "Cabeçalhos HTTP (opcional, ex: API key)")
                  : tr("Environment variables (optional)", "Variáveis de ambiente (opcional)")}
              </span>
            </button>
            {#if showAdvanced}
              {#if mode === "remote"}
                <label class="mcp-field">
                  <textarea
                    rows="3"
                    value={headersText}
                    oninput={(e) => handleHeadersInput((e.currentTarget as HTMLTextAreaElement).value)}
                    placeholder="Authorization: Bearer ..."
                    spellcheck="false"
                  ></textarea>
                  <small class="mcp-hint">{tr("One header per line (Header-Name: value).", "Um cabeçalho por linha (Nome-Header: valor).")}</small>
                </label>
              {:else}
                <label class="mcp-field">
                  <textarea
                    rows="3"
                    bind:value={envText}
                    placeholder="API_KEY=..."
                    spellcheck="false"
                  ></textarea>
                  <small class="mcp-hint">{tr("One variable per line (KEY=value).", "Uma variável por linha (CHAVE=valor).")}</small>
                </label>
              {/if}
            {/if}
          {/if}

          {#if error}
            <p class="mcp-form-error" role="alert"><LumeIcon name="warning" size={13} /><span>{error}</span></p>
          {/if}

          <footer class="mcp-dialog-footer">
            <button class="mcp-btn secondary" type="button" onclick={onClose}>{tr("Cancel", "Cancelar")}</button>
            <button class="mcp-btn primary" type="submit" disabled={submitting}>
              {#if submitting}
                <span class="mcp-spinner small" aria-hidden="true"></span>
                {tr("Adding…", "Adicionando…")}
              {:else if mode === "remote" && caps?.supportsLogin && signInAfterAdd}
                {tr("Add & Sign in", "Adicionar e conectar")}
              {:else}
                {tr("Add server", "Adicionar servidor")}
              {/if}
            </button>
          </footer>
        </form>
      {/if}
    </div>
  </div>
{/if}

<style>
  .mcp-dialog-backdrop {
    position: fixed;
    z-index: 120;
    inset: 0;
    display: grid;
    place-items: center;
    padding: 20px;
    background: rgba(10, 16, 14, 0.48);
    backdrop-filter: blur(10px) saturate(140%);
    -webkit-backdrop-filter: blur(10px) saturate(140%);
  }
  .mcp-dialog {
    width: min(460px, 100%);
    max-height: min(90vh, 640px);
    overflow-y: auto;
    padding: 18px;
    display: grid;
    gap: 14px;
    border: 1px solid var(--workspace-line, rgba(160, 180, 170, 0.2));
    border-radius: 16px;
    color: var(--workspace-text, #cbd6d0);
    background: var(--workspace-pane, var(--workspace-raised, #1a211e));
    box-shadow: 0 26px 68px rgba(8, 16, 13, 0.34);
  }
  .mcp-dialog-header {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .mcp-dialog-icon {
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    flex: 0 0 auto;
    border-radius: 9px;
    color: var(--workspace-accent, #43a873);
    background: var(--workspace-accent-soft, rgba(67, 168, 115, 0.14));
  }
  .mcp-dialog-heading {
    min-width: 0;
    flex: 1;
    display: grid;
    gap: 2px;
  }
  .mcp-dialog-heading strong {
    color: var(--workspace-strong, #eef4f1);
    font: 720 13.5px/1.25 var(--lume-font-ui, Inter, sans-serif);
  }
  .mcp-dialog-heading small {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--workspace-muted, #98a9a0);
    font: 600 11px/1.2 var(--lume-font-ui, Inter, sans-serif);
  }
  .mcp-dialog-close {
    width: 28px;
    height: 28px;
    padding: 0;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 8px;
    color: var(--workspace-muted, #98a9a0);
    background: transparent;
    cursor: pointer;
  }
  .mcp-dialog-close:hover {
    color: var(--workspace-strong, #eef4f1);
    background: var(--workspace-subtle, rgba(150, 170, 160, 0.12));
  }

  .mcp-dialog-form {
    display: grid;
    gap: 12px;
  }
  .mcp-segmented {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 3px;
    padding: 3px;
    border-radius: 10px;
    background: var(--workspace-subtle, rgba(150, 170, 160, 0.1));
  }
  .mcp-segmented button {
    height: 30px;
    border: 0;
    border-radius: 7.5px;
    color: var(--workspace-muted, #98a9a0);
    background: transparent;
    font: 660 11.5px/1 var(--lume-font-ui, Inter, sans-serif);
    cursor: pointer;
    transition: background-color 170ms ease, color 150ms ease, box-shadow 170ms ease;
  }
  .mcp-segmented button.active {
    color: var(--workspace-strong, #eef4f1);
    background: var(--workspace-raised, rgba(255, 255, 255, 0.12));
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.14);
  }

  .mcp-row-grid {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 10px;
    align-items: end;
  }
  .mcp-field {
    display: grid;
    gap: 5px;
  }
  .mcp-field > span {
    color: var(--workspace-muted, #98a9a0);
    font: 650 11px/1.2 var(--lume-font-ui, Inter, sans-serif);
  }
  .mcp-field input,
  .mcp-field textarea {
    width: 100%;
    box-sizing: border-box;
    padding: 8px 10px;
    border: 1px solid var(--workspace-line, rgba(160, 180, 170, 0.2));
    border-radius: 9px;
    color: var(--workspace-strong, #eef4f1);
    background: var(--workspace-raised, rgba(255, 255, 255, 0.04));
    font: 500 12px/1.4 var(--lume-font-code, "SFMono-Regular", Consolas, monospace);
    outline: 0;
    transition: border-color 150ms ease, box-shadow 160ms ease;
  }
  .mcp-field input:focus,
  .mcp-field textarea:focus {
    border-color: color-mix(in srgb, var(--workspace-accent, #43a873) 65%, transparent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--workspace-accent, #43a873) 14%, transparent);
  }
  .mcp-field textarea {
    resize: vertical;
    min-height: 62px;
  }
  .mcp-hint {
    color: var(--workspace-faint, #87968e);
    font: 500 10.5px/1.35 var(--lume-font-ui, Inter, sans-serif);
  }

  .mcp-mini-toggle {
    display: inline-flex;
    gap: 2px;
    padding: 3px;
    border-radius: 9px;
    background: var(--workspace-subtle, rgba(150, 170, 160, 0.1));
  }
  .mcp-mini-toggle button {
    height: 28px;
    padding: 0 10px;
    border: 0;
    border-radius: 6.5px;
    color: var(--workspace-muted, #98a9a0);
    background: transparent;
    font: 680 11px/1 var(--lume-font-ui, Inter, sans-serif);
    cursor: pointer;
  }
  .mcp-mini-toggle button.active {
    color: var(--workspace-strong, #eef4f1);
    background: var(--workspace-raised, rgba(255, 255, 255, 0.12));
  }

  .mcp-scope-pills {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .mcp-scope-pills button {
    height: 27px;
    padding: 0 10px;
    border: 1px solid var(--workspace-line, rgba(160, 180, 170, 0.2));
    border-radius: 999px;
    color: var(--workspace-muted, #98a9a0);
    background: transparent;
    font: 640 11px/1 var(--lume-font-ui, Inter, sans-serif);
    cursor: pointer;
  }
  .mcp-scope-pills button.active {
    border-color: color-mix(in srgb, var(--workspace-accent, #43a873) 50%, transparent);
    color: var(--workspace-accent, #43a873);
    background: var(--workspace-accent-soft, rgba(67, 168, 115, 0.14));
  }

  .mcp-oauth-row {
    padding: 10px 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    border: 1px solid var(--workspace-line, rgba(160, 180, 170, 0.2));
    border-radius: 11px;
    background: var(--workspace-subtle, rgba(150, 170, 160, 0.08));
    cursor: pointer;
  }
  .mcp-oauth-copy {
    display: grid;
    gap: 2px;
  }
  .mcp-oauth-copy strong {
    color: var(--workspace-strong, #eef4f1);
    font: 660 11.5px/1.25 var(--lume-font-ui, Inter, sans-serif);
  }
  .mcp-oauth-copy small {
    color: var(--workspace-muted, #98a9a0);
    font: 500 10.5px/1.35 var(--lume-font-ui, Inter, sans-serif);
  }
  .mcp-oauth-row input[type="checkbox"] {
    width: 16px;
    height: 16px;
    accent-color: var(--workspace-accent, #43a873);
    flex: 0 0 auto;
    cursor: pointer;
  }

  .mcp-advanced-toggle {
    justify-self: start;
    padding: 2px 0;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border: 0;
    color: var(--workspace-muted, #98a9a0);
    background: transparent;
    font: 640 11px/1.2 var(--lume-font-ui, Inter, sans-serif);
    cursor: pointer;
  }
  .mcp-advanced-toggle:hover {
    color: var(--workspace-strong, #eef4f1);
  }
  .mcp-advanced-toggle[aria-expanded="true"] :global(svg) {
    transform: rotate(180deg);
  }

  .mcp-form-error {
    margin: 0;
    padding: 8px 10px;
    display: flex;
    align-items: flex-start;
    gap: 7px;
    border-radius: 9px;
    color: #d06962;
    background: rgba(208, 105, 98, 0.12);
    font: 600 11px/1.4 var(--lume-font-ui, Inter, sans-serif);
  }
  .mcp-dialog-footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 2px;
  }

  .mcp-btn {
    height: 32px;
    padding: 0 13px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    border: 1px solid transparent;
    border-radius: 9px;
    font: 680 11.5px/1 var(--lume-font-ui, Inter, sans-serif);
    cursor: pointer;
    transition: opacity 140ms ease, background-color 150ms ease, border-color 150ms ease;
  }
  .mcp-btn:disabled {
    opacity: 0.55;
    cursor: default;
  }
  .mcp-btn.primary {
    color: var(--workspace-on-accent);
    background: var(--workspace-accent, #3f9b69);
  }
  .mcp-btn.primary:hover:not(:disabled) {
    filter: brightness(1.06);
  }
  .mcp-btn.secondary {
    border-color: var(--workspace-line, rgba(160, 180, 170, 0.2));
    color: var(--workspace-strong, #eef4f1);
    background: transparent;
  }
  .mcp-btn.secondary:hover:not(:disabled) {
    background: var(--workspace-subtle, rgba(150, 170, 160, 0.12));
  }
  .mcp-btn.accent-soft {
    color: var(--workspace-accent, #43a873);
    background: var(--workspace-accent-soft, rgba(67, 168, 115, 0.14));
  }
  .mcp-btn.ghost {
    color: var(--workspace-muted, #98a9a0);
    background: transparent;
  }
  .mcp-btn.ghost:hover:not(:disabled) {
    color: var(--workspace-strong, #eef4f1);
  }

  .mcp-login-stage {
    padding: 8px 4px 2px;
    display: grid;
    justify-items: center;
    gap: 10px;
    text-align: center;
  }
  .mcp-stage-badge {
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    border-radius: 50%;
  }
  .mcp-stage-badge.waiting {
    background: var(--workspace-accent-soft, rgba(67, 168, 115, 0.14));
  }
  .mcp-stage-badge.ok {
    color: #3f9b69;
    background: rgba(63, 155, 105, 0.16);
  }
  .mcp-stage-badge.error {
    color: #d06962;
    background: rgba(208, 105, 98, 0.15);
  }
  .mcp-login-stage h4 {
    margin: 0;
    color: var(--workspace-strong, #eef4f1);
    font: 700 13.5px/1.3 var(--lume-font-ui, Inter, sans-serif);
  }
  .mcp-login-stage p {
    margin: 0;
    max-width: 38ch;
    color: var(--workspace-muted, #98a9a0);
    font: 500 11.5px/1.5 var(--lume-font-ui, Inter, sans-serif);
  }
  .mcp-login-stage .mcp-stage-error {
    color: #d06962;
  }
  .mcp-auth-url-box {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 6px;
  }
  .mcp-stage-actions {
    margin-top: 4px;
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
  }

  .mcp-spinner {
    width: 18px;
    height: 18px;
    border: 2px solid color-mix(in srgb, var(--workspace-accent, #43a873) 26%, transparent);
    border-top-color: var(--workspace-accent, #43a873);
    border-radius: 50%;
    animation: mcp-spin 720ms linear infinite;
  }
  .mcp-spinner.small {
    width: 11px;
    height: 11px;
    border-width: 1.7px;
    border-color: rgba(255, 255, 255, 0.35);
    border-top-color: #fff;
  }
  @keyframes mcp-spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
