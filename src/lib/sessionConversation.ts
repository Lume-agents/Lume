import type { AgentSession, SessionActivity } from "$lib/domain";
import type { ChatHandoffRecord } from "$lib/lume";
import type { FileChangeSummary } from "$lib/fileChanges";
import { addFileChanges, isSeparateEdit, mergeFileChanges, normalizeFileChangePath, summarizeFileChanges } from "$lib/fileChanges";
import { cleanPromptTransport, isSyntheticPromptText, promptTextKey, sameAttachment } from "$lib/chatAttachments";
import { activityCategory, isHiddenAgentActivity, isPresentableTraceActivity } from "$lib/activityPresentation";
import { asPeerMessage, SUBAGENT_MESSAGE_KIND, SUBAGENT_REPORT_KIND, subagentOf } from "$lib/peerMessages";
import { cliNotice } from "$lib/cliNotices";
import { MONITOR_EVENT_KIND, monitorOf } from "$lib/monitors";
import { latestResponseText, sameResponseText } from "$lib/responseDedup.js";

export type ConversationEntry = {
  id: string;
  activity: SessionActivity;
  files: FileChangeSummary[];
  sequence: number;
  durationMs?: number;
  isFinalResponse?: boolean;
  /** Result id from `session.results` matched to or backing this entry, used to anchor handoffs. */
  resultId?: string;
  /** Sent while the agent was still working on the previous prompt. */
  sentDuringTurn?: boolean;
  /** What the agent answered to a monitor's report, when answering is all it did. */
  replies?: ConversationEntry[];
};

/** The title the Claude adapter gives a message the person sent while Claude was working. */
export const SENT_DURING_TURN_TITLE = "Sent while working";
const codexTurn = (id: string) => /:turn:([^:]+):/.exec(id)?.[1];

export type ConversationFeedItem =
  | { kind: "entry"; id: string; entry: ConversationEntry }
  | { kind: "trace"; id: string; entries: ConversationEntry[]; files: FileChangeSummary[] };

export type ConversationTimelineItem =
  | ConversationFeedItem
  | { kind: "handoff"; id: string; handoff: ChatHandoffRecord };

/** Claude's note that two of its processes refreshed the login at once; Lume retries, so it passes by itself. */
function isTransientAuthNotice(text?: string): boolean {
  return /^\s*Failed to refresh OAuth token: another Claude Code process is refreshing it/i.test(text ?? "");
}

/** Notices that something later in the chat has already made moot: the prompt went through on the retry. */
function supersededNoticeIds(activities: SessionActivity[]): Set<string> {
  const spoken = activities.filter((activity) =>
    (activity.kind === "prompt" || activity.kind === "message") && !isTransientAuthNotice(activity.detail) && !isResumeFiller(activity.detail));
  const hidden = new Set<string>();
  for (const activity of activities) {
    if (activity.kind === "message" && isTransientAuthNotice(activity.detail) && spoken.some((other) => other.createdAt > activity.createdAt)) {
      hidden.add(activity.id);
    }
  }
  return hidden;
}

/** What the CLI answers by itself when a conversation is resumed; it is not part of the conversation. */
function isResumeFiller(text?: string): boolean {
  return (text ?? "").trim() === "No response requested.";
}

function textKey(value?: string): string {
  return (value ?? "")
    .replace(/\r\n?/g, "\n")
    .replace(/[ \t]+$/gm, "")
    .trim();
}

function fileChangesKey(files: FileChangeSummary[], workingDirectory?: string): string {
  return files
    .map((file) => `${normalizeFileChangePath(file.path, workingDirectory)}\u0000${file.added}\u0000${file.removed}`)
    .sort()
    .join("\u0001");
}

