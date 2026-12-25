import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { isTourDemoId } from "$lib/tourDemoSession";
import { defaultLiveWallpaper } from "$lib/liveWallpaper/settings";

/** Every request goes through here; the tour's example chat has no agent behind it, so asking about it fails like a closed session does. */
function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (isTourDemoId(args?.sessionId)) return Promise.reject(new Error("This is an example chat."));
  return tauriInvoke<T>(command, args);
}
import { listen } from "@tauri-apps/api/event";
import type {
  HubCommandRequest,
  HubCommandResponse,
  ExternalWriterConflict,
  HubSession,
  HubSnapshot,
} from "$lib/hubProtocol";
import type {
  AgentSession,
  CompanionStatus,
  DiscoveredLumeNode,
  DockSide,
  HistoryEntry,
  IntegrationDiagnostic,
  IntegrationStatus,
  MobileGatewayStatus,
  MobilePairingOffer,
  MobileScope,
  PairedDevice,
  PairingCheck,
  PairingRequestHandle,
  PendingPairRequest,
  RelayLumeNode,
  RelayLumeNodeOverview,
  RemoteConversation,
  RemoteLumeNode,
  RemoteLumeNodeHealth,
  RemoteLumeNodeInventory,
  PermissionAction,
  Preferences,
  PromptAttachmentInput,
  PromptDelivery,
  QuestionAnswer,
  ResumableSession,
  ResultNote,
  ReviewDecision,
  ReviewNote,
  SessionActivity,
  SessionNote,
  SessionNoteLinks,
  RestoredTerminalPlacement,
  ExternalAgentPlugin,
  TerminalWindowState,
  WhiteboardLayout,
  WorkflowContextPackage,
  WorkflowGroupDefinition,
  WorkflowHistoryRecord,
  WorkflowRole,
  WorkflowRoleContract,
  WorkflowRun,
} from "$lib/domain";
import { demoHistory, demoSessions } from "$lib/demo";
import type { AgentSlashCommand } from "$lib/slashCommands";

const inDesktop = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export const defaultPreferences: Preferences = {
  language: "en",
  startupMode: "ask",
  onboardingCompleted: false,
  darkMode: undefined,
  appearanceTheme: "lume",
  accentColor: undefined,
  accentOpacity: 100,
  darkBase: "theme",
  lightBase: "theme",
  uiFont: "default",
  codeFont: "default",
  interfaceScale: 100,
  workspaceBackgroundColor: undefined,
  workspaceBackgroundOpacity: 96,
  workspaceLightBackgroundColor: undefined,
  workspaceLightBackgroundOpacity: 96,
  workspaceDarkBackgroundColor: undefined,
  workspaceDarkBackgroundOpacity: 96,
  customDarkSurfaces: {},
  customLightSurfaces: {},
  backdrop: { style: "solid", from: undefined, to: undefined, angle: 160, grain: 0, vignette: 0, glow: 0, live: { ...defaultLiveWallpaper } },
  panelStyle: "glass",
  panelOpacity: 78,
  soundEnabled: true,
  soundVolume: 55,
  popupNotificationsEnabled: true,
  autostart: true,
  keepAwake: "off",
  keepAwakeOnBattery: false,
  mobileGatewayEnabled: false,
  mobileRelayEnabled: false,
  monitorId: undefined,
  ompIdleTimeoutMinutes: 30,
  overlayX: undefined,
  overlayY: undefined,
  showOverFullscreen: false,
  historyRetentionDays: 30,
  launchTarget: "auto",
  projectProfiles: {},
  sessionAliases: {},
  whiteboardLayouts: [],
  workflowEnabled: false,
  workflowGroups: [],
  workflowSettings: {
    maxTransitions: 10,
    maxAttemptsPerStep: 2,
    stepTimeoutMinutes: 30,
    maxContextTokens: 20_000,
    requireApprovalForSensitiveContext: true,
    pauseOnRateLimit: true,
    minimumRateLimitRemainingPercent: 10,
  },
  composerTriggers: {
    chats: "@",
    files: "#",
    commands: "/",
  },
  confirmChatHandoffs: false,
  mascot: "new",
  contextCompaction: {
    warningTokens: 150_000,
    autoCompactEnabled: false,
    autoCompactTokens: 150_000,
    codexAutoCompactEnabled: false,
    codexAutoCompactPercent: 85,
  },
  globalShortcut: "Ctrl+Shift+Space",
  openShortcut: "Ctrl+Alt+Shift+L",
  newSessionShortcut: "Ctrl+Alt+Shift+N",
  whiteboardShortcut: "Ctrl+Alt+Shift+B",
  workspaceShortcut: "Ctrl+Alt+Shift+W",
};

export async function loadSessions(): Promise<AgentSession[]> {
  try {
    return await invoke<AgentSession[]>("list_sessions");
  } catch {
    return inDesktop() ? [] : structuredClone(demoSessions);
  }
}

export async function renameSession(sessionId: string, name: string): Promise<string> {
  return invoke<string>("rename_session", { sessionId, name });
}

export interface CodexCliConversationChoices {
  processKey: string;
  linkedNativeSessionId?: string | null;
  candidates: Array<{ nativeSessionId: string; name: string }>;
  hasMore: boolean;
}

export function canLinkCodexCli(session: AgentSession): boolean {
  return session.agent === "codex" && session.controlOrigin === "external"
    && session.source === "cli" && Boolean(session.processId) && !session.nativeSessionId;
}

export function isUnidentifiedCodexCli(session: AgentSession): boolean {
  const name = session.sessionName?.trim() ?? "";
  return canLinkCodexCli(session) && /^CLI não identificada(?: \(\d+\))?$/.test(name);
}

export async function loadCodexCliConversations(sessionId: string, query = ""): Promise<CodexCliConversationChoices> {
  return invoke("list_codex_cli_conversations", { sessionId, query });
}

export async function linkCodexCliConversation(sessionId: string, processKey: string, nativeSessionId: string): Promise<void> {
  return invoke("link_codex_cli_conversation", { sessionId, processKey, nativeSessionId });
}

export async function forkSessionFromMessage(
  sessionId: string,
  turnId: string | undefined,
  prompt: string,
  response: string,
): Promise<string> {
  return invoke<string>("fork_session_from_message", { sessionId, turnId, prompt, response });
}

export async function loadHubSnapshot(): Promise<HubSnapshot> {
  return invoke<HubSnapshot>("get_hub_snapshot");
}

/** One session as the snapshot shows it; null when the whole snapshot must be reloaded instead. */
export async function loadHubSession(sessionId: string): Promise<HubSession | null> {
  return invoke<HubSession | null>("get_hub_session", { sessionId });
}

export async function loadWorkspaceConversationPage(
  sessionId: string,
  beforeCreatedAt: number,
  beforeActivityId: string,
): Promise<{ activities: SessionActivity[]; hasMore: boolean }> {
  return invoke("get_workspace_conversation_page", { sessionId, beforeCreatedAt, beforeActivityId });
}

export interface WorkspacePromptIndexEntry {
  id: string;
  createdAt: number;
  detail: string;
}

export interface PathMention {
  path: string;
  isDirectory: boolean;
}

/** Files and folders under the session folder that match an `@` mention. */
export async function searchSessionPaths(sessionId: string, query: string): Promise<PathMention[]> {
  return invoke<PathMention[]>("search_session_paths", { sessionId, query });
}

