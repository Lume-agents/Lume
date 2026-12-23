<script lang="ts">
  /** A slider filled up to its thumb in the accent color. `oninput` runs while it moves and `onchange` once it is let go. */
  let { value, min = 0, max = 100, step = 5, label, disabled = false, oninput = () => undefined, onchange = () => undefined }: {
    value: number;
    min?: number;
    max?: number;
    step?: number;
    label: string;
    disabled?: boolean;
    oninput?: (value: number) => void;
    onchange?: (value: number) => void;
  } = $props();

  // The fill follows the thumb even where the setting itself only changes at the end.
  let dragged = $state<number | null>(null);
  const share = $derived(Math.max(0, Math.min(1, ((dragged ?? value) - min) / (max - min))));
</script>

<input class="setting-slider" type="range" {min} {max} {step} {value} {disabled} aria-label={label} style:--slider-share={share}
  oninput={(event) => { dragged = Number(event.currentTarget.value); oninput(dragged); }}
  onchange={(event) => { dragged = null; onchange(Number(event.currentTarget.value)); }} />

<style>
  .setting-slider {
    --slider-accent: var(--ap-accent, var(--workspace-accent, var(--lume-accent)));
    --slider-rail: color-mix(in srgb, var(--ap-text, var(--workspace-text, currentColor)) 17%, transparent);
    --slider-thumb: 16px;
    --slider-fill: linear-gradient(to right, var(--slider-accent) calc(var(--slider-thumb) / 2 + (100% - var(--slider-thumb)) * var(--slider-share)), var(--slider-rail) 0);
    width: 46%; min-width: 104px; height: 22px; margin: 0; flex: 0 0 auto; border-radius: 999px; background: transparent; cursor: pointer; appearance: none;
  }
  .setting-slider::-webkit-slider-runnable-track { height: 5px; border-radius: 999px; background: var(--slider-fill); }
  .setting-slider::-moz-range-track { height: 5px; border-radius: 999px; background: var(--slider-fill); }
  .setting-slider::-webkit-slider-thumb { width: var(--slider-thumb); height: var(--slider-thumb); margin-top: calc((5px - var(--slider-thumb)) / 2); border: 0; border-radius: 50%; background: #fff; box-shadow: 0 0 0 .5px rgba(0, 0, 0, .14), 0 1px 4px rgba(0, 0, 0, .32); appearance: none; transition: box-shadow 140ms ease; }
  .setting-slider::-moz-range-thumb { width: var(--slider-thumb); height: var(--slider-thumb); border: 0; border-radius: 50%; background: #fff; box-shadow: 0 0 0 .5px rgba(0, 0, 0, .14), 0 1px 4px rgba(0, 0, 0, .32); }
  .setting-slider:not(:disabled):is(:hover, :active)::-webkit-slider-thumb { box-shadow: 0 0 0 5px color-mix(in srgb, var(--slider-accent) 24%, transparent), 0 1px 4px rgba(0, 0, 0, .32); }
  /* A finger needs more to hold. */
  @media (pointer: coarse) { .setting-slider { --slider-thumb: 24px; height: 40px; } }
  .setting-slider:disabled { opacity: .45; cursor: default; }
  .setting-slider:focus-visible { outline: 2px solid var(--slider-accent); outline-offset: 2px; }
</style>
