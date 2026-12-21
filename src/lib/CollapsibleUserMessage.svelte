<script lang="ts">
  import { cubicOut } from "svelte/easing";
  import { slide } from "svelte/transition";
  import type { ComposerTriggers } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import ThreadAvatar from "$lib/ThreadAvatar.svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { splitLinks } from "$lib/links";
  import { defaultComposerTriggers } from "$lib/composerTriggers";
  import { tokenizeInlineMessageMentions, type KnownMessageChat } from "$lib/richPromptModel";
  import { parseAgentReport, parseChatHandoffPrompt, parseWorkflowPrompt, userMessagePresentation } from "$lib/userMessagePresentation";

  /** The webview does not follow links on its own, so the system browser opens them. */
  function openLink(event: MouseEvent, href: string) {
    event.preventDefault();
    void openUrl(href).catch(() => window.open(href, "_blank", "noopener,noreferrer"));
  }

  let {
    text,
    language = "en",
    onOpenSession,
    onOpenSessionAlongside,
    composerTriggers = defaultComposerTriggers,
    knownChats = [],
  } = $props<{
    text: string;
    language?: Language;
    onOpenSession?: (sessionId: string) => void;
    onOpenSessionAlongside?: (sessionId: string) => void;
    composerTriggers?: ComposerTriggers;
    knownChats?: readonly KnownMessageChat[];
  }>();
  let expanded = $state(false);
  let previousText = $state("");
  const presentation = $derived(userMessagePresentation(text));
  const workflow = $derived(parseWorkflowPrompt(text));
  const chatHandoff = $derived(parseChatHandoffPrompt(text));
  let showPrompt = $state(false);
  const collapsible = $derived(presentation.kind !== "full");
  const visibleText = $derived(expanded ? text : presentation.preview);

  $effect(() => {
    if (text === previousText) return;
    previousText = text;
    expanded = false;
    showPrompt = false;
  });

  function tr(english: string, portuguese: string) {
    return language === "pt-BR" ? portuguese : english;
  }

  function formattedCharacterCount() {
    return new Intl.NumberFormat(language === "pt-BR" ? "pt-BR" : "en-US").format(presentation.characterCount);
  }
</script>

