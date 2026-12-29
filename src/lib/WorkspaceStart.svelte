<script lang="ts">
  import { cubicOut } from "svelte/easing";
  import { fly } from "svelte/transition";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import type { IntegrationStatus } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import EffortMascot from "$lib/EffortMascot.svelte";
  import { followMascotChoice, mascotChoice } from "$lib/mascotChoice.svelte";

  type Agent = IntegrationStatus["kind"];

  /** What the Workspace shows while no chat is open: a greeting and the agents ready to start one. */
  let { language, integrations, scenic, launching, onstart, onresume, onsetup, onpalette }: {
    language: Language;
    /** Null until they are known. */
    integrations: IntegrationStatus[] | null;
    /** The scene behind has a mascot of its own. */
    scenic: boolean;
    launching: Agent | null;
    onstart: (agent: Agent) => void;
    onresume: (agent: Agent) => void;
    onsetup: () => void;
    onpalette: () => void;
  } = $props();

  followMascotChoice();

  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);
  const agents = $derived(integrations?.filter(({ installed, canLaunch }) => installed && canLaunch) ?? []);
  const hour = new Date().getHours();
  const greeting = $derived(hour >= 5 && hour < 12 ? tr("Good morning", "Bom dia") : hour >= 12 && hour < 18 ? tr("Good afternoon", "Boa tarde") : tr("Good evening", "Boa noite"));
  const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
  const arrive = (index: number) => ({ y: still() ? 0 : 10, duration: still() ? 0 : 320, delay: still() ? 0 : index * 45, easing: cubicOut });
</script>

