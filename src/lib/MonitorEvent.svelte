<script lang="ts">
  import type { Snippet } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { slide } from "svelte/transition";
  import type { SessionActivity } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import MonitorPulse from "$lib/MonitorPulse.svelte";
  import { monitorEventText } from "$lib/monitors";
  import { peerMessageSummary } from "$lib/peerMessages";
  import type { ConversationEntry } from "$lib/sessionConversation";

  /**
   * Something a monitor reported, with the short answer the agent gave to it. Only the latest one is open: a long watch
   * reads as a list of what happened, not as a pile of final answers.
   */
  let { activity, replies = [], language, latest = false, continued = false, time, body, actions }: {
    activity: SessionActivity;
    replies?: ConversationEntry[];
    language: Language;
    latest?: boolean;
    /** The same monitor reported what comes just before, so its name is not repeated. */
    continued?: boolean;
    time: string;
    /** An answer, drawn by the chat in its own Markdown style. */
    body: Snippet<[ConversationEntry]>;
    actions?: Snippet<[ConversationEntry]>;
  } = $props();

  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);
  const text = $derived(monitorEventText(activity, language));
  const answer = $derived(replies.findLast((entry) => entry.activity.title !== "Thinking") ?? replies.at(-1));
  let chosen = $state<boolean | null>(null);
  const open = $derived(chosen ?? latest);
  const summary = $derived(answer ? peerMessageSummary(answer.activity.detail) : "");
</script>

<section class="monitor-event" class:continued class:open aria-label={tr("Monitor update", "Aviso do monitor")}>
  <button class="head" type="button" data-no-press aria-expanded={open} onclick={() => (chosen = !open)}
    title={tr("A monitor told the agent this. You did not write it.", "Um monitor avisou isto ao agente. Não foi você que escreveu.")}>
    <span class="mark"><MonitorPulse size={15} /></span>
    <span class="words">
      {#if !continued}<strong><em>Monitor</em><span>{activity.title}</span></strong>{/if}
      <span class="happened" class:clamped={!open}>{text}</span>
      {#if !open && summary}<small>{summary}</small>{/if}
    </span>
    <time>{time}</time>
    <span class="chevron" aria-hidden="true"><LumeIcon name="chevron-down" size={12} /></span>
  </button>
  {#if open && replies.length}
    <div class="replies" transition:slide={{ duration: 180, easing: cubicOut }}>
      {#each replies as entry (entry.id)}
        <div class="reply" class:thinking={entry.activity.title === "Thinking"}>{@render body(entry)}</div>
      {/each}
      {#if answer && actions}<div class="actions">{@render actions(answer)}</div>{/if}
    </div>
  {/if}
</section>

<style>
  .monitor-event { --monitor: var(--workspace-accent); width: 100%; min-width: 0; border-left: 3px solid color-mix(in srgb, var(--monitor) 46%, transparent); }
  .head { width: 100%; min-height: 36px; padding: 4px 6px 4px 9px; display: grid; grid-template-columns: auto minmax(0, 1fr) auto auto; align-items: start; gap: 9px; border: 0; border-radius: 0 9px 9px 0; color: inherit; background: transparent; font: inherit; text-align: left; cursor: pointer; }
  .head:hover, .head:focus-visible { background: color-mix(in srgb, var(--monitor) 7%, transparent); }
  .mark { width: 22px; height: 22px; display: grid; place-items: center; border-radius: 7px; color: var(--monitor); background: color-mix(in srgb, var(--monitor) 13%, transparent); }
  .words { min-width: 0; min-height: 22px; display: grid; align-content: center; gap: 2px; }
  strong { min-width: 0; display: flex; flex-wrap: wrap; align-items: center; gap: 2px 7px; color: var(--workspace-strong); font-size: var(--workspace-chat-small-size, 12.5px); font-weight: 680; }
  strong > span { min-width: 0; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  em { flex: none; padding: 1px 7px; border-radius: 999px; color: color-mix(in srgb, var(--monitor) 60%, var(--workspace-strong)); background: color-mix(in srgb, var(--monitor) 17%, transparent); font-size: .88em; font-style: normal; font-weight: 700; }
  .happened { min-width: 0; color: var(--workspace-text); font: calc(var(--workspace-chat-small-size, 12.5px) * .96)/1.5 var(--lume-font-code, ui-monospace, monospace); white-space: pre-wrap; overflow-wrap: anywhere; }
  .open .happened { max-height: 15em; overflow: auto; }
  .clamped { display: -webkit-box; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  small { overflow: hidden; color: var(--workspace-muted); font-size: var(--workspace-chat-small-size, 12.5px); text-overflow: ellipsis; white-space: nowrap; }
  time { padding-top: 3px; color: var(--workspace-muted); font-size: var(--workspace-chat-tiny-size, 11.5px); font-variant-numeric: tabular-nums; }
  .chevron { padding-top: 5px; display: grid; color: var(--workspace-muted); transition: rotate 180ms var(--lume-ease-out, ease-out); }
  .open .chevron { padding: 0 0 5px; rotate: 180deg; }
  .replies { min-width: 0; padding: 4px 6px 6px 40px; display: grid; gap: 6px; }
  .reply { min-width: 0; }
  .reply.thinking { color: var(--workspace-muted); }
  .reply :global(.markdown-content > :first-child) { margin-top: 0; }
  .reply :global(.markdown-content > :last-child) { margin-bottom: 0; }
  .actions { display: flex; gap: 2px; }
  @media (max-width: 520px) { .head { min-height: 44px; } .replies { padding-left: 12px; } }
  @media (prefers-reduced-motion: reduce) { .chevron { transition: none; } }
</style>