export async function loadWorkspacePromptIndexPage(
  sessionId: string,
  beforeCreatedAt?: number,
  beforeActivityId?: string,
  query?: string,
): Promise<{ prompts: WorkspacePromptIndexEntry[]; hasMore: boolean }> {
  return invoke("get_workspace_prompt_index_page", { sessionId, beforeCreatedAt, beforeActivityId, query });
}

export async function loadSubagentTimeline(
  sessionId: string,
  activityId: string,
): Promise<SessionActivity[]> {
  return invoke("get_subagent_timeline", { sessionId, activityId });
}

export async function loadTerminalHubSnapshot(label: string, activityLimit = 60): Promise<HubSnapshot> {
  return invoke<HubSnapshot>("get_terminal_hub_snapshot", { label, activityLimit });
}

export async function loadMobileGatewayStatus(): Promise<MobileGatewayStatus> {
  return invoke<MobileGatewayStatus>("get_mobile_gateway_status");
}

export async function enableMobileGateway(): Promise<MobileGatewayStatus> {
  return invoke<MobileGatewayStatus>("enable_mobile_gateway");
}

export async function disableMobileGateway(): Promise<MobileGatewayStatus> {
  return invoke<MobileGatewayStatus>("disable_mobile_gateway");
}

export async function enableMobileRelay(): Promise<MobileGatewayStatus> {
  return invoke<MobileGatewayStatus>("enable_mobile_relay");
}

export async function disableMobileRelay(): Promise<MobileGatewayStatus> {
  return invoke<MobileGatewayStatus>("disable_mobile_relay");
}

export async function beginMobilePairing(): Promise<MobilePairingOffer> {
  return invoke<MobilePairingOffer>("begin_mobile_pairing");
}

export async function loadPairedDevices(): Promise<PairedDevice[]> {
  return invoke<PairedDevice[]>("list_paired_devices");
}

export async function revokePairedDevice(id: string): Promise<boolean> {
  return invoke<boolean>("revoke_paired_device", { id });
}

export async function setPairedDeviceScopes(
  id: string,
  scopes: MobileScope[],
): Promise<boolean> {
  return invoke<boolean>("set_paired_device_scopes", { id, scopes });
}

export async function discoverLumeNodes(): Promise<DiscoveredLumeNode[]> {
  return invoke<DiscoveredLumeNode[]>("discover_lume_nodes");
}

export async function pairLumeNode(pairingUri: string): Promise<RemoteLumeNode> {
  return invoke<RemoteLumeNode>("pair_lume_node", { pairingUri });
}

export async function loadRemoteLumeNodes(): Promise<RemoteLumeNode[]> {
  return invoke<RemoteLumeNode[]>("list_remote_lume_nodes");
}

export async function loadRemoteLumeNodeHealth(nodeId: string): Promise<RemoteLumeNodeHealth> {
  return invoke<RemoteLumeNodeHealth>("get_remote_lume_node_health", { nodeId });
}

export async function loadRemoteLumeNodeInventory(nodeId: string): Promise<RemoteLumeNodeInventory> {
  return invoke<RemoteLumeNodeInventory>("get_remote_lume_node_inventory", { nodeId });
}

export async function requestLumeNodePairing(node: DiscoveredLumeNode): Promise<PairingRequestHandle> {
  return invoke<PairingRequestHandle>("request_lume_node_pairing", { node });
}

export async function checkLumeNodePairing(node: DiscoveredLumeNode, requestId: string): Promise<PairingCheck> {
  return invoke<PairingCheck>("check_lume_node_pairing", { node, requestId });
}

export async function loadNodePairRequests(): Promise<PendingPairRequest[]> {
  return invoke<PendingPairRequest[]>("list_node_pair_requests");
}

export async function decideNodePairRequest(requestId: string, approve: boolean): Promise<boolean> {
  return invoke<boolean>("decide_node_pair_request", { requestId, approve });
}

export async function pairLumeRelayNode(pairingUri: string): Promise<RelayLumeNode> {
  return invoke<RelayLumeNode>("pair_lume_relay_node", { pairingUri });
}

export async function loadRelayLumeNodes(): Promise<RelayLumeNode[]> {
  return invoke<RelayLumeNode[]>("list_relay_lume_nodes");
}

export async function authenticateRemoteNode(nodeId: string, code: string): Promise<void> {
  return invoke("authenticate_remote_node", { nodeId, code });
}

export async function disconnectRemoteNode(nodeId: string): Promise<void> {
  return invoke("disconnect_remote_node", { nodeId });
}

export async function remoteNodeAuthenticated(nodeId: string): Promise<boolean> {
  return invoke("remote_node_authenticated", { nodeId });
}

export async function listRemoteAuthRequired(): Promise<Array<{ nodeId: string; computer: string }>> {
  return invoke("list_remote_auth_required");
}

export async function loadRelayLumeNodeOverview(nodeId: string): Promise<RelayLumeNodeOverview> {
  return invoke<RelayLumeNodeOverview>("get_relay_lume_node_overview", { nodeId });
}

export async function loadRelayLumeNodeHealth(nodeId: string): Promise<RemoteLumeNodeHealth> {
  return invoke<RemoteLumeNodeHealth>("get_relay_lume_node_health", { nodeId });
}

export async function sendRelayLumePrompt(nodeId: string, sessionId: string, requestId: string, prompt: string): Promise<{ accepted: boolean; repeated?: boolean }> {
  return invoke("send_relay_lume_prompt", { nodeId, sessionId, requestId, prompt });
}

export interface RemotePermission { id: string; kind: string; summary: string; risk: "low" | "medium" | "high"; requestedAt: string }

export async function loadRelayLumePermission(nodeId: string, sessionId: string): Promise<{ permission: RemotePermission | null }> {
  return invoke("get_relay_lume_permission", { nodeId, sessionId });
}

export async function answerRelayLumePermission(nodeId: string, sessionId: string, permissionId: string, action: "allow_once" | "deny", requestId: string): Promise<{ accepted: boolean; repeated?: boolean }> {
  return invoke("answer_relay_lume_permission", { nodeId, sessionId, permissionId, action, requestId });
}

export async function interruptRelayLumeSession(nodeId: string, sessionId: string, requestId: string): Promise<{ accepted: boolean; repeated?: boolean }> {
  return invoke("interrupt_relay_lume_session", { nodeId, sessionId, requestId });
}

export async function loadNodeAllowApprovals(): Promise<boolean> {
  return invoke<boolean>("get_node_allow_approvals");
}

export async function setNodeAllowApprovals(enabled: boolean): Promise<boolean> {
  return invoke<boolean>("set_node_allow_approvals", { enabled });
}

export interface ThisNode {
  lifecycle: "disabled" | "offline" | "running";
  name: string;
  relayUrl?: string | null;
  relayConnected?: boolean | null;
  otpEnabled?: boolean;
  otpRuntimeSupported?: boolean;
  devices: Array<{ deviceId: string; name: string; pairedAt: number; lastSeenAt?: number | null; platform?: "windows" | "linux" | "macos" | null }>;
  shareConversations: boolean;
  shareActivityDetails?: boolean;
  allowPrompts: boolean;
  allowApprovals: boolean;
}

export interface RemoteLaunchOptions {
  agents: Array<{ kind: string; label: string }>;
  projects: Array<{ id: string; name: string }>;
}

