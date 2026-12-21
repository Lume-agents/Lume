<script lang="ts">
  import LumeIcon from "$lib/LumeIcon.svelte";
  import type { SessionActivity } from "$lib/domain";
  import type { Language } from "$lib/i18n";

  /** A `!command` you ran from the chat: the command, how it ended and what it printed. */
  let { activity, language, onSendToAgent }: {
    activity: SessionActivity;
    language: Language;
    onSendToAgent?: (text: string) => void;
  } = $props();

  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);
  let open = $state(false);
  const exit = $derived(/:exit:(\d+|none)$/.exec(activity.id)?.[1]);
  const exitCode = $derived(exit && exit !== "none" ? Number(exit) : null);
  const output = $derived(activity.detail?.trimEnd() ?? "");
  const lines = $derived(output ? output.split("\n").length : 0);
  const status = $derived(
    activity.status === "completed"
      ? tr("Done", "Concluído")
      : activity.status === "interrupted"
        ? tr("Stopped", "Interrompido")
        : exitCode !== null ? tr(`Exit code ${exitCode}`, `Código ${exitCode}`) : tr("Failed", "Falhou"),
  );

  function sendToAgent() {
    const ended = activity.status === "completed" ? "" : ` (${status.toLowerCase()})`;
    onSendToAgent?.(
      tr(`I ran \`${activity.title}\`${ended}:`, `Rodei \`${activity.title}\`${ended}:`)
        + (output ? `\n\n\`\`\`\n${output}\n\`\`\`\n` : "\n"),
    );
  }
</script>

<section class="user-command" class:failed={activity.status === "failed"} class:stopped={activity.status === "interrupted"}>
  <header>
    <button class="command-toggle" type="button" disabled={!output} aria-expanded={open} onclick={() => (open = !open)}
      title={output ? (open ? tr("Hide the output", "Ocultar a saída") : tr("Show the output", "Mostrar a saída")) : tr("No output", "Sem saída")}>
      <span class="prompt-mark" aria-hidden="true">!</span>
      <code>{activity.title}</code>
      {#if output}<span class="lines">{tr(`${lines} line${lines === 1 ? "" : "s"}`, `${lines} linha${lines === 1 ? "" : "s"}`)}</span>{/if}
      <span class="status">{status}</span>
      {#if output}<span class="chevron" class:open><LumeIcon name="chevron-down" size={11} /></span>{/if}
    </button>
    {#if onSendToAgent}
      <button class="send" type="button" onclick={sendToAgent} aria-label={tr("Send to agent", "Enviar ao agente")}
        title={tr("Put the command and its output in the message box", "Colocar o comando e a saída na caixa de mensagem")}>
        <LumeIcon name="send" size={11} />
      </button>
    {/if}
  </header>
  {#if open && output}
    <pre>{output}</pre>
  {/if}
</section>

<style>
  .user-command { width: min(100%, 560px); margin-left: auto; overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 12px; background: var(--workspace-subtle); }
  header { display: flex; align-items: center; }
  button { border: 0; background: transparent; color: inherit; font: inherit; cursor: pointer; }
  .command-toggle { min-width: 0; flex: 1; min-height: 32px; padding: 5px 6px 5px 9px; display: flex; align-items: center; gap: 7px; text-align: left; }
  .command-toggle:disabled { cursor: default; }
  .prompt-mark { flex: none; width: 17px; height: 17px; display: grid; place-items: center; border-radius: 5px; color: #4e98ca; background: color-mix(in srgb, #4e98ca 13%, transparent); font-family: var(--lume-font-code, "SFMono-Regular", Consolas, monospace); font-size: 11px; font-weight: 800; }
  code { min-width: 0; flex: 1; overflow: hidden; color: var(--workspace-strong); font-family: var(--lume-font-code, "SFMono-Regular", Consolas, "Liberation Mono", monospace); font-size: var(--workspace-chat-small-size, 12px); font-weight: 650; text-overflow: ellipsis; white-space: nowrap; }
  .lines { flex: none; color: var(--workspace-muted); font-size: 10px; font-weight: 650; }
  .status { flex: none; padding: 1px 7px; border-radius: 999px; color: #3f9a6b; background: color-mix(in srgb, #3f9a6b 11%, transparent); font-size: 10px; font-weight: 740; }
  .failed .status { color: #d85c64; background: color-mix(in srgb, #d85c64 11%, transparent); }
  .stopped .status { color: var(--workspace-muted); background: color-mix(in srgb, var(--workspace-strong) 7%, transparent); }
  .chevron { flex: none; display: grid; color: var(--workspace-muted); transition: rotate 180ms var(--lume-ease-out); }
  .chevron.open { rotate: 180deg; }
  .send { flex: none; width: 28px; height: 28px; margin-right: 3px; display: grid; place-items: center; border-radius: 8px; color: var(--workspace-muted); transition: var(--lume-tactile); }
  .send:hover { color: var(--workspace-strong); background: color-mix(in srgb, var(--workspace-strong) 7%, transparent); }
  .send:active { scale: .94; }
  pre { max-height: 260px; margin: 0; padding: 8px 11px 10px; overflow: auto; border-top: 1px solid var(--workspace-line); color: var(--workspace-strong); background: var(--workspace-raised); font-family: var(--lume-font-code, "SFMono-Regular", Consolas, "Liberation Mono", monospace); font-size: 11px; line-height: 1.45; white-space: pre-wrap; overflow-wrap: anywhere; }
  @media (prefers-reduced-motion: reduce) { .chevron { transition: none; } }
</style>
