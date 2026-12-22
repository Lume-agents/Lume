<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { MascotVariant } from "$lib/effortMood";
  import { followMascotChoice, mascotChoice } from "$lib/mascotChoice.svelte";

  type MascotStatus =
    | "idle"
    | "running"
    | "permission_required"
    | "completed"
    | "failed"
    | "waiting_for_input";
  type VisualStatus = MascotStatus | "awake";
  type TransitionPhase =
    | "steady"
    | "waking"
    | "shifting"
    | "arriving"
    | "settling"
    | "falling-asleep";

  let {
    status = "idle",
    size = 30,
    awake = false,
    variant,
  }: {
    status?: MascotStatus;
    size?: number;
    awake?: boolean;
    /** Which mascot to draw; follows the choice in Appearance when left out. */
    variant?: MascotVariant;
  } = $props();

  const drawn = $derived<MascotVariant>(variant ?? mascotChoice.variant);

  const targetStatus = $derived<VisualStatus>(status === "idle" && awake ? "awake" : status);
  let displayStatus = $state<VisualStatus>("idle");
  let phase = $state<TransitionPhase>("steady");
  let motionActive = $state(true);

  // A gate stands in front of the mascot while a permission waits; once answered, its arm swings up
  // and stays up for a moment as the mascot moves on.
  let gateOpening = $state(false);
  let gateTimer: ReturnType<typeof setTimeout> | undefined;
  let lastStatus: VisualStatus = "idle";
  $effect(() => {
    const next = displayStatus;
    if (lastStatus === "permission_required" && next !== "permission_required") {
      gateOpening = true;
      clearTimeout(gateTimer);
      gateTimer = setTimeout(() => (gateOpening = false), 900);
    } else if (next === "permission_required") {
      gateOpening = false;
      clearTimeout(gateTimer);
    }
    lastStatus = next;
  });
  const gated = $derived(displayStatus === "permission_required" || gateOpening);

  onMount(() => {
    followMascotChoice();
    const updateMotion = () => {
      motionActive = document.visibilityState === "visible" && document.hasFocus();
    };
    updateMotion();
    window.addEventListener("focus", updateMotion);
    window.addEventListener("blur", updateMotion);
    document.addEventListener("visibilitychange", updateMotion);
    return () => {
      clearTimeout(gateTimer);
      window.removeEventListener("focus", updateMotion);
      window.removeEventListener("blur", updateMotion);
      document.removeEventListener("visibilitychange", updateMotion);
    };
  });

  $effect(() => {
    const next = targetStatus;
    const current = untrack(() => displayStatus);
    if (next === current && untrack(() => phase) === "steady") return;

    const timers: ReturnType<typeof setTimeout>[] = [];
    const later = (delay: number, action: () => void) => {
      timers.push(setTimeout(action, delay));
    };

    if (current === "idle" && next !== "idle") {
      phase = "waking";
      later(260, () => {
        displayStatus = next;
        phase = "arriving";
      });
      later(520, () => (phase = "steady"));
    } else if (next === "idle") {
      phase = "settling";
      later(240, () => {
        displayStatus = "idle";
        phase = "falling-asleep";
      });
      later(560, () => (phase = "steady"));
    } else {
      phase = "shifting";
      later(170, () => {
        displayStatus = next;
        phase = "arriving";
      });
      later(430, () => (phase = "steady"));
    }

    return () => timers.forEach(clearTimeout);
  });
</script>

<span
  class="mascot status-{displayStatus} phase-{phase}"
  class:motion-paused={!motionActive}
  style:--mascot-size={`${size}px`}
  aria-hidden="true"
