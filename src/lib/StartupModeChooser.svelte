<script lang="ts">
  import { normalizeBackdrop } from "$lib/appearance";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import type { Preferences } from "$lib/domain";
  import LookPreview, { type WallpaperKit } from "$lib/LookPreview.svelte";

  type StartupMode = "orb" | "workspace";

  /** The Orb or the Workspace, each shown in the look in use. */
  let { preferences, dark, wallpapers, onChoose }: {
    preferences: Preferences;
    dark: boolean;
    wallpapers: WallpaperKit;
    onChoose: (mode: StartupMode, remember: boolean) => void | Promise<void>;
  } = $props();

  let remember = $state(false);
  let choosing = $state<StartupMode | null>(null);

  const tr = (english: string, portuguese: string) => (preferences.language === "pt-BR" ? portuguese : english);
  // The Orb floats over other windows, so its picture needs something behind it.
  const backdrop = $derived(normalizeBackdrop(preferences.backdrop));
  const desk = $derived({ ...preferences, backdrop: { ...backdrop, glow: Math.max(backdrop.glow, 55) } });
  const modes = $derived<Array<{ id: StartupMode; name: string; hint: string }>>([
    { id: "orb", name: "Orb", hint: tr("Quiet monitoring, always close by", "Monitoramento discreto, sempre por perto") },
    { id: "workspace", name: "Workspace", hint: tr("Multiple agents in one focused view", "Vários agentes em uma visão focada") },
  ]);

  async function choose(mode: StartupMode) {
    if (choosing) return;
    choosing = mode;
    try { await onChoose(mode, remember); }
    finally { choosing = null; }
  }
</script>

