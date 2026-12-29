<script lang="ts" generics="Id extends string">
  import type { Snippet } from "svelte";
  import { fade } from "svelte/transition";
  import { cubicOut } from "svelte/easing";

  /** One tab at a time. A finger dragged sideways brings the one beside it along, and letting go past a point stays there. */
  let { tabs, tab, onSelect, onLanding, view }: {
    tabs: readonly Id[];
    tab: Id;
    onSelect: (tab: Id) => void;
    /** The tab it is about to stop at, as soon as the finger lets go; null once there. */
    onLanding?: (tab: Id | null) => void;
    view: Snippet<[Id]>;
  } = $props();

  /** How far the finger goes before it is a swipe, and how much more sideways than up or down. */
  const SLOP = 12;
  const SIDEWAYS = 1.4;
  const SETTLE_MS = 260;

  type Swipe = { pointerId: number; startX: number; startY: number; held: boolean; lastX: number; lastAt: number; speed: number };

  let stage = $state<HTMLElement | null>(null);
  let offset = $state(0);
  /** The tab beside the current one while both show. */
  let beside = $state<Id | null>(null);
  let settling = $state(false);
  let swipe: Swipe | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let arrive: (() => void) | undefined;
  let swallowClickUntil = 0;

  const place = $derived(tabs.indexOf(tab));
  const shown = $derived(beside && beside !== tab ? [tab, beside] : [tab]);
  const moving = $derived(beside !== null || offset !== 0);

  $effect(() => () => clearTimeout(timer));

  // Something else, such as a notification, chose another tab in the middle of a swipe.
  $effect(() => {
    void tab;
    return () => { if (swipe || arrive) rest(); };
  });

  function rest() {
    clearTimeout(timer);
    arrive = undefined;
    swipe = null;
    settling = false;
    offset = 0;
    beside = null;
    onLanding?.(null);
  }

  /** Rows of chips and long lines of code keep their own sideways scroll, and what is open over the tab keeps its gestures. */
  function takesOver(target: EventTarget | null) {
    let element = target instanceof Element ? target : null;
    if (element?.closest("input, textarea, select, [role=dialog], .backdrop, .sheet-backdrop")) return true;
    for (; element && element !== stage; element = element.parentElement) {
      if (element.scrollWidth > element.clientWidth + 1 && !element.matches(".screen > *") && /auto|scroll/.test(getComputedStyle(element).overflowX)) return true;
    }
    return false;
  }

  function start(event: PointerEvent) {
    if (event.pointerType === "mouse") return;
    // A second finger is not a swipe.
    if (!event.isPrimary) { if (swipe) release(false); return; }
    arrive?.();
    if (takesOver(event.target)) return;
    swipe = { pointerId: event.pointerId, startX: event.clientX, startY: event.clientY, held: false, lastX: event.clientX, lastAt: event.timeStamp, speed: 0 };
  }

  function move(event: PointerEvent) {
    if (!swipe || swipe.pointerId !== event.pointerId) return;
    const x = event.clientX - swipe.startX;
    if (!swipe.held) {
      const y = event.clientY - swipe.startY;
      // The row under the finger is being pulled to pin it.
      if (event.defaultPrevented) { swipe = null; return; }
      if (Math.hypot(x, y) < SLOP) return;
      if (Math.abs(x) < Math.abs(y) * SIDEWAYS || !tabs[place + (x < 0 ? 1 : -1)]) { swipe = null; return; }
      swipe.held = true;
      // From here on the tab follows the finger, without the jump of the distance already gone.
      swipe.startX = event.clientX;
      swipe.lastX = event.clientX;
      swipe.lastAt = event.timeStamp;
      try { stage?.setPointerCapture(event.pointerId); } catch { /* The finger is already gone. */ }
      return;
    }
    const elapsed = event.timeStamp - swipe.lastAt;
    if (elapsed > 0) swipe.speed = swipe.speed * .4 + ((event.clientX - swipe.lastX) / elapsed) * .6;
    swipe.lastX = event.clientX;
    swipe.lastAt = event.timeStamp;
    const next = x ? tabs[place + (x < 0 ? 1 : -1)] ?? null : beside;
    beside = next;
    // Past the last tab it only gives a little.
    offset = next ? Math.max(-width(), Math.min(width(), x)) : x * .18;
  }

  const width = () => stage?.clientWidth || 1;

  function end(event: PointerEvent) {
    if (!swipe || swipe.pointerId !== event.pointerId) return;
    if (!swipe.held) { swipe = null; return; }
    swallowClickUntil = event.timeStamp + 100;
    // A finger that stopped before letting go is not a quick swipe.
    const speed = event.timeStamp - swipe.lastAt > 90 ? 0 : swipe.speed;
    const same = Math.sign(speed) === Math.sign(offset);
    release(event.type === "pointerup" && (Math.abs(speed) > .35 ? same : Math.abs(offset) > width() * .38));
  }

  function release(go: boolean) {
    swipe = null;
    const target = go ? beside : null;
    const finish = () => {
      if (target) onSelect(target);
      rest();
    };
    if (!offset || matchMedia("(prefers-reduced-motion: reduce)").matches) { finish(); return; }
    settling = true;
    arrive = finish;
    offset = target ? Math.sign(offset) * width() : 0;
    onLanding?.(target);
    clearTimeout(timer);
    timer = setTimeout(finish, SETTLE_MS);
  }

  function swallow(event: MouseEvent) {
    if (event.timeStamp > swallowClickUntil) return;
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="tab-stage" class:moving class:settling bind:this={stage} onpointerdown={start} onpointermove={move} onpointerup={end} onpointercancel={end} onclickcapture={swallow}>
  {#each shown as id (id)}
    <div
      class="tab-view"
      inert={id !== tab}
      style:transform={moving ? `translate3d(calc(${(tabs.indexOf(id) - place) * 100}% + ${offset}px), 0, 0)` : undefined}
      in:fade={{ duration: moving ? 0 : 150, easing: cubicOut }}
    >{@render view(id)}</div>
  {/each}
</div>

<style>
  .tab-stage { position: relative; min-height: 0; overflow: hidden; }
  .tab-view { position: absolute; inset: 0; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(0, 1fr); touch-action: pan-y; }
  /* The lists scroll up and down; sideways belongs to the tabs. */
  .tab-view :global(.screen > .scroll), .tab-view :global(.screen > .list) { touch-action: pan-y; }
  .moving .tab-view { will-change: transform; }
  .settling .tab-view { transition: transform 260ms var(--ease-ios); }
</style>