export async function loadThisNode(): Promise<ThisNode> {
  return invoke<ThisNode>("get_this_node");
}

export async function setThisNodeOn(on: boolean): Promise<ThisNode> {
  return invoke<ThisNode>("set_this_node_on", { on });
}

export async function createThisNodePairing(): Promise<{ link: string; expiresAt: number }> {
  return invoke("create_this_node_pairing");
}

export async function beginNodeOtpEnrollment(): Promise<string> {
  return invoke("begin_node_otp_enrollment");
}

export async function cancelNodeOtpEnrollment(): Promise<void> {
  return invoke("cancel_node_otp_enrollment");
}

export async function finishNodeOtpEnrollment(code: string): Promise<ThisNode> {
  return invoke("finish_node_otp_enrollment", { code });
}

export async function disableNodeOtp(): Promise<ThisNode> {
  return invoke("disable_node_otp");
}

export async function revokeThisNodeDevice(deviceId: string): Promise<ThisNode> {
  return invoke<ThisNode>("revoke_this_node_device", { deviceId });
}

export async function loadNodeAllowPrompts(): Promise<boolean> {
  return invoke<boolean>("get_node_allow_prompts");
}

export async function setNodeAllowPrompts(enabled: boolean): Promise<boolean> {
  return invoke<boolean>("set_node_allow_prompts", { enabled });
}

export async function loadRelayLumeSession(nodeId: string, sessionId: string): Promise<RemoteConversation> {
  return invoke<RemoteConversation>("get_relay_lume_session", { nodeId, sessionId });
}

export async function loadNodeShareConversations(): Promise<boolean> {
  return invoke<boolean>("get_node_share_conversations");
}

export async function saveNodeShareConversations(enabled: boolean): Promise<boolean> {
  return invoke<boolean>("set_node_share_conversations", { enabled });
}

export async function setNodeShareActivityDetails(enabled: boolean): Promise<boolean> {
  return invoke<boolean>("set_node_share_activity_details", { enabled });
}

export async function focusRemoteSession(sessionId: string): Promise<void> {
  if (!inDesktop()) return;
  await invoke("focus_remote_session", { sessionId });
}

export async function getRemoteNodeLaunchOptions(nodeId: string): Promise<RemoteLaunchOptions> {
  return invoke<RemoteLaunchOptions>("get_remote_node_launch_options", { nodeId });
}

export async function launchRemoteNodeSession(
  nodeId: string,
  agent: string,
  projectId: string,
  initialPrompt?: string,
): Promise<void> {
  await invoke("launch_remote_node_session", {
    nodeId,
    agent,
    projectId,
    initialPrompt: initialPrompt?.trim() ? initialPrompt.trim() : null,
  });
}

export async function forgetRelayLumeNode(nodeId: string): Promise<boolean> {
  return invoke<boolean>("forget_relay_lume_node", { nodeId });
}

export async function forgetRemoteLumeNode(nodeId: string): Promise<boolean> {
  return invoke<boolean>("forget_remote_lume_node", { nodeId });
}

export async function executeHubCommand(
  request: HubCommandRequest,
): Promise<HubCommandResponse> {
  return invoke<HubCommandResponse>("execute_hub_command", { request });
}

export async function decidePermission(
  sessionId: string,
  permissionId: string,
  action: PermissionAction,
): Promise<void> {
  await invoke("resolve_permission", {
    sessionId,
    permissionId,
    action,
  });
}

export async function answerQuestion(
  sessionId: string,
  questionId: string,
  answers: QuestionAnswer[],
): Promise<void> {
  await invoke("resolve_question", {
    sessionId,
    questionId,
    answers,
  });
}

export async function openSessionSource(sessionId: string): Promise<void> {
  await invoke("open_session_source", { sessionId });
}

export interface OverlayLayerDragConfig {
  originX: number;
  originY: number;
  grabX: number;
  grabY: number;
  minX: number;
  maxX: number;
  minY: number;
  maxY: number;
  monitorId?: string;
  compact: boolean;
}

export async function beginOverlayLayerDrag(
  config: OverlayLayerDragConfig,
): Promise<boolean> {
  return invoke<boolean>("begin_overlay_layer_drag", {
    config: {
      originX: Math.round(config.originX),
      originY: Math.round(config.originY),
      grabX: config.grabX,
      grabY: config.grabY,
      minX: Math.round(config.minX),
      maxX: Math.round(config.maxX),
      minY: Math.round(config.minY),
      maxY: Math.round(config.maxY),
      monitorId: config.monitorId,
      compact: config.compact,
    },
  });
}

export async function moveOverlay(
  x: number,
  y: number,
  persist: boolean,
  monitorId?: string,
): Promise<void> {
  await invoke("move_overlay", { x: Math.round(x), y: Math.round(y), persist, monitorId });
}

/** Asks the window manager for the keyboard (XWayland fallback). False when it is not needed. */
export async function activateOverlayWindow(): Promise<boolean> {
  return invoke<boolean>("activate_overlay_window");
}

/** Logged only when Lume starts with LUME_ORB_DEBUG=1. */
export async function reportOverlayGeometry(report: string): Promise<void> {
  await invoke("report_overlay_geometry", { report });
}

export async function resizeOverlaySurface(width: number, height: number): Promise<void> {
  await invoke("resize_overlay_surface", {
    width: Math.max(1, Math.round(width)),
    height: Math.max(1, Math.round(height)),
  });
}

export async function submitPrompt(
  sessionId: string,
  prompt: string,
  attachments: PromptAttachmentInput[] = [],
  delivery: PromptDelivery = "new_turn",
): Promise<void> {
  await invoke("submit_prompt", { sessionId, prompt, attachments, delivery });
}

export type ChatMentionMode = "auto" | "context" | "direct";

export interface ChatMentionInput {
  sessionId: string;
  mode: ChatMentionMode;
}

export interface PreparedChatMentions {
  transport: string;
  delegatableCount: number;
  redactions: number;
  skipped: number;
}

export type ChatHandoffStatus =
  | "pending_confirmation"
  | "sent"
  | "failed"
  | "dismissed";

export interface ChatHandoffRecord {
  id: string;
  sourceSessionId: string;
  sourceName: string;
  sourceSeed: string;
  targetSessionId: string;
  targetName: string;
  targetSeed: string;
  instruction: string;
  status: ChatHandoffStatus;
  direct: boolean;
  chainDepth: number;
  sourceResultId?: string | null;
  error?: string | null;
  createdAt: number;
  updatedAt: number;
}

export async function prepareChatMentions(
  sourceSessionId: string,
  mentions: ChatMentionInput[],
  budget: number,
): Promise<PreparedChatMentions> {
  return invoke<PreparedChatMentions>("prepare_chat_mentions", {
    sourceSessionId,
    mentions,
    budget: Math.max(0, Math.round(budget)),
  });
}

export async function sendChatHandoff(
  sourceSessionId: string,
  targetSessionId: string,
  instruction: string,
  includeContext = true,
): Promise<ChatHandoffRecord> {
  return invoke<ChatHandoffRecord>("send_chat_handoff", {
    sourceSessionId,
    targetSessionId,
    instruction,
    includeContext,
  });
}

export async function confirmChatHandoff(
  handoffId: string,
  instruction?: string,
): Promise<ChatHandoffRecord> {
  return invoke<ChatHandoffRecord>("confirm_chat_handoff", {
    handoffId,
    instruction: instruction ?? null,
  });
}

