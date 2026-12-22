<script lang="ts">
  /**
   * The mascot acting out a reasoning effort: it naps at the lowest, sips coffee, pays attention, puts on
   * its glasses to read, sweats over the book, throws its arms up at max and floats with a halo at ultra.
   * Both mascots are drawn on the same 32×32 pixel grid, so they swap without moving anything around.
   */
  import { onMount } from "svelte";
  import type { EffortTier, MascotVariant } from "$lib/effortMood";

  type Pixel = [x: number, y: number, width: number, height: number];

  let {
    tier = 2,
    variant = "new",
    size = 32,
    facing = "right",
    moving = false,
  }: {
    tier?: EffortTier;
    variant?: MascotVariant;
    size?: number;
    facing?: "left" | "right";
    /** Walking to a new spot on the slider. */
    moving?: boolean;
  } = $props();

  let motionActive = $state(true);
  onMount(() => {
    const update = () => (motionActive = document.visibilityState === "visible");
    update();
    document.addEventListener("visibilitychange", update);
    return () => document.removeEventListener("visibilitychange", update);
  });

  const reading = $derived(tier === 3 || tier === 4);
  const cheering = $derived(tier >= 5);

  // Props and effects shared by both mascots, placed for each one's head.
  const zzz = "M24 3h5v1h-3v1h3v1h-5V5h2V4h-2zM27 0h3v1h-1v1h1v1h-3V2h1V1h-1z";
  const sparkles = "M3 3h1v1h1v1H4v1H3V5H2V4h1zM28 2h1v1h1v1h-1v1h-1V4h-1V3h1zM29 15h1v1h1v1h-1v1h-1v-1h-1v-1h1zM2 17h1v1h1v1H3v1H2v-1H1v-1h1z";
  const energy: Pixel[] = [[1, 7, 3, 1], [0, 12, 3, 1], [2, 17, 2, 1], [28, 6, 3, 1], [29, 10, 3, 1], [28, 15, 2, 1]];
  // Speed lines streaming behind the dashing new mascot.
  const speed: Pixel[] = [[3, 10, 6, 1], [0, 13, 5, 1], [2, 16, 5, 1]];
  const sweat: Pixel[] = [[7, 7, 1, 1], [6, 8, 3, 2]];
  const think: Pixel[] = [[11, 3, 1, 1], [13, 1, 2, 2]];
</script>

<span
  class="effort-mascot tier-{tier} variant-{variant}"
  class:facing-left={facing === "left"}
  class:moving
  class:paused={!motionActive}
  style:--mascot-size={`${size}px`}
  aria-hidden="true"
