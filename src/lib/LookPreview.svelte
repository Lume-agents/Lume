<script lang="ts" module>
  import type { Component, ComponentProps } from "svelte";
  import type LiveWallpaper from "$lib/LiveWallpaper.svelte";
  import type LiveWallpaperPicker from "$lib/LiveWallpaperPicker.svelte";

  /** The live wallpapers, handed in by the windows that show them so the phone does not carry them. */
  export type WallpaperKit = { Picture: Component<ComponentProps<typeof LiveWallpaper>>; Scenes: Component<ComponentProps<typeof LiveWallpaperPicker>> };
</script>

<script lang="ts">
  import { appearanceAttributes, appearanceThemes, backdropBackground, backdropColors, backdropEffects, normalizePanelOpacity, normalizePanelStyle, paintedBackdrop, workspaceCanvas } from "$lib/appearance";
  import type { PanelStyle, Preferences } from "$lib/domain";
  import { normalizeMascot } from "$lib/effortMood";

  /** A small picture of Lume in some look: background, scene and panels, all in that look's own colors. */
  let { preferences, dark, wallpapers, frame = "window", panels, image = "", strength, top = false, moving = false, grid = { cols: 190, rows: 107 } }: {
    preferences: Preferences;
    dark: boolean;
    wallpapers?: WallpaperKit;
    /** What is drawn over the background: a Workspace, a phone or nothing. */
    frame?: "window" | "phone" | "none";
    /** Another panel style than the one in the preferences. */
    panels?: PanelStyle;
    image?: string;
    strength?: number;
    /** Which part of the window stays in view where the place is too wide for all of it. */
    top?: boolean;
    moving?: boolean;
    grid?: { cols: number; rows: number };
  } = $props();

  const attributes = $derived(appearanceAttributes(preferences));
  const painted = $derived(paintedBackdrop(preferences, dark));
  const canvas = $derived(workspaceCanvas(preferences, dark).color);
  const accent = $derived(attributes.accent ?? appearanceThemes.find(({ value }) => value === attributes.theme)?.accent ?? "#43b47d");
  const paint = $derived(backdropBackground(painted) || canvas);
  const effects = $derived(backdropEffects(painted, accent));
  const pictured = $derived(Boolean(wallpapers) && painted.live.scene !== "none");
  const plain = $derived(painted.style === "solid" && !pictured && !image);
  const style = $derived<PanelStyle>(panels ?? (plain ? "solid" : normalizePanelStyle(preferences.panelStyle)));
  const Picture = $derived(wallpapers?.Picture);
  const size = typeof devicePixelRatio === "number" && devicePixelRatio > 1.2 ? 2 : 1;
  // A loose sidebar stands a little in from the edges.
  const edge = $derived(style === "floating" ? 4 : 0);
</script>

