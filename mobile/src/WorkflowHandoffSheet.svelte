<script lang="ts">
  /** What happens between two steps: whether the run waits for the person, and what the next one receives. */
  import { slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import type { WorkflowConnectionDefinition, WorkflowContextPackage, WorkflowContextPolicy, WorkflowContextSelection, WorkflowGroupDefinition, WorkflowRun } from "$lib/domain";
  import { connectionWaitsForApproval, sharedContext, updateConnection, withContextOption, withContextPolicy } from "$lib/workflowBoard";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import Sheet from "./Sheet.svelte";
  import type { MobileClient } from "./client.svelte";
  import type { Workflows } from "./workflows.svelte";

  let { client, store, group, connection, run, locked, onClose, onInsert }: {
    client: MobileClient;
    store: Workflows;
    group: WorkflowGroupDefinition;
    connection: WorkflowConnectionDefinition;
    run: WorkflowRun | null;
    locked: boolean;
    onClose: () => void;
    onInsert: () => void;
  } = $props();

  const tr = (english: string, portuguese: string) => client.tr(english, portuguese);
  const roleOf = (id: string) => { const step = group.steps.find((item) => item.id === id); return step ? store.roleLabel(step) : ""; };
  const shares = $derived(sharedContext(connection));
  const asks = $derived(connection.requiresApproval || connection.advanceMode !== "automatic");
  const waiting = $derived(connectionWaitsForApproval(run, connection.id));
  const objective = $derived(store.objective(group.id).trim());
  const policies = $derived<[WorkflowContextPolicy, string][]>([["minimal", tr("Little", "Pouco")], ["standard", tr("Normal", "Normal")], ["detailed", tr("All", "Tudo")], ["custom", tr("Custom", "Escolher")]]);
  const items = $derived<[keyof WorkflowContextSelection, string][]>([
    ["response", tr("Final answer", "Resposta final")], ["files", tr("Changed files", "Arquivos alterados")], ["checks", tr("Tests and checks", "Testes e validações")],
    ["plan", tr("Plan", "Plano")], ["activity", tr("What it did", "O que ela fez")], ["diffs", tr("Code changes", "Mudanças no código")],
  ]);

  let preview = $state.raw<WorkflowContextPackage | null>(null);
  let previewOpen = $state(false);
  let previewError = $state("");
  let revision = 0;

  function edit(patch: Partial<WorkflowConnectionDefinition>, typed = false) {
    revision++;
    preview = null;
    previewOpen = false;
    store.edit(updateConnection(group, connection.id, patch), typed);
  }

  async function look() {
    previewOpen = !previewOpen;
    if (!previewOpen || !objective || preview) return;
    const mine = ++revision;
    previewError = "";
    try {
      const built = await client.workflowBackend.previewContext(group, connection.id, objective);
      if (mine === revision) preview = built;
    } catch (error) {
      if (mine === revision) previewError = String((error as Error)?.message ?? error);
    }
  }
</script>

<Sheet title={`${roleOf(connection.fromStepId)} → ${roleOf(connection.toStepId)}`} subtitle={tr("How the work is passed on", "Como o trabalho passa adiante")} closeLabel={tr("Close", "Fechar")} {onClose} footer={waiting && store.canEdit ? approve : undefined}>
  <div class="ways" role="radiogroup" aria-label={tr("When the step ends", "Quando a etapa terminar")}>
    <button class:on={asks} type="button" role="radio" aria-checked={asks} disabled={locked} onclick={() => edit({ requiresApproval: true, advanceMode: "automatic" })}><LumeIcon name="shield" size={20} /><span><strong>{tr("Ask for my OK", "Pedir meu OK")}</strong><small>{tr("Stops here until you approve", "Para aqui até você aprovar")}</small></span><i aria-hidden="true">{#if asks}<LumeIcon name="check" size={13} strokeWidth={2.6} />{/if}</i></button>
    <button class:on={!asks} type="button" role="radio" aria-checked={!asks} disabled={locked} onclick={() => edit({ requiresApproval: false, advanceMode: "automatic" })}><LumeIcon name="bolt" size={20} /><span><strong>{tr("Go on by itself", "Seguir sozinho")}</strong><small>{tr("The next step starts right away", "A próxima etapa começa na hora")}</small></span><i aria-hidden="true">{#if !asks}<LumeIcon name="check" size={13} strokeWidth={2.6} />{/if}</i></button>
  </div>

  <h3 id="handoff-shares">{tr("What the next step receives", "O que a próxima etapa recebe")}</h3>
  <div class="policy" role="radiogroup" aria-labelledby="handoff-shares">
    {#each policies as [policy, label] (policy)}<button class:on={connection.contextPolicy === policy} type="button" role="radio" aria-checked={connection.contextPolicy === policy} disabled={locked} onclick={() => edit(withContextPolicy(connection, policy))}>{label}</button>{/each}
  </div>
  <div class="items">
    {#each items as [key, label] (key)}
      <button class:on={shares[key]} type="button" role="switch" aria-checked={shares[key]} disabled={locked} onclick={() => edit(withContextOption(connection, key))}><i aria-hidden="true">{#if shares[key]}<LumeIcon name="check" size={12} strokeWidth={2.8} />{/if}</i>{label}</button>
    {/each}
  </div>

  <label>{tr("Extra message for the next step", "Recado extra para a próxima etapa")}<textarea rows="2" maxlength="4000" disabled={locked} value={connection.additionalInstruction} placeholder={tr("Optional", "Opcional")} oninput={(event) => edit({ additionalInstruction: event.currentTarget.value }, true)}></textarea></label>

  <div class="rows">
    {#if !locked}<button type="button" onclick={onInsert}><LumeIcon name="plus" size={18} /><span>{tr("Put a step in between", "Colocar uma etapa no meio")}</span><LumeIcon name="arrow-right" size={16} /></button>{/if}
    <button class:open={previewOpen} type="button" aria-expanded={previewOpen} onclick={() => void look()}><LumeIcon name="file" size={18} /><span>{tr("See exactly what is sent", "Ver exatamente o que é enviado")}</span><LumeIcon name="chevron-down" size={16} /></button>
    {#if previewOpen}
      <div class="preview" transition:slide={{ duration: 200, easing: cubicOut }}>
        {#if !objective}<p>{tr("First write what they should do, at the bottom of the workflow.", "Primeiro escreva o que eles devem fazer, no fim da tela do workflow.")}</p>
        {:else if previewError}<p>{previewError}</p>
        {:else if preview}
          <small>~{preview.estimatedTokens.toLocaleString(client.language)} tokens{#each preview.redactions as redaction (redaction.kind)} · {redaction.count} {redaction.summary}{/each}</small>
          <pre>{preview.markdown}</pre>
        {:else}<p aria-busy="true">{tr("Putting it together…", "Montando…")}</p>{/if}
      </div>
    {/if}
  </div>
</Sheet>

{#snippet approve()}
  <button class="approve" type="button" disabled={Boolean(store.acting) || run?.recovering} onclick={async () => { if (await store.act(group.id, "approve")) onClose(); }}>{store.acting === "approve" ? tr("One moment…", "Um momento…") : tr("Approve and go on", "Aprovar e seguir")}</button>
{/snippet}

<style>
  h3 { margin: 22px 2px 9px; color: var(--workspace-muted); font-size: 13.5px; font-weight: 660; }
  .ways, .rows { overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 18px; background: var(--workspace-bg); }
  .ways button { width: 100%; min-height: 64px; padding: 10px 15px; display: flex; align-items: center; gap: 13px; border: 0; border-radius: 0; color: var(--workspace-muted); background: transparent; text-align: left; }
  .ways button + button, .rows button + button { border-top: 1px solid var(--workspace-line); }
  .ways .on { color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .ways button:disabled:not(.on) { opacity: .5; }
  .ways :global(svg), .rows button :global(svg) { flex: 0 0 auto; }
  .ways span { flex: 1; display: grid; gap: 2px; }
  .ways strong { color: var(--workspace-strong); font-size: 15.5px; font-weight: 690; }
  .ways small { color: var(--workspace-muted); font-size: 13px; }
  i { width: 22px; height: 22px; display: grid; place-items: center; flex: 0 0 auto; border: 1.5px solid color-mix(in srgb, var(--workspace-muted) 45%, transparent); border-radius: 50%; color: var(--workspace-on-accent); }
  .on > i { border-color: var(--workspace-accent); background: var(--workspace-accent); }
  .policy { padding: 4px; display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 3px; border-radius: 15px; background: var(--workspace-subtle); }
  .policy button { min-height: 44px; padding: 0 2px; border: 0; border-radius: 12px; color: var(--workspace-muted); background: transparent; font-size: 14px; font-weight: 660; }
  .policy .on { color: var(--workspace-strong); background: var(--workspace-bg); box-shadow: 0 0 0 1px color-mix(in srgb, var(--workspace-accent) 55%, transparent); }
  .items { margin-top: 10px; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; }
  .items button { min-height: 50px; padding: 6px 10px; display: flex; align-items: center; gap: 9px; border: 1px solid var(--workspace-line); border-radius: 14px; color: var(--workspace-muted); background: transparent; font-size: 13.5px; font-weight: 620; line-height: 1.25; text-align: left; }
  .items .on { color: var(--workspace-strong); background: var(--workspace-bg); }
  .items i { width: 20px; height: 20px; border-radius: 7px; }
  label { margin-top: 20px; display: grid; gap: 8px; color: var(--workspace-muted); font-size: 13.5px; font-weight: 660; }
  textarea { width: 100%; max-height: 34vh; padding: 12px 14px; display: block; border: 1px solid var(--workspace-line); border-radius: 15px; color: var(--workspace-strong); background: var(--workspace-bg); font-size: 16px; font-weight: 450; line-height: 1.45; resize: none; field-sizing: content; }
  textarea:disabled { opacity: .65; }
  .rows { margin-top: 16px; }
  .rows button { width: 100%; min-height: 54px; padding: 0 15px; display: flex; align-items: center; gap: 13px; border: 0; border-radius: 0; color: var(--workspace-muted); background: transparent; text-align: left; }
  .rows button span { flex: 1; color: var(--workspace-strong); font-size: 15.5px; font-weight: 620; }
  .rows button :global(svg:last-child) { transition: transform 220ms var(--ease-ios); }
  .rows .open :global(svg:last-child) { transform: rotate(180deg); }
  .preview { padding: 0 15px 15px; color: var(--workspace-muted); font-size: 13.5px; line-height: 1.45; }
  .preview p { margin: 0; overflow-wrap: anywhere; }
  pre { max-height: 40vh; margin: 8px 0 0; padding: 12px; overflow: auto; border-radius: 12px; color: var(--workspace-text); background: var(--workspace-code); font-size: 12px; line-height: 1.5; overflow-wrap: anywhere; white-space: pre-wrap; }
  .approve { width: 100%; min-height: 52px; border: 0; border-radius: 16px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 16px; font-weight: 720; }
  .approve:disabled { opacity: .55; }
</style>