{#if workflow}
  <div class="workflow-message">
    <div class="workflow-heading">
      <span class="workflow-mark" aria-hidden="true"><LumeIcon name="branch" size={13} /></span>
      <strong>
        {#if workflow.kind === "handoff"}{tr("Workflow handoff", "Passagem de workflow")}{#if workflow.from && workflow.to} · {workflow.from} → {workflow.to}{/if}
        {:else if workflow.kind === "skipped"}{tr("Workflow continues", "Workflow continua")}{#if workflow.role} · {tr(`${workflow.role} skipped`, `${workflow.role} ignorado`)}{/if}
        {:else}{tr("Workflow step", "Etapa do workflow")}{#if workflow.role} · {workflow.role}{/if}{/if}
      </strong>
    </div>
    {#if workflow.objective}<p class="workflow-objective">{workflow.objective}</p>{/if}
    <button type="button" aria-expanded={showPrompt} onclick={() => (showPrompt = !showPrompt)}>
      <span>{showPrompt ? tr("Hide prompt", "Ocultar prompt") : tr("Show prompt sent", "Ver prompt enviado")}</span>
      <LumeIcon name="chevron-down" size={12} />
    </button>
    {#if showPrompt}<pre class="workflow-prompt">{text}</pre>{/if}
  </div>
{:else if chatHandoff}
  <div class="workflow-message chat-handoff-received">
    <div class="workflow-heading">
      <ThreadAvatar seed={chatHandoff.fromSessionId || chatHandoff.fromName} label={chatHandoff.fromName} size={20} />
      <strong>{tr(`Handoff from ${chatHandoff.fromName}`, `Handoff de ${chatHandoff.fromName}`)}</strong>
    </div>
    <p class="workflow-objective chat-handoff-instruction">{chatHandoff.instruction}</p>
    <div class="chat-handoff-actions">
      {#if chatHandoff.fromSessionId && (onOpenSessionAlongside || onOpenSession)}
        <button
          type="button"
          title={tr(`Open ${chatHandoff.fromName} side by side`, `Abrir ${chatHandoff.fromName} ao lado`)}
          onclick={() => (onOpenSessionAlongside ?? onOpenSession)?.(chatHandoff.fromSessionId!)}
        >
          <LumeIcon name="split" size={11} />
          <span>{tr(`Open ${chatHandoff.fromName}`, `Abrir ${chatHandoff.fromName}`)}</span>
        </button>
      {/if}
      {#if chatHandoff.context}
        <button type="button" aria-expanded={showPrompt} onclick={() => (showPrompt = !showPrompt)}>
          <span>{showPrompt ? tr("Hide context", "Ocultar contexto") : tr("Show context sent", "Ver contexto enviado")}</span>
          <LumeIcon name="chevron-down" size={12} />
        </button>
      {/if}
    </div>
    {#if showPrompt && chatHandoff.context}<pre class="workflow-prompt">{chatHandoff.context}</pre>{/if}
  </div>
{:else}
<div class:expanded class="collapsible-user-message">
  {#key expanded}
    {#if !expanded && presentation.kind === "pasted"}
      <div class="pasted-summary" transition:slide={{ duration: 220, easing: cubicOut }}>[{tr("Pasted content", "Conteúdo colado")} {formattedCharacterCount()} {tr("chars", "caracteres")}]</div>
    {:else}
      <div class="message-text-frame" transition:slide={{ duration: 220, easing: cubicOut }}>
        <pre>{#each splitLinks(visibleText) as segment}{#if segment.href}<a href={segment.href} target="_blank" rel="noopener noreferrer" onclick={(event) => openLink(event, segment.href!)}>{segment.text}</a>{:else}{#each tokenizeInlineMessageMentions(segment.text, composerTriggers, knownChats) as part}{#if part.kind === "chat"}{#if part.sessionId && onOpenSession}<button type="button" class="inline-msg-chip kind-chat" onclick={() => onOpenSession(part.sessionId!)} title={tr(`Open ${part.name}`, `Abrir ${part.name}`)}><ThreadAvatar seed={part.seed} label={part.name} size={14} /><span>{part.text}</span></button>{:else}<span class="inline-msg-chip kind-chat"><ThreadAvatar seed={part.seed} label={part.name} size={14} /><span>{part.text}</span></span>{/if}{:else if part.kind === "file"}<span class="inline-msg-chip kind-file" class:is-dir={part.isDirectory} title={part.path}><LumeIcon name={part.isDirectory ? "folder" : "file"} size={11} /><span>{part.text}</span></span>{:else}{part.text}{/if}{/each}{/if}{/each}</pre>
        {#if !expanded && presentation.kind === "clamped"}
          <span class="message-fade" aria-hidden="true"></span>
        {/if}
      </div>
    {/if}
  {/key}

  {#if collapsible}
    <button type="button" aria-expanded={expanded} onclick={() => (expanded = !expanded)}>
      <span>{expanded ? tr("Show less", "Ver menos") : tr("Show more", "Ver mais")}</span>
      <LumeIcon name="chevron-down" size={12} />
    </button>
  {/if}
</div>
{/if}

<style>
  .workflow-message { min-width: 0; max-width: 100%; display: grid; gap: 6px; justify-items: start; }
  .workflow-heading { display: flex; align-items: center; gap: 7px; color: var(--user-message-text, inherit); font-size: .9em; }
  .workflow-mark { width: 22px; height: 22px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 7px; color: var(--user-message-accent, var(--workspace-accent)); background: color-mix(in srgb, var(--user-message-accent, var(--workspace-accent)) 14%, transparent); }
  .workflow-objective { max-width: 100%; margin: 0; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; color: var(--user-message-muted, var(--workspace-muted)); line-height: 1.5; overflow-wrap: anywhere; }
  .agent-report-note { color: var(--user-message-muted, var(--workspace-muted)); font-size: .74em; }
  .workflow-prompt { max-height: 260px; padding: 8px 10px; overflow: auto; border-radius: 8px; background: color-mix(in srgb, currentColor 6%, transparent); font-size: .85em; }
  .chat-handoff-instruction { -webkit-line-clamp: 6; line-clamp: 6; white-space: pre-wrap; color: var(--user-message-text, inherit); }
  .chat-handoff-actions { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; }
  .collapsible-user-message { min-width: 0; max-width: 100%; margin-top: var(--user-message-content-margin-top, 0); display: grid; gap: 5px; justify-items: end; }
  .message-text-frame { position: relative; min-width: 0; max-width: 100%; }
  pre { min-width: 0; max-width: 100%; margin: 0; overflow-x: hidden; color: var(--user-message-text, inherit); font: var(--user-message-font, inherit); line-height: var(--user-message-line-height, 1.55); overflow-wrap: anywhere; white-space: pre-wrap; word-break: break-word; animation: message-reveal 180ms cubic-bezier(.16, 1, .3, 1); }
  .message-fade { position: absolute; right: 0; bottom: -1px; left: 0; height: 38px; pointer-events: none; background: linear-gradient(180deg, transparent, var(--message-collapse-surface, var(--workspace-user))); -webkit-backdrop-filter: blur(2.5px); backdrop-filter: blur(2.5px); -webkit-mask-image: linear-gradient(transparent, #000 62%); mask-image: linear-gradient(transparent, #000 62%); }
  .pasted-summary { min-height: 30px; padding: 5px 9px; display: flex; align-items: center; border-radius: 8px; color: var(--user-message-muted, var(--workspace-muted)); background: color-mix(in srgb, currentColor 7%, transparent); font: 650 var(--user-message-summary-size, .88em)/1.35 var(--user-message-summary-font, inherit); letter-spacing: -.01em; }
  button { min-height: 24px; padding: 2px 5px 2px 7px; display: inline-flex; align-items: center; justify-content: center; gap: 3px; border: 0; border-radius: 7px; color: var(--user-message-muted, var(--workspace-muted)); background: transparent; font: 700 var(--user-message-action-size, .78em)/1 var(--user-message-action-font, inherit); cursor: pointer; transition: color 120ms ease, background-color 120ms ease; }
  button:hover, button:focus-visible { color: var(--user-message-accent, var(--workspace-accent)); background: color-mix(in srgb, currentColor 9%, transparent); }
  button:focus-visible { outline: 2px solid color-mix(in srgb, var(--user-message-accent, var(--workspace-accent)) 70%, transparent); outline-offset: 2px; }
  button :global(.lume-icon) { transition: transform 180ms cubic-bezier(.16, 1, .3, 1); }
  .expanded button :global(.lume-icon) { transform: rotate(180deg); }

  @keyframes message-reveal { from { opacity: .55; } to { opacity: 1; } }
  pre a { color: var(--user-message-accent, inherit); text-decoration: underline; text-underline-offset: 2px; cursor: pointer; }
  .inline-msg-chip { display: inline-flex; align-items: center; gap: 4px; max-width: 100%; min-height: 0; height: 20px; padding: 0 6px 0 3px; margin: 0 1px; vertical-align: -3px; border-radius: 999px; font-size: .9em; font-weight: 680; line-height: 1; }
  .inline-msg-chip.kind-chat { border: 1px solid color-mix(in srgb, var(--user-message-accent, var(--workspace-accent)) 36%, transparent); background: color-mix(in srgb, var(--user-message-accent, var(--workspace-accent)) 14%, transparent); color: var(--user-message-text, inherit); }
  button.inline-msg-chip.kind-chat { min-height: 0; padding: 0 6px 0 3px; font-family: inherit; font-size: .9em; font-weight: 680; cursor: pointer; }
  button.inline-msg-chip.kind-chat:hover { color: var(--user-message-text, inherit); background: color-mix(in srgb, var(--user-message-accent, var(--workspace-accent)) 22%, transparent); }
  .inline-msg-chip.kind-file { padding: 0 5px; border-radius: 5px; border: 1px solid color-mix(in srgb, #5b8fd9 34%, transparent); background: color-mix(in srgb, #5b8fd9 14%, transparent); color: var(--user-message-text, inherit); font-family: var(--lume-font-code, "SFMono-Regular", Consolas, "Liberation Mono", monospace); font-size: .86em; font-weight: 620; }
  .inline-msg-chip.kind-file.is-dir { border-color: color-mix(in srgb, #d0a142 38%, transparent); background: color-mix(in srgb, #d0a142 14%, transparent); }
  @media (prefers-reduced-motion: reduce) { pre { animation: none; } button :global(.lume-icon) { transition: none; } }
</style>
