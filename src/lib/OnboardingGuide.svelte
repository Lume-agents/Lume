<script lang="ts">
  import { cubicOut } from "svelte/easing";
  import { fly } from "svelte/transition";
  import AgentSetupCards from "$lib/AgentSetupCards.svelte";
  import { normalizeBackdrop } from "$lib/appearance";
  import { activeLook, guideLooks, keepOwnLook, lookPatch, type AppearanceLook } from "$lib/appearanceLooks";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import { normalizeComposerTriggers } from "$lib/composerTriggers";
  import type { GitEventInfo } from "$lib/gitEvents";
  import GitEventChips from "$lib/GitEventChips.svelte";
  import type { IntegrationDiagnostic, IntegrationStatus, Preferences } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import LookPreview, { type WallpaperKit } from "$lib/LookPreview.svelte";
  import type { CliInstallPlan } from "$lib/lume";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import SettingsIcon, { type SettingsIconName } from "$lib/SettingsIcon.svelte";

  let {
    preferences,
    dark,
    wallpapers,
    integrations,
    plans,
    diagnostics = {},
    configuring = null,
    diagnosing = null,
    onPatch,
    onInstall,
    onConnect,
    onDisconnect,
    onTest,
    onFinish,
  }: {
    preferences: Preferences;
    dark: boolean;
    wallpapers: WallpaperKit;
    integrations: IntegrationStatus[];
    plans: CliInstallPlan[];
    diagnostics?: Partial<Record<IntegrationStatus["kind"], IntegrationDiagnostic>>;
    configuring?: IntegrationStatus["kind"] | null;
    diagnosing?: IntegrationStatus["kind"] | null;
    /** A look or a color mode was chosen; the guide wears it at once. */
    onPatch: (patch: Partial<Preferences>) => void | Promise<void>;
    onInstall: (plan: CliInstallPlan) => void;
    onConnect: (integration: IntegrationStatus) => void;
    onDisconnect: (integration: IntegrationStatus) => void;
    onTest: (integration: IntegrationStatus) => void;
    /** The guide ends here, finished or skipped. */
    onFinish: () => void | Promise<void>;
  } = $props();

  const language = $derived<Language>(preferences.language);
  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);
  const triggers = $derived(normalizeComposerTriggers(preferences.composerTriggers));
  const steps = ["welcome", "look", "agents", "github", "ready"] as const;
  let index = $state(0);
  let forward = $state(true);
  let finishing = $state(false);
  const step = $derived(steps[index]);
  const connected = $derived(integrations.filter((integration) => integration.configured));
  const installedCount = $derived(integrations.filter((integration) => integration.installed).length);
  const title = $derived({
    welcome: tr("Welcome to Lume", "Boas-vindas ao Lume"),
    look: tr("Pick a look", "Escolha um visual"),
    agents: tr("Set up your agents", "Configure seus agentes"),
    github: "GitHub CLI",
    ready: tr("You're all set", "Tudo pronto"),
  }[step]);

  // The first and the last step open with Lume at its desk, in the colors in use, unless there is a scene already.
  const backdrop = $derived(normalizeBackdrop(preferences.backdrop));
  const art = $derived(backdrop.live.scene === "none" ? { ...preferences, backdrop: { ...backdrop, glow: 45, live: { ...backdrop.live, scene: "studio" as const } } } : preferences);

  const modes = $derived<Array<{ icon: SettingsIconName; label: string; value: boolean | undefined }>>([
    { icon: "sun", label: tr("Light", "Claro"), value: false },
    { icon: "moon", label: tr("Dark", "Escuro"), value: true },
    { icon: "auto", label: tr("Automatic", "Automático"), value: undefined },
  ]);
  const current = $derived(activeLook(preferences));
  let pointed = $state("");
  // The pictures are drawn one after the other, so the step opens smoothly.
  let drawn = $state(0);
  $effect(() => {
    if (step !== "look") { drawn = 0; return; }
    const timer = setInterval(() => { drawn += 1; if (drawn > guideLooks.length) clearInterval(timer); }, 40);
    return () => clearInterval(timer);
  });
  function chooseLook(look: AppearanceLook) {
    // What the user put together before opening the guide again stays among the looks in Appearance.
    keepOwnLook(preferences);
    void onPatch(lookPatch(look, preferences));
  }

  // What a pull request looks like in the chat, for whoever wonders what the GitHub CLI is for.
  const example: GitEventInfo = { tool: "gh", operations: ["pull-request"], operation: "pull-request", fromBranch: "pix", branch: "main", stats: { files: 6, added: 182, removed: 40 }, flags: [], result: "ok", command: "", output: "" };

  const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
  function go(to: number) {
    forward = to > index;
    index = to;
  }
  async function finish() {
    if (finishing) return;
    finishing = true;
    try { await onFinish(); }
    finally { finishing = false; }
  }