>
  <svg viewBox="0 0 32 32" shape-rendering="crispEdges">
    <!-- The dino's weight sits on its back feet: it moves right to stand over the middle, and down to the ground. -->
    <g transform={variant === "classic" ? "translate(2 2)" : undefined}>
    <rect class="shadow" x={variant === "classic" ? 5 : tier === 0 ? 7 : 10} y={variant === "classic" ? 27 : tier === 0 ? 28 : 29} width={variant === "classic" ? 14 : tier === 0 ? 18 : 12} height="1" />
    <g class="figure">
      {#if variant === "new"}
        {#if tier === 0}
          <!-- Curled up on the ground, eye shut. -->
          <rect class="n-dark" x="6" y="25" width="3" height="3" />
          <rect class="n-body" x="8" y="23" width="16" height="5" />
          <rect class="n-ink" x="19" y="27" width="4" height="1" />
          <rect class="n-high" x="10" y="14" width="13" height="1" />
          <rect class="n-light" x="9" y="15" width="15" height="7" />
          <rect class="n-light" x="24" y="18" width="1" height="3" />
          <rect class="n-shade" x="9" y="15" width="1" height="9" />
          <rect class="n-ink" x="13" y="22" width="12" height="1" />
          <path class="n-lid" d="M17 18h1v1h2v-1h1v1h-1v1h-2v-1h-1z" />
        {:else if tier === 5}
          <!-- Dashing to the right: leaning in, legs mid-stride, one arm streaming out behind. -->
          <g class="n-legs">
            <rect class="n-body" x="8" y="25" width="4" height="3" />
            <rect class="n-ink" x="6" y="27" width="5" height="1" />
            <rect class="n-body" x="18" y="26" width="4" height="3" />
            <rect class="n-ink" x="19" y="28" width="4" height="1" />
          </g>
          <rect class="n-body" x="11" y="20" width="12" height="6" />
          <rect class="n-dark" x="11" y="20" width="2" height="6" />
          <path class="n-shade" d="M5 20h6v2H5z" />
          <path class="n-high" d="M5 20h2v1H5z" />
          <g class="head" transform="translate(3 4)">
            <rect class="n-high" x="10" y="5" width="13" height="1" />
            <rect class="n-light" x="9" y="6" width="15" height="9" />
            <rect class="n-light" x="24" y="11" width="1" height="3" />
            <rect class="n-shade" x="9" y="6" width="1" height="13" />
            <rect class="n-ink" x="13" y="15" width="12" height="1" />
            <rect class="n-tooth" x="20" y="16" width="1" height="1" />
            <rect class="n-eye" x="17" y="8" width="4" height="4" />
            <rect class="n-pupil" x="19" y="9" width="2" height="2" />
            <rect class="n-ink" x="17" y="7" width="5" height="1" />
          </g>
        {:else}
          <g class="n-legs">
            <rect class="n-body" x="11" y="26" width="4" height="3" />
            <rect class="n-body" x="17" y="26" width="4" height="3" />
            <rect class="n-ink" x="11" y="28" width="4" height="1" />
            <rect class="n-ink" x="17" y="28" width="4" height="1" />
          </g>
          <rect class="n-body" x="10" y="20" width="12" height="6" />
          <rect class="n-dark" x="10" y="20" width="2" height="6" />
          <g transform="translate(0 4)">
          {#if cheering}
            <g class="arms-up">
              <path class="n-shade" d="M8 16h2v3H8zM6 13h2v3H6zM5 10h2v3H5z" />
              <path class="n-high" d="M5 10h2v1H5z" />
              <path class="n-shade" d="M22 16h2v3h-2zM24 15h2v1h-2zM25 12h2v3h-2zM26 9h2v3h-2z" />
              <path class="n-high" d="M26 9h2v1h-2z" />
            </g>
          {:else}
            <rect class="n-dark" x="9" y="18" width="1" height="3" />
          {/if}
          <g class="head">
            <rect class="n-high" x="10" y="5" width="13" height="1" />
            <rect class="n-light" x="9" y="6" width="15" height="9" />
            <rect class="n-light" x="24" y="11" width="1" height="3" />
            <rect class="n-shade" x="9" y="6" width="1" height="13" />
            <rect class="n-ink" x="13" y="15" width="12" height="1" />
            <rect class="n-tooth" x="20" y="16" width="1" height="1" />
            {#if tier === 1}
              <rect class="n-eye" x="17" y="10" width="4" height="2" />
              <rect class="n-pupil" x="19" y="10" width="2" height="2" />
              <rect class="n-ink" x="17" y="9" width="4" height="1" />
            {:else if tier === 6}
              <!-- Facing forward with both eyes glowing white. -->
              <g class="eye">
                <rect class="n-glow" x="11" y="8" width="4" height="4" />
                <rect class="n-glow" x="18" y="8" width="4" height="4" />
                <rect class="n-glow-edge" x="11" y="11" width="4" height="1" />
                <rect class="n-glow-edge" x="18" y="11" width="4" height="1" />
              </g>
            {:else}
              <g class="eye">
                <rect class="n-eye" x="17" y="8" width="4" height="4" />
                <rect class="n-pupil pupil" x="19" y={reading ? 10 : 9} width="2" height="2" />
              </g>

              {#if reading}
                <path class="glasses" d="M16 7h6v6h-6zm1 1v4h4V8zM12 9h4v1h-4z" fill-rule="evenodd" />
              {/if}
            {/if}
          </g>
          </g>
          <g transform="translate(0 3)">
          {#if tier === 1}
            <rect class="n-dark" x="22" y="19" width="2" height="2" />
            <g class="mug"><rect class="cup" x="24" y="19" width="4" height="4" /><rect class="coffee" x="24" y="19" width="4" height="1" /><rect class="cup" x="28" y="20" width="1" height="2" /></g>
            <g class="steam"><rect x="25" y="16" width="1" height="2" /><rect x="26" y="14" width="1" height="2" /></g>
          {:else if reading}
            <g class="book">
              <rect class="cover" x="19" y="22" width="9" height="1" />
              <rect class="page" x="19" y="18" width="4" height="4" />
              <rect class="page" x="24" y="18" width="4" height="4" />
              <rect class="cover" x="23" y="18" width="1" height="5" />
              <path class="line" d="M20 19h2v1h-2zM20 21h2v1h-2zM25 19h2v1h-2zM25 21h2v1h-2z" />
              {#if tier === 4}<rect class="page flip" x="24" y="17" width="4" height="5" />{/if}
              <rect class="n-dark" x="18" y="20" width="1" height="2" />
              <rect class="n-dark" x="28" y="20" width="1" height="2" />
            </g>
          {:else if !cheering}
            <rect class="n-dark" x="22" y="19" width="2" height="2" />
          {/if}
          </g>
        {/if}
      {:else}
        <g class="c-legs">
          <rect class="c-ink" x="7" y="25" width="5" height="2" />
          <rect class="c-ink" x="13" y="25" width="5" height="2" />
        </g>
        <path class="c-body" d="M4 16h3v-2h3V9h3V6h11v2h3v8h-9v2h4v4h-5v4h-4v-5h-3v5H7v-5H5v-2H3v-4h1z" />
        <path class="c-belly" d="M10 15h3v2h5v3h-8z" />
        <rect class="c-snout" x="23" y="13" width="4" height="2" />
        {#if tier === 0}
          <rect class="c-ink" x="21" y="10" width="4" height="1" />
        {:else if tier === 1}
          <rect class="c-eye" x="21" y="10" width="3" height="2" />
          <rect class="c-ink" x="23" y="10" width="1" height="2" />
          <rect class="c-ink" x="21" y="9" width="3" height="1" />
        {:else}
          <g class="eye">
            <rect class="c-eye" x="21" y="9" width="3" height="3" />
            <rect class="c-ink pupil" x="23" y={reading ? 10 : 9} width="1" height="2" />
          </g>
          {#if cheering}<path class="c-ink" d="M20 7h2v1h-2zM22 8h2v1h-2z" />{/if}
          {#if reading}
            <path class="glasses" d="M20 8h5v5h-5zm1 1v3h3V9zM16 9h4v1h-4z" fill-rule="evenodd" />
          {/if}
        {/if}
        {#if tier === 1}
          <g class="mug"><rect class="cup" x="22" y="18" width="4" height="4" /><rect class="coffee" x="22" y="18" width="4" height="1" /><rect class="cup" x="26" y="19" width="1" height="2" /></g>
          <g class="steam"><rect x="23" y="16" width="1" height="1" /><rect x="24" y="15" width="1" height="1" /></g>
        {:else if reading}
          <g class="book">
            <rect class="cover" x="18" y="21" width="9" height="1" />
            <rect class="page" x="18" y="17" width="4" height="4" />
            <rect class="page" x="23" y="17" width="4" height="4" />
            <rect class="cover" x="22" y="17" width="1" height="5" />
            <path class="line" d="M19 18h2v1h-2zM19 20h2v1h-2zM24 18h2v1h-2zM24 20h2v1h-2z" />
            {#if tier === 4}<rect class="page flip" x="23" y="16" width="4" height="5" />{/if}
          </g>
        {/if}
      {/if}
    </g>

    {#if tier === 0}
      <g transform={variant === "new" ? "translate(-1 8)" : undefined}><path class="zzz" d={zzz} /></g>
    {:else if tier === 1}
      <!-- the steam is drawn with the mug -->
    {:else if tier === 4}
      <g transform={variant === "new" ? "translate(0 4)" : undefined}>
      {#each sweat as [x, y, width, height], index (index)}<rect class="sweat" {x} {y} {width} {height} />{/each}
      {#each think as [x, y, width, height], index (index)}<rect class="think" style:animation-delay={`${index * 180}ms`} {x} {y} {width} {height} />{/each}
      </g>
    {:else if tier === 5}
      {#each variant === "new" ? speed : energy as [x, y, width, height], index (index)}<rect class="energy" style:animation-delay={`${(index % 3) * 120}ms`} {x} {y} {width} {height} />{/each}
    {:else if tier === 6}
      <path class="halo" d={variant === "new" ? "M12 5h9v1h-9zM11 6h1v1h-1zM21 6h1v1h-1z" : "M15 2h7v1h-7zM14 3h1v1h-1zM22 3h1v1h-1z"} />
      <path class="sparkles" d={sparkles} />
    {/if}
    </g>
  </svg>
</span>

<style>
  .effort-mascot {
    --n-high: #a8e2b0;
    --n-light: #7cc985;
    --n-shade: #5aa866;
    --n-body: #3b8049;
    --n-dark: #2c6a3a;
    --n-ink: #173f24;
    --c-body: #63a57d;
    --glow: transparent;
    width: var(--mascot-size);
    height: var(--mascot-size);
    display: inline-block;
    flex: 0 0 auto;
    contain: layout style;
  }
  svg { width: 100%; height: 100%; display: block; overflow: visible; }
  svg * { stroke: none; }
  .facing-left svg { transform: scaleX(-1); }

  .n-high { fill: var(--n-high); }
  .n-light { fill: var(--n-light); }
  .n-shade { fill: var(--n-shade); }
  .n-body { fill: var(--n-body); }
  .n-dark { fill: var(--n-dark); }
  .n-ink, .n-lid { fill: var(--n-ink); }
  .n-eye, .c-eye, .n-tooth { fill: #f4fbf6; }
  .n-pupil { fill: #0f2418; }
  .n-glow { fill: #fbf9ff; }
  .n-glow-edge { fill: #c9b6ff; }
  .c-body { fill: var(--c-body); }
  .c-belly { fill: rgba(255, 255, 255, .34); }
  .c-snout { fill: rgba(24, 48, 39, .16); }
  .c-ink { fill: #20322c; }
  .shadow { fill: rgba(0, 0, 0, .16); }
  .glasses { fill: #10221a; }
  .cup { fill: #e9eeea; }
  .coffee { fill: #6b4632; }
  .steam rect { fill: rgba(220, 230, 226, .8); }
  .page { fill: #f6ecd6; }
  .cover { fill: #9a5530; }
  .line { fill: #c7ae86; }
  .zzz { fill: #8f9a95; }
  .sweat { fill: #7cc8f0; }
  .think { fill: #b9c6c0; }
  .energy { fill: #ef6b5b; }
  .halo { fill: #dccbff; }
  .sparkles { fill: #c7b0ff; }

  .tier-0 { --c-body: #8b9490; --n-light: #86b98d; --n-high: #a5ceaa; --n-shade: #6c9c73; }
  .tier-0 .pupil { display: none; }
  .tier-6 { --glow: rgba(167, 128, 255, .75); --c-body: #7fa6d9; }
  .tier-6 .figure { filter: drop-shadow(0 0 1.4px var(--glow)) drop-shadow(0 0 3px rgba(154, 112, 232, .45)); }
  .tier-5 .figure { filter: drop-shadow(0 0 2px rgba(239, 107, 91, .4)); }

  /* Each mood has its own rhythm, stepped like the pixel art. */
  .tier-0 .figure { animation: breathe 2.6s steps(2, end) infinite; }
  .tier-0 .zzz { animation: drift 2.4s steps(3, end) infinite; }
  .tier-1 .figure { animation: breathe 3.2s steps(2, end) infinite; }
  .tier-1 .steam { animation: steam 1.6s steps(3, end) infinite; }
  .tier-2 .eye { animation: blink 3.4s steps(1, end) infinite; transform-box: fill-box; transform-origin: center; }
  .tier-2 .pupil { animation: glance 4.2s steps(1, end) infinite; }
  .tier-3 .head { animation: nod 1.8s steps(2, end) infinite; }
  .tier-4 .head { animation: nod 0.9s steps(2, end) infinite; }
  .tier-4 .flip { animation: flip 1.2s steps(3, end) infinite; transform-origin: 23.5px 0; }
  .tier-4 .sweat { animation: drip 1.4s steps(3, end) infinite; }
  .tier-4 .think { animation: pop 1.2s steps(2, end) infinite; }
  .tier-5 .figure { animation: bounce 0.52s steps(2, end) infinite; }
  .tier-5 .energy { animation: zap 0.5s steps(2, end) infinite; }
  .tier-5 .c-legs, .tier-5 .n-legs { animation: run-feet 0.26s steps(2, end) infinite; }
  .tier-6 .figure { animation: float 1.9s ease-in-out infinite; }
  .tier-6 .shadow { animation: shadow 1.9s ease-in-out infinite; transform-origin: 16px 29px; }
  .tier-6 .halo { animation: float 1.9s ease-in-out infinite; }
  .tier-6 .sparkles { animation: twinkle 1.1s steps(2, end) infinite; }
  .moving .figure { animation: hop 0.18s steps(2, end) infinite; }
  .moving .n-legs, .moving .c-legs { animation: run-feet 0.18s steps(2, end) infinite; }

  @keyframes breathe { 50% { transform: translateY(1px); } }
  @keyframes drift { 50% { opacity: .45; transform: translate(1px, -1px); } }
  @keyframes steam { 0% { opacity: .2; transform: translateY(1px); } 50% { opacity: .9; } 100% { opacity: 0; transform: translateY(-2px); } }
  @keyframes blink { 0%, 92% { transform: none; } 94% { transform: scaleY(.15); } 97% { transform: none; } }
  @keyframes glance { 0%, 55% { transform: none; } 56%, 80% { transform: translateX(-1px); } }
  @keyframes nod { 50% { transform: translateY(1px); } }
  @keyframes flip { 0% { transform: scaleX(1); } 50% { transform: scaleX(-.2); } 100% { transform: scaleX(-1); opacity: 0; } }
  @keyframes drip { 0% { transform: none; opacity: 1; } 100% { transform: translateY(4px); opacity: 0; } }
  @keyframes pop { 50% { opacity: .2; } }
  @keyframes bounce { 50% { transform: translateY(-2px); } }
  @keyframes zap { 50% { opacity: .25; transform: scaleX(.6); } }
  @keyframes run-feet { 50% { transform: translateX(1px); } }
  @keyframes float { 50% { transform: translateY(-2px); } }
  @keyframes shadow { 50% { transform: scaleX(.75); opacity: .6; } }
  @keyframes twinkle { 50% { opacity: .3; } }
  @keyframes hop { 50% { transform: translateY(-2px); } }

  .paused * { animation-play-state: paused !important; }
  @media (prefers-reduced-motion: reduce) { .effort-mascot * { animation: none !important; } }
</style>
