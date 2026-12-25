import type { AgentSession, SessionActivity } from "$lib/domain";
import type { Language } from "$lib/i18n";
// @ts-expect-error Node runs the same source in the focused alert tests.
import { isUsageLimitActivity, isUsageLimitText } from "./agentNotices.ts";
// @ts-expect-error Same as above.
import { cliNotice } from "./cliNotices.ts";

export type AgentAlertTone = "info" | "warning" | "error";

export type AgentAlert = {
  id: string;
  message: string;
  tone: AgentAlertTone;
  duration: number;
  occurredAt: number;
  priority: number;
  /** Usage notices have a dedicated meter in the chat. */
  usage?: boolean;
  /** Remains visible until manually dismissed or the usage window resets. */
  pinned?: boolean;
  /** A critically low limit cannot be dismissed until the provider reports recovery or reset. */
  critical?: boolean;
  /** What a usage alert is about, for the banner's meter and reset countdown. */
  usageInfo?: { agent: AgentSession["agent"]; agentLabel: string; windowLabel: string; remaining: number; resetsAt?: number };
};

const RECENT_FAILURE_WINDOW = 10 * 60 * 1_000;
const USAGE_WARNING_REMAINING = 20;
const USAGE_PINNED_REMAINING = 10;

function tr(language: Language, english: string, portuguese: string) {
  return language === "pt-BR" ? portuguese : english;
}

function sessionName(session: AgentSession) {
  return session.sessionName?.trim() || session.project?.trim() || session.agentLabel;
}

function compact(value: string, max = 120) {
  const text = value.replace(/\s+/g, " ").trim();
  return text.length > max ? `${text.slice(0, max - 1).trimEnd()}…` : text;
}

function isMcpFailure(activity: SessionActivity) {
  return activity.status === "failed" && /(?:^|\b)mcp(?:\b|\s*[·:])/i.test(`${activity.title} ${activity.detail ?? ""}`);
}

function isUsageLimitFailure(activity: SessionActivity) {
  return isUsageLimitActivity(activity);
}

function failedActivityMessage(session: AgentSession, activity: SessionActivity, language: Language) {
  const name = sessionName(session);
  const title = compact(activity.title.replace(/^MCP\s*[·:]\s*/i, ""), 82);
  if (isUsageLimitFailure(activity)) {
    return tr(language, `${name} reached the agent usage limit.`, `${name} atingiu o limite de uso do agente.`);
  }
  if (isMcpFailure(activity)) {
    return tr(language, `${name}: MCP failed — ${title}.`, `${name}: falha no MCP — ${title}.`);
  }
  const subject = activity.kind === "test"
    ? tr(language, "Validation failed", "Validação falhou")
    : activity.kind === "command"
      ? tr(language, "Command failed", "Comando falhou")
      : activity.kind === "subagent"
        ? tr(language, "Subagent failed", "Subagente falhou")
        : tr(language, "Agent action failed", "Ação do agente falhou");
  // A bare title ("Claude error") says nothing: the reason is in the detail.
  const reason = activity.detail?.trim() ? compact(activity.detail, 160).replace(/[.…]$/, "") : "";
  return reason ? `${name}: ${subject} — ${title}: ${reason}.` : `${name}: ${subject} — ${title}.`;
}

