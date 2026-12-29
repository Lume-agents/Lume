<script lang="ts">
  /** A heartbeat line, the sign of something being watched. While it is `live`, a light runs along it, a few steps a second. */
  let { size = 16, live = false }: { size?: number; live?: boolean } = $props();
</script>

<svg class="monitor-pulse" class:live viewBox="0 0 16 16" width={size} height={size} fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
  <path class="line" d="M1.2 8.4h2.9L6.1 3.6l3.3 8.8 1.9-4h3.5" />
  {#if live}<path class="light" d="M1.2 8.4h2.9L6.1 3.6l3.3 8.8 1.9-4h3.5" pathLength="100" />{/if}
</svg>

<style>
  .monitor-pulse { display: block; }
  .live .line { opacity: .35; }
  .light { stroke-dasharray: 26 100; stroke-dashoffset: 26; animation: monitor-pulse 2.4s steps(16) infinite; }
  @keyframes monitor-pulse { to { stroke-dashoffset: -100; } }
  @media (prefers-reduced-motion: reduce) { .live .line { opacity: 1; } .light { display: none; } }
</style>
