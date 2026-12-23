import type { WorkflowGroupDefinition, WorkflowRole, WorkflowRoleContract, WorkflowRun, WorkflowStepDefinition } from "$lib/domain";
import { displayText } from "$lib/i18n";
import {
  addStep,
  analyzeChain,
  chainInOrder,
  defaultRole,
  insertStep,
  newGroup,
  newStep,
  preserveRoleOverrides,
  problemMessage,
  replaceStepSession,
  routeOrder,
  stepVisualState,
  updateStep,
} from "$lib/workflowBoard";
import { WorkflowBoardSaveQueue } from "$lib/workflowBoardPersistence";
import { BOARD_LAYOUT_STORAGE_KEY, newerRun, runIsActive, stepRoleLabel } from "$lib/workflowPresence";
import { sessionName, type MobileClient } from "./client.svelte";
import type { MobileSession } from "./multiComputer";

/** Why a workflow cannot run yet, and the step or the repair it points to. */
export type RunBlock = { text: string; stepId?: string; repair?: "join" };
export type RunAction = "start" | "approve" | "advance" | "pause" | "resume" | "retry" | "skip" | "cancel" | "answer";

/** Typing saves once it pauses; anything else saves right away. */
const TYPING_PAUSE = 700;

type SavedBoard = { layouts?: Record<string, { name?: string }>; objectives?: Record<string, string> };

/** The computer's workflows, as the phone lists, builds and runs them. */
export class Workflows {
  /** Edits the computer's list does not show yet. */
  private drafts = $state.raw<Record<string, WorkflowGroupDefinition>>({});
  /** Runs answered by the computer before they come in its list. */
  private answered = $state.raw<Record<string, WorkflowRun>>({});
  private names = $state.raw<Record<string, string>>({});
  private objectives = $state.raw<Record<string, string>>({});
  saving = $state(false);
  saveFailed = $state(false);
  /** The request in progress on a run. */
  acting = $state<RunAction | null>(null);

  private queue: WorkflowBoardSaveQueue;
  private typing = new Map<string, ReturnType<typeof setTimeout>>();
  private contracts = new Map<WorkflowRole, Promise<WorkflowRoleContract>>();

  constructor(private client: MobileClient) {
    this.queue = new WorkflowBoardSaveQueue((group) => client.saveWorkflowGroup(group));
    const saved = readBoard();
    this.objectives = { ...saved.objectives };
    this.names = Object.fromEntries(Object.entries(saved.layouts ?? {}).flatMap(([id, layout]) => (layout?.name?.trim() ? [[id, layout.name.trim()]] : [])));
  }

  get canEdit() { return this.client.scopes.includes("prompt"); }

  /** The chats of the computer the workflows are on. */
  get chats(): MobileSession[] {
    const id = this.client.activeComputerId;
    return this.client.sessions.filter((session) => !id || session.computerId === id || session.computerId === "__primary__");
  }

  private latest = $derived.by(() => {
    const runs = new Map<string, WorkflowRun>();
    for (const { run } of this.client.snapshot?.workflowHistory ?? []) if (newerRun(runs.get(run.workflowId), run)) runs.set(run.workflowId, run);
    for (const run of Object.values(this.answered)) if (newerRun(runs.get(run.workflowId), run)) runs.set(run.workflowId, run);
    return runs;
  });

  /** Those with steps, the last ones used first. */
  readonly list = $derived.by(() => {
    const saved = this.client.snapshot?.workflowGroups ?? [];
    const groups = [...saved.map((group) => this.drafts[group.id] ?? group), ...Object.values(this.drafts).filter((draft) => !saved.some((group) => group.id === draft.id))];
    return groups.filter((group) => group.steps.length).map((group) => ({ group, run: this.latest.get(group.id) ?? null }))
      .sort((left, right) => (right.run?.updatedAt ?? 0) - (left.run?.updatedAt ?? 0));
  });

