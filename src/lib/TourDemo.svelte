<script lang="ts" module>
  export type TourDemoName = "orb-approve" | "orb-dock" | "orb-capsule" | "panes" | "diff" | "handoff" | "build" | "phone" | "scene";
</script>

<script lang="ts">
  import type { Language } from "$lib/i18n";

  // Small looping drawings of a gesture, in the colors in use, so they never show an older Lume.
  let { name, language = "en" } = $props<{ name: TourDemoName; language?: Language }>();
  const pt = $derived(language === "pt-BR");
</script>

<div class="demo demo-{name}" aria-hidden="true">
  {#if name === "orb-approve"}
    <div class="panel">
      <div class="bar"><i class="dino"></i><b></b></div>
      {#each [0, 1, 2] as row (row)}
        <div class="row row-{row}"><i class="avatar"></i><span><b></b><small></small></span><em class="state"></em></div>
      {/each}
      <div class="ask">
        <strong>{pt ? "Claude Code quer executar" : "Claude Code wants to run"}</strong>
        <code>$ npm test -- auth</code>
        <span class="buttons"><i>{pt ? "Negar" : "Deny"}</i><i class="allow">{pt ? "Permitir" : "Allow"}</i></span>
      </div>
    </div>
    <i class="cursor"></i>
  {:else if name === "orb-dock"}
    {#each [0, 1, 2] as pane (pane)}
      <div class="term term-{pane}">
        <div class="term-bar"><i></i><b></b></div>
        <span class="line l1"></span><span class="line l2"></span><span class="line l3"></span>
      </div>
    {/each}
    <i class="link link-0"></i><i class="link link-1"></i>
    <i class="baton"></i>
  {:else if name === "panes"}
    <div class="window">
      <div class="side">{#each [0, 1, 2] as row (row)}<span class="chip chip-{row}"><i class="avatar"></i><b></b></span>{/each}</div>
      <div class="chat chat-a"><span class="line l1"></span><span class="line l2"></span><span class="line l3"></span><i class="box"></i></div>
      <div class="chat chat-b"><span class="line l3"></span><span class="line l1"></span><span class="line l2"></span><i class="box"></i></div>
    </div>
    <span class="chip carried"><i class="avatar"></i><b></b></span>
    <i class="cursor"></i>
  {:else if name === "diff"}
    <div class="sheet">
      <span class="step"><i></i>npm run check</span>
      <span class="step file"><i></i>Navigation.svelte<em>+3</em><em class="less">−1</em></span>
      <div class="lines">
        <code>&lt;nav class="menu"&gt;</code>
        <code class="del">− &lt;ul&gt;</code>
        <code class="add">+ &lt;button&gt;Menu&lt;/button&gt;</code>
        <code class="add">+ &lt;ul hidden=&#123;!isOpen&#125;&gt;</code>
      </div>
    </div>
    <i class="cursor"></i>
  {:else if name === "handoff" || name === "build"}
    <i class="wire wire-0"></i><i class="wire wire-1"></i>
    {#each pt ? ["Planejar", "Implementar", "Revisar"] : ["Plan", "Build", "Review"] as role, card (card)}
      <div class="card card-{card}"><i class="avatar"></i><strong>{role}</strong><b></b><em class="state"></em></div>
    {/each}
    {#if name === "handoff"}<i class="parcel"></i>{:else}<i class="cursor"></i>{/if}
  {:else if name === "phone"}
    <div class="desk"><div class="desk-bar"></div><span class="line l1"></span><span class="line l2"></span><span class="line l3"></span></div>
    {#each [0, 1, 2] as dot (dot)}<i class="signal signal-{dot}"></i>{/each}
    <div class="handset">
      <i class="notch"></i>
      <span class="line l1"></span><span class="line l2"></span>
      <div class="request"><strong>{pt ? "Precisa de você" : "Needs you"}</strong><i>{pt ? "Permitir" : "Allow"}</i></div>
    </div>
  {:else if name === "scene"}
    <div class="sky"><i class="moon"></i>{#each [0, 1, 2, 3, 4, 5] as star (star)}<i class="star star-{star}"></i>{/each}<i class="hill hill-back"></i><i class="hill hill-front"></i><i class="fire"></i></div>
    <div class="glass"><span class="line l1"></span><span class="line l2"></span><span class="line l3"></span><i class="box"></i></div>
  {:else}
    <div class="shell">
      <div class="panel-lines"><b></b><b></b><b></b></div>
      <i class="dino"></i>
      <i class="badge">1</i>
    </div>
    <span class="caption">{pt ? "Precisa de você" : "Needs you"}</span>
  {/if}
</div>

<style>
  .demo { --c-accent: var(--tour-accent, #4fae7e); --c-line: var(--tour-line, rgba(205, 222, 213, .14)); --c-raised: var(--tour-raised, #1f2924); --c-muted: var(--tour-muted, #9aaba2); --c-strong: var(--tour-strong, #eef5f1); --c-amber: #d8a24a;
    position: relative; width: 100%; aspect-ratio: 16 / 9; overflow: hidden; border-radius: 15px 15px 0 0; border-bottom: 1px solid var(--c-line);
    background: radial-gradient(circle at 30% 20%, color-mix(in srgb, var(--c-accent) 16%, transparent), transparent 55%), radial-gradient(circle at 80% 90%, color-mix(in srgb, var(--c-amber) 12%, transparent), transparent 50%), color-mix(in srgb, var(--c-raised) 55%, #0b120e); }
  .demo :global(*) { box-sizing: border-box; }
  b, small, i, em { display: block; }

  /* Approving a permission from the Orb. */
  .panel { position: absolute; left: 50%; top: 9%; width: 46%; height: 82%; padding: 6px; border: 1px solid var(--c-line); border-radius: 12px; background: var(--c-raised); box-shadow: 0 10px 26px rgba(0, 0, 0, .35); transform: translateX(-50%); }
  .bar { height: 14%; display: flex; align-items: center; gap: 6px; padding: 0 4px; border-bottom: 1px solid var(--c-line); }
  .bar b { width: 34%; height: 5px; border-radius: 3px; background: var(--c-muted); opacity: .5; }
  .dino { width: 12px; height: 10px; border-radius: 3px 5px 2px 2px; background: #5d93c4; }
  .row { height: 22%; margin-top: 4%; display: flex; align-items: center; gap: 6px; padding: 0 4px; border-radius: 7px; }
  .avatar { width: 18px; height: 18px; flex: 0 0 auto; border-radius: 6px; background: color-mix(in srgb, var(--c-accent) 40%, #e8efe9); }
  .row-1 .avatar { background: #e2c66d; }
  .row-2 .avatar { background: #b49ae8; }
  .row span { flex: 1; display: grid; gap: 4px; }
  .row span b { width: 70%; height: 5px; border-radius: 3px; background: var(--c-strong); opacity: .7; }
  .row span small { width: 45%; height: 4px; border-radius: 3px; background: var(--c-muted); opacity: .5; }
  .state { width: 7px; height: 7px; border-radius: 50%; background: var(--c-accent); }
  .row-2 { animation: needs 6s infinite; }
  .row-2 .state { animation: state 6s infinite; }
  .ask { position: absolute; left: 6%; right: 6%; bottom: 7%; padding: 7px 8px; display: grid; gap: 5px; border: 1px solid color-mix(in srgb, var(--c-amber) 50%, var(--c-line)); border-radius: 9px; background: color-mix(in srgb, var(--c-raised) 92%, var(--c-amber)); box-shadow: 0 8px 20px rgba(0, 0, 0, .4); opacity: 0; transform: translateY(8px); animation: ask 6s infinite; }
  .ask strong { color: var(--c-amber); font: 700 10px/1.2 var(--lume-font-ui, Inter, sans-serif); }
  .ask code { padding: 3px 5px; border-radius: 4px; color: var(--c-strong); background: rgba(0, 0, 0, .28); font: 10px/1.3 var(--lume-font-code, monospace); }
  .buttons { display: flex; gap: 4px; }
  .buttons i { padding: 3px 6px; border-radius: 5px; color: var(--c-muted); background: rgba(255, 255, 255, .06); font: 700 10px/1 var(--lume-font-ui, Inter, sans-serif); font-style: normal; }
  .buttons .allow { color: #0d1a13; background: var(--c-accent); animation: press 6s infinite; }
  .cursor { position: absolute; left: 70%; top: 92%; width: 14px; height: 14px; clip-path: polygon(0 0, 100% 62%, 58% 66%, 78% 100%, 62% 100%, 42% 70%, 0 92%); background: #f7faf5; filter: drop-shadow(0 1px 1px #000); animation: cursor 6s infinite; }
  @keyframes needs { 0%, 18% { background: transparent; } 24%, 62% { background: color-mix(in srgb, var(--c-amber) 16%, transparent); } 70%, 100% { background: transparent; } }
  @keyframes state { 0%, 18% { background: #7aa7d8; } 24%, 64% { background: var(--c-amber); box-shadow: 0 0 0 3px color-mix(in srgb, var(--c-amber) 25%, transparent); } 70%, 100% { background: var(--c-accent); } }
  @keyframes ask { 0%, 26% { opacity: 0; transform: translateY(8px); } 32%, 62% { opacity: 1; transform: none; } 68%, 100% { opacity: 0; transform: translateY(6px); } }
  @keyframes cursor { 0%, 34% { left: 76%; top: 96%; } 52% { left: 50%; top: 82%; } 56% { left: 50%; top: 82%; transform: scale(.82); } 60%, 100% { left: 50%; top: 82%; transform: scale(1); opacity: 1; } 72%, 100% { opacity: 0; } }
  @keyframes press { 0%, 54% { filter: none; } 56% { filter: brightness(1.35); transform: scale(.94); } 60%, 100% { filter: none; transform: none; } }

  /* Terminals docking into a workflow, the work passing along. */
  .term { position: absolute; top: 24%; width: 26%; height: 54%; padding: 5px; border: 1px solid var(--c-line); border-radius: 9px; background: var(--c-raised); box-shadow: 0 8px 20px rgba(0, 0, 0, .35); animation: 6.5s infinite cubic-bezier(.2, .8, .2, 1); }
  .term-0 { left: 11%; animation-name: dock-0; }
  .term-1 { left: 37%; animation-name: dock-1; }
  .term-2 { left: 63%; animation-name: dock-2; }
  .term-bar { height: 16%; display: flex; align-items: center; gap: 4px; border-bottom: 1px solid var(--c-line); }
  .term-bar i { width: 9px; height: 9px; border-radius: 3px; background: color-mix(in srgb, var(--c-accent) 50%, #e8efe9); }
  .term-1 .term-bar i { background: #8fc0ea; }
  .term-2 .term-bar i { background: #e2c66d; }
  .term-bar b { width: 46%; height: 4px; border-radius: 2px; background: var(--c-muted); opacity: .5; }
  .line { display: block; height: 4px; margin-top: 9%; border-radius: 2px; background: var(--c-muted); opacity: .35; }
  .l1 { width: 80%; } .l2 { width: 60%; } .l3 { width: 70%; }
  .link { position: absolute; top: calc(51% - 3px); width: 6px; height: 6px; border-radius: 50%; background: var(--c-accent); box-shadow: 0 0 0 3px color-mix(in srgb, var(--c-accent) 25%, transparent); opacity: 0; animation: link 6.5s infinite; }
  .link-0 { left: calc(37% - 3px); }
  .link-1 { left: calc(63% - 3px); }
  .baton { position: absolute; top: calc(51% - 4px); left: 24%; width: 8px; height: 8px; border-radius: 50%; background: #f2f7f4; box-shadow: 0 0 10px var(--c-accent); opacity: 0; animation: baton 6.5s infinite; }
  @keyframes dock-0 { 0%, 8% { transform: translate(-14%, -22%) rotate(-7deg); } 30%, 100% { transform: none; } }
  @keyframes dock-1 { 0%, 8% { transform: translate(6%, 26%) rotate(5deg); } 30%, 100% { transform: none; } }
  @keyframes dock-2 { 0%, 8% { transform: translate(18%, -16%) rotate(8deg); } 30%, 100% { transform: none; } }
  @keyframes link { 0%, 30% { opacity: 0; } 36%, 92% { opacity: 1; } 100% { opacity: 0; } }
  @keyframes baton { 0%, 40% { left: 24%; opacity: 0; } 44% { opacity: 1; left: 24%; } 60% { left: 50%; } 66% { left: 50%; } 82% { left: 76%; opacity: 1; } 92%, 100% { left: 76%; opacity: 0; } }

  /* The panel tucked into the capsule, which speaks up when someone needs you. */
  .shell { position: absolute; left: 50%; top: 50%; width: 40%; height: 74%; border: 1px solid var(--c-line); border-radius: 12px; background: var(--c-raised); box-shadow: 0 10px 26px rgba(0, 0, 0, .35); transform: translate(-50%, -50%); animation: shell 6s infinite cubic-bezier(.2, .8, .2, 1); }
  .panel-lines { position: absolute; inset: 22% 10% 10%; display: grid; align-content: start; gap: 12%; animation: lines 6s infinite; }
  .panel-lines b { height: 6px; border-radius: 3px; background: var(--c-muted); opacity: .4; }
  .shell .dino { position: absolute; left: 10px; top: 8px; transition: none; animation: dino 6s infinite; }
  .badge { position: absolute; right: -6px; top: -6px; width: 16px; height: 16px; display: grid; place-items: center; border-radius: 50%; color: #1a1306; background: var(--c-amber); font: 800 10px/1 var(--lume-font-ui, Inter, sans-serif); font-style: normal; opacity: 0; animation: badge 6s infinite; }
  .caption { position: absolute; left: 50%; top: 72%; color: var(--c-amber); font: 700 10px/1 var(--lume-font-ui, Inter, sans-serif); white-space: nowrap; opacity: 0; transform: translateX(-50%); animation: caption 6s infinite; }
  @keyframes shell { 0%, 14% { width: 40%; height: 74%; border-radius: 12px; } 30%, 78% { width: 15%; height: 15%; border-radius: 16px; } 92%, 100% { width: 40%; height: 74%; border-radius: 12px; } }
  @keyframes lines { 0%, 12% { opacity: 1; } 20%, 84% { opacity: 0; } 94%, 100% { opacity: 1; } }
  @keyframes dino { 0%, 14% { left: 10px; top: 8px; } 30%, 78% { left: calc(50% - 6px); top: calc(50% - 5px); } 92%, 100% { left: 10px; top: 8px; } }
  @keyframes badge { 0%, 40% { opacity: 0; transform: scale(.4); } 46% { opacity: 1; transform: scale(1.15); } 50%, 76% { opacity: 1; transform: none; } 82%, 100% { opacity: 0; } }
  @keyframes caption { 0%, 44% { opacity: 0; } 50%, 74% { opacity: 1; } 80%, 100% { opacity: 0; } }

  /* Dragging an agent from the list to the side of a chat. */
  .window { position: absolute; inset: 10% 8%; display: flex; gap: 6px; padding: 6px; border: 1px solid var(--c-line); border-radius: 11px; background: color-mix(in srgb, var(--c-raised) 80%, #0b120e); box-shadow: 0 10px 26px rgba(0, 0, 0, .3); }
  .side { width: 24%; flex: 0 0 auto; display: grid; align-content: start; gap: 6px; padding-top: 4px; }
  .chip { height: 24px; padding: 0 5px; display: flex; align-items: center; gap: 5px; border-radius: 7px; }
  .chip .avatar { width: 14px; height: 14px; border-radius: 5px; }
  .chip b { width: 55%; height: 4px; border-radius: 2px; background: var(--c-muted); opacity: .6; }
  .chip-0 { background: color-mix(in srgb, var(--c-accent) 16%, transparent); }
  .chip-1 .avatar, .carried .avatar { background: #e2c66d; }
  .chip-2 .avatar { background: #b49ae8; }
  .chat { position: relative; min-width: 0; flex: 1 1 0; padding: 4px 9px; overflow: hidden; border: 1px solid var(--c-line); border-radius: 8px; background: var(--c-raised); }
  .chat .box, .glass .box { position: absolute; right: 8px; bottom: 8px; left: 8px; height: 16px; border: 1px solid var(--c-line); border-radius: 6px; }
  .chat-b { margin-left: -6px; flex-grow: 0; padding-inline: 0; border-color: var(--c-accent); opacity: 0; animation: pane 6.5s infinite cubic-bezier(.2, .8, .2, 1); }
  .carried { position: absolute; left: 11%; top: 31%; width: 20%; border: 1px solid var(--c-accent); background: var(--c-raised); box-shadow: 0 8px 18px rgba(0, 0, 0, .35); opacity: 0; animation: carry 6.5s infinite; }
  .demo-panes .cursor { animation: carry-cursor 6.5s infinite; }
  @keyframes pane { 0%, 44% { flex-grow: 0; margin-left: -6px; padding-inline: 0; opacity: 0; } 58%, 92% { flex-grow: 1; margin-left: 0; padding-inline: 9px; opacity: 1; } 100% { flex-grow: 0; margin-left: -6px; padding-inline: 0; opacity: 0; } }
  @keyframes carry { 0%, 14% { left: 11%; top: 31%; opacity: 0; } 18% { left: 11%; top: 31%; opacity: 1; } 42% { left: 66%; top: 42%; opacity: 1; } 50%, 100% { left: 66%; top: 42%; opacity: 0; } }
  @keyframes carry-cursor { 0% { left: 36%; top: 70%; } 14%, 18% { left: 24%; top: 38%; } 42%, 60% { left: 79%; top: 49%; opacity: 1; } 72%, 100% { left: 79%; top: 49%; opacity: 0; } }

  /* Opening the diff of an edited file. */
  .sheet { position: absolute; top: 12%; left: 14%; right: 14%; display: grid; gap: 7px; }
  .step { height: 26px; padding: 0 9px; display: flex; align-items: center; gap: 7px; border: 1px solid var(--c-line); border-radius: 8px; color: var(--c-strong); background: var(--c-raised); font: 600 11px/1 var(--lume-font-code, monospace); }
  .step > i { width: 8px; height: 8px; border-radius: 3px; background: var(--c-muted); }
  .step em { color: var(--c-accent); font-style: normal; }
  .step em:first-of-type { margin-left: auto; }
  .step em.less, .lines .del { color: #d0726a; }
  .step.file > i { background: #e0703c; }
  .step.file { animation: tapped 6s infinite; }
  .lines { padding: 7px 9px; display: grid; gap: 2px; overflow: hidden; border: 1px solid var(--c-line); border-radius: 8px; background: var(--c-raised); opacity: 0; clip-path: inset(0 0 100% 0 round 8px); animation: unfold 6s infinite cubic-bezier(.2, .8, .2, 1); }
  .lines code { padding: 2px 5px; border-radius: 4px; color: var(--c-muted); font: 10.5px/1.4 var(--lume-font-code, monospace); white-space: nowrap; }
  .lines .del { background: color-mix(in srgb, #d0726a 14%, transparent); }
  .lines .add { color: var(--c-accent); background: color-mix(in srgb, var(--c-accent) 14%, transparent); }
  .demo-diff .cursor { animation: open-cursor 6s infinite; }
  @keyframes tapped { 0%, 24% { border-color: var(--c-line); } 28%, 88% { border-color: var(--c-accent); } 100% { border-color: var(--c-line); } }
  @keyframes unfold { 0%, 28% { opacity: 0; clip-path: inset(0 0 100% 0 round 8px); } 42%, 88% { opacity: 1; clip-path: inset(0 0 0 0 round 8px); } 96%, 100% { opacity: 0; clip-path: inset(0 0 100% 0 round 8px); } }
  @keyframes open-cursor { 0% { left: 74%; top: 86%; opacity: 1; } 22% { left: 48%; top: 33%; transform: none; } 26% { left: 48%; top: 33%; transform: scale(.82); } 30%, 44% { left: 48%; top: 33%; transform: none; opacity: 1; } 54%, 100% { left: 48%; top: 33%; opacity: 0; } }

  /* Steps of a workflow: the work going from one to the next, and the cards being placed and connected. */
  .card { position: absolute; top: 28%; width: 23%; height: 44%; padding-bottom: 6px; display: grid; justify-items: center; align-content: center; gap: 6px; border: 1px solid var(--c-line); border-radius: 11px; background: var(--c-raised); box-shadow: 0 8px 20px rgba(0, 0, 0, .28); }
  .card strong { color: var(--c-strong); font: 700 11px/1.2 var(--lume-font-ui, Inter, sans-serif); }
  .card > b { width: 46%; height: 4px; border-radius: 2px; background: var(--c-muted); opacity: .4; }
  .card .state { position: absolute; top: 7px; right: 7px; background: color-mix(in srgb, var(--c-muted) 50%, transparent); }
  .card-0 { left: 6%; } .card-1 { left: 38.5%; } .card-2 { left: 71%; }
  .card-1 .avatar { background: #8fc0ea; }
  .card-2 .avatar { background: #e2c66d; }
  .wire { position: absolute; top: calc(50% - 1px); width: 9.5%; height: 2px; background: color-mix(in srgb, var(--c-accent) 55%, var(--c-line)); }
  .wire-0 { left: 29%; } .wire-1 { left: 61.5%; }
  .parcel { position: absolute; top: calc(50% - 5px); left: 28%; width: 10px; height: 10px; border-radius: 50%; background: var(--c-accent); box-shadow: 0 0 0 4px color-mix(in srgb, var(--c-accent) 24%, transparent); opacity: 0; animation: parcel 7s infinite; }
  .demo-handoff .card-0 { animation: turn-0 7s infinite; } .demo-handoff .card-0 .state { animation: done-0 7s infinite; }
  .demo-handoff .card-1 { animation: turn-1 7s infinite; } .demo-handoff .card-1 .state { animation: done-1 7s infinite; }
  .demo-handoff .card-2 { animation: turn-2 7s infinite; } .demo-handoff .card-2 .state { animation: done-2 7s infinite; }
  @keyframes parcel { 0%, 24% { left: 28%; opacity: 0; } 27% { left: 28%; opacity: 1; } 34% { left: 37%; opacity: 1; } 36%, 54% { left: 60%; opacity: 0; } 57% { left: 60%; opacity: 1; } 64% { left: 70%; opacity: 1; } 66%, 100% { left: 70%; opacity: 0; } }
  @keyframes turn-0 { 0%, 25% { border-color: var(--c-accent); } 29%, 97% { border-color: var(--c-line); } 100% { border-color: var(--c-accent); } }
  @keyframes turn-1 { 0%, 34% { border-color: var(--c-line); } 38%, 55% { border-color: var(--c-accent); } 59%, 100% { border-color: var(--c-line); } }
  @keyframes turn-2 { 0%, 64% { border-color: var(--c-line); } 68%, 86% { border-color: var(--c-accent); } 90%, 100% { border-color: var(--c-line); } }
  @keyframes done-0 { 0%, 24% { background: var(--c-amber); } 27%, 96% { background: var(--c-accent); } 100% { background: var(--c-amber); } }
  @keyframes done-1 { 0%, 34% { background: color-mix(in srgb, var(--c-muted) 50%, transparent); } 38%, 54% { background: var(--c-amber); } 57%, 96% { background: var(--c-accent); } 100% { background: color-mix(in srgb, var(--c-muted) 50%, transparent); } }
  @keyframes done-2 { 0%, 64% { background: color-mix(in srgb, var(--c-muted) 50%, transparent); } 68%, 85% { background: var(--c-amber); } 88%, 96% { background: var(--c-accent); } 100% { background: color-mix(in srgb, var(--c-muted) 50%, transparent); } }
  .demo-build .card-2 { animation: place 7s infinite cubic-bezier(.2, .8, .2, 1); }
  .demo-build .wire-1 { transform-origin: left; animation: connect 7s infinite; }
  .demo-build .cursor { animation: build-cursor 7s infinite; }
  @keyframes place { 0%, 6% { opacity: 0; transform: translate(-70%, 60%) scale(.7); } 12% { opacity: 1; transform: translate(-60%, 50%) scale(.8); } 32%, 92% { opacity: 1; transform: none; } 100% { opacity: 0; transform: none; } }
  @keyframes connect { 0%, 50% { transform: scaleX(0); } 66%, 92% { transform: scaleX(1); opacity: 1; } 100% { transform: scaleX(1); opacity: 0; } }
  @keyframes build-cursor { 0%, 6% { left: 60%; top: 88%; } 32% { left: 83%; top: 62%; } 46%, 50% { left: 61%; top: 50%; } 66%, 76% { left: 71%; top: 50%; opacity: 1; } 86%, 100% { left: 71%; top: 50%; opacity: 0; } }

  /* The computer and the phone on the same chat. */
  .desk { position: absolute; left: 12%; top: 20%; width: 42%; height: 58%; padding: 0 10px; border: 1px solid var(--c-line); border-radius: 10px; background: var(--c-raised); box-shadow: 0 10px 24px rgba(0, 0, 0, .3); }
  .desk-bar { height: 15%; margin: 0 -10px 4px; border-bottom: 1px solid var(--c-line); }
  .handset { position: absolute; right: 13%; top: 9%; width: 21%; height: 82%; padding: 12px 7px 0; border: 1.5px solid color-mix(in srgb, var(--c-strong) 32%, transparent); border-radius: 13px; background: var(--c-raised); box-shadow: 0 10px 24px rgba(0, 0, 0, .35); }
  .notch { position: absolute; top: 5px; left: 50%; width: 22px; height: 3px; border-radius: 3px; background: var(--c-muted); opacity: .5; transform: translateX(-50%); }
  .request { position: absolute; right: 5px; bottom: 7px; left: 5px; padding: 7px 5px; display: grid; justify-items: center; gap: 6px; border: 1px solid color-mix(in srgb, var(--c-amber) 50%, var(--c-line)); border-radius: 8px; opacity: 0; animation: request 6s infinite; }
  .request strong { color: var(--c-amber); font: 700 10px/1.15 var(--lume-font-ui, Inter, sans-serif); text-align: center; }
  .request i { padding: 4px 8px; border-radius: 5px; color: #0d1a13; background: var(--c-accent); font: 700 10px/1 var(--lume-font-ui, Inter, sans-serif); font-style: normal; animation: request-press 6s infinite; }
  .signal { position: absolute; top: calc(50% - 3px); width: 6px; height: 6px; border-radius: 50%; background: var(--c-accent); opacity: .2; animation: signal 1.5s infinite; }
  .signal-0 { left: 56.5%; } .signal-1 { left: 59.3%; animation-delay: .2s; } .signal-2 { left: 62.1%; animation-delay: .4s; }
  @keyframes signal { 0%, 60%, 100% { opacity: .2; } 25% { opacity: 1; } }
  @keyframes request { 0%, 22% { opacity: 0; transform: translateY(8px); } 30%, 66% { opacity: 1; transform: none; } 74%, 100% { opacity: 0; transform: translateY(6px); } }
  @keyframes request-press { 0%, 56% { filter: none; transform: none; } 60% { filter: brightness(1.3); transform: scale(.93); } 64%, 100% { filter: none; transform: none; } }

  /* A scene behind the chat, changing color. */
  .sky { position: absolute; inset: 0; background: linear-gradient(#16213d, #3c3a63 60%, #6d4a63); animation: dusk 9s infinite; }
  .moon { position: absolute; top: 14%; right: 12%; width: 22px; height: 22px; background: #f3e7c3; box-shadow: 0 0 0 6px rgba(243, 231, 195, .12); }
  .star { position: absolute; width: 3px; height: 3px; background: #fff; opacity: .7; animation: twinkle 3s steps(2) infinite; }
  .star-0 { left: 8%; top: 14%; } .star-1 { left: 19%; top: 30%; animation-delay: .5s; } .star-2 { left: 42%; top: 9%; animation-delay: 1s; } .star-3 { left: 62%; top: 12%; animation-delay: 1.5s; } .star-4 { left: 92%; top: 42%; animation-delay: 2s; } .star-5 { left: 5%; top: 46%; animation-delay: 2.4s; }
  .hill { position: absolute; right: 0; bottom: 0; left: 0; }
  .hill-back { height: 42%; background: #2a3558; clip-path: polygon(0 60%, 12% 60%, 12% 40%, 24% 40%, 24% 20%, 38% 20%, 38% 44%, 58% 44%, 58% 24%, 70% 24%, 70% 6%, 84% 6%, 84% 34%, 100% 34%, 100% 100%, 0 100%); }
  .hill-front { height: 22%; background: #18203a; clip-path: polygon(0 30%, 18% 30%, 18% 0, 34% 0, 34% 34%, 72% 34%, 72% 12%, 100% 12%, 100% 100%, 0 100%); }
  .fire { position: absolute; bottom: 14%; left: 9%; width: 8px; height: 12px; background: #ffb454; box-shadow: 0 0 14px 5px rgba(255, 160, 70, .45); animation: fire .8s steps(2) infinite; }
  .glass { position: absolute; top: 17%; left: 27%; width: 46%; height: 66%; padding: 5px 12px; border: 1px solid rgba(255, 255, 255, .2); border-radius: 11px; background: color-mix(in srgb, var(--c-raised) 82%, transparent); }
  @keyframes dusk { 0%, 36% { filter: none; } 46%, 86% { filter: hue-rotate(-75deg) saturate(1.1); } 96%, 100% { filter: none; } }
  @keyframes twinkle { 0% { opacity: .85; } 100% { opacity: .25; } }
  @keyframes fire { 0% { height: 12px; } 100% { height: 7px; } }

  @media (prefers-reduced-motion: reduce) { .demo :global(*) { animation: none !important; } .ask, .link, .badge, .caption, .lines, .request { opacity: 1; clip-path: none; transform: none; } .chat-b { flex-grow: 1; margin-left: 0; padding-inline: 9px; opacity: 1; } }
</style>