<div class="look-preview {style}" class:dark data-appearance={attributes.theme} style={attributes.baseCss} style:--look-fill={`${style === "solid" ? 100 : normalizePanelOpacity(preferences.panelOpacity)}%`}
  style:--look-accent={(dark ? attributes.accentCss : attributes.accentStrongCss) ?? accent} aria-hidden="true">
  <i style:background={paint}></i>
  {#if effects.glow}<i style:background={effects.glow}></i>{/if}
  {#if Picture && pictured}
    <Picture settings={{ ...painted.live, strength: strength ?? Math.max(75, painted.live.strength), motion: moving && painted.live.motion }} mascot={normalizeMascot(preferences.mascot)} backdrop={backdropColors(painted, canvas, accent)}
      look={`${dark} ${attributes.theme} ${accent} ${attributes.baseCss}`} agents={2} grid={{ ...grid, size }} ink="var(--look-ink)" accent="var(--look-accent)" />
  {:else if image}<i class="image" style:background-image={`url("${image}")`}></i>{/if}
  {#if effects.vignette}<i style:background={effects.vignette}></i>{/if}
  {#if frame === "window"}
    <svg viewBox="0 0 190 106" preserveAspectRatio={top ? "xMidYMin slice" : "xMidYMid slice"}>
      <rect class="side" x={edge} y={edge} width={edge ? 41 : 45} height={106 - edge * 2} rx={edge ? 5.5 : 0} />
      <rect class="head" x={edge ? 49 : 45} y={edge} width={edge ? 137 : 145} height="11" rx={edge ? 4 : 0} />
      {#if !edge}<path class="line" d="M45 0v106M45 11h145" />{/if}
      <g transform={`translate(${edge / 2} ${edge / 2})`}>
        <rect class="accent" x="7" y="7" width="6.5" height="6.5" rx="2" /><rect class="ink" x="16.5" y="9" width="15" height="2.6" rx="1.3" />
        <rect class="row" x="4" y="20" width="37" height="11.5" rx="3.2" />
        <rect class="accent" x="7" y="23" width="5.5" height="5.5" rx="1.8" /><rect class="ink" x="15.5" y="24.5" width="20" height="2.5" rx="1.25" />
        <rect class="faint" x="7" y="36.5" width="5.5" height="5.5" rx="1.8" /><rect class="faint" x="15.5" y="38" width="16" height="2.5" rx="1.25" />
        <rect class="faint" x="7" y="48.5" width="5.5" height="5.5" rx="1.8" /><rect class="faint" x="15.5" y="50" width="21" height="2.5" rx="1.25" />
      </g>
      <rect class="user" x="119" y="21" width="60" height="11" rx="4" /><rect class="ink" x="124.5" y="25.2" width="42" height="2.6" rx="1.3" />
      <rect class="ink" x="57" y="38" width="78" height="2.6" rx="1.3" /><rect class="ink" x="57" y="44.5" width="54" height="2.6" rx="1.3" />
      <rect class="composer" x="60" y="84.5" width="115" height="15" rx="5" /><rect class="faint" x="66" y="90.7" width="34" height="2.6" rx="1.3" /><rect class="accent" x="163.5" y="87.7" width="8.5" height="8.5" rx="2.8" />
    </svg>
  {:else if frame === "phone"}
    <svg viewBox="0 0 90 160" preserveAspectRatio="xMidYMin slice">
      <rect class="accent" x="7" y="9" width="7" height="7" rx="2.2" /><rect class="ink" x="18" y="11" width="25" height="3" rx="1.5" />
      {#each [23, 45, 67] as y, index (y)}
        <rect class="card" x="5" {y} width="80" height="18.5" rx="5.5" /><rect class={index ? "faint" : "accent"} x="9.5" y={y + 4.7} width="9" height="9" rx="3" />
        <rect class="ink" x="23" y={y + 5.4} width={[38, 30, 43][index]} height="2.7" rx="1.35" /><rect class="faint" x="23" y={y + 10.8} width={[25, 33, 21][index]} height="2.5" rx="1.25" />
      {/each}
      <rect class="side" y="142" width="90" height="18" /><path class="line" d="M0 142h90" />
      {#each [15, 35, 55, 75] as x, index (x)}<rect class={index ? "faint" : "accent"} x={x - 3} y="147" width="6" height="6" rx="2" />{/each}
    </svg>
  {/if}
</div>

<style>
  .look-preview {
    --look-ink: var(--lume-ink-strong-light); --look-line: var(--lume-line-light); --look-side: var(--lume-sidebar-light); --look-surface: var(--lume-surface-light); --look-raised: var(--lume-raised-light);
    position: absolute; inset: 0; overflow: hidden; isolation: isolate; pointer-events: none;
  }
  .look-preview.dark { --look-ink: var(--lume-ink-strong-dark); --look-line: var(--lume-line-dark); --look-side: var(--lume-sidebar-dark); --look-surface: var(--lume-surface-dark); --look-raised: var(--lume-raised-dark); }
  i, svg { position: absolute; inset: 0; display: block; }
  .image { background-position: center; background-size: cover; }
  svg { width: 100%; height: 100%; }
  .side { fill: color-mix(in srgb, var(--look-side) var(--look-fill), transparent); }
  .head { fill: color-mix(in srgb, var(--look-surface) var(--look-fill), transparent); }
  .floating .side, .floating .head { stroke: var(--look-line); stroke-width: .7; }
  .line { fill: none; stroke: var(--look-line); stroke-width: .7; }
  .row { fill: color-mix(in srgb, var(--look-accent) 17%, transparent); }
  .ink { fill: color-mix(in srgb, var(--look-ink) 68%, transparent); }
  .faint { fill: color-mix(in srgb, var(--look-ink) 27%, transparent); }
  .accent { fill: var(--look-accent); }
  .user { fill: color-mix(in srgb, var(--look-accent) 26%, var(--look-raised)); }
  .card { fill: color-mix(in srgb, var(--look-raised) 82%, transparent); stroke: var(--look-line); stroke-width: .6; }
  .composer { fill: color-mix(in srgb, var(--look-raised) 94%, transparent); stroke: var(--look-line); stroke-width: .7; }
</style>
