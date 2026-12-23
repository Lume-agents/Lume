<script lang="ts">
  import WorkspaceHeaderIcon from "$lib/WorkspaceHeaderIcon.svelte";
  import type { MobileClient } from "./client.svelte";

  type Tab = "agents" | "workflows" | "automations" | "notes" | "settings";
  let { client, tab, onSelect }: { client: MobileClient; tab: Tab; onSelect: (tab: Tab) => void } = $props();

  const attention = $derived(client.sessions.filter((session) => session.status === "permission_required" || session.pendingQuestion).length);
  // Runs that wait on the person (an approval) or are under way.
  const running = $derived((client.snapshot?.workflowHistory ?? []).filter((record) => ["running", "waiting_for_approval"].includes(record.run.status)).length);
  const items = $derived([
    { id: "agents" as const, icon: "project" as const, label: client.tr("Agents", "Agentes"), badge: attention },
    { id: "workflows" as const, icon: "workflow" as const, label: client.tr("Workflows", "Workflows"), badge: running },
    { id: "automations" as const, icon: "automations" as const, label: client.tr("Automations", "Automações"), badge: 0 },
    { id: "notes" as const, icon: "notes" as const, label: client.tr("Notes", "Notas"), badge: 0 },
    { id: "settings" as const, icon: "settings" as const, label: client.tr("Settings", "Ajustes"), badge: client.update.available ? 1 : 0 },
  ]);
</script>

<nav class="mobile-nav" aria-label={client.tr("Main navigation", "Navegação principal")}>
  {#each items as item (item.id)}
    <button class:active={tab === item.id} type="button" aria-current={tab === item.id ? "page" : undefined} onclick={() => onSelect(item.id)}>
      <span class="icon"><WorkspaceHeaderIcon name={item.icon} size={22} />{#if item.badge}<i class="badge">{item.badge > 9 ? "9+" : item.badge}</i>{/if}</span>
      <span class="label">{item.label}</span>
    </button>
  {/each}
</nav>

<style>
  .mobile-nav {
    padding: 6px 6px calc(var(--safe-bottom) + 6px);
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 2px;
    border-top: 1px solid color-mix(in srgb, var(--workspace-line) 82%, transparent);
    background: color-mix(in srgb, var(--workspace-sidebar) 84%, transparent);
    backdrop-filter: blur(22px) saturate(160%);
    -webkit-backdrop-filter: blur(22px) saturate(160%);
  }
  button {
    min-height: 54px;
    padding: 6px 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    justify-items: center;
    align-content: center;
    gap: 3px;
    border: 0;
    border-radius: 15px;
    color: var(--workspace-muted);
    background: transparent;
    /* The longest name fits a phone 320 px wide. */
    font-size: clamp(9.5px, 2.95vw, 11px);
    font-weight: 650;
  }
  .label {
    max-width: 100%;
    overflow: hidden;
    letter-spacing: -.01em;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  button.active {
    color: var(--workspace-accent);
    background: var(--workspace-accent-soft);
  }
  button.active .icon {
    transform: translateY(-1px) scale(1.06);
  }
  .icon {
    position: relative;
    display: grid;
    place-items: center;
    transition: transform 240ms var(--ease-spring);
  }
  .badge {
    position: absolute;
    top: -5px;
    right: -9px;
    min-width: 17px;
    height: 17px;
    padding: 0 4px;
    display: grid;
    place-items: center;
    border: 2px solid var(--workspace-sidebar);
    border-radius: 999px;
    color: #1b1406;
    background: #e0a84a;
    font: 800 10px/1 var(--lume-font-ui, sans-serif);
    font-style: normal;
  }
</style>
