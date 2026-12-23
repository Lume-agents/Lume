<script lang="ts">
  import { paintedBackdrop } from "$lib/appearance";
  import { activeLook } from "$lib/appearanceLooks";
  import type { Preferences } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import LookPreview, { type WallpaperKit } from "$lib/LookPreview.svelte";
  import LumeMascot from "$lib/LumeMascot.svelte";
  import SettingsIcon, { type SettingsIconName } from "$lib/SettingsIcon.svelte";

  /** The look in use at the top of the settings, alive, with the color mode one click away. */
  let { preferences, language, dark, wallpapers, image = "", phone = false, title, onopen, onmode }: {
    preferences: Preferences;
    language: Language;
    dark: boolean;
    wallpapers: WallpaperKit;
    image?: string;
    phone?: boolean;
    /** Instead of the look's own name. */
    title?: string;
    onopen: () => void;
    /** Without it the color mode is not offered. */
    onmode?: (dark: boolean | undefined) => void;
  } = $props();

  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);
  const look = $derived(activeLook(preferences));
  const painted = $derived(paintedBackdrop(preferences, dark));
  const bare = $derived(painted.live.scene === "none" && painted.style === "solid" && !image);
  const modes = $derived<Array<{ icon: SettingsIconName; label: string; value: boolean | undefined }>>([
    { icon: "sun", label: tr("Light", "Claro"), value: false },
    { icon: "moon", label: tr("Dark", "Escuro"), value: true },
    { icon: "auto", label: tr("Automatic", "Automático"), value: undefined },
  ]);
</script>

<div class="look-hero" class:dark>
  <LookPreview {preferences} {dark} {wallpapers} {image} frame={bare && !phone ? "window" : "none"} top moving grid={{ cols: 238, rows: 98 }} />
  {#if bare && phone}<span class="mascot"><LumeMascot status="idle" awake size={76} /></span>{/if}
  <span class="shade"></span>
  <button class="open" type="button" data-settings-page="appearance" onclick={onopen}>
    <span class="copy"><small>{tr("Appearance", "Aparência")}</small><strong>{title ?? (look ? tr(look.label, look.labelPt) : tr("Your look", "O seu visual"))}</strong></span>
    <span class="cta"><SettingsIcon name="looks" size={16} />{tr("Customize", "Personalizar")}</span>
  </button>
  {#if onmode}<div class="modes" role="radiogroup" aria-label={tr("Color mode", "Modo de cores")}>
    {#each modes as mode (mode.icon)}
      {@const on = (preferences.darkMode ?? undefined) === mode.value}
      <button class:on type="button" role="radio" aria-checked={on} aria-label={mode.label} title={mode.label} onclick={() => onmode(mode.value)}><SettingsIcon name={mode.icon} size={16} /></button>
    {/each}
  </div>{/if}
</div>

<style>
  .look-hero { --hero-ink: #14181c; --hero-veil: 255, 255, 255; position: relative; height: 176px; overflow: hidden; border-radius: 18px; color: var(--hero-ink); box-shadow: 0 0 0 1px var(--workspace-line); isolation: isolate; }
  .look-hero.dark { --hero-ink: #fff; --hero-veil: 0, 0, 0; }
  .mascot { position: absolute; inset: 0; padding: 20px 0 0 20px; background: radial-gradient(70% 90% at 16% 34%, color-mix(in srgb, var(--workspace-accent) 26%, transparent), transparent); }
  .shade { position: absolute; inset: 0; background: linear-gradient(to top, rgba(var(--hero-veil), .62), rgba(var(--hero-veil), .3) 32%, rgba(var(--hero-veil), 0) 60%); pointer-events: none; }
  .open { position: absolute; inset: 0; width: 100%; padding: 0 14px 13px 17px; display: flex; align-items: flex-end; justify-content: space-between; gap: 12px; border: 0; border-radius: inherit; color: inherit; background: transparent; font: inherit; text-align: left; cursor: pointer; }
  .copy { min-width: 0; display: grid; gap: 1px; }
  .copy small { font-size: 11.5px; font-weight: 600; opacity: .78; }
  .copy strong { overflow: hidden; font-size: 21px; font-weight: 740; letter-spacing: -.025em; line-height: 1.15; text-overflow: ellipsis; white-space: nowrap; }
  .cta, .modes { background: rgba(var(--hero-veil), .34); -webkit-backdrop-filter: blur(10px); backdrop-filter: blur(10px); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--hero-ink) 15%, transparent); }
  .cta { flex: 0 0 auto; height: 34px; padding: 0 14px 0 11px; display: inline-flex; align-items: center; gap: 7px; border-radius: 999px; font-size: 12.5px; font-weight: 680; transition: background 160ms ease; }
  .open:hover .cta { background: color-mix(in srgb, var(--workspace-accent) 44%, rgba(var(--hero-veil), .4)); }
  .modes { position: absolute; top: 11px; right: 11px; padding: 3px; display: flex; gap: 2px; border-radius: 999px; }
  .modes button { width: 28px; height: 26px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 999px; color: inherit; background: transparent; opacity: .72; cursor: pointer; transition: opacity 140ms ease, background 160ms ease; }
  .modes button:hover { opacity: 1; }
  .modes button.on { background: color-mix(in srgb, var(--hero-ink) 20%, transparent); opacity: 1; }
  button:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: -3px; }
  @media (pointer: coarse) { .modes button { width: 42px; height: 36px; } .cta { height: 40px; padding: 0 16px 0 13px; font-size: 14px; } .copy small { font-size: 13px; } .copy strong { font-size: 23px; } }
  @media (prefers-reduced-motion: reduce) { * { transition: none !important; } }
</style>
