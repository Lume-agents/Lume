<script lang="ts" module>
  export type SettingsIconName =
    | "agents" | "companions" | "detectors" | "interface" | "tour" | "appearance" | "preferences"
    | "shortcuts" | "profiles" | "remote" | "mobile" | "reset"
    | "looks" | "scene" | "colors" | "panels" | "type" | "mascot" | "sun" | "moon" | "auto"
    | "bell" | "pulse" | "shield" | "language" | "bolt";
</script>

<script lang="ts">
  // Filled shapes in two tones, like the toolbar's icons. They move a little while their row or button is pointed at.
  let { name, size = 18 }: { name: SettingsIconName; size?: number } = $props();
</script>

<svg class="settings-icon {name}" width={size} height={size} viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" focusable="false">
  {#if name === "agents"}
    <path class="antenna" d="M12 2.4a1.5 1.5 0 0 1 .9 2.7v2.3h-1.8V5.1a1.5 1.5 0 0 1 .9-2.7z" />
    <rect class="dim" x="4.2" y="7.2" width="15.6" height="12.8" rx="4.2" />
    <rect x="1.6" y="11" width="1.8" height="5.2" rx=".9" /><rect x="20.6" y="11" width="1.8" height="5.2" rx=".9" />
    <g class="eyes"><rect x="7.9" y="11.2" width="2.5" height="4.2" rx="1.25" /><rect x="13.6" y="11.2" width="2.5" height="4.2" rx="1.25" /></g>
  {:else if name === "companions"}
    <path class="dim" d="M5.4 4h7.8a2.6 2.6 0 0 1 2.6 2.6v1.3H9.6A2.7 2.7 0 0 0 6.9 10.6v3.9H5.4a2.6 2.6 0 0 1-2.6-2.6V6.6A2.6 2.6 0 0 1 5.4 4z" />
    <path class="front" fill-rule="evenodd" d="M10.8 9.2h7.8a2.6 2.6 0 0 1 2.6 2.6v5.6a2.6 2.6 0 0 1-2.6 2.6h-7.8a2.6 2.6 0 0 1-2.6-2.6v-5.6a2.6 2.6 0 0 1 2.6-2.6zm.3 2.1a.9.9 0 1 0 0 1.8.9.9 0 0 0 0-1.8z" />
  {:else if name === "detectors"}
    <circle class="dim" cx="12" cy="12" r="9" />
    <path class="sweep" d="M12 12V3a9 9 0 0 1 8.16 5.2z" /><circle class="blip" cx="8.2" cy="14.6" r="1.6" />
  {:else if name === "interface"}
    <rect class="dim" x="3" y="4.5" width="18" height="15" rx="3" /><path d="M6 4.5h12a3 3 0 0 1 3 3v1.7H3V7.5a3 3 0 0 1 3-3z" />
  {:else if name === "tour"}
    <circle class="dim" cx="12" cy="12" r="9" /><path class="needle" d="m16.7 7.3-2.9 6.5-6.5 2.9 2.9-6.5z" />
  {:else if name === "appearance"}
    <path class="dim" d="M12 3.2c-5.1 0-9.2 3.9-9.2 8.8s4.1 8.8 9.2 8.8c1.3 0 2.1-.9 2.1-2 0-.6-.2-1-.5-1.4-.3-.4-.5-.8-.5-1.3 0-1.1.9-1.9 2-1.9h2.2c2.2 0 3.9-1.7 3.9-3.9 0-3.9-4.2-7.1-9.2-7.1z" />
    <circle class="dab" cx="7.3" cy="12.4" r="1.6" /><circle class="dab" cx="9.2" cy="8" r="1.6" /><circle class="dab" cx="13.9" cy="6.9" r="1.6" /><circle class="dab" cx="17.5" cy="10" r="1.6" />
  {:else if name === "preferences"}
    <path class="track" d="M4.2 6.6h15.6M4.2 12h15.6M4.2 17.4h15.6" />
    <circle class="knob right" cx="15.3" cy="6.6" r="2.7" /><circle class="knob left" cx="8.5" cy="12" r="2.7" /><circle class="knob right" cx="13.2" cy="17.4" r="2.7" />
  {:else if name === "shortcuts"}
    <rect class="dim" x="2.4" y="5.6" width="19.2" height="12.8" rx="3.2" />
    <rect class="key" x="5.3" y="8.7" width="2.3" height="2.3" rx=".7" /><rect class="key" x="8.9" y="8.7" width="2.3" height="2.3" rx=".7" /><rect class="key" x="12.5" y="8.7" width="2.3" height="2.3" rx=".7" /><rect class="key" x="16.1" y="8.7" width="2.3" height="2.3" rx=".7" />
    <rect class="key" x="7.6" y="13" width="8.8" height="2.3" rx=".8" />
  {:else if name === "profiles"}
    <path class="dim" d="M3 7.6A2.6 2.6 0 0 1 5.6 5h3.5c.7 0 1.4.3 1.9.8L12.1 7h6.3A2.6 2.6 0 0 1 21 9.6v7a2.6 2.6 0 0 1-2.6 2.6H5.6A2.6 2.6 0 0 1 3 16.6z" />
    <g class="person"><circle cx="12" cy="11.3" r="2.1" /><path d="M8.2 17.2a3.8 3.8 0 0 1 7.6 0z" /></g>
  {:else if name === "remote"}
    <rect class="dim" x="2.6" y="3.6" width="18.8" height="12.6" rx="2.9" />
    <path d="M10.6 16.2h2.8v2.2h2.3a1 1 0 0 1 0 2H8.3a1 1 0 0 1 0-2h2.3z" /><path class="pointer" d="m9.3 6.5 6.3 2.6-2.7 1-1 2.7z" />
  {:else if name === "mobile"}
    <rect class="dim" x="6" y="2.3" width="12" height="19.4" rx="3.2" />
    <rect x="10.3" y="4.3" width="3.4" height="1.2" rx=".6" /><rect class="bubble" x="8.1" y="8" width="5.8" height="2.8" rx="1.3" /><rect class="bubble" x="10.1" y="12.2" width="5.8" height="2.8" rx="1.3" /><rect x="10" y="18.5" width="4" height="1.2" rx=".6" />
  {:else if name === "looks"}
    <g class="brush"><path class="dim" d="M20.3 3.7a2.1 2.1 0 0 0-2.9 0l-7.2 7.7a4.6 4.6 0 0 1 2.4 2.4l7.7-7.2a2.1 2.1 0 0 0 0-2.9z" /><path d="M8.4 12.6a3.3 3.3 0 0 0-3.3 3.3c0 1.7-.9 2.7-2.2 3.1 1.2 1.2 2.9 1.8 4.7 1.8 2.5 0 4.4-1.8 4.4-4.4 0-2.1-1.5-3.8-3.6-3.8z" /></g>
  {:else if name === "scene"}
    <rect class="dim" x="2.8" y="4.3" width="18.4" height="15.4" rx="3.3" />
    <circle class="sunrise" cx="8" cy="9.2" r="1.9" /><path d="m2.8 16 4.3-3.7a1.7 1.7 0 0 1 2.2 0l2.6 2.3 3-3.5a1.7 1.7 0 0 1 2.6 0l3.7 4.3v1a3.3 3.3 0 0 1-3.3 3.3H6.1a3.3 3.3 0 0 1-3.3-3.3z" />
  {:else if name === "colors"}
    <path class="dim" d="M12 2.6c3.6 4 6.7 7.2 6.7 11.2a6.7 6.7 0 0 1-13.4 0c0-4 3.1-7.2 6.7-11.2z" />
    <path class="paint" d="M5.4 12.8c2-1.3 4.2-1 6.4 0s4.5 1.2 6.8.1c.1.3.1.6.1.9a6.7 6.7 0 0 1-13.4 0c0-.3 0-.7.1-1z" />
  {:else if name === "panels"}
    <rect class="dim" x="2.8" y="4.3" width="18.4" height="15.4" rx="3.3" />
    <rect class="panel" x="5" y="6.5" width="5" height="11" rx="1.7" /><rect class="panel" x="12" y="6.5" width="7" height="3.2" rx="1.4" />
  {:else if name === "type"}
    <path fill-rule="evenodd" d="M7.3 5h2.8l4.7 14h-2.7l-1-3.2H6.3L5.3 19H2.6zm1.4 3.2L7 13.5h3.4z" />
    <g class="small"><path fill-rule="evenodd" d="M17.9 10.7a4.2 4.2 0 1 0 0 8.4 4.2 4.2 0 0 0 0-8.4zm0 2.2a2 2 0 1 1 0 4 2 2 0 0 1 0-4z" /><rect x="19.9" y="10.9" width="2.3" height="8.1" rx=".5" /></g>
  {:else if name === "mascot"}
    <g class="head"><path fill-rule="evenodd" d="M4.5 6H6V4.5h12V6h1.5v1.5H21V15h-9v1.5h6v3h-1.5V21H9v-1.5H6V18H4.5z M14.25 8.25h3v3h-3z" /><path class="dim" d="M14.25 8.25h1.5v1.5h-1.5z" /></g>
  {:else if name === "bell"}
    <g class="ring-it"><path class="dim" d="M12 2.8a6.2 6.2 0 0 0-6.2 6.2v3.5l-1.7 2.8a1.4 1.4 0 0 0 1.2 2.1h13.4a1.4 1.4 0 0 0 1.2-2.1l-1.7-2.8V9A6.2 6.2 0 0 0 12 2.8z" /><path d="M9.3 18.9h5.4a2.7 2.7 0 0 1-5.4 0z" /></g><circle cx="17.6" cy="5.6" r="2.7" />
  {:else if name === "pulse"}
    <rect class="dim" x="2.8" y="4.3" width="18.4" height="15.4" rx="4" /><path class="thread" d="M5.8 12.6h2.7l1.9-4.3 3.1 7.5 1.9-3.2h2.8" />
  {:else if name === "shield"}
    <path class="dim" d="M11.3 2.7a2 2 0 0 1 1.4 0l5.2 1.9a2 2 0 0 1 1.3 1.9v4.6c0 4.3-2.5 7.9-6.4 10a1.7 1.7 0 0 1-1.6 0c-3.9-2.1-6.4-5.7-6.4-10V6.5a2 2 0 0 1 1.3-1.9z" /><path class="thread" d="m8.6 11.9 2.4 2.4 4.5-4.7" />
  {:else if name === "language"}
    <circle class="dim" cx="12" cy="12" r="9.2" /><path class="thread thin" d="M3.4 12h17.2M12 2.8c2.6 2.5 3.9 5.6 3.9 9.2s-1.3 6.7-3.9 9.2c-2.6-2.5-3.9-5.6-3.9-9.2s1.3-6.7 3.9-9.2z" />
  {:else if name === "bolt"}
    <circle class="dim" cx="12" cy="12" r="9.2" /><path class="strike" d="M13.6 5.1 7.4 12.9a.6.6 0 0 0 .5 1h3.4l-.9 4.7c-.1.6.6.9 1 .5l6.2-7.8a.6.6 0 0 0-.5-1h-3.4l.9-4.7c.1-.6-.6-.9-1-.5z" />
  {:else if name === "sun"}
    <circle cx="12" cy="12" r="4.4" /><path class="rays" d="M12 2.9v2M12 19.1v2M2.9 12h2M19.1 12h2M5.57 5.57l1.41 1.41M17.02 17.02l1.41 1.41M5.57 18.43l1.41-1.41M17.02 6.98l1.41-1.41" />
  {:else if name === "moon"}
    <path class="crescent" d="M20 14.5A8.3 8.3 0 1 1 9.5 4a6.8 6.8 0 0 0 10.5 10.5z" /><path class="dim star" d="m17.3 3.6.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z" />
  {:else if name === "auto"}
    <g class="halves"><path class="dim" d="M12 3a9 9 0 0 0 0 18z" /><path d="M12 3a9 9 0 0 1 0 18z" /></g>
  {:else}
    <g class="turn"><path class="track ring" d="M5.6 13.4a6.8 6.8 0 1 0 2.2-6.5" /><path d="M4.2 3.6v6h6z" /></g>
  {/if}
</svg>

<style>
  .settings-icon { display: block; flex: 0 0 auto; overflow: visible; }
  .dim { fill-opacity: var(--settings-icon-dim, .5); }
  .small { opacity: var(--settings-icon-dim, .5); }
  .track, .rays { fill: none; stroke: currentColor; stroke-width: 2.4; stroke-linecap: round; stroke-opacity: var(--settings-icon-dim, .5); }
  .rays { stroke-width: 2.2; }
  .ring { stroke-width: 2.6; }
  .thread { fill: none; stroke: currentColor; stroke-width: 2.1; stroke-linecap: round; stroke-linejoin: round; }
  .thin { stroke-width: 1.7; }
  g, path, rect, circle { transform-box: fill-box; transform-origin: center; transition: transform 260ms cubic-bezier(.34, 1.56, .64, 1); }
  .sweep, .needle, .rays, .halves, .turn { transform-box: view-box; transform-origin: 12px 12px; transition-duration: 620ms; transition-timing-function: cubic-bezier(.16, 1, .3, 1); }
  .settings-icon.appearance .dab:nth-of-type(2), .key:nth-of-type(3), .bubble:nth-of-type(4) { transition-delay: 45ms; }
  .settings-icon.appearance .dab:nth-of-type(3), .key:nth-of-type(4) { transition-delay: 90ms; }
  .settings-icon.appearance .dab:nth-of-type(4), .key:nth-of-type(5) { transition-delay: 135ms; }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .antenna { transform: translateY(-1px); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .front { transform: translate(1px, 1px); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .sweep { transform: rotate(360deg); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .needle { transform: rotate(180deg); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .dab { transform: scale(1.22); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .knob.right { transform: translateX(-4px); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .knob.left { transform: translateX(5px); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .key { transform: translateY(.9px); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .person { transform: translateY(-1px); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .pointer { transform: translate(1.5px, 1px); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .bubble { transform: translateY(-1px); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .brush { transform: rotate(-9deg) translate(-.5px, .5px); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .sunrise { transform: translate(1px, -1.5px); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .paint { transform: translateY(-1.2px); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .panel { transform: translateX(-.7px); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .small { transform: translateX(.7px) scale(1.08); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .head { transform: rotate(-7deg) translateY(-1px); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .rays { transform: rotate(45deg); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .ring-it { transform: rotate(9deg); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .strike { transform: scale(1.12); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .crescent { transform: rotate(-12deg); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .star { transform: scale(1.3); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .halves { transform: rotate(180deg); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .turn { transform: rotate(-360deg); }
  :global(:is(button, summary, a):is(:hover, :focus-visible)) .eyes { animation: icon-blink 460ms ease 1; }
  @keyframes icon-blink { 0%, 100% { transform: scaleY(1); } 45%, 55% { transform: scaleY(.12); } }
  @media (prefers-reduced-motion: reduce) { g, path, rect, circle { transition: none; animation: none !important; transform: none !important; } }
</style>
