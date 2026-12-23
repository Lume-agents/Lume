<script lang="ts">
  import type { LiveWallpaper as LiveWallpaperSettings } from "$lib/domain";
  import type { MascotVariant } from "$lib/effortMood";
  import type { Language } from "$lib/i18n";
  import LiveWallpaper from "$lib/LiveWallpaper.svelte";
  import { wallpaperScenes } from "$lib/liveWallpaper/catalog";
  import { weakestWallpaper } from "$lib/liveWallpaper/settings";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import SettingSlider from "$lib/SettingSlider.svelte";

  /** What is painted behind the Workspace: a live scene, the user's own picture or nothing. It uses the `--ap-*` colors and rows of the appearance settings. */
  let { settings, language, mascot, backdrop, background, look, image, onchange }: {
    settings: LiveWallpaperSettings;
    language: Language;
    mascot: MascotVariant;
    /** The colors behind the picture, and the same backdrop as CSS. */
    backdrop: string[];
    background: string;
    look: string;
    /** The user's own picture, where the window offers one. `show` picks it, asking for a file when there is none yet. */
    image?: { url: string; shown: boolean; show: () => void; hide: () => void };
    /** `save` is false while a slider is being dragged. */
    onchange: (change: Partial<LiveWallpaperSettings>, save?: boolean) => void;
  } = $props();

  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);
  const current = $derived(wallpaperScenes.find(({ id }) => id === settings.scene));
  const pictured = $derived(!current && Boolean(image?.shown && image.url));

  // Only the chosen scene and the one under the pointer move.
  let pointed = $state("");
  // The scenes are drawn one after the other, so opening this page stays smooth.
  let ready = $state(0);
  $effect(() => {
    const timer = setInterval(() => { ready += 1; if (ready >= wallpaperScenes.length) clearInterval(timer); }, 45);
    return () => clearInterval(timer);
  });
  const switches = $derived<Array<{ key: "motion" | "themed" | "reactive"; label: string; hint: string }>>([
    { key: "motion", label: tr("Movement", "Movimento"), hint: tr("Slow and small; off keeps a still picture", "Lento e discreto; desligado, a imagem fica parada") },
    { key: "themed", label: tr("Theme colors", "Cores do tema"), hint: tr("Lights and details in the accent color", "Luzes e detalhes na cor de destaque") },
    { key: "reactive", label: tr("Follow the agents", "Acompanhar os agentes"), hint: current ? tr(current.hint, current.hintPt) : "" },
  ]);
</script>

