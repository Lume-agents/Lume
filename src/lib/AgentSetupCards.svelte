<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { cubicOut } from "svelte/easing";
  import { slide } from "svelte/transition";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import CliInstallDialog from "$lib/CliInstallDialog.svelte";
  import type { AgentKind, IntegrationDiagnostic, IntegrationStatus } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import { checkCliUpdate, type CliInstallPlan, type CliUpdateCheck } from "$lib/lume";

  type Kind = IntegrationStatus["kind"] | "github";
  type Step = "missing" | "installed" | "connected" | "ready";

  let {
    language,
    integrations,
    plans,
    diagnostics = {},
    configuring = null,
    diagnosing = null,
    compact = false,
    only,
    onInstall,
    onConnect,
    onDisconnect,
    onTest,
  }: {
    language: Language;
    integrations: IntegrationStatus[];
    plans: CliInstallPlan[];
    diagnostics?: Partial<Record<IntegrationStatus["kind"], IntegrationDiagnostic>>;
    configuring?: IntegrationStatus["kind"] | null;
    diagnosing?: IntegrationStatus["kind"] | null;
    /** Tighter rows for the first-run guide. */
    compact?: boolean;
    /** Shows just the agents, or just the tools (GitHub CLI). */
    only?: "agents" | "tools";
    onInstall: (plan: CliInstallPlan) => void;
    onConnect: (integration: IntegrationStatus) => void;
    onDisconnect: (integration: IntegrationStatus) => void;
    onTest: (integration: IntegrationStatus) => void;
  } = $props();

  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);

  type Entry = {
    kind: Kind;
    label: string;
    detail: string;
    integration?: IntegrationStatus;
    plan?: CliInstallPlan;
    step: Step;
  };

  function stepOf(integration: IntegrationStatus | undefined, plan: CliInstallPlan | undefined): Step {
    const installed = integration ? integration.installed : Boolean(plan?.installed);
    if (!installed) return "missing";
    if (!integration || !integration.canConfigure) return "ready";
    return integration.configured ? "connected" : "installed";
  }

  const entries = $derived.by(() => {
    const planFor = (kind: Kind) => plans.find((plan) => plan.kind === kind);
    const agents = integrations.map((integration): Entry => ({
      kind: integration.kind,
      label: integration.label,
      detail: integration.kind === "omp"
        ? tr(
            "Optional extension for live status; Lume observes approvals but cannot approve external omp tool calls. Passive monitoring works without it.",
            "Extensão opcional para status ao vivo; o Lume observa aprovações, mas não pode aprovar chamadas externas de ferramentas do omp. O monitoramento passivo funciona sem ela.",
          )
        : integration.detail,
      integration,
      plan: planFor(integration.kind),
      step: stepOf(integration, planFor(integration.kind)),
    }));
    const github = planFor("github");
    const tools: Entry[] = github
      ? [{
          kind: "github",
          label: github.label,
          detail: tr("Powers pull request and issue previews, and commits from Lume.", "Habilita as prévias de PRs e issues e os commits pelo Lume."),
          plan: github,
          step: stepOf(undefined, github),
        }]
      : [];
    return [
      { title: "", tools: false, items: agents.filter((entry) => entry.integration?.canLaunch) },
      { title: tr("Monitoring only", "Somente monitoramento"), tools: false, items: agents.filter((entry) => !entry.integration?.canLaunch) },
      { title: only === "tools" ? "" : tr("Tools", "Ferramentas"), tools: true, items: tools },
    ].filter((group) => group.items.length && (only === undefined || (only === "tools") === group.tools));
  });

  const stepLabel = (step: Step) => ({
    missing: tr("Not installed", "Não instalado"),
    installed: tr("Installed", "Instalado"),
    connected: tr("Connected", "Conectado"),
    ready: tr("Installed", "Instalado"),
  })[step];

  const brand = (kind: Kind): AgentKind | "github" => (kind === "claude" ? "claude_code" : kind);

  let copied = $state<Kind | null>(null);
  let checking = $state<Kind | null>(null);
  let updateChecks = $state<Partial<Record<Kind, CliUpdateCheck>>>({});
  let updateErrors = $state<Partial<Record<Kind, string>>>({});
  let updatingPlan = $state<CliInstallPlan | null>(null);
  async function checkUpdate(entry: Entry) {
    if (checking) return;
    checking = entry.kind;
    updateErrors = { ...updateErrors, [entry.kind]: "" };
    updateChecks = { ...updateChecks, [entry.kind]: undefined };
    try { updateChecks = { ...updateChecks, [entry.kind]: await checkCliUpdate(entry.kind) }; }
    catch (error) { updateErrors = { ...updateErrors, [entry.kind]: String(error).replace(/^Error:\s*/, "") }; }
    finally { checking = null; }
  }
  function update(entry: Entry) {
    const npm = entry.plan?.methods.find((method) => method.id === "npm" && method.available);
    if (!entry.plan || !npm || !updateChecks[entry.kind]?.npmManaged) return;
    updatingPlan = { ...entry.plan, methods: [{ ...npm, id: "npm-update" }] };
  }
  async function copyLogin(entry: Entry) {
    if (!entry.plan) return;
    try {
      await navigator.clipboard.writeText(entry.plan.loginCommand);
      copied = entry.kind;
    } catch {
      copied = null;
    }
  }

  const canInstall = (entry: Entry) => Boolean(entry.plan && (entry.plan.methods.length || entry.plan.manualUrl));

  /** Where each agent is officially installed from, for the ones Lume cannot install itself. */
  const officialPages: Partial<Record<Kind, string>> = {
    claude: "https://docs.claude.com/en/docs/claude-code/setup",
    codex: "https://github.com/openai/codex",
    gemini: "https://github.com/google-gemini/gemini-cli",
    opencode: "https://opencode.ai",
    grok: "https://x.ai/cli",
    antigravity: "https://antigravity.google/cli",
    omp: "https://github.com/can1357/oh-my-pi",
    deepseek: "https://www.deepseek.com",
    github: "https://cli.github.com",
  };
  const pageFor = (entry: Entry) => entry.plan?.manualUrl ?? officialPages[entry.kind];

  /** What the card tells about its agent, kept out of sight until the card is opened. */
  function descriptionOf(entry: Entry): string[] {
    const hint = entry.step === "installed" && !compact && entry.plan
      ? entry.kind === "omp"
        ? tr("Connect to install Lume's optional observe-only extension. It cannot approve external omp tool calls; passive monitoring works without it.", "Conecte para instalar a extensão opcional do Lume, somente observável. Ela não pode aprovar chamadas externas de ferramentas do omp; o monitoramento passivo funciona sem ela.")
        : tr("Connect it so Lume can follow its sessions and answer permission requests.", "Conecte para o Lume acompanhar as sessões e responder pedidos de permissão.")
      : "";
    return [entry.detail, hint].filter(Boolean);
  }

  let opened = $state<Kind[]>([]);
  function toggle(kind: Kind) {
    opened = opened.includes(kind) ? opened.filter((value) => value !== kind) : [...opened, kind];
  }

  function motionDuration(duration: number) {
    return typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : duration;
  }
