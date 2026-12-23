<script lang="ts">
  /** Which chats work in a workflow. Several are numbered in the order they are tapped, which is the order they run. */
  import { untrack } from "svelte";
  import type { WorkflowGroupDefinition } from "$lib/domain";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import ThreadAvatar from "$lib/ThreadAvatar.svelte";
  import Sheet from "./Sheet.svelte";
  import { sessionName, type MobileClient } from "./client.svelte";
  import type { MobileSession } from "./multiComputer";
  import type { Workflows } from "./workflows.svelte";

  let { client, store, group, title, several, onPick, onClose }: {
    client: MobileClient;
    store: Workflows;
    group: WorkflowGroupDefinition;
    title: string;
    several: boolean;
    onPick: (chats: MobileSession[]) => void;
    onClose: () => void;
  } = $props();

  const tr = (english: string, portuguese: string) => client.tr(english, portuguese);
  let query = $state("");
  let chosen = $state<string[]>([]);

  const used = $derived(new Set(group.steps.map((step) => store.chatOf(step)?.id)));
  /** Why a chat cannot be chosen, or "" when it can. */
  function refusal(session: MobileSession) {
    if (used.has(session.id)) return tr("Already in this workflow", "Já está neste workflow");
    if (!session.nativeSessionId) return tr("Send it a first message", "Mande uma primeira mensagem nele");
    if (!session.capabilities.canPrompt) return session.controlOrigin === "external" ? tr("Take control of it in the chat first", "Assuma o controle no chat primeiro") : tr("Not connected", "Sem conexão");
    return "";
  }
  // The order they had when this opened: rows must not move while a finger goes to one.
  const places = untrack(() => new Map([...store.chats].sort((a, b) => Number(Boolean(refusal(a))) - Number(Boolean(refusal(b))) || b.updatedAt - a.updatedAt).map((session, index) => [session.id, index])));
  const chats = $derived([...store.chats].sort((a, b) => (places.get(a.id) ?? 1e9) - (places.get(b.id) ?? 1e9)));
  const searchable = $derived(chats.length > 7);
  const shown = $derived.by(() => {
    const text = searchable ? query.trim().toLowerCase() : "";
    return text ? chats.filter((session) => `${sessionName(session)} ${session.project} ${session.agentLabel}`.toLowerCase().includes(text)) : chats;
  });

  function tap(session: MobileSession) {
    if (!several) { onPick([session]); return; }
    chosen = chosen.includes(session.id) ? chosen.filter((id) => id !== session.id) : [...chosen, session.id];
  }
  const add = () => onPick(chosen.flatMap((id) => chats.find((session) => session.id === id) ?? []));
</script>

<Sheet {title} subtitle={several ? tr("Tap in the order they should work", "Toque na ordem em que devem trabalhar") : ""} closeLabel={tr("Close", "Fechar")} {onClose} footer={several ? addButton : undefined}>
  {#if searchable}
    <label class="search"><LumeIcon name="search" size={16} /><input type="search" autocapitalize="off" autocomplete="off" spellcheck="false" bind:value={query} placeholder={tr("Search chats", "Buscar chats")} aria-label={tr("Search chats", "Buscar chats")} /></label>
  {/if}
  <div class="chats" class:tall={searchable}>
    {#each shown as session (session.id)}
      {@const why = refusal(session)}
      {@const place = chosen.indexOf(session.id) + 1}
      <button class:on={place > 0} type="button" aria-pressed={several ? place > 0 : undefined} disabled={Boolean(why)} onclick={() => tap(session)}>
        <ThreadAvatar seed={session.nativeSessionId ?? session.id} label="" size={38} />
        <span><strong>{sessionName(session)}</strong><small><BrandIcon name={session.agent} size={13} /><span>{why || [session.agentLabel, session.project].filter((part) => part && part !== sessionName(session)).join(" · ")}</span></small></span>
        {#if several}{#if !why}<i>{place || ""}</i>{/if}{:else if !why}<LumeIcon name="arrow-right" size={17} />{/if}
      </button>
    {:else}
      <p>{chats.length ? tr("No chat with that name.", "Nenhum chat com esse nome.") : tr("There are no open chats. Start one in Agents, then come back.", "Não há chats abertos. Comece um em Agentes e volte aqui.")}</p>
    {/each}
  </div>
</Sheet>

{#snippet addButton()}
  <button class="add" type="button" disabled={!chosen.length} onclick={add}>{chosen.length > 1 ? tr(`Add ${chosen.length} steps`, `Adicionar ${chosen.length} etapas`) : tr("Add", "Adicionar")}</button>
{/snippet}

<style>
  .search { height: 46px; margin-bottom: 10px; padding: 0 14px; display: flex; align-items: center; gap: 10px; border: 1px solid var(--workspace-line); border-radius: 14px; color: var(--workspace-muted); background: var(--workspace-bg); }
  .search input { min-width: 0; height: 100%; flex: 1; border: 0; outline: 0; color: var(--workspace-strong); background: transparent; font-size: 16px; }
  .chats { display: grid; align-content: start; gap: 6px; }
  .chats.tall { min-height: 46vh; }
  .chats button { width: 100%; min-height: 64px; padding: 9px 14px 9px 11px; display: flex; align-items: center; gap: 12px; border: 1px solid var(--workspace-line); border-radius: 17px; color: var(--workspace-faint); background: var(--workspace-bg); text-align: left; }
  .chats button.on { border-color: color-mix(in srgb, var(--workspace-accent) 62%, var(--workspace-line)); background: var(--workspace-accent-soft); }
  .chats button:disabled { opacity: .5; }
  .chats :global(svg) { flex: 0 0 auto; }
  .chats button > span { min-width: 0; flex: 1; display: grid; gap: 3px; }
  .chats strong { overflow: hidden; color: var(--workspace-strong); font-size: 15.5px; font-weight: 690; text-overflow: ellipsis; white-space: nowrap; }
  .chats small { min-width: 0; display: flex; align-items: center; gap: 6px; color: var(--workspace-muted); font-size: 13px; }
  .chats small span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .chats i { width: 28px; height: 28px; display: grid; place-items: center; flex: 0 0 auto; border: 1.5px solid color-mix(in srgb, var(--workspace-muted) 45%, transparent); border-radius: 50%; color: var(--workspace-on-accent); font-size: 14px; font-style: normal; font-weight: 780; }
  .chats .on i { border-color: var(--workspace-accent); background: var(--workspace-accent); }
  .chats p { margin: 0; padding: 26px 16px; color: var(--workspace-muted); font-size: 14.5px; line-height: 1.5; text-align: center; }
  .add { width: 100%; min-height: 52px; border: 0; border-radius: 16px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 16px; font-weight: 720; }
  .add:disabled { color: var(--workspace-muted); background: var(--workspace-subtle); }
</style>