export async function dismissChatHandoff(handoffId: string): Promise<ChatHandoffRecord> {
  return invoke<ChatHandoffRecord>("dismiss_chat_handoff", { handoffId });
}

export async function listChatHandoffs(sessionId?: string): Promise<ChatHandoffRecord[]> {
  if (!inDesktop()) return [];
  return invoke<ChatHandoffRecord[]>("list_chat_handoffs", { sessionId: sessionId ?? null });
}

export async function onChatHandoffsChanged(
  handler: (record: ChatHandoffRecord) => void,
): Promise<() => void> {
  if (!inDesktop()) return () => {};
  return listen<ChatHandoffRecord>("lume://chat-handoffs-changed", ({ payload }) => {
    handler(payload);
  });
}

/** Opens a file the agent cited; the Rust side only allows plain files inside the session's folder. */
export async function openSessionFile(sessionId: string, path: string): Promise<void> {
  return invoke<void>("open_session_file", { sessionId, path });
}

export async function readLocalImageDataUrl(path: string): Promise<string> {
  return invoke<string>("read_local_image_data_url", { path });
}

/** An image an agent created or changed, for the chat's preview (up to 16 MB). */
export async function readChangedImageDataUrl(path: string): Promise<string> {
  return invoke<string>("read_changed_image_data_url", { path });
}

/** Asks where to save a response file and copies it there; false when the person cancels. */
export async function saveResponseFile(sourcePath: string): Promise<boolean> {
  return invoke<boolean>("save_response_file", { sourcePath });
}

export async function setTerminalFileDialogActive(
  label: string,
  active: boolean,
): Promise<void> {
  await invoke("set_terminal_file_dialog_active", { label, active });
}

export async function setNativeFileDialogActive(active: boolean): Promise<void> {
  await invoke("set_native_file_dialog_active", { active });
}

export async function refreshAgentRateLimits(agent: AgentSession["agent"]): Promise<void> {
  await invoke("refresh_agent_rate_limits", { agent });
}

export async function terminateSession(sessionId: string): Promise<void> {
  await invoke("terminate_session", { sessionId });
}

export async function takeControlSession(
  sessionId: string,
  prompt = "",
  attachments: PromptAttachmentInput[] = [],
  force = false,
): Promise<void> {
  await invoke("take_control_session", { sessionId, prompt, attachments, force });
}

export async function compactSession(sessionId: string): Promise<void> {
  await invoke("compact_session", { sessionId });
}
export async function steerOmpSubagent(sessionId: string, subagentId: string, message: string): Promise<void> {
  await invoke("steer_omp_subagent", { sessionId, subagentId, message });
}

export async function listExternalWriterConflicts(): Promise<ExternalWriterConflict[]> {
  return invoke("list_external_writer_conflicts");
}

export async function cancelExternalWriterAttempt(conflict: ExternalWriterConflict): Promise<void> {
  await invoke("cancel_external_writer_attempt", {
    sessionId: conflict.sessionId,
    nativeSessionId: conflict.nativeSessionId,
    processId: conflict.processId,
  });
}

export async function forkCodexThread(sessionId: string): Promise<string> {
  return invoke("fork_codex_thread", { sessionId });
}

export async function interruptPrompt(sessionId: string): Promise<void> {
  await invoke("interrupt_prompt", { sessionId });
}

export type CollaborationMode = "default" | "plan";

export interface CodexReasoningEffortOption {
  value: string;
  description: string;
}

export interface CodexModelOption {
  /** Claude Code only: whether the model can run in auto permission mode. */
  supportsAutoMode?: boolean;
  /** Claude Code only: whether the model supports Fast mode. */
  supportsFastMode?: boolean;
  model: string;
  displayName: string;
  description: string;
  isDefault: boolean;
  defaultReasoningEffort: string;
  supportedReasoningEfforts: CodexReasoningEffortOption[];
}

export interface CodexThreadModelSettings {
  model: string;
  reasoningEffort?: string;
  serviceTier?: string | null;
  models: CodexModelOption[];
  sessionModes?: {
    currentMode: string;
    options: { value: string; label: string; description: string }[];
  };
}

export interface SessionModelOverride {
  model?: string;
  reasoningEffort?: string;
}

export async function getSessionCollaborationMode(
  sessionId: string,
): Promise<CollaborationMode> {
  return invoke<CollaborationMode>("get_session_collaboration_mode", { sessionId });
}

export async function setSessionCollaborationMode(
  sessionId: string,
  mode: CollaborationMode,
): Promise<CollaborationMode> {
  return invoke<CollaborationMode>("set_session_collaboration_mode", { sessionId, mode });
}

export type McpServer = {
  name: string;
  transport: "stdio" | "http" | "sse" | string;
  target: string;
  scope: "user" | "project" | "local" | "account" | string;
  status: "connected" | "needs_auth" | "failed" | "disabled" | "unknown" | string;
  tools: { name: string; description: string }[];
};

export type ExtensionKind = "plugin" | "skill" | "mcp" | "instruction" | "command" | "subagent";

export type ExtensionItem = {
  id: string;
  kind: ExtensionKind;
  name: string;
  description: string;
  scope: string;
  path?: string | null;
  enabled?: boolean | null;
  version?: string | null;
  source?: string | null;
  iconUrl?: string | null;
  iconDarkUrl?: string | null;
};

export type AgentExtensions = {
  agent: "claude" | "codex" | "gemini" | "opencode" | string;
  label: string;
  cli: boolean;
  managesPlugins: boolean;
  togglesPlugins: boolean;
  items: ExtensionItem[];
  problems: string[];
};

export type CatalogPlugin = {
  id: string;
  name: string;
  description: string;
  marketplace: string;
  category?: string | null;
  installs?: number | null;
  downloads?: number | null;
  rating?: number | null;
  updatedAt?: number | null;
  iconUrl?: string | null;
  iconDarkUrl?: string | null;
  installed: boolean;
  githubRepository?: string | null;
  githubStars?: number | null;
};

export type PluginActionResult = {
  ok: boolean;
  message: string;
  confirm?: { command: string; sha256: string } | null;
};

/** Plugins, skills, MCP servers, instructions, commands and subagents of every agent on this machine. */
export async function listAgentExtensions(project?: string): Promise<AgentExtensions[]> {
  return invoke<AgentExtensions[]>("list_agent_extensions", { project: project ?? null });
}

/** The plugins an agent's marketplaces offer; cached for a few minutes unless `refresh`. */
export async function listExtensionCatalog(agent: string, refresh = false): Promise<CatalogPlugin[]> {
  return invoke<CatalogPlugin[]>("list_extension_catalog", { agent, refresh });
}

export async function getExtensionGithubStars(repositories: string[]): Promise<{ repository: string; stars: number | null }[]> {
  return invoke("get_extension_github_stars", { repositories });
}

/** Installs, removes or toggles a plugin through the agent's own CLI. */
export async function manageAgentPlugin(agent: string, action: "install" | "uninstall" | "enable" | "disable", plugin: string, acceptCommand?: string): Promise<PluginActionResult> {
  return invoke<PluginActionResult>("manage_agent_plugin", { agent, action, plugin, acceptCommand: acceptCommand ?? null });
}

export async function readExtensionFile(path: string, project?: string): Promise<string> {
  return invoke<string>("read_extension_file", { path, project: project ?? null });
}