<div class="lw-scenes" role="radiogroup" aria-label={tr("Scene", "Cenário")}>
  {#each wallpaperScenes as scene, index (scene.id)}
    <button class:on={settings.scene === scene.id} type="button" role="radio" aria-checked={settings.scene === scene.id} title={tr(scene.hint, scene.hintPt)}
      onpointerenter={() => (pointed = scene.id)} onpointerleave={() => (pointed = "")} onclick={() => onchange({ scene: scene.id })}>
      <i style:background>
        {#if index < ready}
          <LiveWallpaper settings={{ ...settings, scene: scene.id, strength: 100, reactive: true, motion: settings.motion && (pointed === scene.id || settings.scene === scene.id) }}
            {mascot} {backdrop} {look} agents={2} grid={{ cols: 190, rows: 114, size: 1 }} ink="var(--ap-text)" accent="var(--ap-accent)" />
        {/if}
      </i>{tr(scene.label, scene.labelPt)}
    </button>
  {/each}
  {#if image}
    <button class:on={pictured} type="button" role="radio" aria-checked={pictured} onclick={() => image.show()}>
      <i class="own" class:empty={!image.url} style:background-image={image.url ? `url("${image.url}")` : undefined}>{#if !image.url}<LumeIcon name="image" size={18} />{/if}</i>{tr("Your image", "Sua imagem")}
    </button>
  {/if}
  <button class:on={!current && !pictured} type="button" role="radio" aria-checked={!current && !pictured} onclick={() => { image?.hide(); if (current) onchange({ scene: "none" }); }}>
    <i class="none" style:background></i>{tr("None", "Nenhum")}
  </button>
</div>
{#if current}
  <div class="lw-rows">
    <label class="lw-row">
      <span><strong>{tr("Intensity", "Intensidade")}</strong><small>{settings.strength}%</small></span>
      <SettingSlider min={weakestWallpaper} value={settings.strength} label={tr("Wallpaper intensity", "Intensidade do papel de parede")} oninput={(strength) => onchange({ strength }, false)} onchange={(strength) => onchange({ strength })} />
    </label>
    <div class="lw-row">
      <span><strong>{tr("Texture", "Textura")}</strong><small>{settings.texture === "dots" ? tr("Round dots, like print", "Pontos redondos, como impressão") : tr("Square pixels", "Pixels quadrados")}</small></span>
      <div class="lw-segment" role="group" aria-label={tr("Texture", "Textura")}>
        {#each [["dots", tr("Dots", "Pontos")], ["pixels", "Pixels"]] as [id, label] (id)}
          <button class:on={settings.texture === id} type="button" aria-pressed={settings.texture === id} onclick={() => onchange({ texture: id as "dots" | "pixels" })}>{label}</button>
        {/each}
      </div>
    </div>
    {#each switches as item (item.key)}
      <label class="lw-row">
        <span><strong>{item.label}</strong><small>{item.hint}</small></span>
        <input class="lw-switch" type="checkbox" role="switch" checked={settings[item.key]} onchange={(event) => onchange({ [item.key]: event.currentTarget.checked })} />
      </label>
    {/each}
  </div>
{/if}

<style>
  .lw-scenes { display: grid; grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 12px 9px; }
  .lw-scenes button { min-width: 0; padding: 0; display: grid; gap: 6px; border: 0; color: var(--ap-muted); background: transparent; font: inherit; font-size: calc(11.5px * var(--ap-scale, 1)); font-weight: 650; line-height: 1.2; text-align: center; cursor: pointer; transition: color 140ms ease; }
  .lw-scenes button:hover, .lw-scenes button.on { color: var(--ap-text); }
  .lw-scenes i { position: relative; display: grid; place-items: center; aspect-ratio: 190 / 114; overflow: hidden; border-radius: 11px; box-shadow: 0 0 0 1px var(--ap-line); transition: box-shadow 160ms ease, transform 220ms cubic-bezier(.16, 1, .3, 1); }
  .lw-scenes button:hover i { transform: translateY(-1.5px); }
  .lw-scenes button.on i { box-shadow: 0 0 0 2px var(--ap-panel, var(--ap-surface)), 0 0 0 4px var(--ap-accent); }
  .lw-scenes .own { background-color: color-mix(in srgb, var(--ap-text) 5%, transparent); background-position: center; background-size: cover; }
  .lw-scenes .own.empty { box-shadow: none; outline: 1.5px dashed color-mix(in srgb, var(--ap-text) 24%, transparent); outline-offset: -1.5px; }
  .lw-scenes .none::before { position: absolute; top: 50%; left: 50%; width: 1.5px; height: 34px; border-radius: 2px; background: color-mix(in srgb, var(--ap-text) 42%, transparent); content: ""; transform: translate(-50%, -50%) rotate(45deg); }
  .lw-rows { overflow: hidden; border: 1px solid var(--ap-line); border-radius: 14px; background: var(--ap-card); }
  .lw-row { min-height: 54px; padding: 8px 13px; display: flex; align-items: center; justify-content: space-between; gap: 14px; }
  .lw-row + .lw-row { border-top: 1px solid var(--ap-line); }
  .lw-row > span { min-width: 0; display: grid; gap: 2px; }
  .lw-row strong { font-size: calc(12.5px * var(--ap-scale, 1)); font-weight: 650; }
  .lw-row small { color: var(--ap-muted); font-size: calc(11px * var(--ap-scale, 1)); line-height: 1.35; }
  .lw-segment { flex: none; display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; gap: 2px; padding: 3px; border-radius: 10px; background: color-mix(in srgb, var(--ap-text) 7%, transparent); }
  .lw-segment button { padding: 6px 13px; border: 0; border-radius: 8px; color: var(--ap-muted); background: transparent; font: inherit; font-size: calc(11.5px * var(--ap-scale, 1)); font-weight: 650; cursor: pointer; transition: color 140ms ease, background 140ms ease; }
  .lw-segment button.on { color: var(--ap-text); background: var(--ap-key); box-shadow: 0 1px 3px rgba(0, 0, 0, .16); }
  .lw-switch { position: relative; flex: none; width: 38px; height: 22px; margin: 0; border-radius: 999px; background: color-mix(in srgb, var(--ap-text) 20%, transparent); cursor: pointer; appearance: none; transition: background 180ms ease; }
  .lw-switch::before { position: absolute; top: 2.5px; left: 2.5px; width: 17px; height: 17px; border-radius: 50%; background: #fff; box-shadow: 0 1px 3px rgba(0, 0, 0, .28); content: ""; transition: transform 240ms cubic-bezier(.34, 1.4, .64, 1); }
  .lw-switch:checked { background: var(--ap-accent); }
  .lw-switch:checked::before { transform: translateX(16px); }
  button:focus-visible, input:focus-visible { outline: 2px solid var(--ap-accent); outline-offset: 3px; border-radius: 11px; }
  @media (prefers-reduced-motion: reduce) { * { transition: none !important; } }
</style>
