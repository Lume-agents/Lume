<script lang="ts">
  /** One step of a workflow: its role, its chat and what it was told to do. */
  import { onMount } from "svelte";
  import { slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import type { WorkflowGroupDefinition, WorkflowRole, WorkflowRun, WorkflowStepDefinition } from "$lib/domain";
  import { lastResponse, stepActivity } from "$lib/boardActivity";
  import { removeStep, stepVisualState, updateStep } from "$lib/workflowBoard";
  import { stepRoleLabel } from "$lib/workflowPresence";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import ThreadAvatar from "$lib/ThreadAvatar.svelte";
  import WorkflowRoleIcon from "$lib/WorkflowRoleIcon.svelte";
  import Sheet from "./Sheet.svelte";
  import type { MobileClient } from "./client.svelte";
  import type { MobileSession } from "./multiComputer";
  import type { Workflows } from "./workflows.svelte";

  let { client, store, group, step, run, locked, now, onClose, onOpenChat, onReplace, onModel }: {
    client: MobileClient;
    store: Workflows;
    group: WorkflowGroupDefinition;
    step: WorkflowStepDefinition;
    run: WorkflowRun | null;
    locked: boolean;
    now: number;
    onClose: () => void;
    onOpenChat: (sessionId: string) => void;
    onReplace: () => void;
    onModel: (session: MobileSession) => void;
  } = $props();

  const roles: WorkflowRole[] = ["planner", "implementer", "reviewer", "tester", "researcher", "custom"];
  const tr = (english: string, portuguese: string) => client.tr(english, portuguese);
  const chat = $derived(store.chatOf(step));
  const live = $derived(stepActivity(chat, run?.steps.find((item) => item.stepId === step.id), client.language, now));
  const phase = $derived(stepVisualState(run, step.id));
  const answer = $derived(phase === "completed" ? lastResponse(chat, 420) : null);
  const failure = $derived(run?.steps.find((item) => item.stepId === step.id)?.error);
  const fields = $derived([
    ["instruction", tr("What it does", "O que ela faz")], ["expectedInput", tr("What it receives", "O que ela recebe")],
    ["producedOutput", tr("What it delivers", "O que ela entrega")], ["completionCondition", tr("When it is done", "Quando ela termina")],
  ] as const);

  let told = $state(false);
  let sure = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  onMount(() => () => clearTimeout(timer));

  const edit = (patch: Partial<WorkflowStepDefinition>) => store.edit(updateStep(group, step.id, patch), true);

  function remove() {
    clearTimeout(timer);
    if (sure) {
      const next = removeStep(group, step.id);
      onClose();
      store.edit(next);
      return;
    }
    sure = true;
    timer = setTimeout(() => (sure = false), 4000);
  }
</script>

<Sheet title={store.roleLabel(step)} subtitle={chat ? `${store.chatName(step)} · ${chat.agentLabel}` : store.chatName(step)} closeLabel={tr("Close", "Fechar")} {onClose}>
  {#snippet lead()}<ThreadAvatar seed={step.sessionNativeId} label="" size={42} />{/snippet}

  {#if phase !== "idle"}
    <section class="live state-{phase}">
      <strong>{store.stepLabel(run, step)}{live.elapsed ? ` · ${live.elapsed}` : ""}</strong>
      {#if live.attention}<p>{live.attention.text}</p>{:else if failure}<p>{failure}</p>{:else if answer}<p>{answer}</p>{:else if live.line}<p>{live.line}</p>{/if}
    </section>
  {/if}

  <h3 id="step-role">{tr("Role", "Papel")}</h3>
  <div class="roles" role="radiogroup" aria-labelledby="step-role">
    {#each roles as role (role)}
      <button class:on={step.role === role} style:--role="var(--role-{role})" type="button" role="radio" aria-checked={step.role === role} disabled={locked} onclick={() => void store.setRole(group.id, step.id, role)}>
        <WorkflowRoleIcon {role} />{stepRoleLabel({ ...step, role, customRoleLabel: "" }, client.language === "pt-BR")}
      </button>
    {/each}
  </div>
  {#if step.role === "custom"}
    <label class="field" transition:slide={{ duration: 180, easing: cubicOut }}>{tr("Name of the role", "Nome do papel")}<input value={step.customRoleLabel} maxlength="80" disabled={locked} autocomplete="off" oninput={(event) => edit({ customRoleLabel: event.currentTarget.value })} /></label>
  {/if}

  <h3>{tr("Chat", "Chat")}</h3>
  <div class="rows">
    {#if chat}
      <button type="button" onclick={() => onOpenChat(chat.id)}><LumeIcon name="external" size={18} /><span>{tr("Open the chat", "Abrir o chat")}</span><LumeIcon name="arrow-right" size={16} /></button>
      <button type="button" onclick={() => onModel(chat)}><LumeIcon name="bolt" size={18} /><span>{tr("Model and effort", "Modelo e esforço")}</span><LumeIcon name="arrow-right" size={16} /></button>
    {/if}
    {#if !locked}<button type="button" onclick={onReplace}><LumeIcon name="refresh" size={18} /><span>{chat ? tr("Use another chat", "Usar outro chat") : tr("Choose another chat", "Escolher outro chat")}</span><LumeIcon name="arrow-right" size={16} /></button>{/if}
  </div>

  <div class="rows">
    <button type="button" aria-expanded={told} class:open={told} onclick={() => (told = !told)}><LumeIcon name="task-list" size={18} /><span>{tr("Instructions of the role", "Instruções do papel")}</span><LumeIcon name="chevron-down" size={16} /></button>
    {#if told}
      <div class="told" transition:slide={{ duration: 220, easing: cubicOut }}>
        {#each fields as [key, label] (key)}
          <label class="field">{label}<textarea rows="2" maxlength="4000" disabled={locked} value={step[key]} oninput={(event) => edit({ [key]: event.currentTarget.value })}></textarea></label>
        {/each}
      </div>
    {/if}
  </div>

  {#if !locked}
    <button class="remove" class:sure type="button" onclick={remove}><LumeIcon name="trash" size={17} />{sure ? tr("Tap again to remove", "Toque de novo para remover") : tr("Remove this step", "Remover esta etapa")}</button>
  {/if}
</Sheet>

<style>
  h3 { margin: 20px 2px 9px; color: var(--workspace-muted); font-size: 13.5px; font-weight: 660; }
  h3:first-child { margin-top: 4px; }
  .live { --tone: var(--workspace-muted); padding: 12px 14px; display: grid; gap: 5px; border-radius: 16px; background: color-mix(in srgb, var(--tone) 12%, transparent); }
  .live strong { color: var(--tone); font-size: 14px; }
  .live p { max-height: 22vh; margin: 0; overflow-y: auto; color: var(--workspace-text); font-size: 14px; line-height: 1.5; overflow-wrap: anywhere; white-space: pre-wrap; }
  .state-running { --tone: #6ea6d6; }
  .state-completed { --tone: #57b380; }
  .state-failed { --tone: #d76e66; }
  .state-waiting { --tone: #d39a4c; }
  .roles { --role-planner: #6aa0d6; --role-implementer: #56bd8a; --role-reviewer: #dba653; --role-tester: #a583d8; --role-researcher: #58b6c5; --role-custom: #93a39b; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
  .roles button { min-height: 76px; padding: 10px 4px; display: grid; justify-items: center; align-content: center; gap: 7px; border: 1px solid var(--workspace-line); border-radius: 16px; color: var(--workspace-text); background: var(--workspace-bg); font-size: 12.5px; font-weight: 640; }
  @media (max-width: 350px) { .roles button { padding: 10px 2px; font-size: 11.5px; } }
  .roles :global(.workflow-role-icon) { width: 24px; height: 24px; color: var(--role); }
  .roles .on { border-color: var(--role); color: var(--workspace-strong); background: color-mix(in srgb, var(--role) 17%, var(--workspace-bg)); }
  .roles button:disabled:not(.on) { opacity: .45; }
  .field { margin-top: 12px; display: grid; gap: 7px; color: var(--workspace-muted); font-size: 13.5px; font-weight: 640; }
  .field :is(input, textarea) { width: 100%; padding: 12px 14px; border: 1px solid var(--workspace-line); border-radius: 14px; color: var(--workspace-strong); background: var(--workspace-bg); font-size: 16px; font-weight: 450; line-height: 1.45; }
  .field textarea { display: block; max-height: 40vh; resize: none; field-sizing: content; }
  .field :disabled { opacity: .65; }
  .rows { overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 18px; background: var(--workspace-bg); }
  .rows + .rows { margin-top: 12px; }
  .rows button { width: 100%; min-height: 54px; padding: 0 15px; display: flex; align-items: center; gap: 13px; border: 0; border-radius: 0; color: var(--workspace-muted); background: transparent; text-align: left; }
  .rows button + button { border-top: 1px solid var(--workspace-line); }
  .rows button span { flex: 1; color: var(--workspace-strong); font-size: 15.5px; font-weight: 620; }
  .rows button :global(svg) { flex: 0 0 auto; }
  .rows button :global(svg:last-child) { transition: transform 220ms var(--ease-ios); }
  .rows .open :global(svg:last-child) { transform: rotate(180deg); }
  .told { padding: 0 14px 15px; }
  .told .field:first-child { margin-top: 2px; }
  .remove { width: 100%; min-height: 50px; margin-top: 14px; display: flex; align-items: center; justify-content: center; gap: 9px; border: 0; border-radius: 16px; color: #d76e66; background: transparent; font-size: 15px; font-weight: 680; }
  .remove.sure { color: #fff; background: #bd4f47; }
</style>