</script>

<div class:compact class="agent-setup">
  {#each entries as group (group.title)}
    {#if group.title}<small class="group-title">{group.title}</small>{/if}
    {#each group.items as entry (entry.kind)}
      {@const busy = entry.integration ? configuring === entry.integration.kind || diagnosing === entry.integration.kind : false}
      {@const description = descriptionOf(entry)}
      {@const open = opened.includes(entry.kind)}
      <article class="agent-card step-{entry.step}" class:open>
        <button class="agent-toggle" type="button" disabled={!description.length} aria-expanded={description.length ? open : undefined} aria-controls={`agent-description-${entry.kind}`}
          title={description.length ? (open ? tr("Hide description", "Ocultar descrição") : tr("Show description", "Mostrar descrição")) : undefined} onclick={() => toggle(entry.kind)}>
          <span class="agent-mark"><BrandIcon name={brand(entry.kind)} size={compact ? 18 : 22} /></span>
          <span class="agent-copy">
            <span class="agent-heading"><strong>{entry.label}</strong><b class="badge {entry.step}"><i aria-hidden="true"></i>{stepLabel(entry.step)}</b></span>
          </span>
          {#if description.length}<svg class="agent-chevron" viewBox="0 0 20 20" aria-hidden="true"><path d="m6 8 4 4 4-4" /></svg>{/if}
        </button>
        <span class="agent-actions">
          {#if entry.step !== "missing" && ["codex", "claude", "gemini", "opencode"].includes(entry.kind)}
            <button class="quiet icon-action" type="button" aria-label={tr("Check for updates", "Verificar atualizações")} data-tooltip={tr("Check for updates", "Verificar atualizações")} disabled={checking !== null} onclick={() => void checkUpdate(entry)}>{#if checking === entry.kind}…{:else}<LumeIcon name="refresh" size={16} />{/if}</button>
            {#if updateChecks[entry.kind]?.available && updateChecks[entry.kind]?.npmManaged && entry.plan?.methods.some((method) => method.id === "npm" && method.available)}
              <button class="primary icon-action" type="button" aria-label={tr("Update", "Atualizar")} data-tooltip={tr("Update", "Atualizar")} onclick={() => update(entry)}><LumeIcon name="download" size={16} /></button>
            {/if}
          {/if}
          {#if entry.step === "missing"}
            {#if canInstall(entry)}
              <button class="primary icon-action" class:named={compact} type="button" aria-label={tr("Install", "Instalar")} data-tooltip={compact ? undefined : tr("Install", "Instalar")} onclick={() => onInstall(entry.plan!)}><LumeIcon name="download" size={compact ? 14 : 16} />{#if compact}{tr("Install", "Instalar")}{/if}</button>
            {:else if pageFor(entry)}
              <button class="external icon-action" type="button" aria-label={tr("Open installation page", "Abrir página de instalação")} data-tooltip={tr("Open installation page", "Abrir página de instalação")} onclick={() => void openUrl(pageFor(entry)!)}>
                <LumeIcon name="external" size={16} />
              </button>
            {:else}
              <span class="unavailable">{tr("Install it yourself to use it", "Instale por conta própria para usar")}</span>
            {/if}
          {:else if entry.step === "installed" && entry.integration}
            <button class="quiet icon-action" type="button" aria-label={tr("Test", "Testar")} data-tooltip={tr("Test", "Testar")} disabled={busy || diagnosing !== null} onclick={() => onTest(entry.integration!)}>{#if diagnosing === entry.integration.kind}…{:else}<LumeIcon name="flask" size={16} />{/if}</button>
            <button class="primary icon-action" class:named={compact} type="button" aria-label={tr("Connect", "Conectar")} data-tooltip={compact ? undefined : tr("Connect", "Conectar")} disabled={busy || configuring !== null} onclick={() => onConnect(entry.integration!)}>{#if configuring === entry.integration.kind}…{:else if compact}{tr("Connect", "Conectar")}{:else}<LumeIcon name="plus" size={16} />{/if}</button>
          {:else if entry.step === "connected" && entry.integration}
            <button class="quiet icon-action" type="button" aria-label={tr("Disconnect", "Desconectar")} data-tooltip={tr("Disconnect", "Desconectar")} disabled={busy || configuring !== null} onclick={() => onDisconnect(entry.integration!)}><LumeIcon name="plug" size={16} /></button>
            <button class="primary icon-action" type="button" aria-label={tr("Test", "Testar")} data-tooltip={tr("Test", "Testar")} disabled={busy || diagnosing !== null} onclick={() => onTest(entry.integration!)}>{#if diagnosing === entry.integration.kind}…{:else}<LumeIcon name="flask" size={16} />{/if}</button>
          {:else if entry.integration}
            <button class="primary icon-action" type="button" aria-label={tr("Test", "Testar")} data-tooltip={tr("Test", "Testar")} disabled={diagnosing !== null} onclick={() => onTest(entry.integration!)}>{#if diagnosing === entry.integration.kind}…{:else}<LumeIcon name="flask" size={16} />{/if}</button>
          {:else if entry.plan}
            <button class="quiet icon-action" type="button" onclick={() => void copyLogin(entry)} aria-label={copied === entry.kind ? tr("Copied", "Copiado") : tr("Copy sign-in command", "Copiar comando de login")} data-tooltip={copied === entry.kind ? tr("Copied", "Copiado") : tr("Copy sign-in command", "Copiar comando de login")}><LumeIcon name={copied === entry.kind ? "check" : "copy"} size={16} /></button>
          {/if}
        </span>
        {#if updateChecks[entry.kind] || updateErrors[entry.kind]}
          <div class="update-result" role="status">
            {#if updateErrors[entry.kind]}{tr("Could not check for updates:", "Não foi possível verificar atualizações:")} {updateErrors[entry.kind]}
            {:else if updateChecks[entry.kind]?.available}
              {tr("Update available", "Atualização disponível")}: {updateChecks[entry.kind]?.current} → {updateChecks[entry.kind]?.latest}.
              {#if !updateChecks[entry.kind]?.npmManaged}{tr("Update using your original installation method.", "Atualize pelo método usado na instalação original.")}{/if}
            {:else}{tr("No newer npm release", "Nenhuma versão mais recente no npm")}: {updateChecks[entry.kind]?.current}.{/if}
          </div>
        {/if}
        {#if open && description.length}
          <div class="agent-description" id={`agent-description-${entry.kind}`} transition:slide={{ duration: motionDuration(170), easing: cubicOut }}>
            {#each description as line (line)}<small>{line}</small>{/each}
          </div>
        {/if}
        {#if entry.integration && diagnostics[entry.integration.kind]}
          <div class="diagnostic-list">
            {#each diagnostics[entry.integration.kind]?.checks ?? [] as item (item.id)}
              <span class="diagnostic-{item.status}"><i></i><b>{item.label}</b><small>{item.detail}</small></span>
            {/each}
          </div>
        {/if}
      </article>
    {/each}
  {/each}
</div>
{#if updatingPlan}<CliInstallDialog plan={updatingPlan} {language} mode="update" onClose={() => { updatingPlan = null; updateChecks = {}; }} />{/if}

<style>
  .agent-setup { display: grid; gap: .9em; font-size: var(--agent-setup-font, 12px); }
  .group-title { margin: .5em 2px 0; opacity: .66; font-size: max(10px, .92em); font-weight: 650; }
  .agent-card { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: .35em 1em; padding: 1em 1.1em; border: 1px solid color-mix(in srgb, currentColor 13%, transparent); border-radius: 1.1em; background: color-mix(in srgb, currentColor 4%, transparent); }
  .agent-card.step-connected { border-color: color-mix(in srgb, var(--workspace-accent, #3f9b69) 38%, transparent); }
  .compact .agent-card { padding: .7em .9em; border-radius: .9em; }
  /* The mark, the name and the chevron are one button: the description opens under it. */
  .agent-toggle { min-width: 0; padding: 0; display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 1em; border: 0; color: inherit; background: transparent; font: inherit; text-align: left; cursor: pointer; }
  .agent-toggle:disabled { cursor: default; }
  .agent-toggle:focus-visible { outline: 2px solid var(--workspace-accent, #3f9b69); outline-offset: 4px; border-radius: .6em; }
  .agent-chevron { width: 1.3em; height: 1.3em; fill: none; stroke: currentColor; stroke-width: 1.7; stroke-linecap: round; stroke-linejoin: round; opacity: .5; transition: transform 160ms ease; }
  .agent-toggle:hover:not(:disabled) .agent-chevron { opacity: .85; }
  .agent-card.open .agent-chevron { transform: rotate(180deg); }
  .agent-description { grid-column: 1 / -1; padding-left: 4.1em; display: grid; gap: .5em; }
  .compact .agent-description { padding-left: 3.5em; }
  .agent-description small { opacity: .68; font-size: max(10px, .9em); line-height: 1.45; overflow-wrap: anywhere; }
  .agent-mark { width: 3em; height: 3em; display: grid; place-items: center; border-radius: .9em; background: color-mix(in srgb, currentColor 7%, transparent); }
  .compact .agent-mark { width: 2.5em; height: 2.5em; }
  .agent-copy { min-width: 0; display: grid; gap: 2px; }
  .agent-heading { min-width: 0; display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; }
  .agent-heading strong { font-size: 1.08em; }
  .badge { display: inline-flex; align-items: center; gap: 5px; padding: .1em .65em .1em .55em; border-radius: 999px; background: color-mix(in srgb, currentColor 8%, transparent); font-size: max(10px, .8em); font-weight: 700; }
  .badge i { width: .55em; height: .55em; border-radius: 50%; background: currentColor; opacity: .45; }
  .badge.connected { color: var(--workspace-accent, #3f9b69); background: color-mix(in srgb, var(--workspace-accent, #3f9b69) 14%, transparent); }
  .badge.connected i { background: var(--workspace-accent, #3f9b69); opacity: 1; }
  .badge.installed, .badge.ready { color: #4d8cb8; background: color-mix(in srgb, #4d8cb8 13%, transparent); }
  .badge.installed i, .badge.ready i { background: #4d8cb8; opacity: 1; }
  .agent-actions { display: flex; align-items: center; justify-content: flex-end; gap: 6px; }
  .agent-actions button { min-height: 2.5em; padding: 0 1.1em; border: 1px solid color-mix(in srgb, currentColor 18%, transparent); border-radius: .8em; color: inherit; background: transparent; font: inherit; font-size: max(10px, .95em); font-weight: 650; cursor: pointer; }
  .agent-actions button.icon-action { width: 2.8em; min-height: 2.8em; padding: 0; display: inline-grid; place-items: center; }
  /* In the guide, where everything is new, the next step says its name. */
  .agent-actions button.named { width: auto; min-width: 6.4em; padding: 0 .95em; display: inline-flex; align-items: center; justify-content: center; gap: 6px; }
  .agent-actions button:focus-visible { outline: 2px solid var(--workspace-accent, #3f9b69); outline-offset: 2px; }
  .update-result { grid-column: 1 / -1; font-size: max(10px, .9em); opacity: .78; overflow-wrap: anywhere; line-height: 1.45; }
  /* Installing happens on the agent's own site: an outline button, not the accent one, with the external mark. */
  .agent-actions button.external { display: inline-flex; align-items: center; justify-content: center; gap: 6px; }
  .agent-actions button:hover:not(:disabled) { background: color-mix(in srgb, currentColor 8%, transparent); }
  .agent-actions button.primary { border-color: transparent; color: var(--workspace-on-accent); background: var(--workspace-accent, #3f9b69); }
  .agent-actions button.primary:hover:not(:disabled) { filter: brightness(1.08); background: var(--workspace-accent, #3f9b69); }
  .agent-actions button:disabled { opacity: .5; cursor: default; }
  .unavailable { max-width: 13em; opacity: .6; font-size: max(10px, .85em); line-height: 1.35; text-align: right; }
  .diagnostic-list { grid-column: 1 / -1; display: grid; gap: .3em; margin-top: .4em; padding-top: .6em; border-top: 1px solid color-mix(in srgb, currentColor 10%, transparent); font-size: max(10px, .9em); }
  .diagnostic-list span { display: flex; align-items: baseline; gap: 6px; flex-wrap: wrap; }
  .diagnostic-list i { width: 6px; height: 6px; flex: 0 0 auto; border-radius: 50%; background: #aab6b0; }
  .diagnostic-list .diagnostic-ok i { background: #3f9b69; }
  .diagnostic-list .diagnostic-warning i { background: #d0a142; }
  .diagnostic-list .diagnostic-error i, .diagnostic-list .diagnostic-failed i { background: #c0554f; }
  .diagnostic-list small { opacity: .68; }
  @media (max-width: 420px) { .agent-setup:not(.compact) .agent-card { grid-template-columns: minmax(0, 1fr); } .agent-setup:not(.compact) .agent-actions { grid-column: 1 / -1; justify-content: flex-start; } }
  @media (prefers-reduced-motion: reduce) { .agent-chevron { transition: none; } }
</style>
