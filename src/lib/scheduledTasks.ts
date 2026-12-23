import type { AgentKind, ScheduledTask, ScheduleKind } from "$lib/domain";
import type { Language } from "$lib/i18n";
import type { LumeIconName } from "$lib/LumeIcon.svelte";

export interface AutomationPreset {
  id: string;
  nameEn: string;
  namePt: string;
  /** LumeIcon name shown on the template card. */
  icon: LumeIconName;
  promptEn: string;
  promptPt: string;
  scheduleKind: ScheduleKind;
  timeOfDay?: string;
  weekdays?: number[];
  intervalMinutes?: number;
}

export const AUTOMATION_PRESETS: AutomationPreset[] = [
  {
    id: "review-prs",
    nameEn: "Morning PR review",
    namePt: "Revisão matinal de PRs",
    icon: "pull-request",
    promptEn:
      "Check open pull requests in this repository, inspect CI checks and review comments, and write a concise prioritized summary of what needs attention today.",
    promptPt:
      "Verifique os pull requests abertos neste repositório, cheque o status de CI e comentários de revisão, e gere um resumo objetivo e priorizado do que precisa de atenção hoje.",
    scheduleKind: "weekly",
    timeOfDay: "09:00",
    weekdays: [1, 2, 3, 4, 5],
  },
  {
    id: "ci-watch",
    nameEn: "CI & build check",
    namePt: "Verificar CI e build",
    icon: "flask",
    promptEn:
      "Check the latest CI/workflow runs and local git status. If any build or test suite is failing, diagnose the root cause and propose the minimal fix.",
    promptPt:
      "Verifique os últimos runs de CI/workflows e o status local do git. Se algum build ou teste estiver falhando, diagnostique a causa raiz e proponha a correção mínima.",
    scheduleKind: "interval",
    intervalMinutes: 120,
  },
  {
    id: "daily-summary",
    nameEn: "End-of-day summary",
    namePt: "Resumo diário do projeto",
    icon: "note",
    promptEn:
      "Summarize today's commits, modified files, open branches, and remaining TODOs in a short end-of-day digest.",
    promptPt:
      "Resuma os commits de hoje, arquivos alterados, branches abertas e pendências restantes em um digest curto de fim de dia.",
    scheduleKind: "weekly",
    timeOfDay: "18:00",
    weekdays: [1, 2, 3, 4, 5],
  },
  {
    id: "dependency-audit",
    nameEn: "Weekly health audit",
    namePt: "Auditoria semanal de saúde",
    icon: "shield",
    promptEn:
      "Run the project test suite and check for outdated or vulnerable dependencies, reporting any regressions or high-priority upgrades.",
    promptPt:
      "Rode a suíte de testes do projeto e verifique dependências desatualizadas ou vulneráveis, relatando regressões ou atualizações prioritárias.",
    scheduleKind: "weekly",
    timeOfDay: "10:00",
    weekdays: [1],
  },
];

export const INTERVAL_PRESETS = [15, 30, 60, 120, 360];
export const TIME_PRESETS = ["08:00", "09:00", "12:00", "18:00"];
export const SCHEDULE_KINDS: { id: ScheduleKind; en: string; pt: string }[] = [
  { id: "daily", en: "Every day", pt: "Todo dia" },
  { id: "weekly", en: "Some days", pt: "Alguns dias" },
  { id: "interval", en: "Repeat", pt: "Repetir" },
  { id: "once", en: "Once", pt: "Uma vez" },
];

/** What the person edits in an automation; the rest is kept by the computer. */
const EDITABLE_KEYS = [
  "name", "prompt", "targetKind", "agent", "workingDirectory", "sessionId", "scheduleKind",
  "intervalMinutes", "timeOfDay", "weekdays", "runAt", "notifyMobile", "notifyDesktop",
] as const;

export function automationDiffers(left: ScheduledTask, right: ScheduledTask): boolean {
  return EDITABLE_KEYS.some((key) => JSON.stringify(left[key] ?? null) !== JSON.stringify(right[key] ?? null));
}

/** The automation as the computer has it now, with what was edited in `draft`: a run or a pause meanwhile is kept. */
export function withEdits(current: ScheduledTask, draft: ScheduledTask): ScheduledTask {
  return { ...current, ...Object.fromEntries(EDITABLE_KEYS.map((key) => [key, draft[key]])) };
}