  groupOf(id: string): WorkflowGroupDefinition | null {
    return this.drafts[id] ?? this.client.snapshot?.workflowGroups.find((group) => group.id === id) ?? null;
  }
  runOf(id: string): WorkflowRun | null { return this.latest.get(id) ?? null; }
  locked(id: string) { return !this.canEdit || this.acting === "start" || runIsActive(this.runOf(id)); }
  chatOf(step: WorkflowStepDefinition | undefined): MobileSession | undefined {
    return step && this.chats.find((session) => session.nativeSessionId === step.sessionNativeId || session.rawSessionId === step.sessionNativeId);
  }

  // ─── what is read on screen ───

  roleLabel(step: WorkflowStepDefinition) { return stepRoleLabel(step, this.client.language === "pt-BR"); }
  chatName(step: WorkflowStepDefinition | undefined) {
    const session = this.chatOf(step);
    return session ? sessionName(session) : this.client.tr("Chat closed", "Chat fechado");
  }

  /** The name given here, else what it was last asked to do, else who takes part. */
  title(id: string): string {
    const group = this.groupOf(id);
    const named = this.names[id] || this.runOf(id)?.objective.trim();
    if (named) return named;
    if (!group?.steps.length) return this.client.tr("New workflow", "Novo workflow");
    return routeOrder(group).map((stepId) => this.roleLabel(group.steps.find((step) => step.id === stepId)!)).join(" → ");
  }
  givenName(id: string) { return this.names[id] ?? ""; }

  runLabel(run: WorkflowRun): string {
    const { tr } = this.client;
    return {
      draft: tr("Draft", "Rascunho"), ready: tr("Ready for the next step", "Pronto para a próxima etapa"), running: tr("Working", "Trabalhando"),
      waiting_for_approval: tr("Waiting for your approval", "Esperando sua aprovação"), waiting_for_user: tr("Waiting for your answer", "Esperando sua resposta"),
      paused: tr("Paused", "Pausado"), completed: tr("Finished", "Concluído"), failed: tr("A step failed", "Uma etapa falhou"), cancelled: tr("Stopped", "Interrompido"),
    }[run.status] ?? run.status;
  }

  /** Where the step is in the run; outside one, only what its chat is busy with. */
  stepLabel(run: WorkflowRun | null, step: WorkflowStepDefinition): string {
    const { tr, language } = this.client;
    const state = stepVisualState(run, step.id);
    if (state === "idle" || (run && !runIsActive(run) && state === "pending")) {
      const chat = this.chatOf(step);
      return chat && ["running", "permission_required"].includes(chat.status) ? displayText(language, chat.statusLabel) : "";
    }
    return { pending: tr("Waiting its turn", "Esperando a vez"), running: tr("Working", "Trabalhando"), completed: tr("Done", "Concluída"), failed: tr("Failed", "Falhou"), skipped: tr("Skipped", "Pulada"), waiting: tr("Has a question", "Com uma dúvida") }[state];
  }

  /** Why it cannot run now, in the order a person would fix it. */
  block(group: WorkflowGroupDefinition): RunBlock | null {
    const { tr, language } = this.client;
    const problem = analyzeChain(group).problems[0];
    if (problem) {
      const loose = ["no-start", "multiple-starts", "branch-out", "branch-in", "cycle", "disconnected"].includes(problem.code);
      if (loose) return { text: tr("These steps are not in one sequence yet.", "Estas etapas ainda não estão em uma sequência."), repair: "join" };
      return { text: problemMessage(problem, language === "pt-BR"), stepId: problem.stepIds[0] };
    }
    for (const id of routeOrder(group)) {
      const step = group.steps.find((item) => item.id === id)!;
      const session = this.chatOf(step);
      const role = this.roleLabel(step);
      if (!session) return { text: tr(`The chat of the ${role} is closed. Choose another.`, `O chat do ${role} está fechado. Escolha outro.`), stepId: id };
      if (!session.capabilities.canPrompt) return { text: tr(`Take control of ${sessionName(session)} to use it here.`, `Assuma o controle de ${sessionName(session)} para usá-lo aqui.`), stepId: id };
    }
    return null;
  }