>
  <svg viewBox="0 0 32 32" shape-rendering="crispEdges">
    {#if drawn === "new"}
      <g class="dino new">
        {#if displayStatus === "idle"}
          <!-- Curled up on the ground, eye shut. -->
          <rect class="n-dark" x="6" y="25" width="3" height="3" />
          <rect class="n-body" x="8" y="23" width="16" height="5" />
          <rect class="n-ink" x="19" y="27" width="4" height="1" />
          <rect class="n-high" x="10" y="14" width="13" height="1" />
          <rect class="n-light" x="9" y="15" width="15" height="7" />
          <rect class="n-light" x="24" y="18" width="1" height="3" />
          <rect class="n-shade" x="9" y="15" width="1" height="9" />
          <rect class="n-ink" x="13" y="22" width="12" height="1" />
          <path class="n-ink" d="M17 18h1v1h2v-1h1v1h-1v1h-2v-1h-1z" />
        {:else}
          <g class="feet">
            <rect class="n-body" x="11" y="26" width="4" height="3" />
            <rect class="n-body" x="17" y="26" width="4" height="3" />
            <rect class="n-ink" x="11" y="28" width="4" height="1" />
            <rect class="n-ink" x="17" y="28" width="4" height="1" />
          </g>
          <rect class="n-body" x="10" y="20" width="12" height="6" />
          <rect class="n-dark" x="10" y="20" width="2" height="6" />
          {#if displayStatus === "completed"}
            <g class="arms-up">
              <path class="n-shade" d="M8 20h2v3H8zM6 17h2v3H6zM5 14h2v3H5z" />
              <path class="n-high" d="M5 14h2v1H5z" />
              <path class="n-shade" d="M22 20h2v3h-2zM24 19h2v1h-2zM25 16h2v3h-2zM26 13h2v3h-2z" />
              <path class="n-high" d="M26 13h2v1h-2z" />
            </g>
          {:else}
            <rect class="n-dark" x="9" y="22" width="1" height="3" />
            <rect class="n-dark" x="22" y="22" width="2" height="2" />
          {/if}
          <g class="head">
            <rect class="n-high" x="10" y="9" width="13" height="1" />
            <rect class="n-light" x="9" y="10" width="15" height="9" />
            <rect class="n-light" x="24" y="15" width="1" height="3" />
            <rect class="n-shade" x="9" y="10" width="1" height="13" />
            <rect class="n-ink" x="13" y="19" width="12" height="1" />
            <rect class="n-tooth" x="20" y="20" width="1" height="1" />
            {#if displayStatus === "completed"}
              <!-- Eye squeezed into a happy arc. -->
              <path class="n-ink" d="M17 14h1v-1h2v1h1v1h-1v-1h-2v1h-1z" />
            {:else if displayStatus === "failed"}
              <!-- Crossed-out eye and a wobbly mouth. -->
              <path class="n-ink" d="M17 12h1v1h-1zM20 12h1v1h-1zM18 13h2v2h-2zM17 15h1v1h-1zM20 15h1v1h-1z" />
              <rect class="n-light" x="15" y="19" width="2" height="1" />
              <rect class="n-light" x="21" y="19" width="2" height="1" />
            {:else}
              <g class="eye">
                <rect class="n-eye" x="17" y="12" width="4" height="4" />
                <rect
                  class="n-pupil pupil"
                  x={displayStatus === "waiting_for_input" ? 18 : 19}
                  y={displayStatus === "waiting_for_input" ? 12 : displayStatus === "permission_required" ? 14 : 13}
                  width="2"
                  height="2"
                />
              </g>
              {#if displayStatus === "running"}
                <!-- Focused brow. -->
                <rect class="n-ink" x="17" y="11" width="4" height="1" />
              {:else if displayStatus === "waiting_for_input" || displayStatus === "permission_required"}
                <!-- Raised brow. -->
                <path class="n-ink" d="M16 10h2v1h-2zM18 9h3v1h-3z" />
              {/if}
            {/if}
          </g>
        {/if}
      </g>
      {#if displayStatus === "failed"}
        <path class="sweat" d="M7 11h1v1h1v2H6v-2h1z" />
      {/if}
    {:else}
    <g class="dino">
      <path
        class="body"
        d="M4 16h3v-2h3V9h3V6h11v2h3v8h-9v2h4v4h-5v4h-4v-5h-3v5H7v-5H5v-2H3v-4h1z"
      />
      <path class="belly" d="M10 15h3v2h5v3h-8z" />
      <rect class="snout" x="23" y="13" width="4" height="2" />

      {#if displayStatus === "idle"}
        <rect class="face" x="21" y="10" width="4" height="1" />
      {:else if displayStatus === "failed"}
        <path class="face" d="M21 9h1v1h1V9h1v3h-1v-1h-1v1h-1z" />
        <path class="mouth" d="M22 14h1v-1h3v1h-1v1h-3z" />
      {:else}
        <rect class="eye-light" x="21" y="9" width="3" height="3" />
        <rect class="face" x="23" y="9" width="1" height="2" />
        {#if displayStatus === "completed"}
          <path class="mouth" d="M22 13h1v1h3v-1h1v2h-1v1h-3v-1h-1z" />
        {/if}
      {/if}

      <g class="feet">
        <rect x="7" y="25" width="5" height="2" />
        <rect x="13" y="25" width="5" height="2" />
      </g>
    </g>
    {/if}

    {#if gated}
      <!-- A parking gate: the striped arm blocks the way until the permission is answered. -->
      <g class="gate" class:open={gateOpening}>
        <rect class="gate-post" x="28" y="19" width="2" height="10" />
        <rect class="gate-base" x="27" y="28" width="4" height="1" />
        <g class="gate-arm">
          <rect class="gate-stripe" x="6" y="20" width="24" height="2" />
          <path class="gate-band" d="M8 20h3v2H8zM14 20h3v2h-3zM20 20h3v2h-3zM26 20h2v2h-2z" />
          <rect class="gate-tip" x="5" y="20" width="1" height="2" />
        </g>
        <rect class="gate-cap" x="28" y="18" width="2" height="2" />
      </g>
    {/if}

    {#if displayStatus === "idle"}
      <g class="sleep-pixels" transform={drawn === "new" ? "translate(-1 8)" : undefined}>
        <path d="M24 3h5v1h-3v1h3v1h-5V5h2V4h-2z" />
        <path d="M27 0h3v1h-1v1h1v1h-3V2h1V1h-1z" />
      </g>
    {:else if displayStatus === "running"}
      <g class="motion-pixels">
        <rect x="1" y="22" width="3" height="2" />
        <rect x="3" y="26" width="2" height="1" />
      </g>
    {:else if displayStatus === "completed"}
      <path class="state-pixels success" d="M26 2h2v2h2v2h-2v2h-2V6h-2V4h2z" />
    {:else if displayStatus === "failed"}
      <path class="state-pixels failure" d="M26 2h2v4h-2zm0 5h2v2h-2z" />
    {:else if displayStatus === "permission_required"}
      <path class="state-pixels attention" d={drawn === "new" ? "M14 0h3v6h-3zm0 7h3v1h-3z" : "M26 1h3v6h-3zm0 7h3v3h-3z"} />
    {:else if displayStatus === "waiting_for_input"}
      <path class="state-pixels waiting" d="M25 2h4v1h1v3h-1v1h-1v2h-2V6h2V4h-3zm1 8h2v2h-2z" />
    {/if}
  </svg>
</span>

<style>
  .mascot {
    --mascot-color: #8b9490;
    position: relative;
    width: var(--mascot-size);
    height: var(--mascot-size);
    display: inline-grid;
    flex: 0 0 auto;
    place-items: center;
    contain: layout style;
    color: #263d35;
  }

  svg { width: 100%; height: 100%; display: block; overflow: visible; stroke: none !important; stroke-width: 0 !important; }
  svg * { stroke: none !important; stroke-width: 0 !important; }
  .body { fill: var(--mascot-color); transition: fill 280ms ease; }
  .belly { fill: rgba(255, 255, 255, 0.34); transition: fill 280ms ease; }
  .snout { fill: rgba(24, 48, 39, 0.16); }
  .face,
  .mouth,
  .feet { fill: currentColor; }
  .eye-light { fill: #f8fbf9; }
  .sleep-pixels { fill: #828b87; animation: sleep-float 2.4s steps(3, end) infinite; }
  .motion-pixels { fill: #6695bd; animation: dust 600ms steps(2, end) infinite; }
  .state-pixels { transform-origin: center; }
  .success { fill: #858f8b; animation: sparkle 1.25s steps(2, end) infinite; }
  .failure { fill: #bd625f; animation: alert-pop 1.3s steps(2, end) infinite; }
  .attention { fill: #c88336; animation: alert-pop 900ms steps(2, end) infinite; }
  .waiting { fill: #6386ad; animation: question-bob 1.5s steps(2, end) infinite; }

  .status-idle { --mascot-color: #8b9490; }
  .status-idle .dino { animation: breathe 2.4s steps(2, end) infinite; }
  .status-awake { --mascot-color: #63a57d; }
  .status-awake .dino { animation: look-around 2.8s steps(2, end) infinite; }
  .status-running { --mascot-color: #5f91b9; }
  .status-running .dino { animation: run 520ms steps(2, end) infinite; }
  .status-running .feet { animation: feet-run 260ms steps(2, end) infinite; transform-origin: center; }
  .status-permission_required { --mascot-color: #cb8b45; }
  .status-permission_required .dino { animation: listen 1s steps(2, end) infinite; }
  .status-completed { --mascot-color: #63a57d; }
  .status-completed .dino { animation: settle 1.5s steps(2, end) infinite; }
  .status-failed { --mascot-color: #bd6965; }
  .status-failed .dino { animation: shake 1.4s steps(2, end) infinite; }
  .status-waiting_for_input { --mascot-color: #c79a42; }
  .status-waiting_for_input .dino { animation: listen 1.7s steps(2, end) infinite; }

  /* The new mascot keeps its own greens; a sleeping one goes a little grey. */
  .mascot {
    --n-high: #a8e2b0;
    --n-light: #7cc985;
    --n-shade: #5aa866;
    --n-body: #3b8049;
    --n-dark: #2c6a3a;
    --n-ink: #173f24;
  }
  .status-idle { --n-light: #86b98d; --n-high: #a5ceaa; --n-shade: #6c9c73; }
  /* Blue while working, amber while a permission waits, red after an error. */
  .status-running { --n-high: #b3dbf6; --n-light: #7db5e3; --n-shade: #5b93c6; --n-body: #3b6f9e; --n-dark: #2c5680; --n-ink: #142d47; }
  .status-permission_required { --n-high: #f8d9a4; --n-light: #ecb661; --n-shade: #d29442; --n-body: #a96d27; --n-dark: #87541b; --n-ink: #45290b; }
  .status-failed { --n-high: #f5b3ae; --n-light: #e2807a; --n-shade: #c7605a; --n-body: #9d403c; --n-dark: #7f302d; --n-ink: #431514; }
  .n-high, .n-light, .n-shade, .n-body, .n-dark, .n-ink { transition: fill 280ms ease; }
  .n-high { fill: var(--n-high); }
  .n-light { fill: var(--n-light); }
  .n-shade { fill: var(--n-shade); }
  .n-body { fill: var(--n-body); }
  .n-dark { fill: var(--n-dark); }
  .n-ink { fill: var(--n-ink); }
  .n-eye, .n-tooth { fill: #f4fbf6; }
  .n-pupil { fill: #0f2418; }
  .sweat { fill: #7cc8f0; animation: drip 1.4s steps(3, end) infinite; }
  .status-awake .new .pupil { animation: glance 2.8s steps(1, end) infinite; }
  .status-completed .new .arms-up { animation: cheer 0.9s steps(2, end) infinite; }
  .status-waiting_for_input .new .head { animation: tilt 1.7s steps(2, end) infinite; transform-box: fill-box; transform-origin: 50% 100%; }

  /* Waiting at the gate: the striped arm crosses in front of the mascot until the permission is answered. */
  .gate-post { fill: #6b7470; }
  .gate-base { fill: #4b524f; }
  .gate-cap, .gate-tip { fill: #c88336; }
  .gate-stripe { fill: #f2efe6; }
  .gate-band { fill: #d4574c; }
  .gate-arm { transform-box: view-box; transform-origin: 29px 21px; transition: transform 420ms steps(4, end); }
  .gate.open .gate-arm { transform: rotate(80deg); }
  .gate.open { animation: gate-away 900ms steps(3, end) forwards; }

  .phase-waking { --mascot-color: #63a57d; }
  .phase-waking .dino { animation: wake-up 260ms steps(3, end) both; }
  .phase-waking .sleep-pixels { animation: sleep-away 200ms steps(2, end) both; }
  .phase-shifting .dino { animation: anticipate 170ms ease both; }
  .phase-arriving .dino { animation: arrive 260ms cubic-bezier(0.22, 1, 0.36, 1) both; }
  .phase-settling .dino { animation: settle 240ms ease both; }
  .phase-falling-asleep .dino { animation: doze-off 320ms steps(3, end) both; }
  .phase-falling-asleep .sleep-pixels { animation: sleep-in 320ms steps(3, end) both; }

  @keyframes breathe { 50% { transform: translateY(1px); } }
  @keyframes sleep-float { 50% { opacity: 0.45; transform: translate(1px, -1px); } }
  @keyframes look-around { 40% { transform: translateX(1px); } 70% { transform: translateX(-1px); } }
  @keyframes run { 50% { transform: translateY(-2px); } }
  @keyframes feet-run { 50% { transform: translateX(2px); } }
  @keyframes dust { 50% { opacity: 0.25; transform: translateX(-2px); } }
  @keyframes listen { 50% { transform: rotate(-2deg) translateY(-1px); } }
  @keyframes celebrate { 35% { transform: translateY(-3px) rotate(-2deg); } }
  @keyframes shake { 25% { transform: translateX(-1px); } 50% { transform: translateX(1px); } }
  @keyframes sparkle { 50% { opacity: 0.35; transform: scale(0.7); } }
  @keyframes alert-pop { 50% { transform: translateY(-1px) scale(1.12); } }
  @keyframes question-bob { 50% { transform: translateY(-2px); } }
  @keyframes wake-up { 0% { transform: translateY(1px) scaleY(0.96); } 70% { transform: translateY(-2px) scaleY(1.04); } 100% { transform: none; } }
  @keyframes sleep-away { to { opacity: 0; transform: translate(2px, -3px); } }
  @keyframes anticipate { 50% { transform: translateY(1px) scale(0.96); } }
  @keyframes arrive { 0% { transform: translateY(2px) scale(0.94); } 65% { transform: translateY(-1px) scale(1.03); } 100% { transform: none; } }
  @keyframes settle { 60% { transform: translateY(1px) scaleY(0.96); } }
  @keyframes doze-off { from { transform: translateY(-1px); } to { transform: translateY(1px) scaleY(0.97); } }
  @keyframes glance { 0%, 55% { transform: none; } 56%, 80% { transform: translateX(-1px); } }
  @keyframes cheer { 50% { transform: translateY(-1px); } }
  @keyframes tilt { 50% { transform: rotate(-4deg); } }
  @keyframes drip { 0% { transform: none; opacity: 1; } 100% { transform: translateY(4px); opacity: 0; } }
  @keyframes gate-away { 0%, 70% { opacity: 1; } 100% { opacity: 0; } }
  @keyframes sleep-in { from { opacity: 0; transform: translate(-2px, 2px); } to { opacity: 1; transform: none; } }

  :global(.dark) .mascot { color: #20322c; }
  :global(.dark) .belly { fill: rgba(255, 255, 255, 0.22); }
  :global(.dark) .eye-light { fill: #eaf2ee; }

  .mascot.motion-paused * { animation-play-state: paused !important; }

  @media (prefers-reduced-motion: reduce) {
    .mascot *,
    .mascot { animation: none !important; transition: none !important; }
  }
</style>
