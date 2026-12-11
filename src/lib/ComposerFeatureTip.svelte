<script lang="ts">
  import { cubicOut } from "svelte/easing";
  import { fly } from "svelte/transition";
  import type { ComposerTriggers } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import type { ComposerFeatureTipKind } from "$lib/composerFeatureTips";
  import { defaultComposerTriggers, normalizeComposerTriggers } from "$lib/composerTriggers";
  import ThreadAvatar from "$lib/ThreadAvatar.svelte";

  let {
    kind,
    triggers = defaultComposerTriggers,
    language = "en",
    embedded = false,
    onDismiss,
  }: {
    kind: ComposerFeatureTipKind;
    triggers?: ComposerTriggers;
    language?: Language;
    embedded?: boolean;
    onDismiss: () => void;
  } = $props();

  const resolved = $derived(normalizeComposerTriggers(triggers));
  const pt = $derived(language === "pt-BR");

  function tr(english: string, portuguese: string) {
    return pt ? portuguese : english;
  }

  function handleDismiss(event: MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
    onDismiss();
  }
</script>

<aside
  class="feature-tip kind-{kind}"
  class:embedded
  aria-label={tr("Quick feature guide", "Guia rápido da funcionalidade")}
  transition:fly={{ y: 6, duration: 180, easing: cubicOut }}