/** The days with `day` turned on or off; the last one stays on. */
export function toggledWeekdays(weekdays: number[], day: number): number[] {
  const days = new Set(weekdays);
  if (!days.has(day)) days.add(day);
  else if (days.size > 1) days.delete(day);
  return [...days].sort((left, right) => left - right);
}

export function nameFromPrompt(prompt: string): string {
  const words = prompt.trim().split(/\s+/).slice(0, 6).join(" ");
  return words.length < prompt.trim().length ? `${words}…` : words;
}

export function intervalLabel(minutes: number, language: Language): string {
  if (minutes % 60) return `${minutes} min`;
  const hours = minutes / 60;
  if (language === "pt-BR") return `${hours} ${hours === 1 ? "hora" : "horas"}`;
  return `${hours} ${hours === 1 ? "hour" : "hours"}`;
}

const WEEKDAY_LABELS_PT: Record<number, string> = {
  1: "Seg",
  2: "Ter",
  3: "Qua",
  4: "Qui",
  5: "Sex",
  6: "Sáb",
  7: "Dom",
};

const WEEKDAY_LABELS_EN: Record<number, string> = {
  1: "Mon",
  2: "Tue",
  3: "Wed",
  4: "Thu",
  5: "Fri",
  6: "Sat",
  7: "Sun",
};

export function weekdayLabel(day: number, language: Language): string {
  return (language === "pt-BR" ? WEEKDAY_LABELS_PT : WEEKDAY_LABELS_EN)[day] ?? String(day);
}

/** Local timezone offset in minutes relative to UTC (`east = positive`, e.g. `-180` for UTC-3). */
export function localTimezoneOffsetMinutes(): number {
  return -new Date().getTimezoneOffset();
}

export function createScheduledTaskDraft(options?: {
  workingDirectory?: string;
  agent?: AgentKind;
  preset?: AutomationPreset;
  language?: Language;
}): ScheduledTask {
  const pt = options?.language === "pt-BR";
  const preset = options?.preset;
  const now = Date.now();
  return {
    id: "",
    name: preset ? (pt ? preset.namePt : preset.nameEn) : "",
    prompt: preset ? (pt ? preset.promptPt : preset.promptEn) : "",
    enabled: true,
    targetKind: "new_session",
    agent: options?.agent ?? "claude_code",
    workingDirectory: options?.workingDirectory ?? "",
    sessionId: null,
    scheduleKind: preset?.scheduleKind ?? "daily",
    intervalMinutes: preset?.intervalMinutes ?? 60,
    timeOfDay: preset?.timeOfDay ?? "09:00",
    weekdays: preset?.weekdays ? [...preset.weekdays] : [1, 2, 3, 4, 5],
    runAt: now + 60 * 60_000,
    timezoneOffsetMinutes: localTimezoneOffsetMinutes(),
    notifyMobile: true,
    notifyDesktop: true,
    createdAt: 0,
    updatedAt: 0,
    lastRunAt: null,
    lastRunStatus: null,
    lastRunSummary: null,
    lastSessionId: null,
    nextRunAt: null,
  };
}

export function describeSchedule(task: ScheduledTask, language: Language): string {
  const pt = language === "pt-BR";
  if (task.scheduleKind === "interval") {
    const mins = Math.max(5, Number(task.intervalMinutes || 60));
    if (mins % 60 === 0) {
      const hours = mins / 60;
      if (hours === 1) return pt ? "A cada 1 hora" : "Every hour";
      return pt ? `A cada ${hours} horas` : `Every ${hours} hours`;
    }
    return pt ? `A cada ${mins} min` : `Every ${mins} min`;
  }
  if (task.scheduleKind === "daily") {
    const time = task.timeOfDay || "09:00";
    return pt ? `Todo dia às ${time}` : `Daily at ${time}`;
  }
  if (task.scheduleKind === "weekly") {
    const time = task.timeOfDay || "09:00";
    const days = [...(task.weekdays || [])].sort((a, b) => a - b);
    const isWeekdays =
      days.length === 5 && days.every((d, i) => d === i + 1);
    const dayLabel = isWeekdays
      ? pt
        ? "Seg–Sex"
        : "Mon–Fri"
      : days.map((day) => weekdayLabel(day, language)).join(", ");
    return pt ? `${dayLabel} às ${time}` : `${dayLabel} at ${time}`;
  }
  if (task.runAt) {
    const formatted = new Date(task.runAt).toLocaleString(language, {
      day: "2-digit",
      month: "short",
      hour: "2-digit",
      minute: "2-digit",
    });
    return pt ? `Uma vez · ${formatted}` : `Once · ${formatted}`;
  }
  return pt ? "Execução única" : "One-time";
}

