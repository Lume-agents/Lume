<script lang="ts">
  import { fade, fly, slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import LumeMascot from "$lib/LumeMascot.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import HomeScreenGuide from "./HomeScreenGuide.svelte";
  import type { MobileClient } from "./client.svelte";
  import { extractGatewayHost, formatLastConnected, transportKind, type SavedComputer } from "./savedComputers";

  let { client }: { client: MobileClient } = $props();

  // svelte-ignore state_referenced_locally
  let manualGateway = $state(client.apiBase || "");
  let manualCode = $state("");
  let manualLink = $state("");
  // Keep the default screen clean when the native QR scanner or saved computers are available.
  // svelte-ignore state_referenced_locally
  let manualOpen = $state(!client.canScan && client.savedComputers.length === 0);
  let manualTab = $state<"link" | "lan">("link");
  let menuOpenId = $state<string | null>(null);
  let renamingId = $state<string | null>(null);
  let renameDraft = $state("");
  const apkUrl = "https://github.com/Lume-agents/Lume/releases/latest/download/Lume-Mobile.apk";
  const androidBrowser = typeof navigator !== "undefined" && /Android/i.test(navigator.userAgent);
  const hasSavedComputers = $derived(client.savedComputers.length > 0);
  const connectableSavedCount = $derived(client.savedComputers.filter((item) => !item.revoked).length);

  const versionBadge = $derived(client.appVersion ? `v${client.appVersion}` : "");
  const platformTag = $derived(
    client.platform === "android" ? "Android"
      : client.platform === "ios" ? "iOS"
      : client.onIphone && client.homeScreenApp ? "iPhone"
      : "Web",
  );
  const transportBadge = $derived(
    client.hasRelay && client.apiBase && !client.onIphone
      ? client.tr("Local Wi-Fi + Relay (5G)", "Wi-Fi local + Relay (5G)")
      : client.hasRelay
        ? client.tr("Encrypted Relay (5G / internet)", "Relay criptografado (5G / internet)")
        : client.tr("Local network (Wi-Fi)", "Rede local (Wi-Fi)"),
  );
  const updateSummary = $derived(
    client.update.detail
      || (client.update.available
        ? client.tr(`Version ${client.update.available} is ready to install.`, `A versão ${client.update.available} está pronta para instalar.`)
        : client.platform === "android"
          ? client.tr("Check for updates without connecting first.", "Verifique atualizações sem precisar conectar antes.")
          : client.tr("The web app updates automatically.", "O app web se atualiza sozinho.")),
  );

  function submitManualLink(event: SubmitEvent) {
    event.preventDefault();
    const raw = manualLink.trim();
    if (!raw) return;
    if (!client.handlePairingUrl(raw)) {
      client.pairMessage = client.tr(
        "Paste a valid Lume pairing link (https://… or lume://…).",
        "Cole um link de pareamento válido do Lume (https://… ou lume://…).",
      );
    }
  }

  function submitManualLan(event: SubmitEvent) {
    event.preventDefault();
    void client.pair({ gateway: manualGateway, code: manualCode });
  }

  function computerTransportLabel(computer: SavedComputer) {
    const kind = transportKind(computer);
    if (kind === "both") return client.tr("Wi-Fi + Relay", "Wi-Fi + Relay");
    if (kind === "relay") return client.tr("Relay 5G", "Relay 5G");
    return client.tr("Local Wi-Fi", "Wi-Fi local");
  }

  function computerSubtitle(computer: SavedComputer) {
    if (computer.revoked) {
      return client.tr("Pairing revoked on PC · scan a new QR", "Pareamento revogado no PC · escaneie um novo QR");
    }
    const last = formatLastConnected(computer.lastConnectedAt, client.language);
    const host = extractGatewayHost(computer.gateway);
    return host && !computer.name.includes(host) ? `${last} · ${host}` : last;
  }

  function toggleMenu(id: string) {
    if (menuOpenId === id) {
      menuOpenId = null;
      if (renamingId === id) renamingId = null;
      return;
    }
    menuOpenId = id;
    renamingId = null;
  }

  function startRename(computer: SavedComputer) {
    renamingId = computer.id;
    renameDraft = computer.name;
  }

  async function saveRename(event: SubmitEvent, id: string) {
    event.preventDefault();
    if (!renameDraft.trim()) return;
    await client.renameSavedComputer(id, renameDraft);
    renamingId = null;
    menuOpenId = null;
  }

  async function removeComputer(computer: SavedComputer) {
    if (!confirm(client.tr(`Remove "${computer.name}" from saved computers?`, `Remover "${computer.name}" dos computadores salvos?`))) return;
    menuOpenId = null;
    renamingId = null;
    await client.removeSavedComputer(computer.id);
  }

  async function selectComputer(computer: SavedComputer) {
    if (computer.revoked) {
      if (client.canScan) {
        void client.scanPairingCode();
      } else {
        manualOpen = true;
        client.pairMessage = client.tr(
          "This computer revoked this phone. Generate a new QR code in Lume Desktop and paste the link below.",
          "Este computador revogou este celular. Gere um novo QR Code no Lume do computador e cole o link abaixo.",
        );
      }
      return;
    }
    menuOpenId = null;
    renamingId = null;
    await client.connectSavedComputer(computer.id);
  }
</script>

<section class="entry" in:fade={{ duration: 180 }}>
  {#if client.phase === "starting" || client.phase === "loading"}
    <div class="loading" in:fade={{ duration: 180 }}>
      <div class="loading-card">
        <LumeMascot status="running" size={64} />
        <strong>
          {client.phase === "loading"
            ? (client.hasRelay
              ? client.tr("Connecting via Relay…", "Conectando via Relay…")
              : client.tr("Connecting to Lume…", "Conectando ao Lume…"))
            : client.tr("Starting Lume…", "Abrindo o Lume…")}
        </strong>
        {#if versionBadge}<span class="loading-version">Lume Mobile {versionBadge}</span>{/if}
        <div class="loading-skeleton" aria-hidden="true">
          <div class="skel loading-skel-row"></div>
          <div class="skel loading-skel-row short"></div>
        </div>
      </div>
    </div>
  {:else}
    <div class="shell">
      <header class="topbar">
        <button
          class="version-pill"
          class:has-update={Boolean(client.update.available)}
          type="button"
          disabled={client.update.busy}
          onclick={() => void (client.update.available ? client.installUpdate() : client.platform === "web" ? client.reloadWebApp() : client.checkUpdate(true))}
        >
          <span class="dot" aria-hidden="true"></span>
          <span>{versionBadge || "Lume"}</span>
          {#if client.update.available}
            <small>{client.tr("Update", "Atualizar")}</small>
          {/if}
        </button>

        <div class="lang-switch" role="group" aria-label={client.tr("Language", "Idioma")}>
          <button class:on={client.language === "pt-BR"} type="button" onclick={() => client.setLanguage("pt-BR")}>PT</button>
          <button class:on={client.language === "en"} type="button" onclick={() => client.setLanguage("en")}>EN</button>
        </div>
      </header>

      {#if client.update.available && client.platform === "android"}
        <div class="update-banner" transition:slide={{ duration: 180 }}>
          <div class="update-copy">
            <strong>{client.tr(`Update ready · v${client.update.available}`, `Atualização disponível · v${client.update.available}`)}</strong>
            <small>{client.tr("Update now before pairing so Relay and all features stay in sync.", "Atualize agora antes de parear para manter o Relay e tudo compatível.")}</small>
          </div>
          <button class="update-cta" type="button" disabled={client.update.busy} onclick={() => void client.installUpdate()}>
            {client.update.busy ? client.tr("Downloading…", "Baixando…") : client.tr("Install", "Instalar")}
          </button>
        </div>
      {/if}

      {#if client.phase === "pair"}
        <div class="hero">
          <LumeMascot status={client.pairing ? "running" : "idle"} awake size={64} />
          <h1>{client.tr("Connect to Lume", "Conectar ao Lume")}</h1>
          <span class="transport-pill" class:relay={client.hasRelay}>
            <LumeIcon name={client.hasRelay ? "bolt" : "server"} size={13} />
            {transportBadge}
          </span>
          <p>
            {client.hasRelay
              ? client.tr("This one-time code links only this phone. Works on local Wi-Fi or 5G via encrypted Relay.", "Este código de uso único conecta só este celular. Funciona no Wi-Fi local ou no 5G via Relay criptografado.")
              : client.tr("This one-time code links only this phone on your local Wi-Fi network.", "Este código de uso único conecta só este celular na sua rede Wi-Fi local.")}
          </p>
        </div>

        {#if client.showHomeScreenGuide}<HomeScreenGuide {client} />{:else}
        <form class="card" onsubmit={(event) => { event.preventDefault(); void client.pair(); }}>
          <label>
            <span>{client.tr("Device name", "Nome do aparelho")}</span>
            <input bind:value={client.deviceName} maxlength="80" autocomplete="name" required />
          </label>
          <button class="primary" type="submit" disabled={client.pairing}>
            {#if client.pairing}<span class="btn-spin" aria-hidden="true"></span>{/if}
            {client.pairing ? client.tr("Connecting…", "Conectando…") : client.tr("Connect securely", "Conectar com segurança")}
          </button>
          {#if client.pairMessage}
            {#if client.pairing}
              <p class="status-note" aria-live="polite"><span class="note-spin" aria-hidden="true"></span>{client.pairMessage}</p>
            {:else}
              <div class="error-box" role="alert">
                <LumeIcon name="warning" size={16} />
                <span>{client.pairMessage}</span>
              </div>
            {/if}
          {/if}
        </form>
        {/if}

        <div class="pair-actions">
          {#if client.canScan && !client.showHomeScreenGuide}
            <button class="secondary-btn" type="button" disabled={client.pairing} onclick={() => void client.scanPairingCode()}>
              {client.tr("Scan another QR", "Escanear outro QR")}
            </button>
          {/if}
          <button class="ghost-btn" type="button" onclick={() => client.cancelPairing()}>
            {client.tr("Back", "Voltar")}
          </button>
        </div>

        <p class="privacy">
          <LumeIcon name="shield" size={14} />
          {client.tr("End-to-end encrypted. No Lume cloud account required.", "Criptografado de ponta a ponta. Sem conta na nuvem do Lume.")}
        </p>
      {:else}
        <div class="hero" class:compact={hasSavedComputers}>
          <LumeMascot status={client.phase === "failed" ? "failed" : "idle"} awake size={hasSavedComputers ? 54 : 62} />
          <h1>
            {hasSavedComputers
              ? client.tr("Choose a computer", "Escolha um computador")
              : client.tr("Pair with your computer", "Parear com o computador")}
          </h1>
          <p>
            {hasSavedComputers
              ? client.tr("Tap a saved computer to connect without a QR code, or pair a new one.", "Toque em um computador salvo para entrar sem QR Code, ou pareie outro.")
              : client.tr("Open Lume → Settings → Mobile access on your computer, then scan the QR code.", "No computador, abra Lume → Ajustes → Acesso mobile e escaneie o QR Code.")}
          </p>
          {#if !hasSavedComputers}
            <div class="capabilities" aria-hidden="true">
              {#if !client.onIphone}<span>{client.tr("Local Wi-Fi", "Wi-Fi local")}</span>{/if}
              <span>{client.onIphone ? client.tr("Wi-Fi or 5G via Relay", "Wi-Fi ou 5G via Relay") : client.tr("5G via Relay", "5G via Relay")}</span>
              <span>{client.tr("E2E encrypted", "Criptografia E2E")}</span>
            </div>
          {/if}
        </div>

        {#if client.showHomeScreenGuide}<HomeScreenGuide {client} />{/if}

        {#if hasSavedComputers}
          <div class="saved-section" in:fade={{ duration: 180 }}>
            <div class="saved-header">
              <span class="saved-title">{client.tr("Saved computers", "Computadores salvos")}</span>
              <button
                class="auto-pill"
                class:on={client.autoConnect}
                type="button"
                aria-pressed={client.autoConnect}
                onclick={() => void client.setAutoConnect(!client.autoConnect)}
              >
                <span class="auto-dot" aria-hidden="true"></span>
                <span>{client.tr("Auto-connect", "Entrar automático")}</span>
              </button>
            </div>

            <div class="saved-list">
              {#each client.savedComputers as computer (computer.id)}
                {@const busy = client.connectingComputerId === computer.id}
                <div class="saved-item" class:revoked={computer.revoked} class:busy={busy}>
                  <div class="saved-main">
                    <button
                      class="saved-connect"
                      type="button"
                      disabled={Boolean(client.connectingComputerId)}
                      onclick={() => void selectComputer(computer)}
                    >
                      <span class="saved-avatar" class:revoked={computer.revoked} aria-hidden="true">
                        <LumeIcon name={computer.revoked ? "warning" : "server"} size={18} />
                      </span>
                      <span class="saved-copy">
                        <span class="saved-name-row">
                          <strong>{computer.name}</strong>
                          <span class="saved-badge" class:relay={transportKind(computer) !== "lan"} class:revoked={computer.revoked}>
                            {computer.revoked ? client.tr("Re-pair", "Re-parear") : computerTransportLabel(computer)}
                          </span>
                        </span>
                        <small>{computerSubtitle(computer)}</small>
                      </span>
                      <span class="saved-trail" aria-hidden="true">
                        {#if busy}
                          <span class="btn-spin"></span>
                        {:else}
                          <LumeIcon name="arrow-right" size={16} />
                        {/if}
                      </span>
                    </button>
                    <button
                      class="saved-more"
                      class:open={menuOpenId === computer.id}
                      type="button"
                      aria-label={client.tr("Computer options", "Opções do computador")}
                      aria-expanded={menuOpenId === computer.id}
                      onclick={() => toggleMenu(computer.id)}
                    >
                      <span class="dots" aria-hidden="true">•••</span>
                    </button>
                  </div>

                  {#if menuOpenId === computer.id}
                    <div class="saved-drawer" transition:slide={{ duration: 160 }}>
                      {#if renamingId === computer.id}
                        <form class="rename-form" onsubmit={(event) => void saveRename(event, computer.id)}>
                          <input
                            bind:value={renameDraft}
                            maxlength="64"
                            placeholder={client.tr("Computer name", "Nome do computador")}
                            required
                          />
                          <button class="drawer-btn accent" type="submit">{client.tr("Save", "Salvar")}</button>
                          <button class="drawer-btn" type="button" onclick={() => (renamingId = null)}>{client.tr("Cancel", "Cancelar")}</button>
                        </form>
                      {:else}
                        <div class="drawer-actions">
                          <button class="drawer-btn" type="button" onclick={() => startRename(computer)}>
                            <LumeIcon name="rename" size={14} />
                            <span>{client.tr("Rename", "Renomear")}</span>
                          </button>
                          <button class="drawer-btn danger" type="button" onclick={() => void removeComputer(computer)}>
                            <LumeIcon name="trash" size={14} />
                            <span>{client.tr("Forget", "Remover")}</span>
                          </button>
                        </div>
                      {/if}
                    </div>
                  {/if}
                </div>
              {/each}
            </div>

            {#if connectableSavedCount >= 2}
              <button
                class="connect-all-btn"
                type="button"
                disabled={Boolean(client.connectingComputerId)}
                onclick={() => void client.connectAllSavedComputers()}
              >
                <LumeIcon name="server" size={16} />
                <span>{client.tr(`Monitor all ${connectableSavedCount} computers at once`, `Monitorar todos os ${connectableSavedCount} PCs juntos`)}</span>
                <LumeIcon name="arrow-right" size={15} />
              </button>
            {/if}
          </div>
        {/if}

        {#if client.canScan && !client.showHomeScreenGuide}
          <button class="scan-hero" class:secondary={hasSavedComputers} type="button" onclick={() => void client.scanPairingCode()}>
            <span class="scan-icon" aria-hidden="true">
              <svg viewBox="0 0 24 24"><path d="M4 8V5a1 1 0 0 1 1-1h3M16 4h3a1 1 0 0 1 1 1v3M20 16v3a1 1 0 0 1-1 1h-3M8 20H5a1 1 0 0 1-1-1v-3M7 12h10" /></svg>
            </span>
            <span class="scan-copy">
              <strong>{hasSavedComputers ? client.tr("Pair another computer", "Parear outro computador") : client.tr("Scan QR code", "Escanear QR Code")}</strong>
              <small>{hasSavedComputers ? client.tr("Scan QR code · Wi-Fi or 5G Relay", "Escanear QR Code · Wi-Fi ou 5G via Relay") : client.tr("Fastest way · works on Wi-Fi or 5G Relay", "Mais rápido · funciona no Wi-Fi ou 5G via Relay")}</small>
            </span>
            <LumeIcon name="arrow-right" size={18} />
          </button>
        {/if}

        {#if client.pairMessage && !manualOpen}
          <div class="error-box" role="alert">
            <LumeIcon name="warning" size={16} />
            <span>{client.pairMessage}</span>
          </div>
        {/if}

        <div class="manual-shell">
          <button
            class="manual-toggle"
            class:open={manualOpen}
            type="button"
            aria-expanded={manualOpen}
            onclick={() => (manualOpen = !manualOpen)}
          >
            <span>{client.tr("Manual connection or pairing link", "Conexão manual ou link de pareamento")}</span>
            <LumeIcon name="chevron-down" size={16} />
          </button>

          {#if manualOpen}
            <div class="manual-body" transition:slide={{ duration: 180 }}>
              {#if !client.onIphone}<div class="manual-tabs" role="tablist">
                <button class:on={manualTab === "link"} type="button" role="tab" aria-selected={manualTab === "link"} onclick={() => (manualTab = "link")}>
                  {client.tr("Pairing link", "Link do QR")}
                </button>
                <button class:on={manualTab === "lan"} type="button" role="tab" aria-selected={manualTab === "lan"} onclick={() => (manualTab = "lan")}>
                  {client.tr("Local gateway", "Gateway local")}
                </button>
              </div>{/if}

              {#if manualTab === "link"}
                <form class="manual-form" onsubmit={submitManualLink}>
                  <label>
                    <span>{client.tr("Paste pairing link", "Colar link de pareamento")}</span>
                    <input
                      bind:value={manualLink}
                      inputmode="url"
                      placeholder="https://lume-agents.github.io/Lume/#relay=…"
                      required
                    />
                  </label>
                  <button class="primary" type="submit" disabled={client.pairing || !manualLink.trim()}>
                    {client.tr("Continue with link", "Continuar com o link")}
                  </button>
                  <p class="manual-hint">{client.onIphone
                    ? client.tr("The Relay must be on in Lume → Settings → Mobile access.", "O Relay precisa estar ligado em Lume → Ajustes → Acesso mobile.")
                    : client.tr("Supports both local Wi-Fi and encrypted 5G Relay links.", "Funciona tanto com links de Wi-Fi local quanto de Relay no 5G.")}</p>
                </form>
              {:else}
                <form class="manual-form" onsubmit={submitManualLan}>
                  <label>
                    <span>{client.tr("Local gateway", "Gateway local")}</span>
                    <input bind:value={manualGateway} inputmode="url" placeholder="http://192.168.1.10:43124" required />
                  </label>
                  <label>
                    <span>{client.tr("One-time code", "Código de uso único")}</span>
                    <input bind:value={manualCode} autocomplete="one-time-code" required />
                  </label>
                  <label>
                    <span>{client.tr("Device name", "Nome do aparelho")}</span>
                    <input bind:value={client.deviceName} maxlength="80" required />
                  </label>
                  <button class="primary" type="submit" disabled={client.pairing}>
                    {client.pairing ? client.tr("Connecting…", "Conectando…") : client.tr("Connect locally", "Conectar localmente")}
                  </button>
                  <p class="manual-hint">{client.tr("Requires the phone and computer on the same Wi-Fi network.", "Exige que o celular e o computador estejam na mesma rede Wi-Fi.")}</p>
                </form>
              {/if}

              {#if client.pairMessage}
                <div class="error-box" role="alert">
                  <LumeIcon name="warning" size={16} />
                  <span>{client.pairMessage}</span>
                </div>
              {/if}
            </div>
          {/if}
        </div>
      {/if}

      <footer class="app-card">
        <div class="app-meta">
          <div class="app-title-row">
            <strong>Lume Mobile</strong>
            {#if versionBadge}<span class="chip">{versionBadge}</span>{/if}
            <span class="chip subtle">{platformTag}</span>
          </div>
          <small>{updateSummary}</small>
        </div>
        {#if client.platform === "web"}
          <button class="small-btn" type="button" disabled={client.update.busy} onclick={() => void client.reloadWebApp()}>
            {client.tr("Reload", "Recarregar")}
          </button>
        {:else if !client.update.managed}
          <button
            class="small-btn"
            class:accent={Boolean(client.update.available)}
            type="button"
            disabled={client.update.busy}
            onclick={() => void (client.update.available ? client.installUpdate() : client.checkUpdate(true))}
          >
            {client.update.busy
              ? client.tr("Working…", "Verificando…")
              : client.update.available
                ? client.tr("Install", "Instalar")
                : client.tr("Check", "Verificar")}
          </button>
        {/if}
      </footer>

      {#if androidBrowser && client.platform === "web"}
        <a class="download" href={apkUrl} rel="noopener">
          <LumeIcon name="download" size={15} />
          {client.tr("Download the Android app (APK)", "Baixar o app para Android (APK)")}
        </a>
      {/if}
    </div>
  {/if}
</section>

{#if client.showInstallPrompt}
  <div class="install-backdrop" transition:fade={{ duration: 160 }}>
    <div class="install" role="dialog" aria-modal="true" aria-labelledby="install-title" transition:fly={{ y: 24, duration: 220, easing: cubicOut }}>
      <button class="close" type="button" aria-label={client.tr("Close", "Fechar")} onclick={() => client.dismissInstallPrompt()}><LumeIcon name="close" size={16} /></button>
      <LumeMascot status="idle" awake size={48} />
      <small>{client.tr("Lume for Android", "Lume para Android")}</small>
      <strong id="install-title">{client.tr("Continue in the mobile app", "Continue no app do celular")}</strong>
      <p>{client.tr("Open the installed app, or download it before pairing.", "Abra o app instalado ou baixe-o antes de parear.")}</p>
      <div class="install-actions">
        <a class="primary" href={client.appLink}><LumeIcon name="external" size={18} />{client.tr("Open Lume Mobile", "Abrir o Lume Mobile")}</a>
        <a class="secondary" href={apkUrl} rel="noopener"><LumeIcon name="download" size={18} />{client.tr("Download the app", "Baixar o app")}</a>
        <button class="quiet" type="button" onclick={() => client.dismissInstallPrompt()}>
          <svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M3 12h18M12 3c2.6 2.6 4 5.6 4 9s-1.4 6.4-4 9c-2.6-2.6-4-5.6-4-9s1.4-6.4 4-9Z" /></svg>
          {client.tr("Continue in browser", "Continuar no navegador")}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .entry {
    position: absolute;
    inset: 0;
    padding: calc(var(--safe-top) + 14px) 18px calc(var(--safe-bottom) + 20px);
    display: flex;
    flex-direction: column;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  .shell {
    width: 100%;
    max-width: 440px;
    min-height: 100%;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .loading {
    width: 100%;
    max-width: 360px;
    margin: auto;
    display: grid;
    justify-items: stretch;
  }
  .loading-card {
    padding: 28px 22px;
    display: grid;
    justify-items: center;
    gap: 10px;
    border: 1px solid var(--workspace-line);
    border-radius: 24px;
    background: color-mix(in srgb, var(--workspace-raised) 90%, transparent);
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
    box-shadow: 0 14px 36px rgba(0, 0, 0, .18);
    text-align: center;
  }
  .loading strong { color: var(--workspace-strong); font-size: 16px; font-weight: 720; }
  .loading-version { color: var(--workspace-faint); font-size: 12.5px; }
  .loading-skeleton { width: 100%; margin-top: 8px; display: grid; gap: 8px; }
  .loading-skel-row { width: 100%; height: 11px; border-radius: 6px; }
  .loading-skel-row.short { width: 68%; margin: 0 auto; }

  .topbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .version-pill {
    height: 32px;
    padding: 0 11px;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    border: 1px solid var(--workspace-line);
    border-radius: 999px;
    color: var(--workspace-muted);
    background: var(--workspace-raised);
    font-size: 12.5px;
    font-weight: 680;
  }
  .version-pill .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: #4fb37f;
  }
  .version-pill.has-update {
    border-color: color-mix(in srgb, #e0a84a 55%, var(--workspace-line));
    color: var(--workspace-strong);
  }
  .version-pill.has-update .dot {
    background: #e0a84a;
    box-shadow: 0 0 0 3px rgba(224, 168, 74, .2);
  }
  .version-pill small {
    padding: 2px 7px;
    border-radius: 999px;
    color: #1b1406;
    background: #e0a84a;
    font-size: 10.5px;
    font-weight: 780;
  }

  .lang-switch {
    display: inline-flex;
    padding: 3px;
    border: 1px solid var(--workspace-line);
    border-radius: 999px;
    background: var(--workspace-raised);
  }
  .lang-switch button {
    height: 26px;
    padding: 0 10px;
    border: 0;
    border-radius: 999px;
    color: var(--workspace-muted);
    background: transparent;
    font-size: 11.5px;
    font-weight: 720;
  }
  .lang-switch button.on {
    color: var(--workspace-strong);
    background: var(--workspace-subtle);
  }

  .update-banner {
    padding: 12px 14px;
    display: flex;
    align-items: center;
    gap: 12px;
    border: 1px solid color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line));
    border-radius: 16px;
    background: color-mix(in srgb, var(--workspace-accent-soft) 80%, var(--workspace-raised));
  }
  .update-copy {
    min-width: 0;
    flex: 1;
    display: grid;
    gap: 2px;
  }
  .update-copy strong { color: var(--workspace-strong); font-size: 13.5px; font-weight: 740; }
  .update-copy small { color: var(--workspace-muted); font-size: 12px; line-height: 1.38; }
  .update-cta {
    height: 36px;
    padding: 0 14px;
    flex: 0 0 auto;
    border: 0;
    border-radius: 11px;
    color: var(--workspace-on-accent);
    background: var(--workspace-accent);
    font-size: 13px;
    font-weight: 740;
  }
  .update-cta:disabled { opacity: .6; }

  .hero {
    padding: 12px 4px 4px;
    display: grid;
    justify-items: center;
    gap: 9px;
    text-align: center;
  }
  h1 {
    margin: 2px 0 0;
    color: var(--workspace-strong);
    font-size: 24px;
    font-weight: 760;
    letter-spacing: -.025em;
    line-height: 1.18;
  }
  .hero p {
    margin: 0;
    max-width: 330px;
    color: var(--workspace-muted);
    font-size: 14px;
    line-height: 1.48;
  }
  .capabilities {
    margin-top: 2px;
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 6px;
  }
  .capabilities span {
    height: 26px;
    padding: 0 10px;
    display: inline-flex;
    align-items: center;
    border: 1px solid var(--workspace-line);
    border-radius: 999px;
    color: var(--workspace-muted);
    background: var(--workspace-raised);
    font-size: 11.5px;
    font-weight: 640;
  }
  .transport-pill {
    height: 28px;
    padding: 0 11px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 1px solid var(--workspace-line);
    border-radius: 999px;
    color: var(--workspace-muted);
    background: var(--workspace-raised);
    font-size: 12px;
    font-weight: 680;
  }
  .transport-pill.relay {
    border-color: color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line));
    color: var(--workspace-accent);
    background: var(--workspace-accent-soft);
  }

  .hero.compact {
    padding: 6px 4px 2px;
    gap: 6px;
  }
  .hero.compact h1 { font-size: 22px; }
  .hero.compact p { font-size: 13.5px; }

  .saved-section {
    display: grid;
    gap: 8px;
  }
  .saved-header {
    padding: 0 4px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .saved-title {
    color: var(--workspace-faint);
    font-size: 11.5px;
    font-weight: 760;
    letter-spacing: .05em;
    text-transform: uppercase;
  }
  .auto-pill {
    height: 27px;
    padding: 0 10px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 1px solid var(--workspace-line);
    border-radius: 999px;
    color: var(--workspace-muted);
    background: var(--workspace-raised);
    font-size: 11.5px;
    font-weight: 660;
    transition: border-color 180ms var(--ease-ios), color 180ms var(--ease-ios), background 180ms var(--ease-ios);
  }
  .auto-pill.on {
    border-color: color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line));
    color: var(--workspace-accent);
    background: var(--workspace-accent-soft);
  }
  .auto-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--workspace-muted) 55%, transparent);
    transition: background 180ms var(--ease-ios);
  }
  .auto-pill.on .auto-dot {
    background: var(--workspace-accent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--workspace-accent) 22%, transparent);
  }

  .saved-list {
    overflow: hidden;
    border: 1px solid var(--workspace-line);
    border-radius: 20px;
    background: color-mix(in srgb, var(--workspace-raised) 94%, transparent);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    box-shadow: 0 10px 28px rgba(0, 0, 0, .14);
  }
  .connect-all-btn {
    margin-top: 10px;
    width: 100%;
    height: 46px;
    padding: 0 14px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    border: 1px solid color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line));
    border-radius: 14px;
    color: var(--workspace-accent);
    background: var(--workspace-accent-soft);
    font-size: 13.5px;
    font-weight: 720;
  }
  .saved-item {
    border-bottom: 1px solid var(--workspace-line);
    transition: background 180ms var(--ease-ios);
  }
  .saved-item:last-child { border-bottom: 0; }
  .saved-main {
    display: flex;
    align-items: stretch;
  }
  .saved-connect {
    min-width: 0;
    flex: 1;
    padding: 13px 10px 13px 14px;
    display: flex;
    align-items: center;
    gap: 12px;
    border: 0;
    color: var(--workspace-strong);
    background: transparent;
    text-align: left;
  }
  .saved-connect:active {
    transform: none;
    background: var(--workspace-subtle);
  }
  .saved-connect:disabled { opacity: .72; }
  .saved-avatar {
    width: 40px;
    height: 40px;
    flex: 0 0 auto;
    display: grid;
    place-items: center;
    border-radius: 13px;
    color: var(--workspace-accent);
    background: var(--workspace-accent-soft);
  }
  .saved-avatar.revoked {
    color: #e0a84a;
    background: color-mix(in srgb, #e0a84a 15%, transparent);
  }
  .saved-copy {
    min-width: 0;
    flex: 1;
    display: grid;
    gap: 3px;
  }
  .saved-name-row {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }
  .saved-name-row strong {
    min-width: 0;
    overflow: hidden;
    color: var(--workspace-strong);
    font-size: 15px;
    font-weight: 720;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .saved-copy small {
    overflow: hidden;
    color: var(--workspace-muted);
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .saved-badge {
    height: 20px;
    padding: 0 7px;
    flex: 0 0 auto;
    display: inline-flex;
    align-items: center;
    border-radius: 999px;
    color: var(--workspace-muted);
    background: var(--workspace-subtle);
    font-size: 10.5px;
    font-weight: 700;
  }
  .saved-badge.relay {
    color: var(--workspace-accent);
    background: var(--workspace-accent-soft);
  }
  .saved-badge.revoked {
    color: #e0a84a;
    background: color-mix(in srgb, #e0a84a 16%, transparent);
  }
  .saved-trail {
    flex: 0 0 auto;
    display: grid;
    place-items: center;
    color: var(--workspace-accent);
  }
  .saved-more {
    width: 42px;
    flex: 0 0 auto;
    display: grid;
    place-items: center;
    border: 0;
    border-left: 1px solid color-mix(in srgb, var(--workspace-line) 70%, transparent);
    color: var(--workspace-faint);
    background: transparent;
  }
  .saved-more.open {
    color: var(--workspace-strong);
    background: var(--workspace-subtle);
  }
  .saved-more .dots {
    font-size: 11px;
    letter-spacing: 1px;
    line-height: 1;
  }
  .saved-drawer {
    padding: 10px 14px 12px;
    border-top: 1px solid color-mix(in srgb, var(--workspace-line) 75%, transparent);
    background: color-mix(in srgb, var(--workspace-subtle) 65%, transparent);
  }
  .drawer-actions {
    display: flex;
    gap: 8px;
  }
  .drawer-btn {
    height: 36px;
    padding: 0 12px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    border: 1px solid var(--workspace-line);
    border-radius: 10px;
    color: var(--workspace-strong);
    background: var(--workspace-raised);
    font-size: 13px;
    font-weight: 660;
  }
  .drawer-actions .drawer-btn { flex: 1; }
  .drawer-btn.accent {
    border-color: transparent;
    color: var(--workspace-on-accent);
    background: var(--workspace-accent);
  }
  .drawer-btn.danger {
    border-color: color-mix(in srgb, #d76e66 40%, var(--workspace-line));
    color: #df857e;
  }
  .rename-form {
    display: flex;
    align-items: center;
    gap: 7px;
  }
  .rename-form input {
    min-width: 0;
    flex: 1;
    height: 36px;
    padding: 0 10px;
    font-size: 14px;
  }

  .scan-hero {
    padding: 16px;
    display: flex;
    align-items: center;
    gap: 14px;
    border: 0;
    border-radius: 20px;
    color: var(--workspace-on-accent);
    background: var(--workspace-accent);
    box-shadow: 0 10px 26px color-mix(in srgb, var(--workspace-accent) 28%, transparent);
    text-align: left;
  }
  .scan-hero.secondary {
    padding: 14px 15px;
    border: 1px solid color-mix(in srgb, var(--workspace-accent) 36%, var(--workspace-line));
    color: var(--workspace-strong);
    background: color-mix(in srgb, var(--workspace-accent-soft) 65%, var(--workspace-raised));
    box-shadow: none;
  }
  .scan-hero.secondary .scan-icon {
    width: 42px;
    height: 42px;
    color: var(--workspace-accent);
    background: color-mix(in srgb, var(--workspace-accent) 16%, transparent);
  }
  .scan-hero.secondary .scan-copy strong { font-size: 15px; }
  .scan-hero.secondary .scan-copy small { color: var(--workspace-muted); }
  .scan-icon {
    width: 48px;
    height: 48px;
    flex: 0 0 auto;
    display: grid;
    place-items: center;
    border-radius: 14px;
    color: #fff;
    background: rgba(255, 255, 255, .18);
  }
  .scan-icon svg {
    width: 25px;
    height: 25px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
  }
  .scan-copy {
    min-width: 0;
    flex: 1;
    display: grid;
    gap: 3px;
  }
  .scan-copy strong { font-size: 16.5px; font-weight: 760; }
  .scan-copy small { color: rgba(255, 255, 255, .84); font-size: 12.5px; line-height: 1.35; }

  .card {
    padding: 16px;
    display: grid;
    gap: 13px;
    border: 1px solid var(--workspace-line);
    border-radius: 18px;
    background: var(--workspace-raised);
  }
  label { display: grid; gap: 6px; }
  label span { color: var(--workspace-muted); font-size: 12.5px; font-weight: 650; }
  input {
    height: 46px;
    padding: 0 13px;
    border: 1px solid var(--workspace-line);
    border-radius: 12px;
    color: var(--workspace-strong);
    background: var(--workspace-bg);
    font-size: 15.5px;
    outline: 0;
  }
  input:focus { border-color: color-mix(in srgb, var(--workspace-accent) 65%, var(--workspace-line)); }
  .primary {
    height: 48px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 9px;
    border: 0;
    border-radius: 13px;
    color: var(--workspace-on-accent);
    background: var(--workspace-accent);
    font-size: 15px;
    font-weight: 720;
    text-decoration: none;
  }
  .primary:disabled { opacity: .68; }
  .btn-spin, .note-spin {
    width: 15px;
    height: 15px;
    flex: 0 0 auto;
    border: 2px solid color-mix(in srgb, currentColor 30%, transparent);
    border-top-color: currentColor;
    border-radius: 50%;
    animation: entry-spin 760ms linear infinite;
  }
  .note-spin { width: 12px; height: 12px; }
  @keyframes entry-spin { to { transform: rotate(360deg); } }

  .status-note {
    margin: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    color: var(--workspace-muted);
    font-size: 13.5px;
    text-align: center;
  }
  .error-box {
    padding: 11px 13px;
    display: flex;
    align-items: flex-start;
    gap: 9px;
    border: 1px solid color-mix(in srgb, #d0645c 40%, var(--workspace-line));
    border-radius: 13px;
    color: #df8c85;
    background: color-mix(in srgb, #d0645c 10%, var(--workspace-raised));
    font-size: 13px;
    line-height: 1.45;
  }
  .error-box :global(svg) { flex: 0 0 auto; margin-top: 2px; }

  .pair-actions {
    display: flex;
    gap: 10px;
  }
  .secondary-btn, .ghost-btn {
    height: 44px;
    padding: 0 14px;
    flex: 1;
    border-radius: 13px;
    font-size: 14px;
    font-weight: 680;
  }
  .secondary-btn {
    border: 1px solid color-mix(in srgb, var(--workspace-accent) 42%, var(--workspace-line));
    color: var(--workspace-accent);
    background: var(--workspace-accent-soft);
  }
  .ghost-btn {
    border: 1px solid var(--workspace-line);
    color: var(--workspace-muted);
    background: var(--workspace-raised);
  }

  .manual-shell {
    overflow: hidden;
    border: 1px solid var(--workspace-line);
    border-radius: 18px;
    background: var(--workspace-raised);
  }
  .manual-toggle {
    width: 100%;
    min-height: 50px;
    padding: 12px 15px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    border: 0;
    color: var(--workspace-strong);
    background: transparent;
    font-size: 14px;
    font-weight: 660;
    text-align: left;
  }
  .manual-toggle :global(svg) {
    color: var(--workspace-muted);
    transition: transform 180ms ease;
  }
  .manual-toggle.open :global(svg) { transform: rotate(180deg); }
  .manual-body {
    padding: 0 15px 15px;
    display: grid;
    gap: 12px;
    border-top: 1px solid var(--workspace-line);
  }
  .manual-tabs {
    margin-top: 12px;
    padding: 3px;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 3px;
    border-radius: 12px;
    background: var(--workspace-subtle);
  }
  .manual-tabs button {
    height: 36px;
    border: 0;
    border-radius: 9px;
    color: var(--workspace-muted);
    background: transparent;
    font-size: 13px;
    font-weight: 680;
  }
  .manual-tabs button.on {
    color: var(--workspace-strong);
    background: var(--workspace-raised);
    box-shadow: 0 1px 3px rgba(0, 0, 0, .18);
  }
  .manual-form { display: grid; gap: 11px; }
  .manual-hint {
    margin: 0;
    color: var(--workspace-faint);
    font-size: 12px;
    line-height: 1.4;
  }

  .privacy {
    margin: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 7px;
    color: var(--workspace-faint);
    font-size: 12.5px;
    text-align: center;
  }

  .app-card {
    margin-top: auto;
    padding: 13px 14px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    border: 1px solid var(--workspace-line);
    border-radius: 16px;
    background: var(--workspace-raised);
  }
  .app-meta {
    min-width: 0;
    flex: 1;
    display: grid;
    gap: 3px;
  }
  .app-title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .app-title-row strong { color: var(--workspace-strong); font-size: 13.5px; font-weight: 700; }
  .app-meta small { color: var(--workspace-muted); font-size: 12px; line-height: 1.38; }
  .chip {
    height: 20px;
    padding: 0 7px;
    display: inline-flex;
    align-items: center;
    border-radius: 999px;
    color: var(--workspace-accent);
    background: var(--workspace-accent-soft);
    font-size: 11px;
    font-weight: 720;
  }
  .chip.subtle {
    color: var(--workspace-muted);
    background: var(--workspace-subtle);
  }
  .small-btn {
    height: 36px;
    padding: 0 13px;
    flex: 0 0 auto;
    border: 1px solid var(--workspace-line);
    border-radius: 11px;
    color: var(--workspace-strong);
    background: transparent;
    font-size: 13px;
    font-weight: 700;
  }
  .small-btn.accent {
    border-color: transparent;
    color: var(--workspace-on-accent);
    background: var(--workspace-accent);
  }
  .small-btn:disabled { opacity: .6; }

  .download {
    align-self: center;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--workspace-accent);
    font-size: 13.5px;
    font-weight: 660;
    text-underline-offset: 3px;
  }

  .install-backdrop {
    position: absolute;
    z-index: 30;
    inset: 0;
    padding: 20px;
    display: grid;
    align-items: end;
    background: rgba(4, 9, 6, .6);
    backdrop-filter: blur(4px);
  }
  .install {
    position: relative;
    padding: 24px 20px calc(var(--safe-bottom) + 18px);
    display: grid;
    justify-items: center;
    gap: 8px;
    border: 1px solid var(--workspace-line);
    border-radius: 24px;
    background: var(--workspace-raised);
    text-align: center;
  }
  .install small { color: var(--workspace-accent); font-size: 12px; font-weight: 750; letter-spacing: .04em; text-transform: uppercase; }
  .install strong { color: var(--workspace-strong); font-size: 19px; }
  .install p { margin: 0 0 6px; color: var(--workspace-muted); font-size: 14px; }
  .install-actions { width: 100%; margin-top: 12px; display: grid; gap: 12px; }
  .install-actions .primary, .install-actions .secondary, .install-actions .quiet {
    width: 100%;
    height: 50px;
    margin: 0;
    padding: 0 16px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    border-radius: 14px;
    font-size: 15px;
    font-weight: 700;
    text-decoration: none;
    box-sizing: border-box;
  }
  .install-actions .secondary {
    border: 1px solid color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line));
    color: var(--workspace-accent);
    background: var(--workspace-accent-soft);
  }
  .install-actions .quiet {
    border: 1px solid var(--workspace-line);
    color: var(--workspace-muted);
    background: transparent;
    font-weight: 650;
  }
  .install-actions .quiet svg {
    width: 18px;
    height: 18px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.7;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .close {
    position: absolute;
    top: 12px;
    right: 12px;
    width: 34px;
    height: 34px;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 10px;
    color: var(--workspace-muted);
    background: transparent;
  }
</style>
