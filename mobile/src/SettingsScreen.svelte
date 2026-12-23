<script lang="ts">
  import LiveWallpaper from "$lib/LiveWallpaper.svelte";
  import LiveWallpaperPicker from "$lib/LiveWallpaperPicker.svelte";
  import LookHero from "$lib/LookHero.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import SettingsIcon from "$lib/SettingsIcon.svelte";
  import type { MobileAppearance, MobileClient } from "./client.svelte";

  let { client, onOpenAppearance }: { client: MobileClient; onOpenAppearance: () => void } = $props();

  const apkUrl = "https://github.com/Lume-agents/Lume/releases/latest/download/Lume-Mobile.apk";
  const wallpapers = { Picture: LiveWallpaper, Scenes: LiveWallpaperPicker };
  const following = $derived(client.appearance.followDesktop);
  const scopeNames = $derived([
    ["prompt", client.tr("Prompts", "Prompts")],
    ["approve", client.tr("Approvals", "Aprovações")],
    ["terminate", client.tr("Stop agents", "Parar agentes")],
  ] as const);

  let editingComputer = $state(false);
  let computerNameDraft = $state("");

  const activeComputerLabel = $derived(
    client.activeComputer?.name
      || client.desktopName
      || client.tr("Paired computer", "Computador pareado"),
  );

  function set<K extends keyof MobileAppearance>(key: K, value: MobileAppearance[K]) {
    client.setAppearance({ [key]: value } as Partial<MobileAppearance>);
  }

  function openRenameComputer() {
    computerNameDraft = activeComputerLabel;
    editingComputer = true;
  }

  async function saveComputerName(event: SubmitEvent) {
    event.preventDefault();
    const id = client.activeComputer?.id ?? client.activeComputerId;
    if (!id || !computerNameDraft.trim()) return;
    await client.renameSavedComputer(id, computerNameDraft);
    editingComputer = false;
  }

  async function disconnect() {
    if (confirm(client.tr("Forget this computer? You will need to scan a QR code again to reconnect.", "Esquecer este computador? Você precisará escanear o QR Code de novo para reconectar."))) {
      await client.disconnect();
    }
  }
</script>

