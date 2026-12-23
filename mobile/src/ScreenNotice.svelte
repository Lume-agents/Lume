<script lang="ts">
  import { fade } from "svelte/transition";
  import LumeMascot from "$lib/LumeMascot.svelte";

  /** What a screen says when it has nothing to list. */
  let { title, text, action, onAction }: { title: string; text: string; action?: string; onAction?: () => void } = $props();
</script>

<div class="notice" in:fade={{ duration: 200 }}>
  <LumeMascot status="idle" size={56} />
  <strong>{title}</strong>
  <p>{text}</p>
  {#if action && onAction}<button type="button" onclick={onAction}>{action}</button>{/if}
</div>

<style>
  .notice { margin-top: 40px; display: grid; justify-items: center; gap: 8px; color: var(--workspace-muted); text-align: center; }
  strong { color: var(--workspace-strong); font-size: 16px; }
  p { max-width: 300px; margin: 0; font-size: 14px; line-height: 1.5; text-wrap: balance; }
  button { height: 42px; margin-top: 6px; padding: 0 18px; border: 0; border-radius: 12px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 14px; font-weight: 700; }
</style>