function mergeAttachments(target: SessionActivity, source: SessionActivity) {
  const attachments = (target.attachments ?? []).map((attachment) => ({ ...attachment }));
  for (const attachment of source.attachments ?? []) {
    const existing = attachments.find((candidate) => sameAttachment(candidate, attachment));
    if (!existing) {
      attachments.push(attachment);
      continue;
    }
    // The same file seen twice: keep what was shown first and learn where it lives.
    if (!existing.path && attachment.path) existing.path = attachment.path;
    if (!existing.previewDataUrl && attachment.previewDataUrl) existing.previewDataUrl = attachment.previewDataUrl;
  }
  if (attachments.length) target.attachments = attachments;
}

function distinctCodexMessageItems(left: SessionActivity, right: SessionActivity): boolean {
  if (left.id === right.id) return false;
  // The bridge's completion summary repeats the native item; it is not another item ID.
  if ([left.id, right.id].some((id) => id.startsWith("codex:") && id.split(":")[2] === "response")) return false;
  if (left.id.startsWith("codex-rollout:") && right.id.startsWith("codex-rollout:")) return true;
  if (left.id.startsWith("agy-response:") && right.id.startsWith("agy-response:")) return true;
  if (left.id.startsWith("codex:") && right.id.startsWith("codex:")) {
    // Legacy and turn-qualified IDs can refer to the same native item.
    return left.id.split(":").at(-1) !== right.id.split(":").at(-1);
  }
  return false;
}

/** `/compact`, with or without instructions after it. */
export function isCompactCommand(text: string | null | undefined): boolean {
  return /^\/compact(?:\s|$)/.test((text ?? "").trim());
}

function isCompactPrompt(activity: SessionActivity): boolean {
  return activity.kind === "prompt" && isCompactCommand(activity.detail);
}

/**
 * A `/compact` turn shows nothing but its "context compacted" notice: not the `/compact` prompt, nor what
 * the agent said or ran while compacting. While it runs, the chat only shows that the agent is working.
 */
function withoutCompactionTurns(sorted: SessionActivity[]): SessionActivity[] {
  let compacting = false;
  return sorted.filter((activity) => {
    if (activity.kind === "prompt" || activity.kind === "queued_prompt" || activity.kind === "codex_queued_prompt") {
      compacting = isCompactPrompt(activity);
      return !compacting;
    }
    return !compacting || activity.kind === "compact";
  });
}