export async function revealExtensionPath(path: string, project?: string): Promise<void> {
  return invoke<void>("reveal_extension_path", { path, project: project ?? null });
}

/** The agent's MCP servers; `probe` also asks Claude Code / Codex for their live health and auth status. */
export async function listSessionMcpServers(sessionId: string, probe: boolean): Promise<McpServer[]> {
  return invoke<McpServer[]>("list_session_mcp_servers", { sessionId, probe });
}

export type McpLoginEvent = {
  loginId: string;
  agent: string;
  serverName: string;
  status: "starting" | "waiting_browser" | "succeeded" | "failed" | "cancelled";
  authUrl?: string | null;
  message?: string | null;
};

export type McpAddRequest = {
  agent: string;
  name: string;
  transport: "http" | "sse" | "stdio";
  url?: string | null;
  command?: string | null;
  args?: string[];
  scope?: "local" | "user" | "project" | null;
  headers?: string[];
  env?: string[];
  cwd?: string | null;
};

export type McpActionResult = {
  ok: boolean;
  message: string;
};

export async function listAgentMcpServers(agent: string, cwd?: string | null, probe = true): Promise<McpServer[]> {
  return invoke<McpServer[]>("list_agent_mcp_servers", { agent, cwd: cwd ?? null, probe });
}

export async function startMcpLogin(agent: string, serverName: string, cwd?: string | null, sessionId?: string | null): Promise<string> {
  return invoke<string>("start_mcp_login", { agent, serverName, cwd: cwd ?? null, sessionId: sessionId ?? null });
}

export async function cancelMcpLogin(loginId: string): Promise<boolean> {
  return invoke<boolean>("cancel_mcp_login", { loginId });
}

export async function logoutMcpServer(agent: string, serverName: string, cwd?: string | null, sessionId?: string | null): Promise<McpActionResult> {
  return invoke<McpActionResult>("logout_mcp_server", { agent, serverName, cwd: cwd ?? null, sessionId: sessionId ?? null });
}

export async function addMcpServer(request: McpAddRequest): Promise<McpActionResult> {
  return invoke<McpActionResult>("add_mcp_server", { request });
}

export async function removeMcpServer(
  agent: string,
  serverName: string,
  scope?: string | null,
  cwd?: string | null,
): Promise<McpActionResult> {
  return invoke<McpActionResult>("remove_mcp_server", {
    agent,
    serverName,
    scope: scope ?? null,
    cwd: cwd ?? null,
  });
}

export async function toggleMcpServer(
  agent: string,
  serverName: string,
  enabled: boolean,
  cwd?: string | null,
  sessionId?: string | null,
): Promise<McpActionResult> {
  return invoke<McpActionResult>("toggle_mcp_server", {
    agent,
    serverName,
    enabled,
    cwd: cwd ?? null,
    sessionId: sessionId ?? null,
  });
}

export async function listSessionSlashCommands(sessionId: string): Promise<AgentSlashCommand[]> {
  return invoke<AgentSlashCommand[]>("list_session_slash_commands", { sessionId });
}

export async function getSessionModelSettings(
  sessionId: string,
): Promise<CodexThreadModelSettings> {
  return invoke<CodexThreadModelSettings>("get_session_model_settings", { sessionId });
}

export async function setSessionModelSettings(
  sessionId: string,
  model: string,
  effort: string,
): Promise<CodexThreadModelSettings> {
  return invoke<CodexThreadModelSettings>("set_session_model_settings", {
    sessionId,
    model,
    effort,
  });
}

export async function setSessionAgentMode(sessionId: string, mode: string): Promise<CodexThreadModelSettings> {
  return invoke<CodexThreadModelSettings>("set_session_agent_mode", { sessionId, mode });
}

export async function setSessionFastMode(sessionId: string, enabled: boolean): Promise<boolean> {
  return invoke<boolean>("set_session_fast_mode", { sessionId, enabled });
}

export async function getSessionFastMode(sessionId: string): Promise<boolean> {
  return invoke<boolean>("get_session_fast_mode", { sessionId });
}

/** The models Claude Code offers and the model and effort this session runs with. */
export interface ClaudeModelSettings {
  model: string;
  reasoningEffort?: string | null;
  models: CodexModelOption[];
}

/** How an agent asks before acting: the modes on offer and the one in effect. */
export interface PermissionSettings {
  mode: string;
  modes: string[];
}

/** Claude Code, Codex, and managed Antigravity sessions; modes differ by agent. */
export async function getSessionPermissionMode(sessionId: string): Promise<PermissionSettings> {
  return invoke<PermissionSettings>("get_session_permission_mode", { sessionId });
}

export async function setSessionPermissionMode(
  sessionId: string,
  mode: string,
): Promise<PermissionSettings> {
  return invoke<PermissionSettings>("set_session_permission_mode", { sessionId, mode });
}

export async function getClaudeSessionModelSettings(
  sessionId: string,
): Promise<ClaudeModelSettings> {
  return invoke<ClaudeModelSettings>("get_claude_session_model_settings", { sessionId });
}

export async function setClaudeSessionModelSettings(
  sessionId: string,
  model?: string,
  effort?: string,
): Promise<ClaudeModelSettings> {
  return invoke<ClaudeModelSettings>("set_claude_session_model_settings", {
    sessionId,
    model: model || null,
    effort: effort || null,
  });
}

export async function steerQueuedPrompt(
  sessionId: string,
  activityId: string,
): Promise<void> {
  await invoke("steer_queued_prompt", { sessionId, activityId });
}

export async function openTerminalWindow(sessionId: string): Promise<string> {
  return invoke<string>("open_terminal_window", { sessionId });
}

export async function openWorkspaceWindow(): Promise<void> {
  await invoke("open_workspace_window");
}

/** Leaves the Workspace for the Orb; Lume keeps running. */
export async function returnToOrbWindow(): Promise<void> {
  await invoke("return_to_orb");
}

function workspaceBootId(): number | undefined {
  const id = (window as Window & { __LUME_WORKSPACE_BOOT_ID__?: number }).__LUME_WORKSPACE_BOOT_ID__;
  return typeof id === "number" && Number.isSafeInteger(id) && id > 0 ? id : undefined;
}

export async function markWorkspaceFrontendReady(): Promise<void> {
  const bootId = workspaceBootId();
  if (bootId !== undefined) await invoke("workspace_frontend_ready", { bootId });
}

export async function reportWorkspaceFrontendFailure(reason: string): Promise<void> {
  const bootId = workspaceBootId();
  if (bootId !== undefined) await invoke("workspace_frontend_failed", { bootId, reason });
}

export async function markTerminalFrontendReady(label: string): Promise<void> {
  await invoke("terminal_frontend_ready", { label });
}

export async function toggleTerminalGroupFullscreen(label: string): Promise<boolean | null> {
  return invoke<boolean | null>("toggle_terminal_group_fullscreen", { label });
}

export async function terminalGroupFullscreenActive(label: string): Promise<boolean> {
  return invoke<boolean>("terminal_group_fullscreen_active", { label });
}

export async function loadTerminalWindows(): Promise<TerminalWindowState[]> {
  if (!inDesktop()) return [];
  return invoke<TerminalWindowState[]>("list_terminal_windows");
}

export async function setTerminalWindowsVisible(visible: boolean): Promise<void> {
  if (!inDesktop()) return;
  await invoke("set_terminal_windows_visible", { visible });
}

