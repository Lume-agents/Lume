<script lang="ts">
  import { slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import type { SessionActivity } from "$lib/domain";
  import { attachedNoteMimeType } from "$lib/chatAttachments";
  import LumeIcon from "$lib/LumeIcon.svelte";

  /** The messages that wait for the running one to end, over the composer as on the computer. */
  let { queued, tr }: { queued: SessionActivity[]; tr: (english: string, portuguese: string) => string } = $props();

  let expanded = $state(false);
  const shown = $derived(expanded ? queued : queued.slice(0, 1));
  const title = $derived(
    queued[0]?.kind === "codex_queued_prompt" ? tr("Queued in the Codex CLI", "Na fila da CLI do Codex")
      : queued.length === 1 ? tr("Queued next", "Próxima na fila")
        : tr("Queued", "Na fila"),
  );
</script>

<section class="queue" class:expanded aria-label={tr("Queued messages", "Mensagens na fila")} transition:slide={{ duration: 180, easing: cubicOut }}>
  <button class="toggle" type="button" aria-expanded={expanded} onclick={() => (expanded = !expanded)}>
    <span class="head"><i>{queued.length}</i><b>{title}</b><span class="chevron"><LumeIcon name="chevron-down" size={14} /></span></span>
    {#if !expanded && queued[0]?.detail}<span class="text clamped">{queued[0].detail}</span>{/if}
  </button>
  {#if expanded || queued[0]?.attachments?.length}
    <ol>
      {#each shown as item, index (item.id)}
        <li>
          {#if expanded && queued.length > 1}<small>{index + 1}</small>{/if}
          <div>
            {#if expanded && item.detail}<p class="text">{item.detail}</p>{/if}
            {#if item.attachments?.length}
              <span class="files">
                {#each item.attachments as attachment, place (place)}
                  {#if attachment.previewDataUrl}<img src={attachment.previewDataUrl} alt={attachment.name} />
                  {:else}<span class="file"><LumeIcon name={attachment.mimeType === attachedNoteMimeType ? "note" : "file"} size={12} /><span>{attachment.name}</span></span>{/if}
                {/each}
              </span>
            {/if}
          </div>
        </li>
      {/each}
    </ol>
  {/if}
</section>

<style>
  .queue { --queue: #4e98ca; min-width: 0; padding-bottom: 9px; border: 1px solid color-mix(in srgb, var(--queue) 34%, var(--workspace-line)); border-radius: 16px; background: color-mix(in srgb, var(--queue) 8%, var(--workspace-raised)); }
  .toggle { width: 100%; min-height: 44px; padding: 9px 12px 0; display: grid; grid-template-columns: minmax(0, 1fr); align-content: center; gap: 6px; border: 0; background: transparent; text-align: left; }
  .head { display: flex; align-items: center; gap: 8px; color: color-mix(in srgb, var(--queue) 78%, var(--workspace-strong)); }
  .head i { min-width: 20px; height: 20px; padding: 0 5px; display: grid; place-items: center; border-radius: 7px; background: color-mix(in srgb, var(--queue) 18%, transparent); font-size: 12px; font-style: normal; font-weight: 780; }
  .head b { min-width: 0; flex: 1; font-size: 13px; font-weight: 720; }
  .chevron { display: grid; color: var(--workspace-muted); transition: rotate 180ms var(--ease-ios); }
  .expanded .chevron { rotate: 180deg; }
  .text { margin: 0; color: var(--workspace-strong); font-size: 14px; font-weight: 400; line-height: 1.42; white-space: pre-wrap; overflow-wrap: anywhere; }
  .clamped { display: -webkit-box; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  ol { margin: 6px 0 0; padding: 0 12px; display: grid; gap: 10px; list-style: none; }
  .expanded ol { max-height: 34vh; margin-top: 2px; overflow-y: auto; overscroll-behavior: contain; }
  li { min-width: 0; display: flex; gap: 9px; }
  li > small { flex: 0 0 auto; min-width: 9px; font-variant-numeric: tabular-nums; padding-top: 2px; color: var(--workspace-muted); font-size: 12px; font-weight: 760; }
  li > div { min-width: 0; flex: 1; display: grid; gap: 7px; }
  .files { display: flex; flex-wrap: wrap; gap: 6px; }
  .files img { width: 46px; height: 46px; object-fit: cover; border: 1px solid var(--workspace-line); border-radius: 10px; }
  .file { max-width: 100%; height: 28px; padding: 0 9px; display: inline-flex; align-items: center; gap: 5px; border: 1px solid var(--workspace-line); border-radius: 9px; color: var(--workspace-muted); font-size: 12px; }
  .file span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  @media (prefers-reduced-motion: reduce) { .chevron { transition: none; } }
</style>