export function buildConversationEntries(
  session: AgentSession | null,
  activities: SessionActivity[],
  activityChanges: (activity: SessionActivity) => FileChangeSummary[],
): ConversationEntry[] {
  let sequence = 0;
  // Exclude transport context before calculating prompt boundaries as well as before rendering.
  const sortedActivities = withoutCompactionTurns(activities
    .map(asPeerMessage)
    .filter((activity) => activity.kind !== "prompt" || !isSyntheticPromptText(activity.detail))
    .sort((left, right) => left.createdAt - right.createdAt));
  const supersededNotices = supersededNoticeIds(sortedActivities);
  const reports = sortedActivities.filter((activity) => activity.kind === SUBAGENT_REPORT_KIND);
  const uniquePrompts: SessionActivity[] = [];
  let messageSinceLastPrompt = false;
  for (const activity of sortedActivities) {
    if (activity.kind === "message" && !isResumeFiller(activity.detail) && !supersededNotices.has(activity.id)) messageSinceLastPrompt = true;
    if (activity.kind !== "prompt") continue;
    const existing = uniquePrompts.at(-1);
    const duplicate = existing
      && !messageSinceLastPrompt
      && !(existing.id.startsWith("local:") && activity.id.startsWith("local:"))
      && promptTextKey(existing.detail) === promptTextKey(activity.detail)
      && Math.abs(existing.createdAt - activity.createdAt) < 60_000;
    if (!duplicate) uniquePrompts.push(activity);
    messageSinceLastPrompt = false;
  }
  const promptTimes = uniquePrompts.map((activity) => activity.createdAt);
  const promptSegment = (createdAt: number) => {
    let low = 0;
    let high = promptTimes.length - 1;
    let segment = Number.NEGATIVE_INFINITY;
    while (low <= high) {
      const middle = (low + high) >> 1;
      const promptTime = promptTimes[middle];
      if (promptTime <= createdAt) {
        segment = promptTime;
        low = middle + 1;
      } else {
        high = middle - 1;
      }
    }
    return segment;
  };
  const durationFromPrompt = (completedAt: number) => {
    const startedAt = promptSegment(completedAt);
    return Number.isFinite(startedAt) && completedAt >= startedAt
      ? completedAt - startedAt
      : undefined;
  };

  const entries: ConversationEntry[] = [];
  // Codex keeps a message sent during a turn in that turn: it came while the turn's work was under way.
  const codexTurnsWithWork = new Set<string>();
  for (const activity of sortedActivities) {
    const turn = codexTurn(activity.id);
    const sentDuringTurn = activity.kind === "prompt"
      && (activity.title === SENT_DURING_TURN_TITLE || Boolean(turn && codexTurnsWithWork.has(turn)));
    if (turn && activity.kind !== "prompt") codexTurnsWithWork.add(turn);
    // A background shell is listed with the session's environments, and a monitor at the end of the chat; their commands
    // already show as tool events.
    if (["queued_prompt", "codex_queued_prompt", "plan", "plan_document", "shell", "monitor"].includes(activity.kind)) continue;
    if (activity.kind === "message" && (isResumeFiller(activity.detail) || supersededNotices.has(activity.id))) continue;
    // The last thing a subagent says is often its report word for word: the report's card has it.
    if (activity.kind === SUBAGENT_MESSAGE_KIND && reports.some((report) => subagentOf(report) === subagentOf(activity) && sameResponseText(report.detail, activity.detail))) continue;
    if (activity.kind === "prompt") {
      let duplicateIndex = -1;
      for (let index = entries.length - 1; index >= 0; index -= 1) {
        const existing = entries[index].activity;
        if (
          existing.kind === "prompt"
          && !(existing.id.startsWith("local:") && activity.id.startsWith("local:"))
          && promptTextKey(existing.detail) === promptTextKey(activity.detail)
          && Math.abs(existing.createdAt - activity.createdAt) < 60_000
        ) {
          duplicateIndex = index;
          break;
        }
      }
      const duplicatePrompt = duplicateIndex >= 0
        && !entries.slice(duplicateIndex + 1).some((entry) =>
          entry.activity.kind === "prompt" || entry.activity.kind === "message"
        )
        ? entries[duplicateIndex]
        : undefined;
      if (duplicatePrompt) {
        mergeAttachments(duplicatePrompt.activity, activity);
        if (sentDuringTurn) duplicatePrompt.sentDuringTurn = true;
        continue;
      }
    }

    if (
      (activity.kind === "interrupt" || activity.kind === "compact" || activity.kind === "connection" || activity.kind === "model_change")
      && entries.some((entry) =>
        entry.activity.kind === activity.kind
        && (activity.kind !== "model_change" || entry.activity.detail === activity.detail)
        && promptSegment(entry.activity.createdAt) === promptSegment(activity.createdAt)
        && Math.abs(entry.activity.createdAt - activity.createdAt) < 15_000
      )
    ) continue;

    const files = activityChanges(activity);
    const matchingMessage = activity.kind === "message"
      ? entries.findLast((entry) =>
          entry.activity.kind === "message"
          && promptSegment(entry.activity.createdAt) === promptSegment(activity.createdAt)
          && !distinctCodexMessageItems(entry.activity, activity)
          && sameResponseText(entry.activity.detail, activity.detail)
        )
      : undefined;
    if (matchingMessage) {
      const previousCreatedAt = matchingMessage.activity.createdAt;
      matchingMessage.activity.detail = latestResponseText(
        matchingMessage.activity.detail,
        activity.detail,
        previousCreatedAt,
        activity.createdAt,
      );
      if (activity.createdAt >= previousCreatedAt) {
        matchingMessage.activity = {
          ...matchingMessage.activity,
          ...activity,
          id: matchingMessage.activity.id,
          // Replays/completion notifications update the text, not its place
          // in the provider's timeline.
          createdAt: previousCreatedAt,
          detail: matchingMessage.activity.detail,
        };
      }
      mergeFileChanges(matchingMessage.files, files, session?.workingDirectory);
      continue;
    }

    if (activity.kind === "file" && files.length && !isSeparateEdit(activity)) {
      const signature = fileChangesKey(files, session?.workingDirectory);
      const duplicateFileEntry = entries.findLast((entry) =>
        entry.activity.kind === "file"
        && promptSegment(entry.activity.createdAt) === promptSegment(activity.createdAt)
        && fileChangesKey(entry.files, session?.workingDirectory) === signature
      );
      if (duplicateFileEntry) {
        mergeFileChanges(duplicateFileEntry.files, files, session?.workingDirectory);
        continue;
      }
    }

    entries.push({
      id: `activity:${activity.id}`,
      activity: {
        ...activity,
        detail: activity.kind === "prompt"
          ? cleanPromptTransport(activity.detail) || undefined
          : activity.detail,
      },
      files,
      sequence: sequence++,
      ...(sentDuringTurn ? { sentDuringTurn: true } : {}),
    });
  }

  const earliestConversationAt = entries.find((entry) =>
    entry.activity.kind === "prompt" || entry.activity.kind === "message"
  )?.activity.createdAt;

  for (const result of session?.results ?? []) {
    const resultFiles = summarizeFileChanges(result.response, result.files, session?.workingDirectory);
    if (result.fileChanges?.length) {
      mergeFileChanges(resultFiles, result.fileChanges, session?.workingDirectory);
    }
    const durationMs = result.durationMs ?? durationFromPrompt(result.createdAt);
    const responseKey = textKey(result.response);
    const matchingMessage = entries.findLast((entry) =>
      entry.activity.kind === "message"
      && promptSegment(entry.activity.createdAt) === promptSegment(result.createdAt)
      && sameResponseText(entry.activity.detail, responseKey)
    );
    if (matchingMessage) {
      matchingMessage.activity.detail = latestResponseText(
        matchingMessage.activity.detail,
        result.response,
        matchingMessage.activity.createdAt,
        result.createdAt,
      );
      if (result.createdAt >= matchingMessage.activity.createdAt) {
        matchingMessage.activity.status = "completed";
      }
      mergeFileChanges(matchingMessage.files, resultFiles, session?.workingDirectory);
      matchingMessage.durationMs = durationMs;
      matchingMessage.isFinalResponse = true;
      matchingMessage.resultId = result.id;
      matchingMessage.activity.files = Array.from(new Set([
        ...matchingMessage.activity.files,
        ...result.files,
        ...resultFiles.map((file) => file.path),
      ]));
    } else if (
      (result.response || resultFiles.length)
      && (earliestConversationAt === undefined || result.createdAt >= earliestConversationAt)
    ) {
      entries.push({
        id: `result:${result.id}`,
        activity: {
          id: `response:${result.id}`,
          kind: result.response ? "message" : "file",
          title: result.response ? "Resposta do agente" : "Arquivos alterados",
          detail: result.response || undefined,
          status: "completed",
          createdAt: result.createdAt,
          files: Array.from(new Set([
            ...result.files,
            ...resultFiles.map((file) => file.path),
          ])),
        },
        files: resultFiles,
        sequence: sequence++,
        durationMs,
        isFinalResponse: true,
        resultId: result.id,
      });
    }
  }

  if (session?.lastResponse) {
    const responseKey = textKey(session.lastResponse);
    const matchingResult = session.results.findLast((result) => sameResponseText(result.response, responseKey));
    const matchingMessage = entries.findLast((entry) =>
      entry.activity.kind === "message" && sameResponseText(entry.activity.detail, responseKey)
    );
    if (matchingMessage) {
      const responseAt = matchingResult?.createdAt ?? matchingMessage.activity.createdAt;
      matchingMessage.activity.detail = latestResponseText(
        matchingMessage.activity.detail,
        session.lastResponse,
        matchingMessage.activity.createdAt,
        responseAt,
      );
      matchingMessage.activity.status = "completed";
      if (matchingMessage.durationMs === undefined && ["completed", "failed"].includes(session.status)) {
        matchingMessage.durationMs = matchingResult?.durationMs ?? durationFromPrompt(responseAt);
      }
      matchingMessage.isFinalResponse = true;
    } else if (matchingResult || !["running", "permission_required"].includes(session.status)) {
      const responseAt = matchingResult?.createdAt ?? session.updatedAt;
      entries.push({
        id: `last-response:${session.id}:${responseAt}`,
        activity: {
          id: `response:${session.id}:${responseAt}`,
          kind: "message",
          title: "Resposta do agente",
          detail: session.lastResponse,
          status: "completed",
          createdAt: responseAt,
          files: [],
        },
        files: [],
        sequence: sequence++,
        durationMs: ["completed", "failed"].includes(session.status)
          ? (matchingResult?.durationMs ?? durationFromPrompt(responseAt))
          : undefined,
        isFinalResponse: true,
      });
    }
  }

  const sortedEntries = entries.sort((left, right) =>
    left.activity.createdAt - right.activity.createdAt || left.sequence - right.sequence
  );
  if (session && !["running", "permission_required"].includes(session.status)) {
    const earliestResultAt = session.results.length
      ? Math.min(...session.results.map((result) => result.createdAt))
      : undefined;
    const segments: ConversationEntry[][] = [];
    let currentSegment: ConversationEntry[] = [];
    for (const entry of sortedEntries) {
      if (entry.activity.kind === "prompt" && !entry.sentDuringTurn && currentSegment.length) {
        segments.push(currentSegment);
        currentSegment = [entry];
      } else {
        currentSegment.push(entry);
      }
    }
    if (currentSegment.length) segments.push(currentSegment);

    for (let index = 0; index < segments.length; index += 1) {
      const segment = segments[index];
      if (segment.some((entry) => entry.isFinalResponse)) continue;
      const isLastSegment = index === segments.length - 1;
      const lastNonRunningMessageIndex = segment.findLastIndex((entry) =>
        entry.activity.kind === "message" && entry.activity.status !== "running"
      );
      if (lastNonRunningMessageIndex < 0) continue;
      if (segment.slice(lastNonRunningMessageIndex + 1).some((entry) => entry.activity.kind === "interrupt")) {
        continue;
      }
      const candidate = segment[lastNonRunningMessageIndex];
      const canInferFinal = isLastSegment
        ? !session.lastResponse
        : (!session.lastResponse && !session.results.length)
          || (earliestResultAt !== undefined && candidate.activity.createdAt < earliestResultAt);
      if (canInferFinal) {
        candidate.isFinalResponse = true;
      }
    }
  }
  let observedTurnStart: number | undefined;
  for (const entry of sortedEntries) {
    if (entry.activity.kind === "prompt") {
      observedTurnStart = entry.activity.createdAt;
    } else if (observedTurnStart === undefined && !entry.isFinalResponse) {
      observedTurnStart = entry.activity.createdAt;
    }
    if (!entry.isFinalResponse) continue;
    if (entry.durationMs === undefined && observedTurnStart !== undefined && entry.activity.createdAt >= observedTurnStart) {
      entry.durationMs = entry.activity.createdAt - observedTurnStart;
    }
    observedTurnStart = undefined;
  }
  return sortedEntries;
}