export async function loadTerminalWindowState(label: string): Promise<TerminalWindowState> {
  return invoke<TerminalWindowState>("get_terminal_window_state", { label });
}

export async function minimizeTerminalWindow(label: string): Promise<void> {
  await invoke("minimize_terminal_window", { label });
}

export async function closeTerminalWindow(label: string): Promise<void> {
  await invoke("close_terminal_window", { label });
}

export async function moveTerminalWindow(
  label: string,
  x: number,
  y: number,
  finalize: boolean,
): Promise<TerminalWindowState> {
  return invoke<TerminalWindowState>("move_terminal_window", {
    label,
    x: Math.round(x),
    y: Math.round(y),
    finalize,
  });
}

export async function cancelTerminalWindowMove(label: string): Promise<TerminalWindowState> {
  return invoke<TerminalWindowState>("cancel_terminal_window_move", { label });
}

export async function syncTerminalWindowPosition(
  label: string,
  x: number,
  y: number,
  finalize: boolean,
): Promise<TerminalWindowState> {
  return invoke<TerminalWindowState>("sync_terminal_window_position", {
    label,
    x: Math.round(x),
    y: Math.round(y),
    finalize,
  });
}

export async function loadTerminalDragSnapshot(
  label: string,
): Promise<{ pressed: boolean; x: number; y: number }> {
  return invoke("terminal_drag_snapshot", { label });
}

/** Has Lume carry this terminal, and the ones joined to it, with the pointer. False where the page moves it itself. */
export async function beginTerminalCarry(label: string): Promise<boolean> {
  return invoke<boolean>("begin_terminal_carry", { label });
}

export async function beginTerminalNativeDrag(label: string): Promise<void> {
  await invoke("begin_terminal_native_drag", { label });
}

export async function resizeTerminalWindow(
  label: string,
  x: number,
  y: number,
  width: number,
  height: number,
  fromLeft: boolean,
  fromTop: boolean,
): Promise<TerminalWindowState> {
  return invoke<TerminalWindowState>("resize_terminal_window", {
    label,
    x: Math.round(x),
    y: Math.round(y),
    width: Math.round(width),
    height: Math.round(height),
    fromLeft,
    fromTop,
  });
}

export async function beginLayeredTerminalResize(label: string): Promise<TerminalWindowState> {
  return invoke<TerminalWindowState>("begin_layered_terminal_resize", { label });
}

export async function finishLayeredTerminalResize(label: string): Promise<TerminalWindowState> {
  return invoke<TerminalWindowState>("finish_layered_terminal_resize", { label });
}

export type WorkflowBridgeContext = {
  groupId: string;
  sourceSessionNativeId: string;
  targetSessionNativeId: string;
  side: DockSide;
  nativeConnectors: boolean;
  height: number;
};

export async function openWorkflowBridgeWindow(label: string, side: DockSide): Promise<string> {
  return invoke<string>("open_workflow_bridge_window", { label, side });
}

export async function setWorkflowConnectionHover(
  label: string,
  side: DockSide,
  hovered: boolean,
): Promise<void> {
  await invoke("set_workflow_connection_hover", { label, side, hovered });
}

export async function prepareWorkflowBridgeWindow(label: string, side: DockSide): Promise<string> {
  return invoke<string>("prepare_workflow_bridge_window", { label, side });
}

export async function discardPreparedWorkflowBridgeWindow(label: string): Promise<void> {
  await invoke("discard_prepared_workflow_bridge_window", { label });
}

export async function loadWorkflowBridgeContext(label: string): Promise<WorkflowBridgeContext> {
  return invoke<WorkflowBridgeContext>("get_workflow_bridge_context", { label });
}

export async function setWorkflowBridgeExpanded(
  label: string,
  expanded: boolean,
  contentHeight?: number,
): Promise<void> {
  await invoke("set_workflow_bridge_expanded", { label, expanded, contentHeight });
}

export async function undockTerminalWindow(label: string): Promise<TerminalWindowState> {
  return invoke<TerminalWindowState>("undock_terminal_window", { label });
}

export async function setTerminalWorkflowEnabled(
  enabled: boolean,
): Promise<TerminalWindowState[]> {
  return invoke<TerminalWindowState[]>("set_terminal_workflow_enabled", { enabled });
}

export async function restoreTerminalLayout(
  entries: RestoredTerminalPlacement[],
): Promise<TerminalWindowState[]> {
  return invoke<TerminalWindowState[]>("restore_terminal_layout", { entries });
}

export async function loadHistory(): Promise<HistoryEntry[]> {
  try {
    return await invoke<HistoryEntry[]>("list_history", { limit: 100 });
  } catch {
    return inDesktop() ? [] : structuredClone(demoHistory);
  }
}

export async function loadWorkflowHistory(limit = 100): Promise<WorkflowHistoryRecord[]> {
  if (!inDesktop()) return [];
  return invoke<WorkflowHistoryRecord[]>("list_workflow_history", { limit });
}

export async function loadResultNotes(): Promise<ResultNote[]> {
  if (!inDesktop()) return [];
  return invoke<ResultNote[]>("list_result_notes", { limit: 100 });
}

export async function saveResultNote(
  sessionId: string,
  resultId: string,
  title: string,
): Promise<ResultNote> {
  return invoke<ResultNote>("save_result_note", { sessionId, resultId, title });
}

export async function deleteResultNote(id: string): Promise<void> {
  await invoke("delete_result_note", { id });
}

export async function loadReviewNotes(sessionId: string): Promise<ReviewNote[]> {
  if (!inDesktop()) return [];
  return invoke<ReviewNote[]>("list_review_notes", { sessionId });
}

export async function saveReviewNote(
  sessionId: string,
  resultId: string,
  body: string,
): Promise<ReviewNote> {
  return invoke<ReviewNote>("save_review_note", { sessionId, resultId, body });
}

export async function deleteReviewNote(sessionId: string, resultId: string): Promise<void> {
  await invoke("delete_review_note", { sessionId, resultId });
}

export async function loadReviewDecisions(sessionId: string): Promise<ReviewDecision[]> {
  if (!inDesktop()) return [];
  return invoke<ReviewDecision[]>("list_review_decisions", { sessionId });
}

export async function setReviewDecision(
  sessionId: string,
  resultId: string,
  decision: ReviewDecision["decision"],
  note?: string,
): Promise<ReviewDecision> {
  return invoke<ReviewDecision>("set_review_decision", {
    sessionId,
    resultId,
    decision,
    note,
  });
}

export async function loadSessionNotes(sessionId: string): Promise<SessionNote[]> {
  if (!inDesktop()) return [];
  return invoke<SessionNote[]>("list_session_notes", { sessionId });
}

/** Every note, newest and pinned first, narrowed to a project, a kind and a text search. */
export async function listNotes(filters: { project?: string; query?: string; kind?: SessionNote["kind"]; sessionId?: string } = {}): Promise<SessionNote[]> {
  if (!inDesktop()) return [];
  return invoke<SessionNote[]>("list_notes", {
    project: filters.project || null,
    query: filters.query || null,
    kind: filters.kind || null,
    sessionId: filters.sessionId || null,
  });
}

/** The start of the error a save gets when the note's file changed outside Lume since it was read. */
export const NOTE_CONFLICT = "note_conflict";

