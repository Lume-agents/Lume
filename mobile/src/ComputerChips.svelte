<script lang="ts">
  import type { MobileClient } from "./client.svelte";

  /** Which computer a screen shows, when the phone watches more than one. */
  let { client, selected, onSelect }: { client: MobileClient; selected: string | null; onSelect: (id: string) => void } = $props();
</script>

{#if client.multiComputer}
  <div class="computers" role="group" aria-label={client.tr("Computer", "Computador")}>
    {#each client.computerStates as computer (computer.id)}
      <button class:on={computer.id === selected} type="button" aria-pressed={computer.id === selected} onclick={() => onSelect(computer.id)}>
        <i class={computer.status} aria-hidden="true"></i><span>{computer.name}</span>
      </button>
    {/each}
  </div>
{/if}

<style>
  .computers { padding: 2px 16px 8px; display: flex; gap: 6px; overflow-x: auto; scrollbar-width: none; }
  button { max-width: 170px; height: 32px; padding: 0 11px; display: inline-flex; align-items: center; gap: 6px; flex: 0 0 auto; border: 1px solid var(--workspace-line); border-radius: 999px; color: var(--workspace-muted); background: var(--mobile-card); font-size: 12px; font-weight: 660; }
  button.on { border-color: color-mix(in srgb, var(--workspace-accent) 48%, var(--workspace-line)); color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  i { width: 7px; height: 7px; flex: 0 0 auto; border-radius: 50%; background: var(--workspace-faint); }
  i.online { background: #4fb37f; }
  i.connecting { background: #6ea6d6; }
  i.offline { background: #d28a4b; }
</style>
