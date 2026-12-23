<script module lang="ts">
  type HandoffCardState = {
    expanded: boolean;
    settled: boolean;
  };

  /** Remembers whether each handoff has already played its initial 2s preview or been toggled by the user. */
  const handoffCardStates = new Map<string, HandoffCardState>();

  export function resetChatHandoffCardStates() {
    handoffCardStates.clear();
  }
</script>

<script lang="ts">
  import { cubicOut } from "svelte/easing";
  import { slide } from "svelte/transition";
  import type { ChatHandoffRecord } from "$lib/lume";
  import type { Language } from "$lib/i18n";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import ThreadAvatar from "$lib/ThreadAvatar.svelte";

  let {
    handoff,
    language = "en",
    busy = false,
    autoCollapseMs = 2000,
    onConfirm,
    onDismiss,
    onOpenSession,
    onSaveWorkflow,
  } = $props<{
    handoff: ChatHandoffRecord;
    language?: Language;
    busy?: boolean;
    autoCollapseMs?: number;
    onConfirm?: (handoff: ChatHandoffRecord, editedInstruction?: string) => void | Promise<void>;
    onDismiss?: (handoff: ChatHandoffRecord) => void | Promise<void>;
    onOpenSession?: (sessionId: string) => void;
    onSaveWorkflow?: (sourceSessionId: string, targetSessionId: string) => void | Promise<void>;
  }>();

  let expanded = $state(true);
  let editing = $state(false);
  let draft = $state("");
  let collapseTimer: ReturnType<typeof setTimeout> | null = null;

  function tr(english: string, portuguese: string) {
    return language === "pt-BR" ? portuguese : english;
  }

  function motionDuration(duration: number) {
    return typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches
      ? 0
      : duration;
  }

  function clearCollapseTimer() {
    if (collapseTimer !== null) {
      clearTimeout(collapseTimer);
      collapseTimer = null;
    }
  }

  $effect(() => {
    const id = handoff.id;
    clearCollapseTimer();
    editing = false;
    draft = "";

    const existing = handoffCardStates.get(id);
    if (existing?.settled) {
      expanded = existing.expanded;
      return;
    }

    expanded = true;
    handoffCardStates.set(id, { expanded: true, settled: false });
    collapseTimer = setTimeout(() => {
      collapseTimer = null;
      const latest = handoffCardStates.get(id);
      if (latest?.settled || editing) return;
      expanded = false;
      handoffCardStates.set(id, { expanded: false, settled: true });
    }, autoCollapseMs);

    return () => {
      clearCollapseTimer();
      const latest = handoffCardStates.get(id);
      if (latest && !latest.settled) {
        handoffCardStates.set(id, { expanded: false, settled: true });
      }
    };
  });

  function toggleExpanded() {
    clearCollapseTimer();
    expanded = !expanded;
    handoffCardStates.set(handoff.id, { expanded, settled: true });
  }

  function startEditing() {
    clearCollapseTimer();
    expanded = true;
    editing = true;
    draft = handoff.instruction;
    handoffCardStates.set(handoff.id, { expanded: true, settled: true });
  }

  function cancelEditing() {
    editing = false;
    draft = "";
  }

  async function submitConfirm() {
    if (!onConfirm) return;
    const edited = editing ? draft : undefined;
    await onConfirm(handoff, edited);
    editing = false;
    draft = "";
  }

  async function submitDismiss() {
    if (!onDismiss) return;
    await onDismiss(handoff);
    editing = false;
    draft = "";
  }

  const bodyId = $derived(`chat-handoff-body-${handoff.id.replace(/[^a-zA-Z0-9_-]/g, "_")}`);
</script>

<section
  class="chat-handoff-card status-{handoff.status}"
  class:collapsed={!expanded}
  aria-label={tr(`Handoff to ${handoff.targetName}`, `Handoff para ${handoff.targetName}`)}
