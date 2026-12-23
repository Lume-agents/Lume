<script lang="ts">
  import type { Snippet } from "svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";

  // A folder and the files under it, as in a file tree. Without a label, only the files.
  let { label, children }: { label: string | null; children: Snippet } = $props();
</script>

{#if label}
  <div class="file-folder" role="group" aria-label={label}>
    <span class="folder-name" title={label}><LumeIcon name="folder" size={14} /><span><bdi>{label}</bdi></span></span>
    <div class="folder-files">{@render children()}</div>
  </div>
{:else}
  {@render children()}
{/if}

<style>
  .file-folder, .folder-files { min-width: 0; display: grid; gap: inherit; }
  .folder-name { min-width: 0; min-height: 26px; padding: 0 5px; display: flex; align-items: center; gap: 7px; color: var(--workspace-muted); }
  .folder-name :global(.lume-icon) { flex: 0 0 auto; color: var(--workspace-accent); }
  /* A long path loses its start: the last folders are the ones that tell the groups apart. */
  .folder-name > span { min-width: 0; overflow: hidden; direction: rtl; text-align: left; text-overflow: ellipsis; white-space: nowrap; }
  .folder-files { margin-left: 11px; padding-left: 6px; border-left: 1px solid var(--workspace-line); }
</style>