  // ─── changes ───

  /** A workflow only reaches the computer with its first step. */
  create(): string {
    const group = newGroup();
    this.drafts = { ...this.drafts, [group.id]: group };
    return group.id;
  }

  /** Leaves nothing behind of one that was opened and never filled. */
  forgetEmpty(id: string) {
    if (!this.drafts[id] || this.drafts[id].steps.length || this.client.snapshot?.workflowGroups.some((group) => group.id === id)) return;
    this.drafts = without(this.drafts, id);
  }

  edit(next: WorkflowGroupDefinition, typed = false) {
    if (this.locked(next.id)) return;
    this.drafts = { ...this.drafts, [next.id]: next };
    clearTimeout(this.typing.get(next.id));
    this.typing.delete(next.id);
    if (typed) this.typing.set(next.id, setTimeout(() => void this.save(next.id), TYPING_PAUSE));
    else void this.save(next.id);
  }

  /** Sends what is waiting to be saved. False when the computer did not take it. */
  async save(id: string): Promise<boolean> {
    clearTimeout(this.typing.get(id));
    this.typing.delete(id);
    const draft = this.drafts[id];
    if (!draft) return true;
    this.saving = true;
    this.client.hideBanner("workflow");
    try {
      await this.queue.enqueue(draft);
      this.saveFailed = false;
      this.settle(id, draft);
      return true;
    } catch (error) {
      this.saveFailed = true;
      this.fail(error);
      return false;
    } finally {
      this.saving = false;
    }
  }

  /** The edit gives way to the computer's copy once that one arrives. */
  private settle(id: string, saved: WorkflowGroupDefinition, before = JSON.stringify(this.client.snapshot?.workflowGroups.find((group) => group.id === id)), tries = 20) {
    if (this.drafts[id] !== saved) return;
    const now = JSON.stringify(this.client.snapshot?.workflowGroups.find((group) => group.id === id));
    if (tries <= 0 || (now && (now !== before || now === JSON.stringify(saved)))) this.drafts = without(this.drafts, id);
    else setTimeout(() => this.settle(id, saved, before, tries - 1), 400);
  }

  private contract(role: WorkflowRole) {
    let contract = this.contracts.get(role);
    if (!contract) {
      contract = this.client.workflowBackend.roleContract(role);
      this.contracts.set(role, contract);
      contract.catch(() => this.contracts.delete(role));
    }
    return contract;
  }

  /** Runs `change` on the workflow as it is by then, so nothing done while the computer answered is lost. */
  private async change(id: string, roles: WorkflowRole[], change: (group: WorkflowGroupDefinition, contracts: Record<string, WorkflowRoleContract>) => WorkflowGroupDefinition) {
    try {
      const contracts = Object.fromEntries(await Promise.all([...new Set(roles)].map(async (role) => [role, await this.contract(role)] as const)));
      const group = this.groupOf(id);
      const next = group && change(group, contracts);
      if (next && next !== group) this.edit(next);
    } catch (error) {
      this.fail(error);
    }
  }

  /** Adds the chats at the end, in the order they were chosen. */
  async append(id: string, chats: MobileSession[]) {
    const start = this.groupOf(id)?.steps.length ?? 0;
    const roles = chats.map((_, index) => defaultRole(start + index));
    await this.change(id, roles, (group, contracts) => {
      const next = chats.reduce((current, chat, index) => (chat.nativeSessionId ? addStep(current, newStep(chat.nativeSessionId, roles[index], contracts[roles[index]])) : current), group);
      return next === group ? group : chainInOrder(next, routeOrder(next));
    });
  }

