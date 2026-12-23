<script lang="ts">
  /** A panel that rises from the bottom. It closes with its button, a tap outside, a drag down or the back button. */
  import { onMount, type Snippet } from "svelte";
  import { fade, fly } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import { onBack } from "./backStack";

  let { title, subtitle = "", closeLabel, onClose, lead, children, footer }: {
    title: string;
    subtitle?: string;
    closeLabel: string;
    onClose: () => void;
    /** Drawn before the title. */
    lead?: Snippet;
    children: Snippet;
    /** Stays in place while the rest scrolls. */
    footer?: Snippet;
  } = $props();

  const titleId = $props.id();
  let pulled = $state(0);
  let pull: { pointerId: number; y: number; at: number } | null = $state(null);

  onMount(() => onBack(() => onClose()));

  function start(event: PointerEvent) {
    if (event.target instanceof Element && event.target.closest("button")) return;
    (event.currentTarget as Element).setPointerCapture(event.pointerId);
    pull = { pointerId: event.pointerId, y: event.clientY, at: event.timeStamp };
  }
  function move(event: PointerEvent) {
    if (pull?.pointerId === event.pointerId) pulled = Math.max(0, event.clientY - pull.y);
  }
  function end(event: PointerEvent) {
    if (pull?.pointerId !== event.pointerId) return;
    const quick = pulled > 24 && pulled / Math.max(1, event.timeStamp - pull.at) > .55;
    pull = null;
    if (event.type === "pointerup" && (pulled > 110 || quick)) onClose();
    else pulled = 0;
  }
</script>

<svelte:window onkeydown={(event) => { if (event.key === "Escape") onClose(); }} />

<div class="backdrop" transition:fade={{ duration: 180 }} onclick={(event) => { if (event.target === event.currentTarget) onClose(); }} role="presentation">
  <div class="sheet" class:held={Boolean(pull)} style:translate={pulled ? `0 ${pulled}px` : undefined} role="dialog" aria-modal="true" aria-labelledby={titleId} transition:fly={{ y: 420, duration: 300, easing: cubicOut, opacity: 1 }}>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="handle" onpointerdown={start} onpointermove={move} onpointerup={end} onpointercancel={end}>
      <i aria-hidden="true"></i>
      <header>
        {@render lead?.()}
        <span><strong id={titleId}>{title}</strong>{#if subtitle}<small>{subtitle}</small>{/if}</span>
        <button type="button" aria-label={closeLabel} onclick={onClose}><LumeIcon name="close" size={17} /></button>
      </header>
    </div>
    <div class="body">{@render children()}</div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</div>

<style>
  .backdrop { position: fixed; z-index: 40; inset: 0; display: grid; grid-template-rows: minmax(0, 1fr); align-items: end; background: rgba(4, 9, 6, .55); }
  .sheet { width: 100%; max-width: 620px; max-height: calc(100% - var(--safe-top) - 20px); margin: 0 auto; display: flex; flex-direction: column; border: 1px solid var(--workspace-line); border-bottom: 0; border-radius: 26px 26px 0 0; color: var(--workspace-text); background: var(--workspace-raised); box-shadow: 0 -18px 46px rgba(0, 0, 0, .36); transition: translate 260ms var(--ease-ios); }
  .sheet.held { transition: none; }
  .handle { flex: 0 0 auto; padding: 9px 12px 8px 20px; cursor: grab; touch-action: none; }
  .handle > i { width: 38px; height: 4.5px; margin: 0 auto 6px; display: block; border-radius: 999px; background: color-mix(in srgb, var(--workspace-muted) 40%, transparent); }
  header { min-height: 44px; display: flex; align-items: center; gap: 12px; }
  header span { min-width: 0; flex: 1; display: grid; gap: 2px; }
  header strong { overflow: hidden; color: var(--workspace-strong); font-size: 18px; font-weight: 740; letter-spacing: -.01em; text-overflow: ellipsis; white-space: nowrap; }
  header small { overflow: hidden; color: var(--workspace-muted); font-size: 13px; text-overflow: ellipsis; white-space: nowrap; }
  header > button { width: 44px; height: 44px; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 50%; color: var(--workspace-muted); background: transparent; }
  .body { min-height: 0; padding: 4px 16px 18px; flex: 0 1 auto; overflow-y: auto; overscroll-behavior: contain; }
  .body:last-child { padding-bottom: calc(var(--safe-bottom) + 20px); }
  footer { padding: 12px 16px calc(var(--safe-bottom) + 14px); flex: 0 0 auto; border-top: 1px solid var(--workspace-line); }
</style>