</script>

{#snippet points(items: Array<{ icon: SettingsIconName; title: string; text: string }>)}
  <ul class="points">
    {#each items as item (item.icon)}
      <li><span class="tile"><SettingsIcon name={item.icon} size={19} /></span><span class="words"><b>{item.title}</b><span>{item.text}</span></span></li>
    {/each}
  </ul>
{/snippet}

<div class="onboarding" class:pictured={step === "welcome" || step === "ready"} role="dialog" aria-modal="true" aria-labelledby="onboarding-title">
  {#if step === "welcome" || step === "ready"}
    <div class="art" aria-hidden="true"><LookPreview preferences={art} {dark} {wallpapers} frame="none" moving grid={{ cols: 196, rows: 102 }} /></div>
  {/if}
  <header>
    <span class="mark"><BrandIcon name="lume" size={26} /></span>
    <span class="dots" role="img" aria-label={tr(`Step ${index + 1} of ${steps.length}`, `Passo ${index + 1} de ${steps.length}`)}>{#each steps as name, position (name)}<i class:done={position < index} class:now={position === index}></i>{/each}</span>
  </header>

  {#key step}
    <div class="body" in:fly={{ x: still() ? 0 : forward ? 22 : -22, duration: still() ? 0 : 260, easing: cubicOut }}>
      <h2 id="onboarding-title">{title}</h2>
      {#if step === "welcome"}
        <p class="lead">{tr("Lume keeps an eye on every AI coding agent on your computer, so you always know who is working, who is waiting and who needs you.", "O Lume acompanha todos os agentes de IA do seu computador, para você saber quem está trabalhando, quem está esperando e quem precisa de você.")}</p>
        {@render points([
          { icon: "agents", title: tr("See every session", "Veja todas as sessões"), text: tr("Claude Code, Codex, Antigravity, OpenCode and more, in one place.", "Claude Code, Codex, Antigravity, OpenCode e mais, em um só lugar.") },
          { icon: "companions", title: tr("Answer without switching windows", "Responda sem trocar de janela"), text: tr("Approve permissions, reply to questions and send prompts from Lume.", "Aprove permissões, responda perguntas e envie prompts pelo Lume.") },
          { icon: "shield", title: tr("Everything stays on your computer", "Tudo fica no seu computador"), text: tr("No account and no telemetry. Access from outside your network is off until you turn it on.", "Sem conta e sem telemetria. O acesso de fora da sua rede só existe se você ligar.") },
        ])}
      {:else if step === "look"}
        <p class="lead">{tr("Lume wears it right away. There are more looks in Settings → Appearance, and you can change it whenever you like.", "O Lume muda na hora. Em Ajustes → Aparência há outros visuais, e dá para trocar quando quiser.")}</p>
        <div class="modes" role="radiogroup" aria-label={tr("Color mode", "Modo de cores")}>
          {#each modes as mode (mode.icon)}
            {@const on = (preferences.darkMode ?? undefined) === mode.value}
            <button class:on type="button" role="radio" aria-checked={on} onclick={() => void onPatch({ darkMode: mode.value })}><SettingsIcon name={mode.icon} size={15} />{mode.label}</button>
          {/each}
        </div>
        <div class="looks">
          {#each guideLooks as look, position (look.id)}
            {@const on = current?.id === look.id}
            <button class="look" class:on type="button" aria-pressed={on} onpointerenter={() => (pointed = look.id)} onpointerleave={() => (pointed = "")} onclick={() => chooseLook(look)}>
              <span class="picture">{#if position < drawn}<LookPreview preferences={{ ...preferences, ...lookPatch(look, preferences) }} {dark} {wallpapers} moving={on || pointed === look.id} />{/if}</span>
              <span class="name">{tr(look.label, look.labelPt)}{#if on}<i><LumeIcon name="check" size={10} /></i>{/if}</span>
            </button>
          {/each}
        </div>
      {:else if step === "agents"}
        <p class="lead">{tr("Install the CLIs you want to use, then connect them so Lume can follow their sessions. You can do this later in Settings.", "Instale as CLIs que quer usar e conecte-as para o Lume acompanhar as sessões. Você pode fazer isso depois nos ajustes.")}</p>
        <AgentSetupCards {language} {integrations} {plans} {diagnostics} {configuring} {diagnosing} only="agents" compact {onInstall} {onConnect} {onDisconnect} {onTest} />
      {:else if step === "github"}
        <p class="lead">{tr("Optional. With the GitHub CLI, Lume shows previews of pull requests and issues in the chat and can commit your changes.", "Opcional. Com o GitHub CLI, o Lume mostra prévias de pull requests e issues no chat e consegue commitar suas mudanças.")}</p>
        <div class="example" aria-hidden="true">
          <span class="tile"><LumeIcon name="pull-request" size={17} /></span>
          <span class="words"><b>{tr("Pay with Pix at checkout", "Pagar com Pix no checkout")}</b><span>ana/loja #128</span><GitEventChips info={example} {language} /></span>
        </div>
        <AgentSetupCards {language} {integrations} {plans} {diagnostics} only="tools" compact {onInstall} {onConnect} {onDisconnect} {onTest} />
      {:else}
        <p class="lead">
          {#if connected.length}
            {tr(`${connected.length} agent${connected.length === 1 ? "" : "s"} connected.`, `${connected.length} agente${connected.length === 1 ? "" : "s"} conectado${connected.length === 1 ? "" : "s"}.`)}
          {:else if installedCount}
            {tr("You have agents installed but none connected yet. Connect them in Settings → Agents.", "Você tem agentes instalados, mas nenhum conectado ainda. Conecte em Ajustes → Agentes.")}
          {:else}
            {tr("No agent yet. Install one in Settings → Agents whenever you like.", "Nenhum agente ainda. Instale um em Ajustes → Agentes quando quiser.")}
          {/if}
        </p>
        {@render points([
          { icon: "interface", title: tr("Open the panel", "Abra o painel"), text: tr("Click the capsule; drag it anywhere you like.", "Clique na cápsula; arraste para onde quiser.") },
          { icon: "agents", title: tr("Chat with your agents", "Converse com seus agentes"), text: tr(`Side by side, in the Workspace. Type ${triggers.files} for files, ${triggers.chats} for other chats and ${triggers.commands} for commands.`, `Lado a lado, no Workspace. Digite ${triggers.files} para arquivos, ${triggers.chats} para outros chats e ${triggers.commands} para comandos.`) },
          { icon: "mobile", title: tr("Use it from your phone", "Use pelo celular"), text: tr("Pair it in Settings → Mobile access.", "Pareie em Ajustes → Acesso mobile.") },
          { icon: "preferences", title: tr("Come back anytime", "Volte quando quiser"), text: tr("This guide stays in Settings → Agents.", "Este guia fica em Ajustes → Agentes.") },
        ])}
      {/if}
    </div>
  {/key}

  <footer>
    {#if index > 0}
      <button class="quiet" type="button" onclick={() => go(index - 1)}>{tr("Back", "Voltar")}</button>
    {:else}
      <button class="quiet" type="button" disabled={finishing} onclick={() => void finish()}>{tr("Skip guide", "Pular guia")}</button>
    {/if}
    {#if step === "ready"}
      <button class="primary" type="button" disabled={finishing} onclick={() => void finish()}>{tr("Start using Lume", "Começar a usar o Lume")}</button>
    {:else}
      <button class="primary" type="button" onclick={() => go(index + 1)}>{index === 0 ? tr("Get started", "Começar") : step === "github" ? tr("Continue", "Continuar") : tr("Next", "Próximo")}</button>
    {/if}
  </footer>
</div>

<style>
  /* It wears the look in use, from the Orb around it, so a look chosen here is seen on the guide itself. */
  .onboarding { --agent-setup-font: 11.5px; position: absolute; z-index: 45; inset: 0; display: flex; flex-direction: column; overflow: hidden; border-radius: inherit; color: var(--orb-ink); }
  .art { position: absolute; inset: 0 0 auto; height: 204px; overflow: hidden; -webkit-mask-image: linear-gradient(#000 58%, transparent 96%); mask-image: linear-gradient(#000 58%, transparent 96%); }
  header { position: relative; padding: 14px 13px 0 14px; display: flex; align-items: center; justify-content: space-between; }
  .mark { width: 34px; height: 34px; display: grid; place-items: center; }
  .dots { padding: 6px 7px; display: flex; gap: 5px; border-radius: 999px; }
  .pictured .dots { background: color-mix(in srgb, var(--orb-panel) 74%, transparent); }
  .dots i { width: 6px; height: 6px; border-radius: 999px; background: var(--orb-track); transition: width 260ms cubic-bezier(.16, 1, .3, 1), background 200ms ease; }
  .dots i.done { background: color-mix(in srgb, var(--orb-accent) 58%, transparent); }
  .dots i.now { width: 20px; background: var(--orb-accent); }
  .body { position: relative; min-height: 0; flex: 1; padding: 10px 16px 14px; display: flex; flex-direction: column; gap: 11px; overflow-y: auto; overscroll-behavior: contain; scrollbar-width: thin; scrollbar-color: var(--orb-scroll) transparent; }
  /* The words start where the picture fades. */
  .pictured .body { padding-top: 116px; }
  h2 { margin: 0 2px; color: var(--orb-strong); font-size: 21px; font-weight: 750; letter-spacing: -.03em; line-height: 1.15; }
  .lead { margin: -4px 2px 2px; color: var(--orb-muted); font-size: 12px; line-height: 1.5; }
  .points { margin: 0; padding: 0; display: grid; list-style: none; }
  .points li { padding: 9px 2px; display: flex; align-items: flex-start; gap: 11px; }
  .points li + li { border-top: 1px solid var(--orb-line); }
  .tile { width: 33px; height: 33px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 10px; color: var(--orb-accent); background: color-mix(in srgb, var(--orb-accent) 15%, transparent); }
  .words { min-width: 0; display: grid; gap: 1px; }
  .words b { color: var(--orb-strong); font-size: 12.5px; font-weight: 700; }
  .words > span { color: var(--orb-muted); font-size: 11.5px; line-height: 1.42; }

  .modes { padding: 3px; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 3px; border-radius: 11px; background: var(--orb-soft); }
  .modes button { height: 29px; padding: 0 6px; display: inline-flex; align-items: center; justify-content: center; gap: 6px; border: 0; border-radius: 8px; color: var(--orb-muted); background: transparent; font: inherit; font-size: 11.5px; font-weight: 650; cursor: pointer; transition: color 140ms ease, background 160ms ease; }
  .modes button:hover { color: var(--orb-strong); }
  .modes button.on { color: var(--orb-strong); background: color-mix(in srgb, var(--orb-accent) 20%, var(--orb-raised)); }
  .looks { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 13px 11px; }
  .look { min-width: 0; padding: 0; display: grid; gap: 5px; border: 0; color: var(--orb-muted); background: transparent; font: inherit; text-align: left; cursor: pointer; transition: color 140ms ease; }
  .look:hover, .look.on { color: var(--orb-strong); }
  .picture { position: relative; display: block; aspect-ratio: 190 / 107; overflow: hidden; border-radius: 10px; background: var(--orb-soft); box-shadow: 0 0 0 1px var(--orb-line); transition: box-shadow 160ms ease, transform 220ms cubic-bezier(.16, 1, .3, 1); }
  .look:hover .picture { transform: translateY(-1.5px); }
  .look.on .picture { box-shadow: 0 0 0 2px var(--orb-panel), 0 0 0 4px var(--orb-accent); }
  .name { min-width: 0; padding-left: 1px; display: flex; align-items: center; gap: 5px; font-size: 11.5px; font-weight: 650; line-height: 1.25; }
  .name i { width: 14px; height: 14px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 50%; color: var(--orb-on-accent); background: var(--orb-accent); }

  .example { --workspace-line: var(--orb-line); --workspace-muted: var(--orb-muted); --workspace-strong: var(--orb-strong); --workspace-faint: var(--orb-faint); padding: 12px; display: flex; align-items: flex-start; gap: 11px; border: 1px solid var(--orb-line); border-radius: 14px; background: color-mix(in srgb, var(--orb-raised) 60%, transparent); }
  .example .words { gap: 2px; }
  .example .words :global(.git-chips) { margin-top: 6px; }

  footer { position: relative; padding: 10px 14px 13px; display: flex; align-items: center; justify-content: space-between; gap: 8px; border-top: 1px solid var(--orb-line); }
  footer button { height: 36px; padding: 0 17px; border: 0; border-radius: 11px; font: inherit; font-size: 12.5px; font-weight: 700; cursor: pointer; transition: background 150ms ease, color 150ms ease, filter 150ms ease, transform 160ms cubic-bezier(.16, 1, .3, 1); }
  footer button:active { transform: scale(.98); }
  footer .quiet { margin-left: -5px; padding: 0 11px; color: var(--orb-muted); background: transparent; }
  footer .quiet:hover { color: var(--orb-strong); background: var(--orb-hover); }
  .primary { color: var(--orb-on-accent); background: var(--orb-accent); }
  .primary:hover { filter: brightness(1.07); }
  footer button:disabled { opacity: .55; cursor: default; }
  button:focus-visible { outline: 2px solid var(--orb-accent); outline-offset: 2px; }
  @media (prefers-reduced-motion: reduce) { * { transition: none !important; } }
</style>