export function buildConversationFeed(
  entries: ConversationEntry[],
  options: { includeAnalysisInTrace?: boolean; workingDirectory?: string; foldMonitorReplies?: boolean } = {},
): ConversationFeedItem[] {
  const feed: ConversationFeedItem[] = [];
  let trace: Extract<ConversationFeedItem, { kind: "trace" }> | null = null;
  let finalResponse: ConversationEntry | null = null;
  for (const entry of entries) {
    if (isHiddenAgentActivity(entry.activity)) continue;
    if (finalResponse && activityCategory(entry.activity) === "edit") {
      const fileChanges = entry.files.length
        ? entry.files
        : entry.activity.files.map((path) => ({ path, added: 0, removed: 0 }));
      if (fileChanges.length || finalResponse.files.length) {
        (isSeparateEdit(entry.activity) ? addFileChanges : mergeFileChanges)(finalResponse.files, fileChanges, options.workingDirectory);
        finalResponse.activity.files = [...new Set([
          ...finalResponse.activity.files,
          ...entry.activity.files,
        ])];
        continue;
      }
    }
    finalResponse = null;
    if (
      isPresentableTraceActivity(entry.activity)
      || (options.includeAnalysisInTrace && entry.activity.kind === "analysis")
    ) {
      const previous = trace?.entries[trace.entries.length - 1];
      if (!trace || (previous && entry.activity.createdAt - previous.activity.createdAt > 180_000)) {
        trace = { kind: "trace", id: `trace:${entry.id}`, entries: [], files: [] };
        feed.push(trace);
      }
      trace.entries.push(entry);
      (isSeparateEdit(entry.activity) ? addFileChanges : mergeFileChanges)(trace.files, entry.files, options.workingDirectory);
      continue;
    }
    trace = null;
    const feedEntry = entry.isFinalResponse
      ? { ...entry, activity: { ...entry.activity, files: [...entry.activity.files] }, files: [...entry.files] }
      : entry;
    feed.push({ kind: "entry", id: feedEntry.id, entry: feedEntry });
    finalResponse = feedEntry.isFinalResponse ? feedEntry : null;
  }
  return options.foldMonitorReplies ? withMonitorReplies(feed) : feed;
}

