<script lang="ts">
  import type { ContextCompactionSettings } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import {
    AUTO_COMPACT_TOKEN_PRESETS,
    CONTEXT_WARNING_TOKEN_PRESETS,
    MAX_CODEX_COMPACT_PERCENT,
    MAX_CONTEXT_TOKEN_THRESHOLD,
    MIN_CODEX_COMPACT_PERCENT,
    MIN_CONTEXT_TOKEN_THRESHOLD,
    clampCodexCompactPercent,
    defaultContextCompactionSettings,
    formatTokenThreshold,
    isContextCompactionCustomized,
    normalizeContextCompaction,
    parseTokenThresholdK,
  } from "$lib/contextCompaction";

  let {
    settings,
    language,
    dark = false,
    disabled = false,
    onChange,
  }: {
    settings: ContextCompactionSettings;
    language: Language;
    dark?: boolean;
    disabled?: boolean;
    onChange: (next: ContextCompactionSettings) => unknown;
  } = $props();

  const resolved = $derived(normalizeContextCompaction(settings));
  const customized = $derived(isContextCompactionCustomized(resolved));

  let warningKText = $state("");
  let autoCompactKText = $state("");
  let editingWarning = $state(false);
  let editingAutoCompact = $state(false);

  $effect(() => {
    if (!editingWarning) warningKText = String(Math.round(resolved.warningTokens / 1_000));
  });

  $effect(() => {
    if (!editingAutoCompact) autoCompactKText = String(Math.round(resolved.autoCompactTokens / 1_000));
  });

  function tr(english: string, portuguese: string) {
    return language === "pt-BR" ? portuguese : english;
  }

  function patch(partial: Partial<ContextCompactionSettings>) {
    void onChange(normalizeContextCompaction({ ...resolved, ...partial }));
  }

  function commitWarningK() {
    editingWarning = false;
    const nextTokens = parseTokenThresholdK(warningKText, resolved.warningTokens);
    warningKText = String(Math.round(nextTokens / 1_000));
    if (nextTokens !== resolved.warningTokens) patch({ warningTokens: nextTokens });
  }

  function commitAutoCompactK() {
    editingAutoCompact = false;
    const nextTokens = parseTokenThresholdK(autoCompactKText, resolved.autoCompactTokens);
    autoCompactKText = String(Math.round(nextTokens / 1_000));
    if (nextTokens !== resolved.autoCompactTokens) patch({ autoCompactTokens: nextTokens });
  }

  function resetAll() {
    editingWarning = false;
    editingAutoCompact = false;
    void onChange({ ...defaultContextCompactionSettings });
  }

  function handleKeyCommit(event: KeyboardEvent, commit: () => void) {
    if (event.key === "Enter") {
      event.preventDefault();
      commit();
      (event.currentTarget as HTMLInputElement).blur();
    }
  }
</script>