/**
 * Saves a chat's note, or a project's when `sessionId` is null. Links left out keep their saved value.
 * A note read with a `revision` is only saved over the same file, unless `overwrite` is set.
 */
export async function saveSessionNote(
  sessionId: string | null,
  note: Pick<SessionNote, "title" | "body" | "kind" | "pinned"> & { id?: string; revision?: string },
  links?: SessionNoteLinks,
  options: { overwrite?: boolean } = {},
): Promise<SessionNote> {
  return invoke<SessionNote>("save_session_note", {
    sessionId,
    noteId: note.id,
    title: note.title,
    body: note.body,
    kind: note.kind,
    pinned: note.pinned,
    links: links ?? null,
    expectedRevision: options.overwrite ? null : note.revision ?? null,
  });
}

/** Opens the folder of a project's note files, or of every note, in the file manager. */
export async function openNotesFolder(project?: string): Promise<void> {
  await invoke("open_notes_folder", { project: project || null });
}

/** Calls `onChange` when a note file is added, edited or removed outside Lume. */
export async function watchNoteFiles(onChange: () => void): Promise<() => void> {
  if (!inDesktop()) return () => {};
  return listen("lume://notes-changed", () => onChange());
}

export interface AttachedNotes {
  /** Appended to the prompt; empty when no note fit. */
  transport: string;
  included: number;
  /** Notes left out because the prompt would pass its size limit. */
  skipped: number;
  /** Secret values hidden from the notes' text. */
  redacted: number;
}

/** The redacted notes block to send after a prompt, within `budget` bytes. */
export async function prepareAttachedNotes(noteIds: string[], budget: number): Promise<AttachedNotes> {
  return invoke<AttachedNotes>("prepare_attached_notes", { noteIds, budget: Math.max(0, Math.floor(budget)) });
}

export async function deleteSessionNote(id: string): Promise<void> {
  await invoke("delete_session_note", { id });
}

export async function loadPreferences(): Promise<Preferences> {
  try {
    return await invoke<Preferences>("get_preferences");
  } catch {
    return { ...defaultPreferences };
  }
}

export async function loadWorkflowRoleContract(
  role: WorkflowRole,
): Promise<WorkflowRoleContract> {
  return invoke<WorkflowRoleContract>("get_workflow_role_contract", { role });
}

export async function previewWorkflowContext(
  group: WorkflowGroupDefinition,
  connectionId: string,
  objective: string,
  sourceResultId?: string,
): Promise<WorkflowContextPackage> {
  return invoke<WorkflowContextPackage>("preview_workflow_context", {
    group,
    connectionId,
    objective,
    sourceResultId,
  });
}

export async function loadWorkflowRun(workflowId: string): Promise<WorkflowRun | null> {
  return invoke<WorkflowRun | null>("get_workflow_run", { workflowId });
}

export async function startWorkflowRun(
  group: WorkflowGroupDefinition,
  objective: string,
): Promise<WorkflowRun> {
  return invoke<WorkflowRun>("start_workflow_run", { group, objective });
}

export async function approveWorkflowHandoff(workflowId: string): Promise<WorkflowRun> {
  return invoke<WorkflowRun>("approve_workflow_handoff", { workflowId });
}

export async function answerWorkflowQuestion(workflowId: string, answer: string): Promise<WorkflowRun> {
  return invoke<WorkflowRun>("answer_workflow_question", { workflowId, answer });
}

export async function advanceWorkflowRun(workflowId: string): Promise<WorkflowRun> {
  return invoke<WorkflowRun>("advance_workflow_run", { workflowId });
}

export async function pauseWorkflowRun(workflowId: string): Promise<WorkflowRun> {
  return invoke<WorkflowRun>("pause_workflow_run", { workflowId });
}

export async function resumeWorkflowRun(workflowId: string): Promise<WorkflowRun> {
  return invoke<WorkflowRun>("resume_workflow_run", { workflowId });
}

export async function retryWorkflowStep(workflowId: string): Promise<WorkflowRun> {
  return invoke<WorkflowRun>("retry_workflow_step", { workflowId });
}

export async function skipWorkflowStep(workflowId: string): Promise<WorkflowRun> {
  return invoke<WorkflowRun>("skip_workflow_step", { workflowId });
}

export async function cancelWorkflowRun(workflowId: string): Promise<WorkflowRun> {
  return invoke<WorkflowRun>("cancel_workflow_run", { workflowId });
}

export async function rebindWorkflowSession(
  workflowId: string,
  stepId: string,
  sessionNativeId: string,
): Promise<WorkflowRun | null> {
  return invoke<WorkflowRun | null>("rebind_workflow_session", {
    workflowId,
    stepId,
    sessionNativeId,
  });
}

export type DisplayBackend =
  | "native"
  | "wayland-layer-shell"
  | "native-gnome"
  | "xwayland-fallback"
  | "gnome-wayland-limited";

export async function loadDisplayBackend(): Promise<DisplayBackend> {
  if (!inDesktop()) return "native";
  try {
    return await invoke("display_backend");
  } catch {
    return "native";
  }
}

export async function loadOverlayPosition(): Promise<{ x: number; y: number }> {
  return invoke("get_overlay_position");
}

export async function savePreferences(preferences: Preferences): Promise<void> {
  if (!("__TAURI_INTERNALS__" in window)) return;
  await invoke("set_preferences", { preferences });
}

export async function watchShortcutRegistrationError(
  onChange: (error: string | null) => void,
): Promise<() => void> {
  if (!inDesktop()) return () => {};
  let revision = 0;
  let active = true;
  const stop = await listen<string | null>(
    "lume://shortcut-registration-error",
    ({ payload }) => {
      revision += 1;
      if (active) onChange(payload);
    },
  );
  const initialRevision = revision;
  try {
    const error = await invoke<string | null>("get_shortcut_registration_error");
    if (active && revision === initialRevision) onChange(error);
  } catch {
    // A development webview may still be connected to an older app process.
  }
  return () => {
    active = false;
    stop();
  };
}

export async function takePendingShortcutAction(): Promise<
  "open" | "palette" | "new-session" | "whiteboard" | null
> {
  if (!inDesktop()) return null;
  return invoke("take_pending_shortcut_action");
}

export async function loadIntegrationStatuses(): Promise<IntegrationStatus[]> {
  if (!("__TAURI_INTERNALS__" in window)) {
    return [
      { kind: "codex", label: "Codex", installed: true, configured: false, canConfigure: true, canLaunch: true, directPermissions: true, detail: "Ready to connect" },
      { kind: "claude", label: "Claude Code", installed: true, configured: true, canConfigure: true, canLaunch: true, directPermissions: true, detail: "Monitoring and decisions connected" },
      { kind: "antigravity", label: "Antigravity CLI", installed: true, configured: false, canConfigure: true, canLaunch: true, directPermissions: false, detail: "CLI only; VS Code Gemini Code Assist is separate" },
      { kind: "omp", label: "Oh My Pi", installed: true, configured: false, canConfigure: true, canLaunch: true, directPermissions: false, detail: "Optional extension; passive monitoring works without it" },
      { kind: "deepseek", label: "DeepSeek Harness", installed: false, configured: false, canConfigure: false, canLaunch: true, directPermissions: false, detail: "CLI not found" },
      { kind: "gemini", label: "Gemini CLI (legacy)", installed: true, configured: false, canConfigure: false, canLaunch: false, directPermissions: false, detail: "Process monitoring only; shared Gemini settings are untouched" },
    ];
  }
  return invoke<IntegrationStatus[]>("integration_statuses");
}