/**
 * Each report of a monitor wakes the agent, which mostly just says what happened. That answer goes with the report; one
 * that came with work (tools, changed files) stays in the chat as any other.
 */
function withMonitorReplies(feed: ConversationFeedItem[]): ConversationFeedItem[] {
  const folded: ConversationFeedItem[] = [];
  for (let index = 0; index < feed.length; index += 1) {
    const item = feed[index];
    if (item.kind !== "entry" || item.entry.activity.kind !== MONITOR_EVENT_KIND) {
      folded.push(item);
      continue;
    }
    const replies: ConversationEntry[] = [];
    let next = index + 1;
    for (; next < feed.length; next += 1) {
      const reply = feed[next];
      if (reply.kind !== "entry" || reply.entry.activity.kind !== "message" || cliNotice(reply.entry.activity.detail, "en")) break;
      replies.push(reply.entry);
    }
    const worked = feed[next]?.kind === "trace" || replies.some((reply) => reply.files.length || reply.activity.files.length || reply.activity.attachments?.length);
    if (worked || !replies.length) {
      folded.push(item);
      continue;
    }
    folded.push({ ...item, entry: { ...item.entry, replies } });
    index = next - 1;
  }
  return folded;
}

/** The last report of each monitor, by feed item. */
export function latestMonitorEvents(feed: readonly ConversationTimelineItem[]): Set<string> {
  const latest = new Map<string, string>();
  for (const item of feed) {
    if (item.kind === "entry" && item.entry.activity.kind === MONITOR_EVENT_KIND) latest.set(monitorOf(item.entry.activity), item.id);
  }
  return new Set(latest.values());
}

