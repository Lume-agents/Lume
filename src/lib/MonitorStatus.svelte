<script lang="ts">
  import { cubicOut } from "svelte/easing";
  import { slide } from "svelte/transition";
  import type { SessionActivity } from "$lib/domain";
  import type { Language } from "$lib/i18n";
  import { formatAgentDuration } from "$lib/activityPresentation";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import MonitorPulse from "$lib/MonitorPulse.svelte";
  import { MONITOR_KIND, monitorEventText, runningMonitors } from "$lib/monitors";

  /** What the agent keeps watching, at the end of the chat: it may look done and still come back by itself. */
  let { activities, language }: { activities: SessionActivity[]; language: Language } = $props();

  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);
  let now = $state(Date.now());
  const watching = $derived(activities.some((activity) => activity.kind === MONITOR_KIND && activity.status === "running"));
  const monitors = $derived(watching ? runningMonitors(activities, now) : []);
  let openId = $state("");

  $effect(() => {
    if (!watching) return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(timer);
  });

  const clock = $derived(new Intl.DateTimeFormat(language, { hour: "2-digit", minute: "2-digit" }));
  const updates = (count: number) => count === 0 ? tr("no updates yet", "sem avisos ainda") : count === 1 ? tr("1 update", "1 aviso") : tr(`${count} updates`, `${count} avisos`);
</script>

{#if monitors.length}
  <div class="monitor-status" role="group" aria-label={tr("Monitoring in the background", "Monitorando em segundo plano")} transition:slide={{ duration: 200, easing: cubicOut }}>
    {#each monitors as monitor (monitor.id)}
      {@const open = openId === monitor.id}
      {@const last = monitor.events.at(-1)}
      <section class:open transition:slide={{ duration: 180, easing: cubicOut }}>
        <button type="button" data-no-press aria-expanded={open} onclick={() => (openId = open ? "" : monitor.id)}>
          <span class="mark"><MonitorPulse size={18} live /></span>
          <span class="words">
            <strong><em>{tr("Monitoring", "Monitorando")}</em><span>{monitor.title}</span></strong>
            <small>{formatAgentDuration(Math.max(0, now - monitor.startedAt))} · {updates(monitor.events.length)}</small>
          </span>
          <span class="chevron" aria-hidden="true"><LumeIcon name="chevron-down" size={13} /></span>
        </button>
        {#if open}
          <div class="more" transition:slide={{ duration: 160, easing: cubicOut }}>
            <p>{tr("The agent answers by itself when something happens.", "O agente responde sozinho quando algo acontece.")}{#if monitor.expiresAt}{" "}{tr(`It watches until ${clock.format(monitor.expiresAt)}.`, `Monitora até ${clock.format(monitor.expiresAt)}.`)}{/if}</p>
            {#if last}<p><b>{tr("Last update", "Último aviso")}, {clock.format(last.createdAt)}</b><span>{monitorEventText(last, language)}</span></p>{/if}
            {#if monitor.command}<code>{monitor.command}</code>{/if}
          </div>
        {/if}
      </section>
    {/each}
  </div>
{/if}

<style>
  .monitor-status { --monitor: var(--workspace-accent); width: min(100%, 620px); min-width: 0; display: grid; gap: 6px; }
  section { min-width: 0; overflow: hidden; border: 1px solid color-mix(in srgb, var(--monitor) 30%, var(--workspace-line)); border-radius: 12px; background: color-mix(in srgb, var(--monitor) 7%, var(--workspace-raised, transparent)); }
  button { width: 100%; min-height: 46px; padding: 6px 11px 6px 9px; display: flex; align-items: center; gap: 10px; border: 0; color: inherit; background: transparent; font: inherit; text-align: left; cursor: pointer; }
  button:focus-visible { outline: 2px solid var(--monitor); outline-offset: -2px; border-radius: 11px; }
  .mark { width: 30px; height: 30px; flex: none; display: grid; place-items: center; border-radius: 9px; color: var(--monitor); background: color-mix(in srgb, var(--monitor) 14%, transparent); }
  .words { min-width: 0; flex: 1; display: grid; gap: 1px; }
  strong { min-width: 0; display: flex; align-items: baseline; gap: 6px; color: var(--workspace-strong); font-size: var(--workspace-chat-small-size, 12.5px); font-weight: 680; }
  strong > span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  em { flex: none; color: color-mix(in srgb, var(--monitor) 65%, var(--workspace-strong)); font-style: normal; }
  small { overflow: hidden; color: var(--workspace-muted); font-size: var(--workspace-chat-tiny-size, 11.5px); font-variant-numeric: tabular-nums; text-overflow: ellipsis; white-space: nowrap; }
  .chevron { flex: none; display: grid; color: var(--workspace-muted); transition: rotate 180ms var(--lume-ease-out, ease-out); }
  .open .chevron { rotate: 180deg; }
  .more { min-width: 0; padding: 0 12px 11px 49px; display: grid; gap: 8px; color: var(--workspace-text); font-size: var(--workspace-chat-small-size, 12.5px); line-height: 1.5; }
  p { min-width: 0; margin: 0; display: block; }
  p b { display: block; color: var(--workspace-muted); font-size: var(--workspace-chat-tiny-size, 11.5px); font-weight: 650; }
  p span { white-space: pre-wrap; overflow-wrap: anywhere; }
  code { max-height: 9.5em; overflow: auto; padding: 7px 9px; border-radius: 8px; color: var(--workspace-muted); background: color-mix(in srgb, var(--workspace-line) 34%, transparent); font: 11px/1.5 var(--lume-font-code, ui-monospace, monospace); white-space: pre-wrap; overflow-wrap: anywhere; }
  @media (max-width: 520px) { .more { padding-left: 12px; } }
  @media (prefers-reduced-motion: reduce) { .chevron { transition: none; } }
</style>
