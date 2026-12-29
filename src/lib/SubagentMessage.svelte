<script lang="ts">
  import type { Snippet } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { slide } from "svelte/transition";
  import type { SessionActivity } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import ThreadAvatar from "$lib/ThreadAvatar.svelte";
  import { createThreadAvatarConfig } from "$lib/threadAvatar";
  import { peerMessageSummary, SUBAGENT_REPORT_KIND, subagentOf } from "$lib/peerMessages";

  /**
   * What a subagent said, apart from the main agent: its face, its name and a rail in its own color. What it handed
   * back at the end is a closed card with the first line, opening to all of it.
   */
  let { activity, sessionId, language, continued = false, body }: {
    activity: SessionActivity;
    sessionId: string;
    language: Language;
    /** The same subagent said what comes just before, so its name is not repeated. */
    continued?: boolean;
    /** Its text, drawn by the chat in its own Markdown style. */
    body: Snippet<[string]>;
  } = $props();

  const LONG = 700;
  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);
  // The seed the subagent rail uses, so both show the same face.
  const seed = $derived(`${sessionId}:subagent:${subagentOf(activity)}`);
  const color = $derived(createThreadAvatarConfig(seed).base);
  const report = $derived(activity.kind === SUBAGENT_REPORT_KIND);
  const name = $derived(activity.title.trim());
  const text = $derived(activity.detail?.trim() ?? "");
  const long = $derived(text.length > LONG);
  let open = $state(false);
</script>

{#snippet who()}
  <ThreadAvatar {seed} label={name || tr("Subagent", "Subagente")} size={report ? 25 : 20} />
  <span class="words">
    <strong><em>{report ? tr("Subagent report", "Relatório do subagente") : tr("Subagent", "Subagente")}</em>{#if name}<span>{name}</span>{/if}</strong>
    {#if report && !open}<small>{peerMessageSummary(text)}</small>{/if}
  </span>
{/snippet}

<section class="subagent-message" class:report class:continued class:open style:--subagent={color}
  aria-label={report ? tr("Report from a subagent", "Relatório de um subagente") : tr("Message from a subagent", "Mensagem de um subagente")}>
  {#if report}
    <button class="head" type="button" data-no-press aria-expanded={open} onclick={() => (open = !open)}
      title={tr("A subagent handed this to the agent. You did not write it.", "Um subagente entregou isto ao agente. Não foi você que escreveu.")}>
      {@render who()}
      <span class="chevron" aria-hidden="true"><LumeIcon name="chevron-down" size={12} /></span>
    </button>
    {#if open}<div class="body" transition:slide={{ duration: 180, easing: cubicOut }}>{@render body(text)}</div>{/if}
  {:else}
    {#if !continued}<header class="head">{@render who()}</header>{/if}
    <div class="body" class:clamped={long && !open}>{@render body(text)}</div>
    {#if long}
      <button class="more" type="button" aria-expanded={open} onclick={() => (open = !open)}>
        {open ? tr("Show less", "Ver menos") : tr("Show more", "Ver mais")}<span class="chevron" aria-hidden="true"><LumeIcon name="chevron-down" size={11} /></span>
      </button>
    {/if}
  {/if}
</section>

<style>
  .subagent-message { width: 100%; min-width: 0; padding: 2px 0 2px 12px; border-left: 3px solid color-mix(in srgb, var(--subagent) 72%, transparent); }
  .head { min-width: 0; display: flex; align-items: center; gap: 8px; }
  .head :global(.thread-avatar) { flex: none; border-radius: 7px; }
  .words { min-width: 0; flex: 1; display: grid; gap: 1px; }
  /* A name too long to stay beside the label goes under it: its end is often what tells two subagents apart. */
  strong { min-width: 0; display: flex; flex-wrap: wrap; align-items: center; gap: 2px 7px; color: var(--workspace-strong); font-size: var(--workspace-chat-small-size, 12.5px); font-weight: 680; }
  strong > span { min-width: 0; max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  em { flex: none; padding: 1px 7px; border-radius: 999px; color: color-mix(in srgb, var(--subagent) 45%, var(--workspace-strong)); background: color-mix(in srgb, var(--subagent) 20%, transparent); font-size: .88em; font-style: normal; font-weight: 700; }
  small { overflow: hidden; color: var(--workspace-muted); font-size: var(--workspace-chat-tiny-size, 11.5px); text-overflow: ellipsis; white-space: nowrap; }
  .body { min-width: 0; padding-top: 5px; color: var(--workspace-muted); }
  .continued .body { padding-top: 0; }
  .body :global(.markdown-content) { font-size: calc(var(--workspace-chat-font-size, 14px) * .94); line-height: 1.58; }
  .body :global(.markdown-content > :first-child) { margin-top: 0; }
  .body :global(.markdown-content > :last-child) { margin-bottom: 0; }
  .clamped { max-height: 9.6em; overflow: hidden; -webkit-mask-image: linear-gradient(#000 62%, transparent); mask-image: linear-gradient(#000 62%, transparent); }
  .more { min-height: 26px; margin-left: -6px; padding: 2px 6px; display: inline-flex; align-items: center; gap: 4px; border: 0; border-radius: 7px; color: var(--workspace-muted); background: transparent; font: inherit; font-size: var(--workspace-chat-tiny-size, 12px); font-weight: 650; cursor: pointer; }
  .more:hover, .more:focus-visible { color: var(--workspace-strong); background: var(--workspace-subtle); }
  .chevron { flex: none; display: grid; color: var(--workspace-muted); transition: rotate 180ms var(--lume-ease-out, ease-out); }
  .open .chevron { rotate: 180deg; }
  .report { width: min(100%, 620px); padding: 0; overflow: hidden; border: 1px solid color-mix(in srgb, var(--subagent) 34%, var(--workspace-line)); border-radius: 12px; background: color-mix(in srgb, var(--subagent) 7%, var(--workspace-message, transparent)); }
  .report .head { width: 100%; min-height: 44px; padding: 7px 11px 7px 9px; border: 0; color: inherit; background: transparent; font: inherit; text-align: left; cursor: pointer; }
  .report .body { max-height: 460px; overflow: auto; padding: 2px 14px 12px 42px; color: var(--workspace-text); }
  @media (max-width: 520px) { .report .body { padding-left: 14px; } }
  @media (prefers-reduced-motion: reduce) { .chevron { transition: none; } }
</style>
