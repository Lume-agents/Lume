<script lang="ts">
  import RemoteComputerBadge from "$lib/RemoteComputerBadge.svelte";
  import { onMount, tick, untrack } from "svelte";
  import { fade, fly, slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { sessionContextUsage } from "$lib/contextUsage";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import type { ComposerTriggers, InteractiveQuestion, PendingQuestion, PermissionAction, PromptAttachment, QuestionAnswer, SessionActivity, SessionResult } from "$lib/domain";
  import type { PromptAttachmentInput } from "$lib/domain";
  import type { ExternalWriterConflict, HubSession } from "$lib/hubProtocol";
  import type { Language } from "$lib/i18n";
  import ActivityTraceGroup from "$lib/ActivityTraceGroup.svelte";
  import StreamedMessage from "$lib/StreamedMessage.svelte";
  import { MAX_HOLD_MS } from "$lib/streamPacing";
  import { REMOTE_PROMPT_TITLE } from "$lib/remotePrompt";
  import { compactNoticeText, connectionNoticeText, interruptNoticeText, modelChangeNoticeText } from "$lib/interruptNotice";
  import ChatSeparatorNotice from "$lib/ChatSeparatorNotice.svelte";
import { controlsDiffer, isFastServiceTier, type ControlsSnapshot } from "$lib/agentControls";
  import ThinkingOrb from "$lib/ThinkingOrb.svelte";
  import SessionEnvironmentMenu from "$lib/SessionEnvironmentMenu.svelte";
  import { sessionShells } from "$lib/sessionShells";
  import { sessionEnvironments } from "$lib/sessionEnvironments";
  import ThreadAvatar from "$lib/ThreadAvatar.svelte";
  import SubagentPortals from "$lib/SubagentPortals.svelte";
  import WorkspaceWorkBookmarks from "$lib/WorkspaceWorkBookmarks.svelte";
  import CollapsibleUserMessage from "$lib/CollapsibleUserMessage.svelte";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import LumeMascot from "$lib/LumeMascot.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import McpAddDialog from "$lib/McpAddDialog.svelte";
  import McpPanelList from "$lib/McpPanelList.svelte";
  import { subscribeMcpChanged } from "$lib/mcpActions.svelte";
  import { mcpAgentCapabilities } from "$lib/mcpHelpers";
  import RollingNumber from "$lib/RollingNumber.svelte";
  import ChatUsageButton from "$lib/ChatUsageButton.svelte";
  import { promptJumpNeedsOlder, resolvePromptJump, type PromptJumpRequest } from "$lib/tokenUsage";
  import { NOTES_CHANGED_EVENT, noteMentionResults, noteTitleFrom, projectLabel } from "$lib/notes";
  import UsageBanner from "$lib/UsageBanner.svelte";
  import WorkspaceChatIcon from "$lib/WorkspaceChatIcon.svelte";
  import SendPlaneIcon from "$lib/SendPlaneIcon.svelte";
  import LumeSelect from "$lib/LumeSelect.svelte";
  import { parsePromptIntent, promptWithIntent, type PromptIntent } from "$lib/promptIntent";
  import QuestionAnswerCard from "$lib/QuestionAnswerCard.svelte";
  import ShellTerminalPanel from "$lib/ShellTerminalPanel.svelte";
  import UserCommandCard from "$lib/UserCommandCard.svelte";
  import { dismissShellRun, onShellRuns, runShellCommand, shellRunFor, type ShellRun } from "$lib/shellTerminals";
  import { isQuestionAnswerId } from "$lib/questionAnswers";
  import { agentSlashCommands, displayCommandPrefix, filterSlashCommands, findSlashCommand, loadAgentSlashCommands, normalizeCommandForCli, slashCommandQuery, slashCommandText, type AgentSlashCommand, type SlashCommand } from "$lib/slashCommands";
  import { caretOnEdgeLine, dedupePromptEntries, emptyPromptHistory, historyEntries, stepPromptHistory } from "$lib/promptHistory";
  import { chatMentionHandle, mentionAtCaret, normalizeFileTriggerForCli, noteMentionQuery, parentMention, type MentionQuery } from "$lib/promptMentions";
  import { defaultComposerTriggers, normalizeComposerTriggers } from "$lib/composerTriggers";
  import {
    MAX_CONTEXT_TOKEN_THRESHOLD,
    MIN_CONTEXT_TOKEN_THRESHOLD,
    clampCodexCompactPercent,
    defaultContextCompactionSettings,
    formatTokenThreshold,
    mirrorLegacyContextCompaction,
    normalizeContextCompaction,
    parseTokenThresholdK,
    shouldShowHeavyContextWarning,
    shouldTriggerAutoCompaction,
  } from "$lib/contextCompaction";
  import RichPromptEditor from "$lib/RichPromptEditor.svelte";
  import ComposerFeatureTip from "$lib/ComposerFeatureTip.svelte";
  import { markComposerTipSeen, readSeenComposerTips, type ComposerFeatureTipKind } from "$lib/composerFeatureTips";
  import {
    extractFilePaths,
    extractMentionedChats,
    type InlineChatChip,
    type InlinePromptChip,
    type KnownMessageChat,
  } from "$lib/richPromptModel";
  import type { ContextCompactionSettings, SessionNote } from "$lib/domain";
  import { attachedNoteMimeType } from "$lib/chatAttachments";
  import { linkAtIndex, splitLinks } from "$lib/links";
  import { claudeEffortForModel, claudeEffortValues, claudeModelOptions } from "$lib/claudeModels";
  import { permissionChoices, permissionDescription, permissionLabel, permissionTone, planChoiceLabel, PLAN_PERMISSION_KIND } from "$lib/sessionPermissions";
  import { requiresCodexCliTakeover } from "$lib/sessionCapabilities";
  import AgentConnectionDialog from "$lib/AgentConnectionDialog.svelte";
  import { agentConnectionMessage, type ConnectableAgent } from "$lib/agentConnection";
  import SessionRepositoryBadge from "$lib/SessionRepositoryBadge.svelte";
  import SystemBannerStack, { type SystemBannerItem } from "$lib/SystemBannerStack.svelte";
  import WorkflowChatStrip from "$lib/WorkflowChatStrip.svelte";
  import type { WorkflowPresence, WorkflowStripAction } from "$lib/workflowPresence";
  import FileTypeIcon from "$lib/FileTypeIcon.svelte";
  import { renderFileTypeIconHtml } from "$lib/fileTypeIcons";
  import ResponseAttachments from "$lib/ResponseAttachments.svelte";
  import AttachmentImage from "$lib/AttachmentImage.svelte";
  import { displayText } from "$lib/i18n";
  import { displayFileChangePath, summarizeFileChanges } from "$lib/fileChanges";
  import { activityThinkingLabel, activityThinkingState, formatAgentDuration, isGenericAnalysisPlaceholder } from "$lib/activityPresentation";
  import { collectAgentAlerts } from "$lib/agentAlerts";
  import { hasUsageAlertDismissal, usageAlertDismissals } from "$lib/usageAlertDismissals";
  import { renderWorkspaceMarkdownWithFileBadges } from "$lib/workspaceFileReferences.js";
  import { parentWaitingForSubagents, subagentsForSession } from "$lib/workspaceAgents";
  import { BoundedRenderCache } from "$lib/boundedRenderCache";
  import { buildConversationEntries, buildConversationFeed, fileChangesForFinalResponses, interleaveChatHandoffs, isCompactCommand } from "$lib/sessionConversation";
  import ChatHandoffCard from "$lib/ChatHandoffCard.svelte";
  import { cleanPromptTransport, stripLumeHandoffTags } from "$lib/chatAttachments";
  import {
    clipboardHasFile,
    clipboardHasImage,
    clipboardMayContainImage,
    collectClipboardFiles,
    collectClipboardImages,
    createImagePreview,
    isImageAttachmentFile,
    isImageAttachmentPath,
    prepareClipboardFile,
    prepareClipboardImage,
  } from "$lib/imageAttachments";
  import { getGitHubReference, openGitHub, type GitHubReference } from "$lib/repositories";
  import { renderSafeMarkdown } from "$lib/markdown.js";
  import {
    compactSession,
    focusRemoteSession,
    launchAgentSession,
    listSessionMcpServers,
    type McpServer,
    getClaudeSessionModelSettings,
    getSessionFastMode,
    getSessionCollaborationMode,
    getSessionModelSettings,
    listSessionSlashCommands,
    forkSessionFromMessage,
    interruptPrompt,
    loadWorkspaceConversationPage,
    answerQuestion,
    decidePermission,
    getSessionPermissionMode,
    setSessionPermissionMode,
    loadWorkspacePromptIndexPage,
    openSessionSource,
    searchSessionPaths,
    openSessionFile,
    readLocalImageDataUrl,
    setNativeFileDialogActive,
    setClaudeSessionModelSettings,
    setSessionCollaborationMode,
    setSessionFastMode,
    setSessionModelSettings,
    setSessionAgentMode,
    steerQueuedPrompt,
    submitPrompt,
    saveSessionNote,
    listNotes,
    prepareAttachedNotes,
    prepareChatMentions,
    sendChatHandoff,
    confirmChatHandoff,
    dismissChatHandoff,
    listChatHandoffs,
    onChatHandoffsChanged,
    takeControlSession,
    type ChatHandoffRecord,
    type PermissionSettings,
    type CodexModelOption,
    type CodexThreadModelSettings,
    type CollaborationMode,
    type PathMention,
    type WorkspacePromptIndexEntry,
  } from "$lib/lume";

  let {
    session,
    externalWriterConflict = null,
    language = "en",
    closable = false,
    focused = false,
    maximized = false,
    streamMessages = true,
    visible = true,
    onClose,
    onFocus,
    onOpenReview,
    onOpenRepository,
    onFork,
    onNewConversation,
    onContextMenu,
    onToggleMaximize,
    onDismissExternalWriterConflict,
    onResolveExternalWriterConflict,
    header = true,
    workflow = null,
    onWorkflowAction,
    onOpenWorkflow,
    promptJump = null,
    availableSessions = [],
    composerTriggers = defaultComposerTriggers,
    contextCompaction = defaultContextCompactionSettings,
    onUpdateContextCompaction,
    draggingSessionId = null,
    onComposerDragOver,
    onDropSessionMention,
    onOpenSession,
    onOpenSessionAlongside,
    onSaveHandoffWorkflow,
  } = $props<{
    session: HubSession;
    externalWriterConflict?: ExternalWriterConflict | null;
    language?: Language;
    closable?: boolean;
    focused?: boolean;
    maximized?: boolean;
    streamMessages?: boolean;
    visible?: boolean;
    onClose?: () => void;
    onFocus?: () => void;
    onOpenReview?: (path: string) => void;
    onOpenRepository?: () => void;
    onFork?: (threadId: string) => void | Promise<void>;
    onNewConversation?: () => void | Promise<void>;
    onContextMenu?: (x: number, y: number) => void;
    onToggleMaximize?: () => void;
    onDismissExternalWriterConflict?: (conflict: ExternalWriterConflict) => void;
    onResolveExternalWriterConflict?: (action: "keep_lume" | "open_branch") => void | Promise<void>;
    /** False where the window already shows the session's name and controls (a terminal). */
    header?: boolean;
    /** The step this chat plays in a workflow whose run is active. */
    workflow?: WorkflowPresence | null;
    onWorkflowAction?: (presence: WorkflowPresence, action: WorkflowStripAction) => Promise<unknown>;
    onOpenWorkflow?: (workflowId: string) => void;
    /** Scrolls to a prompt when its session id is this chat's; a new nonce asks again. */
    promptJump?: PromptJumpRequest | null;
    /** Other sessions in the workspace that can be mentioned with `@` or dragged into the composer. */
    availableSessions?: HubSession[];
    /** Configurable triggers for chats (`@`), files (`#`), and commands (`/`). */
    composerTriggers?: ComposerTriggers;
    /** Token and percentage thresholds for context warnings and auto-compaction. */
    contextCompaction?: ContextCompactionSettings;
    onUpdateContextCompaction?: (next: ContextCompactionSettings) => void | Promise<void>;
    /** Currently dragged sidebar session id, when dragging a chat across the workspace. */
    draggingSessionId?: string | null;
    onComposerDragOver?: (active: boolean) => void;
    onDropSessionMention?: () => void;
    onOpenSession?: (sessionId: string) => void;
    onOpenSessionAlongside?: (sessionId: string) => void;
    onSaveHandoffWorkflow?: (sourceSessionId: string, targetSessionId: string) => void | Promise<void>;
  }>();

  const triggers = $derived(normalizeComposerTriggers(composerTriggers));

  const subagents = $derived(subagentsForSession(session));
  const hasEnvironments = $derived($sessionEnvironments.environments.some((environment) => environment.sessionId === session.id));
  const waitingForSubagents = $derived(parentWaitingForSubagents(session, subagents));
  const presentedStatus = $derived(waitingForSubagents
    ? (language === "pt-BR" ? "Aguardando subagentes" : "Waiting for subagents")
    : displayText(language, session.statusLabel));

  type ResponseSource = {
    id: string;
    kind: "web" | "file" | "search";
    label: string;
    detail: string;
    href?: string;
  };

  type OutgoingPrompt = {
    id: number;
    text: string;
    createdAt: number;
    knownPromptIds: string[];
    flightComplete: boolean;
    accepted: boolean;
  };

  const markdownCache = new BoundedRenderCache(64, 5 * 1024 * 1024);
  const paneOpenedAt = Date.now();
  let prompt = $state("");
  let promptInput = $state<RichPromptEditor | null>(null);
  let seenFeatureTips = $state<Set<ComposerFeatureTipKind>>(readSeenComposerTips());
  let floatingFeatureTip = $state<ComposerFeatureTipKind | null>(null);
  let slashCommandIndex = $state(0);
  let slashMenuDismissed = $state(false);
  let slashCommandMenu = $state<HTMLDivElement | null>(null);
  let permissionBusy = $state(false);
  let permissionAction = $state<PermissionAction | null>(null);
  let sessionPermission = $state<PermissionSettings | null>(null);
  let permissionMenuOpen = $state(false);
  let permissionMenuLoading = $state(false);
  let permissionMenuSaving = $state(false);
  let permissionMenuRoot = $state<HTMLDivElement | null>(null);
  let loadedPermissionSessionId = "";
  const pendingPermission = $derived(session.pendingPermission ?? null);
  let questionSelections = $state<Record<string, string>>({});
  let questionSending = $state(false);
  const pendingQuestion = $derived<PendingQuestion | null>(session.pendingQuestion ?? null);
  // A new question starts without the previous one's choices.
  $effect(() => {
    void pendingQuestion?.id;
    questionSelections = {};
  });
  let promptHistory = $state(emptyPromptHistory());
  let promptHistoryLoaded = false;
  let promptHistoryHasMore = $state(false);
  let activeMention = $state<MentionQuery | null>(null);

  const promptHasLinks = $derived(splitLinks(prompt).some((segment) => Boolean(segment.href)));
  let mentionResults = $state<PathMention[]>([]);
  let mentionIndex = $state(0);
  let mentionMenu = $state<HTMLDivElement | null>(null);
  let mentionRequest = 0;
  let sending = $state(false);
  let promptIntent = $state<PromptIntent | null>(null);
  let connectionRequired = $state<string | null>(null);
  let dismissedConnectionError = $state("");
  let outgoingPrompts = $state<OutgoingPrompt[]>([]);
  let outgoingSequence = 0;
  const outgoingFlights = new Map<number, { animation: Animation; element: HTMLElement }>();
  let planeLaunching = $state(false);
  let planeLaunchId = $state(0);
  let planeLaunchTimer: number | null = null;
  let takingControl = $state(false);
  let takeoverConfirm = $state(false);
  let takeoverIntent = $state<"prompt" | "settings">("prompt");
  let takeoverAcceptButton = $state<HTMLButtonElement | null>(null);
  let writerConflictBusy = $state<"keep_lume" | "open_branch" | null>(null);
  let writerConflictError = $state("");
  let writerConflictPrimaryButton = $state<HTMLButtonElement | null>(null);
  let sendError = $state("");
  // `!command`: the chat's terminal, kept outside the pane so it survives switching chats.
  let shellRun = $state<ShellRun | undefined>(undefined);
  let shellStarting = $state(false);
  $effect(() => {
    const sessionId = session.id;
    shellRun = shellRunFor(sessionId);
    return onShellRuns((run) => {
      if (run.sessionId === sessionId) shellRun = shellRunFor(sessionId);
    });
  });
  let promptAttachments = $state<PromptAttachmentInput[]>([]);
  // Notes sent with the next prompt (redacted, after it), and the ones an `@note:` search found.
  let attachedNotes = $state<SessionNote[]>([]);
  let noteResults = $state<SessionNote[]>([]);
  let mentionedChats = $state<InlineChatChip[]>([]);
  let selectedFileMentions = $state<string[]>([]);
  let composerDropActive = $state(false);
  let chatHandoffs = $state<ChatHandoffRecord[]>([]);
  let handoffActionBusy = $state<string | null>(null);

  const sessionPool = $derived<HubSession[]>(availableSessions);

  const knownInlineChats = $derived<Omit<InlineChatChip, "id">[]>(
    sessionPool
      .filter((candidate) => candidate.id !== session.id)
      .map((candidate) => {
        const name = candidate.sessionName?.trim() || candidate.project || candidate.agentLabel;
        return {
          kind: "chat",
          sessionId: candidate.id,
          name,
          seed: candidate.nativeSessionId || candidate.sessionName || candidate.id,
          handle: chatMentionHandle(name),
          agent: candidate.agent,
          mode: "auto",
        };
      }),
  );

  const knownMessageChats = $derived<KnownMessageChat[]>(
    sessionPool.map((candidate) => {
      const name = candidate.sessionName?.trim() || candidate.project || candidate.agentLabel;
      return {
        sessionId: candidate.id,
        name,
        handle: chatMentionHandle(name),
        seed: candidate.nativeSessionId || candidate.sessionName || candidate.id,
      };
    }),
  );

  function dismissFeatureTip(kind: ComposerFeatureTipKind) {
    seenFeatureTips = markComposerTipSeen(kind);
    if (floatingFeatureTip === kind) floatingFeatureTip = null;
  }

  function handleInlineChipsChange(chips: InlinePromptChip[]) {
    mentionedChats = extractMentionedChats(chips);
    selectedFileMentions = extractFilePaths(chips);
  }

  const chatMentionResults = $derived.by(() => {
    if (!activeMention || activeMention.kind !== "chat" || noteMentionQuery(activeMention) !== null) return [];
    const needle = activeMention.query.trim().toLowerCase();
    return sessionPool
      .filter((candidate) => candidate.id !== session.id)
      .map((candidate) => {
        const name = candidate.sessionName?.trim() || candidate.project || candidate.agentLabel;
        const handle = chatMentionHandle(name);
        const seed = candidate.nativeSessionId || candidate.sessionName || candidate.id;
        const haystack = `${name} ${handle} ${candidate.project} ${candidate.agentLabel}`.toLowerCase();
        const score = !needle
          ? 2
          : handle.toLowerCase().startsWith(needle) || name.toLowerCase().startsWith(needle)
            ? 3
            : haystack.includes(needle)
              ? 1
              : 0;
        return { candidate, name, handle, seed, score };
      })
      .filter((entry) => entry.score > 0)
      .sort((left, right) => right.score - left.score || right.candidate.updatedAt - left.candidate.updatedAt)
      .slice(0, 12);
  });

  const directMentionTargets = $derived(mentionedChats.filter((chat) => chat.mode === "direct"));
  const outgoingChatHandoffs = $derived(
    chatHandoffs.filter((handoff) => handoff.sourceSessionId === session.id && handoff.status !== "dismissed"),
  );

  $effect(() => {
    const currentId = session.id;
    let disposed = false;
    void listChatHandoffs(currentId)
      .then((records) => {
        if (!disposed && session.id === currentId) chatHandoffs = records;
      })
      .catch(() => undefined);
    let stop: (() => void) | undefined;
    void onChatHandoffsChanged((record) => {
      if (disposed) return;
      if (record.sourceSessionId !== currentId && record.targetSessionId !== currentId) return;
      const existing = chatHandoffs.some((item) => item.id === record.id);
      chatHandoffs = existing
        ? chatHandoffs.map((item) => (item.id === record.id ? record : item))
        : [...chatHandoffs, record];
    })
      .then((unlisten) => {
        if (disposed) unlisten();
        else stop = unlisten;
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      stop?.();
    };
  });

  $effect(() => {
    if (!draggingSessionId && composerDropActive) {
      composerDropActive = false;
      onComposerDragOver?.(false);
    }
  });
  let paneElement = $state<HTMLElement | null>(null);
  let conversationElement = $state<HTMLDivElement | null>(null);
  let conversationContentElement = $state<HTMLDivElement | null>(null);
  let composerElement = $state<HTMLFormElement | null>(null);

  // A GitHub pull request or issue mentioned in the chat, shown without leaving Lume.
  let ghRefOpen = $state(false);
  let ghRef = $state<GitHubReference | null>(null);
  let ghRefLoading = $state(false);
  let ghRefLink = $state("");
  let ghRefRequest = 0;
  async function showGitHubReference(owner: string, repo: string, number: number, link: string, refresh = false) {
    const request = ++ghRefRequest;
    ghRefOpen = true;
    ghRefLoading = true;
    ghRefLink = link;
    if (!refresh) ghRef = null;
    try {
      const reference = await getGitHubReference(owner, repo, number, refresh);
      if (request === ghRefRequest) ghRef = reference;
    } catch (error) {
      if (request === ghRefRequest) ghRef = { state: String(error).replace(/^Error:\s*/, "") };
    } finally {
      if (request === ghRefRequest) ghRefLoading = false;
    }
  }
  function closeGitHubReference() { ghRefOpen = false; ghRefRequest++; }
  function ghReferenceError(state: string) {
    return ({
      not_found: tr("This item was not found, or your account cannot see it.", "Este item não foi encontrado, ou sua conta não pode vê-lo."),
      auth_required: tr("Sign in with the GitHub CLI to preview private items.", "Entre com o GitHub CLI para ver itens privados."),
      cli_missing: tr("Install the GitHub CLI to preview items here.", "Instale o GitHub CLI para ver itens aqui."),
      access_limited: tr("GitHub did not allow this request. Try again later.", "O GitHub não permitiu esta consulta. Tente de novo mais tarde."),
    } as Record<string, string>)[state] ?? tr("Could not read this item.", "Não foi possível ler este item.");
  }
  function ghStatusLabel(reference: GitHubReference) {
    if (reference.draft && reference.status === "open") return tr("Draft", "Rascunho");
    return ({ open: tr("Open", "Aberto"), closed: tr("Closed", "Fechado"), merged: tr("Merged", "Mesclado") } as Record<string, string>)[reference.status ?? ""] ?? "";
  }

  // /mcp: the agent's MCP servers and what they offer.
  let mcpOpen = $state(false);
  let mcpAddOpen = $state(false);
  let mcpServers = $state<McpServer[]>([]);
  let mcpLoading = $state(false);
  let mcpRequest = 0;
  const mcpCaps = $derived(mcpAgentCapabilities(session.agent));
  async function loadMcpPanel() {
    const request = ++mcpRequest;
    const id = session.id;
    mcpLoading = true;
    try {
      const configured = await listSessionMcpServers(id, false);
      if (request !== mcpRequest) return;
      mcpServers = configured;
      const live = await listSessionMcpServers(id, true);
      if (request === mcpRequest) mcpServers = live;
    } catch (error) {
      if (request === mcpRequest) sendError = error instanceof Error ? error.message : String(error);
    } finally {
      if (request === mcpRequest) mcpLoading = false;
    }
  }
  function openMcpPanel() {
    mcpOpen = true;
    void loadMcpPanel();
  }
  $effect(() => { session.id; untrack(() => { mcpOpen = false; mcpAddOpen = false; mcpServers = []; mcpRequest++; }); });
  $effect(() => {
    if (!mcpOpen) return;
    return subscribeMcpChanged(() => {
      void loadMcpPanel();
    });
  });

  // Ctrl/Cmd+F: find text inside this conversation.
  let findOpen = $state(false);
  let findQuery = $state("");
  let findInput = $state<HTMLInputElement | null>(null);
  let findRanges: Range[] = [];
  let findCount = $state(0);
  let findIndex = $state(0);
  let findTimer: ReturnType<typeof setTimeout> | undefined;
  const findLimit = 500;

  function clearFindHighlights() {
    try { CSS.highlights?.delete("lume-find"); CSS.highlights?.delete("lume-find-current"); } catch { /* No highlight API: the current match is selected instead. */ }
  }
  function collectFindMatches() {
    findRanges = [];
    const needle = findQuery.trim().toLowerCase();
    if (!needle || !conversationContentElement) { findCount = 0; findIndex = 0; clearFindHighlights(); return; }
    const walker = document.createTreeWalker(conversationContentElement, NodeFilter.SHOW_TEXT, {
      acceptNode: (node) => node.parentElement?.closest("script, style, [aria-hidden='true']") ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
    });
    for (let node = walker.nextNode(); node && findRanges.length < findLimit; node = walker.nextNode()) {
      const text = (node.nodeValue ?? "").toLowerCase();
      for (let at = text.indexOf(needle); at >= 0 && findRanges.length < findLimit; at = text.indexOf(needle, at + needle.length)) {
        const range = document.createRange();
        range.setStart(node, at);
        range.setEnd(node, at + needle.length);
        findRanges.push(range);
      }
    }
    findCount = findRanges.length;
    findIndex = Math.min(findIndex, Math.max(0, findCount - 1));
    showFindMatch(false);
  }
  function showFindMatch(scroll = true) {
    clearFindHighlights();
    const current = findRanges[findIndex];
    if (!current) return;
    try {
      if (CSS.highlights && typeof Highlight !== "undefined") {
        CSS.highlights.set("lume-find", new Highlight(...findRanges));
        CSS.highlights.set("lume-find-current", new Highlight(current));
      } else {
        const selection = window.getSelection();
        selection?.removeAllRanges();
        selection?.addRange(current);
      }
    } catch { /* Highlighting is a nicety; scrolling to the match still works. */ }
    if (scroll) current.startContainer.parentElement?.scrollIntoView({ block: "center", behavior: "smooth" });
  }
  function stepFind(direction: 1 | -1) {
    if (!findCount) return;
    findIndex = (findIndex + direction + findCount) % findCount;
    showFindMatch();
  }
  async function openFind() {
    findOpen = true;
    const selected = window.getSelection()?.toString().trim();
    if (selected && selected.length < 120 && !selected.includes("\n")) findQuery = selected;
    await tick();
    findInput?.focus();
    findInput?.select();
    collectFindMatches();
  }
  function closeFind() {
    findOpen = false;
    findRanges = [];
    findCount = 0;
    clearFindHighlights();
    promptInput?.focus();
  }
  function onFindInput() {
    findIndex = 0;
    clearTimeout(findTimer);
    findTimer = setTimeout(() => { collectFindMatches(); showFindMatch(); }, 120);
  }
  function onFindKeydown(event: KeyboardEvent) {
    if (event.key === "Enter") { event.preventDefault(); stepFind(event.shiftKey ? -1 : 1); }
    else if (event.key === "Escape") { event.preventDefault(); event.stopPropagation(); closeFind(); }
  }
  function handleFindShortcut(event: KeyboardEvent) {
    if (!(event.ctrlKey || event.metaKey) || event.altKey || event.key.toLowerCase() !== "f") return;
    if (!visible || document.querySelector(".workflow-board:not([hidden])")) return;
    const pane = conversationElement?.closest(".session-pane");
    if (!pane || !(focused || pane.contains(document.activeElement))) return;
    event.preventDefault();
    void openFind();
  }
  $effect(() => {
    window.addEventListener("keydown", handleFindShortcut);
    return () => { window.removeEventListener("keydown", handleFindShortcut); clearTimeout(findTimer); clearFindHighlights(); };
  });
  $effect(() => { session.id; untrack(() => { if (findOpen) closeFind(); }); });
  let composerHeight = $state(0);
  let introDismissed = $state(false);
  let composerTransition = $state<"idle" | "out" | "in">("idle");
  let controlsRoot = $state<HTMLDivElement | null>(null);
  let controlsOpen = $state(false);
  let alertsRoot = $state<HTMLDivElement | null>(null);
  let alertMenuOpen = $state(false);
  let dismissedAgentAlertIds = $state<string[]>([]);
  const textZoomMin = 0.8;
  const textZoomMax = 1.8;
  let textZoom = $state(1);
  let controlsLoading = $state(false);
  let controlsSaving = $state(false);
  let controlsError = $state("");
  let collaborationMode = $state<CollaborationMode>("default");
  let fastMode = $state(false);
  let fastSaving = $state(false);
  let modeSaving = $state(false);
  let modelSettings = $state<CodexThreadModelSettings | null>(null);
  let selectedModel = $state("");
  let selectedEffort = $state("");
  let claudeModel = $state("");
  let claudeEffort = $state("");
  let claudeModels = $state<CodexModelOption[]>([]);
  let interrupting = $state(false);
  let steeringQueued = $state(false);
  let followingTail = $state(true);
  let activeSessionId: string | null = null;
  let expandedFileSummaries = $state<string[]>([]);
  let userScrolledAway = false;
  let reattachOnScroll = false;
  let touchStartY = 0;
  let draggingScrollbar = false;
  let olderActivities = $state<SessionActivity[]>([]);
  let olderCursor = $state<{ createdAt: number; id: string } | null>(null);
  let historyHasMore = $state<boolean | null>(null);
  let historyLoading = $state(false);
  let historyError = $state("");
  let visibleFeedLimit = $state(120);
  let promptIndexOpen = $state(false);
  let indexedPrompts = $state<WorkspacePromptIndexEntry[]>([]);
  let promptIndexCursor = $state<{ createdAt: number; id: string } | null>(null);
  let promptIndexInitialized = $state(false);
  let promptIndexHasMore = $state(false);
  let promptIndexLoading = $state(false);
  let promptIndexError = $state("");
  let promptSearchQuery = $state("");
  let promptSearchResults = $state<WorkspacePromptIndexEntry[]>([]);
  let promptSearchCursor = $state<{ createdAt: number; id: string } | null>(null);
  let promptSearchHasMore = $state(false);
  let promptSearchLoading = $state(false);
  let promptSearchInputElement = $state<HTMLInputElement | null>(null);
  let promptSearchTimer: number | null = null;
  let promptSearchGeneration = 0;
  let jumpingToPromptId = $state<string | null>(null);
  let activePromptId = $state<string | null>(null);
  const conversationActivities = $derived.by<SessionActivity[]>(() => {
    if (!olderActivities.length) return session.activities;
    const byId = new Map(olderActivities.map((activity) => [activity.id, activity]));
    for (const activity of session.activities) byId.set(activity.id, activity);
    return [...byId.values()].sort((left, right) => left.createdAt - right.createdAt);
  });
  const chatActivities = $derived(conversationActivities.filter((activity: SessionActivity) =>
    activity.kind !== "warning"
    &&
    !/^functions\s*[·:]\s*(?:create_goal|get_goal|update_goal)$/i.test(activity.title.trim())
    && !isGenericAnalysisPlaceholder(activity)
  ));
  // The session often runs in a subfolder (src-tauri) of the project it edits, so its parent counts as the project too.
  const projectRoots = $derived.by(() => {
    const directory = session.workingDirectory?.replace(/[\\/]+$/, "");
    return directory ? [directory, directory.replace(/[\\/][^\\/]*$/, "")] : [];
  });
  const entries = $derived.by(() => buildConversationEntries(
    session,
    chatActivities,
    (activity) => summarizeFileChanges(
      activity.detail ?? "",
      activityReportedFiles(activity),
      session.workingDirectory,
    ),
  ));
  const outgoingMatches = $derived.by(() => {
    const matches = new Map<number, string>();
    const usedPromptIds = new Set<string>();
    const promptEntries = entries.filter((entry) => entry.activity.kind === "prompt");
    for (const outgoing of outgoingPrompts) {
      const match = promptEntries.find((entry) =>
        !usedPromptIds.has(entry.activity.id)
        && !outgoing.knownPromptIds.includes(entry.activity.id)
        && cleanPromptTransport(entry.activity.detail) === outgoing.text
      );
      if (match) {
        matches.set(outgoing.id, match.activity.id);
        usedPromptIds.add(match.activity.id);
      }
    }
    return matches;
  });
  $effect(() => {
    const matchedIds = outgoingPrompts
      .filter((outgoing) => outgoing.flightComplete && outgoingMatches.has(outgoing.id)
        && (outgoing.accepted || session.source === "web"))
      .map((outgoing) => outgoing.id);
    if (!matchedIds.length) return;
    queueMicrotask(() => {
      outgoingPrompts = outgoingPrompts.filter((outgoing) => !matchedIds.includes(outgoing.id));
    });
  });
  const feed = $derived(buildConversationFeed(entries, { includeAnalysisInTrace: true, workingDirectory: session.workingDirectory }));
  const filesByFinalResponse = $derived(fileChangesForFinalResponses(feed, session.workingDirectory));
  const timeline = $derived(interleaveChatHandoffs(feed, outgoingChatHandoffs));
  const hasConversationMessage = $derived(entries.some((entry) =>
    entry.activity.kind === "prompt" || entry.activity.kind === "message"
  ));
  const hiddenCount = $derived(Math.max(0, timeline.length - visibleFeedLimit));
  const visibleFeed = $derived(hiddenCount ? timeline.slice(-visibleFeedLimit) : timeline);
  // Only the newest agent message is written out; older ones in a burst just appear.
  const newestMessageEntryId = $derived(
    visibleFeed.findLast((item) => item.kind === "entry" && item.entry.activity.kind === "message")
      ?.id ?? null,
  );
  // What follows a message that is still being written waits for it to finish, but never
  // for long: after MAX_HOLD_MS the message is shown whole and the chat moves on.
  let writingFeedItemId = $state<string | null>(null);
  let holdTimer: number | null = null;
  const finishedWritingIds = new Set<string>();
  // A message already written out is not written again when the same text comes back under another id
  // (the agent's copy of a reply replacing the one Lume recorded, a history page read again).
  const writtenTexts = new Set<string>();
  const startedWriting = new Set<string>();
  const writtenKey = (text: string) => text.replace(/\s+/g, " ").trim();
  function messageWriting(feedItemId: string, active: boolean, text = "") {
    if (!active) {
      // Only a message that really started writing counts: the component also reports "not writing" as it mounts.
      if (text && startedWriting.delete(feedItemId)) writtenTexts.add(writtenKey(text));
      // Another message mounting must not cancel this one's hold.
      if (writingFeedItemId !== feedItemId) return;
      writingFeedItemId = null;
      if (holdTimer !== null) window.clearTimeout(holdTimer);
      holdTimer = null;
      return;
    }
    startedWriting.add(feedItemId);
    if (finishedWritingIds.has(feedItemId)) return;
    writingFeedItemId = feedItemId;
    if (holdTimer !== null) window.clearTimeout(holdTimer);
    holdTimer = window.setTimeout(() => {
      finishedWritingIds.add(feedItemId);
      if (writingFeedItemId === feedItemId) writingFeedItemId = null;
      holdTimer = null;
    }, MAX_HOLD_MS);
  }
  const displayedFeed = $derived.by(() => {
    if (!writingFeedItemId) return visibleFeed;
    const index = visibleFeed.findIndex((item) => item.id === writingFeedItemId);
    return index < 0 ? visibleFeed : visibleFeed.slice(0, index + 1);
  });
  const promptIndexItems = $derived.by(() => {
    const byId = new Map(indexedPrompts.map((item) => [item.id, item]));
    for (const entry of entries) {
      if (entry.activity.kind !== "prompt") continue;
      byId.set(entry.activity.id, {
        id: entry.activity.id,
        createdAt: entry.activity.createdAt,
        detail: entry.activity.detail ?? "",
      });
    }
    return dedupePromptEntries([...byId.values()].sort((left, right) =>
      right.createdAt - left.createdAt || right.id.localeCompare(left.id)
    ));
  });
  const normalizedPromptSearch = $derived(promptSearchQuery.trim());
  const visiblePromptIndexItems = $derived.by(() => {
    if (!normalizedPromptSearch) return promptIndexItems;
    const query = normalizedPromptSearch.toLocaleLowerCase(language);
    const byId = new Map(promptSearchResults.map((item) => [item.id, item]));
    for (const item of promptIndexItems) {
      if (cleanPromptTransport(item.detail).toLocaleLowerCase(language).includes(query)) {
        byId.set(item.id, item);
      }
    }
    return dedupePromptEntries([...byId.values()].sort((left, right) =>
      right.createdAt - left.createdAt || right.id.localeCompare(left.id)
    ));
  });
  const canLoadEarlier = $derived(Boolean(
    hiddenCount > 0 || (historyHasMore ?? (session.nativeSessionId && session.activities.length >= 60))
  ));
  const activeTraceId = $derived.by(() => {
    // Waiting on subagents keeps the trace open: it ends with the turn, not each time a subagent reports.
    if (!["running", "permission_required"].includes(session.status)) return null;
    const traceIndex = feed.findLastIndex((item) => item.kind === "trace");
    const promptIndex = feed.findLastIndex((item) =>
      item.kind === "entry" && item.entry.activity.kind === "prompt"
    );
    return traceIndex >= promptIndex && traceIndex >= 0 ? feed[traceIndex].id : null;
  });
  const activeThinkingState = $derived.by(() => {
    const activity = chatActivities.findLast((item) => item.kind !== "subagent");
    return activity ? activityThinkingState(activity) : "breathing";
  });
  const promptIsRunning = $derived(session.status === "running");
  let nativeCompacting = $state(false);
  let compactStarting = $state(false);
  // Native compaction has no /compact prompt in the conversation.
  const compacting = $derived(nativeCompacting || (promptIsRunning && isCompactCommand(chatActivities.findLast((activity) => activity.kind === "prompt")?.detail)));
  const activePromptStartedAt = $derived.by(() => {
    const latestResultAt = session.results.reduce((latest: number, result: SessionResult) => Math.max(latest, result.createdAt), 0);
    const latestFinalAt = entries.reduce((latest, entry) => entry.isFinalResponse ? Math.max(latest, entry.activity.createdAt) : latest, latestResultAt);
    return chatActivities.findLast((activity) => activity.kind === "prompt" && activity.createdAt > latestFinalAt)?.createdAt ?? null;
  });
  const freshChat = $derived(!hasConversationMessage && timeline.length === 0 && !canLoadEarlier && !promptIsRunning && !introDismissed);
  const composerInIntroPosition = $derived(freshChat || composerTransition === "out");
  const canQueue = $derived(session.capabilities.promptDeliveries.includes("queue"));
  // While the agent works, Enter either queues the message for after it or steers the running task with it.
  let runningDelivery = $state<"queue" | "steer">("queue");
  let queueExpanded = $state(false);
  const canSteerNew = $derived(session.capabilities.promptDeliveries.includes("steer"));
  const steering = $derived(runningDelivery === "steer" && canSteerNew);
  const canCompose = $derived(Boolean(
    session.capabilities.canPrompt || session.capabilities.canTakeControl
  ));
  const canAttach = $derived(Boolean(canCompose && session.capabilities.canAttachImages));

  // The "+" menu: attach a file, compact the context, MCP servers (plugins to come).
  let plusMenuOpen = $state(false);
  let plusMenuElement = $state<HTMLElement | null>(null);
  const supportsMcp = $derived(["codex", "claude_code", "opencode", "antigravity"].includes(session.agent) && session.source !== "web");
  let localCompactionOverride = $state<ContextCompactionSettings | null>(null);
  const compaction = $derived(normalizeContextCompaction(onUpdateContextCompaction ? contextCompaction : (localCompactionOverride ?? contextCompaction)));
  function updateCompaction(partial: Partial<ContextCompactionSettings>) {
    const next = normalizeContextCompaction({ ...compaction, ...partial });
    mirrorLegacyContextCompaction(next, typeof localStorage !== "undefined" ? localStorage : null);
    if (onUpdateContextCompaction) {
      void onUpdateContextCompaction(next);
    } else {
      localCompactionOverride = next;
    }
  }
  const contextUsage = $derived(sessionContextUsage(session, compaction.warningTokens));
  const contextTokens = $derived(contextUsage?.tokens ?? 0);
  const contextWindow = $derived(contextUsage?.window ?? 0);
  const contextPercent = $derived(contextUsage?.percent ?? 0);
  const contextLevel = $derived(contextUsage?.level ?? "ok");
  function compactTokens(value: number) {
    return value >= 1_000_000 ? `${(value / 1_000_000).toFixed(1)}M` : value >= 1_000 ? `${Math.round(value / 1_000)}k` : String(value);
  }
  // Every request re-reads the whole context, so a long chat costs more with each message.
  let heavyDismissed = $state<Record<string, number>>({});
  // Antigravity compacts through `/compact` only when Lume drives it over `agy acp`.
  const antigravityCompacts = $derived(session.agent === "antigravity" && session.controlOrigin === "lume" && session.source === "desktop");
  const compactsHeavyChats = $derived(session.agent === "claude_code" || antigravityCompacts);
  const warnsHeavyChats = $derived(compactsHeavyChats || (session.agent === "codex" && session.source !== "web"));
  const heavyContext = $derived(shouldShowHeavyContextWarning({
    eligible: warnsHeavyChats,
    compacting,
    contextTokens,
    warningTokens: compaction.warningTokens,
    dismissedAtTokens: heavyDismissed[session.id],
  }));
  // Optionally compacts a heavy chat by itself once it is idle and has no draft to clobber.
  function toggleCodexAutoCompact() {
    updateCompaction({ codexAutoCompactEnabled: !compaction.codexAutoCompactEnabled });
  }
  function setCodexCompactThreshold(event: Event) {
    updateCompaction({
      codexAutoCompactPercent: clampCodexCompactPercent((event.currentTarget as HTMLInputElement).value, compaction.codexAutoCompactPercent),
    });
  }
  function toggleAutoCompact() {
    updateCompaction({ autoCompactEnabled: !compaction.autoCompactEnabled });
  }
  function setAutoCompactTokensK(event: Event) {
    updateCompaction({
      autoCompactTokens: parseTokenThresholdK((event.currentTarget as HTMLInputElement).value, compaction.autoCompactTokens),
    });
  }
  const autoCompactAttempts = new Map<string, number>();
  $effect(() => {
    const eligible = shouldTriggerAutoCompaction({
      agent: session.agent,
      compactsHeavyChats,
      contextTokens,
      contextWindow,
      contextPercent,
      settings: compaction,
    });
    if (!eligible || !canCompact || nativeCompacting || queuedPrompts.length || prompt.trim() || promptAttachments.length || attachedNotes.length) return;
    const key = `lume-compact-attempt:${session.id}`;
    let last = autoCompactAttempts.get(session.id) ?? 0;
    try { last = Math.max(last, Number(localStorage.getItem(key)) || 0); } catch { /* use memory */ }
    if (Date.now() - last < 10 * 60_000) return;
    autoCompactAttempts.set(session.id, Date.now());
    try { localStorage.setItem(key, String(Date.now())); } catch { /* use memory */ }
    void compactContext();
  });
  const contextLabel = $derived(contextUsage
    ? tr(`Context: ${compactTokens(contextTokens)} of ${compactTokens(contextWindow)} (${contextPercent}%)`, `Contexto: ${compactTokens(contextTokens)} de ${compactTokens(contextWindow)} (${contextPercent}%)`)
    : "");
  $effect(() => {
    if (!plusMenuOpen) return;
    const closeOutside = (event: PointerEvent) => {
      if (!plusMenuElement?.contains(event.target as Node)) plusMenuOpen = false;
    };
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key === "Escape") plusMenuOpen = false;
    };
    window.addEventListener("pointerdown", closeOutside, true);
    window.addEventListener("keydown", closeOnEscape);
    return () => {
      window.removeEventListener("pointerdown", closeOutside, true);
      window.removeEventListener("keydown", closeOnEscape);
    };
  });
  $effect(() => { session.id; untrack(() => { plusMenuOpen = false; }); });
  const canSend = $derived(Boolean(
    canCompose && !nativeCompacting
    && (session.capabilities.canTakeControl || !promptIsRunning || canQueue)
  ));
  const queuedPrompts = $derived(
    session.activities
      .filter((activity: SessionActivity) => ["queued_prompt", "codex_queued_prompt"].includes(activity.kind) && activity.status === "waiting")
      .sort((left: SessionActivity, right: SessionActivity) => left.createdAt - right.createdAt),
  );
  const nextQueuedPrompt = $derived(queuedPrompts[0] ?? null);
  const canCompact = $derived(Boolean(
    session.controlOrigin === "lume"
    && !nativeCompacting && !compactStarting && queuedPrompts.length === 0
    && (session.agent === "omp" ? session.status === "completed" && session.capabilities.canPrompt : session.agent === "claude_code" || antigravityCompacts || (session.agent === "codex" && session.source !== "web"))
    && (session.agent === "omp" || (canSend && !promptIsRunning && !sending && !takingControl)),
  ));
  const canSteer = $derived(Boolean(
    promptIsRunning
    && nextQueuedPrompt
    && nextQueuedPrompt.kind === "queued_prompt"
    && session.capabilities.promptDeliveries.includes("steer")
  ));
  // After a cancel Claude's queue waits for you: nothing runs, but you can send it now.
  const canRunQueued = $derived(Boolean(
    !promptIsRunning
    && session.agent === "claude_code"
    && nextQueuedPrompt
    && nextQueuedPrompt.kind === "queued_prompt"
    && session.capabilities.promptDeliveries.includes("steer")
  ));
  // Claude Code and Codex can change how they ask before acting, from Lume.
  const supportsPermissionPicker = $derived(!session.remote && ["claude_code", "codex", "antigravity", "omp"].includes(session.agent));
  const supportsAgentControls = $derived(
    (!session.remote || session.capabilities.canPrompt)
      && ["codex", "claude_code", "opencode", "grok", "antigravity", "omp"].includes(session.agent),
  );

  // Keep any opened/focused remote session prioritized for on-demand conversation loading and fast live streaming.
  $effect(() => {
    if (!session.remote) return;
    const remoteSessionId = session.id;
    void focusRemoteSession(remoteSessionId).catch(() => undefined);
    if (!focused) return;
    const timer = window.setInterval(() => {
      void focusRemoteSession(remoteSessionId).catch(() => undefined);
    }, 60_000);
    return () => window.clearInterval(timer);
  });
  let sourceEntryId = $state<string | null>(null);
  let actionNotice = $state("");
  let forkingEntryId = $state<string | null>(null);
  let typingClock = $state(Date.now());
  let observedRunningSince = $state<number | null>(null);
  let observedRunningSessionId = "";
  const promptBlocksSettings = $derived(["running", "permission_required"].includes(session.status));
  const codexCliOwnsSettings = $derived(requiresCodexCliTakeover(session));
  const modelControlsDisabled = $derived(
    session.controlOrigin !== "lume"
      || controlsLoading
      || controlsSaving
      || (session.agent === "claude_code" && promptBlocksSettings)
  );
  const runtimeControlsDisabled = $derived(
    session.controlOrigin !== "lume"
      || controlsLoading
      || controlsSaving
      || fastSaving
      || modeSaving
      || promptBlocksSettings
  );
  const claudeFastModeAvailable = $derived(claudeModels.some((option) => option.supportsFastMode));
  const sourceEntry = $derived(sourceEntryId
    ? entries.find((entry) => entry.id === sourceEntryId) ?? null
    : null);
  const responseSources = $derived.by(() => sourceEntry ? sourcesForEntry(sourceEntry) : []);

  $effect(() => {
    const currentSessionId = session.id;
    // Snapshot updates replace the session object while a response streams.
    // Reset only when this pane actually switches to another session.
    if (activeSessionId === currentSessionId) return;
    activeSessionId = currentSessionId;
    followingTail = true;
    expandedFileSummaries = [];
    userScrolledAway = false;
    reattachOnScroll = false;
    olderActivities = [];
    olderCursor = null;
    historyHasMore = null;
    historyLoading = false;
    historyError = "";
    visibleFeedLimit = 120;
    promptIndexOpen = false;
    indexedPrompts = [];
    promptIndexCursor = null;
    promptIndexInitialized = false;
    promptIndexHasMore = false;
    promptIndexLoading = false;
    promptIndexError = "";
    promptSearchQuery = "";
    promptSearchResults = [];
    promptSearchCursor = null;
    promptSearchHasMore = false;
    promptSearchLoading = false;
    promptSearchGeneration += 1;
    if (promptSearchTimer) window.clearTimeout(promptSearchTimer);
    promptSearchTimer = null;
    jumpingToPromptId = null;
    activePromptId = null;
    controlsOpen = false;
    alertMenuOpen = false;
    dismissedAgentAlertIds = [];
    controlsError = "";
    modelSettings = null;
    claudeModels = [];
    claudeModel = "";
    claudeEffort = "";
    selectedModel = "";
    selectedEffort = "";
    originalControls = null;
    fastMode = false;
    sourceEntryId = null;
    actionNotice = "";
    forkingEntryId = null;
    mentionedChats = [];
    selectedFileMentions = [];
    composerDropActive = false;
    void tick().then(() => {
      if (session.id === currentSessionId) pinToTail();
    });
  });

  $effect(() => {
    if (!promptIsRunning || waitingForSubagents) {
      observedRunningSince = null;
      observedRunningSessionId = "";
      return;
    }
    if (observedRunningSessionId !== session.id || observedRunningSince === null) {
      observedRunningSessionId = session.id;
      observedRunningSince = Date.now();
    }
    typingClock = Date.now();
    const timer = window.setInterval(() => (typingClock = Date.now()), 1_000);
    return () => window.clearInterval(timer);
  });

  onMount(() => {
    try {
      const savedZoom = Number(localStorage.getItem(`lume-workspace-text-zoom-v1:${session.id}`));
      if (savedZoom >= textZoomMin && savedZoom <= textZoomMax) textZoom = savedZoom;
    } catch {
      // Keep the default size when storage is unavailable.
    }
    const closeControls = (event: PointerEvent) => {
      if (controlsOpen && controlsRoot && !controlsRoot.contains(event.target as Node)) {
        controlsOpen = false;
      }
      if (permissionMenuOpen && permissionMenuRoot && !permissionMenuRoot.contains(event.target as Node)) {
        permissionMenuOpen = false;
      }
      if (alertMenuOpen && alertsRoot && !alertsRoot.contains(event.target as Node)) {
        alertMenuOpen = false;
      }
    };
    const closeSidebars = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      sourceEntryId = null;
      promptIndexOpen = false;
      alertMenuOpen = false;
    };
    const paneRoot = paneElement;
    const openInlineFile = (event: MouseEvent) => {
      const badge = event.target instanceof Element
        ? event.target.closest<HTMLButtonElement>("button.inline-file-badge[data-local-file]")
        : null;
      if (!badge || !paneRoot?.contains(badge)) return;
      const path = badge.dataset.localFile;
      if (path) void openSessionFile(session.id, path).catch((error) => (sendError = String(error).replace(/^Error:\s*/, "")));
    };
    const openGitHubLink = (event: MouseEvent) => {
      if (event.button !== 0 || event.ctrlKey || event.metaKey || event.shiftKey) return;
      const link = event.target instanceof Element ? event.target.closest<HTMLAnchorElement>("a.github-ref") : null;
      if (!link || !paneRoot?.contains(link)) return;
      const match = /github\.com\/([\w.-]+)\/([\w.-]+)\/(?:pull|issues)\/(\d+)/.exec(link.href);
      if (!match) return;
      event.preventDefault();
      event.stopPropagation();
      void showGitHubReference(match[1], match[2], Number(match[3]), link.href);
    };
    document.addEventListener("pointerdown", closeControls);
    window.addEventListener("keydown", closeSidebars);
    paneRoot?.addEventListener("click", openInlineFile);
    paneRoot?.addEventListener("click", openGitHubLink, true);
    const chat = conversationElement;
    const content = conversationContentElement;
    let lastContentHeight = content?.getBoundingClientRect().height ?? 0;
    const stopScrollbarDrag = () => (draggingScrollbar = false);
    // The reversed scroll container keeps its bottom at scrollTop 0 without
    // writes during streaming. Compensate only while reading older content.
    const resizeObserver = new ResizeObserver(() => {
      if (!chat || !content) return;
      const nextHeight = content.getBoundingClientRect().height;
      const growth = nextHeight - lastContentHeight;
      lastContentHeight = nextHeight;
      if (userScrolledAway && Math.abs(growth) > 0.5) chat.scrollTop -= growth;
    });
    if (content) resizeObserver.observe(content);
    chat?.addEventListener("wheel", handleConversationWheel, { passive: true });
    chat?.addEventListener("touchstart", handleConversationTouchStart, { passive: true });
    chat?.addEventListener("touchmove", handleConversationTouchMove, { passive: true });
    chat?.addEventListener("keydown", handleConversationKeydown);
    chat?.addEventListener("pointerdown", handleConversationPointerDown);
    chat?.addEventListener("pointermove", handleConversationPointerMove);
    window.addEventListener("pointerup", stopScrollbarDrag);
    window.addEventListener("pointercancel", stopScrollbarDrag);
    return () => {
      if (planeLaunchTimer) window.clearTimeout(planeLaunchTimer);
      if (promptSearchTimer) window.clearTimeout(promptSearchTimer);
      for (const flight of outgoingFlights.values()) {
        flight.animation.cancel();
        flight.element.remove();
      }
      outgoingFlights.clear();
      document.removeEventListener("pointerdown", closeControls);
      window.removeEventListener("keydown", closeSidebars);
      paneRoot?.removeEventListener("click", openInlineFile);
      chat?.removeEventListener("wheel", handleConversationWheel);
      chat?.removeEventListener("touchstart", handleConversationTouchStart);
      chat?.removeEventListener("touchmove", handleConversationTouchMove);
      chat?.removeEventListener("keydown", handleConversationKeydown);
      chat?.removeEventListener("pointerdown", handleConversationPointerDown);
      chat?.removeEventListener("pointermove", handleConversationPointerMove);
      window.removeEventListener("pointerup", stopScrollbarDrag);
      window.removeEventListener("pointercancel", stopScrollbarDrag);
      resizeObserver.disconnect();
    };
  });

  function tr(english: string, portuguese: string) {
    return language === "pt-BR" ? portuguese : english;
  }

  async function withNativeDialog<T>(open: () => Promise<T>): Promise<T> {
    let overlaysLowered = false;
    try {
      await setNativeFileDialogActive(true);
      overlaysLowered = true;
    } catch {
      // The picker remains usable on platforms without native z-order control.
    }
    try {
      await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
      return await open();
    } finally {
      if (overlaysLowered) await setNativeFileDialogActive(false).catch(() => undefined);
    }
  }

  const agentAlerts = $derived(collectAgentAlerts([session], language));
  const archivedAgentAlerts = $derived(
    agentAlerts.filter((alert) => !alert.critical && (dismissedAgentAlertIds.includes(alert.id) || hasUsageAlertDismissal($usageAlertDismissals, alert.id))),
  );
  const systemBanners = $derived.by<SystemBannerItem[]>(() => {
    const items: SystemBannerItem[] = [];
    if (sendError) items.push({ id: "send-error", message: sendError, tone: "error", onDismiss: () => { sendError = ""; } });
    if (controlsError) items.push({ id: "controls-error", message: controlsError, tone: "error", onDismiss: () => { controlsError = ""; } });
    if (historyError) items.push({ id: "history-error", message: historyError, tone: "error", onDismiss: () => { historyError = ""; } });
    if (actionNotice) items.push({ id: "message-action", message: actionNotice, tone: "success", onDismiss: () => { actionNotice = ""; } });
    for (const alert of agentAlerts) {
      if (alert.usage || dismissedAgentAlertIds.includes(alert.id) || hasUsageAlertDismissal($usageAlertDismissals, alert.id)) continue;
      items.push({
        id: alert.id,
        message: alert.message,
        tone: alert.tone,
        duration: alert.tone === "error" ? 12_000 : 6_000,
        onDismiss: () => archiveAgentAlert(alert.id),
      });
    }
    return items;
  });

  // Dismissal is shared by all views of the account's current usage window.
  const usageNotices = $derived(
    agentAlerts.filter((alert) => alert.usage && (alert.critical || (!dismissedAgentAlertIds.includes(alert.id) && !hasUsageAlertDismissal($usageAlertDismissals, alert.id)))),
  );

  function archiveAgentAlert(id: string) {
    usageAlertDismissals.dismiss(id);
    if (dismissedAgentAlertIds.includes(id)) return;
    dismissedAgentAlertIds = [...dismissedAgentAlertIds, id].slice(-120);
  }

  // The sidebar's context menu drives the same two controls as the header: the prompt index and the chat text size.
  $effect(() => {
    const handle = (event: Event) => {
      const { sessionId, command } = (event as CustomEvent<{ sessionId: string; command: string }>).detail ?? {};
      if (sessionId !== session.id) return;
      if (command === "prompts" && !promptIndexOpen) togglePromptIndex();
      else if (command === "text-bigger") setTextZoom(textZoom + 0.1);
      else if (command === "text-smaller") setTextZoom(textZoom - 0.1);
    };
    window.addEventListener("lume:chat-command", handle);
    return () => window.removeEventListener("lume:chat-command", handle);
  });

  function setTextZoom(value: number) {
    textZoom = Math.round(Math.max(textZoomMin, Math.min(textZoomMax, value)) * 10) / 10;
    try {
      localStorage.setItem(`lume-workspace-text-zoom-v1:${session.id}`, String(textZoom));
    } catch {
      // Zoom still works for this window when storage is unavailable.
    }
  }

  function sessionName() {
    return session.sessionName?.trim() || session.project || session.agentLabel;
  }
  async function setupOmp() {
    const workingDirectory = session.workingDirectory?.trim();
    if (!workingDirectory) return;
    try {
      await launchAgentSession("omp", workingDirectory, false, undefined, "terminal");
      dismissedConnectionError = session.statusLabel;
    } catch (error) {
      sendError = String(error).replace(/^Error:\s*/, "");
    }
  }

  function sourceLabel() {
    if (session.source === "vscode") return tr("Extension", "Extensão");
    if (session.source === "web") return session.sourceApp ? session.sourceApp[0].toUpperCase() + session.sourceApp.slice(1) : "Web";
    return "CLI";
  }

  function sourceIcon() {
    if (session.source === "vscode") return "vscode" as const;
    if (session.source === "web") return session.sourceApp ?? ("browsers" as const);
    return "terminal" as const;
  }

  function activityReportedFiles(activity: SessionActivity): string[] {
    const files = [...activity.files];
    const title = activity.title.trim();
    const titleLooksLikePath = activity.kind === "file"
      && !/^(?:arquivos alterados|alterações da tarefa|\d+\s+arquivos alterados)$/i.test(title)
      && (title.includes("/") || title.includes("\\") || /\.[a-z0-9]{1,8}$/i.test(title));
    if (titleLooksLikePath && !files.includes(title)) files.push(title);
    return files;
  }

  function time(value: number) {
    return new Intl.DateTimeFormat(language, { hour: "2-digit", minute: "2-digit" }).format(new Date(value));
  }

  function promptTime(value: number) {
    return new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short" }).format(new Date(value));
  }

  function promptExcerpt(value: string) {
    return cleanPromptTransport(value).replace(/\s+/g, " ").trim().slice(0, 180)
      || tr("Prompt with attachments", "Prompt com anexos");
  }

  function renderMarkdown(key: string, value: string) {
    return markdownCache.render(key, value, (source) => renderWorkspaceMarkdownWithFileBadges(source, renderFileTypeIconHtml, session.workingDirectory));
  }

  function promptForEntry(target: (typeof entries)[number]): SessionActivity | null {
    const targetIndex = entries.findIndex((entry) => entry.id === target.id);
    for (let index = targetIndex; index >= 0; index -= 1) {
      if (entries[index].activity.kind === "prompt") return entries[index].activity;
    }
    return null;
  }

  function turnIdForEntry(target: (typeof entries)[number]): string | undefined {
    const marker = ":turn:";
    const itemMarker = ":item:";
    const start = target.activity.id.indexOf(marker);
    if (start < 0) return undefined;
    const valueStart = start + marker.length;
    const end = target.activity.id.indexOf(itemMarker, valueStart);
    return end > valueStart ? target.activity.id.slice(valueStart, end) : undefined;
  }

  function sourcesForEntry(target: (typeof entries)[number]): ResponseSource[] {
    const targetIndex = entries.findIndex((entry) => entry.id === target.id);
    let startIndex = 0;
    for (let index = targetIndex; index >= 0; index -= 1) {
      if (entries[index].activity.kind === "prompt") {
        startIndex = index;
        break;
      }
    }
    const found = new Map<string, ResponseSource>();
    const add = (source: Omit<ResponseSource, "id">) => {
      const key = `${source.kind}:${source.href ?? source.detail}`.toLocaleLowerCase();
      if (!found.has(key)) found.set(key, { ...source, id: key });
    };
    const collectReferences = (value = "") => {
      for (const match of value.matchAll(/\[([^\]\n]+)\]\(<?((?:https?:\/\/|\/)[^)>\n]+)>?\)/gi)) {
        const href = match[2].trim();
        add({
          kind: href.startsWith("http") ? "web" : "file",
          label: match[1].trim() || href,
          detail: href,
          href: href.startsWith("http") ? href : undefined,
        });
      }
      for (const match of value.matchAll(/https?:\/\/[^\s<>()\]]+/gi)) {
        const href = match[0].replace(/[.,;:!?]+$/, "");
        let label = href;
        try { label = new URL(href).hostname.replace(/^www\./, ""); }
        catch { /* Keep the URL as its label when a streamed citation is incomplete. */ }
        add({ kind: "web", label, detail: href, href });
      }
    };
    collectReferences(target.activity.detail);
    for (const entry of entries.slice(startIndex, targetIndex + 1)) {
      const activity = entry.activity;
      collectReferences(activity.detail);
      if (activity.kind === "tool" && /(?:web|pesquisa|search|browser|browse)/i.test(`${activity.title} ${activity.detail ?? ""}`)) {
        const detail = activity.detail?.trim() || activity.title.trim();
        add({ kind: "search", label: displayText(language, activity.title), detail });
      }
    }
    return [...found.values()];
  }

  async function copyResponse(value: string) {
    try {
      await navigator.clipboard.writeText(value);
      actionNotice = tr("Response copied", "Resposta copiada");
    } catch (error) {
      sendError = String(error).replace(/^Error:\s*/, "");
    }
  }

  /** Saves a prompt or a response as a note of this chat, linked to the prompt so the note can open it again. */
  async function saveToNote(source: SessionActivity, prompt: SessionActivity | null) {
    const body = (source.kind === "prompt" ? cleanPromptTransport(source.detail) : source.detail ?? "").trim();
    if (!body) return;
    const promptText = prompt ? cleanPromptTransport(prompt.detail).replace(/\s+/g, " ").trim() : "";
    try {
      await saveSessionNote(session.id, { title: noteTitleFrom(body, tr("Note", "Nota")), body, kind: "note", pinned: false }, {
        sourceActivityId: source.id,
        promptActivityId: prompt?.id,
        promptExcerpt: promptText ? promptText.slice(0, 280) : undefined,
      });
      actionNotice = tr("Saved to notes", "Salvo nas notas");
      window.dispatchEvent(new CustomEvent(NOTES_CHANGED_EVENT, { detail: { sessionId: session.id } }));
    } catch (error) {
      sendError = String(error).replace(/^Error:\s*/, "");
    }
  }

  async function forkFromEntry(entry: (typeof entries)[number]) {
    const promptActivity = promptForEntry(entry);
    if (!promptActivity?.detail || !entry.activity.detail || forkingEntryId) return;
    forkingEntryId = entry.id;
    try {
      const threadId = await forkSessionFromMessage(
        session.id,
        turnIdForEntry(entry),
        promptActivity.detail,
        entry.activity.detail,
      );
      await onFork?.(threadId);
      actionNotice = tr("Fork created from this response", "Fork criado a partir desta resposta");
    } catch (error) {
      sendError = String(error).replace(/^Error:\s*/, "");
    } finally {
      forkingEntryId = null;
    }
  }

  function composerPlaceholder() {
    if (!session.capabilities.canPrompt) {
      if (session.capabilities.canTakeControl) {
        return tr(
          "Write a prompt to take control of this CLI…",
          "Escreva um prompt para assumir o controle desta CLI…",
        );
      }
      if (session.agent === "omp") {
        return tr(
          "Oh My Pi sessions are read-only until the terminal session is closed.",
          "As sessões do Oh My Pi ficam somente para leitura até fechar a sessão no terminal.",
        );
      }
      return tr("Open the source to respond", "Abra a origem para responder");
    }
    if (promptIsRunning && steering) return tr("Steer the running task…", "Direcione a tarefa em andamento…");
    if (promptIsRunning && canQueue) return tr("Queue the next prompt…", "Coloque o próximo prompt na fila…");
    if (promptIsRunning) return tr("Agent is working…", "O agente está trabalhando…");
    return tr(`Message ${sessionName()}…`, `Mensagem para ${sessionName()}…`);
  }

  function updateOutgoingPrompt(id: number, changes: Partial<OutgoingPrompt>) {
    outgoingPrompts = outgoingPrompts.map((outgoing) => outgoing.id === id ? { ...outgoing, ...changes } : outgoing);
  }

  function cancelOutgoingFlight(id: number) {
    const flight = outgoingFlights.get(id);
    flight?.animation.cancel();
    flight?.element.remove();
    outgoingFlights.delete(id);
  }

  async function animateOutgoingPrompt(outgoing: OutgoingPrompt, sourceRect: DOMRect | null) {
    if (!outgoingPrompts.some((item) => item.id === outgoing.id)) return;
    if (conversationElement) conversationElement.scrollTop = 0;
    const target = conversationContentElement?.querySelector<HTMLElement>(`[data-outgoing-id="${outgoing.id}"] .user-message`);
    const targetRect = target?.getBoundingClientRect();
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!target || !targetRect || !sourceRect || reducedMotion
      || targetRect.height > Math.max(260, (conversationElement?.clientHeight ?? 0) * .65)) {
      updateOutgoingPrompt(outgoing.id, { flightComplete: true });
      return;
    }

    const appearance = getComputedStyle(target);
    const ghost = target.cloneNode(true) as HTMLElement;
    ghost.style.position = "fixed";
    ghost.style.left = `${targetRect.left}px`;
    ghost.style.top = `${targetRect.top}px`;
    ghost.style.width = `${targetRect.width}px`;
    ghost.style.height = `${targetRect.height}px`;
    ghost.style.maxWidth = "none";
    ghost.style.margin = "0";
    ghost.style.boxSizing = "border-box";
    ghost.style.pointerEvents = "none";
    ghost.style.zIndex = "2147483646";
    ghost.style.visibility = "visible";
    ghost.style.color = appearance.color;
    ghost.style.backgroundColor = appearance.backgroundColor;
    ghost.style.border = appearance.border;
    ghost.style.borderRadius = appearance.borderRadius;
    ghost.style.fontFamily = appearance.fontFamily;
    ghost.style.fontSize = appearance.fontSize;
    ghost.style.lineHeight = appearance.lineHeight;
    ghost.setAttribute("aria-hidden", "true");
    document.body.append(ghost);
    const dx = sourceRect.left - targetRect.left;
    const dy = sourceRect.top - targetRect.top;
    const duration = Math.min(420, Math.max(290, Math.hypot(dx, dy) * .85));
    let animation: Animation;
    try {
      animation = ghost.animate([
        { transform: `translate3d(${dx}px, ${dy}px, 0)`, backgroundColor: "transparent", borderColor: "transparent", opacity: .94 },
        { transform: "translate3d(0, 0, 0)", backgroundColor: appearance.backgroundColor, borderColor: appearance.borderColor, opacity: 1 },
      ], { duration, easing: "cubic-bezier(.16, 1, .3, 1)", fill: "forwards" });
    } catch {
      ghost.remove();
      updateOutgoingPrompt(outgoing.id, { flightComplete: true });
      return;
    }
    outgoingFlights.set(outgoing.id, { animation, element: ghost });
    try {
      await animation.finished;
    } catch {
      // A failed send or a closed pane cancels the flight.
    } finally {
      outgoingFlights.delete(outgoing.id);
      ghost.remove();
      updateOutgoingPrompt(outgoing.id, { flightComplete: true });
    }
  }

  /** `!gh auth login`: runs in a terminal above the composer, where its questions can be answered. */
  async function runShell(command: string) {
    if (!command.trim()) {
      sendError = tr("Type a command after the !", "Escreva um comando depois do !");
      return;
    }
    if (shellStarting) return;
    if (shellRun && !shellRun.finished) {
      sendError = tr("A command is still running in this chat. Stop it or wait for it to end.", "Ainda há um comando rodando neste chat. Pare-o ou espere ele terminar.");
      return;
    }
    shellStarting = true;
    sendError = "";
    try {
      const width = composerElement?.clientWidth ?? 640;
      await runShellCommand(session.id, command, Math.max(40, Math.floor((width - 30) / 7.3)), 12);
      resetPromptHistory();
      closeMention();
      prompt = "";
    } catch (error) {
      const message = String(error).replace(/^Error:\s*/, "");
      const known: Record<string, string> = {
        "Comandos com ! rodam só em chats deste computador": tr("! commands only run in chats on this computer", "Comandos com ! rodam só em chats deste computador"),
        "Este chat não tem uma pasta de projeto para rodar o comando": tr("This chat has no project folder to run the command in", "Este chat não tem uma pasta de projeto para rodar o comando"),
      };
      sendError = known[message] ?? message;
    } finally {
      shellStarting = false;
    }
  }

  function prefillComposer(text: string) {
    prompt = prompt.trim() ? `${prompt.trimEnd()}\n\n${text}` : text;
    promptInput?.focus();
  }

  async function sendPrompt() {
    const value = prompt.trim();
    const attachments = promptAttachments;
    const directTargets = mentionedChats.filter((chat) => chat.mode === "direct");
    const mentionSnapshot = [...mentionedChats];
    const fileMentionSnapshot = [...selectedFileMentions];
    const commandPrefix = triggers.commands;
    if (value.startsWith("!") && commandPrefix !== "!" && attachments.length === 0 && directTargets.length === 0) {
      await runShell(value.slice(1));
      return;
    }
    if (
      attachments.length === 0
      && directTargets.length === 0
      && (value.startsWith(commandPrefix) || value.startsWith("$"))
      && await runSlashCommand(value)
    ) return;
    if ((!value && attachments.length === 0) || !canSend || sending || takingControl) return;

    // Direct mode: send directly to the chosen @chat(s) with this chat's context without running a turn here.
    if (directTargets.length > 0 && value) {
      resetPromptHistory();
      closeMention();
      sending = true;
      sendError = "";
      try {
        const cleanInstruction = normalizeFileTriggerForCli(value, triggers.files, fileMentionSnapshot);
        for (const target of directTargets) {
          await sendChatHandoff(session.id, target.sessionId, cleanInstruction, true);
        }
        prompt = "";
        promptAttachments = [];
        attachedNotes = [];
        mentionedChats = [];
        selectedFileMentions = [];
        promptIntent = null;
        actionNotice = directTargets.length === 1
          ? tr(`Sent handoff to ${directTargets[0].name}`, `Handoff enviado para ${directTargets[0].name}`)
          : tr(`Sent handoff to ${directTargets.length} chats`, `Handoff enviado para ${directTargets.length} chats`);
        return true;
      } catch (error) {
        sendError = String(error).replace(/^Error:\s*/, "");
        return false;
      } finally {
        sending = false;
      }
    }

    // `/todo …`, `/goal …`, `/planning …` (or custom command trigger) or the composer's chip: the agent sets that up before working.
    const requested = parsePromptIntent(value, commandPrefix);
    const intent = requested?.intent ?? promptIntent;
    const shown = requested ? requested.body : value;
    if (requested && !shown && attachments.length === 0) {
      promptIntent = requested.intent;
      prompt = "";
      return;
    }
    const cliReadyShown = normalizeCommandForCli(
      normalizeFileTriggerForCli(shown, triggers.files, fileMentionSnapshot),
      commandPrefix,
    );
    const outgoingText = intent && cliReadyShown ? promptWithIntent(cliReadyShown, intent, session.agent) : cliReadyShown;
    resetPromptHistory();
    closeMention();
    if (!session.capabilities.canPrompt && session.capabilities.canTakeControl) {
      takeoverIntent = "prompt";
      sendError = "";
      takeoverConfirm = true;
      await tick();
      takeoverAcceptButton?.focus();
      return;
    }
    const delivery = promptIsRunning ? (steering ? "steer" : "queue") : "new_turn";
    const transitionFromFresh = freshChat;
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const sourceRect = promptInput?.getBoundingClientRect() ?? composerElement?.querySelector(".rich-prompt-editor")?.getBoundingClientRect() ?? null;
    sending = true;
    sendError = "";
    if (transitionFromFresh) composerTransition = reducedMotion ? "in" : "out";
    let outgoing: OutgoingPrompt | null = null;
    // The chat hides a `/compact` turn, so its bubble would never meet the prompt it waits for.
    if (delivery === "new_turn" && !isCompactCommand(cliReadyShown)) {
      outgoing = {
        id: ++outgoingSequence,
        text: cliReadyShown,
        createdAt: Date.now(),
        knownPromptIds: entries.filter((entry) => entry.activity.kind === "prompt").map((entry) => entry.activity.id),
        flightComplete: false,
        accepted: false,
      };
      outgoingPrompts = [...outgoingPrompts, outgoing];
      prompt = "";
      promptAttachments = [];
      userScrolledAway = false;
      reattachOnScroll = false;
      followingTail = true;
    }
    await tick();
    if (transitionFromFresh) {
      if (!reducedMotion) {
        await new Promise<void>((resolve) => window.setTimeout(resolve, 110));
      }
      introDismissed = true;
      composerTransition = "in";
      await tick();
      if (reducedMotion) {
        composerTransition = "idle";
      } else {
        await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
        composerTransition = "idle";
      }
    }
    if (outgoing) void animateOutgoingPrompt(outgoing, sourceRect);
    if (planeLaunchTimer) window.clearTimeout(planeLaunchTimer);
    planeLaunching = !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (planeLaunching) {
      planeLaunchId += 1;
      planeLaunchTimer = window.setTimeout(() => {
        planeLaunching = false;
        planeLaunchTimer = null;
      }, 450);
    }
    try {
      const notes = attachedNotes;
      const activeMentions = mentionSnapshot.filter((chat) => chat.mode !== "direct");
      let transported = outgoingText;
      if (notes.length) {
        // The prompt limit is 16 KB; the notes take what the typed text leaves.
        const prepared = await prepareAttachedNotes(notes.map((note) => note.id), 16 * 1024 - new TextEncoder().encode(transported).length - 64);
        transported = transported + prepared.transport;
        if (prepared.skipped) actionNotice = tr(`${prepared.skipped} note(s) did not fit and were not sent`, `${prepared.skipped} nota(s) não couberam e não foram enviadas`);
      }
      if (activeMentions.length) {
        const remainingBudget = 16 * 1024 - new TextEncoder().encode(transported).length - 64;
        const preparedMentions = await prepareChatMentions(
          session.id,
          activeMentions.map((chat) => ({ sessionId: chat.sessionId, mode: chat.mode })),
          remainingBudget,
        );
        transported = transported + preparedMentions.transport;
        if (preparedMentions.skipped) {
          actionNotice = tr(
            `${preparedMentions.skipped} mentioned chat(s) did not fit in the context budget`,
            `${preparedMentions.skipped} chat(s) mencionado(s) não couberam no limite de contexto`,
          );
        }
      }
      await submitPrompt(session.id, transported, attachments, delivery);
      attachedNotes = [];
      mentionedChats = [];
      selectedFileMentions = [];
      promptIntent = null;
      if (outgoing && session.source !== "web") updateOutgoingPrompt(outgoing.id, { accepted: true });
      else {
        prompt = "";
        promptAttachments = [];
      }
      return true;
    } catch (error) {
      if (planeLaunchTimer) window.clearTimeout(planeLaunchTimer);
      planeLaunchTimer = null;
      planeLaunching = false;
      if (outgoing) {
        cancelOutgoingFlight(outgoing.id);
        outgoingPrompts = outgoingPrompts.filter((item) => item.id !== outgoing.id);
        if (!prompt.trim()) prompt = value;
        if (!promptAttachments.length) promptAttachments = attachments;
      }
      const connection = agentConnectionMessage(error);
      connectionRequired = connection;
      sendError = connection ? "" : String(error).replace(/^Error:\s*/, "");
      return false;
    } finally {
      sending = false;
    }
  }

  async function compactContext() {
    if (!canCompact) return;
    const targetId = session.id;
    const tokensBeforeCompaction = contextTokens;
    compactStarting = true;
    plusMenuOpen = false;
    if (session.agent === "omp" || session.agent === "codex") {
      nativeCompacting = true;
      try {
        await compactSession(targetId);
        heavyDismissed = { ...heavyDismissed, [targetId]: tokensBeforeCompaction };
      } catch (error) {
        sendError = String(error).replace(/^Error:\s*/, "");
      } finally {
        nativeCompacting = false;
        compactStarting = false;
      }
      return;
    }
    const draft = prompt;
    const draftAttachments = promptAttachments;
    prompt = "/compact";
    promptAttachments = [];
    try {
      if (await sendPrompt()) heavyDismissed = { ...heavyDismissed, [targetId]: tokensBeforeCompaction };
    } finally {
      if (session.id === targetId) {
        prompt = draft;
        promptAttachments = draftAttachments;
      }
      compactStarting = false;
    }
  }

  async function interruptAgentPrompt() {
    if (!session.capabilities.canInterrupt || interrupting) return;
    interrupting = true;
    sendError = "";
    try {
      await interruptPrompt(session.id);
    } catch (error) {
      sendError = String(error).replace(/^Error:\s*/, "");
    } finally {
      interrupting = false;
    }
  }

  async function steerNextPrompt() {
    if (!nextQueuedPrompt || !(canSteer || canRunQueued) || steeringQueued) return;
    steeringQueued = true;
    sendError = "";
    try {
      await steerQueuedPrompt(session.id, nextQueuedPrompt.id);
    } catch (error) {
      sendError = String(error).replace(/^Error:\s*/, "");
    } finally {
      steeringQueued = false;
    }
  }

  function currentModelOption() {
    return modelSettings?.models.find((option) => option.model === selectedModel) ?? null;
  }

  function effortValues() {
    if (session.agent === "omp") return ["inherit", "off", "minimal", "low", "medium", "high", "xhigh", "max"];
    if (session.agent === "claude_code") return claudeEffortValues(claudeModels, claudeModel);
    return currentModelOption()?.supportedReasoningEfforts.map((effort) => effort.value) ?? [];
  }

  function currentEffort() {
    return session.agent === "claude_code" ? claudeEffort : selectedEffort;
  }

  function currentEffortIndex() {
    return Math.max(0, effortValues().indexOf(currentEffort()));
  }

  function effortLabel(value = currentEffort()) {
    return value || tr("Default", "Padrão");
  }

  function effortShortLabel(value: string) {
    switch (value.toLowerCase()) {
      case "minimal": return "Min";
      case "medium": return "Med";
      case "inherit": return tr("Auto", "Auto");
      default: return value || tr("Default", "Padrão");
    }
  }

  function effortTone(value: string) {
    switch (value.toLowerCase()) {
      case "ultra": return "#9a70e8";
      case "max": return "#d85c64";
      case "xhigh": return "#e6813f";
      case "high": return "#ed9a48";
      case "medium": return "#eeb561";
      case "low": return "#43b47d";
      default: return "#4e98ca";
    }
  }

  function effortProgress() {
    const values = effortValues();
    if (values.length < 2) return 0;
    return currentEffortIndex() / (values.length - 1) * 100;
  }

  function chooseEffortValue(effort: string) {
    if (codexCliOwnsSettings) { void requestSettingsTakeover(); return; }
    if (modelControlsDisabled) return;
    if (session.agent === "claude_code") claudeEffort = effort;
    else selectedEffort = effort;
    void saveAgentControls();
  }

  function chooseEffortIndex(event: Event) {
    if (codexCliOwnsSettings) { void requestSettingsTakeover(); return; }
    const values = effortValues();
    const index = Number((event.currentTarget as HTMLInputElement).value);
    const effort = values[Math.max(0, Math.min(values.length - 1, index))] ?? "";
    if (session.agent === "claude_code") claudeEffort = effort;
    else selectedEffort = effort;
  }

  function chooseModel(model: string) {
    if (codexCliOwnsSettings) { void requestSettingsTakeover(); return; }
    if (modelControlsDisabled) return;
    selectedModel = model;
    const option = modelSettings?.models.find((candidate) => candidate.model === model);
    if ((session.agent === "opencode" || session.agent === "grok") && model !== modelSettings?.model) {
      selectedEffort = "";
    } else if (option && !option.supportedReasoningEfforts.some((effort) => effort.value === selectedEffort)) {
      selectedEffort = option.defaultReasoningEffort;
    }
    void saveAgentControls();
  }

  function chooseClaudeModel(model: string) {
    if (modelControlsDisabled) return;
    claudeModel = model;
    claudeEffort = claudeEffortForModel(claudeModels, model, claudeEffort);
    void saveAgentControls();
  }

  async function fetchAgentControls() {
      if (["codex", "opencode", "grok", "antigravity", "omp"].includes(session.agent)) {
        const [mode, settings] = await Promise.all([
          session.agent === "codex" ? getSessionCollaborationMode(session.id) : Promise.resolve("default" as CollaborationMode),
          getSessionModelSettings(session.id),
        ]);
        collaborationMode = mode;
        modelSettings = settings;
        if (!promptIsRunning) fastMode = isFastServiceTier(settings.serviceTier);
        selectedModel = settings.model;
        const option = settings.models.find((candidate) => candidate.model === settings.model);
        selectedEffort = settings.reasoningEffort
          ?? option?.defaultReasoningEffort
          ?? option?.supportedReasoningEfforts[0]?.value
          ?? "";
      } else if (session.agent === "claude_code") {
        if (session.remote) {
          const settings = await getSessionModelSettings(session.id);
          claudeModels = settings.models;
          claudeModel = settings.model;
          claudeEffort = settings.reasoningEffort ?? "";
          fastMode = false;
        } else {
          const [settings, fast] = await Promise.all([
            getClaudeSessionModelSettings(session.id),
            getSessionFastMode(session.id),
          ]);
          claudeModels = settings.models;
          claudeModel = settings.model;
          claudeEffort = settings.reasoningEffort ?? "";
          fastMode = fast;
        }
      }
      originalControls ??= session.agent === "claude_code"
        ? { model: claudeModel, effort: claudeEffort, fast: fastMode }
        : { model: selectedModel, effort: selectedEffort, fast: fastMode };
  }

  // The settings the conversation had when this pane first read them: what "reset" returns to.
  let originalControls = $state<ControlsSnapshot | null>(null);

  const controlsChanged = $derived(
    controlsDiffer(
      originalControls,
      session.agent === "claude_code"
        ? { model: claudeModel, effort: claudeEffort, fast: fastMode }
        : { model: selectedModel, effort: selectedEffort, fast: fastMode },
      session.agent === "codex" || session.agent === "claude_code",
    ),
  );

  async function resetAgentControls() {
    if (codexCliOwnsSettings) { await requestSettingsTakeover(); return; }
    const original = originalControls;
    if (!original || modelControlsDisabled || controlsSaving) return;
    if (session.agent === "claude_code") {
      claudeModel = original.model;
      claudeEffort = original.effort;
      await saveAgentControls();
      if (fastMode !== original.fast) await toggleFastMode();
      return;
    }
    selectedModel = original.model;
    selectedEffort = original.effort;
    await saveAgentControls();
    if (session.agent === "codex" && fastMode !== original.fast) await toggleFastMode();
  }

  async function loadAgentControls() {
    controlsLoading = true;
    controlsError = "";
    try {
      await fetchAgentControls();
    } catch (error) {
      controlsError = String(error).replace(/^Error:\s*/, "");
    } finally {
      controlsLoading = false;
    }
  }

  // The picker names the model from the start. Reading is quiet: no spinner, and a
  // failure only leaves the label generic until the picker is opened.
  let preloadedControlsSessionId = "";
  $effect(() => {
    if (!visible || !supportsAgentControls || session.id === preloadedControlsSessionId) return;
    // Codex and OpenCode only answer for conversations Lume controls; Claude's read works for any.
    if (session.agent !== "claude_code" && session.controlOrigin !== "lume") return;
    const sessionId = session.id;
    preloadedControlsSessionId = sessionId;
    void fetchAgentControls().catch(() => {
      if (preloadedControlsSessionId === sessionId) preloadedControlsSessionId = "";
    });
  });

  async function toggleAgentControls() {
    if (codexCliOwnsSettings) {
      await requestSettingsTakeover();
      return;
    }
    controlsOpen = !controlsOpen;
    if (!controlsOpen || session.controlOrigin !== "lume") return;
    await loadAgentControls();
  }

  async function toggleFastMode() {
    if (codexCliOwnsSettings) { await requestSettingsTakeover(); return; }
    if ((session.agent !== "codex" && session.agent !== "claude_code") || runtimeControlsDisabled || fastSaving) return;
    fastSaving = true;
    sendError = "";
    try {
      fastMode = await setSessionFastMode(session.id, !fastMode);
      if (session.agent === "claude_code") {
        const settings = await getClaudeSessionModelSettings(session.id);
        claudeModels = settings.models;
        claudeModel = settings.model;
        claudeEffort = settings.reasoningEffort ?? "";
      } else if (modelSettings) {
        modelSettings = { ...modelSettings, serviceTier: fastMode ? "priority" : "default" };
      }
    } catch (error) {
      const message = String(error).replace(/^Error:\s*/, "");
      sendError = /(?:command|comando).*set_session_fast_mode.*(?:not found|não encontrado)/i.test(message)
        ? tr("Command not found.", "Comando não encontrado.")
        : message;
    } finally {
      fastSaving = false;
    }
  }

  async function toggleCollaborationMode() {
    if (codexCliOwnsSettings) { await requestSettingsTakeover(); return; }
    if (session.agent !== "codex" || runtimeControlsDisabled || modeSaving) return;
    modeSaving = true;
    sendError = "";
    try {
      collaborationMode = await setSessionCollaborationMode(
        session.id,
        collaborationMode === "plan" ? "default" : "plan",
      );
    } catch (error) {
      sendError = String(error).replace(/^Error:\s*/, "");
    } finally {
      modeSaving = false;
    }
  }

  async function saveAgentControls() {
    if (codexCliOwnsSettings) { await requestSettingsTakeover(); return; }
    if (modelControlsDisabled) return;
    controlsSaving = true;
    controlsError = "";
    try {
      if (["codex", "opencode", "grok", "antigravity", "omp"].includes(session.agent)) {
        if ((session.agent !== "antigravity" && !selectedModel) || (session.agent === "codex" && !selectedEffort)) return;
        const savedSettings = await setSessionModelSettings(session.id, selectedModel, selectedEffort);
        modelSettings = savedSettings;
        selectedModel = savedSettings.model;
        selectedEffort = savedSettings.reasoningEffort
          ?? savedSettings.models.find((option) => option.model === savedSettings.model)?.defaultReasoningEffort
          ?? "";
        if (!promptIsRunning) fastMode = isFastServiceTier(modelSettings.serviceTier);
      } else if (session.agent === "claude_code") {
        if (session.remote) {
          const savedSettings = await setSessionModelSettings(session.id, claudeModel.trim(), claudeEffort);
          claudeModels = savedSettings.models;
          claudeModel = savedSettings.model;
          claudeEffort = savedSettings.reasoningEffort ?? "";
          fastMode = false;
        } else {
          const settings = await setClaudeSessionModelSettings(
            session.id,
            claudeModel.trim() || undefined,
            claudeEffort || undefined,
          );
          claudeModels = settings.models;
          claudeModel = settings.model;
          claudeEffort = settings.reasoningEffort ?? "";
          fastMode = await getSessionFastMode(session.id);
        }
      }
    } catch (error) {
      controlsError = String(error).replace(/^Error:\s*/, "");
      if (session.agent === "opencode" || session.agent === "grok") {
        try {
          modelSettings = await getSessionModelSettings(session.id);
          selectedModel = modelSettings.model;
          selectedEffort = modelSettings.reasoningEffort ?? "";
        } catch { /* Keep the original provider error visible. */ }
      }
    } finally {
      controlsSaving = false;
    }
  }

  async function changeAgentMode(mode: string) {
    if (modelControlsDisabled) return;
    controlsSaving = true;
    controlsError = "";
    try {
      modelSettings = await setSessionAgentMode(session.id, mode);
      selectedModel = modelSettings.model;
      selectedEffort = modelSettings.reasoningEffort ?? "";
    } catch (error) {
      controlsError = String(error).replace(/^Error:\s*/, "");
    } finally {
      controlsSaving = false;
    }
  }

  async function confirmTakeover() {
    const isPrompt = takeoverIntent === "prompt";
    const value = isPrompt ? prompt.trim() : "";
    const attachments = isPrompt ? [...promptAttachments] : [];
    if (
      (isPrompt && !value && attachments.length === 0)
      || !session.capabilities.canTakeControl
      || takingControl
    ) return;
    takingControl = true;
    sendError = "";
    try {
      await takeControlSession(session.id, value, attachments);
      if (isPrompt) {
        prompt = "";
        promptAttachments = [];
      }
      takeoverConfirm = false;
    } catch (error) {
      const detail = String(error).replace(/^Error:\s*/, "");
      if (session.agent === "omp" && detail.includes("omp_session_maybe_live")) {
        const confirmed = window.confirm(tr(
          "Lume cannot confirm whether the terminal session is still live. Continue anyway? Close omp in the terminal first if it is open.",
          "O Lume não consegue confirmar se a sessão do terminal ainda está ativa. Continuar mesmo assim? Feche o omp no terminal antes, se estiver aberto.",
        ));
        if (confirmed) {
          try {
            await takeControlSession(session.id, value, attachments, true);
            if (isPrompt) {
              prompt = "";
              promptAttachments = [];
            }
            takeoverConfirm = false;
          } catch (retryError) {
            sendError = String(retryError).replace(/^Error:\s*/, "");
          }
        }
      } else if (session.agent === "omp" && detail.includes("omp_session_live")) {
        sendError = tr("Close omp in the terminal to take control.", "Feche o omp no terminal para assumir o controle.");
      } else {
        sendError = detail;
      }
    } finally {
      takingControl = false;
    }
  }

  async function resolveWriterConflict(action: "keep_lume" | "open_branch") {
    if (!externalWriterConflict || writerConflictBusy) return;
    writerConflictBusy = action;
    writerConflictError = "";
    try {
      await onResolveExternalWriterConflict?.(action);
    } catch (reason) {
      const detail = String(reason).replace(/^Error:\s*/, "");
      writerConflictError = detail;
      if (!externalWriterConflict) sendError = detail;
    } finally {
      writerConflictBusy = null;
    }
  }

  $effect(() => {
    if (!externalWriterConflict) {
      writerConflictError = "";
      return;
    }
    void tick().then(() => writerConflictPrimaryButton?.focus());
  });

  let agentCommands = $state<AgentSlashCommand[]>([]);
  let agentCommandsLoading = $state(false);
  let agentCommandsSessionId = "";
  let agentCommandsFailedAt = 0;

  $effect(() => {
    const sessionId = session.id;
    if (slashCommandQuery(prompt, triggers.commands) === null) return;
    const retrying = agentCommandsFailedAt > 0 && Date.now() - agentCommandsFailedAt >= 3000;
    if (sessionId === agentCommandsSessionId && !retrying) return;
    agentCommandsSessionId = sessionId;
    agentCommandsFailedAt = 0;
    agentCommandsLoading = true;
    agentCommands = [];
    loadAgentSlashCommands(sessionId, listSessionSlashCommands)
      .then((commands) => {
        if (session.id === sessionId) agentCommands = commands;
      })
      .catch(() => {
        agentCommandsFailedAt = Date.now();
      })
      .finally(() => {
        if (session.id === sessionId) agentCommandsLoading = false;
      });
  });

  function availableSlashCommands(): SlashCommand[] {
    const commands = agentSlashCommands(agentCommands, session.agent);
    const lumeCommands: SlashCommand[] = [];
    if (session.agent === "codex" && !promptIsRunning) {
      lumeCommands.push(
        { name: "lume-default", description: "Switch Codex to Default mode", source: "lume", prefix: "/", action: "default" },
      );
    }
    if (promptIsRunning && session.capabilities.canInterrupt) {
      lumeCommands.push({ name: "lume-interrupt", description: "Interrupt the current prompt", source: "lume", prefix: "/", action: "interrupt" });
    }
    if (canSteer) {
      lumeCommands.push({ name: "lume-steer", description: "Steer the next queued prompt now", source: "lume", prefix: "/", action: "steer" });
    }
    lumeCommands.push(
      { name: "lume-zoom-in", description: "Increase chat text size", source: "lume", prefix: "/", action: "zoom-in" },
      { name: "lume-zoom-out", description: "Decrease chat text size", source: "lume", prefix: "/", action: "zoom-out" },
    );
    if (onClose) {
      lumeCommands.push({ name: "lume-close", description: "Close this pane", source: "lume", prefix: "/", action: "close" });
    }
    return [...commands, ...lumeCommands];
  }

  const filteredSlashCommands = $derived(
    slashMenuDismissed ? [] : filterSlashCommands(availableSlashCommands(), slashCommandQuery(prompt, triggers.commands), triggers.commands),
  );
  const slashMenuVisible = $derived(
    !slashMenuDismissed
    && slashCommandQuery(prompt, triggers.commands) !== null
    && (agentCommandsLoading || filteredSlashCommands.length > 0),
  );

  async function selectSlashCommand(command: SlashCommand) {
    prompt = slashCommandText(command, triggers.commands);
    slashCommandIndex = 0;
    slashMenuDismissed = true;
    await tick();
    promptInput?.focus();
    promptInput?.setCaretOffset(prompt.length);
  }

  async function revealSelectedSlashCommand() {
    await tick();
    slashCommandMenu
      ?.querySelector<HTMLElement>(`[data-slash-index="${slashCommandIndex}"]`)
      ?.scrollIntoView({ block: "nearest" });
  }

  async function setCollaborationMode(mode: CollaborationMode) {
    if (collaborationMode !== mode) await toggleCollaborationMode();
  }

  async function runSlashCommand(value: string) {
    const action = findSlashCommand(availableSlashCommands(), value, triggers.commands)?.action;
    if (!action) return false;
    if (codexCliOwnsSettings && ["model", "plan", "default"].includes(action)) {
      await requestSettingsTakeover();
      return true;
    }
    switch (action) {
      case "model":
        if (!supportsAgentControls) return false;
        if (!controlsOpen) await toggleAgentControls();
        break;
      case "intent-todo":
      case "intent-goal":
      case "intent-planning": {
        const chosen = action.slice("intent-".length) as PromptIntent;
        promptIntent = promptIntent === chosen ? null : chosen;
        prompt = "";
        return true;
      }
      case "plan":
        // The button is gone, so the one command both enters Plan mode and leaves it.
        await toggleCollaborationMode();
        break;
      case "default":
        await setCollaborationMode("default");
        break;
      case "interrupt":
        await interruptAgentPrompt();
        break;
      case "steer":
        await steerNextPrompt();
        break;
      case "zoom-in":
        setTextZoom(textZoom + 0.1);
        break;
      case "zoom-out":
        setTextZoom(textZoom - 0.1);
        break;
      case "mcp":
        prompt = "";
        slashMenuDismissed = false;
        openMcpPanel();
        return true;
      case "clear":
        if (!onNewConversation) return false;
        prompt = "";
        slashMenuDismissed = false;
        try { await onNewConversation(); }
        catch (error) { sendError = error instanceof Error ? error.message : String(error); }
        return true;
      case "close":
        onClose?.();
        break;
      default:
        return false;
    }
    prompt = "";
    slashMenuDismissed = false;
    return true;
  }

  async function loadSessionPermission() {
    permissionMenuLoading = true;
    try {
      sessionPermission = await getSessionPermissionMode(session.id);
    } catch {
      // The selector stays hidden until the CLI answers; a prompt still runs.
    } finally {
      permissionMenuLoading = false;
    }
  }

  async function toggleSessionPermissionMenu() {
    if (codexCliOwnsSettings) {
      await requestSettingsTakeover();
      return;
    }
    permissionMenuOpen = !permissionMenuOpen;
    if (permissionMenuOpen) await loadSessionPermission();
  }

  async function chooseSessionPermission(mode: string) {
    if (codexCliOwnsSettings) {
      permissionMenuOpen = false;
      await requestSettingsTakeover();
      return;
    }
    if (permissionMenuSaving || mode === sessionPermission?.mode) {
      permissionMenuOpen = false;
      return;
    }
    permissionMenuSaving = true;
    sendError = "";
    try {
      sessionPermission = await setSessionPermissionMode(session.id, mode);
      permissionMenuOpen = false;
    } catch (error) {
      sendError = String(error).replace(/^Error:\s*/, "");
    } finally {
      permissionMenuSaving = false;
    }
  }

  async function requestSettingsTakeover() {
    controlsOpen = false;
    permissionMenuOpen = false;
    sendError = "";
    takeoverIntent = "settings";
    takeoverConfirm = true;
    await tick();
    takeoverAcceptButton?.focus();
  }

  $effect(() => {
    if (codexCliOwnsSettings) {
      controlsOpen = false;
      permissionMenuOpen = false;
    }
  });

  // Plan mode no longer has a button, so its state is read when the conversation opens.
  let loadedCollaborationSessionId = "";
  $effect(() => {
    if (session.agent !== "codex" || session.controlOrigin !== "lume" || session.id === loadedCollaborationSessionId) return;
    loadedCollaborationSessionId = session.id;
    void getSessionCollaborationMode(session.id).then((mode) => { collaborationMode = mode; }).catch(() => undefined);
  });

  // Each conversation reads its mode once; opening the menu refreshes it.
  $effect(() => {
    if (!supportsPermissionPicker || session.id === loadedPermissionSessionId) return;
    loadedPermissionSessionId = session.id;
    sessionPermission = null;
    permissionMenuOpen = false;
    void loadSessionPermission();
  });

  // Oh My Pi answers once or not at all; a Claude plan is approved or kept in planning.
  const permissionButtons = $derived.by((): PermissionAction[] => {
    const actions: PermissionAction[] = session.permissionProfile.availableActions;
    const available = session.agent === "omp" ? actions.filter((action) => action === "allow_once" || action === "deny") : actions;
    return pendingPermission ? permissionChoices(pendingPermission.kind, available) : available;
  });

  function permissionActionLabel(action: PermissionAction) {
    const planLabel = pendingPermission ? planChoiceLabel(pendingPermission.kind, action, tr) : null;
    if (planLabel) return planLabel;
    if (session.agent === "omp" && action === "allow_once") return tr("Allow once", "Permitir uma vez");
    return {
      allow_once: tr("Allow", "Permitir"),
      allow_session: tr("Allow for this session", "Permitir nesta sessão"),
      deny: tr("Deny", "Recusar"),
      open_source: tr("Open source", "Abrir origem"),
    }[action];
  }

  async function resolvePermission(action: PermissionAction) {
    const request = pendingPermission;
    if (!request || permissionBusy) return;
    permissionBusy = true;
    permissionAction = action;
    sendError = "";
    let answered = false;
    try {
      if (action === "open_source") await openSessionSource(session.id);
      else {
        await decidePermission(session.id, request.id, action);
        answered = true;
      }
    } catch (error) {
      const message = String(error).replace(/^Error:\s*/, "");
      // The request is already gone (answered elsewhere, expired, or a new turn began): the card goes away on
      // its own once the sessions are sent again, so there is nothing to report.
      if (!/não possui uma permissão pendente|permissão não corresponde/.test(message)) sendError = message;
    } finally {
      if (answered && pendingPermission?.id === request.id) {
        // The card stays until the session drops the request; the buttons keep loading meanwhile so
        // the same request cannot be answered twice.
        answeredPermissionId = request.id;
        window.clearTimeout(answeredPermissionTimer);
        answeredPermissionTimer = window.setTimeout(clearPermissionBusy, 8_000);
      } else {
        clearPermissionBusy();
      }
    }
  }

  function clearPermissionBusy() {
    window.clearTimeout(answeredPermissionTimer);
    answeredPermissionId = null;
    permissionBusy = false;
    permissionAction = null;
  }

  let answeredPermissionId: string | null = null;
  let answeredPermissionTimer = 0;
  $effect(() => {
    const current = pendingPermission?.id ?? null;
    if (answeredPermissionId && current !== answeredPermissionId) clearPermissionBusy();
  });

  async function submitQuestionAnswers(answers: QuestionAnswer[]) {
    if (!pendingQuestion || questionSending) return;
    questionSending = true;
    sendError = "";
    try {
      await answerQuestion(session.id, pendingQuestion.id, answers);
      questionSelections = {};
    } catch (error) {
      sendError = String(error).replace(/^Error:\s*/, "");
    } finally {
      questionSending = false;
    }
  }

  async function chooseQuestionOption(questionId: string, label: string) {
    if (!pendingQuestion) return;
    questionSelections = { ...questionSelections, [questionId]: label };
    if (pendingQuestion.questions.length === 1) {
      await submitQuestionAnswers([{ questionId, answers: [label] }]);
    }
  }

  async function submitSelectedQuestionAnswers() {
    if (!pendingQuestion) return;
    const answers = pendingQuestion.questions
      .filter((question: InteractiveQuestion) => questionSelections[question.id])
      .map((question: InteractiveQuestion) => ({ questionId: question.id, answers: [questionSelections[question.id]] }));
    if (answers.length !== pendingQuestion.questions.length) {
      sendError = tr("Choose one option for each question.", "Escolha uma opção para cada pergunta.");
      return;
    }
    await submitQuestionAnswers(answers);
  }

  async function loadPromptHistory() {
    if (promptHistoryLoaded || !session.nativeSessionId) return;
    promptHistoryLoaded = true;
    const requestedSessionId = session.id;
    const prompts: WorkspacePromptIndexEntry[] = [];
    let cursor: WorkspacePromptIndexEntry | undefined;
    let hasMore = true;
    try {
      // Ten pages (300 prompts) reach back further than anyone scrolls with the arrows.
      for (let page = 0; page < 10 && hasMore; page += 1) {
        const result = await loadWorkspacePromptIndexPage(requestedSessionId, cursor?.createdAt, cursor?.id);
        prompts.push(...result.prompts);
        cursor = result.prompts.at(-1);
        hasMore = result.hasMore && Boolean(cursor);
      }
    } catch {
      promptHistoryLoaded = false;
      return;
    }
    if (session.id !== requestedSessionId) return;
    promptHistory = { ...promptHistory, entries: historyEntries(prompts.map((entry) => entry.detail)) };
    promptHistoryHasMore = hasMore;
  }

  function resetPromptHistory() {
    promptHistory = emptyPromptHistory();
    promptHistoryLoaded = false;
    promptHistoryHasMore = false;
  }

  async function browsePromptHistory(direction: 1 | -1) {
    if (direction === 1) await loadPromptHistory();
    const step = stepPromptHistory(promptHistory, direction, prompt);
    if (!step) return;
    promptHistory = step.history;
    prompt = step.text;
    closeMention();
    slashMenuDismissed = true;
    await tick();
    promptInput?.setCaretOffset(prompt.length);
  }

  function closeMention() {
    mentionRequest += 1;
    activeMention = null;
    mentionResults = [];
    noteResults = [];
    mentionIndex = 0;
  }

  /** Search all notes; the current project's matches appear first. */
  async function refreshNoteMention(query: string, request: number) {
    try {
      const filters = { query: query.trim(), ...(session.remote ? { sessionId: session.id } : {}) };
      const [projectNotes, allNotes] = await Promise.all([
        !session.remote && session.workingDirectory ? listNotes({ ...filters, project: session.workingDirectory }) : Promise.resolve([]),
        listNotes(filters),
      ]);
      if (request !== mentionRequest) return;
      noteResults = noteMentionResults(projectNotes, allNotes, attachedNotes.map((note) => note.id));
      mentionResults = [];
      mentionIndex = 0;
    } catch {
      if (request === mentionRequest) noteResults = [];
    }
  }

  function mentionTokenEnd(text: string, caret: number): number {
    const rest = text.slice(caret);
    const trailing = /^[^\s]*/.exec(rest)?.[0] ?? "";
    return caret + trailing.length;
  }

  async function selectNote(note: SessionNote) {
    if (!activeMention || !promptInput) return;
    const caret = promptInput.getCaretOffset();
    const tokenEnd = mentionTokenEnd(prompt, caret);
    promptInput.replaceRange(activeMention.start, tokenEnd, "");
    if (attachedNotes.length < 4) attachedNotes = [...attachedNotes, note];
    closeMention();
    await tick();
    promptInput?.focus();
  }

  /** Starts a note search (`#note:` or configured file trigger) at the caret, from the composer's menu. */
  async function startNoteMention() {
    plusMenuOpen = false;
    const caret = promptInput?.getCaretOffset() ?? prompt.length;
    const spacer = caret > 0 && !/\s$/.test(prompt.slice(0, caret)) ? " " : "";
    const token = `${triggers.files}note:`;
    promptInput?.replaceRange(caret, caret, `${spacer}${token}`);
    await tick();
    promptInput?.focus();
    void refreshMention();
  }

  function insertInlineChatChip(target: HubSession, range?: { start: number; end: number }) {
    if (target.id === session.id || !promptInput) return;
    const name = target.sessionName?.trim() || target.project || target.agentLabel;
    const handle = chatMentionHandle(name);
    const seed = target.nativeSessionId || target.sessionName || target.id;
    const chipData: Omit<InlineChatChip, "id"> = {
      kind: "chat",
      sessionId: target.id,
      name,
      seed,
      handle,
      agent: target.agent,
      mode: "auto",
    };
    if (range) {
      promptInput.insertChipAtRange(range.start, range.end, chipData);
    } else {
      promptInput.insertChipAtCaret(chipData);
    }
    if (!seenFeatureTips.has("chats")) {
      floatingFeatureTip = "chats";
    }
  }

  async function selectChatMention(entry: { candidate: HubSession; name: string; handle: string; seed: string }) {
    if (!activeMention || !promptInput) return;
    const caret = promptInput.getCaretOffset();
    const tokenEnd = mentionTokenEnd(prompt, caret);
    insertInlineChatChip(entry.candidate, { start: activeMention.start, end: tokenEnd });
    closeMention();
    await tick();
    promptInput?.focus();
  }

  function draggedSessionIdFromEvent(event: DragEvent): string | null {
    const id = draggingSessionId
      ?? (event.dataTransfer?.types.includes("text/x-lume-session")
        ? event.dataTransfer.getData("text/x-lume-session")
        : null);
    if (!id || id === session.id) return null;
    return sessionPool.some((candidate) => candidate.id === id) ? id : null;
  }

  function handleComposerDragOver(event: DragEvent) {
    const sourceId = draggedSessionIdFromEvent(event);
    if (!sourceId) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "copy";
    if (!composerDropActive) {
      composerDropActive = true;
      onComposerDragOver?.(true);
    }
  }

  function handleComposerDragLeave(event: DragEvent) {
    if (!composerDropActive) return;
    const next = event.relatedTarget;
    if (next instanceof Node && composerElement?.contains(next)) return;
    composerDropActive = false;
    onComposerDragOver?.(false);
  }

  function handleComposerDrop(event: DragEvent) {
    const sourceId = draggedSessionIdFromEvent(event);
    if (!sourceId) return;
    event.preventDefault();
    event.stopPropagation();
    const target = sessionPool.find((candidate) => candidate.id === sourceId);
    if (target) insertInlineChatChip(target);
    composerDropActive = false;
    onComposerDragOver?.(false);
    onDropSessionMention?.();
  }

  async function handleConfirmHandoff(handoff: ChatHandoffRecord, edited?: string) {
    if (handoffActionBusy) return;
    handoffActionBusy = handoff.id;
    sendError = "";
    try {
      await confirmChatHandoff(handoff.id, edited);
      actionNotice = tr(`Sent to ${handoff.targetName}`, `Enviado para ${handoff.targetName}`);
    } catch (error) {
      sendError = String(error).replace(/^Error:\s*/, "");
    } finally {
      handoffActionBusy = null;
    }
  }

  async function handleDismissHandoff(handoff: ChatHandoffRecord) {
    if (handoffActionBusy) return;
    handoffActionBusy = handoff.id;
    try {
      await dismissChatHandoff(handoff.id);
    } catch (error) {
      sendError = String(error).replace(/^Error:\s*/, "");
    } finally {
      handoffActionBusy = null;
    }
  }

  async function refreshMention(caretOverride?: number) {
    const caret = caretOverride ?? promptInput?.getCaretOffset() ?? prompt.length;
    const mention = promptInput ? mentionAtCaret(prompt, caret, triggers) : null;
    if (!mention) {
      if (activeMention) closeMention();
      return;
    }
    if (
      activeMention?.kind === mention.kind
      && activeMention.start === mention.start
      && activeMention.query === mention.query
    ) return;
    activeMention = mention;
    const request = ++mentionRequest;
    const noteQuery = noteMentionQuery(mention);
    if (noteQuery !== null) {
      await refreshNoteMention(noteQuery, request);
      return;
    }
    noteResults = [];
    if (mention.kind === "chat") {
      mentionResults = [];
      mentionIndex = 0;
      return;
    }
    try {
      const results = await searchSessionPaths(session.id, mention.query);
      if (request !== mentionRequest) return;
      mentionResults = results;
      mentionIndex = 0;
    } catch {
      if (request === mentionRequest) mentionResults = [];
    }
  }

  async function selectMention(result: PathMention) {
    if (!activeMention || !promptInput) return;
    const caret = promptInput.getCaretOffset();
    const tokenEnd = mentionTokenEnd(prompt, caret);
    if (result.isDirectory) {
      // A folder stays editable so the user can drill deeper into its contents, or press Space to pin it as a folder chip.
      promptInput.replaceRange(activeMention.start, tokenEnd, `${activeMention.trigger}${result.path}`);
      closeMention();
      await tick();
      promptInput?.focus();
      void refreshMention();
      return;
    }
    promptInput.insertChipAtRange(activeMention.start, tokenEnd, {
      kind: "file",
      path: result.path,
      isDirectory: false,
    });
    closeMention();
    await tick();
    promptInput?.focus();
  }

  async function revealSelectedMention() {
    await tick();
    mentionMenu?.querySelector<HTMLElement>(`[data-mention-index="${mentionIndex}"]`)?.scrollIntoView({ block: "nearest" });
  }

  function handlePromptClick(event: MouseEvent) {
    const input = promptInput;
    if (input && (event.ctrlKey || event.metaKey)) {
      const sel = input.getSelectionOffsets();
      if (sel.start === sel.end) {
        const href = linkAtIndex(prompt, sel.start);
        if (href) {
          event.preventDefault();
          void openUrl(href).catch(() => window.open(href, "_blank", "noopener,noreferrer"));
          return;
        }
      }
    }
    void refreshMention();
  }

  /** In a `#` folder mention the left arrow goes up a folder, the way Enter went into one. */
  async function leaveMentionFolder() {
    const input = promptInput;
    if (!input || !activeMention) return false;
    const caret = input.getCaretOffset();
    const up = parentMention(prompt, caret, activeMention);
    if (!up) return false;
    const prefixLen = activeMention.trigger.length;
    const tokenEnd = activeMention.start + prefixLen + activeMention.query.length;
    const parentPath = up.text.slice(activeMention.start + prefixLen, up.caret);
    input.replaceRange(activeMention.start + prefixLen, tokenEnd, parentPath);
    closeMention();
    await tick();
    input.focus();
    void refreshMention();
    return true;
  }

  function handleComposerKeydown(event: KeyboardEvent) {
    const sel = promptInput?.getSelectionOffsets() ?? { start: prompt.length, end: prompt.length };
    const collapsed = sel.start === sel.end;

    if (
      activeMention && event.key === "ArrowLeft"
      && !event.shiftKey && !event.altKey && !event.metaKey && !event.ctrlKey && !event.isComposing
      && collapsed
      && parentMention(prompt, sel.start, activeMention)
    ) {
      event.preventDefault();
      void leaveMentionFolder();
      return;
    }

    // Pressing Space right after `#folder/` turns the folder reference into a highlighted inline folder chip.
    if (
      activeMention && activeMention.kind === "file"
      && activeMention.query.endsWith("/") && activeMention.query.length > 1
      && event.key === " " && !event.ctrlKey && !event.metaKey && !event.altKey && !event.isComposing
      && collapsed && promptInput
    ) {
      event.preventDefault();
      const tokenEnd = mentionTokenEnd(prompt, sel.start);
      promptInput.insertChipAtRange(activeMention.start, tokenEnd, {
        kind: "file",
        path: activeMention.query,
        isDirectory: true,
      });
      closeMention();
      return;
    }

    if (activeMention && noteResults.length) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        mentionIndex = (mentionIndex + (event.key === "ArrowDown" ? 1 : -1) + noteResults.length) % noteResults.length;
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        closeMention();
        return;
      }
      if ((event.key === "Enter" || event.key === "Tab") && !event.shiftKey && !event.isComposing) {
        event.preventDefault();
        void selectNote(noteResults[Math.min(mentionIndex, noteResults.length - 1)]);
        return;
      }
    }
    if (activeMention && chatMentionResults.length) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const direction = event.key === "ArrowDown" ? 1 : -1;
        mentionIndex = (mentionIndex + direction + chatMentionResults.length) % chatMentionResults.length;
        void revealSelectedMention();
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        closeMention();
        return;
      }
      if ((event.key === "Enter" || event.key === "Tab") && !event.shiftKey && !event.isComposing) {
        event.preventDefault();
        void selectChatMention(chatMentionResults[Math.min(mentionIndex, chatMentionResults.length - 1)]);
        return;
      }
    }
    if (activeMention && mentionResults.length) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const direction = event.key === "ArrowDown" ? 1 : -1;
        mentionIndex = (mentionIndex + direction + mentionResults.length) % mentionResults.length;
        void revealSelectedMention();
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        closeMention();
        return;
      }
      if ((event.key === "Enter" || event.key === "Tab") && !event.shiftKey && !event.isComposing) {
        event.preventDefault();
        void selectMention(mentionResults[Math.min(mentionIndex, mentionResults.length - 1)]);
        return;
      }
    }
    const slashCommands = filteredSlashCommands;
    if (slashCommands.length) {
      if (event.key === "ArrowDown" || event.key === "ArrowUp") {
        event.preventDefault();
        const direction = event.key === "ArrowDown" ? 1 : -1;
        slashCommandIndex = (slashCommandIndex + direction + slashCommands.length) % slashCommands.length;
        void revealSelectedSlashCommand();
        return;
      }
      if (event.key === "Escape") {
        event.preventDefault();
        event.stopPropagation();
        slashMenuDismissed = true;
        return;
      }
      if ((event.key === "Enter" || event.key === "Tab") && !event.shiftKey && !event.isComposing) {
        event.preventDefault();
        void selectSlashCommand(slashCommands[Math.min(slashCommandIndex, slashCommands.length - 1)]);
        return;
      }
    }
    if ((event.key === "ArrowUp" || event.key === "ArrowDown") && !event.shiftKey && !event.altKey && !event.metaKey && !event.ctrlKey && !event.isComposing) {
      const direction = event.key === "ArrowUp" ? 1 : -1;
      const browsing = promptHistory.index >= 0;
      if (collapsed && (direction === 1 || browsing) && caretOnEdgeLine(prompt, sel.start, direction)) {
        event.preventDefault();
        void browsePromptHistory(direction);
        return;
      }
    }
    if (event.key !== "Enter" || event.shiftKey || event.isComposing) return;
    event.preventDefault();
    void sendPrompt();
  }

  function handlePromptInput(_text?: string, caret?: number) {
    slashCommandIndex = 0;
    slashMenuDismissed = false;
    if (promptHistory.index >= 0) promptHistory = { ...promptHistory, index: -1, draft: "" };
    void refreshMention(caret);
  }

  async function previewLocalImage(path: string) {
    return createImagePreview(await readLocalImageDataUrl(path), language);
  }

  async function chooseAttachments() {
    if (!canAttach || sending || takingControl || promptAttachments.length >= 4) return;
    sendError = "";
    try {
      const selected = await withNativeDialog(() => openDialog({ multiple: true, directory: false }));
      const paths = (Array.isArray(selected) ? selected : selected ? [selected] : [])
        .filter((path): path is string => typeof path === "string")
        .slice(0, 4 - promptAttachments.length);
      const prepared = await Promise.all(paths.map(async (path) => ({
        name: path.split(/[\\/]/).pop() || "file",
        mimeType: "",
        path,
        previewDataUrl: isImageAttachmentPath(path) ? await previewLocalImage(path) : "",
      })));
      promptAttachments = [...promptAttachments, ...prepared];
    } catch (reason) {
      sendError = String(reason).replace(/^Error:\s*/, "");
    }
  }

  async function pasteAttachments(event: ClipboardEvent) {
    if (!clipboardHasFile(event) && !clipboardHasImage(event) && !clipboardMayContainImage(event)) return;
    event.preventDefault();
    if (!canAttach || sending || takingControl) {
      sendError = tr(
        "Files can only be attached when this session can receive a prompt.",
        "Arquivos só podem ser anexados quando esta sessão puder receber um prompt.",
      );
      return;
    }
    sendError = "";
    try {
      let { files, paths } = collectClipboardFiles(event);
      if (!files.length && !paths.length) ({ files, paths } = await collectClipboardImages(event, language));
      const available = 4 - promptAttachments.length;
      const prepared: PromptAttachmentInput[] = [];
      for (const [index, file] of files.slice(0, available).entries()) {
        prepared.push(isImageAttachmentFile(file)
          ? await prepareClipboardImage(file, index, language)
          : await prepareClipboardFile(file, index, language));
      }
      for (const path of paths.slice(0, available - prepared.length)) {
        prepared.push({
          name: path.split(/[\\/]/).pop() || "file",
          mimeType: "",
          path,
          previewDataUrl: isImageAttachmentPath(path) ? await previewLocalImage(path) : "",
        });
      }
      promptAttachments = [...promptAttachments, ...prepared];
    } catch (reason) {
      sendError = String(reason).replace(/^Error:\s*/, "");
    }
  }

  function removeAttachment(index: number) {
    promptAttachments = promptAttachments.filter((_, current) => current !== index);
  }

  function pinToTail() {
    if (!followingTail || !conversationElement) return;
    conversationElement.scrollTop = 0;
  }

  function trackConversationScroll() {
    if (!conversationElement) return;
    if (!userScrolledAway) return;
    if (reattachOnScroll && conversationElement.scrollTop >= -2) {
      userScrolledAway = false;
      reattachOnScroll = false;
      followingTail = true;
    }
  }

  function stopFollowingTail() {
    userScrolledAway = true;
    reattachOnScroll = false;
    followingTail = false;
  }

  function handleConversationWheel(event: WheelEvent) {
    if (event.deltaY < 0) stopFollowingTail();
    else if (event.deltaY > 0 && userScrolledAway) reattachOnScroll = true;
  }

  function handleConversationTouchStart(event: TouchEvent) {
    touchStartY = event.touches[0]?.clientY ?? 0;
  }

  function handleConversationTouchMove(event: TouchEvent) {
    const currentY = event.touches[0]?.clientY ?? touchStartY;
    if (currentY > touchStartY + 4) stopFollowingTail();
    else if (currentY < touchStartY - 4 && userScrolledAway) reattachOnScroll = true;
    touchStartY = currentY;
  }

  function handleConversationKeydown(event: KeyboardEvent) {
    if (event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement) return;
    if (["ArrowUp", "PageUp", "Home"].includes(event.key) || (event.key === " " && event.shiftKey)) stopFollowingTail();
    if (["ArrowDown", "PageDown"].includes(event.key) || event.key === " ") reattachOnScroll = true;
    if (event.key === "End") {
      userScrolledAway = false;
      reattachOnScroll = false;
      followingTail = true;
      pinToTail();
    }
  }

  function handleConversationPointerDown(event: PointerEvent) {
    if (!conversationElement) return;
    const bounds = conversationElement.getBoundingClientRect();
    draggingScrollbar = event.clientX >= bounds.right - 20 && event.clientX <= bounds.right
      && event.clientY >= bounds.top && event.clientY <= bounds.bottom;
    if (draggingScrollbar) {
      stopFollowingTail();
      reattachOnScroll = true;
    }
  }

  function handleConversationPointerMove(event: PointerEvent) {
    if (draggingScrollbar && event.buttons === 1) trackConversationScroll();
  }

  async function revealEarlierMessages() {
    if (historyLoading) return;
    stopFollowingTail();
    historyError = "";
    if (hiddenCount > 0) {
      visibleFeedLimit += 60;
    } else {
      const earliest = olderCursor ?? (
        conversationActivities
          .filter((activity) => activity.kind === "prompt" || (activity.kind === "message" && activity.status !== "running"))
          .at(0) ?? conversationActivities.at(0)
      );
      if (!earliest) {
        historyHasMore = false;
        return;
      }
      const requestedSessionId = session.id;
      historyLoading = true;
      try {
        const page = await loadWorkspaceConversationPage(requestedSessionId, earliest.createdAt, earliest.id);
        if (session.id !== requestedSessionId) return;
        if (page.activities.length) {
          olderActivities = [...page.activities, ...olderActivities];
          olderCursor = { createdAt: page.activities[0].createdAt, id: page.activities[0].id };
          visibleFeedLimit += 60;
        }
        historyHasMore = page.hasMore;
      } catch (error) {
        if (session.id === requestedSessionId) historyError = String(error).replace(/^Error:\s*/, "");
      } finally {
        historyLoading = false;
      }
    }
  }

  async function loadOlderPromptIndex() {
    if (promptIndexLoading || !session.nativeSessionId || (promptIndexInitialized && !promptIndexHasMore)) return;
    const requestedSessionId = session.id;
    promptIndexLoading = true;
    promptIndexError = "";
    try {
      const page = await loadWorkspacePromptIndexPage(
        requestedSessionId,
        promptIndexCursor?.createdAt,
        promptIndexCursor?.id,
      );
      if (session.id !== requestedSessionId) return;
      indexedPrompts = [...indexedPrompts, ...page.prompts];
      const oldest = page.prompts.at(-1);
      if (oldest) promptIndexCursor = { createdAt: oldest.createdAt, id: oldest.id };
      promptIndexHasMore = page.hasMore && Boolean(oldest);
      promptIndexInitialized = true;
    } catch (error) {
      if (session.id === requestedSessionId) promptIndexError = String(error).replace(/^Error:\s*/, "");
    } finally {
      if (session.id === requestedSessionId) promptIndexLoading = false;
    }
  }

  async function loadPromptSearch(reset = false, generation = promptSearchGeneration) {
    const query = normalizedPromptSearch;
    if (!query || (!reset && (promptSearchLoading || !promptSearchHasMore))) return;
    const requestedSessionId = session.id;
    const requestedQuery = query;
    const cursor = reset ? null : promptSearchCursor;
    promptSearchLoading = true;
    promptIndexError = "";
    try {
      const page = await loadWorkspacePromptIndexPage(
        requestedSessionId,
        cursor?.createdAt,
        cursor?.id,
        requestedQuery,
      );
      if (session.id !== requestedSessionId || normalizedPromptSearch !== requestedQuery || generation !== promptSearchGeneration) return;
      promptSearchResults = reset ? page.prompts : [...promptSearchResults, ...page.prompts];
      const oldest = page.prompts.at(-1);
      promptSearchCursor = oldest ? { createdAt: oldest.createdAt, id: oldest.id } : cursor;
      promptSearchHasMore = page.hasMore && Boolean(oldest);
    } catch (error) {
      if (session.id === requestedSessionId && normalizedPromptSearch === requestedQuery && generation === promptSearchGeneration) {
        promptIndexError = String(error).replace(/^Error:\s*/, "");
      }
    } finally {
      if (session.id === requestedSessionId && normalizedPromptSearch === requestedQuery && generation === promptSearchGeneration) {
        promptSearchLoading = false;
      }
    }
  }

  function schedulePromptSearch() {
    if (promptSearchTimer) window.clearTimeout(promptSearchTimer);
    const generation = ++promptSearchGeneration;
    promptSearchResults = [];
    promptSearchCursor = null;
    promptSearchHasMore = false;
    promptIndexError = "";
    if (!normalizedPromptSearch) {
      promptSearchLoading = false;
      return;
    }
    promptSearchTimer = window.setTimeout(() => {
      promptSearchTimer = null;
      void loadPromptSearch(true, generation);
    }, 240);
  }

  function clearPromptSearch() {
    promptSearchQuery = "";
    schedulePromptSearch();
    promptSearchInputElement?.focus();
  }

  $effect(() => {
    const node = conversationContentElement;
    if (!node) return;
    node.addEventListener("pointerover", placeMessageTime);
    return () => node.removeEventListener("pointerover", placeMessageTime);
  });

  /** Puts a message's time at the height where the pointer came into its column; it stays there while the pointer moves. */
  function placeMessageTime(event: PointerEvent) {
    const target = event.target instanceof Element ? event.target : null;
    const gutter = target?.closest(".time-gutter");
    if (!gutter || (event.relatedTarget instanceof Node && gutter.contains(event.relatedTarget))) return;
    const row = gutter.closest<HTMLElement>(".conversation-row");
    if (!row) return;
    const rect = row.getBoundingClientRect();
    row.style.setProperty("--time-y", `${Math.max(12, Math.min(rect.height - 10, event.clientY - rect.top))}px`);
  }

  function togglePromptIndex() {
    promptIndexOpen = !promptIndexOpen;
    if (!promptIndexOpen) return;
    sourceEntryId = null;
    if (!promptIndexInitialized) void loadOlderPromptIndex();
    void tick().then(() => promptSearchInputElement?.focus());
  }

  function matchesIndexedPrompt(activity: SessionActivity, target: WorkspacePromptIndexEntry) {
    if (activity.kind !== "prompt") return false;
    if (activity.id === target.id) return true;
    const preview = cleanPromptTransport(target.detail);
    return Boolean(preview)
      && Math.abs(activity.createdAt - target.createdAt) < 60_000
      && cleanPromptTransport(activity.detail).startsWith(preview);
  }

  async function loadHistoryThroughPrompt(target: WorkspacePromptIndexEntry, requestedSessionId: string) {
    const earliest = olderCursor ?? (
      conversationActivities
        .filter((activity) => activity.kind === "prompt" || (activity.kind === "message" && activity.status !== "running"))
        .at(0) ?? conversationActivities.at(0)
    );
    if (!earliest || !session.nativeSessionId || historyHasMore === false) return;
    let cursor = { createdAt: earliest.createdAt, id: earliest.id };
    let collected: SessionActivity[] = [];
    let more = true;
    historyLoading = true;
    try {
      while (more && session.id === requestedSessionId) {
        const page = await loadWorkspaceConversationPage(requestedSessionId, cursor.createdAt, cursor.id);
        if (session.id !== requestedSessionId) return;
        more = page.hasMore && page.activities.length > 0;
        if (!page.activities.length) break;
        collected = [...page.activities, ...collected];
        cursor = { createdAt: page.activities[0].createdAt, id: page.activities[0].id };
        if (page.activities.some((activity) => matchesIndexedPrompt(activity, target))) break;
      }
      if (session.id !== requestedSessionId) return;
      if (collected.length) {
        olderActivities = [...collected, ...olderActivities];
        olderCursor = cursor;
      }
      historyHasMore = more;
    } finally {
      if (session.id === requestedSessionId) historyLoading = false;
    }
  }

  async function jumpToPrompt(target: WorkspacePromptIndexEntry) {
    if (jumpingToPromptId || historyLoading) return;
    const requestedSessionId = session.id;
    jumpingToPromptId = target.id;
    promptIndexError = "";
    stopFollowingTail();
    try {
      let match = timeline.findIndex((item) => item.kind === "entry" && matchesIndexedPrompt(item.entry.activity, target));
      if (match < 0) {
        await loadHistoryThroughPrompt(target, requestedSessionId);
        await tick();
        match = timeline.findIndex((item) => item.kind === "entry" && matchesIndexedPrompt(item.entry.activity, target));
      }
      if (session.id !== requestedSessionId) return;
      if (match >= 0) {
        visibleFeedLimit = Math.max(visibleFeedLimit, timeline.length - match);
        await tick();
        const matchingItem = timeline[match];
        const activityId = matchingItem.kind === "entry" ? matchingItem.entry.activity.id : target.id;
        const row = [...(conversationContentElement?.querySelectorAll<HTMLElement>("[data-prompt-id]") ?? [])]
          .find((element) => element.dataset.promptId === activityId);
        if (row && conversationElement) {
          const top = row.getBoundingClientRect().top - conversationElement.getBoundingClientRect().top;
          conversationElement.scrollTop += top - 24;
          activePromptId = activityId;
          row.focus({ preventScroll: true });
          promptIndexOpen = false;
          return;
        }
      }
      if (session.id === requestedSessionId) {
        promptIndexError = tr("This prompt could not be found in the available history.", "Este prompt não foi encontrado no histórico disponível.");
      }
    } catch (error) {
      if (session.id === requestedSessionId) promptIndexError = String(error).replace(/^Error:\s*/, "");
    } finally {
      if (session.id === requestedSessionId) jumpingToPromptId = null;
    }
  }

  // The Inspector's metrics and the notes ask for prompts by token sample or activity id.
  let handledPromptJump = 0;
  $effect(() => {
    const request = promptJump;
    if (!request || request.sessionId !== session.id || request.nonce === handledPromptJump) return;
    handledPromptJump = request.nonce;
    void resolveAndJump(request);
  });

  async function resolveAndJump(request: PromptJumpRequest) {
    const requestedSessionId = session.id;
    const prompts: WorkspacePromptIndexEntry[] = conversationActivities
      .filter((activity) => activity.kind === "prompt")
      .map((activity) => ({ id: activity.id, createdAt: activity.createdAt, detail: activity.detail ?? "" }));
    let target = resolvePromptJump(request, [...prompts, ...indexedPrompts]);
    // Older prompts are read from the index a page at a time until one fits or none can.
    let cursor: WorkspacePromptIndexEntry | undefined;
    let oldest = Math.min(...prompts.map((prompt) => prompt.createdAt));
    for (let page = 0; !target && session.nativeSessionId && page < 10 && promptJumpNeedsOlder(request, Number.isFinite(oldest) ? oldest : undefined); page += 1) {
      try {
        const result = await loadWorkspacePromptIndexPage(requestedSessionId, cursor?.createdAt, cursor?.id);
        if (session.id !== requestedSessionId) return;
        prompts.push(...result.prompts);
        target = resolvePromptJump(request, prompts);
        cursor = result.prompts.at(-1);
        if (!cursor || !result.hasMore) break;
        oldest = Math.min(oldest, cursor.createdAt);
      } catch { break; }
    }
    if (session.id !== requestedSessionId) return;
    if (target) await jumpToPrompt(target);
    else promptIndexError = tr("This prompt could not be found in the available history.", "Este prompt não foi encontrado no histórico disponível.");
  }

  function scrollToLatest() {
    userScrolledAway = false;
    reattachOnScroll = false;
    followingTail = true;
    pinToTail();
  }

  function toggleFileSummary(id: string) {
    expandedFileSummaries = expandedFileSummaries.includes(id)
      ? expandedFileSummaries.filter((value) => value !== id)
      : [...expandedFileSummaries, id];
  }

  // A right click on an empty part of the chat opens the same menu as the agent's row in the sidebar. Text, links,
  // code, images and the composer keep their own menus.
  function openAgentMenuOnEmptySpace(event: MouseEvent) {
    if (!onContextMenu || event.defaultPrevented) return;
    const target = event.target instanceof Element ? event.target : null;
    if (!target) return;
    if (target.closest("a, button, input, textarea, select, pre, code, img, video, summary, [contenteditable='true'], [role='dialog'], [role='menu'], .markdown-content, .user-message, .agent-message, .composer, .find-bar, .github-ref-panel, .changed-files, .workspace-event-trace")) return;
    if (window.getSelection()?.toString()) return;
    event.preventDefault();
    onContextMenu(event.clientX, event.clientY);
  }

  function motionDuration(duration: number) {
    return typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : duration;
  }
