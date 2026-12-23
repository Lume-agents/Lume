import type { AgentKind, ScheduledTask, ScheduledTaskRun } from "$lib/domain";
import type { MobileClient } from "./client.svelte";
import { ComputerData } from "./computerData.svelte";

export type LaunchableAgent = { kind: AgentKind; label: string };
type AutomationList = { tasks: ScheduledTask[]; runs: ScheduledTaskRun[]; agents: LaunchableAgent[]; timezoneOffsetMinutes: number };

/** The scheduled automations of a computer, as its Automations screen lists and changes them. */
export class Automations extends ComputerData {
  private list = $state.raw<{ id: string | null; data: AutomationList } | null>(null);
  loading = $state(false);
  error = $state("");
  runningId = $state<string | null>(null);
  private request = 0;

  constructor(client: MobileClient) { super(client, "automations"); }

  /** What was last read from the computer on screen; null before the first answer. */
  get data(): AutomationList | null { return this.list && this.list.id === this.id ? this.list.data : null; }
  get tasks() { return this.data?.tasks ?? []; }
  get runs() { return this.data?.runs ?? []; }
  get agents() { return this.data?.agents ?? []; }

  async load() {
    const { id } = this;
    const request = ++this.request;
    this.loading = true;
    try {
      const data = await this.send<AutomationList>({ type: "list_automations" });
      if (request !== this.request) return;
      this.list = { id, data };
      this.error = "";
    } catch (error) {
      if (request === this.request) this.error = this.explain(error);
    } finally {
      if (request === this.request) this.loading = false;
    }
  }

  private keep(task: ScheduledTask) {
    if (!this.data) return;
    const known = this.tasks.some((item) => item.id === task.id);
    const tasks = known ? this.tasks.map((item) => (item.id === task.id ? task : item)) : [task, ...this.tasks];
    this.list = { id: this.id, data: { ...this.data, tasks } };
  }

  /** Turning one on lets it send prompts by itself, so it asks for the fingerprint as a prompt does. Pausing never does. */
  async toggle(task: ScheduledTask) {
    const enabled = !task.enabled;
    if (enabled && !(await this.client.verify())) return;
    this.keep({ ...task, enabled, nextRunAt: enabled ? task.nextRunAt : null });
    try {
      this.keep(await this.send<ScheduledTask>({ type: "toggle_automation", taskId: task.id, enabled }));
    } catch (error) {
      this.keep(task);
      this.fail(error);
    }
  }

  async save(task: ScheduledTask): Promise<ScheduledTask | null> {
    if (!(await this.client.verify())) return null;
    try {
      const saved = await this.send<ScheduledTask>({ type: "save_automation", task });
      this.keep(saved);
      return saved;
    } catch (error) {
      this.fail(error);
      return null;
    }
  }

  async remove(task: ScheduledTask): Promise<boolean> {
    if (!(await this.client.verify())) return false;
    try {
      await this.send({ type: "delete_automation", taskId: task.id });
      if (this.data) this.list = { id: this.id, data: { ...this.data, tasks: this.tasks.filter((item) => item.id !== task.id) } };
      return true;
    } catch (error) {
      this.fail(error);
      return false;
    }
  }

  async run(task: ScheduledTask) {
    if (this.runningId || !(await this.client.verify())) return;
    this.runningId = task.id;
    try {
      const run = await this.send<Partial<ScheduledTaskRun>>({ type: "run_automation", taskId: task.id });
      if (run.status === "failed") this.fail(run.summary || this.client.tr("The automation could not start.", "A automação não conseguiu começar."));
      else if (run.status === "running") this.client.showBanner(this.client.tr("Still starting. The result will be in the history.", "Ainda começando. O resultado vai aparecer no histórico."), "info");
      else this.client.showBanner(this.client.tr("Automation started.", "Automação iniciada."), "success");
      await this.load();
    } catch (error) {
      this.fail(error);
    } finally {
      this.runningId = null;
    }
  }
}