/** Whether a monitor's report follows another of the same one, with nothing between them. */
export function continuesMonitor(previous: ConversationTimelineItem | undefined, item: ConversationTimelineItem): boolean {
  return previous?.kind === "entry" && item.kind === "entry"
    && previous.entry.activity.kind === MONITOR_EVENT_KIND && item.entry.activity.kind === MONITOR_EVENT_KIND
    && monitorOf(previous.entry.activity) === monitorOf(item.entry.activity);
}

/** Whether a subagent's message follows another of the same subagent, with nothing between them. */
export function continuesSubagent(previous: ConversationTimelineItem | undefined, item: ConversationTimelineItem): boolean {
  return previous?.kind === "entry" && item.kind === "entry"
    && previous.entry.activity.kind === SUBAGENT_MESSAGE_KIND && item.entry.activity.kind === SUBAGENT_MESSAGE_KIND
    && subagentOf(previous.entry.activity) === subagentOf(item.entry.activity);
}

export function fileChangesForFinalResponses(
  feed: ConversationFeedItem[],
  workingDirectory?: string,
): Map<string, FileChangeSummary[]> {
  const byResponse = new Map<string, FileChangeSummary[]>();
  let turnFiles: FileChangeSummary[] = [];
  for (const item of feed) {
    if (item.kind === "trace") {
      // Edits are added one by one; whatever else the trace reported is the same change seen again.
      const edits = item.entries.filter((entry) => isSeparateEdit(entry.activity));
      for (const entry of edits) addFileChanges(turnFiles, entry.files, workingDirectory);
      const others = item.entries.filter((entry) => !isSeparateEdit(entry.activity));
      for (const entry of others) mergeFileChanges(turnFiles, entry.files, workingDirectory);
      continue;
    }
    if (item.entry.activity.kind === "prompt") {
      turnFiles = [];
      continue;
    }
    mergeFileChanges(turnFiles, item.entry.files, workingDirectory);
    if (item.entry.isFinalResponse) {
      byResponse.set(item.entry.id, turnFiles);
      turnFiles = [];
    }
  }
  return byResponse;
}

