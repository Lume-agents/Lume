<script lang="ts">
  import type { Snippet } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { slide } from "svelte/transition";
  import type { SessionActivity } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import { peerMessageSummary } from "$lib/peerMessages";

  /** A message another agent session sent to this one: who sent it and its first line, opening to all of it. */
  let { activity, language, body }: {
    activity: SessionActivity;
    language: Language;
    /** Its text, drawn by the chat in its own Markdown style. */
    body: Snippet<[string]>;
  } = $props();

  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);
  let open = $state(false);
  const text = $derived(activity.detail?.trim() ?? "");
  const summary = $derived(peerMessageSummary(text));
</script>

<section class="peer-message" class:open aria-label={tr("Message from another session", "Mensagem de outra sessão")}>
  <button type="button" data-no-press aria-expanded={open} disabled={!text} onclick={() => (open = !open)}
    title={tr("Another agent session sent this. You did not write it.", "Outra sessão de agente enviou isto. Não foi você que escreveu.")}>
    <span class="mark" aria-hidden="true"><LumeIcon name="message-in" size={13} /></span>
    <span class="words">
      <strong>{tr("Message from another session", "Mensagem de outra sessão")}{#if activity.title}<em>{activity.title}</em>{/if}</strong>
      {#if summary && !open}<small>{summary}</small>{/if}
    </span>
    {#if text}<span class="chevron" aria-hidden="true"><LumeIcon name="chevron-down" size={12} /></span>{/if}
  </button>
  {#if open}
    <div class="body" transition:slide={{ duration: 180, easing: cubicOut }}>
      {@render body(text)}
    </div>
  {/if}
</section>

<style>
  .peer-message { width: min(100%, 620px); min-width: 0; overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 12px; background: color-mix(in srgb, var(--workspace-message) 84%, transparent); }
  button { width: 100%; min-width: 0; min-height: 40px; padding: 7px 11px 7px 8px; display: flex; align-items: center; gap: 9px; border: 0; color: inherit; background: transparent; font: inherit; text-align: left; cursor: pointer; }
  button:disabled { cursor: default; }
  .mark { flex: none; width: 25px; height: 25px; display: grid; place-items: center; border-radius: 8px; color: var(--workspace-accent); background: color-mix(in srgb, var(--workspace-accent) 13%, transparent); }
  .words { min-width: 0; flex: 1; display: grid; gap: 1px; }
  strong { min-width: 0; display: flex; align-items: center; gap: 7px; color: var(--workspace-strong); font-size: var(--workspace-chat-small-size, 12px); font-weight: 680; }
  em { min-width: 0; padding: 1px 7px; overflow: hidden; border-radius: 999px; color: var(--workspace-muted); background: color-mix(in srgb, var(--workspace-strong) 7%, transparent); font-family: var(--lume-font-code, "SFMono-Regular", Consolas, monospace); font-size: 10.5px; font-style: normal; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }
  small { overflow: hidden; color: var(--workspace-muted); font-size: var(--workspace-chat-tiny-size, 11.5px); text-overflow: ellipsis; white-space: nowrap; }
  .chevron { flex: none; display: grid; color: var(--workspace-muted); transition: rotate 180ms var(--lume-ease-out); }
  .open .chevron { rotate: 180deg; }
  .body { max-height: 420px; overflow: auto; padding: 2px 14px 12px 42px; color: var(--workspace-text); }
  @media (prefers-reduced-motion: reduce) { .chevron { transition: none; } }
</style>
