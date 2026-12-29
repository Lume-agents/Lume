import type { SessionActivity } from "$lib/domain";
import type { Language } from "$lib/i18n";

/** The watch an agent keeps in the background (Claude Code's `Monitor`). */
export const MONITOR_KIND = "monitor";
/** Something that watch reported, or its end. */
export const MONITOR_EVENT_KIND = "monitor_event";

export type SessionMonitor = {
  id: string;
  title: string;
  command: string;
  startedAt: number;
  /** When it stops by itself; absent for one that goes on until it is stopped. */
  expiresAt?: number;
  /** What it reported so far, oldest first. */
  events: SessionActivity[];
};

/** How long after its limit a monitor whose end was never told still counts: the clocks of two devices differ. */
const EXPIRY_GRACE_MS = 60_000;

/** The id of the monitor behind something it reported. */
export function monitorOf(activity: SessionActivity): string {
  return activity.id.split(":event:")[0];
}

function monitorDetail(detail?: string): { command: string; expiresAt?: number } {
  try {
    const value = JSON.parse(detail ?? "") as { command?: unknown; expiresAt?: unknown };
    return { command: typeof value.command === "string" ? value.command : "", ...(typeof value.expiresAt === "number" ? { expiresAt: value.expiresAt } : {}) };
  } catch {
    return { command: "" };
  }
}

/** What the agent is watching now, oldest first. */
export function runningMonitors(activities: readonly SessionActivity[], now = Date.now()): SessionMonitor[] {
  return activities
    .filter((activity) => activity.kind === MONITOR_KIND && activity.status === "running")
    .map((activity) => ({
      id: activity.id,
      title: activity.title,
      startedAt: activity.createdAt,
      ...monitorDetail(activity.detail),
      events: activities.filter((event) => event.kind === MONITOR_EVENT_KIND && monitorOf(event) === activity.id).sort((left, right) => left.createdAt - right.createdAt),
    }))
    .filter((monitor) => monitor.expiresAt === undefined || now < monitor.expiresAt + EXPIRY_GRACE_MS)
    .sort((left, right) => left.startedAt - right.startedAt);
}

/** What happened, in the monitor's own words; its end is said in the person's language. */
export function monitorEventText(event: SessionActivity, language: Language): string {
  const text = event.detail?.trim() ?? "";
  const pt = language === "pt-BR";
  if (/^\[Monitor expired\b/.test(text)) return pt ? "Tempo de monitoramento encerrado" : "Monitoring time is over";
  if (text) return text;
  if (event.status === "failed") return pt ? "O monitoramento falhou" : "Monitoring failed";
  if (event.status === "interrupted") return pt ? "Monitoramento interrompido" : "Monitoring stopped";
  return pt ? "Monitoramento encerrado" : "Monitoring ended";
}
