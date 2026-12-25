<script lang="ts">
  import type { CliNotice } from "$lib/cliNotices";
  import LumeIcon from "$lib/LumeIcon.svelte";

  /** What the agent's CLI said by itself, set in the code font so that it reads as neither an answer nor a mark of the chat. */
  let { notice, original }: { notice: CliNotice; original: string } = $props();
</script>

<section class="cli-notice {notice.tone}" title={original}>
  <span class="mark" aria-hidden="true"><LumeIcon name={notice.tone === "limit" ? "clock" : notice.tone === "error" ? "warning" : "terminal"} size={13} /></span>
  <p><strong>{notice.title}</strong>{#if notice.detail}<span>{notice.detail}</span>{/if}</p>
</section>

<style>
  .cli-notice { --tone: var(--workspace-muted); width: fit-content; max-width: min(100%, 620px); min-width: 0; margin: 3px 0; padding: 7px 13px 7px 8px; display: flex; align-items: center; gap: 10px; border: 1px dashed color-mix(in srgb, var(--tone) 48%, transparent); border-radius: 10px; background: color-mix(in srgb, var(--workspace-message) 84%, transparent); user-select: text; }
  .limit { --tone: #d39a3c; }
  .error { --tone: #d85c64; }
  .mark { flex: none; align-self: flex-start; width: 23px; height: 23px; display: grid; place-items: center; border-radius: 7px; color: var(--tone); background: color-mix(in srgb, var(--tone) 15%, transparent); }
  p { min-width: 0; margin: 0; display: grid; gap: 1px; font-family: var(--lume-font-code, "SFMono-Regular", Consolas, monospace); font-size: var(--workspace-chat-small-size, 12px); line-height: 1.5; overflow-wrap: anywhere; }
  strong { min-width: 0; color: var(--workspace-strong); font-weight: 640; }
  p span { min-width: 0; color: var(--workspace-muted); }
</style>