export function collectAgentAlerts(
  sessions: AgentSession[],
  language: Language,
  now = Date.now(),
  options: { usageScope?: "all" | "active" } = {},
): AgentAlert[] {
  const alerts = new Map<string, AgentAlert>();
  const add = (alert: AgentAlert) => {
    const current = alerts.get(alert.id);
    if (!current || alert.occurredAt > current.occurredAt) alerts.set(alert.id, alert);
  };

  for (const session of sessions) {
    const name = sessionName(session);
    const usageActive = options.usageScope !== "active"
      || session.status === "running"
      || session.status === "permission_required"
      || (session.status === "failed" && session.activities.some((activity) =>
        isUsageLimitFailure(activity) && now - activity.createdAt <= RECENT_FAILURE_WINDOW));

    for (const limit of usageActive ? session.rateLimits ?? [] : []) {
      if (limit.resetsAt != null && limit.resetsAt <= now) continue;
      const used = Number(limit.usedPercent);
      if (!Number.isFinite(used)) continue;
      const remainingExact = Math.max(0, Math.min(100, 100 - used));
      // Do not round 4.9% up to 5% when the critical notice is locked.
      const remaining = remainingExact > 0 && remainingExact < 5
        ? Math.max(0.1, Math.round(remainingExact * 10) / 10)
        : Math.round(remainingExact);
      if (remaining > USAGE_WARNING_REMAINING) continue;
      const exhausted = remaining === 0;
      const windowLabel = limit.label.trim() || tr(language, "current window", "janela atual");
      add({
        // Keep the real timestamp: dismissal matching tolerates provider clock jitter even at hour boundaries.
        id: `usage:${session.agent}:${limit.id}:${limit.resetsAt == null ? "current" : Math.trunc(limit.resetsAt)}:${exhausted ? "exhausted" : "low"}`,
        message: exhausted
          ? tr(language, `${session.agentLabel} reached the ${windowLabel} usage limit.`, `${session.agentLabel} atingiu o limite de uso de ${windowLabel}.`)
          : tr(language, `Only ${remaining}% of ${session.agentLabel}'s ${windowLabel} usage remains.`, `Restam apenas ${remaining}% do uso de ${windowLabel} do ${session.agentLabel}.`),
        tone: exhausted ? "error" : "warning",
        duration: exhausted ? 0 : 12_000,
        occurredAt: limit.resetsAt ?? now,
        priority: exhausted ? 100 : 70,
        usage: true,
        pinned: remaining < USAGE_PINNED_REMAINING,
        critical: remainingExact < 5,
        usageInfo: { agent: session.agent, agentLabel: session.agentLabel, windowLabel, remaining, resetsAt: limit.resetsAt },
      });
    }

    if (session.pendingPermission) {
      add({
        id: `permission:${session.id}:${session.pendingPermission.id}`,
        message: tr(
          language,
          `${name} is waiting for permission: ${compact(session.pendingPermission.summary)}.`,
          `${name} está aguardando permissão: ${compact(session.pendingPermission.summary)}.`,
        ),
        tone: "warning",
        duration: 0,
        occurredAt: Date.parse(session.pendingPermission.requestedAt) || session.updatedAt,
        priority: 85,
      });
    }

    if (session.pendingQuestion) {
      add({
        id: `question:${session.id}:${session.pendingQuestion.id}`,
        message: tr(language, `${name} is waiting for your response.`, `${name} está aguardando sua resposta.`),
        tone: "warning",
        duration: 0,
        occurredAt: Date.parse(session.pendingQuestion.requestedAt) || session.updatedAt,
        priority: 80,
      });
    }

    for (const activity of session.activities.filter((activity) => activity.kind === "warning").slice(-12)) {
      if (isUsageLimitActivity(activity)) continue;
      add({
        id: `warning:${session.id}:${activity.id}`,
        message: compact(activity.detail || activity.title, 180),
        tone: "warning",
        duration: 7_000,
        occurredAt: activity.createdAt,
        priority: 78,
      });
    }

    // Providers can emit the same quota error on every poll. Keep one identity until the agent
    // actually responds successfully, instead of treating each repeated activity as a new alert.
    const lastSuccessfulMessage = session.activities.findLastIndex((activity) =>
      activity.kind === "message" && activity.status === "completed" && !isUsageLimitActivity(activity) && !cliNotice(activity.detail, language));
    const recentFailures = session.activities
      .filter((activity, index) => (activity.status === "failed" || isUsageLimitActivity(activity)) &&
        (!isUsageLimitActivity(activity) || index > lastSuccessfulMessage) && now - activity.createdAt <= RECENT_FAILURE_WINDOW)
      .slice(-3).reverse();
    const usageEpisode = session.activities.slice(lastSuccessfulMessage + 1).find(isUsageLimitFailure);
    for (const activity of recentFailures) {
      const usageFailure = isUsageLimitFailure(activity);
      if (usageFailure && !usageActive) continue;
      if (usageFailure && [...alerts.values()].some((alert) => alert.usageInfo?.agent === session.agent && alert.usageInfo.remaining === 0)) continue;
      add({
        id: usageFailure ? `usage:failure:${session.agent}:${session.nativeSessionId ?? session.id}:${usageEpisode?.id ?? activity.id}` : `activity:${session.id}:${activity.id}`,
        message: failedActivityMessage(session, activity, language),
        tone: "error",
        duration: isMcpFailure(activity) || isUsageLimitFailure(activity) ? 0 : 9_000,
        occurredAt: activity.createdAt,
        priority: isUsageLimitFailure(activity) ? 100 : isMcpFailure(activity) ? 95 : 75,
        ...(usageFailure ? {
          usage: true,
          pinned: true,
          critical: true,
          usageInfo: { agent: session.agent, agentLabel: session.agentLabel, windowLabel: tr(language, "current window", "janela atual"), remaining: 0 },
        } : {}),
      });
    }

    const latestFailure = recentFailures[0];
    if (session.status === "failed" && !latestFailure) {
      const usageStatus = isUsageLimitText(session.statusLabel);
      const lastSuccess = lastSuccessfulMessage >= 0 ? session.activities[lastSuccessfulMessage]?.id : "initial";
      add({
        id: usageStatus ? `usage:session:${session.agent}:${session.nativeSessionId ?? session.id}:${lastSuccess}` : `session:${session.id}:failed:${session.statusLabel}`,
        message: tr(language, `${name} failed: ${compact(session.statusLabel)}.`, `${name} falhou: ${compact(session.statusLabel)}.`),
        tone: "error",
        duration: 0,
        occurredAt: session.updatedAt,
        priority: 90,
      });
    }
  }

  return [...alerts.values()].sort((left, right) => right.priority - left.priority || right.occurredAt - left.occurredAt);
}
