<script lang="ts">
  /**
   * The reasoning effort, chosen by walking the mascot along a dotted trail: the trail fills in pixels up to
   * the knob, warming from green to the effort's color, and the mascot acts out how hard the agent will think.
   */
  import EffortMascot from "$lib/EffortMascot.svelte";
  import { effortTier, effortTone, mixHex, trailCell } from "$lib/effortMood";
  import { mascotChoice, followMascotChoice } from "$lib/mascotChoice.svelte";
  import type { Language } from "$lib/i18n";

  let {
    efforts,
    value,
    language,
    label,
    recommended = "",
    large = false,
    disabled = false,
    labelFor = (effort: string) => effort,
    shortLabelFor = (effort: string) => effort,
    oninput,
    onchange,
  }: {
    efforts: string[];
    value: string;
    language: Language;
    label: string;
    /** The model's own default, marked under its step. */
    recommended?: string;
    /** Sized for a finger, on the phone. */
    large?: boolean;
    disabled?: boolean;
    labelFor?: (effort: string) => string;
    shortLabelFor?: (effort: string) => string;
    oninput: (effort: string) => void;
    /** When the choice settles (released or clicked), to save it. */
    onchange?: (effort: string) => void;
  } = $props();

  followMascotChoice();
  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);

  const COLUMNS = 34;
  const ROWS = 3;
  const index = $derived(Math.max(0, efforts.indexOf(value)));
  const ratio = $derived(efforts.length > 1 ? index / (efforts.length - 1) : 0);
  const tier = $derived(effortTier(value, efforts));
  const recommendedRatio = $derived(recommended && efforts.length > 1 && efforts.includes(recommended) ? efforts.indexOf(recommended) / (efforts.length - 1) : null);
  const tone = $derived(effortTone(value));
  const calm = "#43b47d";
  const cells = $derived(Array.from({ length: COLUMNS * ROWS }, (_, cell) => {
    const column = cell % COLUMNS;
    const row = Math.floor(cell / COLUMNS);
    const position = column / (COLUMNS - 1);
    const state = trailCell(column, row, position, ratio);
    return { ...state, column, row, color: state.lit ? mixHex(calm, tone, state.mix) : "", delay: Math.round(Math.abs(position - ratio) * 160) };
  }));

  // The mascot turns to walk toward the new spot, then faces the "smarter" end again.
  let facing = $state<"left" | "right">("right");
  let moving = $state(false);
  let previous = -1;
  let settle: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const next = index;
    if (previous >= 0 && next !== previous) {
      facing = next < previous ? "left" : "right";
      moving = true;
      clearTimeout(settle);
      settle = setTimeout(() => { moving = false; facing = "right"; }, 380);
    }
    previous = next;
  });
  $effect(() => () => clearTimeout(settle));

  function choose(effort: string, commit: boolean) {
    if (disabled || !effort) return;
    oninput(effort);
    if (commit) onchange?.(effort);
  }
  function slide(event: Event, commit: boolean) {
    const position = Number((event.currentTarget as HTMLInputElement).value);
    choose(efforts[Math.max(0, Math.min(efforts.length - 1, position))] ?? "", commit);
  }
</script>