export function formatNextRun(
  nextRunAt: number | null | undefined,
  nowMs: number,
  language: Language,
): string {
  const pt = language === "pt-BR";
  if (!nextRunAt) return pt ? "Pausada" : "Paused";
  const diff = nextRunAt - nowMs;
  if (diff <= 0) return pt ? "Agora" : "Due now";
  const mins = Math.ceil(diff / 60_000);
  if (mins < 60) return pt ? `em ${mins} min` : `in ${mins} min`;
  const hours = Math.floor(mins / 60);
  const remMins = mins % 60;
  if (hours < 24) {
    if (remMins === 0) return pt ? `em ${hours}h` : `in ${hours}h`;
    return pt ? `em ${hours}h ${remMins}m` : `in ${hours}h ${remMins}m`;
  }
  const days = Math.floor(hours / 24);
  return pt
    ? `em ${days} ${days === 1 ? "dia" : "dias"}`
    : `in ${days} ${days === 1 ? "day" : "days"}`;
}

export function toDateTimeLocalValue(epochMs: number | null | undefined): string {
  const date = new Date(epochMs || Date.now() + 3_600_000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

export function fromDateTimeLocalValue(value: string): number | null {
  if (!value.trim()) return null;
  const parsed = new Date(value).getTime();
  return Number.isFinite(parsed) ? parsed : null;
}

/** "5 min ago" / "há 3h" style label for a past moment. */
export function formatAgo(atMs: number | null | undefined, nowMs: number, language: Language): string {
  const pt = language === "pt-BR";
  if (!atMs) return pt ? "nunca" : "never";
  const mins = Math.max(0, Math.floor((nowMs - atMs) / 60_000));
  if (mins < 1) return pt ? "agora há pouco" : "just now";
  if (mins < 60) return pt ? `há ${mins} min` : `${mins} min ago`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return pt ? `há ${hours}h` : `${hours}h ago`;
  const days = Math.floor(hours / 24);
  return pt ? `há ${days} ${days === 1 ? "dia" : "dias"}` : `${days} ${days === 1 ? "day" : "days"} ago`;
}

/**
 * When an automation will fire between `fromMs` and `toMs`, in local time like the scheduler.
 * Paused tasks have none; interval tasks step from their next run.
 */
export function upcomingRuns(task: ScheduledTask, fromMs: number, toMs: number, limit = 96): number[] {
  if (!task.enabled || toMs <= fromMs) return [];
  const runs: number[] = [];
  if (task.scheduleKind === "once") {
    const at = task.nextRunAt ?? task.runAt;
    if (at && at >= fromMs && at < toMs) runs.push(at);
    return runs;
  }
  if (task.scheduleKind === "interval") {
    const step = Math.max(5, Number(task.intervalMinutes || 60)) * 60_000;
    let at = task.nextRunAt ?? fromMs + step;
    if (at < fromMs) at += Math.ceil((fromMs - at) / step) * step;
    for (; at < toMs && runs.length < limit; at += step) runs.push(at);
    return runs;
  }
  const [hours, minutes] = (task.timeOfDay || "09:00").split(":").map(Number);
  const start = new Date(fromMs);
  start.setHours(0, 0, 0, 0);
  const days = Math.ceil((toMs - start.getTime()) / 86_400_000) + 1;
  for (let offset = 0; offset < days && runs.length < limit; offset += 1) {
    const day = new Date(start);
    day.setDate(start.getDate() + offset);
    day.setHours(hours || 0, minutes || 0, 0, 0);
    const at = day.getTime();
    if (at < fromMs || at >= toMs) continue;
    const weekday = day.getDay() === 0 ? 7 : day.getDay();
    if (task.scheduleKind === "weekly" && !task.weekdays.includes(weekday)) continue;
    runs.push(at);
  }
  return runs;
}