<section class="cc-root" class:dark aria-label={tr("Context & compaction", "Contexto e compactação")}>
  <div class="cc-head">
    <span>
      <strong>{tr("Context & compaction", "Contexto e compactação")}</strong>
      <small>{tr("Set token limits for warnings and automatic compaction", "Defina limites de tokens para aviso e auto-compactação")}</small>
    </span>
    {#if customized}
      <button class="cc-reset" type="button" {disabled} onclick={resetAll}>
        {tr("Reset", "Padrão")}
      </button>
    {/if}
  </div>

  <div class="cc-card">
    <div class="cc-card-row">
      <div class="cc-copy">
        <strong>{tr("Warning threshold", "Limite para aviso")}</strong>
        <small>{tr(`Show the heavy-chat banner starting at ${formatTokenThreshold(resolved.warningTokens)} tokens`, `Mostrar o aviso de chat pesado a partir de ${formatTokenThreshold(resolved.warningTokens)} tokens`)}</small>
      </div>
      <label class="cc-token-input" title={tr("Thousands of tokens (20k–1000k)", "Milhares de tokens (20k–1000k)")}>
        <input
          type="number"
          inputmode="numeric"
          min={MIN_CONTEXT_TOKEN_THRESHOLD / 1_000}
          max={MAX_CONTEXT_TOKEN_THRESHOLD / 1_000}
          step="10"
          aria-label={tr("Warning threshold in thousands of tokens", "Limite de aviso em milhares de tokens")}
          {disabled}
          value={warningKText}
          onfocus={() => (editingWarning = true)}
          oninput={(event) => (warningKText = event.currentTarget.value)}
          onblur={commitWarningK}
          onkeydown={(event) => handleKeyCommit(event, commitWarningK)}
        />
        <span>k</span>
      </label>
    </div>
    <div class="cc-presets" role="group" aria-label={tr("Warning threshold presets", "Atalhos de limite para aviso")}>
      {#each CONTEXT_WARNING_TOKEN_PRESETS as preset (preset)}
        <button
          type="button"
          class:active={resolved.warningTokens === preset}
          aria-pressed={resolved.warningTokens === preset}
          {disabled}
          onclick={() => patch({ warningTokens: preset })}
        >
          {formatTokenThreshold(preset)}
        </button>
      {/each}
    </div>
  </div>

  <div class="cc-card">
    <label class="cc-card-row cc-toggle-row">
      <div class="cc-copy">
        <strong>{tr("Auto-compact heavy chats", "Auto-compactar chats pesados")}</strong>
        <small>{tr(`Claude Code & Antigravity, when idle above ${formatTokenThreshold(resolved.autoCompactTokens)} tokens`, `Claude Code e Antigravity, quando parado acima de ${formatTokenThreshold(resolved.autoCompactTokens)} tokens`)}</small>
      </div>
      <input
        class="cc-switch"
        type="checkbox"
        checked={resolved.autoCompactEnabled}
        {disabled}
        onchange={(event) => patch({ autoCompactEnabled: event.currentTarget.checked })}
      />
    </label>
    <div class="cc-sub" class:muted={!resolved.autoCompactEnabled}>
      <div class="cc-card-row">
        <span class="cc-sub-label">{tr("Auto-compact threshold", "Limite da auto-compactação")}</span>
        <label class="cc-token-input" title={tr("Thousands of tokens (20k–1000k)", "Milhares de tokens (20k–1000k)")}>
          <input
            type="number"
            inputmode="numeric"
            min={MIN_CONTEXT_TOKEN_THRESHOLD / 1_000}
            max={MAX_CONTEXT_TOKEN_THRESHOLD / 1_000}
            step="10"
            aria-label={tr("Auto-compact threshold in thousands of tokens", "Limite de auto-compactação em milhares de tokens")}
            {disabled}
            value={autoCompactKText}
            onfocus={() => (editingAutoCompact = true)}
            oninput={(event) => (autoCompactKText = event.currentTarget.value)}
            onblur={commitAutoCompactK}
            onkeydown={(event) => handleKeyCommit(event, commitAutoCompactK)}
          />
          <span>k</span>
        </label>
      </div>
      <div class="cc-presets" role="group" aria-label={tr("Auto-compact threshold presets", "Atalhos de limite para auto-compactação")}>
        {#each AUTO_COMPACT_TOKEN_PRESETS as preset (preset)}
          <button
            type="button"
            class:active={resolved.autoCompactTokens === preset}
            aria-pressed={resolved.autoCompactTokens === preset}
            {disabled}
            onclick={() => patch({ autoCompactTokens: preset })}
          >
            {formatTokenThreshold(preset)}
          </button>
        {/each}
      </div>
    </div>
  </div>

  <div class="cc-card">
    <label class="cc-card-row cc-toggle-row">
      <div class="cc-copy">
        <strong>{tr("Auto-compact Codex early", "Auto-compactar Codex antecipadamente")}</strong>
        <small>{tr(`When idle at ${resolved.codexAutoCompactPercent}% of the context window`, `Quando parado com ${resolved.codexAutoCompactPercent}% da janela de contexto`)}</small>
      </div>
      <input
        class="cc-switch"
        type="checkbox"
        checked={resolved.codexAutoCompactEnabled}
        {disabled}
        onchange={(event) => patch({ codexAutoCompactEnabled: event.currentTarget.checked })}
      />
    </label>
    <div class="cc-sub cc-codex-range" class:muted={!resolved.codexAutoCompactEnabled}>
      <span class="cc-sub-label">{tr("Context window (%)", "Janela de contexto (%)")}</span>
      <div class="cc-range-wrap">
        <input
          class="cc-range"
          type="range"
          min={MIN_CODEX_COMPACT_PERCENT}
          max={MAX_CODEX_COMPACT_PERCENT}
          step="5"
          aria-label={tr("Codex auto-compact percentage", "Porcentagem de auto-compactação do Codex")}
          {disabled}
          value={resolved.codexAutoCompactPercent}
          oninput={(event) => patch({ codexAutoCompactPercent: clampCodexCompactPercent(event.currentTarget.value, resolved.codexAutoCompactPercent) })}
        />
        <output class="cc-percent-pill">{resolved.codexAutoCompactPercent}%</output>
      </div>
    </div>
  </div>
</section>

<style>
  .cc-root {
    --cc-strong: var(--workspace-strong, var(--lume-ink-strong-light, #1b2420));
    --cc-muted: var(--workspace-muted, var(--lume-ink-muted-light, #66756e));
    --cc-line: var(--workspace-line, var(--lume-line-light, rgba(20, 35, 28, 0.12)));
    --cc-subtle: var(--workspace-subtle, var(--lume-surface-light, rgba(20, 35, 28, 0.04)));
    --cc-raised: var(--workspace-raised, var(--lume-raised-light, #ffffff));
    --cc-accent: var(--workspace-accent, var(--lume-accent, #2e7d5a));
    min-width: 0;
    padding: 8px 0 12px;
    display: grid;
    gap: 8px;
    border-bottom: 1px solid color-mix(in srgb, var(--cc-line) 62%, transparent);
  }
  .cc-root.dark {
    --cc-strong: var(--workspace-strong, var(--lume-ink-strong-dark, #e8efe9));
    --cc-muted: var(--workspace-muted, var(--lume-ink-muted-dark, #98a8a0));
    --cc-line: var(--workspace-line, var(--lume-line-dark, rgba(232, 239, 233, 0.12)));
    --cc-subtle: var(--workspace-subtle, var(--lume-surface-dark, rgba(255, 255, 255, 0.04)));
    --cc-raised: var(--workspace-raised, var(--lume-raised-dark, #1c2421));
  }
  .cc-head {
    min-height: 36px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .cc-head > span,
  .cc-copy {
    min-width: 0;
    flex: 1;
    display: grid;
    gap: 2px;
  }
  .cc-head strong,
  .cc-copy strong {
    color: var(--cc-strong);
    font-size: 10px;
    font-weight: 730;
    line-height: 1.3;
  }
  .cc-head small,
  .cc-copy small {
    color: var(--cc-muted);
    font-size: 10px;
    line-height: 1.35;
  }
  .cc-reset {
    height: 26px;
    padding: 0 10px;
    flex: 0 0 auto;
    border: 1px solid var(--cc-line);
    border-radius: 7px;
    color: var(--cc-strong);
    background: var(--cc-raised);
    font: 650 10px/1 var(--lume-font-ui, Inter, sans-serif);
    cursor: pointer;
    transition: color 140ms ease, border-color 140ms ease, background 140ms ease;
  }
  .cc-reset:hover:not(:disabled) {
    color: var(--cc-accent);
    border-color: color-mix(in srgb, var(--cc-accent) 45%, var(--cc-line));
  }
  .cc-reset:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .cc-card {
    min-width: 0;
    padding: 9px 10px;
    display: grid;
    gap: 8px;
    border: 1px solid color-mix(in srgb, var(--cc-line) 85%, transparent);
    border-radius: 10px;
    background: var(--cc-subtle);
  }
  .cc-card-row {
    min-width: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .cc-toggle-row {
    cursor: pointer;
  }
  .cc-token-input {
    height: 28px;
    padding: 0 8px 0 6px;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    flex: 0 0 auto;
    border: 1px solid var(--cc-line);
    border-radius: 8px;
    background: var(--cc-raised);
    transition: border-color 140ms ease, box-shadow 140ms ease;
  }
  .cc-token-input:focus-within {
    border-color: color-mix(in srgb, var(--cc-accent) 65%, var(--cc-line));
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--cc-accent) 18%, transparent);
  }
  .cc-token-input input {
    width: 46px;
    padding: 0;
    border: 0;
    outline: none;
    color: var(--cc-strong);
    background: transparent;
    font: 720 11px/1 var(--lume-font-code, ui-monospace, monospace);
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
  .cc-token-input input::-webkit-inner-spin-button,
  .cc-token-input input::-webkit-outer-spin-button {
    opacity: 0.55;
  }
  .cc-token-input span {
    color: var(--cc-muted);
    font: 700 10px/1 var(--lume-font-code, ui-monospace, monospace);
    user-select: none;
  }
  .cc-presets {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .cc-presets button {
    height: 23px;
    padding: 0 8px;
    border: 1px solid color-mix(in srgb, var(--cc-line) 85%, transparent);
    border-radius: 999px;
    color: var(--cc-muted);
    background: var(--cc-raised);
    font: 680 10px/1 var(--lume-font-code, ui-monospace, monospace);
    font-variant-numeric: tabular-nums;
    cursor: pointer;
    transition: color 140ms ease, border-color 140ms ease, background 140ms ease, transform 120ms ease;
  }
  .cc-presets button:hover:not(:disabled) {
    color: var(--cc-strong);
    border-color: color-mix(in srgb, var(--cc-accent) 42%, var(--cc-line));
  }
  .cc-presets button:active:not(:disabled) {
    transform: scale(0.96);
  }
  .cc-presets button.active {
    color: var(--cc-accent);
    border-color: color-mix(in srgb, var(--cc-accent) 55%, var(--cc-line));
    background: color-mix(in srgb, var(--cc-accent) 12%, var(--cc-raised));
  }
  .cc-presets button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .cc-sub {
    padding-top: 8px;
    display: grid;
    gap: 7px;
    border-top: 1px solid color-mix(in srgb, var(--cc-line) 55%, transparent);
    transition: opacity 160ms ease;
  }
  .cc-sub.muted {
    opacity: 0.62;
  }
  .cc-sub-label {
    color: var(--cc-muted);
    font-size: 10px;
    font-weight: 680;
  }
  .cc-codex-range {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
  }
  .cc-range-wrap {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 0 1 165px;
  }
  .cc-range {
    width: 100%;
    min-width: 80px;
    accent-color: var(--cc-accent);
    cursor: pointer;
  }
  .cc-percent-pill {
    min-width: 36px;
    padding: 3px 6px;
    border: 1px solid var(--cc-line);
    border-radius: 6px;
    color: var(--cc-strong);
    background: var(--cc-raised);
    font: 720 10px/1 var(--lume-font-code, ui-monospace, monospace);
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
  .cc-switch {
    position: relative;
    width: 36px;
    height: 21px;
    flex: 0 0 auto;
    appearance: none;
    border: 1px solid var(--cc-line);
    border-radius: 999px;
    background: color-mix(in srgb, var(--cc-muted) 16%, transparent);
    cursor: pointer;
    transition: border-color 180ms ease, background-color 220ms var(--lume-ease-apple, cubic-bezier(0.22, 1, 0.36, 1));
  }
  .cc-switch::after {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 15px;
    height: 15px;
    border-radius: 999px;
    background: #fff;
    box-shadow: 0 1px 4px rgba(10, 22, 16, 0.24);
    content: "";
    transition: transform 240ms var(--lume-ease-spring, cubic-bezier(0.34, 1.4, 0.64, 1)), width 160ms ease;
  }
  .cc-switch:active:not(:disabled)::after {
    width: 18px;
  }
  .cc-switch:checked {
    border-color: transparent;
    background: var(--cc-accent);
  }
  .cc-switch:checked::after {
    transform: translateX(15px);
  }
  .cc-switch:checked:active:not(:disabled)::after {
    transform: translateX(12px);
  }
  .cc-switch:disabled {
    opacity: 0.55;
    cursor: wait;
  }
  button:focus-visible,
  input:focus-visible {
    outline: 2px solid color-mix(in srgb, var(--cc-accent) 65%, transparent);
    outline-offset: 2px;
  }
  @media (prefers-reduced-motion: reduce) {
    .cc-root *,
    .cc-root *::after {
      transition: none !important;
    }
  }
</style>