function feedItemTimestamp(item: ConversationFeedItem): number {
  if (item.kind === "trace") {
    return item.entries[item.entries.length - 1]?.activity.createdAt ?? 0;
  }
  return item.entry.activity.createdAt;
}

function matchesHandoffSource(item: ConversationFeedItem, sourceResultId: string): boolean {
  if (item.kind !== "entry") return false;
  const { entry } = item;
  return (
    Boolean(entry.replies?.some((reply) => matchesHandoffSource({ kind: "entry", id: reply.id, entry: reply }, sourceResultId)))
    || entry.resultId === sourceResultId
    || entry.activity.id === sourceResultId
    || entry.id === `result:${sourceResultId}`
    || entry.id === `activity:${sourceResultId}`
  );
}

/**
 * Anchors outgoing chat handoffs at the exact point in the conversation where they happened
 * (immediately after their source response, or chronologically by `createdAt`) so later prompts
 * and replies always appear below them instead of pushing old handoffs to the bottom.
 */
export function interleaveChatHandoffs(
  feed: readonly ConversationFeedItem[],
  handoffs: readonly ChatHandoffRecord[],
): ConversationTimelineItem[] {
  if (!handoffs.length) return [...feed];
  const sortedHandoffs = [...handoffs].sort(
    (left, right) => left.createdAt - right.createdAt || left.id.localeCompare(right.id),
  );
  const leading: ChatHandoffRecord[] = [];
  const afterSlot = new Map<number, ChatHandoffRecord[]>();

  for (const handoff of sortedHandoffs) {
    let slot = -1;
    if (handoff.sourceResultId) {
      slot = feed.findLastIndex((item) => matchesHandoffSource(item, handoff.sourceResultId!));
    }
    if (slot < 0) {
      const anchorTime = handoff.createdAt;
      for (let index = 0; index < feed.length; index += 1) {
        if (feedItemTimestamp(feed[index]) <= anchorTime) {
          slot = index;
        }
      }
    }
    if (slot < 0) {
      leading.push(handoff);
    } else {
      const bucket = afterSlot.get(slot);
      if (bucket) bucket.push(handoff);
      else afterSlot.set(slot, [handoff]);
    }
  }

  const timeline: ConversationTimelineItem[] = [];
  for (const handoff of leading) {
    timeline.push({ kind: "handoff", id: `handoff:${handoff.id}`, handoff });
  }
  for (let index = 0; index < feed.length; index += 1) {
    timeline.push(feed[index]);
    const attached = afterSlot.get(index);
    if (attached) {
      for (const handoff of attached) {
        timeline.push({ kind: "handoff", id: `handoff:${handoff.id}`, handoff });
      }
    }
  }
  return timeline;
}