<div class="workspace-start">
  <div class="start-page" data-reading-area>
    <header in:fly={arrive(0)}>
      {#if !scenic}<EffortMascot tier={1} variant={mascotChoice.variant} size={76} />{/if}
      <h2>{greeting}. {tr("What shall we work on?", "No que vamos trabalhar?")}</h2>
      <p>{agents.length || !integrations
        ? tr("Pick an agent and the project folder. The chat opens here.", "Escolha um agente e a pasta do projeto. O chat abre aqui.")
        : tr("Lume works with the agents installed on this computer, and found none yet.", "O Lume trabalha com os agentes instalados neste computador e ainda não encontrou nenhum.")}</p>
    </header>
    <div class="start-agents" aria-busy={!integrations}>
      {#if !integrations}
        {#each [0, 1] as index (index)}<span class="start-agent waiting"><i class="lume-skel"></i><span class="lume-skel"></span></span>{/each}
      {:else}
        {#each agents as agent, index (agent.kind)}
          <div class="start-agent" class:busy={launching === agent.kind} in:fly={arrive(index + 1)}>
            <button class="start-new" type="button" disabled={launching !== null} onclick={() => onstart(agent.kind)}>
              <span class="mark"><BrandIcon name={agent.kind} size={22} /></span>
              <span class="copy"><strong>{agent.label}</strong><small>{launching === agent.kind ? tr("Opening…", "Abrindo…") : tr("New chat", "Novo chat")}</small></span>
            </button>
            {#if agent.kind !== "gemini"}
              <button class="start-resume" type="button" disabled={launching !== null} title={tr("Resume an earlier chat", "Retomar um chat anterior")} aria-label={tr(`Resume an earlier ${agent.label} chat`, `Retomar um chat anterior do ${agent.label}`)} onclick={() => onresume(agent.kind)}><LumeIcon name="clock" size={16} /></button>
            {/if}
          </div>
        {:else}
          <button class="start-setup" type="button" in:fly={arrive(1)} onclick={onsetup}><LumeIcon name="download" size={16} />{tr("Install an agent", "Instalar um agente")}</button>
        {/each}
      {/if}
    </div>
    <footer in:fly={arrive(agents.length + 1)}>
      <button type="button" onclick={onpalette}><kbd>Ctrl</kbd><kbd>K</kbd>{tr("finds chats, files and commands", "encontra chats, arquivos e comandos")}</button>
    </footer>
  </div>
</div>

<style>
  .workspace-start { width: 100%; height: 100%; padding: 28px 24px; display: grid; overflow-y: auto; }
  .start-page { width: min(620px, 100%); margin: auto; display: grid; justify-items: center; gap: 26px; }
  header { display: grid; justify-items: center; gap: 8px; text-align: center; }
  h2 { margin: 0; color: var(--workspace-strong); font-size: clamp(20px, 2.4vw, 28px); font-weight: 720; letter-spacing: -.032em; line-height: 1.2; text-wrap: balance; }
  p { max-width: 440px; margin: 0; color: var(--workspace-muted); font-size: 13px; line-height: 1.55; text-wrap: balance; }
  .start-agents { width: 100%; display: flex; flex-wrap: wrap; justify-content: center; gap: 10px; }
  .start-agent { position: relative; width: calc((100% - 10px) / 2); min-width: 230px; display: flex; overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 17px; background: color-mix(in srgb, var(--workspace-raised) 78%, transparent); -webkit-backdrop-filter: blur(16px); backdrop-filter: blur(16px); transition: border-color 160ms ease, background 160ms ease, transform 220ms cubic-bezier(.16, 1, .3, 1), box-shadow 220ms ease; }
  .start-agent:not(.waiting):hover { border-color: color-mix(in srgb, var(--workspace-accent) 48%, var(--workspace-line)); background: color-mix(in srgb, var(--workspace-raised) 92%, transparent); box-shadow: 0 12px 26px -14px rgba(0, 0, 0, .42); transform: translateY(-2px); }
  .start-new { min-width: 0; padding: 13px 14px; display: flex; flex: 1; align-items: center; gap: 13px; border: 0; color: inherit; background: transparent; font: inherit; text-align: left; cursor: pointer; }
  .mark { width: 42px; height: 42px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 12px; color: var(--workspace-strong); background: color-mix(in srgb, var(--workspace-strong) 7%, transparent); }
  .copy { min-width: 0; display: grid; gap: 2px; }
  .copy strong { overflow: hidden; color: var(--workspace-strong); font-size: 14px; font-weight: 680; letter-spacing: -.01em; text-overflow: ellipsis; white-space: nowrap; }
  .copy small { color: var(--workspace-muted); font-size: 12px; transition: color 160ms ease; }
  .start-new:hover small, .busy small { color: var(--workspace-accent); }
  .start-resume { width: 46px; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-left: 1px solid var(--workspace-line); color: var(--workspace-muted); background: transparent; cursor: pointer; transition: color 140ms ease, background 140ms ease; }
  .start-resume:hover { color: var(--workspace-strong); background: color-mix(in srgb, var(--workspace-strong) 6%, transparent); }
  button:disabled { cursor: default; }
  .start-agent:has(button:disabled):not(.busy) { opacity: .55; }
  .waiting { padding: 13px 14px; align-items: center; gap: 13px; }
  .waiting i { width: 42px; height: 42px; flex: 0 0 auto; border-radius: 12px; }
  .waiting span { width: 46%; height: 12px; }
  .start-setup { height: 44px; padding: 0 20px 0 16px; display: inline-flex; align-items: center; gap: 9px; border: 0; border-radius: 999px; color: var(--workspace-on-accent); background: var(--workspace-accent); font: inherit; font-size: 13.5px; font-weight: 680; cursor: pointer; transition: transform 200ms cubic-bezier(.16, 1, .3, 1); }
  .start-setup:hover { transform: translateY(-1px); }
  footer button { padding: 6px 10px; display: inline-flex; align-items: center; gap: 5px; border: 0; border-radius: 10px; color: var(--workspace-muted); background: transparent; font: inherit; font-size: 12px; cursor: pointer; transition: color 140ms ease; }
  footer button:hover { color: var(--workspace-strong); }
  kbd { min-width: 22px; padding: 3px 6px; border: 1px solid var(--workspace-line); border-bottom-width: 2px; border-radius: 7px; color: var(--workspace-strong); background: color-mix(in srgb, var(--workspace-raised) 78%, transparent); font: 650 11px/1.2 var(--lume-font-ui, system-ui, sans-serif); text-align: center; }
  kbd + kbd { margin-right: 5px; }
  button:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: -2px; }
  @media (prefers-reduced-motion: reduce) { * { transition: none !important; } }
</style>