  async insert(id: string, connectionId: string, chat: MobileSession) {
    if (!chat.nativeSessionId) return;
    const key = chat.nativeSessionId;
    await this.change(id, ["reviewer"], (group, contracts) => insertStep(group, connectionId, newStep(key, "reviewer", contracts.reviewer)));
  }

  replaceChat(id: string, stepId: string, chat: MobileSession) {
    const group = this.groupOf(id);
    if (group && chat.nativeSessionId) this.edit(replaceStepSession(group, stepId, chat.nativeSessionId));
  }

  /** Takes the new role's instructions, except the ones the person wrote. */
  async setRole(id: string, stepId: string, role: WorkflowRole) {
    const from = this.groupOf(id)?.steps.find((step) => step.id === stepId)?.role;
    if (!from || from === role) return;
    await this.change(id, [from, role], (group, contracts) => {
      const step = group.steps.find((item) => item.id === stepId);
      return step ? updateStep(group, stepId, { role, ...preserveRoleOverrides(step, contracts[from], contracts[role]) }) : group;
    });
  }

  reorder(id: string, order: string[]) {
    const group = this.groupOf(id);
    if (group) this.edit(chainInOrder(group, order));
  }

  rename(id: string, name: string) {
    const given = name.trim().slice(0, 80);
    this.names = given ? { ...this.names, [id]: given } : without(this.names, id);
    writeBoard((board) => { (board.layouts ??= {})[id] = { ...board.layouts[id], name: given || undefined }; });
  }

  objective(id: string): string { return this.objectives[id] ?? this.runOf(id)?.objective ?? ""; }
  setObjective(id: string, text: string) {
    this.objectives = { ...this.objectives, [id]: text };
    writeBoard((board) => { (board.objectives ??= {})[id] = text; });
  }

  async remove(id: string): Promise<boolean> {
    clearTimeout(this.typing.get(id));
    this.typing.delete(id);
    this.queue.discard(id);
    try {
      await this.queue.settle();
      if (this.client.snapshot?.workflowGroups.some((group) => group.id === id)) await this.client.deleteWorkflowGroup(id);
    } catch (error) {
      this.fail(error);
      return false;
    }
    this.drafts = without(this.drafts, id);
    this.names = without(this.names, id);
    this.objectives = without(this.objectives, id);
    writeBoard((board) => { delete board.layouts?.[id]; delete board.objectives?.[id]; });
    return true;
  }

  // ─── runs ───

  /** True when the computer accepted it. */
  async act(id: string, action: RunAction, text = ""): Promise<boolean> {
    if (this.acting) return false;
    const group = this.groupOf(id);
    const { workflowBackend: backend } = this.client;
    if (!group) return false;
    if (action === "start" && !(await this.save(id))) return false;
    this.acting = action;
    this.client.hideBanner("workflow");
    try {
      const run = await (action === "start" ? backend.startRun(group, text) : action === "answer" ? backend.answer(id, text) : backend[action](id));
      if (run) this.answered = { ...this.answered, [id]: run };
      return true;
    } catch (error) {
      this.fail(error);
      return false;
    } finally {
      this.acting = null;
    }
  }

  private fail(error: unknown) {
    this.client.showBanner(String((error as Error)?.message ?? error).replace(/^Error:\s*/, ""), "error", "workflow");
  }
}

function without<T>(record: Record<string, T>, key: string): Record<string, T> {
  return Object.fromEntries(Object.entries(record).filter(([id]) => id !== key));
}

function readBoard(): SavedBoard {
  try {
    const board = JSON.parse(localStorage.getItem(BOARD_LAYOUT_STORAGE_KEY) || "{}");
    return board && typeof board === "object" ? board : {};
  } catch {
    return {};
  }
}

function writeBoard(change: (board: SavedBoard) => void) {
  const board = readBoard();
  change(board);
  try { localStorage.setItem(BOARD_LAYOUT_STORAGE_KEY, JSON.stringify(board)); } catch { /* the names only stay until the app closes */ }
}