>
  <header class="tip-top">
    <div class="tip-title-group">
      <span class="tip-badge">{tr("Tip", "Dica")}</span>
      <strong>
        {#if kind === "chats"}
          {tr(`Mention other chats inline with ${resolved.chats}`, `Marque outros chats no texto com ${resolved.chats}`)}
        {:else if kind === "files"}
          {tr(`Highlight files and folders with ${resolved.files}`, `Destaque arquivos e pastas com ${resolved.files}`)}
        {:else}
          {tr(`Quick agent commands with ${resolved.commands}`, `Comandos rápidos com ${resolved.commands}`)}
        {/if}
      </strong>
    </div>
    <button
      type="button"
      class="tip-dismiss"
      onmousedown={(event) => event.preventDefault()}
      onclick={handleDismiss}
    >
      {tr("Got it", "Entendi")}
    </button>
  </header>

  {#if kind === "chats"}
    <div class="tip-preview" aria-hidden="true">
      <div class="preview-sentence">
        <span class="preview-text">{tr("Ask", "Peça para")}</span>
        <span class="demo-chat-chip">
          <ThreadAvatar seed="lume-tip-backend" label="Backend" size={15} />
          <span class="demo-chat-name">{resolved.chats}Backend</span>
          <em class="demo-chat-mode">{tr("Auto", "Auto")}</em>
        </span>
        <span class="preview-text">{tr("to review this API", "revisar esta API")}</span>
      </div>
    </div>

    <div class="tip-modes" aria-label={tr("Chip modes", "Modos do chip")}>
      <span class="mode-pill mode-auto">
        <i></i>
        <b>{tr("Auto", "Auto")}</b>
        <small>{tr("reads context & can delegate", "lê contexto e pode delegar")}</small>
      </span>
      <span class="mode-pill mode-context">
        <i></i>
        <b>{tr("Context", "Contexto")}</b>
        <small>{tr("read-only reference", "só leitura")}</small>
      </span>
      <span class="mode-pill mode-direct">
        <i></i>
        <b>{tr("Direct", "Direto")}</b>
        <small>{tr("sends straight there", "envia direto pro chat")}</small>
      </span>
    </div>

    <p class="tip-footnote">
      {tr(
        "Click the chip inside your message to switch modes, or drag any chat from the sidebar straight here.",
        "Clique no chip dentro da mensagem para alternar o modo, ou arraste um chat da barra lateral direto para cá.",
      )}
    </p>
  {:else if kind === "files"}
    <div class="tip-preview" aria-hidden="true">
      <div class="preview-sentence">
        <span class="preview-text">{tr("Fix spacing in", "Ajuste o layout em")}</span>
        <span class="demo-file-chip">
          <svg width="11" height="11" viewBox="0 0 16 16" fill="none">
            <path d="M4 2.25H9.25L12.5 5.5V13.25C12.5 13.53 12.28 13.75 12 13.75H4C3.72 13.75 3.5 13.53 3.5 13.25V2.75C3.5 2.47 3.72 2.25 4 2.25Z" stroke="currentColor" stroke-width="1.45" stroke-linejoin="round" />
            <path d="M9 2.5V5.75H12.25" stroke="currentColor" stroke-width="1.45" stroke-linejoin="round" />
          </svg>
          <span class="demo-file-trigger">{resolved.files}</span><span class="demo-file-dir">src/</span><span class="demo-file-name">app.css</span>
        </span>
      </div>
    </div>

    <div class="tip-shortcuts">
      <span class="shortcut-pill"><kbd>Enter</kbd> {tr("open folder", "abrir pasta")}</span>
      <span class="shortcut-pill"><kbd>←</kbd> {tr("parent folder", "subir pasta")}</span>
      <span class="shortcut-pill"><kbd>Space</kbd> {tr("pin folder", "fixar pasta")}</span>
      <span class="shortcut-pill"><code>{resolved.files}note:</code> {tr("attach note", "anexar nota")}</span>
    </div>
  {:else}
    <div class="tip-preview" aria-hidden="true">
      <div class="preview-commands">
        <span class="demo-cmd active">{resolved.commands}plan</span>
        <span class="demo-cmd">{resolved.commands}goal</span>
        <span class="demo-cmd">{resolved.commands}todo</span>
        <span class="demo-cmd">{resolved.commands}compact</span>
      </div>
    </div>

    <p class="tip-footnote">
      {tr(
        "Switch into planning, goal, or todo modes, or compact long chats without leaving the text box.",
        "Ative modos como planejamento, metas ou compacte conversas longas sem sair da caixa de texto.",
      )}
    </p>
  {/if}
</aside>

<style>
  .feature-tip {
    box-sizing: border-box;
    width: 100%;
    min-width: 0;
    padding: 10px 11px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    border: 1px solid color-mix(in srgb, var(--workspace-accent) 26%, var(--workspace-line));
    border-radius: 13px;
    background: linear-gradient(
      145deg,
      color-mix(in srgb, var(--workspace-accent) 7%, var(--workspace-raised)),
      color-mix(in srgb, var(--workspace-raised) 96%, transparent)
    );
    backdrop-filter: blur(18px) saturate(150%);
    -webkit-backdrop-filter: blur(18px) saturate(150%);
    box-shadow: 0 12px 30px rgba(8, 18, 13, .16);
    color: var(--workspace-text);
  }

  .feature-tip.embedded {
    margin: 2px 0 6px;
    border-radius: 10px;
    box-shadow: none;
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }

  .tip-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-width: 0;
  }

  .tip-title-group {
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .tip-badge {
    flex: 0 0 auto;
    padding: 2px 6px;
    border-radius: 999px;
    color: var(--workspace-accent);
    background: color-mix(in srgb, var(--workspace-accent) 15%, transparent);
    font-size: 9px;
    font-weight: 800;
    letter-spacing: .04em;
    text-transform: uppercase;
  }

  .tip-title-group strong {
    min-width: 0;
    color: var(--workspace-strong);
    font-size: 11px;
    font-weight: 740;
    line-height: 1.3;
  }

  .tip-dismiss {
    flex: 0 0 auto;
    width: auto !important;
    height: 24px !important;
    padding: 0 10px !important;
    border: 0;
    border-radius: 7px !important;
    color: #f5fbf7 !important;
    background: var(--workspace-accent) !important;
    font-size: 10px;
    font-weight: 740;
    cursor: pointer;
    transition: filter 140ms ease;
  }

  .tip-dismiss:hover {
    filter: brightness(1.08);
  }

  /* Full-width breathing preview box — zero fixed height, zero clipping */
  .tip-preview {
    width: 100%;
    box-sizing: border-box;
    padding: 8px 10px;
    border: 1px solid color-mix(in srgb, var(--workspace-line) 90%, transparent);
    border-radius: 9px;
    background: color-mix(in srgb, var(--workspace-pane) 78%, var(--workspace-subtle));
  }

  .preview-sentence {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px;
    color: var(--workspace-text);
    font-size: 11px;
    line-height: 1.5;
  }

  .preview-text {
    color: var(--workspace-muted);
    font-weight: 560;
  }

  /* Mirrors the actual inline @chat chip from RichPromptEditor */
  .demo-chat-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 6px 2px 3px;
    border: 1px solid color-mix(in srgb, var(--workspace-accent) 44%, var(--workspace-line));
    border-radius: 999px;
    background: color-mix(in srgb, var(--workspace-accent) 14%, var(--workspace-raised));
    color: var(--workspace-strong);
    font-size: 10.5px;
    font-weight: 700;
    line-height: 1.2;
    box-shadow: 0 0 0 0 color-mix(in srgb, var(--workspace-accent) 26%, transparent);
    animation: demo-chip-glow 3.2s ease-in-out infinite;
  }

  .demo-chat-name {
    color: var(--workspace-strong);
  }

  .demo-chat-mode {
    padding: 1px 5px;
    border-radius: 999px;
    color: var(--workspace-accent);
    background: color-mix(in srgb, var(--workspace-accent) 16%, transparent);
    font-size: 8.5px;
    font-style: normal;
    font-weight: 800;
    letter-spacing: .02em;
    text-transform: uppercase;
  }

  /* Mirrors the actual inline #file chip from RichPromptEditor */
  .demo-file-chip {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 2px 6px;
    border: 1px solid color-mix(in srgb, #5b8fd9 42%, var(--workspace-line));
    border-radius: 6px;
    background: color-mix(in srgb, #5b8fd9 14%, var(--workspace-raised));
    color: #5b8fd9;
    font: 620 10px/1.25 var(--lume-font-code, "SFMono-Regular", Consolas, "Liberation Mono", monospace);
  }

  .demo-file-trigger {
    color: #5b8fd9;
    font-weight: 800;
  }

  .demo-file-dir {
    color: var(--workspace-muted);
  }

  .demo-file-name {
    color: var(--workspace-strong);
    font-weight: 700;
  }

  /* Clean 3-mode legend for @chat chips */
  .tip-modes {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .mode-pill {
    padding: 3px 7px;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    border: 1px solid var(--workspace-line);
    border-radius: 8px;
    background: color-mix(in srgb, var(--workspace-subtle) 85%, transparent);
    font-size: 10px;
    line-height: 1.25;
  }

  .mode-pill i {
    width: 6px;
    height: 6px;
    flex: 0 0 auto;
    border-radius: 50%;
    background: var(--workspace-muted);
  }

  .mode-pill b {
    color: var(--workspace-strong);
    font-weight: 740;
  }

  .mode-pill small {
    color: var(--workspace-muted);
    font-size: 9.5px;
    font-weight: 560;
  }

  .mode-pill.mode-auto {
    border-color: color-mix(in srgb, var(--workspace-accent) 32%, var(--workspace-line));
    background: color-mix(in srgb, var(--workspace-accent) 9%, var(--workspace-raised));
  }

  .mode-pill.mode-auto i {
    background: var(--workspace-accent);
  }

  .mode-pill.mode-direct {
    border-color: color-mix(in srgb, #4e98ca 36%, var(--workspace-line));
    background: color-mix(in srgb, #4e98ca 10%, var(--workspace-raised));
  }

  .mode-pill.mode-direct i {
    background: #4e98ca;
  }

  /* Commands & shortcuts */
  .preview-commands {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }

  .demo-cmd {
    padding: 3px 7px;
    border: 1px solid var(--workspace-line);
    border-radius: 6px;
    background: var(--workspace-raised);
    color: var(--workspace-muted);
    font: 700 10px/1.2 var(--lume-font-code, "SFMono-Regular", Consolas, "Liberation Mono", monospace);
  }

  .demo-cmd.active {
    border-color: color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line));
    background: color-mix(in srgb, var(--workspace-accent) 14%, var(--workspace-raised));
    color: var(--workspace-accent);
  }

  .tip-shortcuts {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .shortcut-pill {
    padding: 2.5px 7px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    border: 1px solid var(--workspace-line);
    border-radius: 7px;
    background: color-mix(in srgb, var(--workspace-subtle) 85%, transparent);
    color: var(--workspace-muted);
    font-size: 9.5px;
    font-weight: 600;
  }

  .shortcut-pill kbd,
  .shortcut-pill code {
    color: var(--workspace-strong);
    font: 700 9.5px/1 var(--lume-font-code, "SFMono-Regular", Consolas, "Liberation Mono", monospace);
  }

  .tip-footnote {
    margin: 0;
    color: var(--workspace-muted);
    font-size: 10px;
    line-height: 1.45;
  }

  @keyframes demo-chip-glow {
    0%, 100% {
      box-shadow: 0 0 0 0 color-mix(in srgb, var(--workspace-accent) 0%, transparent);
    }
    50% {
      box-shadow: 0 0 0 3px color-mix(in srgb, var(--workspace-accent) 18%, transparent);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .demo-chat-chip {
      animation: none;
    }
  }
</style>