<div class="startup-mode-chooser" role="dialog" aria-modal="true" aria-labelledby="startup-title">
  <header>
    <span class="chooser-mark"><BrandIcon name="lume" size={26} /></span>
    <strong id="startup-title">{tr("How should Lume open?", "Como o Lume deve abrir?")}</strong>
  </header>

  <div class="mode-options">
    {#each modes as mode (mode.id)}
      <button class="mode-option" class:chosen={choosing === mode.id} disabled={choosing !== null} type="button" onclick={() => void choose(mode.id)}>
        <span class="mode-preview" aria-hidden="true">
          {#if mode.id === "orb"}
            <LookPreview preferences={desk} {dark} {wallpapers} frame="none" grid={{ cols: 116, rows: 78 }} />
            <span class="orb-compact"><BrandIcon name="lume" size={15} /></span>
            <span class="orb-expanded"><i></i><b></b><em></em><em></em></span>
            <span class="demo-cursor"><svg viewBox="0 0 22 28"><path d="M3 2.5v20.2l5.1-5.1 4 8.1 3.8-1.9-4-8 7.1-.6L3 2.5Z" /></svg><i></i></span>
          {:else}
            <LookPreview {preferences} {dark} {wallpapers} moving />
          {/if}
        </span>
        <span class="mode-copy"><strong>{choosing === mode.id ? tr("Opening…", "Abrindo…") : mode.name}</strong><small>{mode.hint}</small></span>
      </button>
    {/each}
  </div>

  <label class="remember-choice">
    <input type="checkbox" bind:checked={remember} />
    <span aria-hidden="true"><i></i></span>
    <b>{tr("Use my choice as the default", "Usar minha escolha como padrão")}</b>
  </label>
</div>

<style>
  /* Its colors come from the Orb around it, so it wears the look in use. */
  .startup-mode-chooser { position: absolute; z-index: 45; inset: 0; padding: 14px 16px 13px; display: flex; flex-direction: column; gap: 13px; overflow: hidden; border-radius: inherit; color: var(--orb-ink); }
  header { display: flex; align-items: center; gap: 9px; }
  .chooser-mark { width: 34px; height: 34px; display: grid; place-items: center; flex: 0 0 auto; }
  header strong { color: var(--orb-strong); font-size: 17px; font-weight: 750; letter-spacing: -.025em; }
  .mode-options { min-height: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 11px; flex: 1; }
  .mode-option { min-width: 0; padding: 0; display: grid; grid-template-rows: auto 1fr; overflow: hidden; border: 1px solid var(--orb-line); border-radius: 16px; color: inherit; background: color-mix(in srgb, var(--orb-raised) 76%, transparent); font: inherit; text-align: left; cursor: pointer; transition: border-color 160ms ease, box-shadow 220ms ease, transform 240ms cubic-bezier(.16, 1, .3, 1); }
  .mode-option:hover, .mode-option:focus-visible, .mode-option.chosen { border-color: color-mix(in srgb, var(--orb-accent) 62%, transparent); outline: 0; box-shadow: 0 0 0 3px color-mix(in srgb, var(--orb-accent) 16%, transparent); }
  .mode-option:hover { transform: translateY(-2px); }
  .mode-option:active { transform: scale(.99); }
  .mode-option:disabled { cursor: wait; }
  .mode-option:disabled:not(.chosen) { opacity: .55; }
  .mode-preview { position: relative; aspect-ratio: 190 / 107; overflow: hidden; border-bottom: 1px solid var(--orb-line); }
  .mode-copy { padding: 10px 12px 12px; display: grid; align-content: start; gap: 2px; }
  .mode-copy strong { color: var(--orb-strong); font-size: 13.5px; font-weight: 720; }
  .mode-copy small { color: var(--orb-muted); font-size: 11.5px; line-height: 1.4; }

  .orb-compact, .orb-expanded { position: absolute; top: 50%; left: 50%; border: 1px solid var(--orb-line); background: color-mix(in srgb, var(--orb-raised) 94%, transparent); box-shadow: 0 8px 22px rgba(0, 0, 0, .22); }
  .orb-compact { width: 46px; height: 29px; display: grid; place-items: center; border-radius: 16px; transform: translate(-50%, -50%); animation: orb-compact-cycle 4.8s cubic-bezier(.16, 1, .3, 1) infinite; }
  .orb-expanded { width: 104px; height: 76px; padding: 9px; display: grid; grid-template-columns: 22px 1fr; grid-template-rows: 15px repeat(2, 1fr); gap: 5px; border-radius: 13px; clip-path: inset(32% 28% round 16px); opacity: 0; transform: translate(-50%, -50%); animation: orb-panel-cycle 4.8s cubic-bezier(.16, 1, .3, 1) infinite; }
  .orb-expanded i { grid-row: 1 / -1; border-radius: 7px; background: color-mix(in srgb, var(--orb-accent) 34%, transparent); }
  .orb-expanded b { border-radius: 5px; background: color-mix(in srgb, var(--orb-ink) 34%, transparent); }
  .orb-expanded em { border-radius: 5px; background: color-mix(in srgb, var(--orb-ink) 14%, transparent); }
  .demo-cursor { position: absolute; top: calc(50% + 42px); left: calc(50% + 58px); width: 18px; height: 23px; filter: drop-shadow(0 1px 1px rgba(0, 0, 0, .3)); animation: cursor-open-orb 4.8s cubic-bezier(.16, 1, .3, 1) infinite; }
  .demo-cursor svg { width: 18px; height: 23px; display: block; overflow: visible; }
  .demo-cursor path { fill: #fff; stroke: #1a1d1f; stroke-width: 1.55; stroke-linejoin: round; }
  .demo-cursor i { position: absolute; top: -4px; left: -4px; width: 9px; height: 9px; border: 1.5px solid var(--orb-accent); border-radius: 50%; opacity: 0; animation: cursor-click-ring 4.8s ease-out infinite; }

  .remember-choice { min-height: 30px; padding: 0 2px; display: flex; align-items: center; gap: 10px; color: var(--orb-ink); cursor: pointer; }
  .remember-choice input { position: absolute; opacity: 0; pointer-events: none; }
  .remember-choice > span { width: 34px; height: 20px; padding: 2px; flex: 0 0 auto; border-radius: 999px; background: var(--orb-track); transition: background 160ms ease; }
  .remember-choice i { width: 16px; height: 16px; display: block; border-radius: 50%; background: #fff; box-shadow: 0 1px 3px rgba(0, 0, 0, .24); transition: transform 200ms cubic-bezier(.16, 1, .3, 1); }
  .remember-choice input:checked + span { background: var(--orb-accent); }
  .remember-choice input:checked + span i { transform: translateX(14px); }
  .remember-choice input:focus-visible + span { outline: 2px solid var(--orb-accent); outline-offset: 2px; }
  .remember-choice b { font-size: 12px; font-weight: 620; }

  @keyframes cursor-open-orb { 0%, 10% { opacity: 0; transform: translate(8px, 8px); } 22%, 30% { opacity: 1; transform: translate(-58px, -42px); } 33% { transform: translate(-58px, -42px) scale(.9); } 39%, 62% { opacity: 1; transform: translate(-58px, -42px); } 76%, 100% { opacity: 0; transform: translate(-34px, -24px); } }
  @keyframes cursor-click-ring { 0%, 30% { opacity: 0; transform: scale(.3); } 34% { opacity: 1; } 45%, 100% { opacity: 0; transform: scale(2.4); } }
  @keyframes orb-compact-cycle { 0%, 31% { opacity: 1; transform: translate(-50%, -50%) scale(1); } 38%, 78% { opacity: 0; transform: translate(-50%, -50%) scale(.86); } 88%, 100% { opacity: 1; transform: translate(-50%, -50%) scale(1); } }
  @keyframes orb-panel-cycle { 0%, 30% { clip-path: inset(32% 28% round 16px); opacity: 0; } 43%, 76% { clip-path: inset(0 round 14px); opacity: 1; } 86%, 100% { clip-path: inset(32% 28% round 16px); opacity: 0; } }

  @media (prefers-reduced-motion: reduce) {
    * { transition: none !important; }
    .orb-compact, .orb-expanded, .demo-cursor, .demo-cursor i { animation: none; }
    .orb-compact, .demo-cursor { display: none; }
    .orb-expanded { clip-path: inset(0 round 14px); opacity: 1; }
  }
</style>