</script>

<article
  bind:this={paneElement}
  oncontextmenu={openAgentMenuOnEmptySpace}
  class:focused
  class:has-environments={hasEnvironments}
  class="session-pane status-{session.status}"
  data-workspace-pane={session.id}
  style:--workspace-chat-font-adjust={`${(textZoom - 1) * 9}px`}
  style:--workspace-chat-small-adjust={`${(textZoom - 1) * 8}px`}
  style:--workspace-chat-tiny-adjust={`${(textZoom - 1) * 7}px`}
  tabindex="-1"
  onpointerdown={() => onFocus?.()}
  onfocusin={() => onFocus?.()}
>
  <SystemBannerStack items={systemBanners} contained {language} dismissLabel={tr("Dismiss", "Fechar")} />
  {#if header}
  <header
    class="pane-header"
    role="group"
    aria-label={tr("Session header", "Cabeçalho da sessão")}
  >
    <span class="agent-mark"><ThreadAvatar seed={session.nativeSessionId || session.sessionName || session.id} label={sessionName()} size={38} /></span>
    <span class="pane-identity">
      <span class="pane-title-row"><strong>{sessionName()}</strong>{#if session.remote}<RemoteComputerBadge computer={session.remote.computer} size="medium" />{/if}</span>
      <small title={session.workingDirectory}><BrandIcon name={session.agent} size={10} />{session.source === "web" ? session.agentLabel : `${session.agentLabel} · ${session.project}`}{#if session.forkedFrom}<span class="fork-mark" title={tr(`Forked from conversation ${session.forkedFrom.slice(0, 8)}`, `Fork da conversa ${session.forkedFrom.slice(0, 8)}`)}><LumeIcon name="fork" size={10} />{tr("Fork", "Fork")}</span>{/if}</small>
      {#if visible && onOpenRepository}<SessionRepositoryBadge {session} {language} onOpen={onOpenRepository} />{/if}
    </span>
    {#if session.controlOrigin === "external"}
      <span class="source-badge" title={sourceLabel()} aria-label={sourceLabel()}>
        <BrandIcon name={sourceIcon()} size={11} />
        <span class="badge-label">{sourceLabel()}</span>
      </span>
    {/if}
    <span class="status-badge status-{waitingForSubagents ? 'subagents' : session.status}" title={presentedStatus} aria-label={presentedStatus}><i></i><span class="badge-label">{presentedStatus}</span></span>
      <div class="pane-actions">
        {#if session.promptTokenUsage?.length}<ChatUsageButton usage={session.promptTokenUsage} {language} />{/if}
        {#if archivedAgentAlerts.length}
          <div class="agent-alerts" bind:this={alertsRoot}>
            <button
              class:active={alertMenuOpen}
              class="agent-alert-trigger"
              type="button"
              title={tr("Session alerts", "Alertas da sessão")}
              aria-label={tr(`${agentAlerts.length} session alerts`, `${agentAlerts.length} alertas da sessão`)}
              aria-expanded={alertMenuOpen}
              onclick={() => (alertMenuOpen = !alertMenuOpen)}
            >
              <LumeIcon name="warning" size={17} strokeWidth={1.8} />
              <span>{agentAlerts.length}</span>
            </button>
            {#if alertMenuOpen}
              <section class="agent-alert-menu" aria-label={tr("Session alerts", "Alertas da sessão")}>
                <header><strong>{tr("Session alerts", "Alertas da sessão")}</strong><small>{agentAlerts.length}</small></header>
                <div>
                  {#each agentAlerts as alert (alert.id)}
                    <article class="tone-{alert.tone}">
                      <span><LumeIcon name="warning" size={13} strokeWidth={1.9} /></span>
                      <p>{alert.message}</p>
                    </article>
                  {/each}
                </div>
              </section>
            {/if}
          </div>
        {/if}
        <button
          class:active={promptIndexOpen}
          type="button"
          title={tr("Browse prompts", "Navegar pelos prompts")}
          aria-label={tr("Browse prompts", "Navegar pelos prompts")}
          aria-expanded={promptIndexOpen}
          aria-controls={`workspace-prompt-index-${session.id}`}
          onclick={togglePromptIndex}
        ><WorkspaceChatIcon name="prompts" size={18} active={promptIndexOpen} /></button>
        {#if closable}
        <button type="button" title={tr("Close pane", "Fechar painel")} aria-label={tr("Close pane", "Fechar painel")} onclick={onClose}>
          <WorkspaceChatIcon name="close" size={18} />
        </button>
        {/if}
      </div>
  </header>
  {/if}

  {#if workflow}
    <WorkflowChatStrip presence={workflow} {session} {language} onAction={onWorkflowAction ? (action) => onWorkflowAction(workflow, action) : undefined} onOpen={onOpenWorkflow ? () => onOpenWorkflow(workflow.workflowId) : undefined} />
  {/if}

  {#if subagents.length}
    <div class="portal-anchor"><SubagentPortals {session} children={subagents} {language} /></div>
  {/if}

  <WorkspaceWorkBookmarks {session} {language} hasSubagents={subagents.length > 0} />

  {#if ghRefOpen}
    <aside class="github-ref-panel" aria-label={tr("GitHub preview", "Prévia do GitHub")} transition:fly={{ y: -6, duration: 140 }}>
      <header>
        <LumeIcon name={ghRef?.kind === "issue" ? "issue" : "pull-request"} size={15} />
        <strong>{ghRef?.owner ? `${ghRef.owner}/${ghRef.repo}#${ghRef.number}` : tr("GitHub", "GitHub")}</strong>
        <button type="button" disabled={ghRefLoading} title={tr("Refresh", "Atualizar")} aria-label={tr("Refresh", "Atualizar")} onclick={() => { const match = /github\.com\/([\w.-]+)\/([\w.-]+)\/(?:pull|issues)\/(\d+)/.exec(ghRefLink); if (match) void showGitHubReference(match[1], match[2], Number(match[3]), ghRefLink, true); }}><LumeIcon name="refresh" size={13} /></button>
        <button type="button" title={tr("Close", "Fechar")} aria-label={tr("Close", "Fechar")} onclick={closeGitHubReference}><LumeIcon name="close" size={13} /></button>
      </header>
      {#if ghRefLoading && !ghRef}
        <div class="github-ref-skel" role="status" aria-busy="true" aria-label={tr("Reading from GitHub…", "Lendo do GitHub…")}>
          <span class="lume-skel" style="width: 78%; height: 14px;"></span>
          <div class="github-ref-skel-row">
            <span class="lume-skel lume-skel-pill" style="width: 58px; height: 18px;"></span>
            <span class="lume-skel" style="width: 72px; height: 11px;"></span>
            <span class="lume-skel" style="width: 96px; height: 11px;"></span>
          </div>
          <span class="lume-skel" style="width: 96%; height: 10px;"></span>
          <span class="lume-skel" style="width: 88%; height: 10px;"></span>
          <span class="lume-skel" style="width: 62%; height: 10px;"></span>
        </div>
      {:else if ghRef && ghRef.state === "connected"}
        <div class="github-ref-body">
          <h4>{ghRef.title}</h4>
          <div class="github-ref-meta">
            <span class="github-ref-status {ghRef.status}{ghRef.draft ? ' draft' : ''}">{ghStatusLabel(ghRef)}</span>
            {#if ghRef.author}<span>{ghRef.author}</span>{/if}
            {#if ghRef.kind === "pull_request" && ghRef.head}<span class="github-ref-branch">{ghRef.head} → {ghRef.base}</span>{/if}
          </div>
          {#if ghRef.kind === "pull_request"}
            <div class="github-ref-stats">
              <span><b class="added">+{ghRef.additions ?? 0}</b> <b class="removed">−{ghRef.deletions ?? 0}</b></span>
              <span>{tr(`${ghRef.changedFiles ?? 0} files`, `${ghRef.changedFiles ?? 0} arquivos`)}</span>
              {#if ghRef.checks}<span class="github-ref-check {String(ghRef.checks).toLowerCase()}">{({ SUCCESS: tr("Checks passing", "Checks passando"), FAILURE: tr("Checks failing", "Checks falhando"), ERROR: tr("Checks failing", "Checks falhando"), PENDING: tr("Checks running", "Checks rodando"), EXPECTED: tr("Checks waiting", "Checks aguardando") } as Record<string, string>)[ghRef.checks] ?? ghRef.checks}</span>{/if}
              {#if ghRef.review}<span>{({ APPROVED: tr("Approved", "Aprovado"), CHANGES_REQUESTED: tr("Changes requested", "Mudanças pedidas"), REVIEW_REQUIRED: tr("Review required", "Revisão necessária") } as Record<string, string>)[ghRef.review] ?? ghRef.review}</span>{/if}
            </div>
          {/if}
          {#if ghRef.labels?.length}<div class="github-ref-labels">{#each ghRef.labels as label (label.name)}<span style:--label={`#${label.color}`}>{label.name}</span>{/each}</div>{/if}
          {#if ghRef.body?.trim()}<div class="github-ref-text markdown-content">{@html renderSafeMarkdown(ghRef.body)}</div>{:else}<p class="github-ref-note">{tr("No description.", "Sem descrição.")}</p>{/if}
          <footer>
            <small>{tr(`${ghRef.comments ?? 0} comments`, `${ghRef.comments ?? 0} comentários`)}</small>
            <button type="button" onclick={() => ghRef?.url && void openGitHub(ghRef.url)}><LumeIcon name="external" size={12} />{tr("Open on GitHub", "Abrir no GitHub")}</button>
          </footer>
        </div>
      {:else if ghRef}
        <p class="github-ref-note" role="alert">{ghReferenceError(ghRef.state)}</p>
        <footer><span></span><button type="button" onclick={() => void openGitHub(ghRefLink)}><LumeIcon name="external" size={12} />{tr("Open on GitHub", "Abrir no GitHub")}</button></footer>
      {/if}
    </aside>
  {/if}

  {#if findOpen}
    <div class="find-bar" role="search" transition:fly={{ y: -6, duration: 140 }}>
      <LumeIcon name="search" size={14} />
      <input bind:this={findInput} bind:value={findQuery} type="text" spellcheck="false" autocomplete="off" placeholder={tr("Find in this chat", "Buscar neste chat")} aria-label={tr("Find in this chat", "Buscar neste chat")} oninput={onFindInput} onkeydown={onFindKeydown} />
      <span class="find-count" aria-live="polite">{findQuery.trim() ? (findCount ? `${findIndex + 1}/${findCount}${findCount >= findLimit ? "+" : ""}` : tr("No results", "Sem resultados")) : ""}</span>
      <button type="button" disabled={!findCount} title={tr("Previous (Shift+Enter)", "Anterior (Shift+Enter)")} aria-label={tr("Previous match", "Resultado anterior")} onclick={() => stepFind(-1)}><span class="flip"><LumeIcon name="chevron-down" size={14} /></span></button>
      <button type="button" disabled={!findCount} title={tr("Next (Enter)", "Próximo (Enter)")} aria-label={tr("Next match", "Próximo resultado")} onclick={() => stepFind(1)}><LumeIcon name="chevron-down" size={14} /></button>
      <button type="button" title={tr("Close (Esc)", "Fechar (Esc)")} aria-label={tr("Close search", "Fechar busca")} onclick={closeFind}><LumeIcon name="close" size={14} /></button>
    </div>
  {/if}

  <div class="conversation-shell" class:under-composer={!composerInIntroPosition} style:--composer-overlap={composerInIntroPosition ? "0px" : `${composerHeight}px`}>
  <div class="conversation" data-tour="conversation" role="region" aria-label={tr("Conversation", "Conversa")} bind:this={conversationElement} onscroll={trackConversationScroll}>
    <div class="conversation-content" bind:this={conversationContentElement}>
    {#if canLoadEarlier}
      <button class="load-earlier-chat" type="button" disabled={historyLoading} onclick={() => void revealEarlierMessages()}>
        <span class:loading={historyLoading} class="load-earlier-icon"><LumeIcon name="chevron-down" size={14} /></span>
        {historyLoading ? tr("Loading earlier messages…", "Carregando mensagens anteriores…") : tr("Load earlier messages", "Carregar mensagens anteriores")}
      </button>
    {/if}
    {#if historyLoading}
      <div class="chat-history-skel" aria-busy="true" aria-label={tr("Loading earlier messages…", "Carregando mensagens anteriores…")} transition:slide={{ duration: motionDuration(180), easing: cubicOut }}>
        <div class="chat-skel-user">
          <span class="lume-skel" style="width: 180px; height: 11px;"></span>
          <span class="lume-skel" style="width: 112px; height: 10px;"></span>
        </div>
        <div class="chat-skel-agent">
          <span class="lume-skel" style="width: 84%; height: 11px;"></span>
          <span class="lume-skel" style="width: 92%; height: 11px;"></span>
          <span class="lume-skel" style="width: 58%; height: 11px;"></span>
        </div>
      </div>
    {/if}
    {#each displayedFeed as feedItem (feedItem.id)}
      {#if feedItem.kind === "trace"}
        <div
          class="workspace-event-trace"
          data-tour="events"
          in:slide={{ duration: motionDuration(175), easing: cubicOut }}
          out:slide={{ duration: motionDuration(120), easing: cubicOut }}
        >
          <ActivityTraceGroup
            activities={feedItem.entries.map((entry) => entry.activity)}
            active={feedItem.id === activeTraceId}
            plain
            {language}
            workingDirectory={session.workingDirectory}
            {onOpenReview}
          />
        </div>
      {:else if feedItem.kind === "handoff"}
        {@const handoff = feedItem.handoff}
        <div class="conversation-row agent-row chat-handoff-row">
          <span class="time-gutter"><time>{time(handoff.createdAt || handoff.updatedAt)}</time></span>
          <div class="conversation-entry">
            <ChatHandoffCard
              {handoff}
              {language}
              busy={handoffActionBusy === handoff.id}
              onConfirm={handleConfirmHandoff}
              onDismiss={handleDismissHandoff}
              onOpenSession={onOpenSessionAlongside ?? onOpenSession}
              onSaveWorkflow={onSaveHandoffWorkflow}
            />
          </div>
        </div>
      {:else}
        {@const entry = feedItem.entry}
        {@const item = entry.activity}
        {@const changedFiles = filesByFinalResponse.get(entry.id) ?? []}
        {#if item.kind === "prompt" && (item.detail || item.attachments?.length)}
          <div class:targeted={activePromptId === item.id} class:outgoing-replacement={outgoingPrompts.some((outgoing) => !outgoing.flightComplete && outgoingMatches.get(outgoing.id) === item.id)} class="conversation-row user-row" data-prompt-id={item.id} tabindex="-1">
            <span class="time-gutter"><time>{time(item.createdAt)}</time></span>
            <div class="conversation-entry">
              {#if entry.sentDuringTurn || item.title === REMOTE_PROMPT_TITLE}
                <div class="prompt-tabs">
                  {#if item.title === REMOTE_PROMPT_TITLE}
                    <span class="during-turn-tab remote-origin-tab" title={tr("Sent from another computer connected to this one", "Enviada por outro computador conectado a este")}><LumeIcon name="server" size={10} />{tr("From the remote PC", "Pelo PC remoto")}</span>
                  {/if}
                  {#if entry.sentDuringTurn}
                    <span class="during-turn-tab" title={tr("Sent while the agent was still working", "Enviada enquanto o agente ainda trabalhava")}><LumeIcon name="send" size={10} />{tr("During the task", "Durante a tarefa")}</span>
                  {/if}
                </div>
              {/if}
              <section class="message user-message" class:with-tab={entry.sentDuringTurn || item.title === REMOTE_PROMPT_TITLE}>
                {#if item.detail && isQuestionAnswerId(item.id)}<QuestionAnswerCard text={item.detail} {language} />
                {:else if item.detail}<CollapsibleUserMessage text={item.detail} {language} {onOpenSession} {onOpenSessionAlongside} composerTriggers={triggers} knownChats={knownMessageChats} />{/if}
                {#if item.attachments?.length}
                  <div class="attachments">
                    {#each item.attachments as attachment}
                      {#if attachment.previewDataUrl || (attachment.path && isImageAttachmentPath(attachment.path))}
                        <AttachmentImage {attachment} {language} width={92} height={68} />
                      {:else if attachment.mimeType === attachedNoteMimeType}
                        <span class="note-chip" title={tr("Note sent with this prompt", "Nota enviada com este prompt")}><LumeIcon name="note" size={11} />{attachment.name}</span>
                      {:else}
                        <span title={attachment.name}>{attachment.name}</span>
                      {/if}
                    {/each}
                  </div>
                {/if}
              </section>
              {#if item.detail && session.nativeSessionId}
                <div class="prompt-actions">
                  <button type="button" title={tr("Save to note", "Salvar em nota")} aria-label={tr("Save prompt to note", "Salvar prompt em nota")} onclick={() => void saveToNote(item, item)}><LumeIcon name="bookmark" size={13} /></button>
                </div>
              {/if}
            </div>
          </div>
        {:else if item.kind === "message" && item.detail}
          {@const cleanDetail = stripLumeHandoffTags(item.detail, item.status === "running")}
          <div class="conversation-row agent-row">
            <span class="time-gutter"><time>{time(item.createdAt)}</time></span>
            <div class="conversation-entry">
              <section class="message agent-message">
                <div class="markdown-content"><StreamedMessage text={cleanDetail} animate={streamMessages && feedItem.id === newestMessageEntryId && (item.createdAt > paneOpenedAt || item.status === "running") && (item.status === "running" || !writtenTexts.has(writtenKey(cleanDetail)))} live={item.status === "running"} startFromBeginning={item.createdAt > paneOpenedAt} onstreaming={(active) => messageWriting(feedItem.id, active, cleanDetail)} render={(value) => renderMarkdown(entry.id, value)} /></div>
                <ResponseAttachments
                  text={cleanDetail}
                  attachments={item.attachments ?? []}
                  workingDirectory={session.workingDirectory}
                  sessionId={session.id}
                  {language}
                  onError={(error) => (sendError = error)}
                />
                {#if entry.isFinalResponse}
                  <footer class="response-footer">
                    <!-- An unknown duration says nothing useful, so it is left out. -->
                    {#if entry.durationMs !== undefined}<span class="response-duration">{`${tr("Worked for", "Trabalhou por")} ${formatAgentDuration(entry.durationMs)}`}</span>{/if}
                    <div class="final-actions" aria-label={tr("Response actions", "Ações da resposta")}>
                      <button type="button" title={tr("Copy response", "Copiar resposta")} aria-label={tr("Copy response", "Copiar resposta")} onclick={() => void copyResponse(cleanDetail)}><LumeIcon name="copy" size={14} /></button>
                      {#if session.nativeSessionId}
                        <button type="button" title={tr("Save to note", "Salvar em nota")} aria-label={tr("Save response to note", "Salvar resposta em nota")} onclick={() => void saveToNote(item, promptForEntry(entry))}><LumeIcon name="bookmark" size={14} /></button>
                      {/if}
                      <button class:active={sourceEntryId === entry.id} type="button" title={tr("View sources", "Visualizar fontes")} aria-label={tr("View sources", "Visualizar fontes")} aria-expanded={sourceEntryId === entry.id} onclick={() => { promptIndexOpen = false; sourceEntryId = sourceEntryId === entry.id ? null : entry.id; }}><LumeIcon name="sources" size={14} /></button>
                      {#if session.agent === "codex" && session.nativeSessionId && promptForEntry(entry)}
                        <button class:loading={forkingEntryId === entry.id} type="button" disabled={Boolean(forkingEntryId)} title={tr("Fork from this prompt", "Criar fork a partir deste prompt")} aria-label={tr("Fork from this prompt", "Criar fork a partir deste prompt")} onclick={() => void forkFromEntry(entry)}><LumeIcon name="fork" size={14} /></button>
                      {/if}
                    </div>
                  </footer>
                {/if}
              </section>
              {#if entry.isFinalResponse && changedFiles.length}
                {@const totalAdded = changedFiles.reduce((total, file) => total + file.added, 0)}
                {@const totalRemoved = changedFiles.reduce((total, file) => total + file.removed, 0)}
                <div class:open={expandedFileSummaries.includes(entry.id)} class="changed-files">
                  <button class="changed-files-toggle" type="button" aria-expanded={expandedFileSummaries.includes(entry.id)} onclick={() => toggleFileSummary(entry.id)}>
                    <LumeIcon name="file" size={14} />
                    <span>{tr(`${changedFiles.length} file${changedFiles.length === 1 ? "" : "s"} changed`, `${changedFiles.length} arquivo${changedFiles.length === 1 ? "" : "s"} alterado${changedFiles.length === 1 ? "" : "s"}`)}</span>
                    {#if !expandedFileSummaries.includes(entry.id) && (totalAdded > 0 || totalRemoved > 0)}
                      <b class="added"><RollingNumber value={totalAdded} prefix="+" /></b><b class="removed"><RollingNumber value={totalRemoved} prefix="-" /></b>
                    {/if}
                    <LumeIcon name="chevron-down" size={13} />
                  </button>
                  {#if expandedFileSummaries.includes(entry.id)}
                    <div class="changed-files-list" in:slide={{ duration: motionDuration(170), easing: cubicOut }} out:slide={{ duration: motionDuration(120), easing: cubicOut }}>
                      {#each changedFiles as file}
                        <button class="changed-file" type="button" title={tr(`Review ${file.path}`, `Revisar ${file.path}`)} onclick={() => onOpenReview?.(file.path)}>
                          <FileTypeIcon path={file.path} />
                          <span>{displayFileChangePath(file.path, projectRoots)}</span>
                          {#if file.added > 0 || file.removed > 0}<b class="added"><RollingNumber value={file.added} prefix="+" /></b><b class="removed"><RollingNumber value={file.removed} prefix="-" /></b>{/if}
                          <LumeIcon name="chevron-down" size={12} />
                        </button>
                      {/each}
                    </div>
                  {/if}
                </div>
              {/if}
            </div>
          </div>
        {:else if item.kind === "user_command"}
          <div class="conversation-row user-row">
            <span class="time-gutter"><time>{time(item.createdAt)}</time></span>
            <div class="conversation-entry">
              <UserCommandCard activity={item} {language} onSendToAgent={canCompose ? prefillComposer : undefined} />
            </div>
          </div>
        {:else if item.kind === "interrupt" || item.kind === "compact" || item.kind === "connection" || item.kind === "model_change"}
          <div class="conversation-row agent-row">
            <span class="time-gutter"><time>{time(item.createdAt)}</time></span>
            <div class="conversation-entry">
              {#if item.kind === "interrupt"}
                <ChatSeparatorNotice icon="stop" alert text={interruptNoticeText(item.detail, tr)} />
              {:else if item.kind === "model_change"}
                <ChatSeparatorNotice icon="settings" text={modelChangeNoticeText(item.detail, tr)} />
              {:else if item.kind === "connection"}
                <ChatSeparatorNotice icon="unplug" alert text={connectionNoticeText(item.detail, tr)} detail={item.detail} />
              {:else}
                <ChatSeparatorNotice icon="compact" text={compactNoticeText(tr)} />
              {/if}
            </div>
          </div>
        {:else if item.kind === "analysis" && item.detail}
          <div class="conversation-row agent-row">
            <span class="time-gutter"><time>{time(item.createdAt)}</time></span>
            <div class="conversation-entry">
              <section class="analysis-message">
                <header><strong>{displayText(language, item.title)}</strong></header>
                <div class="markdown-content">{@html renderMarkdown(entry.id, item.detail)}</div>
              </section>
            </div>
          </div>
        {/if}
      {/if}
    {:else}
      {#if !freshChat && !outgoingPrompts.length}
        <div class="empty-chat">
          <BrandIcon name={session.agent} size={26} />
          <strong>{tr("No conversation yet", "Nenhuma conversa ainda")}</strong>
          <span>{tr("Messages and activity will appear here in real time.", "Mensagens e atividades aparecerão aqui em tempo real.")}</span>
        </div>
      {/if}
    {/each}
    {#each outgoingPrompts as outgoing (outgoing.id)}
      {#if !outgoingMatches.has(outgoing.id) || !outgoing.flightComplete}
        <div class:in-flight={!outgoing.flightComplete} class:delivery-pending={session.source === "web" && !outgoingMatches.has(outgoing.id)} class="conversation-row user-row outgoing-row" data-outgoing-id={outgoing.id} aria-label={session.source === "web" && !outgoingMatches.has(outgoing.id) ? tr("Waiting for browser confirmation", "Aguardando confirmação do navegador") : undefined} aria-hidden={!outgoing.flightComplete}>
          <span class="time-gutter"><time>{time(outgoing.createdAt)}</time></span>
          <div class="conversation-entry"><section class="message user-message"><CollapsibleUserMessage text={outgoing.text} {language} composerTriggers={triggers} knownChats={knownMessageChats} /></section></div>
        </div>
      {/if}
    {/each}
    {#if (session.status === "running" && !waitingForSubagents) || nativeCompacting}
      <div class="agent-typing" in:slide={{ duration: motionDuration(260), easing: cubicOut }} out:slide={{ duration: motionDuration(160), easing: cubicOut }}>
        <ThinkingOrb
          state={activeThinkingState}
          size={42}
          speed={0.92}
          label={compacting ? tr("Compacting context", "Compactando contexto") : tr(`${sessionName()} is working`, `${sessionName()} está trabalhando`)}
        />
        <span class="typing-label" class:compacting>{compacting ? tr("Compacting context…", "Compactando contexto…") : activityThinkingLabel(activeThinkingState, language)}</span>
        <span class="typing-elapsed" aria-label={tr("Elapsed time", "Tempo decorrido")}>{formatAgentDuration(Math.max(0, typingClock - (activePromptStartedAt ?? observedRunningSince ?? typingClock)))}</span>
      </div>
    {/if}
    </div>
  </div>

  {#if !followingTail}
    <button class="latest-button" type="button" onclick={scrollToLatest} aria-label={tr("Scroll to latest", "Ir para o final")} title={tr("Scroll to latest", "Ir para o final")} transition:fly={{ y: 10, duration: motionDuration(180), easing: cubicOut }}>
      <LumeIcon name="arrow-down" size={16} />
    </button>
  {/if}
  </div>

  {#if sourceEntry}
    <button class="sources-scrim" type="button" aria-label={tr("Close sources", "Fechar fontes")} onclick={() => (sourceEntryId = null)} transition:fade={{ duration: motionDuration(150) }}></button>
    <aside class="sources-sidebar" aria-label={tr("Sources for this response", "Fontes desta resposta")} in:fly={{ x: 24, duration: motionDuration(230), easing: cubicOut }} out:fly={{ x: 18, duration: motionDuration(150), easing: cubicOut }}>
      <header>
        <span><strong>{tr("Sources", "Fontes")}</strong><small>{tr("Used in this prompt", "Usadas neste prompt")}</small></span>
        <button type="button" title={tr("Close sources", "Fechar fontes")} aria-label={tr("Close sources", "Fechar fontes")} onclick={() => (sourceEntryId = null)}><LumeIcon name="close" size={15} /></button>
      </header>
      <div class="sources-list">
        {#each responseSources as source (source.id)}
          {#if source.href}
            <a href={source.href} target="_blank" rel="noreferrer">
              <span class="source-icon"><LumeIcon name={source.kind === "file" ? "file" : "sources"} size={14} /></span>
              <span><strong>{source.label}</strong><small>{source.detail}</small></span>
            </a>
          {:else}
            <div class="source-item">
              <span class="source-icon"><LumeIcon name={source.kind === "file" ? "file" : "search"} size={14} /></span>
              <span><strong>{source.label}</strong><small>{source.detail}</small></span>
            </div>
          {/if}
        {:else}
          <div class="sources-empty"><LumeIcon name="sources" size={19} /><strong>{tr("No explicit sources", "Nenhuma fonte explícita")}</strong><span>{tr("This response did not cite links, files, or web searches.", "Esta resposta não citou links, arquivos ou pesquisas na web.")}</span></div>
        {/each}
      </div>
    </aside>
  {/if}

  {#if promptIndexOpen}
    <button class="sources-scrim" type="button" aria-label={tr("Close prompt list", "Fechar lista de prompts")} onclick={() => (promptIndexOpen = false)} transition:fade={{ duration: motionDuration(150) }}></button>
    <aside id={`workspace-prompt-index-${session.id}`} class="sources-sidebar prompt-sidebar" aria-label={tr("Conversation prompts", "Prompts da conversa")} in:fly={{ x: 24, duration: motionDuration(230), easing: cubicOut }} out:fly={{ x: 18, duration: motionDuration(150), easing: cubicOut }}>
      <header>
        <span><strong>{tr("Prompts", "Prompts")}</strong><small>{tr("Jump to a message", "Ir para uma mensagem")}</small></span>
        <button type="button" title={tr("Close prompt list", "Fechar lista de prompts")} aria-label={tr("Close prompt list", "Fechar lista de prompts")} onclick={() => (promptIndexOpen = false)}><LumeIcon name="close" size={15} /></button>
      </header>
      <label class="prompt-index-search">
        <LumeIcon name="search" size={14} />
        <input
          bind:this={promptSearchInputElement}
          bind:value={promptSearchQuery}
          type="search"
          autocomplete="off"
          spellcheck="false"
          placeholder={tr("Search prompts", "Pesquisar prompts")}
          aria-label={tr("Search conversation prompts", "Pesquisar prompts da conversa")}
          oninput={schedulePromptSearch}
        />
        {#if promptSearchQuery}
          <button type="button" title={tr("Clear search", "Limpar pesquisa")} aria-label={tr("Clear prompt search", "Limpar pesquisa de prompts")} onclick={clearPromptSearch}><LumeIcon name="close" size={12} /></button>
        {/if}
      </label>
      <div class="prompt-index-list">
        {#each visiblePromptIndexItems as item (item.id)}
          <button class:locating={jumpingToPromptId === item.id} type="button" disabled={Boolean(jumpingToPromptId) || historyLoading} title={promptExcerpt(item.detail)} onclick={() => void jumpToPrompt(item)}>
            <time>{promptTime(item.createdAt)}</time>
            <span>{promptExcerpt(item.detail)}</span>
          </button>
        {:else}
          {#if !(promptIndexLoading || promptSearchLoading)}
            <p class="prompt-index-empty">{normalizedPromptSearch
              ? tr("No prompts match this search.", "Nenhum prompt corresponde à pesquisa.")
              : tr("No prompts in this conversation yet.", "Ainda não há prompts nesta conversa.")}</p>
          {/if}
        {/each}
        {#if promptIndexError}<p class="prompt-index-error" role="alert">{promptIndexError}</p>{/if}
        {#if jumpingToPromptId}
          <p class="prompt-index-loading" role="status">{tr("Finding prompt in history…", "Buscando prompt no histórico…")}</p>
        {:else if promptIndexLoading || promptSearchLoading}
          <div class="prompt-index-skel" role="status" aria-busy="true" aria-label={normalizedPromptSearch ? tr("Searching prompts…", "Pesquisando prompts…") : tr("Loading prompts…", "Carregando prompts…")}>
            {#each [0, 1, 2, 3] as index (index)}
              <div class="prompt-index-skel-row" style={`--skel-delay: ${index * 55}ms`}>
                <span class="lume-skel" style="width: 58px; height: 9px;"></span>
                <span class="lume-skel" style={`width: ${86 - index * 7}%; height: 11px;`}></span>
                <span class="lume-skel" style={`width: ${54 + (index % 2) * 18}%; height: 10px;`}></span>
              </div>
            {/each}
          </div>
        {:else if normalizedPromptSearch ? promptSearchHasMore : promptIndexHasMore}
          <button class="prompt-index-more" type="button" onclick={() => void (normalizedPromptSearch ? loadPromptSearch() : loadOlderPromptIndex())}>{normalizedPromptSearch
            ? tr("More results", "Mais resultados")
            : tr("Load older prompts", "Carregar prompts anteriores")}</button>
        {/if}
      </div>
    </aside>
  {/if}

  {#if externalWriterConflict}
    <div class="writer-conflict-backdrop" role="presentation" onclick={(event) => {
      if (event.currentTarget === event.target && !writerConflictBusy) onDismissExternalWriterConflict?.(externalWriterConflict);
    }}>
      <dialog open class="writer-conflict-dialog" aria-modal="true" aria-labelledby={`writer-conflict-${session.id}`} aria-describedby={`writer-conflict-copy-${session.id}`} oncancel={(event) => {
        event.preventDefault();
        if (!writerConflictBusy) onDismissExternalWriterConflict?.(externalWriterConflict);
      }}>
        <span class="writer-conflict-mark" aria-hidden="true"><LumeIcon name="warning" size={17} /></span>
        <div class="writer-conflict-copy">
          <strong id={`writer-conflict-${session.id}`}>{tr("This conversation is open in Lume", "Esta conversa já está aberta no Lume")}</strong>
          <p id={`writer-conflict-copy-${session.id}`}>{tr(
            "An external Codex CLI tried to resume this same thread. Only one app can write to it at a time.",
            "Uma CLI externa do Codex tentou retomar esta mesma thread. Só um aplicativo pode gravar nela por vez.",
          )}</p>
          <p>{tr(
            "Keep it here to close only that detected CLI, or open a separate branch in a Lume terminal. The original conversation stays here.",
            "Mantenha-a aqui para fechar somente essa CLI detectada, ou abra uma ramificação em outro terminal do Lume. A conversa original continua aqui.",
          )}</p>
        </div>
        {#if writerConflictError}
          <p class="writer-conflict-error" role="alert">{writerConflictError}</p>
        {/if}
        <footer>
          <button type="button" disabled={Boolean(writerConflictBusy)} onclick={() => onDismissExternalWriterConflict?.(externalWriterConflict)}>{tr("Not now", "Agora não")}</button>
          <button type="button" disabled={Boolean(writerConflictBusy)} onclick={() => void resolveWriterConflict("open_branch")}>{writerConflictBusy === "open_branch" ? tr("Opening branch…", "Abrindo ramificação…") : tr("Open branch in terminal", "Abrir ramificação no terminal")}</button>
          <button bind:this={writerConflictPrimaryButton} class="writer-conflict-primary" type="button" disabled={Boolean(writerConflictBusy)} onclick={() => void resolveWriterConflict("keep_lume")}>{writerConflictBusy === "keep_lume" ? tr("Keeping in Lume…", "Mantendo no Lume…") : tr("Continue in Lume", "Continuar no Lume")}</button>
        </footer>
      </dialog>
    </div>
  {:else if takeoverConfirm}
    <div class="takeover-backdrop" role="presentation" onclick={(event) => {
      if (event.currentTarget === event.target && !takingControl) takeoverConfirm = false;
    }}>
      <dialog open class="takeover-dialog" aria-modal="true" aria-labelledby={`workspace-takeover-${session.id}`} oncancel={(event) => {
        event.preventDefault();
        if (!takingControl) takeoverConfirm = false;
      }}>
        <span class="takeover-mark" aria-hidden="true">
          <LumeIcon name="download" size={16} />
        </span>
        <div>
          <strong id={`workspace-takeover-${session.id}`}>{tr("Take control of this CLI?", "Assumir o controle desta CLI?")}</strong>
          <p>{takeoverIntent === "settings" && !session.capabilities.canTakeControl
            ? tr("This CLI is not ready for automatic takeover. Identify the conversation and try again.", "Esta CLI ainda não pode ser assumida automaticamente. Identifique a conversa e tente novamente.")
            : session.agent === "omp"
            ? tr("Close omp in the terminal before taking control. Lume will then resume the session and send this prompt.", "Feche o omp no terminal antes de assumir o controle. Depois, o Lume retomará a sessão e enviará este prompt.")
            : takeoverIntent === "settings"
              ? session.status === "running" || session.status === "permission_required"
                ? tr("To change the settings, Lume must stop the current task, close the agent process and resume the thread. Your draft will be kept.", "Para mudar os ajustes, o Lume precisa interromper a tarefa atual, fechar o processo do agente e retomar a conversa. Seu rascunho será preservado.")
                : tr("To change the settings, Lume must close the agent process and resume the thread. Your draft will be kept.", "Para mudar os ajustes, o Lume precisa fechar o processo do agente e retomar a conversa. Seu rascunho será preservado.")
              : tr("Lume will close the external writer, resume the same thread and send this prompt.", "O Lume fechará o processo externo, retomará a mesma thread e enviará este prompt.")}</p>
          {#if sendError}<p role="alert" class="takeover-error">{sendError}</p>{/if}
        </div>
        <footer>
          <button type="button" disabled={takingControl} onclick={() => (takeoverConfirm = false)}>{tr("Cancel", "Cancelar")}</button>
          <button bind:this={takeoverAcceptButton} class="takeover-primary" type="button" disabled={takingControl || !session.capabilities.canTakeControl} onclick={() => void confirmTakeover()}>
            {takingControl ? tr("Taking control…", "Assumindo controle…") : takeoverIntent === "settings" ? tr("Take control", "Assumir controle") : tr("Take control & send", "Assumir e enviar")}
          </button>
        </footer>
      </dialog>
    </div>
  {/if}

  {#if !composerInIntroPosition}
    <div class="environment-dock" style:bottom={`${composerHeight + 14}px`}>
      <SessionEnvironmentMenu sessionId={session.id} {language} shells={sessionShells(session)} />
    </div>
  {/if}
  <form bind:this={composerElement} data-tour="composer" bind:clientHeight={composerHeight} class:fresh={composerInIntroPosition} class:controls-open={controlsOpen} class:crossfade-out={composerTransition === "out"} class:crossfade-in={composerTransition === "in"} class:unavailable={!canCompose} class:drop-active={composerDropActive} class="composer" ondragover={handleComposerDragOver} ondragleave={handleComposerDragLeave} ondrop={handleComposerDrop} onpaste={(event) => void pasteAttachments(event)} onsubmit={(event) => { event.preventDefault(); void sendPrompt(); }}>
    {#if composerInIntroPosition}
      <div class="composer-welcome"><LumeMascot status="idle" awake size={45} /><strong>{tr("Hello. What shall we work on?", "Olá. No que vamos trabalhar?")}</strong></div>
    {/if}
    {#if shellRun}
      {#key shellRun.id}
        <ShellTerminalPanel
          run={shellRun}
          {language}
          onClose={() => dismissShellRun(session.id)}
          onSendToAgent={(text) => { dismissShellRun(session.id); prefillComposer(text); }}
        />
      {/key}
    {/if}
    {#if queuedPrompts.length}
      {@const shownQueue = queueExpanded ? queuedPrompts : queuedPrompts.slice(0, 1)}
      <div class="queue-tray" class:expanded={queueExpanded}>
        <header>
          <i>{queuedPrompts.length}</i>
          <b>{nextQueuedPrompt?.kind === "codex_queued_prompt" ? tr("Codex CLI · read only", "CLI do Codex · somente leitura") : queuedPrompts.length === 1 ? tr("Queued next", "Próxima na fila") : tr(`${queuedPrompts.length} queued`, `${queuedPrompts.length} na fila`)}</b>
          <button class="queue-toggle" type="button" aria-expanded={queueExpanded} onclick={() => (queueExpanded = !queueExpanded)}
            title={queueExpanded ? tr("Collapse", "Recolher") : tr("Show the whole message", "Mostrar a mensagem inteira")}>
            <span class:open={queueExpanded}><LumeIcon name="chevron-down" size={12} /></span>
          </button>
          {#if canSteer || canRunQueued}
            <button class="queue-steer" type="button" disabled={steeringQueued} onclick={() => void steerNextPrompt()}
              title={session.agent === "claude_code"
                ? (canRunQueued ? tr("Send the next queued message now", "Enviar agora a próxima mensagem da fila") : tr("Stop the running message and send this one", "Interromper a mensagem em andamento e enviar esta"))
                : tr("Steer into the current task", "Enviar para a tarefa atual")}>
              <LumeIcon name="steer" size={14} />
              {session.agent === "claude_code" && canSteer ? tr("Interrupt and send", "Interromper e enviar") : tr("Send now", "Enviar agora")}
            </button>
          {/if}
        </header>
        <ol>
          {#each shownQueue as queued, index (queued.id)}
            {@const images = (queued.attachments ?? []).filter((attachment: PromptAttachment) => attachment.previewDataUrl || (attachment.path && isImageAttachmentPath(attachment.path)))}
            {@const files = (queued.attachments ?? []).filter((attachment: PromptAttachment) => !images.includes(attachment))}
            <li>
              {#if queueExpanded && queuedPrompts.length > 1}<span class="queue-index">{index + 1}</span>{/if}
              <div class="queue-body">
                {#if queued.detail}
                  <button class="queue-text" class:clamped={!queueExpanded} type="button" onclick={() => (queueExpanded = !queueExpanded)}>{queued.detail}</button>
                {/if}
                {#if images.length || files.length}
                  <div class="queue-attachments">
                    {#each images as attachment}
                      <AttachmentImage {attachment} {language} width={queueExpanded ? 64 : 34} height={queueExpanded ? 48 : 26} radius={6} />
                    {/each}
                    {#each files as attachment}
                      <span class="queue-file" title={attachment.name}>
                        <LumeIcon name={attachment.mimeType === attachedNoteMimeType ? "note" : "file"} size={11} />{attachment.name}
                      </span>
                    {/each}
                  </div>
                {/if}
              </div>
            </li>
          {/each}
        </ol>
        {#if !queueExpanded && queuedPrompts.length > 1}
          <button class="queue-more" type="button" onclick={() => (queueExpanded = true)}>
            {tr(`+${queuedPrompts.length - 1} more`, `+${queuedPrompts.length - 1} na fila`)}
          </button>
        {/if}
      </div>
    {/if}
    {#if composerDropActive}
      <div class="composer-drop-hint" role="status">
        <LumeIcon name="plus" size={13} />
        <span>{tr(`Drop here to mention with ${triggers.chats}`, `Solte aqui para mencionar com ${triggers.chats}`)}</span>
      </div>
    {/if}
    {#if floatingFeatureTip && !seenFeatureTips.has(floatingFeatureTip) && !(floatingFeatureTip === "chats" && activeMention?.kind === "chat") && !(floatingFeatureTip === "files" && activeMention?.kind === "file" && mentionResults.length) && !(floatingFeatureTip === "commands" && slashMenuVisible)}
      <div class="composer-feature-tip-dock">
        <ComposerFeatureTip
          kind={floatingFeatureTip}
          {triggers}
          {language}
          onDismiss={() => dismissFeatureTip(floatingFeatureTip!)}
        />
      </div>
    {/if}
    {#if attachedNotes.length}
      <div class="attached-notes" aria-label={tr("Attached notes", "Notas anexadas")}>
        {#each attachedNotes as note (note.id)}
          <span class="note-chip" title={tr("Sent with the prompt, with secrets hidden", "Enviada com o prompt, com segredos ocultos")}>
            <LumeIcon name="note" size={12} /><small>{note.title}</small>
            <button type="button" onclick={() => (attachedNotes = attachedNotes.filter((item) => item.id !== note.id))} aria-label={tr(`Remove ${note.title}`, `Remover ${note.title}`)} title={tr("Remove", "Remover")}><LumeIcon name="close" size={10} /></button>
          </span>
        {/each}
      </div>
    {/if}
    {#if promptAttachments.length}
      <div class="pending-attachments" aria-label={tr("Attached files", "Arquivos anexados")}>
        {#each promptAttachments as attachment, index}
          <span class:file={!(attachment.previewDataUrl)} title={attachment.name}>
            {#if attachment.previewDataUrl}
              <AttachmentImage {attachment} {language} width="100%" height="100%" radius={0} />
            {:else}
              <LumeIcon name="file" size={16} />
              <small>{attachment.name}</small>
            {/if}
            <button type="button" onclick={() => removeAttachment(index)} aria-label={tr(`Remove ${attachment.name}`, `Remover ${attachment.name}`)}>×</button>
          </span>
        {/each}
      </div>
    {/if}
    {#if pendingPermission}
      <section class="agent-permission risk-{pendingPermission.risk}" role="group" aria-busy={permissionBusy} aria-label={tr("Permission request", "Pedido de permissão")} in:fly={{ y: 8, duration: motionDuration(200), easing: cubicOut }} out:fade={{ duration: motionDuration(130) }}>
        <header>
          <LumeIcon name="warning" size={14} />
          <strong>{pendingPermission.kind === PLAN_PERMISSION_KIND ? tr("Approve this plan?", "Aprovar o plano?") : displayText(language, pendingPermission.summary)}</strong>
        </header>
        {#if pendingPermission.resource}<code title={pendingPermission.resource}>{pendingPermission.resource}</code>{/if}
        <div class="permission-actions">
          {#each permissionButtons as action (action)}
            <button class:allow={action === "allow_once"} class:danger={action === "deny"} class:loading={permissionAction === action} type="button" disabled={permissionBusy} onclick={() => void resolvePermission(action)}>
              {#if permissionAction === action}<i class="permission-spinner" aria-hidden="true"></i>{/if}
              {permissionActionLabel(action)}
            </button>
          {/each}
        </div>
      </section>
    {/if}
    {#if pendingQuestion}
      <section class="agent-question" aria-label={tr("Agent question", "Pergunta do agente")} in:fly={{ y: 8, duration: motionDuration(200), easing: cubicOut }} out:fade={{ duration: motionDuration(130) }}>
        {#each pendingQuestion.questions as question (question.id)}
          <div class="agent-question-item">
            {#if question.header}<small>{displayText(language, question.header)}</small>{/if}
            <strong>{displayText(language, question.question)}</strong>
            {#if question.options.length}
              <div class="question-options">
                {#each question.options as option, index (option.label)}
                  <button
                    class:selected={questionSelections[question.id] === option.label}
                    disabled={questionSending}
                    type="button"
                    onclick={() => void chooseQuestionOption(question.id, option.label)}
                  >
                    <b class="option-index">{index + 1}</b>
                    <span class="option-copy"><span class="option-label">{displayText(language, option.label).trim()}</span>{#if option.description?.trim()}<span class="option-description">{displayText(language, option.description).trim()}</span>{/if}</span>
                    <i class="option-check" aria-hidden="true"></i>
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {/each}
        <footer class="question-footer">
          <p class="question-hint">{tr("Click an option, or type its number or your own answer below.", "Clique em uma opção ou digite o número ou sua própria resposta abaixo.")}</p>
          {#if pendingQuestion.questions.length > 1}
            <button class="question-submit" type="button" disabled={questionSending} onclick={() => void submitSelectedQuestionAnswers()}>{tr("Answer", "Responder")}</button>
          {/if}
        </footer>
      </section>
    {/if}
    {#if heavyContext && !composerInIntroPosition}
      <div class="heavy-context" role="status">
        <span>{tr(`This chat holds ${compactTokens(contextTokens)} tokens, and every message re-reads all of them. Compacting makes each one cheaper.`, `Este chat tem ${compactTokens(contextTokens)} tokens e cada mensagem lê todos de novo. Compactar deixa cada uma mais barata.`)}</span>
        <button type="button" class="heavy-compact" disabled={!canCompact || sending} aria-busy={compactStarting} onclick={() => void compactContext()}>{#if compactStarting}<i class="send-spinner" aria-hidden="true"></i>{tr("Starting…", "Iniciando…")}{:else}{tr("Compact now", "Compactar agora")}{/if}</button>
        <button type="button" class="heavy-dismiss" aria-label={tr("Dismiss", "Dispensar")} title={tr("Dismiss", "Dispensar")} onclick={() => (heavyDismissed = { ...heavyDismissed, [session.id]: contextTokens })}><LumeIcon name="close" size={10} /></button>
      </div>
    {/if}
    {#if nativeCompacting}<div class="controls-saving" role="status">{tr("Compacting context…", "Compactando contexto…")}</div>{/if}
    <div class:beam={composerInIntroPosition && canCompose} class="composer-field">
      <UsageBanner alerts={usageNotices} {language} attached onDismiss={archiveAgentAlert} />
      <div class="composer-input-row">
      {#if canAttach || supportsMcp || canCompact}
        <div class="composer-plus" bind:this={plusMenuElement}>
          <button
            class="attach-button plus-button"
            class:active={plusMenuOpen}
            class:intent-on={Boolean(promptIntent)}
            type="button"
            aria-haspopup="menu"
            aria-expanded={plusMenuOpen}
            aria-label={tr("More actions", "Mais ações")}
            title={tr("More actions", "Mais ações")}
            onclick={() => (plusMenuOpen = !plusMenuOpen)}
          >
            <LumeIcon name="plus" size={17} />
          </button>
          {#if plusMenuOpen}
            <div class="plus-menu" role="menu" transition:fly={{ y: 6, duration: 130, easing: cubicOut }}>
              {#if canAttach}
                <button type="button" role="menuitem" disabled={sending || takingControl || promptAttachments.length >= 4} onclick={() => { plusMenuOpen = false; void chooseAttachments(); }}>
                  <LumeIcon name="attachment" size={15} />
                  <span><strong>{tr("Attach file", "Anexar arquivo")}</strong><small>{promptAttachments.length}/4</small></span>
                </button>
              {/if}
              <button type="button" role="menuitem" disabled={sending || takingControl || attachedNotes.length >= 4} onclick={() => void startNoteMention()}>
                <LumeIcon name="note" size={15} />
                <span><strong>{tr("Attach note", "Anexar nota")}</strong><small>{triggers.files}note:</small></span>
              </button>
              {#if session.agent === "claude_code" || session.agent === "omp" || session.agent === "codex" || antigravityCompacts}
                <button type="button" role="menuitem" disabled={!canCompact} onclick={() => void compactContext()}>
                  <LumeIcon name="compact" size={15} />
                  <span><strong>{compactStarting ? tr("Compacting…", "Compactando…") : tr("Compact context", "Compactar contexto")}</strong><small>{contextTokens ? `${contextPercent}% ${tr("used", "usado")}` : canCompact ? tr("Summarize the conversation", "Resumir a conversa") : tr("Available when idle", "Disponível quando parado")}</small></span>
                </button>
              {/if}
              {#if session.agent === "codex" && session.controlOrigin === "lume"}
                <button type="button" role="menuitemcheckbox" aria-checked={compaction.codexAutoCompactEnabled} class="auto-compact" onclick={toggleCodexAutoCompact}>
                  <LumeIcon name="compact" size={15} /><span><strong>{tr("Compact early", "Compactar antecipadamente")}</strong><small>{tr(`When idle at ${compaction.codexAutoCompactPercent}% context`, `Quando parado com ${compaction.codexAutoCompactPercent}% do contexto`)}</small></span><i class="switch" class:on={compaction.codexAutoCompactEnabled} aria-hidden="true"></i>
                </button>
                {#if compaction.codexAutoCompactEnabled}<label class="codex-compact-threshold">{tr("Threshold (%)", "Limite (%)")}<input type="number" min="50" max="95" step="5" value={compaction.codexAutoCompactPercent} onchange={setCodexCompactThreshold} /></label>{/if}
              {/if}
              {#if compactsHeavyChats}
                <button type="button" role="menuitemcheckbox" aria-checked={compaction.autoCompactEnabled} class="auto-compact" onclick={toggleAutoCompact}>
                  <LumeIcon name="compact" size={15} />
                  <span><strong>{tr("Compact heavy chats", "Compactar chats pesados")}</strong><small>{tr(`Automatically, above ${formatTokenThreshold(compaction.autoCompactTokens)} tokens, when idle`, `Sozinho, acima de ${formatTokenThreshold(compaction.autoCompactTokens)} tokens, quando parado`)}</small></span>
                  <i class="switch" class:on={compaction.autoCompactEnabled} aria-hidden="true"></i>
                </button>
                {#if compaction.autoCompactEnabled}
                  <label class="codex-compact-threshold">
                    {tr("Threshold (k tokens)", "Limite (k tokens)")}
                    <input
                      type="number"
                      min={MIN_CONTEXT_TOKEN_THRESHOLD / 1_000}
                      max={MAX_CONTEXT_TOKEN_THRESHOLD / 1_000}
                      step="10"
                      value={Math.round(compaction.autoCompactTokens / 1_000)}
                      onchange={setAutoCompactTokensK}
                    />
                  </label>
                {/if}
              {/if}
              {#if supportsMcp}
                <button type="button" role="menuitem" onclick={() => { plusMenuOpen = false; openMcpPanel(); }}>
                  <LumeIcon name="server" size={15} />
                  <span><strong>MCP</strong><small>{tr("Servers and tools", "Servidores e ferramentas")}</small></span>
                </button>
              {/if}
            </div>
          {/if}
        </div>
      {/if}
      {#if mcpOpen}
        <section class="slash-command-menu mcp-panel" aria-label="MCP" transition:slide={{ duration: 140, easing: cubicOut }}>
          <div class="slash-command-heading mcp-heading">
            <strong>MCP</strong>
            <small>{mcpLoading ? tr("Checking connections…", "Verificando conexões…") : tr(`${mcpServers.length} server${mcpServers.length === 1 ? "" : "s"}`, `${mcpServers.length} servidor${mcpServers.length === 1 ? "" : "es"}`)}</small>
            <span class="mcp-actions">
              {#if mcpCaps?.supportsAdd}
                <button class="mcp-add-btn" type="button" title={tr("Connect new MCP server", "Conectar novo servidor MCP")} aria-label={tr("Connect new MCP server", "Conectar novo servidor MCP")} onclick={() => (mcpAddOpen = true)}>
                  <LumeIcon name="plus" size={13} />
                  <span>{tr("Add", "Adicionar")}</span>
                </button>
              {/if}
              <button type="button" disabled={mcpLoading} title={tr("Check again", "Verificar de novo")} aria-label={tr("Check again", "Verificar de novo")} onclick={() => void loadMcpPanel()}><LumeIcon name="refresh" size={13} /></button>
              <button type="button" title={tr("Close", "Fechar")} aria-label={tr("Close", "Fechar")} onclick={() => (mcpOpen = false)}><LumeIcon name="close" size={13} /></button>
            </span>
          </div>
          {#if mcpLoading && !mcpServers.length}
            <div class="mcp-skel-list" aria-busy="true" aria-label={tr("Checking connections…", "Verificando conexões…")}>
              {#each [0, 1, 2] as index (index)}
                <div class="mcp-skel-row" style={`--skel-delay: ${index * 60}ms`}>
                  <span class="lume-skel lume-skel-circle" style="width: 8px; height: 8px;"></span>
                  <span class="mcp-skel-main">
                    <span class="lume-skel" style={`width: ${46 + index * 14}%; height: 10px;`}></span>
                    <span class="lume-skel" style={`width: ${68 - index * 9}%; height: 9px;`}></span>
                  </span>
                  <span class="lume-skel lume-skel-pill" style="width: 58px; height: 16px;"></span>
                </div>
              {/each}
            </div>
          {:else if !mcpServers.length}
            <p class="slash-command-loading">{tr("No MCP servers are configured for this agent.", "Nenhum servidor MCP está configurado para este agente.")}</p>
          {/if}
          <McpPanelList
            servers={mcpServers}
            agent={session.agent}
            cwd={session.workingDirectory}
            sessionId={session.id}
            loading={mcpLoading}
            {language}
            onRefresh={() => void loadMcpPanel()}
            onError={(msg) => (sendError = msg)}
          />
        </section>
      {:else if slashMenuVisible}
        <div bind:this={slashCommandMenu} class="slash-command-menu" class:has-tip={!seenFeatureTips.has("commands")} aria-label={tr("Slash commands", "Comandos com barra")} transition:slide={{ duration: 140, easing: cubicOut }}>
          {#if !seenFeatureTips.has("commands")}
            <ComposerFeatureTip kind="commands" {triggers} {language} embedded onDismiss={() => dismissFeatureTip("commands")} />
          {/if}
          <div class="slash-command-heading">
            <strong>{tr("Commands", "Comandos")}</strong>
            <small><kbd>↑↓</kbd> {tr("navigate", "navegar")} · <kbd>Enter</kbd> {tr("select", "selecionar")}</small>
          </div>
          {#if agentCommandsLoading}
            <p class="slash-command-loading">{tr(`Loading ${session.agentLabel} commands…`, `Carregando comandos do ${session.agentLabel}…`)}</p>
          {/if}
          {#each filteredSlashCommands as command, index (`${command.source}:${command.prefix}${command.name}`)}
            <button
              class:active={slashCommandIndex === index}
              data-slash-index={index}
              type="button"
              onmouseenter={() => (slashCommandIndex = index)}
              onclick={() => void selectSlashCommand(command)}
            >
              <code>{displayCommandPrefix(command, triggers.commands)}{command.name}</code>
              <span>{command.description}<small>{command.source === "agent" ? session.agentLabel : "Lume"}{command.argumentHint ? ` · ${command.argumentHint}` : ""}</small></span>
            </button>
          {/each}
        </div>
      {/if}
      {#if activeMention && noteResults.length}
        <div class="slash-command-menu mention-menu" aria-label={tr("Notes", "Notas")} transition:slide={{ duration: 140, easing: cubicOut }}>
          <div class="slash-command-heading">
            <strong>{tr("Attach a note", "Anexar uma nota")}</strong>
            <small><kbd>↑↓</kbd> {tr("navigate", "navegar")} · <kbd>Enter</kbd> {tr("attach", "anexar")}</small>
          </div>
          {#each noteResults as note, index (note.id)}
            <button class:active={mentionIndex === index} type="button" onmouseenter={() => (mentionIndex = index)} onclick={() => void selectNote(note)}>
              <LumeIcon name="note" size={14} />
              <span>{note.title}<small>{[note.agent === "claude_code" ? "Claude Code" : note.agent === "codex" ? "Codex" : note.agent, projectLabel(note.project)].filter(Boolean).join(" · ") || tr("Project note", "Nota de projeto")}</small></span>
            </button>
          {/each}
        </div>
      {/if}
      {#if activeMention && activeMention.kind === "chat" && noteMentionQuery(activeMention) === null}
        <div bind:this={mentionMenu} class="slash-command-menu mention-menu chat-mention-menu" class:has-tip={!seenFeatureTips.has("chats")} aria-label={tr("Mention a chat", "Mencionar um chat")} transition:slide={{ duration: 140, easing: cubicOut }}>
          {#if !seenFeatureTips.has("chats")}
            <ComposerFeatureTip kind="chats" {triggers} {language} embedded onDismiss={() => dismissFeatureTip("chats")} />
          {/if}
          <div class="slash-command-heading">
            <strong>{tr("Chats", "Chats")}</strong>
            <small><kbd>↑↓</kbd> {tr("navigate", "navegar")} · <kbd>Enter</kbd> {tr("mention", "marcar")}</small>
          </div>
          {#each chatMentionResults as entry, index (entry.candidate.id)}
            <button
              class:active={mentionIndex === index}
              data-mention-index={index}
              type="button"
              onmouseenter={() => (mentionIndex = index)}
              onclick={() => void selectChatMention(entry)}
            >
              <ThreadAvatar seed={entry.seed} label={entry.name} size={20} />
              <span>
                <strong>{entry.name}</strong>
                <small>{entry.candidate.agentLabel}{entry.candidate.project && entry.candidate.project !== entry.name ? ` · ${entry.candidate.project}` : ""}</small>
              </span>
              <i class="chat-mention-status status-{entry.candidate.status}" aria-hidden="true"></i>
            </button>
          {:else}
            <p class="slash-command-loading">{tr("No other open chats match this search.", "Nenhum outro chat aberto corresponde à busca.")}</p>
          {/each}
        </div>
      {/if}
      {#if activeMention && mentionResults.length}
        <div bind:this={mentionMenu} class="slash-command-menu mention-menu" class:has-tip={!seenFeatureTips.has("files")} aria-label={tr("Files and folders", "Arquivos e pastas")} transition:slide={{ duration: 140, easing: cubicOut }}>
          {#if !seenFeatureTips.has("files")}
            <ComposerFeatureTip kind="files" {triggers} {language} embedded onDismiss={() => dismissFeatureTip("files")} />
          {/if}
          <div class="slash-command-heading">
            <strong>{tr("Files and folders", "Arquivos e pastas")}</strong>
            <small><kbd>↑↓</kbd> {tr("navigate", "navegar")} · <kbd>Enter</kbd> {tr("select", "selecionar")}</small>
          </div>
          {#each mentionResults as result, index (result.path)}
            <button
              class:active={mentionIndex === index}
              data-mention-index={index}
              type="button"
              onmouseenter={() => (mentionIndex = index)}
              onclick={() => void selectMention(result)}
            >
              {#if result.isDirectory}<LumeIcon name="folder" size={14} />{:else}<FileTypeIcon path={result.path} size={14} />{/if}
              <span>{result.path}</span>
            </button>
          {/each}
        </div>
      {/if}
      {#if promptHistory.index >= 0}
        <span class="history-indicator" aria-live="polite">{tr("History", "Histórico")} {promptHistory.index + 1}/{promptHistory.entries.length}{promptHistoryHasMore ? "+" : ""}</span>
      {/if}
      <div class="composer-text">
        <RichPromptEditor
          bind:this={promptInput}
          bind:value={prompt}
          {triggers}
          {language}
          placeholder={composerPlaceholder()}
          title={promptHasLinks ? tr("Ctrl+click a link to open it", "Ctrl+clique em um link para abri-lo") : undefined}
          disabled={!canCompose || sending || takingControl}
          ariaLabel={composerPlaceholder()}
          knownChats={knownInlineChats}
          onInput={handlePromptInput}
          onChipsChange={handleInlineChipsChange}
          onClick={handlePromptClick}
          onKeydown={handleComposerKeydown}
          onCaretChange={(caret) => void refreshMention(caret)}
        />
      </div>
      {#if promptIsRunning && canQueue}
        {#if canSteerNew}
          <button class="queue-label" class:steer={steering} type="button" aria-pressed={steering}
            onclick={() => { runningDelivery = steering ? "queue" : "steer"; promptInput?.focus(); }}
            title={steering
              ? tr("Steer: the message reaches the agent now, in the running task. Click to queue instead.", "Direcionar: a mensagem chega ao agente agora, na tarefa em andamento. Clique para pôr na fila.")
              : tr("Queue: the message waits for the running task to end. Click to steer the task now instead.", "Fila: a mensagem espera a tarefa em andamento terminar. Clique para direcionar a tarefa agora.")}>
            {#key steering}<span in:fly={{ y: steering ? 6 : -6, duration: motionDuration(160), easing: cubicOut }}>{steering ? tr("Steer", "Direcionar") : tr("Queue", "Fila")}</span>{/key}
          </button>
        {:else}
          <span class="queue-label">{tr("Queue", "Fila")}</span>
        {/if}
      {/if}
      {#if contextTokens}
        <span class="context-meter {contextLevel}" role="img" aria-label={contextLabel} title={contextLabel} style:--context={contextPercent}>
          <svg viewBox="0 0 20 20" aria-hidden="true"><circle class="track" cx="10" cy="10" r="7.5" /><circle class="fill" cx="10" cy="10" r="7.5" pathLength="100" stroke-dasharray="{contextPercent} 100" /></svg>
          <b>{contextPercent}%</b>
        </span>
      {/if}
      {#if promptIsRunning && session.capabilities.canInterrupt && !planeLaunching}
        <button class="stop-button" type="button" disabled={interrupting} onclick={() => void interruptAgentPrompt()} aria-label={tr("Interrupt prompt", "Interromper prompt")} title={steering ? tr("Interrupt prompt · Enter steers the task", "Interromper prompt · Enter direciona a tarefa") : tr("Interrupt prompt · Enter queues", "Interromper prompt · Enter adiciona à fila")}>
          {#if interrupting}<i class="send-spinner"></i>{:else}<LumeIcon name="stop" size={15} />{/if}
        </button>
      {:else}
        <button class:launching={planeLaunching} class="send-button" type="submit" disabled={!prompt.trim() || !canSend || sending || takingControl} aria-label={directMentionTargets.length ? tr(`Send to ${directMentionTargets.map((chat) => chat.name).join(", ")}`, `Enviar para ${directMentionTargets.map((chat) => chat.name).join(", ")}`) : promptIsRunning ? tr("Add to queue", "Adicionar à fila") : tr("Send prompt", "Enviar prompt")} title={directMentionTargets.length ? tr(`Send directly to ${directMentionTargets.map((chat) => chat.name).join(", ")}`, `Enviar diretamente para ${directMentionTargets.map((chat) => chat.name).join(", ")}`) : undefined}>
          {#if planeLaunching}
            {#key planeLaunchId}<span class="plane-launch"><SendPlaneIcon size={16} /></span>{/key}
          {:else if sending || takingControl}
            <i class="send-spinner"></i>
          {:else}
            <SendPlaneIcon size={16} />
          {/if}
        </button>
      {/if}
      </div>
      {#if supportsAgentControls}
      <div class="composer-tools">
        <div class="agent-controls" bind:this={controlsRoot}>
          <button class:active={controlsOpen} class="model-trigger" type="button"
            aria-label={tr("Choose model and effort", "Escolher modelo e esforço")}
            aria-haspopup="dialog" aria-expanded={controlsOpen}
            onclick={() => void toggleAgentControls()}>
            <span>{["codex", "opencode", "grok", "antigravity", "omp"].includes(session.agent)
              ? (modelSettings?.models.find((option) => option.model === selectedModel)?.displayName || selectedModel || "Model")
              : (claudeModels.find((option) => option.model === claudeModel)?.displayName || claudeModel || tr("Model", "Modelo"))}</span>
            {#if currentEffort()}<span class="effort-indicator" style:color={effortTone(currentEffort())} title={tr("Reasoning effort", "Esforço de raciocínio")}>{effortLabel()}</span>{/if}
            {#if (session.agent === "codex" || session.agent === "claude_code") && fastMode}<span class="fast-indicator" title={tr("Fast mode is on", "Modo Fast ligado")}><WorkspaceChatIcon name="fast" size={13} active /></span>{/if}
            <LumeIcon name="chevron-down" size={12} />
          </button>
          {#if controlsOpen}
            <section class="agent-controls-popover" aria-label={tr("Model and effort", "Modelo e esforço")} in:fly={{ y: 7, duration: motionDuration(190), easing: cubicOut }} out:fade={{ duration: motionDuration(120) }}>
              {#if session.controlOrigin !== "lume"}
                <p class="controls-note">{tr("Take control of this session to change its model.", "Assuma o controle desta sessão para mudar o modelo.")}</p>
              {:else if controlsLoading}
                <div class="controls-skel" role="status" aria-busy="true" aria-label={tr("Loading settings…", "Carregando ajustes…")}>
                  <div class="controls-skel-top">
                    <span class="lume-skel" style="width: 30px; height: 30px; border-radius: 9px;"></span>
                    <span class="lume-skel" style="flex: 1; height: 30px; border-radius: 9px;"></span>
                    <span class="lume-skel" style="width: 30px; height: 30px; border-radius: 9px;"></span>
                  </div>
                  <div class="controls-skel-effort">
                    <span class="lume-skel" style="width: 44%; height: 10px;"></span>
                    <span class="lume-skel lume-skel-pill" style="width: 56px; height: 18px;"></span>
                  </div>
                  <span class="lume-skel lume-skel-pill" style="width: 100%; height: 14px;"></span>
                </div>
              {:else}
                {#snippet modelResetButton()}
                  <button class="controls-icon-button model-reset" type="button" disabled={!controlsChanged || modelControlsDisabled}
                    aria-label={tr("Restore the original settings", "Restaurar as configurações originais")}
                    title={tr("Restore the original settings", "Restaurar as configurações originais")}
                    onclick={() => void resetAgentControls()}>
                    <LumeIcon name="reset" size={15} />
                  </button>
                {/snippet}
                {#snippet modelFastButton()}
                  {#if session.agent === "codex" || session.agent === "claude_code"}
                    <button class="controls-icon-button model-fast" class:enabled={fastMode} type="button"
                      disabled={runtimeControlsDisabled || fastSaving || (session.agent === "codex" && !modelSettings) || (session.agent === "claude_code" && !claudeFastModeAvailable)} aria-pressed={fastMode}
                      aria-label={fastMode ? tr("Disable Fast mode", "Desativar modo Fast") : tr("Enable Fast mode", "Ativar modo Fast")}
                      title={session.agent === "claude_code" ? tr("Fast mode needs a supported Opus model and can use more credits", "O modo Fast exige um modelo Opus compatível e pode consumir mais créditos") : tr("Fast mode · higher credit usage", "Modo Fast · maior consumo de créditos")}
                      onclick={() => void toggleFastMode()}>
                      {#key fastMode}<WorkspaceChatIcon name="fast" size={18} active={fastMode} />{/key}
                    </button>
                  {/if}
                {/snippet}
                {#if ["codex", "opencode", "grok", "antigravity", "omp"].includes(session.agent)}
                  {#if modelSettings}
                    <div class="controls-model-row">
                      {@render modelResetButton()}
                      <div class="model-picker">
                      <LumeSelect value={selectedModel}
                        options={modelSettings.models.map((option) => ({ value: option.model, label: option.displayName, description: option.isDefault ? tr("Default", "Padrão") : option.description }))}
                        ariaLabel={tr("Model", "Modelo")} disabled={modelControlsDisabled} minWidth={0} variant="heading" onValueChange={chooseModel} />
                      </div>
                      {@render modelFastButton()}
                    </div>
                  {/if}
                {:else}
                  <div class="controls-model-row">
                    {@render modelResetButton()}
                    <div class="model-picker">
                      <LumeSelect value={claudeModel} options={claudeModelOptions(claudeModels, tr)}
                        ariaLabel={tr("Model", "Modelo")} disabled={modelControlsDisabled} minWidth={0} variant="heading" onValueChange={chooseClaudeModel} />
                    </div>
                    {@render modelFastButton()}
                  </div>
                {/if}
                {#if (session.agent === "opencode" || session.agent === "grok") && modelSettings?.sessionModes?.options.length}
                  <label class="controls-field"><span>{tr("Agent mode", "Modo do agente")}</span>
                    <LumeSelect value={modelSettings.sessionModes.currentMode} options={modelSettings.sessionModes.options}
                      disabled={modelControlsDisabled} ariaLabel={tr("Agent mode", "Modo do agente")} minWidth={190} onValueChange={changeAgentMode} />
                  </label>
                {/if}
                {#if effortValues().length}
                  {@const efforts = effortValues()}
                  {@const activeEffortIndex = currentEffortIndex()}
                  <div class:max={currentEffort().toLowerCase() === "max"} class:ultra={currentEffort().toLowerCase() === "ultra"} class="controls-field effort-field"
                    style={`--effort-tone:${effortTone(currentEffort())};--effort-progress:${effortProgress()}%;--effort-ratio:${effortProgress() / 100};`}>
                    <span>{tr("Reasoning effort", "Esforço de raciocínio")}<b class="effort-pill" aria-live="polite">{effortLabel()}</b></span>
                    <div class="effort-track">
                      <span class="effort-rail" aria-hidden="true">
                        <span class="effort-progress"></span>
                      </span>
                      {#each efforts as effort, index (effort || index)}
                        {@const ratio = efforts.length > 1 ? (index / (efforts.length - 1)) * 100 : 0}
                        <i class="effort-node" class:passed={index <= activeEffortIndex} class:current={index === activeEffortIndex} style:left={`${ratio}%`} aria-hidden="true"></i>
                      {/each}
                      <span class="effort-thumb" aria-hidden="true"></span>
                      <input type="range" min="0" max={Math.max(0, efforts.length - 1)} step="1"
                        value={activeEffortIndex} disabled={modelControlsDisabled}
                        aria-label={tr("Reasoning effort", "Nível de raciocínio")} aria-valuetext={effortLabel()}
                        oninput={chooseEffortIndex} onchange={() => void saveAgentControls()} />
                    </div>
                    {#if efforts.length > 1}
                      <div class="effort-steps" aria-hidden="true">
                        {#each efforts as effort, index (effort || index)}
                          {@const ratio = (index / (efforts.length - 1)) * 100}
                          <button type="button" class:active={index === activeEffortIndex} class:passed={index < activeEffortIndex}
                            disabled={modelControlsDisabled} tabindex="-1" style:left={`${ratio}%`}
                            onclick={() => chooseEffortValue(effort)}>{effortShortLabel(effort)}</button>
                        {/each}
                      </div>
                    {/if}
                  </div>
                {/if}
                {#if promptIsRunning && session.agent !== "opencode" && session.agent !== "grok"}<p class="controls-note">{session.agent === "codex" || session.agent === "antigravity"
                  ? tr("Changes made now will apply when this prompt finishes.", "Mudanças feitas agora serão aplicadas ao final deste prompt.")
                  : tr("Finish or interrupt the current prompt to apply changes.", "Finalize ou interrompa o prompt atual para aplicar mudanças.")}</p>{/if}
                {#if controlsSaving}<p class="controls-saving" role="status">{tr("Saving…", "Salvando…")}</p>{/if}
              {/if}
            </section>
          {/if}
        </div>
        {#if supportsPermissionPicker && sessionPermission}
          <div class="permission-picker" bind:this={permissionMenuRoot}>
            <button class:active={permissionMenuOpen} class="model-trigger permission-trigger tone-{permissionTone(sessionPermission.mode)}" type="button"
              disabled={(session.controlOrigin !== "lume" && !codexCliOwnsSettings) || permissionMenuSaving}
              aria-label={tr("Choose permissions", "Escolher permissões")}
              aria-haspopup="listbox" aria-expanded={permissionMenuOpen}
              title={session.controlOrigin !== "lume" ? tr("Take control of this session to change permissions", "Assuma o controle desta sessão para mudar as permissões") : permissionDescription(sessionPermission.mode, tr, session.agent)}
              onclick={() => void toggleSessionPermissionMenu()}>
              <LumeIcon name="shield" size={14} />
              <span>{permissionLabel(sessionPermission.mode, tr, session.agent)}</span>
              <LumeIcon name="chevron-down" size={12} />
            </button>
            {#if permissionMenuOpen}
              <div class="permission-menu" role="listbox" aria-label={tr("Permissions", "Permissões")} transition:slide={{ duration: 140, easing: cubicOut }}>
                {#each (session.agent === "omp" ? ["full_access", "workspace_write", "custom"].filter((mode) => sessionPermission?.modes.includes(mode)) : sessionPermission.modes) as mode (mode)}
                  <button class:selected={mode === sessionPermission.mode} class="tone-{permissionTone(mode)}" role="option" aria-selected={mode === sessionPermission.mode} type="button" disabled={permissionMenuSaving || permissionMenuLoading} onclick={() => void chooseSessionPermission(mode)}>
                    <span><strong>{permissionLabel(mode, tr, session.agent)}</strong><small>{permissionDescription(mode, tr, session.agent)}</small></span>
                    {#if mode === sessionPermission.mode}<LumeIcon name="check" size={14} />{/if}
                  </button>
                {/each}
                <p class="permission-note">{promptIsRunning ? tr("Applies to the next message.", "Vale para a próxima mensagem.") : tr("Applies to the messages you send from Lume.", "Vale para as mensagens enviadas pelo Lume.")}</p>
              </div>
            {/if}
          </div>
        {/if}
        {#if session.agent === "codex" && collaborationMode === "plan"}
          <span class="plan-chip" title={tr("Plan mode · /plan switches back", "Modo Plan · /plan volta ao padrão")}><WorkspaceChatIcon name="mode-plan" size={13} active />Plan</span>
        {/if}
      </div>
      {/if}
    </div>
  </form>
</article>

<McpAddDialog
  open={mcpAddOpen}
  agent={session.agent}
  agentLabel={session.agentLabel}
  cwd={session.workingDirectory}
  {language}
  onClose={() => (mcpAddOpen = false)}
  onAdded={() => void loadMcpPanel()}
/>

{#if (connectionRequired || (session.status === "failed" && session.statusLabel !== dismissedConnectionError && agentConnectionMessage(session.statusLabel)) || (session.agent === "omp" && session.status === "failed" && /no models available/i.test(session.statusLabel))) && ["claude_code", "opencode", "grok", "antigravity", "deepseek", "codex", "gemini", "omp"].includes(session.agent)}
  <AgentConnectionDialog
    agent={(session.agent === "claude_code" ? "claude" : session.agent) as ConnectableAgent}
    message={connectionRequired ?? (session.agent === "omp" && /no models available/i.test(session.statusLabel) ? tr("No models are available. Configure omp, then retry this session.", "Nenhum modelo está disponível. Configure o omp e tente esta sessão novamente.") : agentConnectionMessage(session.statusLabel) ?? "")}
    {language}
    onSetup={session.agent === "omp" && /no models available/i.test(session.statusLabel) ? () => void setupOmp() : undefined}
    onClose={() => { dismissedConnectionError = session.statusLabel; connectionRequired = null; }} />
{/if}

<style>
  :global(::highlight(lume-find)) { color: inherit; background: color-mix(in srgb, #e9b94a 38%, transparent); }
  :global(::highlight(lume-find-current)) { color: #1b1403; background: #f0b73c; }
  :global(a.github-ref) { padding: 0 5px 0 4px; border-radius: 6px; color: var(--workspace-accent); background: color-mix(in srgb, var(--workspace-accent) 9%, transparent); text-decoration: none; font-weight: 650; white-space: nowrap; }
  :global(a.github-ref:hover) { background: color-mix(in srgb, var(--workspace-accent) 17%, transparent); }
  .github-ref-panel { position: absolute; z-index: 15; top: 62px; right: 18px; width: min(390px, calc(100% - 36px)); max-height: min(70%, 520px); display: flex; flex-direction: column; border: 1px solid var(--workspace-line); border-radius: 14px; color: var(--workspace-text); background: color-mix(in srgb, var(--workspace-raised) 92%, transparent); backdrop-filter: blur(18px) saturate(150%); -webkit-backdrop-filter: blur(18px) saturate(150%); box-shadow: 0 18px 48px rgba(8, 18, 13, .24); overflow: hidden; }
  .github-ref-skel { padding: 13px 12px 15px; display: grid; gap: 9px; }
  .github-ref-skel-row { display: flex; align-items: center; gap: 7px; margin-bottom: 2px; }
  .github-ref-panel > header { padding: 8px 8px 8px 12px; display: flex; align-items: center; gap: 7px; border-bottom: 1px solid var(--workspace-line); color: var(--workspace-muted); }
  .github-ref-panel > header strong { min-width: 0; flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--workspace-strong); font-size: 11px; }
  .github-ref-panel > header button { width: 24px; height: 24px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 6px; color: var(--workspace-muted); background: transparent; cursor: pointer; }
  .github-ref-panel > header button:hover:not(:disabled) { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .github-ref-body { min-height: 0; padding: 11px 12px 0; display: flex; flex-direction: column; gap: 8px; overflow: hidden; }
  .github-ref-body h4 { margin: 0; color: var(--workspace-strong); font-size: 13px; line-height: 1.35; }
  .github-ref-meta, .github-ref-stats, .github-ref-labels { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; color: var(--workspace-muted); font-size: 10px; }
  .github-ref-status { padding: 2px 8px; border-radius: 999px; color: #fff; background: #3f9b69; font-weight: 700; }
  .github-ref-status.closed { background: #c0554f; }
  .github-ref-status.merged { background: #8957e5; }
  .github-ref-status.draft { background: #6e7781; }
  .github-ref-branch { font-family: "SFMono-Regular", Consolas, monospace; }
  .github-ref-stats b.added { color: #3f9b69; }
  .github-ref-stats b.removed { color: #c0554f; }
  .github-ref-check.success { color: #3f9b69; }
  .github-ref-check.failure, .github-ref-check.error { color: #c0554f; }
  .github-ref-check.pending { color: #d0a142; }
  .github-ref-labels span { padding: 1px 7px; border: 1px solid var(--label); border-radius: 999px; color: var(--workspace-text); background: color-mix(in srgb, var(--label) 16%, transparent); }
  .github-ref-text { min-height: 0; max-height: 240px; overflow-y: auto; font-size: 11px; line-height: 1.55; }
  .github-ref-note { margin: 0; padding: 12px; color: var(--workspace-muted); font-size: 11px; line-height: 1.5; }
  .github-ref-panel footer { margin-top: auto; padding: 9px 12px; display: flex; align-items: center; justify-content: space-between; border-top: 1px solid var(--workspace-line); color: var(--workspace-muted); background: var(--workspace-raised); }
  .github-ref-panel footer button { height: 26px; padding: 0 9px; display: inline-flex; align-items: center; gap: 5px; border: 1px solid var(--workspace-line); border-radius: 7px; color: var(--workspace-text); background: transparent; font: inherit; font-size: 10px; font-weight: 700; cursor: pointer; }
  .github-ref-panel footer button:hover { color: var(--workspace-accent); border-color: var(--workspace-accent); }
  .composer .mcp-heading { min-height: 40px; padding: 4px 6px 8px 10px; gap: 10px; }
  .composer .mcp-heading strong { color: var(--workspace-strong); font-size: 13px; font-weight: 750; letter-spacing: 0; text-transform: none; }
  .composer .mcp-heading small { min-width: 0; flex: 1; overflow: hidden; text-overflow: ellipsis; color: var(--workspace-muted); font-size: 11px; font-weight: 600; }
  .mcp-actions { margin-left: auto; display: flex; gap: 4px; }
  .composer .mcp-actions button { width: 28px; height: 28px; padding: 0; display: grid; place-items: center; border: 1px solid var(--workspace-line); border-radius: 8px; color: var(--workspace-muted); background: var(--workspace-subtle); cursor: pointer; transition: color 120ms ease, border-color 120ms ease, background 120ms ease; }
  .composer .mcp-actions button.mcp-add-btn { width: auto; padding: 0 9px; display: inline-flex; align-items: center; gap: 4px; color: var(--workspace-accent); border-color: color-mix(in srgb, var(--workspace-accent) 32%, var(--workspace-line)); background: var(--workspace-accent-soft); font: 700 10.5px/1 var(--lume-font-ui, Inter, sans-serif); }
  .composer .mcp-actions button:hover:not(:disabled) { color: var(--workspace-accent); border-color: color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line)); background: var(--workspace-accent-soft); transform: none; }
  .composer .mcp-actions button:disabled { opacity: .4; cursor: default; }
  .mcp-skel-list { padding: 4px 2px 6px; display: grid; gap: 4px; }
  .mcp-skel-row { min-height: 40px; padding: 6px 8px; display: flex; align-items: center; gap: 9px; }
  .mcp-skel-row .lume-skel { animation-delay: var(--skel-delay, 0ms); }
  .mcp-skel-main { flex: 1; min-width: 0; display: grid; gap: 6px; }
  .find-bar { position: absolute; z-index: 14; top: 62px; right: 18px; width: min(340px, calc(100% - 36px)); padding: 5px 6px 5px 10px; display: flex; align-items: center; gap: 6px; border: 1px solid var(--workspace-line); border-radius: 12px; color: var(--workspace-muted); background: color-mix(in srgb, var(--workspace-raised) 92%, transparent); backdrop-filter: blur(18px) saturate(150%); -webkit-backdrop-filter: blur(18px) saturate(150%); box-shadow: 0 12px 32px rgba(8, 18, 13, .2); }
  .find-bar input { min-width: 0; flex: 1; height: 26px; padding: 0 2px; border: 0; outline: 0; color: var(--workspace-strong); background: transparent; font: inherit; font-size: 12px; }
  .find-count { min-width: 38px; color: var(--workspace-muted); font-size: 10px; text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .find-bar button { width: 24px; height: 24px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 6px; color: var(--workspace-muted); background: transparent; cursor: pointer; }
  .find-bar button:hover:not(:disabled) { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .find-bar button:disabled { opacity: .35; cursor: default; }
  .find-bar .flip { display: grid; transform: rotate(180deg); }
  .session-pane { --pane-status-color: #84948c; --workspace-chat-font-size: calc(max(10px, 12px + var(--workspace-chat-font-adjust)) * var(--lume-chat-unzoom, 1)); --workspace-chat-small-size: calc(max(10px, 10px + var(--workspace-chat-small-adjust)) * var(--lume-chat-unzoom, 1)); --workspace-chat-tiny-size: calc(max(10px, 8px + var(--workspace-chat-tiny-adjust)) * var(--lume-chat-unzoom, 1)); --chat-small-font-size: var(--workspace-chat-small-size); --chat-tiny-font-size: var(--workspace-chat-tiny-size); --activity-summary-height: calc(calc(44px + var(--workspace-chat-font-adjust)) * var(--lume-chat-unzoom, 1)); --activity-row-height: calc(calc(42px + var(--workspace-chat-font-adjust)) * var(--lume-chat-unzoom, 1)); --activity-title-size: calc(max(10px, 11px + var(--workspace-chat-small-adjust)) * var(--lume-chat-unzoom, 1)); --activity-detail-size: calc(max(10px, 9px + var(--workspace-chat-tiny-adjust)) * var(--lume-chat-unzoom, 1)); position: relative; min-width: 0; min-height: 0; height: 100%; container-type: inline-size; display: flex; flex-direction: column; overflow: hidden; background: transparent; animation: pane-arrive 280ms cubic-bezier(.16, 1, .3, 1) both; }
  .session-pane.status-running { --pane-status-color: #4e98ca; }
  .session-pane.status-completed { --pane-status-color: #50aa79; }
  .session-pane.status-permission_required { --pane-status-color: #d0a142; }
  .session-pane.status-failed { --pane-status-color: #c66762; }
  /* Inset a little from the pane edges, so its rounded border does not run into the sidebar's. */
  .pane-title-row { min-width: 0; display: flex; align-items: center; gap: 7px; }
  .pane-header { position: relative; z-index: 2; min-width: 0; min-height: 64px; margin: 0 6px; padding: 10px 14px 10px 17px; display: flex; align-items: center; gap: 10px; flex: 0 0 auto; border-bottom: 1px solid var(--workspace-line); border-radius: 0 0 16px 16px; background: radial-gradient(ellipse 250px 115px at 100% 0%, color-mix(in srgb, var(--pane-status-color) 18%, transparent), transparent 85%), var(--workspace-pane); cursor: grab; user-select: none; }
  .pane-header:active { cursor: grabbing; }
  .pane-header::after { position: absolute; right: 16px; bottom: -1px; left: 16px; height: 1px; background: color-mix(in srgb, var(--workspace-accent) 20%, transparent); content: ""; transform: scaleX(.18); transform-origin: left; transition: transform 320ms cubic-bezier(.16, 1, .3, 1); }
  .session-pane:hover .pane-header::after,
  .session-pane.focused .pane-header::after { transform: scaleX(1); }
  .session-pane.focused .pane-header::after { background: color-mix(in srgb, var(--workspace-accent) 58%, transparent); }
  .agent-mark { width: 38px; height: 38px; display: grid; place-items: center; flex: 0 0 auto; color: var(--workspace-accent); }
  .pane-identity { min-width: 0; flex: 1; display: grid; gap: 2px; }
  .pane-identity strong, .pane-identity small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .pane-identity strong { color: var(--workspace-strong); font-size: 12px; font-weight: 740; letter-spacing: -.015em; }
  .pane-identity small { display: flex; align-items: center; gap: 4px; color: var(--workspace-muted); font-size: 10px; }
  .fork-mark { flex: 0 0 auto; margin-left: 3px; padding: 1px 5px 1px 4px; display: inline-flex; align-items: center; gap: 3px; border-radius: 999px; color: var(--workspace-accent); background: var(--workspace-accent-soft); font-weight: 720; }
  .source-badge, .status-badge { min-height: 23px; padding: 0 7px; display: inline-flex; align-items: center; gap: 5px; flex: 0 0 auto; border: 1px solid var(--workspace-line); border-radius: 7px; color: var(--workspace-muted); background: transparent; font-size: 8px; font-weight: 740; }
  .status-badge { border-color: transparent; background: var(--workspace-subtle); }
  .status-badge i { width: 6px; height: 6px; flex: 0 0 auto; border-radius: 50%; background: var(--pane-status-color); }
  .status-badge.status-running i { animation: status-pulse 1.8s ease-out infinite; }
  .status-badge.status-subagents i { background: var(--workspace-accent); }
  .pane-actions { display: flex; align-items: center; gap: 2px; }
  .agent-alerts { position: relative; flex: 0 0 auto; }
  .agent-alert-trigger { position: relative; width: 29px; height: 29px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 8px; color: #c99535; background: color-mix(in srgb, #c99535 9%, transparent); cursor: pointer; transition: color 140ms ease, background 140ms ease, transform 180ms cubic-bezier(.16, 1, .3, 1); }
  .agent-alert-trigger:hover, .agent-alert-trigger.active { color: #dcaa48; background: color-mix(in srgb, #c99535 16%, var(--workspace-subtle)); }
  .agent-alert-trigger > span { position: absolute; top: -3px; right: -3px; min-width: 14px; height: 14px; padding: 0 3px; display: grid; place-items: center; border: 2px solid var(--workspace-pane); border-radius: 8px; color: #fff8e5; background: #b77b25; font-size: 10px; font-weight: 820; line-height: 1; font-variant-numeric: tabular-nums; }
  .agent-alert-menu { position: absolute; z-index: 24; top: 36px; right: 0; width: min(310px, calc(100cqw - 20px)); max-height: min(330px, calc(100vh - 105px)); overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 13px; color: var(--workspace-text); background: var(--workspace-raised); box-shadow: 0 18px 48px rgba(7, 20, 13, .22); animation: controls-arrive 180ms cubic-bezier(.16, 1, .3, 1) both; }
  .agent-alert-menu > header { min-height: 39px; padding: 0 11px; display: flex; align-items: center; gap: 8px; border-bottom: 1px solid var(--workspace-line); }
  .agent-alert-menu > header strong { flex: 1; color: var(--workspace-strong); font-size: 10px; }
  .agent-alert-menu > header small { min-width: 19px; height: 19px; display: grid; place-items: center; border-radius: 6px; color: #ba842f; background: color-mix(in srgb, #c99535 12%, transparent); font-size: 10px; font-weight: 790; }
  .agent-alert-menu > div { max-height: 286px; overflow-y: auto; overscroll-behavior: contain; scrollbar-width: thin; scrollbar-color: var(--workspace-scroll-thumb) transparent; }
  .agent-alert-menu article { min-height: 44px; padding: 9px 11px; display: grid; grid-template-columns: 22px minmax(0, 1fr); align-items: start; gap: 8px; }
  .agent-alert-menu article + article { border-top: 1px solid color-mix(in srgb, var(--workspace-line) 68%, transparent); }
  .agent-alert-menu article > span { width: 22px; height: 22px; display: grid; place-items: center; border-radius: 7px; color: #c28b31; background: color-mix(in srgb, #c99535 11%, transparent); }
  .agent-alert-menu article.tone-error > span { color: #c96761; background: color-mix(in srgb, #c96761 11%, transparent); }
  .agent-alert-menu p { margin: 1px 0 0; overflow-wrap: anywhere; color: var(--workspace-text); font-size: 10px; line-height: 1.45; }
  .pane-actions > button, .agent-controls > button { width: 29px; height: 29px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 8px; color: var(--workspace-muted); background: transparent; cursor: pointer; transition: color 120ms ease, background 120ms ease, transform 180ms cubic-bezier(.16, 1, .3, 1); }
  .pane-actions > button:hover, .agent-controls > button:hover, .agent-controls > button.active { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .pane-actions > button.active { color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .agent-controls { position: static; }
  .agent-controls-popover { position: absolute; z-index: 12; bottom: calc(100% + 9px); left: 0; width: min(320px, calc(100cqw - 20px)); max-height: min(450px, calc(100vh - 115px)); padding: 15px; overflow: visible; border: 1px solid var(--workspace-line); border-radius: 16px; color: var(--workspace-text); background: color-mix(in srgb, var(--workspace-raised) 92%, transparent); backdrop-filter: blur(18px) saturate(150%); -webkit-backdrop-filter: blur(18px) saturate(150%); box-shadow: 0 20px 60px rgba(8, 18, 13, .22); }
  .controls-field { margin-top: 11px; display: grid; gap: 7px; }
  .agent-controls-popover .controls-field:first-child { margin-top: 0; }
  .controls-field > span { display: flex; align-items: center; justify-content: space-between; color: var(--workspace-muted); font-size: 10px; font-weight: 760; }
  .controls-field > span b { color: var(--effort-tone, var(--workspace-accent)); font-size: 10px; text-transform: capitalize; transition: color 180ms ease, transform 220ms cubic-bezier(.16, 1, .3, 1); }
  .controls-field :global(.lume-select) { width: 100%; }
  .effort-field { gap: 4px; }
  .effort-field > span b.effort-pill { height: 20px; padding: 0 8px; display: inline-flex; align-items: center; border: 1px solid color-mix(in srgb, var(--effort-tone, var(--workspace-accent)) 45%, transparent); border-radius: 999px; color: var(--effort-tone, var(--workspace-accent)); background: color-mix(in srgb, var(--effort-tone, var(--workspace-accent)) 14%, transparent); box-shadow: 0 0 12px color-mix(in srgb, var(--effort-tone, var(--workspace-accent)) 18%, transparent); font-size: 10px; font-weight: 760; letter-spacing: .01em; text-transform: capitalize; transition: color 180ms ease, border-color 180ms ease, background 180ms ease, box-shadow 180ms ease; }
  .effort-track { position: relative; height: 28px; margin: 2px 13px 0; display: flex; align-items: center; isolation: isolate; }
  .effort-rail { position: absolute; right: -11px; left: -11px; height: 14px; border: 1px solid color-mix(in srgb, var(--workspace-muted) 22%, var(--workspace-line)); border-radius: 999px; background: color-mix(in srgb, var(--workspace-pane) 76%, rgba(4, 10, 8, .34)); box-shadow: inset 0 1px 3px rgba(0, 0, 0, .28); overflow: hidden; pointer-events: none; }
  .effort-progress { position: absolute; inset: 0; width: calc(11px + (100% - 22px) * var(--effort-ratio)); border-radius: 999px; background: linear-gradient(90deg, #43b47d 0%, color-mix(in srgb, #43b47d 38%, var(--effort-tone)) 48%, var(--effort-tone) 100%); box-shadow: 0 0 14px color-mix(in srgb, var(--effort-tone) 32%, transparent); transition: width 240ms cubic-bezier(.16, 1, .3, 1), background 180ms ease, box-shadow 180ms ease; }
  .effort-node { position: absolute; z-index: 1; top: 50%; width: 5px; height: 5px; border-radius: 50%; background: color-mix(in srgb, var(--workspace-muted) 42%, var(--workspace-line)); pointer-events: none; transform: translate(-50%, -50%); transition: background 180ms ease, box-shadow 180ms ease, transform 180ms ease, opacity 150ms ease; }
  .effort-node.passed { background: rgba(255, 255, 255, .78); box-shadow: 0 0 5px rgba(255, 255, 255, .35); }
  .effort-node.current { opacity: 0; transform: translate(-50%, -50%) scale(.4); }
  .effort-thumb { position: absolute; z-index: 2; left: var(--effort-progress); box-sizing: border-box; width: 22px; height: 22px; border: 3px solid var(--effort-tone); border-radius: 50%; background: radial-gradient(circle, color-mix(in srgb, var(--effort-tone) 42%, var(--workspace-raised)) 0 42%, #fff 46% 100%); box-shadow: 0 0 0 3px color-mix(in srgb, var(--effort-tone) 24%, transparent), 0 0 14px color-mix(in srgb, var(--effort-tone) 48%, transparent), 0 3px 8px rgba(0, 0, 0, .32); pointer-events: none; transform: translateX(-50%); transition: left 240ms cubic-bezier(.16, 1, .3, 1), border-color 180ms ease, background 180ms ease, transform 180ms cubic-bezier(.16, 1, .3, 1), box-shadow 180ms ease; }
  .effort-track input { position: absolute; z-index: 3; top: 0; right: -11px; bottom: 0; left: -11px; width: calc(100% + 22px); height: 100%; margin: 0; appearance: none; opacity: 0; cursor: pointer; -webkit-tap-highlight-color: transparent; }
  .effort-track:hover .effort-thumb { transform: translateX(-50%) scale(1.08); box-shadow: 0 0 0 4px color-mix(in srgb, var(--effort-tone) 30%, transparent), 0 0 18px color-mix(in srgb, var(--effort-tone) 56%, transparent), 0 4px 10px rgba(0, 0, 0, .36); }
  .effort-track:has(input:active) .effort-thumb { transform: translateX(-50%) scale(1.13); }
  .effort-track:has(input:focus-visible) .effort-rail { outline: 2px solid color-mix(in srgb, var(--workspace-accent) 68%, transparent); outline-offset: 3px; }
  .effort-track:has(input:disabled) { opacity: .46; }
  .effort-track:has(input:disabled) input { cursor: default; }
  .effort-steps { position: relative; height: 18px; margin: 1px 13px 0; }
  .composer .effort-steps > button { position: absolute; top: 0; width: auto; height: 18px; padding: 0 3px; display: inline-flex; align-items: center; justify-content: center; border: 0; border-radius: 5px; color: var(--workspace-muted); background: transparent; font-size: 10px; font-weight: 640; letter-spacing: -.01em; text-transform: capitalize; white-space: nowrap; transform: translateX(-50%); cursor: pointer; transition: color 150ms ease, font-weight 150ms ease; }
  .composer .effort-steps > button:first-child { transform: translateX(-28%); }
  .composer .effort-steps > button:last-child { transform: translateX(-72%); }
  .composer .effort-steps > button:hover:not(:disabled) { color: var(--workspace-strong); background: transparent; }
  .composer .effort-steps > button.passed { color: color-mix(in srgb, var(--workspace-strong) 72%, var(--workspace-muted)); }
  .composer .effort-steps > button.active { color: var(--effort-tone, var(--workspace-accent)); font-weight: 780; }
  .effort-field.max .effort-thumb { animation: max-thumb-pulse 1.8s ease-in-out infinite alternate; }
  .effort-field.ultra .effort-rail { background: linear-gradient(90deg, color-mix(in srgb, #7652c6 28%, transparent), color-mix(in srgb, #b48aff 44%, transparent), color-mix(in srgb, #7652c6 28%, transparent)); background-size: 220% 100%; box-shadow: inset 0 1px 2px rgba(50, 31, 83, .18), 0 3px 12px rgba(154, 112, 232, .2); animation: ultra-slider-flow 2.4s linear infinite; }
  .effort-field.ultra .effort-progress { background: linear-gradient(90deg, #7652c6, #c6a9ff, #8d62df); background-size: 180% 100%; box-shadow: 0 3px 12px rgba(154, 112, 232, .35); animation: ultra-slider-flow 2.4s linear infinite; }
  .effort-field.ultra .effort-thumb { box-shadow: 0 0 0 3px rgba(154, 112, 232, .28), 0 0 16px rgba(154, 112, 232, .56); }
  .controls-model-row { min-width: 0; min-height: 34px; margin-top: 0; display: grid; grid-template-columns: 32px minmax(0, 1fr) 32px; align-items: center; gap: 5px; }
  .model-picker { min-width: 0; width: 100%; }
  .model-picker :global(.lume-select) { width: 100%; }
  .model-picker :global(.lume-select.heading .lume-select-trigger) { box-sizing: border-box; position: relative; width: 100%; height: 32px; min-height: 32px; padding: 0 12px; justify-content: center; border: 1px solid transparent; border-radius: 9px; color: var(--workspace-strong); background: transparent; text-align: center; transition: border-color 150ms ease, background 150ms ease, color 150ms ease; }
  .model-picker :global(.lume-select.heading .lume-select-trigger:hover), .model-picker :global(.lume-select.heading .lume-select-trigger.open) { border-color: color-mix(in srgb, var(--workspace-accent) 24%, var(--workspace-line)); background: var(--workspace-subtle); }
  .model-picker :global(.lume-select.heading .lume-select-trigger > span:first-child) { min-width: 0; flex: 1; overflow: hidden; text-align: center; text-overflow: ellipsis; }
  .model-picker :global(.select-chevron) { display: none; }
  .composer .controls-icon-button { width: 32px; height: 32px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 9px; color: var(--workspace-muted); background: transparent; }
  .composer .controls-icon-button:hover:not(:disabled), .composer .controls-icon-button.enabled { transform: none; color: var(--workspace-accent); background: var(--workspace-subtle); }
  .composer .controls-icon-button:disabled { opacity: .32; }
  .model-control-spacer { width: 32px; height: 32px; }
  .composer .controls-icon-button:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: 2px; }
  .fast-indicator { display: inline-flex; flex: 0 0 auto; color: var(--workspace-accent); }
  .plan-chip { height: 22px; margin-left: 2px; padding: 0 8px 0 5px; display: inline-flex; align-items: center; gap: 4px; border-radius: 999px; color: var(--workspace-accent); background: var(--workspace-accent-soft); font-size: 10px; font-weight: 740; }
  .controls-note { margin: 10px 0 0; color: var(--workspace-muted); font-size: 10px; line-height: 1.5; }
  .controls-skel { display: grid; gap: 12px; padding: 2px 0; }
  .controls-skel-top { display: flex; align-items: center; gap: 6px; }
  .controls-skel-effort { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .controls-saving { margin: 10px 0 0; color: var(--workspace-muted); font-size: 10px; }
  .agent-controls-popover input:disabled { opacity: .45; cursor: default; }
  /* Event popovers stay above messages, never above the sibling composer or header. */
  .portal-anchor { position: relative; z-index: 3; height: 0; flex: 0 0 0; }
  .conversation-shell { position: relative; z-index: 0; isolation: isolate; min-width: 0; min-height: 0; display: flex; flex: 1 1 auto; overflow: hidden; }
  .conversation { --chat-edge-gutter: clamp(28px, 5cqw, 54px); min-width: 0; min-height: 0; width: 100%; padding: 25px var(--chat-edge-gutter) calc(26px + var(--composer-overlap, 0px)); display: flex; flex-direction: column-reverse; flex: 1 1 auto; overflow: auto; overflow-anchor: none; overscroll-behavior: none; scrollbar-width: thin; scrollbar-color: var(--workspace-scroll-thumb) transparent; }
  .conversation-content { width: 100%; max-width: 1040px; min-width: 0; margin-inline: auto; display: flex; flex-direction: column; gap: 15px; flex: 1 0 auto; }
  .conversation-shell.under-composer .conversation { background: linear-gradient(to bottom, transparent, color-mix(in srgb, var(--workspace-pane) 13%, transparent) 30%, color-mix(in srgb, var(--workspace-pane) 69%, transparent) 60%, color-mix(in srgb, var(--workspace-pane) 74%, transparent) 64%) right bottom / 9px calc(var(--composer-overlap) + 34px) no-repeat; }
  .conversation::-webkit-scrollbar { width: 9px; height: 9px; }.conversation::-webkit-scrollbar-track { background: transparent; }.conversation::-webkit-scrollbar-thumb { border: 3px solid transparent; border-radius: 9px; background: var(--workspace-scroll-thumb); background-clip: content-box; }
  .load-earlier-chat { max-width: min(240px, 100%); min-height: 30px; margin: 0 auto 7px; padding: 0 10px; display: inline-flex; align-items: center; justify-content: center; gap: 6px; border: 1px solid var(--workspace-line); border-radius: 8px; color: var(--workspace-muted); background: var(--workspace-subtle); font-size: var(--workspace-chat-small-size); font-weight: 700; cursor: pointer; }
  .load-earlier-chat:hover:not(:disabled) { color: var(--workspace-accent); border-color: color-mix(in srgb, var(--workspace-accent) 32%, var(--workspace-line)); }
  .load-earlier-chat:disabled { opacity: .65; cursor: wait; }
  .load-earlier-icon { display: inline-flex; transform: rotate(180deg); }
  .load-earlier-icon.loading { animation: history-loading 900ms linear infinite; }
  .chat-history-skel { width: 100%; display: flex; flex-direction: column; gap: 14px; padding: 4px 0 6px; }
  .chat-skel-user { align-self: flex-end; max-width: 280px; padding: 11px 13px; display: grid; gap: 7px; border: 1px solid var(--workspace-user-line); border-radius: 14px 14px 4px 14px; background: color-mix(in srgb, var(--workspace-user) 65%, transparent); }
  .chat-skel-agent { align-self: flex-start; width: min(76%, 540px); padding: 4px 2px; display: grid; gap: 8px; }
  .workspace-event-trace { box-sizing: border-box; width: fit-content; max-width: min(100%, 620px); min-width: 0; align-self: flex-start; }
  .workspace-event-trace :global(.activity-cluster) { width: fit-content; max-width: 100%; }
  .conversation-row { position: relative; width: 100%; min-width: 0; }
  .conversation-entry { min-width: 0; display: flex; flex-direction: column; gap: 9px; }
  .time-gutter { position: absolute; top: 0; bottom: 0; left: calc(-1 * var(--chat-edge-gutter)); width: var(--chat-edge-gutter); padding: 6px 4px 0 0; display: flex; justify-content: flex-end; align-items: flex-start; box-sizing: border-box; cursor: default; }
  /* The time sits at the height where the pointer came in, so a long message does not send the eye back to its top. */
  .time-gutter time { position: absolute; top: var(--time-y, 14px); right: 4px; font-size: calc(max(10px, 11px + var(--workspace-chat-small-adjust)) * var(--lume-chat-unzoom, 1)); opacity: 0; transform: translate(3px, -50%); transition: opacity 120ms ease, transform 160ms cubic-bezier(.16, 1, .3, 1); }
  .time-gutter:hover time, .conversation-row:focus-within .time-gutter time { opacity: 1; transform: translate(0, -50%); }
  .message { width: min(92%, 940px); min-width: 0; color: var(--workspace-text); font-size: var(--workspace-chat-font-size); }
  .user-message { --message-collapse-surface: var(--workspace-user); --user-message-font: inherit; --user-message-muted: var(--workspace-muted); --user-message-accent: var(--workspace-accent); width: fit-content; max-width: min(92%, 940px); align-self: flex-end; padding: 9px 12px; border: 1px solid var(--workspace-user-line); border-radius: 14px 14px 4px 14px; background: var(--workspace-user); }
  /* A tab on top of the bubble: the message went in while the agent was still working. */
  .prompt-tabs { align-self: flex-end; margin-bottom: -10px; display: flex; gap: 4px; position: relative; z-index: 1; }
  .prompt-tabs .during-turn-tab { margin-bottom: 0; }
  .remote-origin-tab :global(.lume-icon) { color: var(--workspace-accent); }
  .during-turn-tab { align-self: flex-end; margin-bottom: -10px; padding: 3px 9px 4px; display: inline-flex; align-items: center; gap: 5px; border: 1px solid var(--workspace-user-line); border-bottom: 0; border-radius: 9px 9px 0 0; color: var(--workspace-muted); background: var(--workspace-user); font-size: var(--workspace-chat-tiny-size); font-weight: 700; position: relative; z-index: 1; }
  .during-turn-tab :global(.lume-icon) { color: var(--workspace-accent); }
  .user-message.with-tab { border-top-right-radius: 0; }
  /* A little under the agent's text (13.5px), and following the chat text size setting. */
  .user-message { font-size: calc(max(10px, 13px + var(--workspace-chat-font-adjust)) * var(--lume-chat-unzoom, 1)); }
  .outgoing-row.in-flight .user-message { visibility: hidden; }
  .outgoing-row.delivery-pending .user-message { border-style: dashed; opacity: .76; }
  .user-row.outgoing-replacement { display: none; }
  .composer .auto-compact .switch { position: relative; width: 30px; height: 18px; margin-left: auto; flex: 0 0 auto; border-radius: 999px; background: var(--workspace-line); transition: background-color 200ms var(--lume-ease-apple); }
  .composer .auto-compact .switch::after { position: absolute; top: 2px; left: 2px; width: 14px; height: 14px; border-radius: 999px; background: #fff; box-shadow: 0 1px 3px rgba(0, 0, 0, .2); content: ""; transition: transform 240ms var(--lume-ease-spring), width 150ms var(--lume-ease-apple); }
  .composer .auto-compact:active .switch::after { width: 16px; }
  .composer .auto-compact .switch.on { background: var(--workspace-accent); }
  .composer .auto-compact .switch.on::after { transform: translateX(12px); }
  .composer .auto-compact:active .switch.on::after { transform: translateX(10px); }
  .codex-compact-threshold { padding: 6px 10px; display: flex; align-items: center; justify-content: space-between; gap: 12px; color: var(--workspace-muted); font-size: 10px; }
  .codex-compact-threshold input { width: 52px; padding: 4px; border: 1px solid var(--workspace-line); border-radius: 6px; color: var(--workspace-text); background: var(--workspace-raised); font: inherit; }
  .heavy-context { max-width: 760px; margin: 0 auto 8px; padding: 6px 6px 6px 12px; display: flex; align-items: center; gap: 8px; border: 1px solid color-mix(in srgb, #c9963d 45%, var(--workspace-line)); border-radius: 12px; color: var(--workspace-text); background: color-mix(in srgb, #c9963d 10%, var(--workspace-raised)); font-size: 11px; line-height: 1.4; }
  .heavy-context span { min-width: 0; flex: 1; }
  .composer .heavy-context button { width: auto; height: 26px; padding: 0 10px; border-radius: 8px; font-size: 11px; font-weight: 700; color: var(--workspace-strong); background: color-mix(in srgb, #c9963d 24%, transparent); }
  .composer .heavy-context .heavy-compact { display: inline-flex; align-items: center; justify-content: center; gap: 6px; white-space: nowrap; }
  .composer .heavy-context button.heavy-dismiss { width: 22px; height: 22px; padding: 0; border-radius: 50%; color: var(--workspace-muted); background: transparent; }
  .composer .heavy-context button:hover:not(:disabled) { background: color-mix(in srgb, #c9963d 36%, transparent); }
  .attached-notes { max-width: 760px; margin: 0 auto 8px; display: flex; flex-wrap: wrap; gap: 5px; }
  .note-chip { max-width: 220px; min-height: 24px; padding: 0 3px 0 8px; display: inline-flex; align-items: center; gap: 5px; border: 1px solid color-mix(in srgb, var(--workspace-accent) 30%, var(--workspace-line)); border-radius: 999px; color: var(--workspace-accent); background: var(--workspace-accent-soft); font-size: 11px; font-weight: 650; }
  .note-chip small { min-width: 0; overflow: hidden; color: var(--workspace-strong); font-size: 11px; text-overflow: ellipsis; white-space: nowrap; }
  .composer .note-chip button { width: 18px; height: 18px; padding: 0; box-shadow: none; display: grid; flex: 0 0 auto; place-items: center; border: 0; border-radius: 50%; color: var(--workspace-muted); background: transparent; cursor: pointer; }
  .composer .note-chip button:hover:not(:disabled) { color: var(--workspace-strong); background: color-mix(in srgb, var(--workspace-accent) 16%, transparent); border-radius: 50%; }
  .composer .note-chip button:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: 1px; border-radius: 50%; }
  .user-message .attachments .note-chip { padding: 0 8px; }
  /* Shown with the row, like the response actions; the button stays reachable by keyboard. */
  .prompt-actions { margin-top: -5px; display: flex; justify-content: flex-end; opacity: 0; transition: opacity 140ms ease; }
  .user-row:hover .prompt-actions, .prompt-actions:focus-within { opacity: 1; }
  .prompt-actions button { width: 22px; height: 22px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 6px; color: var(--workspace-faint); background: transparent; cursor: pointer; }
  .prompt-actions button:hover, .prompt-actions button:focus-visible { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .user-row.targeted .user-message { outline: 2px solid var(--workspace-accent); outline-offset: 3px; }
  .agent-message { align-self: flex-start; padding: 3px 0 7px; }
  :global(.workspace.agent-message-surface) .agent-message { padding: 11px 15px 9px; border: 1px solid var(--workspace-line); border-radius: 14px 14px 14px 4px; background: color-mix(in srgb, var(--workspace-raised) 93%, transparent); box-shadow: 0 6px 22px rgba(8, 18, 13, .08); }
  .analysis-message header { margin-bottom: 7px; display: flex; align-items: center; gap: 8px; }
  .analysis-message header strong { min-width: 0; flex: 1; color: var(--workspace-strong); font-size: var(--workspace-chat-small-size); font-weight: 750; }
  time { color: var(--workspace-faint); font-size: var(--workspace-chat-tiny-size); font-variant-numeric: tabular-nums; }
  .response-footer { min-height: 25px; margin-top: 8px; display: flex; align-items: center; gap: 8px; }
  .final-actions { min-height: 24px; display: flex; justify-content: flex-start; gap: 2px; opacity: .35; transition: opacity 140ms ease; }
  .agent-row:hover .final-actions, .final-actions:focus-within { opacity: 1; }
  .final-actions button { width: 24px; height: 24px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 7px; color: var(--workspace-faint); background: transparent; cursor: pointer; transition: color 120ms ease, background 120ms ease, transform 120ms ease; }
  .final-actions button:hover, .final-actions button:focus-visible, .final-actions button.active { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .final-actions button:active { transform: scale(.92); }
  .final-actions button:disabled { cursor: wait; opacity: .55; }
  .final-actions button.loading :global(.lume-icon) { animation: history-loading 800ms linear infinite; }
  .markdown-content { min-width: 0; overflow-wrap: anywhere; font-size: var(--workspace-chat-font-size); line-height: 1.68; word-break: break-word; }
  .agent-message .markdown-content { font-family: var(--lume-font-ui, Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif); font-size: calc(max(10px, 13.5px + var(--workspace-chat-font-adjust)) * var(--lume-chat-unzoom, 1)); font-weight: 430; line-height: 1.72; letter-spacing: -.012em; font-kerning: normal; }
  .agent-message .markdown-content :global(strong) { font-weight: 720; letter-spacing: -.018em; }
  .agent-message .markdown-content :global(pre) { font-size: calc(max(10px, 11px + var(--workspace-chat-small-adjust)) * var(--lume-chat-unzoom, 1)); line-height: 1.62; }
  .markdown-content :global(p) { margin: 0 0 .75em; }.markdown-content :global(p:last-child) { margin-bottom: 0; }
  .markdown-content :global(strong) { color: var(--workspace-strong); font-weight: 790; }
  .markdown-content :global(em) { font-style: italic; }
  .markdown-content :global(del) { color: var(--workspace-faint); }
  .markdown-content :global(a) { border-radius: 3px; color: var(--workspace-accent); font-weight: 650; text-decoration: underline; text-decoration-color: color-mix(in srgb, var(--workspace-accent) 42%, transparent); text-underline-offset: 2px; box-decoration-break: clone; transition: background-color 140ms ease, text-decoration-color 140ms ease; }
  .markdown-content :global(a:hover), .markdown-content :global(a:focus-visible) { background-color: color-mix(in srgb, var(--workspace-accent) 10%, transparent); text-decoration-color: currentColor; }
  .markdown-content :global(.inline-file-badge) { max-width: min(100%, 250px); min-height: 19px; padding: 1px 5px 1px 4px; display: inline-flex; align-items: center; gap: 4px; vertical-align: -.24em; border: 1px solid var(--workspace-line); border-radius: 6px; color: var(--workspace-strong); background: var(--workspace-subtle); font-size: .9em; line-height: 1.3; white-space: nowrap; }
  .markdown-content :global(button.inline-file-badge) { font-family: inherit; cursor: pointer; }
  .markdown-content :global(button.inline-file-badge:hover), .markdown-content :global(button.inline-file-badge:focus-visible) { border-color: color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line)); color: var(--workspace-accent); }
  .markdown-content :global(.inline-file-name) { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .markdown-content :global(.inline-file-icon) { width: 13px; height: 13px; flex: 0 0 auto; fill: none; stroke: currentColor; stroke-width: 1.35; stroke-linecap: round; stroke-linejoin: round; }
  .markdown-content :global(.inline-file-icon.brand) { stroke: none; opacity: .9; }
  .markdown-content :global(.inline-file-icon.brand.monochrome) { filter: var(--file-monochrome-filter, grayscale(1) brightness(0) contrast(.88)); opacity: var(--file-monochrome-opacity, .72); }
  .markdown-content :global(.inline-file-icon.brand.multicolor) { filter: none; opacity: .94; }
  .markdown-content :global(.inline-file-icon.brand *) { stroke: none !important; }
  .markdown-content :global(.inline-file-icon-wrap) { position: relative; display: inline-grid; place-items: center; flex: 0 0 auto; }
  .markdown-content :global(.inline-test-badge) { position: absolute; top: -3px; left: -3px; width: 8px; height: 8px; fill: #fff; stroke: rgba(0, 0, 0, .6); stroke-width: 2.4; stroke-linejoin: round; pointer-events: none; }
  .markdown-content :global(.inline-file-icon.maintained) { fill: currentColor; stroke: none; }
  .markdown-content :global(ul), .markdown-content :global(ol) { margin: .65em 0 .95em; padding-left: 1.6em; }
  .markdown-content :global(li) { margin: .35em 0; padding-left: .12em; }
  .markdown-content :global(ol > li::marker) { color: var(--workspace-accent); font-weight: 800; font-variant-numeric: tabular-nums; }
  .markdown-content :global(blockquote) { margin: .6em 0; padding: .3em .75em; border-left: 2px solid var(--workspace-accent); color: var(--workspace-muted); background: var(--workspace-subtle); }
  .markdown-content :global(:not(pre) > code) { padding: .08em .3em; border-radius: 4px; color: var(--workspace-accent); background: var(--workspace-subtle); font-size: .92em; }
  .markdown-content :global(h1), .markdown-content :global(h2), .markdown-content :global(h3) { margin: 1.5em 0 .58em; color: var(--workspace-strong); line-height: 1.25; letter-spacing: -.02em; }
  .markdown-content :global(h1) { font-size: 1.42em; font-weight: 790; }
  .markdown-content :global(h2) { font-size: 1.24em; font-weight: 770; }
  .markdown-content :global(h3) { font-size: 1.1em; font-weight: 750; }
  .markdown-content :global(h1 + p), .markdown-content :global(h2 + p), .markdown-content :global(h3 + p) { margin-top: .1em; }
  .markdown-content :global(pre) { max-width: 100%; padding: 11px 12px; overflow: auto; border: 1px solid var(--workspace-line); border-radius: 10px; background: var(--workspace-code); font: var(--workspace-chat-small-size)/1.6 var(--lume-font-code, "SFMono-Regular", Consolas, monospace); }
  .markdown-content :global(pre code) { padding: 0; color: inherit; background: transparent; white-space: pre-wrap; word-break: break-word; }
  .markdown-content :global(code) { overflow-wrap: anywhere; font-family: var(--lume-font-code, "SFMono-Regular", Consolas, monospace); }
  /* The wrapper scrolls; the table stays a real table so head and body share one set of column widths. */
  .markdown-content :global(.markdown-table-wrap) { box-sizing: border-box; width: 100%; max-width: 100%; margin: .7em 0; overflow-x: auto; border: 1px solid var(--workspace-line); border-radius: 9px; }
  .markdown-content :global(table) { width: 100%; border-collapse: collapse; }
  .markdown-content :global(th), .markdown-content :global(td) { min-width: 88px; padding: 7px 9px; overflow-wrap: anywhere; border-right: 1px solid var(--workspace-line); border-bottom: 1px solid var(--workspace-line); text-align: left; vertical-align: top; word-break: normal; }
  .markdown-content :global(th:last-child), .markdown-content :global(td:last-child) { border-right: 0; }
  .markdown-content :global(tbody tr:last-child td) { border-bottom: 0; }
  .markdown-content :global(th) { color: var(--workspace-strong); background: var(--workspace-subtle); font-size: var(--workspace-chat-small-size); }
  .markdown-content :global(.align-center) { text-align: center; }
  .markdown-content :global(.align-right) { text-align: right; }
  .markdown-content :global(img) { max-width: 100%; height: auto; border-radius: 9px; }
  .markdown-content :global(hr) { margin: 1em 0; border: 0; border-top: 1px solid var(--workspace-line); }
  .response-duration { width: max-content; display: block; color: var(--workspace-muted); font-size: var(--workspace-chat-small-size); font-weight: 600; font-variant-numeric: tabular-nums; }
  .analysis-message { min-width: 0; padding: 5px 0 7px; color: var(--workspace-muted); }
  .analysis-message .markdown-content { font-size: calc(max(10px, 11px + var(--workspace-chat-small-adjust)) * var(--lume-chat-unzoom, 1)); line-height: 1.62; }
  .changed-files { width: fit-content; max-width: 100%; min-width: 0; margin-top: 2px; }
  .changed-files.open { width: min(100%, 560px); }
  .changed-files-toggle { min-height: 29px; max-width: 100%; padding: 5px 8px; display: flex; align-items: center; gap: 7px; border: 1px solid var(--workspace-line); border-radius: 8px; color: var(--workspace-muted); background: var(--workspace-subtle); font: 720 var(--workspace-chat-small-size)/1.3 var(--lume-font-ui, Inter, sans-serif); cursor: pointer; }
  .changed-files-toggle:hover, .changed-files-toggle:focus-visible { color: var(--workspace-strong); border-color: var(--workspace-accent); }
  .changed-files-toggle > span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .changed-files-toggle > :global(.lume-icon:last-child) { margin-left: 3px; transition: transform 160ms cubic-bezier(.16, 1, .3, 1); }
  .changed-files.open .changed-files-toggle > :global(.lume-icon:last-child) { transform: rotate(180deg); }
  .changed-files-list { min-width: 0; margin: 4px 0 0 2px; display: grid; gap: 2px; }
  .changed-file { min-width: 0; min-height: 28px; padding: 3px 5px; display: flex; align-items: center; gap: 7px; border: 0; border-radius: 7px; color: var(--workspace-text); background: transparent; font: calc(max(10px, 9px + var(--workspace-chat-tiny-adjust)) * var(--lume-chat-unzoom, 1))/1.4 var(--lume-font-code, "SFMono-Regular", Consolas, monospace); text-align: left; cursor: pointer; transition: color 120ms ease, background 120ms ease; }
  .changed-file:hover { color: var(--workspace-strong); background: var(--workspace-subtle); }
  .changed-file > span { min-width: 0; flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .changed-file > :global(.lume-icon:last-child) { color: var(--workspace-faint); opacity: 0; transform: translateX(-3px) rotate(-90deg); transition: color 120ms ease, opacity 120ms ease, transform 180ms cubic-bezier(.16, 1, .3, 1); }
  .changed-file:hover > :global(.lume-icon:last-child), .changed-file:focus-visible > :global(.lume-icon:last-child) { color: var(--workspace-accent); opacity: 1; transform: translateX(0) rotate(-90deg); }
  .changed-files b { font-size: var(--workspace-chat-tiny-size); font-variant-numeric: tabular-nums; }.added { color: #438f67; }.removed { color: #b96862; }
  .attachments { margin-top: 10px; display: flex; flex-wrap: wrap; gap: 7px; }
  .attachments span { max-width: 190px; padding: 6px 8px; overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 7px; font-size: 10px; text-overflow: ellipsis; white-space: nowrap; }
  .empty-chat { margin: auto; display: grid; justify-items: center; gap: 7px; color: var(--workspace-faint); text-align: center; }
  .empty-chat strong { color: var(--workspace-muted); font-size: 12px; }.empty-chat span { max-width: 270px; font-size: 10px; line-height: 1.5; }
  .agent-typing { width: fit-content; min-height: 46px; padding: 0 3px; display: flex; align-items: center; gap: 10px; color: #4e98ca; }
  .agent-typing .typing-label { color: transparent; background: linear-gradient(90deg, #67837a 10%, #5aa1ce 44%, #a3d2ef 53%, #5aa1ce 62%, #67837a 90%); background-size: 240% 100%; background-clip: text; font-size: 12px; font-weight: 720; letter-spacing: -.01em; animation: thinking-label-shimmer 1.75s linear infinite; }
  .typing-elapsed { padding-left: 9px; border-left: 1px solid var(--workspace-line); color: var(--workspace-muted); font-size: 10px; font-weight: 650; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .latest-button { position: absolute; right: 18px; bottom: calc(30px + var(--composer-overlap, 0px)); z-index: 3; width: 30px; height: 30px; display: grid; place-items: center; border: 1px solid var(--workspace-line); border-radius: 10px; color: var(--workspace-accent); background: var(--workspace-raised); box-shadow: 0 5px 16px rgba(17, 35, 27, .09); cursor: pointer; }
  .environment-dock { position: absolute; left: 18px; z-index: 1; }
  .session-pane.has-environments .conversation { padding-bottom: calc(66px + var(--composer-overlap, 0px)); }
  .sources-scrim { position: absolute; z-index: 5; inset: 64px 0 0; padding: 0; border: 0; background: color-mix(in srgb, var(--workspace-pane) 30%, transparent); backdrop-filter: blur(4px); -webkit-backdrop-filter: blur(4px); cursor: default; }
  .sources-sidebar { position: absolute; z-index: 6; top: 64px; right: 0; bottom: 0; width: min(340px, 88%); min-width: 0; display: flex; flex-direction: column; border-left: 1px solid var(--workspace-line); color: var(--workspace-text); background: color-mix(in srgb, var(--workspace-raised) 93%, transparent); backdrop-filter: blur(18px) saturate(150%); -webkit-backdrop-filter: blur(18px) saturate(150%); box-shadow: -16px 0 46px rgba(8, 18, 13, .14); }
  .sources-sidebar > header { min-height: 57px; padding: 10px 12px 10px 15px; display: flex; align-items: center; gap: 10px; border-bottom: 1px solid var(--workspace-line); }
  .sources-sidebar > header > span { min-width: 0; flex: 1; display: grid; gap: 2px; }
  .sources-sidebar > header strong { color: var(--workspace-strong); font-size: 12px; }
  .sources-sidebar > header small { color: var(--workspace-muted); font-size: 10px; }
  .sources-sidebar > header button { width: 29px; height: 29px; display: grid; place-items: center; border: 0; border-radius: 8px; color: var(--workspace-muted); background: transparent; cursor: pointer; }
  .sources-sidebar > header button:hover { color: var(--workspace-strong); background: var(--workspace-subtle); }
  .sources-list { min-height: 0; padding: 9px; display: grid; align-content: start; gap: 3px; overflow-y: auto; scrollbar-width: thin; }
  .sources-list a, .source-item { min-width: 0; padding: 9px; display: grid; grid-template-columns: 27px minmax(0, 1fr); gap: 8px; border-radius: 9px; color: inherit; text-decoration: none; }
  .sources-list a:hover { background: var(--workspace-subtle); }
  .source-icon { width: 27px; height: 27px; display: grid; place-items: center; border-radius: 8px; color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .sources-list a > span:last-child, .source-item > span:last-child { min-width: 0; display: grid; gap: 2px; }
  .sources-list strong, .sources-list small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sources-list strong { color: var(--workspace-strong); font-size: 10px; }
  .sources-list small { color: var(--workspace-muted); font-size: 10px; }
  .sources-empty { min-height: 190px; padding: 28px 18px; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 6px; color: var(--workspace-faint); text-align: center; }
  .sources-empty strong { color: var(--workspace-muted); font-size: 11px; }.sources-empty span { max-width: 220px; font-size: 10px; line-height: 1.5; }
  .prompt-index-search { min-height: 38px; margin: 9px 11px 3px; padding: 0 8px 0 10px; display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 7px; border: 1px solid var(--workspace-line); border-radius: 10px; color: var(--workspace-muted); background: var(--workspace-pane); transition: border-color 140ms ease, background 140ms ease, box-shadow 180ms cubic-bezier(.16, 1, .3, 1); }
  .prompt-index-search:focus-within { color: var(--workspace-accent); border-color: color-mix(in srgb, var(--workspace-accent) 56%, var(--workspace-line)); background: var(--workspace-raised); box-shadow: 0 5px 16px color-mix(in srgb, var(--workspace-accent) 10%, transparent); }
  .prompt-index-search input { width: 100%; min-width: 0; padding: 9px 0; border: 0; outline: 0; color: var(--workspace-strong); background: transparent; font: inherit; font-size: 10px; line-height: 1.2; caret-color: var(--workspace-accent); }
  .prompt-index-search input::placeholder { color: var(--workspace-faint); opacity: 1; }
  .prompt-index-search input::-webkit-search-cancel-button { display: none; }
  .prompt-index-search button { width: 24px; height: 24px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 7px; color: var(--workspace-muted); background: transparent; cursor: pointer; }
  .prompt-index-search button:hover { color: var(--workspace-strong); background: var(--workspace-subtle); }
  .prompt-index-search button:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: 1px; }
  .prompt-index-list { min-height: 0; padding: 8px; display: flex; flex-direction: column; gap: 3px; overflow-y: auto; scrollbar-width: thin; }
  .prompt-index-list > button:not(.prompt-index-more) { min-width: 0; padding: 10px 11px; display: grid; gap: 5px; border: 0; border-radius: 9px; color: var(--workspace-text); background: transparent; text-align: left; cursor: pointer; }
  .prompt-index-list > button:not(.prompt-index-more):hover, .prompt-index-list > button.locating { background: var(--workspace-subtle); }
  .prompt-index-list > button:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: -2px; }
  .prompt-index-list > button:disabled { cursor: wait; }
  .prompt-index-list time { color: var(--workspace-muted); font-size: 10px; font-variant-numeric: tabular-nums; }
  .prompt-index-list button > span { min-width: 0; overflow: hidden; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; color: var(--workspace-strong); font-size: 11px; line-height: 1.45; overflow-wrap: anywhere; }
  .prompt-index-empty, .prompt-index-error, .prompt-index-loading { margin: 12px; color: var(--workspace-muted); font-size: 10px; line-height: 1.5; }
  .prompt-index-skel { padding: 4px 2px; display: grid; gap: 4px; }
  .prompt-index-skel-row { padding: 10px 11px; display: grid; gap: 6px; border-radius: 9px; }
  .prompt-index-skel-row .lume-skel { animation-delay: var(--skel-delay, 0ms); }
  .prompt-index-error { color: var(--workspace-danger, #b96862); }
  .prompt-index-more { min-height: 32px; margin: 7px 4px; border: 1px solid var(--workspace-line); border-radius: 8px; color: var(--workspace-accent); background: var(--workspace-subtle); font-size: 10px; font-weight: 700; cursor: pointer; }
  .prompt-index-more:hover { border-color: var(--workspace-accent); }
  @keyframes history-loading { to { transform: rotate(540deg); } }
  .takeover-backdrop { position: absolute; z-index: 8; inset: 0; padding: 18px; display: grid; place-items: center; background: color-mix(in srgb, var(--workspace-pane) 58%, transparent); backdrop-filter: blur(3px); animation: takeover-fade 140ms ease-out both; }
  .takeover-dialog { position: relative; inset: auto; width: min(360px, 100%); margin: 0; padding: 16px; display: grid; grid-template-columns: 34px minmax(0, 1fr); gap: 11px; border: 1px solid var(--workspace-line); border-radius: 14px; color: var(--workspace-text); background: var(--workspace-raised); box-shadow: 0 18px 55px rgba(8, 18, 13, .18); animation: takeover-arrive 220ms cubic-bezier(.16, 1, .3, 1) both; }
  .takeover-mark { width: 32px; height: 32px; display: grid; place-items: center; border-radius: 9px; color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .takeover-dialog strong { display: block; margin-top: 1px; color: var(--workspace-strong); font-size: 11px; }
  .takeover-dialog p { margin: 5px 0 0; color: var(--workspace-muted); font-size: 10px; line-height: 1.5; }
  .takeover-dialog footer { grid-column: 1 / -1; margin-top: 4px; display: flex; justify-content: flex-end; gap: 7px; }
  .takeover-dialog footer button { min-height: 31px; padding: 0 11px; border: 1px solid var(--workspace-line); border-radius: 9px; color: var(--workspace-muted); background: transparent; font-size: 10px; font-weight: 720; cursor: pointer; }
  .takeover-dialog footer button:hover:not(:disabled) { color: var(--workspace-strong); background: var(--workspace-subtle); }
  .takeover-dialog footer .takeover-primary { border-color: transparent; color: #f5fbf7; background: var(--workspace-accent); }
  .takeover-dialog footer button:disabled { opacity: .55; cursor: default; }
  .writer-conflict-backdrop { position: absolute; z-index: 12; inset: 0; padding: clamp(12px, 3cqw, 24px); display: grid; place-items: center; background: color-mix(in srgb, var(--workspace-pane) 66%, transparent); backdrop-filter: blur(4px); animation: takeover-fade 150ms ease-out both; }
  .writer-conflict-dialog { position: relative; inset: auto; width: min(420px, 100%); max-height: min(92%, 440px); margin: 0; padding: 19px; overflow: auto; display: grid; grid-template-columns: 36px minmax(0, 1fr); gap: 12px; border: 1px solid color-mix(in srgb, var(--workspace-accent) 22%, var(--workspace-line)); border-radius: 16px; color: var(--workspace-text); background: var(--workspace-raised); box-shadow: 0 22px 72px rgba(8, 18, 13, .26); animation: takeover-arrive 240ms cubic-bezier(.16, 1, .3, 1) both; }
  .writer-conflict-mark { width: 34px; height: 34px; display: grid; place-items: center; border-radius: 10px; color: var(--workspace-accent); background: var(--workspace-accent-soft); }
  .writer-conflict-copy { min-width: 0; }
  .writer-conflict-copy strong { display: block; padding-top: 2px; color: var(--workspace-strong); font-size: 12px; line-height: 1.35; }
  .writer-conflict-copy p { margin: 8px 0 0; color: var(--workspace-muted); font-size: 10px; line-height: 1.55; }
  .writer-conflict-error { grid-column: 1 / -1; margin: 0; padding: 8px 10px; border-radius: 8px; color: var(--workspace-danger, #b96862); background: color-mix(in srgb, var(--workspace-danger, #b96862) 9%, transparent); font-size: 10px; line-height: 1.45; overflow-wrap: anywhere; }
  .writer-conflict-dialog footer { grid-column: 1 / -1; margin-top: 5px; display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 7px; }
  .writer-conflict-dialog footer button { min-height: 34px; padding: 0 11px; border: 1px solid var(--workspace-line); border-radius: 9px; color: var(--workspace-muted); background: transparent; font-size: 10px; font-weight: 720; cursor: pointer; transition: color 130ms ease, background 130ms ease, border-color 130ms ease, transform 160ms cubic-bezier(.16, 1, .3, 1); }
  .writer-conflict-dialog footer button:hover:not(:disabled) { color: var(--workspace-strong); background: var(--workspace-subtle); }
  .writer-conflict-dialog footer .writer-conflict-primary { border-color: transparent; color: #f5fbf7; background: var(--workspace-accent); }
  .writer-conflict-dialog footer button:disabled { opacity: .55; cursor: default; }
  /* Only the field is solid. The form floats over the chat; the chat fades out behind it. */
  .composer { position: relative; z-index: 2; min-width: 0; flex: 0 0 auto; padding: 12px clamp(14px, 4cqw, 28px) 15px; border-top: 0; background: transparent; transition: opacity 160ms ease; }
  .composer.crossfade-out { opacity: 0; pointer-events: none; transition-duration: 110ms; }
  .composer.crossfade-in { opacity: 0; pointer-events: none; transition: none; }
  .composer:not(.fresh) { position: absolute; right: 0; bottom: 0; left: 0; padding-top: 6px; pointer-events: none; }
  .composer:not(.fresh) > :global(*) { pointer-events: auto; }
  /* Stops short of the chat's 9px scrollbar so the thumb stays on top; the conversation paints the same fade under the scrollbar. */
  .composer:not(.fresh)::before { position: absolute; z-index: -1; top: -34px; right: 9px; bottom: 0; left: 0; background: linear-gradient(to bottom, transparent, color-mix(in srgb, var(--workspace-pane) 74%, transparent) 64%); content: ""; pointer-events: none; -webkit-backdrop-filter: blur(7px); backdrop-filter: blur(7px); -webkit-mask-image: linear-gradient(to bottom, transparent, #000 60%); mask-image: linear-gradient(to bottom, transparent, #000 60%); }
  .composer.controls-open:not(.fresh)::before { -webkit-backdrop-filter: none; backdrop-filter: none; }
  .composer.fresh { position: absolute; top: 50%; right: 0; left: 0; z-index: 3; border-top: 0; background: transparent; transform: translateY(-50%); }
  .composer-welcome { max-width: 760px; margin: 0 auto 24px; display: flex; align-items: center; justify-content: center; gap: 13px; }
  .composer-welcome strong { color: var(--workspace-strong); font-size: clamp(15px, 2.2cqw, 22px); font-weight: 710; letter-spacing: -.025em; }
  .queue-tray { --queue: #4e98ca; max-width: 760px; margin: 0 auto 8px; padding: 5px 5px 7px 8px; display: flex; flex-direction: column; gap: 3px; border: 1px solid color-mix(in srgb, var(--queue) 25%, var(--workspace-line)); border-radius: 12px; background: color-mix(in srgb, var(--queue) 7%, var(--workspace-raised)); }
  .queue-tray header { min-height: 26px; display: flex; align-items: center; gap: 7px; }
  .queue-tray header i { width: 18px; height: 18px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 6px; color: var(--queue); background: color-mix(in srgb, var(--queue) 12%, transparent); font-size: 10px; font-style: normal; font-weight: 800; }
  .queue-tray header b { min-width: 0; flex: 1; color: var(--queue); font-size: 10px; }
  .composer .queue-tray button { width: auto; height: auto; min-width: 0; border: 0; color: inherit; background: transparent; font: inherit; transform: none; }
  .composer .queue-tray .queue-toggle { width: 24px; height: 24px; padding: 0; display: grid; place-items: center; border-radius: 7px; color: var(--workspace-muted); }
  .queue-toggle span { display: grid; transition: rotate 180ms var(--lume-ease-out); }
  .queue-toggle span.open { rotate: 180deg; }
  .composer .queue-tray .queue-steer { min-width: max-content; height: 26px; padding: 0 8px; display: flex; align-items: center; gap: 5px; border-radius: 7px; color: var(--queue); font-size: 10px; font-weight: 780; }
  .composer .queue-tray :is(.queue-toggle, .queue-steer):hover:not(:disabled) { background: color-mix(in srgb, var(--queue) 10%, transparent); }
  .queue-tray ol { margin: 0; padding: 0 0 0 25px; display: flex; flex-direction: column; gap: 7px; list-style: none; }
  .queue-tray.expanded ol { max-height: 260px; overflow-y: auto; padding-right: 4px; }
  .queue-tray li { min-width: 0; display: flex; gap: 7px; }
  .queue-index { flex: none; width: 16px; padding-top: 1px; color: var(--workspace-muted); font-size: 10px; font-weight: 800; text-align: right; }
  .queue-body { min-width: 0; flex: 1; display: flex; flex-direction: column; gap: 5px; }
  .composer .queue-tray .queue-text { width: 100%; display: block; padding: 0; color: var(--workspace-strong); font-size: 12px; line-height: 1.4; text-align: left; white-space: pre-wrap; overflow-wrap: anywhere; cursor: pointer; }
  .composer .queue-tray .queue-text.clamped { display: -webkit-box; overflow: hidden; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; }
  .queue-attachments { display: flex; flex-wrap: wrap; align-items: center; gap: 5px; }
  .queue-file { max-width: 180px; height: 22px; padding: 0 7px; display: inline-flex; align-items: center; gap: 4px; overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 6px; color: var(--workspace-muted); background: var(--workspace-raised); font-size: 10px; font-weight: 650; text-overflow: ellipsis; white-space: nowrap; }
  .composer .queue-tray .queue-more { align-self: flex-start; margin-left: 25px; padding: 0; color: var(--queue); font-size: 10px; font-weight: 740; cursor: pointer; }
  .composer .queue-tray .queue-more:hover { text-decoration: underline; }
  .composer .queue-tray button:hover :global(.lume-icon) { transform: none; }
  @media (prefers-reduced-motion: reduce) { .queue-toggle span { transition: none; } }
  .pending-attachments { max-width: 760px; margin: 0 auto 8px; display: flex; flex-wrap: wrap; gap: 7px; }
  .pending-attachments > span { position: relative; width: 54px; height: 42px; display: flex; align-items: center; gap: 6px; overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 9px; color: var(--workspace-muted); background: var(--workspace-raised); }
  .pending-attachments > span.file { width: min(170px, 44cqw); padding: 0 26px 0 9px; }
  .pending-attachments small { min-width: 0; overflow: hidden; font-size: 10px; font-weight: 650; text-overflow: ellipsis; white-space: nowrap; }
  .composer .pending-attachments button { position: absolute; top: 3px; right: 3px; width: 18px; height: 18px; padding: 0; display: grid; place-items: center; border: 1px solid color-mix(in srgb, var(--workspace-line) 75%, transparent); border-radius: 6px; color: var(--workspace-strong); background: color-mix(in srgb, var(--workspace-raised) 90%, transparent); font-size: 13px; cursor: pointer; }
  .composer-field { --field-radius: 18px; --field-inset: 7px; --field-button-radius: calc(var(--field-radius) - var(--field-inset)); position: relative; max-width: 760px; min-height: 47px; margin: 0 auto; padding: var(--field-inset); display: flex; flex-direction: column; align-items: stretch; gap: 3px; border: 1px solid var(--workspace-line); border-radius: var(--field-radius); background: var(--workspace-raised); box-shadow: 0 5px 18px rgba(17, 35, 27, .055); transition: border-color 140ms ease, box-shadow 140ms ease; }
  @property --composer-beam-angle { syntax: "<angle>"; inherits: true; initial-value: 0deg; }
  /* The three-layer md/colorful beam is adapted for Svelte from Libraries.dev BorderBeam (MIT). */
  .composer-field.beam {
    --composer-beam-strength: .9;
    --composer-beam-stroke-opacity: .4;
    --composer-beam-inner-opacity: .42;
    --composer-beam-window: conic-gradient(from var(--composer-beam-angle), transparent 0% 30%, rgba(255, 255, 255, .1) 36%, rgba(255, 255, 255, .35) 44%, white 52% 80%, rgba(255, 255, 255, .35) 86%, rgba(255, 255, 255, .1) 92%, transparent 95% 100%);
    --composer-beam-colors: radial-gradient(ellipse 70px 40px at 33% -7.4%, rgb(255, 50, 100), transparent), radial-gradient(ellipse 60px 35px at 12% -5%, rgb(40, 140, 255), transparent), radial-gradient(ellipse 40px 70px at 2.1% 68.3%, rgb(50, 200, 80), transparent), radial-gradient(ellipse 20px 35px at 2.1% 68.3%, rgb(30, 185, 170), transparent), radial-gradient(ellipse 180px 32px at 74.4% 100%, rgb(100, 70, 255), transparent), radial-gradient(ellipse 85px 26px at 55% 100%, rgb(40, 140, 255), transparent), radial-gradient(ellipse 74px 32px at 93.9% 0%, rgb(255, 120, 40), transparent), radial-gradient(ellipse 26px 42px at 100% 27.1%, rgb(240, 50, 180), transparent), radial-gradient(ellipse 52px 48px at 100% 27.1%, rgb(180, 40, 240), transparent);
    isolation: isolate;
    animation: composer-beam-orbit 4.4s linear infinite;
  }
  :global(.workspace.dark) .composer-field.beam {
    --composer-beam-stroke-opacity: .54;
    --composer-beam-inner-opacity: .56;
  }
  .composer-field.beam::before, .composer-field.beam::after { position: absolute; inset: 0; border-radius: inherit; clip-path: inset(0 round var(--field-radius)); content: ""; pointer-events: none; animation: composer-beam-appear .6s ease-out both, composer-beam-hue 12s ease-in-out infinite; }
  .composer-field.beam::after {
    z-index: 2;
    padding: 1px;
    background: var(--composer-beam-colors);
    -webkit-mask: var(--composer-beam-window), linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0);
    -webkit-mask-composite: source-in, xor;
    mask: var(--composer-beam-window), linear-gradient(#fff 0 0) content-box, linear-gradient(#fff 0 0);
    mask-composite: intersect, exclude;
    opacity: calc(var(--composer-beam-strength) * var(--composer-beam-stroke-opacity));
  }
  .composer-field.beam::before {
    z-index: 1;
    background: var(--composer-beam-colors);
    box-shadow: inset 0 0 9px 1px color-mix(in srgb, var(--workspace-strong) 14%, transparent);
    -webkit-mask: var(--composer-beam-window), linear-gradient(white, transparent 28px, transparent calc(100% - 28px), white), linear-gradient(to right, white, transparent 28px, transparent calc(100% - 28px), white);
    -webkit-mask-composite: source-in, source-over;
    mask: var(--composer-beam-window), linear-gradient(white, transparent 28px, transparent calc(100% - 28px), white), linear-gradient(to right, white, transparent 28px, transparent calc(100% - 28px), white);
    mask-composite: intersect, add;
    opacity: calc(var(--composer-beam-strength) * var(--composer-beam-inner-opacity) * .45);
  }
  @keyframes composer-beam-orbit { to { --composer-beam-angle: 360deg; } }
  @keyframes composer-beam-appear { from { opacity: 0; } }
  @keyframes composer-beam-hue { 0%, 100% { filter: hue-rotate(-30deg) brightness(1.3) saturate(1.2); } 50% { filter: hue-rotate(30deg) brightness(1.3) saturate(1.2); } }
    .composer-field:focus-within { border-color: color-mix(in srgb, var(--workspace-accent) 48%, transparent); box-shadow: 0 7px 22px rgba(17, 35, 27, .075), 0 0 0 3px color-mix(in srgb, var(--workspace-accent) 8%, transparent); }
  .composer-field.beam:focus-within { border-color: var(--workspace-line); }
  .composer.unavailable .composer-field { background: var(--workspace-subtle); box-shadow: none; }
  .queue-label { margin-bottom: 8px; padding: 3px 6px; display: inline-grid; overflow: hidden; border: 0; border-radius: 5px; color: #4d8cb8; background: rgba(78, 152, 202, .1); font: inherit; font-size: 10px; font-weight: 800; text-transform: uppercase; }
  .queue-label > span { grid-area: 1 / 1; }
  .composer button.queue-label { width: auto; height: auto; flex: none; border-radius: 5px; color: #4d8cb8; background: rgba(78, 152, 202, .1); cursor: pointer; transition: var(--lume-tactile); }
  .composer button.queue-label:hover { background: rgba(78, 152, 202, .18); }
  .composer button.queue-label:active { scale: .95; }
  .composer button.queue-label.steer { color: #b9772a; background: rgba(214, 145, 58, .13); }
  .composer button.queue-label.steer:hover { background: rgba(214, 145, 58, .22); }
  .composer button { width: 33px; height: 33px; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: var(--field-button-radius, 11px); color: #f5fbf7; background: var(--workspace-accent); cursor: pointer; transition: transform 180ms cubic-bezier(.16, 1, .3, 1), opacity 120ms ease; }
  .composer .send-button { position: relative; overflow: hidden; isolation: isolate; }
  .composer .attach-button { color: var(--workspace-muted); background: transparent; }
  .composer .attach-button:hover:not(:disabled), .composer .attach-button.active { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .composer-plus { position: relative; flex: 0 0 auto; }
  .plus-menu { position: absolute; left: 0; bottom: calc(100% + 8px); z-index: 30; min-width: 214px; padding: 5px; display: grid; gap: 2px; border: 1px solid var(--workspace-line); border-radius: 13px; background: color-mix(in srgb, var(--workspace-raised, var(--workspace-pane)) 92%, transparent); backdrop-filter: blur(18px) saturate(150%); -webkit-backdrop-filter: blur(18px) saturate(150%); box-shadow: 0 16px 38px rgba(8, 18, 13, .22); }
  .composer .plus-menu > button { width: 100%; height: auto; min-height: 36px; padding: 6px 9px; display: flex; align-items: center; justify-content: flex-start; gap: 10px; border-radius: 8px; color: var(--workspace-text); background: transparent; text-align: left; }
  .composer .plus-menu > button:hover:not(:disabled) { background: var(--workspace-subtle); }
  .composer .plus-menu > button:disabled { opacity: .45; cursor: default; }
  .plus-menu > button > span { min-width: 0; display: grid; gap: 1px; }
  .composer .plus-button.intent-on::after { position: absolute; top: 3px; right: 3px; width: 6px; height: 6px; border-radius: 50%; background: var(--workspace-accent); content: ""; }
  .plus-menu strong { color: var(--workspace-strong); font-size: 11px; font-weight: 700; }
  .plus-menu small { color: var(--workspace-muted); font-size: 10px; }
  .context-meter { height: 33px; padding: 0 4px; display: inline-flex; flex: 0 0 auto; align-items: center; gap: 4px; align-self: flex-end; color: var(--workspace-muted); font-size: 10px; font-variant-numeric: tabular-nums; cursor: default; }
  .context-meter svg { width: 17px; height: 17px; transform: rotate(-90deg); }
  .context-meter circle { fill: none; stroke-width: 2.4; }
  .context-meter .track { stroke: var(--workspace-line); }
  .context-meter .fill { stroke: var(--workspace-accent); stroke-linecap: round; transition: stroke-dasharray 240ms ease; }
  .context-meter.warn { color: #c98a2d; }
  .context-meter.warn .fill { stroke: #c98a2d; }
  .context-meter.danger { color: #d85c64; }
  .context-meter.danger .fill { stroke: #d85c64; }
  .composer .stop-button { color: #fff7f6; background: #b96862; }
  .composer-input-row { min-width: 0; display: flex; align-items: flex-end; gap: 7px; }
  .composer-text { position: relative; min-width: 0; display: flex; flex: 1; }
  .composer-tools { min-height: 30px; margin: 0; padding: 0; display: flex; flex-wrap: wrap; align-items: center; gap: 2px 3px; }
  .composer-tools .model-trigger { width: auto; min-width: 30px; height: 28px; padding: 0 9px 0 8px; display: inline-flex; align-items: center; justify-content: center; gap: 5px; border-radius: var(--field-button-radius); color: var(--workspace-muted); background: transparent; font-size: 10px; font-weight: 680; }
  .composer-tools .model-trigger { max-width: min(180px, 42cqw); }
  .permission-picker { position: static; display: inline-flex; }
  .composer-tools .permission-trigger.tone-auto { color: var(--workspace-accent); }
  .composer-tools .permission-trigger.tone-danger { color: #d85c64; }
  .permission-menu { position: absolute; z-index: 13; bottom: calc(100% + 8px); left: 0; width: min(330px, calc(100cqw - 24px)); padding: 5px; display: grid; gap: 2px; border: 1px solid var(--workspace-line); border-radius: 14px; color: var(--workspace-text); background: color-mix(in srgb, var(--workspace-raised) 92%, transparent); backdrop-filter: blur(18px) saturate(150%); -webkit-backdrop-filter: blur(18px) saturate(150%); box-shadow: 0 18px 46px rgba(8, 18, 13, .2); }
  .composer .permission-menu > button { width: 100%; height: auto; min-height: 40px; padding: 7px 9px; display: flex; align-items: center; justify-content: space-between; gap: 10px; border-radius: 9px; color: var(--workspace-text); background: transparent; text-align: left; font-size: var(--workspace-chat-small-size); }
  .composer .permission-menu > button:hover:not(:disabled), .composer .permission-menu > button.selected { transform: none; background: var(--workspace-accent-soft); }
  .permission-menu button > span { min-width: 0; display: grid; gap: 2px; }
  .permission-menu button strong { color: var(--workspace-strong); font-weight: 720; }
  .permission-menu button.tone-danger strong { color: #d85c64; }
  .permission-menu button small { color: var(--workspace-muted); font-size: var(--workspace-chat-tiny-size); font-weight: 560; line-height: 1.35; }
  .permission-menu button > :global(.lume-icon) { flex: 0 0 auto; color: var(--workspace-accent); }
  .permission-note { margin: 2px 9px 4px; color: var(--workspace-faint); font-size: var(--workspace-chat-tiny-size); }
  .composer-tools .model-trigger .effort-indicator { flex: 0 0 auto; font-weight: 720; text-transform: capitalize; }
  .model-trigger span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .composer-tools .model-trigger:hover:not(:disabled), .composer-tools .model-trigger.active { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .composer-tools .model-trigger:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: 2px; }
  .composer button:disabled { opacity: .28; cursor: default; }
  .composer button.launching:disabled { opacity: 1; }
  .composer .agent-permission { max-width: 760px; margin: 0 auto 8px; padding: 11px 12px; display: grid; gap: 9px; border: 1px solid color-mix(in srgb, #d0a142 55%, var(--workspace-line)); border-radius: 13px; color: var(--workspace-text); background: color-mix(in srgb, #d0a142 11%, var(--workspace-raised)); }
  .agent-permission.risk-high { border-color: color-mix(in srgb, #d85c64 60%, var(--workspace-line)); background: color-mix(in srgb, #d85c64 9%, var(--workspace-raised)); }
  .agent-permission header { min-width: 0; display: flex; align-items: center; gap: 8px; color: #b9852a; }
  .agent-permission.risk-high header { color: #d85c64; }
  .agent-permission header strong { min-width: 0; color: var(--workspace-strong); font-size: var(--workspace-chat-font-size); font-weight: 720; line-height: 1.35; overflow-wrap: anywhere; }
  .agent-permission code { padding: 6px 8px; overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 8px; color: var(--workspace-muted); background: color-mix(in srgb, var(--workspace-raised) 70%, transparent); font: 600 var(--workspace-chat-small-size) var(--lume-font-code, "SFMono-Regular", Consolas, "Liberation Mono", monospace); text-overflow: ellipsis; white-space: nowrap; }
  .permission-actions { display: flex; flex-wrap: wrap; gap: 6px; }
  .composer .permission-actions > button { width: auto; height: 30px; padding: 0 13px; border: 1px solid var(--workspace-line); border-radius: 9px; color: var(--workspace-text); background: var(--workspace-raised); font-size: var(--workspace-chat-small-size); font-weight: 750; }
  .composer .permission-actions > button.allow { border-color: transparent; color: #f5fbf7; background: var(--workspace-accent); }
  .composer .permission-actions > button.danger { color: #d85c64; }
  .composer .permission-actions > button:hover:not(:disabled) { transform: none; border-color: var(--workspace-accent); }
  .composer .permission-actions > button { display: inline-flex; align-items: center; gap: 7px; }
  .composer .permission-actions > button:disabled:not(.loading) { opacity: .5; }
  .composer .permission-actions > button.loading { cursor: progress; }
  .permission-spinner { width: 11px; height: 11px; border: 2px solid currentColor; border-right-color: transparent; border-radius: 50%; animation: spin .7s linear infinite; }
  .composer .agent-question { max-width: 760px; margin: 0 auto 8px; padding: 12px; display: grid; gap: 12px; border: 1px solid color-mix(in srgb, var(--workspace-accent) 30%, var(--workspace-line)); border-radius: 14px; color: var(--workspace-text); background: color-mix(in srgb, var(--workspace-accent-soft) 55%, var(--workspace-raised)); box-shadow: 0 10px 28px rgba(8, 18, 13, .12); }
  .agent-question-item { min-width: 0; display: grid; gap: 4px; }
  .agent-question-item + .agent-question-item { padding-top: 12px; border-top: 1px solid color-mix(in srgb, var(--workspace-line) 80%, transparent); }
  .agent-question-item > small { color: var(--workspace-accent); font-size: var(--workspace-chat-tiny-size); font-weight: 800; letter-spacing: .07em; line-height: 1.2; text-transform: uppercase; }
  .agent-question-item > strong { margin-bottom: 4px; color: var(--workspace-strong); font-size: var(--workspace-chat-font-size); font-weight: 700; line-height: 1.4; overflow-wrap: anywhere; }
  .question-options { display: grid; gap: 4px; }
  .composer .question-options > button { width: 100%; height: auto; min-height: 0; padding: 7px 10px 7px 8px; display: grid; grid-template-columns: 20px minmax(0, 1fr) 14px; align-items: start; align-content: start; justify-content: stretch; place-items: initial; gap: 9px; border: 1px solid color-mix(in srgb, var(--workspace-line) 90%, transparent); border-radius: 10px; color: var(--workspace-text); background: color-mix(in srgb, var(--workspace-raised) 88%, transparent); line-height: 1.35; text-align: left; white-space: normal; transition: border-color 140ms ease, background 140ms ease; }
  .composer .question-options > button:hover:not(:disabled) { border-color: color-mix(in srgb, var(--workspace-accent) 55%, var(--workspace-line)); background: var(--workspace-raised); transform: none; }
  .composer .question-options > button.selected { border-color: var(--workspace-accent); background: var(--workspace-accent-soft); transform: none; }
  .option-index { width: 20px; height: 20px; display: grid; place-items: center; border-radius: 6px; color: var(--workspace-accent); background: color-mix(in srgb, var(--workspace-accent) 12%, transparent); font-size: var(--workspace-chat-tiny-size); font-weight: 800; font-variant-numeric: tabular-nums; }
  .option-copy { min-width: 0; display: flex; flex-direction: column; gap: 2px; padding-top: 1px; }
  .option-label { color: var(--workspace-strong); font-size: var(--workspace-chat-small-size); font-weight: 700; line-height: 1.35; overflow-wrap: anywhere; }
  .option-description { color: var(--workspace-muted); font-size: var(--workspace-chat-tiny-size); font-weight: 500; line-height: 1.45; overflow-wrap: anywhere; white-space: normal; }
  .option-check { width: 14px; height: 14px; margin-top: 3px; border: 1.5px solid color-mix(in srgb, var(--workspace-muted) 55%, transparent); border-radius: 50%; transition: border-color 140ms ease, box-shadow 140ms ease; }
  .question-options > button.selected .option-check { border-color: var(--workspace-accent); box-shadow: inset 0 0 0 3px var(--workspace-raised), inset 0 0 0 7px var(--workspace-accent); }
  .question-footer { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .question-hint { min-width: 0; margin: 0; color: var(--workspace-muted); font-size: var(--workspace-chat-tiny-size); line-height: 1.4; }
  .composer .question-submit { width: auto; height: 30px; flex: 0 0 auto; padding: 0 16px; border-radius: 9px; font-size: var(--workspace-chat-small-size); font-weight: 750; }
  .composer .slash-command-menu { position: absolute; z-index: 12; right: 0; bottom: calc(100% + 7px); left: 0; max-height: min(260px, 46vh); padding: 5px; display: grid; gap: 2px; overflow-x: hidden; overflow-y: auto; border: 1px solid var(--workspace-line); border-radius: 14px; color: var(--workspace-text); background: color-mix(in srgb, var(--workspace-raised) 92%, transparent); backdrop-filter: blur(18px) saturate(150%); -webkit-backdrop-filter: blur(18px) saturate(150%); box-shadow: 0 18px 46px rgba(8, 18, 13, .2); }
  .composer .slash-command-menu.has-tip { max-height: min(380px, 60vh); }
  .slash-command-heading { min-height: 24px; padding: 2px 8px 5px; display: flex; align-items: center; justify-content: space-between; gap: 8px; border-bottom: 1px solid var(--workspace-line); }
  .slash-command-heading strong { color: var(--workspace-muted); font-size: var(--workspace-chat-tiny-size); font-weight: 800; letter-spacing: .08em; text-transform: uppercase; }
  .slash-command-heading small { color: var(--workspace-faint); font-size: var(--workspace-chat-tiny-size); font-weight: 650; white-space: nowrap; }
  .slash-command-heading kbd { padding: 1px 3px; border: 1px solid var(--workspace-line); border-radius: 4px; color: var(--workspace-muted); background: transparent; font: inherit; }
  .composer .slash-command-menu > button { width: 100%; min-height: 36px; height: auto; padding: 5px 8px; display: grid; grid-template-columns: minmax(64px, auto) minmax(0, 1fr); align-items: center; gap: 9px; place-items: initial; border-radius: 8px; color: var(--workspace-text); background: transparent; text-align: left; transition: background 120ms ease; }
  .composer .slash-command-menu > button:hover:not(:disabled) { transform: none; }
  .composer .slash-command-menu > button.active { color: var(--workspace-strong); background: var(--workspace-accent-soft); }
  .slash-command-loading { margin: 0; padding: 7px 8px; color: var(--workspace-muted); font-size: var(--workspace-chat-small-size); font-weight: 650; }
  .slash-command-menu code { color: var(--workspace-accent); font: 750 var(--workspace-chat-small-size) var(--lume-font-code, "SFMono-Regular", Consolas, "Liberation Mono", monospace); white-space: nowrap; }
  .slash-command-menu button > span { min-width: 0; display: grid; gap: 2px; overflow: hidden; font-size: var(--workspace-chat-small-size); font-weight: 620; text-overflow: ellipsis; white-space: nowrap; }
  .composer .mention-menu > button { grid-template-columns: 16px minmax(0, 1fr); }
  .composer .chat-mention-menu > button { grid-template-columns: 22px minmax(0, 1fr) auto; }
  .mention-menu button > span { font-family: var(--lume-font-code, "SFMono-Regular", Consolas, "Liberation Mono", monospace); }
  .chat-mention-menu button > span { font-family: inherit; }
  .chat-mention-menu button > span strong { overflow: hidden; color: var(--workspace-strong); font-size: var(--workspace-chat-small-size); font-weight: 700; text-overflow: ellipsis; white-space: nowrap; }
  .chat-mention-status { width: 7px; height: 7px; border-radius: 50%; background: var(--workspace-faint); }
  .chat-mention-status.status-running { background: #4e98ca; }
  .chat-mention-status.status-completed { background: #438f67; }
  .chat-mention-status.status-permission_required { background: #d0a142; }
  .chat-mention-status.status-failed { background: #d85c64; }
  .composer.drop-active .composer-field { border-color: var(--workspace-accent); box-shadow: 0 0 0 3px color-mix(in srgb, var(--workspace-accent) 20%, transparent), 0 10px 26px rgba(17, 35, 27, .12); }
  .composer-drop-hint { max-width: 760px; margin: 0 auto 7px; padding: 6px 10px; display: flex; align-items: center; justify-content: center; gap: 6px; border: 1px dashed color-mix(in srgb, var(--workspace-accent) 62%, var(--workspace-line)); border-radius: 10px; color: var(--workspace-accent); background: color-mix(in srgb, var(--workspace-accent) 10%, var(--workspace-raised)); font-size: 10px; font-weight: 720; }
  .composer-feature-tip-dock { max-width: 760px; margin: 0 auto 8px; }
  .history-indicator { position: absolute; right: 10px; bottom: calc(100% + 5px); padding: 2px 7px; border: 1px solid var(--workspace-line); border-radius: 7px; color: var(--workspace-muted); background: var(--workspace-raised); font-size: var(--workspace-chat-tiny-size); font-weight: 720; font-variant-numeric: tabular-nums; pointer-events: none; }
  .slash-command-menu button > span small { overflow: hidden; color: var(--workspace-muted); font-size: var(--workspace-chat-tiny-size); font-weight: 650; text-overflow: ellipsis; text-transform: uppercase; }
  .plane-launch { width: 16px; height: 16px; display: grid; place-items: center; pointer-events: none; animation: plane-takeoff 450ms cubic-bezier(.22, .72, .26, 1) both; }
  .composer button:hover:not(:disabled) :global(.lume-icon) { transform: translate(1px, -1px); }.composer button :global(.lume-icon) { transition: transform 180ms cubic-bezier(.16, 1, .3, 1); }
  .composer button:hover:not(:disabled) :global(.send-plane-icon) { transform: translate(1px, -1px); }.composer button :global(.send-plane-icon) { transition: transform 180ms cubic-bezier(.16, 1, .3, 1); }
  .send-spinner { width: 13px; height: 13px; border: 1.5px solid currentColor; border-right-color: transparent; border-radius: 50%; animation: spin 650ms linear infinite; }
  @keyframes pane-arrive { from { opacity: .4; transform: translateY(5px); } }
  @keyframes spin { to { transform: rotate(360deg); } }
  @keyframes plane-takeoff { 0% { opacity: 1; transform: translate(0, 0) rotate(0); } 20% { opacity: 1; transform: translate(-2px, 2px) rotate(-5deg); } 68% { opacity: 1; transform: translate(12px, -12px) rotate(3deg); } 100% { opacity: 0; transform: translate(26px, -26px) rotate(7deg); } }
  @keyframes status-pulse { 0%, 45% { box-shadow: 0 0 0 0 rgba(78, 152, 202, .28); } 80%, 100% { box-shadow: 0 0 0 4px rgba(78, 152, 202, 0); } }
  .agent-typing .typing-label.compacting { background: linear-gradient(90deg, #8a7a4e 10%, #d3a24a 44%, #f2d9a0 53%, #d3a24a 62%, #8a7a4e 90%); background-size: 240% 100%; background-clip: text; animation: thinking-label-shimmer 2.4s linear infinite; }
  @keyframes thinking-label-shimmer { to { background-position: -240% 0; } }
  @keyframes takeover-fade { from { opacity: 0; } }
  @keyframes takeover-arrive { from { opacity: 0; transform: translateY(7px) scale(.975); } }
  @keyframes controls-arrive { from { opacity: 0; transform: translateY(-5px) scale(.985); } }
  @keyframes max-thumb-pulse { to { box-shadow: 0 0 0 3px color-mix(in srgb, var(--effort-tone) 24%, transparent), 0 0 18px color-mix(in srgb, var(--effort-tone) 34%, transparent); } }
  @keyframes ultra-slider-flow { to { background-position: -220% 0; } }
  @container (max-width: 500px) {
    .pane-header { padding-right: 9px; padding-left: 12px; gap: 7px; }
    .source-badge { width: 23px; padding: 0; justify-content: center; }
    .source-badge .badge-label { display: none; }
    .status-badge.status-permission_required, .status-badge.status-failed { width: auto; max-width: 45cqw; padding: 0 7px; }
    .status-badge.status-permission_required .badge-label, .status-badge.status-failed .badge-label { min-width: 0; display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .source-badge :global(.brand-icon), .status-badge i { flex: 0 0 auto; }
    .conversation { --chat-edge-gutter: 28px; }.message { width: 94%; }.user-message { width: fit-content; max-width: 94%; }.composer { padding-right: 10px; padding-left: 10px; }
  }
  @media (max-height: 640px) { .conversation { padding-top: 17px; padding-bottom: 18px; }.pane-header { min-height: 56px; }.composer { padding-top: 9px; padding-bottom: 10px; } }
  @media (prefers-reduced-motion: reduce) { .session-pane, .latest-button, .status-badge.status-running i, .send-spinner, .plane-launch, .takeover-backdrop, .takeover-dialog, .writer-conflict-backdrop, .writer-conflict-dialog, .load-earlier-icon.loading, .agent-typing .typing-label, .agent-typing .typing-label.compacting, .composer-field.beam, .composer-field.beam::before, .composer-field.beam::after, .final-actions button.loading :global(.lume-icon) { animation: none; }.agent-typing .typing-label { color: #5a91b5; background: none; }.pane-header::after, .pane-actions button, .writer-conflict-dialog footer button, .changed-file, .changed-file > :global(.lume-icon:last-child), .changed-files-toggle > :global(.lume-icon:last-child), .composer-field, .composer, .composer.crossfade-out, .composer.crossfade-in, .composer button, .composer button :global(.lume-icon), .composer button :global(.send-plane-icon), .time-gutter time, .final-actions, .final-actions button { transition: none; } }
  @media (prefers-reduced-motion: reduce) { .effort-field.max .effort-thumb, .effort-field.ultra .effort-rail, .effort-field.ultra .effort-progress { animation: none; }.effort-thumb, .effort-node, .effort-progress, .effort-field > span b.effort-pill { transition: none; } }
</style>
