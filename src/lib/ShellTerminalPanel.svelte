<script lang="ts">
  import { onMount } from "svelte";
  import { Terminal } from "@xterm/xterm";
  import { FitAddon } from "@xterm/addon-fit";
  import { WebLinksAddon } from "@xterm/addon-web-links";
  import "@xterm/xterm/css/xterm.css";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import type { Language } from "$lib/i18n";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { resizeShellCommand, stopShellCommand, writeShellCommand } from "$lib/lume";
  import { onShellRuns, type ShellRun } from "$lib/shellTerminals";

  /** The live terminal of a `!command`: what it prints, and what you type goes to it. */
  let {
    run,
    language,
    onClose,
    onSendToAgent,
  }: {
    run: ShellRun;
    language: Language;
    onClose: () => void;
    onSendToAgent: (text: string) => void;
  } = $props();

  let host: HTMLDivElement;
  let terminal: Terminal | undefined;
  let finished = $state(false);
  let exitCode = $state<number | null>(null);
  let stopping = $state(false);
  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);

  function themeColor(name: string, fallback: string) {
    return getComputedStyle(host).getPropertyValue(name).trim() || fallback;
  }

  onMount(() => {
    finished = run.finished;
    exitCode = run.exitCode;
    const fit = new FitAddon();
    const term = new Terminal({
      cursorBlink: true,
      convertEol: false,
      fontFamily: getComputedStyle(host).getPropertyValue("--lume-font-code").trim() || "\"SFMono-Regular\", Consolas, \"Liberation Mono\", monospace",
      fontSize: 12,
      lineHeight: 1.2,
      scrollback: 4000,
      theme: {
        background: "rgba(0, 0, 0, 0)",
        foreground: themeColor("--workspace-strong", "#17201d"),
        cursor: themeColor("--workspace-strong", "#17201d"),
        selectionBackground: "rgba(78, 152, 202, .32)",
      },
      allowTransparency: true,
    });
    terminal = term;
    term.loadAddon(fit);
    // `gh auth login` prints the device page to open; a click opens it in the browser.
    term.loadAddon(new WebLinksAddon((_event, url) => {
      if (/^https?:\/\//i.test(url)) void openUrl(url).catch(() => undefined);
    }));
    term.open(host);
    for (const chunk of run.chunks) term.write(chunk);
    if (!run.finished) term.focus();

    const typed = term.onData((data) => {
      if (!finished) void writeShellCommand(run.id, data).catch(() => undefined);
    });
    let lastSize = "";
    const refit = () => {
      if (!host.isConnected || host.clientWidth === 0) return;
      fit.fit();
      const size = `${term.cols}x${term.rows}`;
      if (size === lastSize || finished) return;
      lastSize = size;
      void resizeShellCommand(run.id, term.cols, term.rows).catch(() => undefined);
    };
    const observer = new ResizeObserver(refit);
    observer.observe(host);
    refit();
    const unsubscribe = onShellRuns((changed, chunk) => {
      if (changed.id !== run.id) return;
      if (chunk) term.write(chunk);
      if (changed.finished && !finished) {
        finished = true;
        exitCode = changed.exitCode;
        stopping = false;
      }
    });
    return () => {
      unsubscribe();
      observer.disconnect();
      typed.dispose();
      term.dispose();
      terminal = undefined;
    };
  });

  /** What the terminal shows, as text the agent can read. */
  function visibleText(): string {
    const buffer = terminal?.buffer.active;
    if (!buffer) return "";
    const lines: string[] = [];
    for (let index = 0; index < buffer.length; index += 1) lines.push(buffer.getLine(index)?.translateToString(true) ?? "");
    while (lines.length && !lines.at(-1)!.trim()) lines.pop();
    const text = lines.join("\n");
    return text.length > 8000 ? `…${text.slice(-8000)}` : text;
  }

  function sendToAgent() {
    const output = visibleText().trim();
    const status = exitCode === 0 ? "" : exitCode === null ? tr(" (stopped)", " (interrompido)") : tr(` (exit code ${exitCode})`, ` (código de saída ${exitCode})`);
    onSendToAgent(
      tr(`I ran \`${run.command}\`${status}:`, `Rodei \`${run.command}\`${status}:`)
        + (output ? `\n\n\`\`\`\n${output}\n\`\`\`\n` : "\n"),
    );
  }

  async function stop() {
    stopping = true;
    try {
      await stopShellCommand(run.id);
    } catch {
      stopping = false;
    }
  }
</script>

<section class="shell-panel" class:finished aria-label={tr("Command terminal", "Terminal do comando")}>
  <header>
    <span class="shell-title" title={run.command}>
      <LumeIcon name="terminal" size={12} />
      <code>{run.command}</code>
    </span>
    {#if !finished}
      <span class="shell-state running"><i></i>{tr("Running · type here to answer", "Rodando · digite aqui para responder")}</span>
      <button type="button" disabled={stopping} onclick={() => void stop()} title={tr("Stop the command (Ctrl+C in the terminal also works)", "Parar o comando (Ctrl+C no terminal também funciona)")}>
        <LumeIcon name="stop" size={12} />{tr("Stop", "Parar")}
      </button>
    {:else}
      <span class="shell-state" class:failed={exitCode !== 0}>
        {exitCode === 0 ? tr("Done", "Concluído") : exitCode === null ? tr("Stopped", "Interrompido") : tr(`Exit code ${exitCode}`, `Código de saída ${exitCode}`)}
      </span>
      <button type="button" onclick={sendToAgent} title={tr("Put the command and its output in the message box", "Colocar o comando e a saída na caixa de mensagem")}>
        <LumeIcon name="send" size={12} />{tr("Send to agent", "Enviar ao agente")}
      </button>
    {/if}
    <button class="shell-close" type="button" onclick={onClose} aria-label={tr("Close the terminal", "Fechar o terminal")} title={finished ? tr("Close", "Fechar") : tr("Hide; the command keeps running", "Ocultar; o comando continua rodando")}>
      <LumeIcon name="close" size={12} />
    </button>
  </header>
  <div class="shell-screen" bind:this={host}></div>
</section>

<style>
  .shell-panel { max-width: 760px; margin: 0 auto 8px; overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 12px; background: var(--workspace-raised); box-shadow: 0 5px 18px rgba(17, 35, 27, .055); }
  header { min-height: 32px; padding: 3px 4px 3px 9px; display: flex; align-items: center; gap: 8px; border-bottom: 1px solid var(--workspace-line); background: var(--workspace-subtle); }
  .shell-title { min-width: 0; flex: 1; display: flex; align-items: center; gap: 6px; color: var(--workspace-muted); }
  .shell-title :global(.lume-icon) { flex: none; }
  code { min-width: 0; overflow: hidden; color: var(--workspace-strong); font-family: var(--lume-font-code, "SFMono-Regular", Consolas, "Liberation Mono", monospace); font-size: 11px; font-weight: 650; text-overflow: ellipsis; white-space: nowrap; }
  .shell-state { flex: none; display: flex; align-items: center; gap: 6px; color: #3f9a6b; font-size: 10px; font-weight: 720; }
  .shell-state.running { color: var(--workspace-muted); }
  .shell-state.failed { color: #d85c64; }
  .shell-state i { width: 6px; height: 6px; border-radius: 50%; background: #4e98ca; animation: shell-pulse 1.4s ease-in-out infinite; }
  @keyframes shell-pulse { 50% { opacity: .35; } }
  header button { width: auto; min-width: max-content; height: 24px; padding: 0 8px; display: flex; align-items: center; gap: 5px; border: 0; border-radius: 7px; color: var(--workspace-strong); background: transparent; font-size: 10px; font-weight: 720; cursor: pointer; transition: var(--lume-tactile); }
  header button:hover:not(:disabled) { background: color-mix(in srgb, var(--workspace-strong) 7%, transparent); }
  header button:active:not(:disabled) { scale: .96; }
  header button:disabled { opacity: .5; cursor: default; }
  header .shell-close { width: 24px; padding: 0; justify-content: center; color: var(--workspace-muted); }
  .shell-screen { height: 190px; padding: 6px 4px 4px 9px; }
  .finished .shell-screen { height: 130px; }
  .shell-screen :global(.xterm-viewport) { background: transparent !important; }
  @media (prefers-reduced-motion: reduce) { .shell-state i { animation: none; } }
</style>
