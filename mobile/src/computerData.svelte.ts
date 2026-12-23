import type { MobileClient } from "./client.svelte";
import type { MobileSession } from "./multiComputer";

/** Errors the computer answers in English, as the person should read them. */
const KNOWN_ERRORS: Array<[start: string, english: string, portuguese: string]> = [
  ["folder_missing", "This folder does not exist on the computer.", "Esta pasta não existe no computador."],
  ["This automation is already running", "This automation is already starting.", "Esta automação já está começando."],
  ["Scheduled task not found", "This automation no longer exists.", "Esta automação não existe mais."],
  ["This note no longer exists", "This note no longer exists.", "Esta nota não existe mais."],
  ["The automation prompt exceeds", "The prompt is over 16 KB.", "O prompt passa de 16 KB."],
];

/** What the Automations and Notes screens share: whose things they show, and what this phone may do there. */
export class ComputerData {
  /** The computer picked on the screen, when the phone watches more than one. */
  chosen = $state<string | null>(null);

  constructor(protected client: MobileClient, private feature: string) {}

  private view = $derived.by(() => this.client.computerView(this.chosen));

  get id() { return this.view.id; }
  get online() { return this.view.status === "online"; }
  /** The computer cannot be reached, which is not the same as still connecting. */
  get offline() { return this.view.status === "offline"; }
  get canEdit() { return this.view.scopes.includes("prompt"); }
  /** False once an older Lume, without this screen's commands, is known to be on the other side. */
  get supported() { return this.view.features?.includes(this.feature) ?? true; }

  /** The computer's open chats. */
  get sessions(): MobileSession[] {
    return this.client.sessions.filter((session) => !this.id || session.computerId === this.id || session.computerId === "__primary__");
  }

  /** The folders worked in now, to choose one without typing it. */
  get folders(): string[] {
    return [...new Set(this.sessions.map((session) => session.workingDirectory?.trim() ?? "").filter(Boolean))];
  }

  protected async send<T>(command: { type: string; [field: string]: unknown }): Promise<T> {
    return (await this.client.command(command, { refresh: false, computerId: this.id })).data as T;
  }

  protected explain(error: unknown): string {
    const message = String((error as Error)?.message ?? error).replace(/^Error:\s*/, "");
    const known = KNOWN_ERRORS.find(([start]) => message.startsWith(start));
    return known ? this.client.tr(known[1], known[2]) : message;
  }

  protected fail(error: unknown) {
    this.client.showBanner(this.explain(error), "error");
  }
}