>
  <header>
    <button
      type="button"
      class="handoff-header-toggle"
      aria-expanded={expanded}
      aria-controls={bodyId}
      title={expanded ? tr("Collapse details", "Recolher detalhes") : tr("Expand details", "Expandir detalhes")}
      onclick={toggleExpanded}
    >
      <ThreadAvatar seed={handoff.targetSeed} label={handoff.targetName} size={20} />
      <strong>
        {#if handoff.status === "sent"}
          {handoff.direct
            ? tr(`Sent to ${handoff.targetName}`, `Enviado para ${handoff.targetName}`)
            : tr(`Delegated to ${handoff.targetName}`, `Delegado para ${handoff.targetName}`)}
        {:else if handoff.status === "pending_confirmation"}
          {tr(`Confirm handoff to ${handoff.targetName}`, `Confirmar envio para ${handoff.targetName}`)}
        {:else}
          {tr(`Could not send to ${handoff.targetName}`, `Falha ao enviar para ${handoff.targetName}`)}
        {/if}
      </strong>
      <span class="handoff-status-pill">
        {handoff.status === "sent"
          ? tr("Sent", "Enviado")
          : handoff.status === "pending_confirmation"
            ? tr("Review", "Revisar")
            : tr("Failed", "Falhou")}
      </span>
      <span class="handoff-chevron" class:expanded aria-hidden="true">
        <LumeIcon name="chevron-down" size={14} />
      </span>
    </button>
  </header>

  {#if expanded}
    <div
      id={bodyId}
      class="handoff-body"
      in:slide={{ duration: motionDuration(210), easing: cubicOut }}
      out:slide={{ duration: motionDuration(180), easing: cubicOut }}
    >
      {#if editing}
        <textarea
          class="handoff-edit-input"
          bind:value={draft}
          rows="3"
          aria-label={tr("Handoff instruction", "Instrução do handoff")}
        ></textarea>
      {:else}
        <p class="handoff-instruction">{handoff.instruction}</p>
      {/if}
    </div>
  {/if}

  {#if handoff.error}
    <p class="handoff-error" role="alert">{handoff.error}</p>
  {/if}

  <footer>
    {#if handoff.status === "pending_confirmation" || handoff.status === "failed"}
      <button
        class="primary"
        type="button"
        disabled={busy}
        onclick={() => void submitConfirm()}
      >
        <LumeIcon name="send" size={12} />
        {handoff.status === "failed" ? tr("Retry", "Tentar de novo") : tr("Send now", "Enviar agora")}
      </button>
      {#if editing}
        <button type="button" onclick={cancelEditing}>{tr("Cancel", "Cancelar")}</button>
      {:else}
        <button type="button" onclick={startEditing}>{tr("Edit", "Editar")}</button>
      {/if}
      <button type="button" disabled={busy} onclick={() => void submitDismiss()}>{tr("Dismiss", "Descartar")}</button>
    {/if}
    {#if onOpenSession}
      <button
        type="button"
        title={tr(`Open ${handoff.targetName} side by side`, `Abrir ${handoff.targetName} ao lado`)}
        onclick={() => onOpenSession(handoff.targetSessionId)}
      >
        <LumeIcon name="split" size={12} />
        {tr(`Open ${handoff.targetName}`, `Abrir ${handoff.targetName}`)}
      </button>
    {/if}
    {#if onSaveWorkflow}
      <button type="button" onclick={() => void onSaveWorkflow(handoff.sourceSessionId, handoff.targetSessionId)}>
        <LumeIcon name="branch" size={12} />
        {tr("Save as workflow", "Salvar como workflow")}
      </button>
    {/if}
  </footer>
</section>

<style>
  .chat-handoff-card {
    width: min(100%, 540px);
    padding: 8px 12px 10px;
    display: grid;
    gap: 8px;
    border: 1px solid color-mix(in srgb, var(--workspace-accent) 30%, var(--workspace-line));
    border-radius: 12px;
    background: color-mix(in srgb, var(--workspace-accent) 6%, var(--workspace-raised));
    transition: border-color 150ms ease, background-color 150ms ease;
  }
  .chat-handoff-card.status-pending_confirmation {
    border-color: color-mix(in srgb, #d0a142 52%, var(--workspace-line));
    background: color-mix(in srgb, #d0a142 9%, var(--workspace-raised));
  }
  .chat-handoff-card.status-failed {
    border-color: color-mix(in srgb, #d85c64 52%, var(--workspace-line));
    background: color-mix(in srgb, #d85c64 8%, var(--workspace-raised));
  }
  .chat-handoff-card > header {
    min-width: 0;
  }
  .handoff-header-toggle {
    width: calc(100% + 8px);
    min-width: 0;
    margin: -2px -4px;
    padding: 4px;
    display: flex;
    align-items: center;
    gap: 8px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: inherit;
    text-align: left;
    cursor: pointer;
    transition: background-color 140ms ease;
  }
  .handoff-header-toggle:hover {
    background: color-mix(in srgb, var(--workspace-text) 6%, transparent);
  }
  .handoff-header-toggle:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--workspace-accent) 68%, transparent);
    outline-offset: 1px;
  }
  .handoff-header-toggle strong {
    min-width: 0;
    flex: 1;
    overflow: hidden;
    color: var(--workspace-strong);
    font-size: var(--workspace-chat-small-size);
    font-weight: 740;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .handoff-status-pill {
    flex: 0 0 auto;
    padding: 2px 7px;
    border-radius: 999px;
    color: var(--workspace-accent);
    background: color-mix(in srgb, var(--workspace-accent) 14%, transparent);
    font-size: var(--workspace-chat-tiny-size);
    font-weight: 750;
    text-transform: uppercase;
    letter-spacing: .04em;
  }
  .chat-handoff-card.status-pending_confirmation .handoff-status-pill {
    color: #b9852a;
    background: color-mix(in srgb, #d0a142 18%, transparent);
  }
  .chat-handoff-card.status-failed .handoff-status-pill {
    color: #d85c64;
    background: color-mix(in srgb, #d85c64 16%, transparent);
  }
  .handoff-chevron {
    flex: 0 0 auto;
    width: 22px;
    height: 22px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 6px;
    color: var(--workspace-muted);
    transition: transform 200ms cubic-bezier(.16, 1, .3, 1), color 140ms ease;
  }
  .handoff-header-toggle:hover .handoff-chevron {
    color: var(--workspace-strong);
  }
  .handoff-chevron.expanded {
    transform: rotate(180deg);
  }
  .handoff-body {
    min-width: 0;
    display: grid;
    gap: 6px;
  }
  .handoff-instruction {
    margin: 0;
    color: var(--workspace-text);
    font-size: var(--workspace-chat-small-size);
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .handoff-edit-input {
    width: 100%;
    min-width: 0;
    padding: 7px 9px;
    border: 1px solid var(--workspace-line);
    border-radius: 8px;
    color: var(--workspace-strong);
    background: var(--workspace-pane);
    font: inherit;
    font-size: var(--workspace-chat-small-size);
    line-height: 1.45;
    resize: vertical;
  }
  .handoff-error {
    margin: 0;
    color: #d85c64;
    font-size: var(--workspace-chat-tiny-size);
    line-height: 1.4;
  }
  .chat-handoff-card > footer {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chat-handoff-card > footer button {
    min-height: 26px;
    padding: 0 9px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border: 1px solid var(--workspace-line);
    border-radius: 8px;
    color: var(--workspace-text);
    background: var(--workspace-raised);
    font-size: var(--workspace-chat-tiny-size);
    font-weight: 700;
    cursor: pointer;
    transition: border-color 140ms ease, color 140ms ease, background-color 140ms ease, filter 140ms ease;
  }
  .chat-handoff-card > footer button:hover:not(:disabled) {
    border-color: var(--workspace-accent);
    color: var(--workspace-accent);
  }
  .chat-handoff-card > footer button.primary {
    border-color: transparent;
    color: var(--workspace-on-accent);
    background: var(--workspace-accent);
  }
  .chat-handoff-card > footer button.primary:hover:not(:disabled) {
    color: #f5fbf7;
    filter: brightness(1.06);
  }
  .chat-handoff-card > footer button:disabled {
    opacity: .5;
    cursor: wait;
  }
  @media (prefers-reduced-motion: reduce) {
    .chat-handoff-card,
    .handoff-header-toggle,
    .handoff-chevron,
    .chat-handoff-card > footer button {
      transition: none;
    }
  }
</style>