<section class="screen">
  <header class="top"><h1>{client.tr("Settings", "Ajustes")}</h1></header>
  <div class="scroll">
    <LookHero preferences={client.look} language={client.language} dark={client.dark} {wallpapers} phone onopen={onOpenAppearance} onmode={following ? undefined : (darkMode) => client.patchAppearancePreferences({ darkMode })} />
    <div class="group spaced">
      <button class="row toggle" type="button" role="switch" aria-checked={following} onclick={() => set("followDesktop", !following)}>
        <span class="tile"><SettingsIcon name="remote" size={20} /></span>
        <span><strong>{client.tr("Same as the computer", "Igual ao computador")}</strong><small>{client.tr("Wear the look chosen in Lume on the desktop", "Usar o visual escolhido no Lume do computador")}</small></span>
        <i class:on={following} class="switch"></i>
      </button>
      <div class="row">
        <span class="tile"><SettingsIcon name="type" size={20} /></span>
        <span class="label">{client.tr("Text size", "Tamanho do texto")}</span>
        <div class="segmented">
          {#each [["small", "A−"], ["default", "A"], ["large", "A+"]] as [value, label] (value)}
            <button class:on={client.appearance.textSize === value} type="button" onclick={() => set("textSize", value as MobileAppearance["textSize"])}>{label}</button>
          {/each}
        </div>
      </div>
      <div class="row">
        <span class="tile"><SettingsIcon name="language" size={20} /></span>
        <span class="label">{client.tr("Language", "Idioma")}</span>
        <div class="segmented">
          <button class:on={client.language === "en"} type="button" onclick={() => client.setLanguage("en")}>English</button>
          <button class:on={client.language === "pt-BR"} type="button" onclick={() => client.setLanguage("pt-BR")}>Português</button>
        </div>
      </div>
    </div>

    <h2>{client.tr("Notifications and security", "Notificações e segurança")}</h2>
    <div class="group">
      <button class="row toggle" type="button" onclick={() => void client.toggleNotifications()}>
        <span class="tile"><SettingsIcon name="bell" size={20} /></span>
        <span><strong>{client.tr("Notifications", "Notificações")}</strong><small>{client.tr("Tasks, errors, approvals, questions and usage resets", "Tarefas, erros, aprovações, perguntas e limites renovados")}</small></span>
        <i class:on={client.notifications} class="switch"></i>
      </button>
      {#if client.nativeBackground}
        <button class="row toggle" type="button" onclick={() => void client.toggleBackground()}>
          <span class="tile"><SettingsIcon name="pulse" size={20} /></span>
          <span><strong>{client.tr("Background monitoring", "Monitorar em segundo plano")}</strong><small>{client.tr("Keep watching with the app closed", "Continuar acompanhando com o app fechado")}</small></span>
          <i class:on={client.background} class="switch"></i>
        </button>
      {/if}
      <button class="row toggle" type="button" onclick={() => void client.toggleBiometric()}>
        <span class="tile"><SettingsIcon name="shield" size={20} /></span>
        <span><strong>{client.tr("Device verification", "Verificação do aparelho")}</strong><small>{client.tr("Fingerprint or face before remote actions", "Digital ou rosto antes de ações remotas")}</small></span>
        <i class:on={client.biometric} class="switch"></i>
      </button>
    </div>

    <h2>{client.tr("Computer and device", "Computador e aparelho")}</h2>
    <div class="group">
      {#if client.initialLoading && !client.device}
        <div class="row device-skel" aria-busy="true">
          <div class="skel skel-dev-name"></div>
          <div class="skel skel-dev-sub"></div>
        </div>
        <div class="block device-skel">
          <div class="skel skel-dev-label"></div>
          <div class="scopes">
            <span class="skel skel-pill skel-scope"></span>
            <span class="skel skel-pill skel-scope"></span>
            <span class="skel skel-pill skel-scope"></span>
          </div>
        </div>
      {:else}
        <div class="row">
          {#if editingComputer}
            <form class="rename-inline" onsubmit={(event) => void saveComputerName(event)}>
              <input bind:value={computerNameDraft} maxlength="64" required />
              <button class="small primary" type="submit">{client.tr("Save", "Salvar")}</button>
              <button class="small" type="button" onclick={() => (editingComputer = false)}>{client.tr("Cancel", "Cancelar")}</button>
            </form>
          {:else}
            <span class="tile"><SettingsIcon name="remote" size={20} /></span>
            <span>
              <strong>{activeComputerLabel}</strong>
              <small>{client.device?.name ? `${client.device.name} · ` : ""}{client.transport === "relay" ? client.tr("Connected via Relay (outside local network)", "Conectado via Relay (fora da rede local)") : client.apiBase || (client.hasRelay ? client.tr("Relay ready", "Relay pronto") : "")}</small>
              {#if client.hasRelay && client.transport !== "relay"}
                <small>{client.tr("Relay fallback ready for mobile data", "Fallback via Relay pronto para dados móveis")}</small>
              {/if}
            </span>
            {#if client.activeComputer || client.activeComputerId}
              <button class="small" type="button" onclick={openRenameComputer}>{client.tr("Rename", "Renomear")}</button>
            {/if}
          {/if}
        </div>
        <button class="row toggle" type="button" onclick={() => void client.setAutoConnect(!client.autoConnect)}>
          <span class="tile"><SettingsIcon name="bolt" size={20} /></span>
          <span>
            <strong>{client.tr("Auto-connect on launch", "Entrar automaticamente")}</strong>
            <small>{client.tr("Open directly into the last computer without asking", "Conectar direto no último computador ao abrir o app")}</small>
          </span>
          <i class:on={client.autoConnect} class="switch"></i>
        </button>
        <div class="block">
          <span class="label">{client.tr("Allowed from this phone", "Permitido neste celular")}</span>
          <div class="scopes">
            {#each scopeNames as [scope, label] (scope)}
              <span class:on={client.scopes.includes(scope)} class="scope"><LumeIcon name={client.scopes.includes(scope) ? "check" : "close"} size={12} />{label}</span>
            {/each}
          </div>
          <small class="hint">{client.tr("Change these in Lume on your computer, under Mobile access.", "Mude isso no Lume do computador, em Acesso mobile.")}</small>
        </div>
      {/if}
      {#if client.savedComputers.length > 1}
        <div class="block multi-pc-block">
          <span class="label">{client.tr("Simultaneous monitoring", "Monitoramento simultâneo")}</span>
          <small class="hint">{client.tr("Keep 2 or more saved computers live in the same list and notification.", "Acompanhe 2 ou mais PCs salvos juntos na mesma lista e notificação.")}</small>
          <div class="multi-pc-list">
            {#each client.savedComputers.filter((item) => !item.revoked) as computer (computer.id)}
              {@const monitored = client.isComputerMonitored(computer.id)}
              {@const runtime = client.computerStates.find((item) => item.id === computer.id)}
              <button
                class="multi-pc-item"
                class:on={monitored}
                type="button"
                onclick={() => void client.toggleMonitoredComputer(computer.id)}
              >
                <span class="multi-pc-copy">
                  <span class="multi-pc-head">
                    <i class="pc-dot {runtime?.status ?? 'idle'}" aria-hidden="true"></i>
                    <strong>{computer.name}</strong>
                  </span>
                  <small>{monitored ? (runtime?.label ?? client.tr("Connecting…", "Conectando…")) : client.tr("Not monitored", "Não monitorado")}</small>
                </span>
                <i class:on={monitored} class="switch"></i>
              </button>
            {/each}
          </div>
        </div>
      {/if}
      <button class="row" type="button" onclick={() => void client.startPairingAnotherComputer()}>
        <span>
          <strong>{client.tr("Pair another computer", "Parear outro computador")}</strong>
          <small>{client.tr("Add a new PC without disconnecting your saved computers", "Adicionar outro PC sem perder os computadores salvos")}</small>
        </span>
        <LumeIcon name="plus" size={16} />
      </button>
      <button class="row" type="button" onclick={() => void client.switchComputer()}>
        <span>
          <strong>{client.tr("Switch computer", "Trocar computador")}</strong>
          <small>{client.tr("Return to saved computers without losing this pairing", "Voltar aos computadores salvos sem perder este pareamento")}</small>
        </span>
        <LumeIcon name="arrow-right" size={16} />
      </button>
      <button class="row danger" type="button" onclick={() => void disconnect()}><strong>{client.tr("Forget this computer", "Esquecer este computador")}</strong></button>
    </div>

    <h2>{client.tr("App", "App")}</h2>
    <div class="group">
      <div class="row">
        <span class="tile"><SettingsIcon name="mobile" size={20} /></span>
        <span><strong>Lume Mobile</strong><small>{client.update.version || client.update.detail}</small>{#if client.update.version && client.update.detail}<small>{client.update.detail}</small>{/if}</span>
        {#if client.platform === "web"}
          <button class="small" type="button" onclick={() => void client.reloadWebApp()}>{client.tr("Reload", "Recarregar")}</button>
        {:else if !client.update.managed}
          <button class:primary={Boolean(client.update.available)} class="small" type="button" disabled={client.update.busy} onclick={() => void (client.update.available ? client.installUpdate() : client.checkUpdate(true))}>
            {client.update.busy ? client.tr("Working…", "Aguarde…") : client.update.available ? client.tr("Install", "Instalar") : client.tr("Check now", "Verificar")}
          </button>
        {/if}
      </div>
      {#if client.platform === "web" && !client.onIphone}
        <a class="row link" href={apkUrl} rel="noopener">
          <span class="tile"><LumeIcon name="download" size={18} /></span>
          <span><strong>{client.tr("Download the app", "Baixar o app")}</strong><small>{client.tr("Lume Mobile for Android, with notifications and updates", "Lume Mobile para Android, com notificações e atualizações")}</small></span>
          <LumeIcon name="external" size={15} />
        </a>
      {/if}
    </div>
  </div>
</section>

<style>
  .screen { min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
  .top { padding: calc(var(--safe-top) + 14px) 18px 6px; }
  h1 { margin: 0; color: var(--workspace-strong); font-size: 24px; font-weight: 760; letter-spacing: -.02em; }
  .scroll { min-height: 0; padding: 4px 14px 28px; overflow-y: auto; }
  h2 { margin: 24px 6px 9px; color: var(--workspace-muted); font-size: 14px; font-weight: 700; letter-spacing: -.005em; }
  .group.spaced { margin-top: 12px; }
  .group { overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 18px; background: var(--mobile-card); }
  .row, .block { width: 100%; min-height: 56px; padding: 12px 14px; display: flex; align-items: center; justify-content: space-between; gap: 12px; border: 0; border-bottom: 1px solid var(--workspace-line); color: var(--workspace-strong); background: transparent; text-align: left; }
  button.row:active { transform: none; opacity: 1; background: var(--workspace-subtle); }
  .device-skel { display: grid; justify-content: stretch; gap: 8px; }
  .skel-dev-name { width: 46%; height: 14px; border-radius: 7px; }
  .skel-dev-sub { width: 68%; height: 11px; border-radius: 6px; }
  .skel-dev-label { width: 40%; height: 12px; border-radius: 6px; }
  .skel-scope { width: 84px; height: 28px; }
  .block { display: grid; justify-content: stretch; }
  .group > :last-child { border-bottom: 0; }
  .row > span:not(.tile) { min-width: 0; flex: 1; display: grid; gap: 2px; }
  .tile { width: 36px; height: 36px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 11px; color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .row strong { font-size: 15px; font-weight: 650; }
  .row small, .hint { overflow: hidden; color: var(--workspace-muted); font-size: 12.5px; text-overflow: ellipsis; }
  .label { color: var(--workspace-strong); font-size: 15px; font-weight: 650; }
  .row.link { color: inherit; text-decoration: none; }
  .segmented { display: inline-flex; gap: 2px; padding: 3px; border-radius: 12px; background: var(--workspace-subtle); }
  .segmented button { height: 38px; padding: 0 11px; border: 0; border-radius: 9px; color: var(--workspace-muted); background: transparent; font-size: 13px; font-weight: 680; }
  .segmented button.on { color: var(--workspace-strong); background: var(--workspace-raised); box-shadow: 0 1px 3px rgba(0, 0, 0, .18); }
  .switch { position: relative; width: 48px; height: 28px; flex: 0 0 auto; border-radius: 999px; background: color-mix(in srgb, var(--workspace-muted) 35%, transparent); transition: background 220ms var(--ease-ios); }
  .switch::after { position: absolute; top: 3px; left: 3px; width: 22px; height: 22px; border-radius: 50%; background: #fff; box-shadow: 0 1px 4px rgba(0, 0, 0, .28); content: ""; transition: transform 240ms var(--ease-spring), width 160ms var(--ease-ios); }
  .switch.on { background: var(--workspace-accent); }
  .switch.on::after { transform: translateX(20px); }
  button.toggle:active .switch::after { width: 25px; }
  button.toggle:active .switch.on::after { transform: translateX(17px); }
  .scopes { display: flex; flex-wrap: wrap; gap: 6px; }
  .scope { height: 30px; padding: 0 10px; display: inline-flex; align-items: center; gap: 5px; border-radius: 999px; color: var(--workspace-faint); background: var(--workspace-subtle); font-size: 12.5px; font-weight: 650; }
  .scope.on { color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .danger strong { color: #d76e66; }
  .small { height: 36px; padding: 0 14px; flex: 0 0 auto; border: 1px solid var(--workspace-line); border-radius: 11px; color: var(--workspace-strong); background: transparent; font-size: 13.5px; font-weight: 700; }
  .small.primary { border-color: transparent; color: var(--workspace-on-accent); background: var(--workspace-accent); }
  .rename-inline { width: 100%; display: flex; align-items: center; gap: 7px; }
  .rename-inline input { min-width: 0; flex: 1; height: 36px; padding: 0 10px; border: 1px solid var(--workspace-line); border-radius: 10px; color: var(--workspace-strong); background: var(--workspace-bg); font-size: 14px; outline: 0; }
  .rename-inline input:focus { border-color: color-mix(in srgb, var(--workspace-accent) 65%, var(--workspace-line)); }
  .multi-pc-block { gap: 8px; }
  .multi-pc-list { display: grid; gap: 7px; margin-top: 2px; }
  .multi-pc-item { width: 100%; padding: 10px 12px; display: flex; align-items: center; justify-content: space-between; gap: 10px; border: 1px solid var(--workspace-line); border-radius: 13px; background: var(--workspace-bg); text-align: left; }
  .multi-pc-item.on { border-color: color-mix(in srgb, var(--workspace-accent) 44%, var(--workspace-line)); }
  .multi-pc-copy { min-width: 0; display: grid; gap: 2px; }
  .multi-pc-head { display: flex; align-items: center; gap: 6px; }
  .multi-pc-head strong { color: var(--workspace-strong); font-size: 14px; font-weight: 680; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .multi-pc-copy small { color: var(--workspace-muted); font-size: 12px; }
  .pc-dot { width: 7px; height: 7px; flex: 0 0 auto; border-radius: 50%; background: var(--workspace-faint); }
  .pc-dot.online { background: #4fb37f; box-shadow: 0 0 0 2px rgba(79, 179, 127, .2); }
  .pc-dot.connecting { background: #6ea6d6; }
  .pc-dot.offline { background: #d28a4b; }
</style>