<div class="effort-slider tier-{tier}" class:disabled class:large style:--tone={tone} style:--ratio={ratio}>
  <div class="effort-head">
    <span class="effort-label">{label}</span>
  </div>

  <div class="effort-stage">
    <span class="effort-rider" aria-hidden="true">
      <EffortMascot {tier} variant={mascotChoice.variant} {facing} {moving} size={large ? 58 : 40} />
    </span>
    <span class="effort-trail" aria-hidden="true" style:--columns={COLUMNS}>
      {#each cells as cell (cell.column * 10 + cell.row)}
        <i class:lit={cell.lit} style:--cell={cell.color || undefined} style:--strength={cell.strength} style:transition-delay={`${cell.delay}ms`}></i>
      {/each}
    </span>
    <span class="effort-knob" aria-hidden="true"></span>
    <input type="range" min="0" max={Math.max(0, efforts.length - 1)} step="1" value={index} {disabled}
      aria-label={label} aria-valuetext={labelFor(value)}
      oninput={(event) => slide(event, false)} onchange={(event) => slide(event, true)} />
  </div>

  {#if efforts.length > 1}
    <div class="effort-steps">
      {#each efforts as effort, step (effort || step)}
        <button type="button" tabindex="-1" {disabled} class:active={step === index} class:passed={step < index}
          class:recommended={!!recommended && effort === recommended}
          style:left={`${(step / (efforts.length - 1)) * 100}%`}
          title={effort === recommended ? tr("Recommended for this model", "Recomendado para este modelo") : labelFor(effort)}
          onclick={() => choose(effort, true)}>{shortLabelFor(effort)}</button>
      {/each}
    </div>
  {/if}
  <div class="effort-ends" aria-hidden="true">
    <span class:hidden={recommendedRatio !== null && recommendedRatio <= 0.25}>{tr("Faster", "Mais rápido")}</span>
    {#if recommendedRatio !== null}
      <span class="effort-recommended" class:start={recommendedRatio < 0.25} class:end={recommendedRatio > 0.75} style:--r={recommendedRatio}>{tr("Recommended", "Recomendado")}</span>
    {/if}
    <span class:hidden={recommendedRatio !== null && recommendedRatio >= 0.75}>{tr("Smarter", "Mais esperto")}</span>
  </div>
</div>

<style>
  .effort-slider {
    --edge: 12px;
    --muted: var(--workspace-muted, #8a958f);
    --strong: var(--workspace-strong, #1f2a25);
    --line: var(--workspace-line, rgba(127, 140, 133, .3));
    display: grid;
    gap: 2px;
    min-width: 0;
    font-family: var(--lume-font-ui, Inter, sans-serif);
  }
  .effort-head { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .effort-label { flex: 1 1 auto; min-width: 0; overflow: hidden; color: var(--muted); font-size: 11px; font-weight: 650; text-overflow: ellipsis; white-space: nowrap; }

  .effort-stage { position: relative; height: 64px; margin: 0 var(--edge); isolation: isolate; }
  .effort-rider {
    position: absolute;
    z-index: 2;
    bottom: 22px;
    left: calc(var(--ratio) * 100%);
    display: block;
    line-height: 0;
    pointer-events: none;
    transform: translateX(-50%);
    transition: left 360ms cubic-bezier(.3, .7, .3, 1);
  }
  .effort-trail {
    position: absolute;
    z-index: 0;
    right: calc(var(--edge) * -1);
    bottom: 3px;
    left: calc(var(--edge) * -1);
    height: 22px;
    padding: 4px 6px;
    display: grid;
    grid-template-columns: repeat(var(--columns), 1fr);
    grid-template-rows: repeat(3, 1fr);
    align-items: center;
    justify-items: center;
    box-sizing: border-box;
    border: 1px solid color-mix(in srgb, var(--muted) 20%, var(--line));
    border-radius: 6px;
    background: color-mix(in srgb, var(--muted) 7%, transparent);
    pointer-events: none;
  }
  .effort-trail i {
    width: 3px;
    height: 3px;
    background: color-mix(in srgb, var(--muted) 30%, transparent);
    opacity: .5;
    transition: background 220ms ease, opacity 220ms ease, box-shadow 220ms ease;
  }
  .effort-trail i.lit { background: var(--cell); opacity: var(--strength); box-shadow: 0 0 4px color-mix(in srgb, var(--cell) 55%, transparent); }
  .effort-knob {
    position: absolute;
    z-index: 1;
    bottom: 0;
    left: calc(var(--ratio) * 100%);
    box-sizing: border-box;
    width: 14px;
    height: 26px;
    border: 2px solid var(--tone);
    border-radius: 6px;
    background: #fff;
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--tone) 22%, transparent), 0 0 16px color-mix(in srgb, var(--tone) 55%, transparent), 0 2px 6px rgba(0, 0, 0, .25);
    pointer-events: none;
    transform: translateX(-50%);
    transition: left 360ms cubic-bezier(.3, .7, .3, 1), border-color 180ms ease, box-shadow 180ms ease, transform 160ms ease;
  }
  .effort-stage:hover .effort-knob { transform: translateX(-50%) scale(1.08); }
  .effort-stage:has(input:active) .effort-knob { transform: translateX(-50%) scale(1.14); }
  .effort-stage input {
    position: absolute;
    z-index: 3;
    inset: 0 calc(var(--edge) * -1);
    width: calc(100% + var(--edge) * 2);
    height: 100%;
    margin: 0;
    appearance: none;
    opacity: 0;
    cursor: grab;
    -webkit-tap-highlight-color: transparent;
  }
  .effort-stage input:active { cursor: grabbing; }
  .effort-stage:has(input:focus-visible) .effort-trail { outline: 2px solid color-mix(in srgb, var(--tone) 70%, transparent); outline-offset: 2px; }
  .disabled .effort-stage { opacity: .5; }
  .disabled .effort-stage input { cursor: default; }

  .effort-steps { position: relative; height: 18px; margin: 3px var(--edge) 0; }
  .effort-steps > button {
    position: absolute;
    top: 0;
    width: auto;
    height: 18px;
    padding: 0 3px;
    display: inline-flex;
    align-items: center;
    border: 0;
    border-radius: 5px;
    color: var(--muted);
    background: transparent;
    font: 640 10px/1 var(--lume-font-ui, Inter, sans-serif);
    text-transform: capitalize;
    white-space: nowrap;
    transform: translateX(-50%);
    cursor: pointer;
    transition: color 150ms ease;
  }
  .effort-steps > button:first-child { transform: translateX(-28%); }
  .effort-steps > button:last-child { transform: translateX(-72%); }
  .effort-steps > button:hover:not(:disabled) { color: var(--strong); background: transparent; }
  .effort-steps > button.passed { color: color-mix(in srgb, var(--strong) 70%, var(--muted)); }
  .effort-steps > button.active { color: var(--tone); font-weight: 800; }
  .effort-steps > button:disabled { cursor: default; }

  .effort-ends { position: relative; height: 14px; margin: 1px 0 0; display: flex; align-items: center; justify-content: space-between; color: color-mix(in srgb, var(--muted) 82%, transparent); font-size: 9.5px; font-weight: 600; letter-spacing: .02em; }
  .effort-ends .hidden { visibility: hidden; }
  .effort-recommended { position: absolute; top: 0; left: calc(var(--edge) + (100% - 2 * var(--edge)) * var(--r)); width: max-content; color: color-mix(in srgb, var(--strong) 62%, var(--muted)); transform: translateX(-50%); }
  .effort-recommended.start { transform: translateX(-28%); }
  .effort-recommended.end { transform: translateX(-72%); }

  .large { --edge: 16px; font-family: inherit; }
  .large .effort-label { font-size: 13px; }
  .large .effort-stage { height: 96px; touch-action: pan-y; }
  .large .effort-stage input { touch-action: pan-y; }
  .large .effort-rider { bottom: 34px; }
  .large .effort-trail { height: 34px; padding: 6px 9px; border-radius: 10px; }
  .large .effort-trail i { width: 4px; height: 4px; }
  .large .effort-knob { width: 20px; height: 40px; border-width: 2.5px; border-radius: 9px; }
  .large .effort-steps { height: 34px; margin-top: 4px; }
  .large .effort-steps > button { min-width: 40px; height: 34px; justify-content: center; font-family: inherit; font-size: 12.5px; }
  .large .effort-ends { height: 17px; font-size: 11.5px; line-height: 17px; }

  .tier-5 .effort-knob { animation: knob-pulse 1s ease-in-out infinite alternate; }
  .tier-6 .effort-trail i.lit { animation: shimmer 1.6s steps(2, end) infinite; animation-delay: calc(var(--strength) * -1.6s); }
  .tier-6 .effort-trail { border-color: color-mix(in srgb, #9a70e8 45%, var(--line)); box-shadow: 0 0 14px rgba(154, 112, 232, .22); }
  @keyframes knob-pulse { to { box-shadow: 0 0 0 4px color-mix(in srgb, var(--tone) 30%, transparent), 0 0 22px color-mix(in srgb, var(--tone) 70%, transparent), 0 2px 6px rgba(0, 0, 0, .25); } }
  @keyframes shimmer { 50% { opacity: .45; } }
  @media (prefers-reduced-motion: reduce) {
    .effort-rider, .effort-knob, .effort-trail i { transition: none; }
    .tier-5 .effort-knob, .tier-6 .effort-trail i.lit { animation: none; }
  }
</style>
