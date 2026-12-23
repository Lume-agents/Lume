<script lang="ts">
  import AppearanceSettings from "$lib/AppearanceSettings.svelte";
  import type { AppearanceTab } from "$lib/appearanceTabs";
  import FontSettings from "$lib/FontSettings.svelte";
  import LiveWallpaper from "$lib/LiveWallpaper.svelte";
  import LiveWallpaperPicker from "$lib/LiveWallpaperPicker.svelte";
  import SettingsIcon from "$lib/SettingsIcon.svelte";
  import type { MobileClient } from "./client.svelte";

  /** The phone's look. The scene behind the options is the one in use, so every change is seen where it goes. */
  let { client, onClose }: { client: MobileClient; onClose: () => void } = $props();

  const wallpapers = { Picture: LiveWallpaper, Scenes: LiveWallpaperPicker };
  const following = $derived(client.appearance.followDesktop);
  let tab = $state<AppearanceTab>("looks");
</script>

<section class="appearance-screen">
  <header class="top">
    <button class="back" type="button" aria-label={client.tr("Back", "Voltar")} onclick={onClose}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="m14.5 6-6 6 6 6" /></svg></button>
    <strong>{client.tr("Appearance", "Aparência")}</strong>
  </header>
  <div class="scroll">
    <button class="follow" type="button" role="switch" aria-checked={following} onclick={() => client.setAppearance({ followDesktop: !following })}>
      <span class="tile"><SettingsIcon name="remote" size={20} /></span>
      <span class="copy"><strong>{client.tr("Same as the computer", "Igual ao computador")}</strong><small>{following
        ? client.tr("Turn it off to give the phone a look of its own", "Desligue para dar ao celular um visual só dele")
        : client.tr("Wear the look chosen in Lume on the desktop", "Usar o visual escolhido no Lume do computador")}</small></span>
      <i class:on={following} class="switch"></i>
    </button>
    {#if !following}
      <AppearanceSettings preferences={client.appearancePreferences} language={client.language} dark={client.dark} {wallpapers} phone preview={false} bind:tab onpatch={(patch) => client.patchAppearancePreferences(patch)}>
        {#snippet typography()}<FontSettings preferences={client.appearancePreferences} language={client.language} onpatch={(patch) => client.patchAppearancePreferences(patch)} />{/snippet}
      </AppearanceSettings>
    {/if}
  </div>
</section>

<style>
  .appearance-screen { height: 100%; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); }
  .top { padding: calc(var(--safe-top) + 8px) 12px 8px 6px; display: flex; align-items: center; gap: 6px; }
  .top strong { min-width: 0; flex: 1; color: var(--workspace-strong); font-size: 20px; font-weight: 760; letter-spacing: -.02em; }
  .back { width: 40px; height: 40px; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 12px; color: var(--workspace-strong); background: transparent; }
  .back svg { width: 24px; height: 24px; fill: none; stroke: currentColor; stroke-width: 2.2; stroke-linecap: round; stroke-linejoin: round; }
  .scroll { min-height: 0; padding: 4px 16px calc(var(--safe-bottom) + 34px); display: grid; align-content: start; gap: 16px; overflow-x: hidden; overflow-y: auto; overscroll-behavior: contain; }
  .follow { width: 100%; min-height: 62px; padding: 11px 14px; display: flex; align-items: center; gap: 12px; border: 1px solid var(--workspace-line); border-radius: 18px; color: var(--workspace-strong); background: var(--mobile-card); text-align: left; }
  .tile { width: 36px; height: 36px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 11px; color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .copy { min-width: 0; flex: 1; display: grid; gap: 2px; }
  .copy strong { font-size: 15px; font-weight: 680; }
  .copy small { color: var(--workspace-muted); font-size: 12.5px; line-height: 1.35; }
  .switch { position: relative; width: 48px; height: 28px; flex: 0 0 auto; border-radius: 999px; background: color-mix(in srgb, var(--workspace-muted) 35%, transparent); transition: background 220ms var(--ease-ios); }
  .switch::after { position: absolute; top: 3px; left: 3px; width: 22px; height: 22px; border-radius: 50%; background: #fff; box-shadow: 0 1px 4px rgba(0, 0, 0, .28); content: ""; transition: transform 240ms var(--ease-spring); }
  .switch.on { background: var(--workspace-accent); }
  .switch.on::after { transform: translateX(20px); }
  @media (prefers-reduced-motion: reduce) { .switch, .switch::after { transition: none; } }
</style>