export async function configureIntegration(
  kind: IntegrationStatus["kind"],
  enabled: boolean,
): Promise<void> {
  await invoke("configure_integration", { kind, enabled });
}

export async function loadResumableSessions(
  kind: IntegrationStatus["kind"],
): Promise<ResumableSession[]> {
  if (!("__TAURI_INTERNALS__" in window)) return [];
  return invoke<ResumableSession[]>("list_resumable_sessions", { kind });
}

export async function diagnoseIntegration(
  kind: IntegrationStatus["kind"],
): Promise<IntegrationDiagnostic> {
  return invoke<IntegrationDiagnostic>("diagnose_integration", { kind });
}

export async function launchAgentSession(
  agent: IntegrationStatus["kind"],
  workingDirectory: string,
  resume: boolean,
  resumeId: string | undefined,
  target: Preferences["launchTarget"],
  permissionMode?: Preferences["projectProfiles"][string]["permissionMode"],
  approvalPolicy?: Preferences["projectProfiles"][string]["approvalPolicy"],
  profile?: string,
): Promise<void> {
  await invoke("launch_session", {
    request: {
      agent,
      workingDirectory,
      resume,
      resumeId,
      target,
      initialPrompt: undefined,
      permissionMode,
      approvalPolicy,
      profile,
    },
  });
}

export async function openAutomationSettings(): Promise<void> {
  await invoke("open_automation_settings");
}

export async function loadVscodeStatus(): Promise<CompanionStatus> {
  if (!("__TAURI_INTERNALS__" in window)) {
    return { installed: true, configured: false, detail: "Necessário para abrir sessões no editor" };
  }
  return invoke<CompanionStatus>("vscode_status");
}

export async function configureVscode(enabled: boolean): Promise<void> {
  await invoke("configure_vscode", { enabled });
}

export async function revealBrowserCompanion(): Promise<string> {
  return invoke<string>("reveal_browser_companion");
}

export async function loadExternalPlugins(): Promise<ExternalAgentPlugin[]> {
  if (!inDesktop()) return [];
  return invoke<ExternalAgentPlugin[]>("list_external_plugins");
}

export async function installExternalPlugin(path: string): Promise<ExternalAgentPlugin> {
  return invoke<ExternalAgentPlugin>("install_external_plugin", { path });
}

export async function removeExternalPlugin(id: string): Promise<void> {
  await invoke("remove_external_plugin", { id });
}

export async function revealPluginDirectory(): Promise<string> {
  return invoke<string>("reveal_plugin_directory");
}

export interface CliInstallMethod {
  id: string;
  label: string;
  /** The exact command Lume runs. */
  command: string;
  available: boolean;
  /** The tool this method needs when it is not installed, for example `npm`. */
  missing?: string | null;
}

export interface CliInstallPlan {
  /** `claude`, `codex`, `gemini`, `opencode`, `antigravity`, `grok` or `github`. */
  kind: string;
  label: string;
  installed: boolean;
  methods: CliInstallMethod[];
  /** Where to install it by hand when no method works here. */
  manualUrl?: string | null;
  /** What to type in a terminal to sign in once it is installed. */
  loginCommand: string;
}

export interface CliInstallFinished {
  id: string;
  kind: string;
  success: boolean;
  cancelled: boolean;
  timedOut: boolean;
  code?: number | null;
  /** Whether the CLI can be found now. */
  installed: boolean;
}

export async function loadCliInstallPlans(): Promise<CliInstallPlan[]> {
  if (!inDesktop()) return [];
  return invoke<CliInstallPlan[]>("cli_install_plans");
}

export interface CliUpdateCheck { current: string; latest: string; available: boolean; npmManaged: boolean }
export async function checkCliUpdate(kind: string): Promise<CliUpdateCheck> {
  return invoke<CliUpdateCheck>("check_cli_update", { kind });
}

/** Starts an install; progress arrives as `lume://cli-install-output` and the end as `lume://cli-install-finished`. */
export async function startCliInstall(kind: string, method: string): Promise<string> {
  return invoke<string>("start_cli_install", { kind, method });
}

export async function cancelCliInstall(id: string): Promise<boolean> {
  return invoke<boolean>("cancel_cli_install", { id });
}

export async function globalSearchMessages(
  query: string,
  limit = 24,
): Promise<import("$lib/domain").GlobalMessageHit[]> {
  if (!inDesktop() || !query.trim()) return [];
  return invoke<import("$lib/domain").GlobalMessageHit[]>("global_search_messages", { query, limit });
}

export async function searchWorkspaceFiles(
  directories: string[],
  query: string,
  limit = 24,
): Promise<import("$lib/domain").WorkspaceFileHit[]> {
  if (!inDesktop() || !directories.length) return [];
  return invoke<import("$lib/domain").WorkspaceFileHit[]>("search_workspace_files", {
    directories,
    query,
    limit,
  });
}

export async function openWorkspaceFile(
  directory: string,
  relativePath: string,
): Promise<void> {
  if (!inDesktop()) return;
  return invoke<void>("open_workspace_file", { directory, relativePath });
}

export async function listScheduledTasks(): Promise<import("$lib/domain").ScheduledTask[]> {
  if (!inDesktop()) return [];
  return invoke<import("$lib/domain").ScheduledTask[]>("list_scheduled_tasks");
}

export async function saveScheduledTask(
  task: import("$lib/domain").ScheduledTask,
): Promise<import("$lib/domain").ScheduledTask> {
  return invoke<import("$lib/domain").ScheduledTask>("save_scheduled_task", { task });
}

export async function toggleScheduledTask(
  taskId: string,
  enabled: boolean,
): Promise<import("$lib/domain").ScheduledTask> {
  return invoke<import("$lib/domain").ScheduledTask>("toggle_scheduled_task", { taskId, enabled });
}

export async function deleteScheduledTask(taskId: string): Promise<void> {
  return invoke<void>("delete_scheduled_task", { taskId });
}

export async function runScheduledTaskNow(
  taskId: string,
): Promise<import("$lib/domain").ScheduledTaskRun> {
  return invoke<import("$lib/domain").ScheduledTaskRun>("run_scheduled_task_now", { taskId });
}

export async function listScheduledTaskRuns(
  taskId?: string,
  limit = 30,
): Promise<import("$lib/domain").ScheduledTaskRun[]> {
  if (!inDesktop()) return [];
  return invoke<import("$lib/domain").ScheduledTaskRun[]>("list_scheduled_task_runs", {
    taskId: taskId || null,
    limit,
  });
}

/** `!command` in a chat: starts it in a real terminal in the chat's folder and returns the terminal's id. */
export function startShellCommand(sessionId: string, command: string, cols: number, rows: number): Promise<string> {
  return invoke<string>("start_shell_command", { sessionId, command, cols, rows });
}

export function writeShellCommand(id: string, data: string): Promise<void> {
  return invoke<void>("write_shell_command", { id, data });
}

export function resizeShellCommand(id: string, cols: number, rows: number): Promise<void> {
  return invoke<void>("resize_shell_command", { id, cols, rows });
}

export function stopShellCommand(id: string): Promise<void> {
  return invoke<void>("stop_shell_command", { id });
}
