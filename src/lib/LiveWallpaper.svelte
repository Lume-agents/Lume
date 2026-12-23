<script lang="ts">
  import type { LiveWallpaper } from "$lib/domain";
  import type { MascotVariant } from "$lib/effortMood";
  import { mountWallpaper, type StageOptions } from "$lib/liveWallpaper/stage";

  /** A live wallpaper filling its box, drawn in the text and accent colors around it. */
  let { settings, mascot, backdrop, look, agents = 0, asking = false, paused = false, grid, reading, beside, ink = "var(--workspace-text)", accent = "var(--workspace-accent)" }: {
    settings: LiveWallpaper;
    mascot: MascotVariant;
    /** The colors behind the picture, as hex. */
    backdrop: string[];
    /** Anything that changes when the text and accent colors do. */
    look?: string;
    agents?: number;
    asking?: boolean;
    paused?: boolean;
    /** Fixed grid of a small preview; without it the picture follows the size of its box. */
    grid?: StageOptions["grid"];
    /** Elements with text over the picture, which steps back behind them. */
    reading?: StageOptions["reading"];
    /** A panel over the left side of the picture. */
    beside?: StageOptions["beside"];
    ink?: string;
    accent?: string;
  } = $props();

  let canvas: HTMLCanvasElement;
  let stage: ReturnType<typeof mountWallpaper> | undefined;
  $effect(() => {
    const options: StageOptions = { settings: { ...settings }, mascot, backdrop, look, agents, asking, paused, grid, reading, beside };
    if (stage) stage.update(options); else stage = mountWallpaper(canvas, options);
  });
  $effect(() => () => stage?.destroy());
</script>

<div class="live-wallpaper" class:fixed={Boolean(grid)} data-scene={settings.scene} aria-hidden="true"><canvas bind:this={canvas} style:color={ink} style:outline-color={accent}></canvas></div>

<style>
  .live-wallpaper { position: absolute; inset: 0; overflow: hidden; pointer-events: none; contain: strict; }
  canvas { position: absolute; bottom: 0; left: 0; display: block; }
  .fixed canvas { width: 100%; height: 100%; object-fit: cover; }
</style>
