export type AgentKind =
  | "codex"
  | "chatgpt"
  | "claude"
  | "claude_code"
  | "antigravity"
  | "opencode"
  | "grok"
  | "omp"
  | "deepseek"
  | "gemini"
  | "unknown";

export type SessionStatus =
  | "running"
  | "permission_required"
  | "waiting_for_input"
  | "completed"
  | "failed";

export type SessionControlOrigin = "external" | "lume";

export type PromptDelivery = "new_turn" | "steer" | "queue";

export type AccessMode =
  | "full_access"
  | "workspace_write"
  | "read_only"
  | "plan"
  | "custom";

export type PermissionAction =
  | "allow_once"
  | "allow_session"
  | "deny"
  | "open_source";

export interface PermissionProfile {
  mode: AccessMode;
  label: string;
  approvalPolicy: string;
  approvalsReviewer?: "user" | "auto_review" | string;
  canRespondFromLume: boolean;
  availableActions: PermissionAction[];
}

export interface PermissionRequest {
  id: string;
  kind: "command" | "file" | "network" | "tool" | "plan";
  summary: string;
  resource: string;
  risk: "low" | "medium" | "high";
  requestedAt: string;
}

export interface QuestionOption {
  label: string;
  description: string;
}

export interface InteractiveQuestion {
  id: string;
  header: string;
  question: string;
  isOther: boolean;
  isSecret: boolean;
  options: QuestionOption[];
}

export interface PendingQuestion {
  id: string;
  questions: InteractiveQuestion[];
  requestedAt: string;
}

export interface QuestionAnswer {
  questionId: string;
  answers: string[];
}

export interface AgentSession {
  id: string;
  agent: AgentKind;
  agentLabel: string;
  sessionName?: string;
  project: string;
  source: "cli" | "vscode" | "web" | "desktop";
  sourceApp?: "chrome" | "edge" | "brave";
  controlOrigin: SessionControlOrigin;
  status: SessionStatus;
  statusLabel: string;
  startedAt: string;
  updatedAt: number;
  processId?: number;
  nativeSessionId?: string;
  workingDirectory?: string;
  permissionProfile: PermissionProfile;
  pendingPermission?: PermissionRequest;
  pendingQuestion?: PendingQuestion;
  lastResponse?: string;
  results: SessionResult[];
  activities: SessionActivity[];
  rateLimits?: AgentRateLimit[];
  /** Why the last refresh could not read the agent's account limits. */
  rateLimitsError?: string;
  promptTokenUsage?: PromptTokenUsage[];
  /** Native id of the conversation this one was forked from. */
  forkedFrom?: string;
  /** Set for a session that runs on another computer paired through the Relay. */
  remote?: { computerId: string; computer: string; canPrompt: boolean; canInterrupt: boolean };
  /** The Lume session whose agent started this one from its shell (a test run, a script calling an agent). */
  parentSessionId?: string;
}

export interface PromptTokenUsage {
  turnId: string;
  totalTokens: number;
  inputTokens: number;
  outputTokens: number;
  /** What the conversation held when the prompt ended; 0 when the agent does not report it. */
  contextTokens?: number;
  contextWindow?: number;
  createdAt: number;
  /** Input served from the prompt cache, re-read on every request of the turn; not counted in inputTokens, which is what was new to the model. Absent when unreported. */
  cacheReadTokens?: number;
  /** Input written to the prompt cache (Claude); already counted in inputTokens. */
  cacheCreationTokens?: number;
  /** When the prompt was sent; the turn took createdAt - promptAt. */
  promptAt?: number;
  /** The model that answered, when known. */
  model?: string;
}

export interface InternalService {
  id: string;
  agent: AgentKind;
  label: string;
  processId: number;
}

export interface PromptAttachment {
  id: string;
  name: string;
  mimeType: string;
  previewDataUrl: string;
  path?: string;
}

export interface PromptAttachmentInput {
  name: string;
  mimeType: string;
  path?: string;
  dataBase64?: string;
  previewDataUrl?: string;
}

export interface AgentRateLimit {
  id: string;
  label: string;
  usedPercent: number;
  resetsAt?: number;
  windowMinutes?: number;
}

export interface SessionActivity {
  id: string;
  kind: "prompt" | "queued_prompt" | "codex_queued_prompt" | "message" | "activity" | "analysis" | "plan" | "plan_document" | "command" | "file" | "test" | "tool" | "subagent" | "permission" | "question" | "warning" | "error" | "interrupt" | "compact" | "connection" | "model_change" | "shell" | "user_command" | "peer_message" | "subagent_message" | "subagent_report" | "monitor" | "monitor_event";
  title: string;
  detail?: string;
  status: "running" | "completed" | "failed" | "waiting" | "interrupted";
  createdAt: number;
  files: string[];
  attachments?: PromptAttachment[];
}

export interface FileChangeStat {
  path: string;
  added: number;
  removed: number;
}

export interface SessionResult {
  id: string;
  response: string;
  createdAt: number;
  files: string[];
  tests: string[];
  durationMs?: number;
  fileChanges?: FileChangeStat[];
}

export interface ResultNote {
  id: string;
  title: string;
  body: string;
  agentLabel: string;
  project: string;
  files: string[];
  tests: string[];
  createdAt: number;
}

export interface ReviewNote {
  id: string;
  nativeSessionId: string;
  resultId: string;
  body: string;
  createdAt: number;
  updatedAt: number;
}

export interface ReviewDecision {
  id: string;
  nativeSessionId: string;
  resultId: string;
  decision: "approved" | "changes_requested";
  note?: string;
  createdAt: number;
  updatedAt: number;
}

export interface SessionNote {
  id: string;
  /** Empty for a note that belongs to a project rather than one chat. */
  nativeSessionId: string;
  title: string;
  body: string;
  kind: "plan" | "note";
  pinned: boolean;
  createdAt: number;
  updatedAt: number;
  agent?: AgentKind;
  /** The project folder (or name) the note belongs to. */
  project?: string;
  /** The prompt the note was saved from. */
  promptActivityId?: string;
  promptExcerpt?: string;
  tags?: string[];
  /** The message or plan the note was saved from. */
  sourceActivityId?: string;
  /** For a note kept in a file, a hash of the file as read; saving it back refuses a file changed since. */
  revision?: string;
}

/** Links sent with a note; a field left out keeps its saved value and an empty one clears it. */
export interface SessionNoteLinks {
  project?: string;
  agent?: string;
  promptActivityId?: string;
  promptExcerpt?: string;
  tags?: string[];
  sourceActivityId?: string;
}

export interface HistoryEntry {
  id: string;
  sessionId: string;
  agentLabel: string;
  project: string;
  event: "completed" | "failed" | "permission_allowed" | "permission_denied";
  summary: string;
  createdAt: number;
}

export interface SurfacePalette {
  canvas?: string;
  surface?: string;
  sidebar?: string;
}

/** How the panels around the chats are drawn over the Workspace's background. */
export type PanelStyle = "glass" | "floating" | "solid";

export type BackdropStyle = "solid" | "linear" | "radial" | "mesh";

export type LiveWallpaperScene = "none" | "studio" | "skyline" | "ridge" | "coast" | "camp" | "orbit" | "pond" | "aurora" | "valley" | "contours";

/** A picture drawn in dots over the backdrop, in the theme's colors, that moves a little. */
export interface LiveWallpaper {
  scene: LiveWallpaperScene;
  /** How strong the picture is, in percent. */
  strength: number;
  texture: "dots" | "pixels";
  motion: boolean;
  /** The accent colors lights and flowers; without it everything is drawn in the color of the text. */
  themed: boolean;
  /** The picture shows agents working or waiting for an answer. */
  reactive: boolean;
}

/** What sits behind the Workspace chats: a plain color or gradient, plus optional effects and a live wallpaper. */
export interface Backdrop {
  style: BackdropStyle;
  from?: string;
  to?: string;
  angle: number;
  grain: number;
  vignette: number;
  glow: number;
  live: LiveWallpaper;
}

export interface ContextCompactionSettings {
  warningTokens: number;
  autoCompactEnabled: boolean;
  autoCompactTokens: number;
  codexAutoCompactEnabled: boolean;
  codexAutoCompactPercent: number;
}

export interface ComposerTriggers {
  chats: string;
  files: string;
  commands: string;
}

export type ChatMentionMode = "auto" | "context" | "direct";

export interface Preferences {
  language: "en" | "pt-BR";
  startupMode: "ask" | "orb" | "workspace";
  /** The first-run guide has been seen once. */
  onboardingCompleted: boolean;
  darkMode?: boolean;
  appearanceTheme: "lume" | "forest" | "ocean" | "violet" | "ember";
  accentColor?: string;
  accentOpacity: number;
  /** Dark surfaces: "theme" keeps the tinted ones of the base theme, "backdrop" takes the colors of the background. */
  darkBase: "theme" | "backdrop" | "graphite" | "black" | "slate" | "custom";
  /** Light surfaces: "theme" keeps the tinted ones of the base theme, "backdrop" takes the colors of the background. */
  lightBase: "theme" | "backdrop" | "white" | "gray" | "beige" | "custom";
  /** "default", a bundled font id, "system", or "custom:<id>". */
  uiFont: string;
  codeFont: string;
  /** Interface size in percent (80–140); the chat has its own text size. */
  interfaceScale: number;
  workspaceBackgroundColor?: string;
  workspaceBackgroundOpacity: number;
  workspaceLightBackgroundColor?: string;
  workspaceLightBackgroundOpacity: number;
  workspaceDarkBackgroundColor?: string;
  workspaceDarkBackgroundOpacity: number;
  /** Surface colors of the "custom" neutral base, one set per color mode. */
  customDarkSurfaces: SurfacePalette;
  customLightSurfaces: SurfacePalette;
  backdrop: Backdrop;
  panelStyle: PanelStyle;
  /** How opaque translucent panels are, in percent. */
  panelOpacity: number;
  soundEnabled: boolean;
  soundVolume: number;
  popupNotificationsEnabled: boolean;
  autostart: boolean;
  /** When Lume stops the computer from sleeping on its own: "remote" also covers the whole time phone access is on. */
  keepAwake: "off" | "working" | "remote";
  keepAwakeOnBattery: boolean;
  mobileGatewayEnabled: boolean;
  mobileRelayEnabled: boolean;
  monitorId?: string;
  ompIdleTimeoutMinutes: number;
  overlayX?: number;
  overlayY?: number;
  showOverFullscreen: boolean;
  historyRetentionDays: number;
  launchTarget: "auto" | "terminal" | "vscode";
  projectProfiles: Record<string, ProjectProfile>;
  sessionAliases: Record<string, string>;
  whiteboardLayouts: WhiteboardLayout[];
  workflowEnabled: boolean;
  workflowGroups: WorkflowGroupDefinition[];
  workflowSettings: WorkflowSettings;
  composerTriggers: ComposerTriggers;
  confirmChatHandoffs: boolean;
  /** Which Lume mascot the interface draws. */
  mascot?: "classic" | "new";
  contextCompaction: ContextCompactionSettings;
  globalShortcut: string;
  openShortcut: string;
  newSessionShortcut: string;
  whiteboardShortcut: string;
  workspaceShortcut: string;
}

export interface ProjectProfile {
  label: string;
  soundEnabled: boolean;
  launchTarget?: Preferences["launchTarget"];
  monitorId?: string;
  overlayX?: number;
  overlayY?: number;
  permissionMode?: AccessMode;
  approvalPolicy?: "untrusted" | "on-request" | "never";
  whiteboardLayoutId?: string;
  preferredAgents: AgentKind[];
}

export interface WhiteboardLayoutTerminal {
  agent: AgentKind;
  agentLabel: string;
  project: string;
  source: AgentSession["source"];
  x: number;
  y: number;
  width: number;
  height: number;
  groupId?: string;
  monitorId?: string;
}

export interface WhiteboardLayout {
  id: string;
  name: string;
  terminals: WhiteboardLayoutTerminal[];
}

export type WorkflowRole =
  | "planner"
  | "implementer"
  | "reviewer"
  | "tester"
  | "researcher"
  | "custom";

export interface WorkflowRoleContract {
  instruction: string;
  expectedInput: string;
  producedOutput: string;
  completionCondition: string;
}

export interface WorkflowStepDefinition {
  id: string;
  sessionNativeId: string;
  role: WorkflowRole;
  customRoleLabel: string;
  instruction: string;
  expectedInput: string;
  producedOutput: string;
  completionCondition: string;
  attempt: number;
}

export type WorkflowAdvanceMode = "manual" | "automatic";

export type WorkflowContextPolicy =
  | "minimal"
  | "standard"
  | "detailed"
  | "custom";

export interface WorkflowContextSelection {
  response: boolean;
  files: boolean;
  checks: boolean;
  plan: boolean;
  activity: boolean;
  diffs: boolean;
}

export interface WorkflowConnectionDefinition {
  id: string;
  fromStepId: string;
  toStepId: string;
  includeResponse: boolean;
  includeFiles: boolean;
  includeTests: boolean;
  contextPolicy: WorkflowContextPolicy;
  contextSelection: WorkflowContextSelection;
  additionalInstruction: string;
  requiresApproval: boolean;
  advanceMode: WorkflowAdvanceMode;
}

export interface WorkflowGroupDefinition {
  id: string;
  terminalGroupId: string;
  steps: WorkflowStepDefinition[];
  connections: WorkflowConnectionDefinition[];
}

export interface WorkflowSettings {
  maxTransitions: number;
  maxAttemptsPerStep: number;
  stepTimeoutMinutes: number;
  maxContextTokens: number;
  requireApprovalForSensitiveContext: boolean;
  pauseOnRateLimit: boolean;
  minimumRateLimitRemainingPercent: number;
}

export type WorkflowRunStatus =
  | "draft"
  | "ready"
  | "running"
  | "waiting_for_approval"
  | "waiting_for_user"
  | "paused"
  | "completed"
  | "failed"
  | "cancelled";

export type WorkflowStepRunStatus =
  | "pending"
  | "running"
  | "completed"
  | "failed"
  | "skipped"
  | "waiting";

/** A doubt a step raised: answered by the orchestrator when it can, by the user otherwise. */
export interface WorkflowQuestion {
  /** The step that raised it first. */
  originStepId: string;
  /** The step that gets the next prompt: the orchestrator, the step that asked the user, or the origin. */
  stepId: string;
  route: "to_planner" | "to_user" | "to_origin";
  text: string;
  answer?: string;
  createdAt: number;
}

export interface WorkflowStepRun {
  stepId: string;
  status: WorkflowStepRunStatus;
  attempt: number;
  startedAt?: number;
  completedAt?: number;
  resultId?: string;
  error?: string;
}

export interface WorkflowRun {
  id: string;
  workflowId: string;
  objective: string;
  status: WorkflowRunStatus;
  currentStepId?: string;
  pendingConnectionId?: string;
  handoffApproved: boolean;
  recovering: boolean;
  transitionCount: number;
  steps: WorkflowStepRun[];
  error?: string;
  question?: WorkflowQuestion;
  createdAt: number;
  updatedAt: number;
}

export type WorkflowHistoryEventKind =
  | "started"
  | "step_started"
  | "step_completed"
  | "handoff_ready"
  | "handoff_approved"
  | "paused"
  | "resumed"
  | "step_failed"
  | "step_retried"
  | "step_skipped"
  | "session_replaced"
  | "guardrail_paused"
  | "question_for_planner"
  | "question_for_user"
  | "question_answered"
  | "completed"
  | "cancelled";

export interface WorkflowHistoryEvent {
  id: string;
  kind: WorkflowHistoryEventKind;
  stepId?: string;
  connectionId?: string;
  summary: string;
  createdAt: number;
}

export interface WorkflowStepHistory {
  stepId: string;
  sessionNativeId: string;
  roleLabel: string;
  agentLabel: string;
  sessionName: string;
  project: string;
  response?: string;
  files: string[];
  tests: string[];
  capturedAt?: number;
}

export interface WorkflowHistoryRecord {
  run: WorkflowRun;
  group: WorkflowGroupDefinition;
  events: WorkflowHistoryEvent[];
  steps: WorkflowStepHistory[];
}

export interface WorkflowContextFile {
  path: string;
  external: boolean;
  added: number;
  removed: number;
  diff?: string;
}

export interface WorkflowContextCheck {
  summary: string;
}

export interface WorkflowContextActivity {
  kind: string;
  title: string;
  detail?: string;
  status: string;
  createdAt: number;
}

export interface WorkflowContextRedaction {
  kind: string;
  summary: string;
  count: number;
}

export interface WorkflowContextPackage {
  version: number;
  workflowId: string;
  sourceStepId: string;
  targetStepId: string;
  sourceResultId: string;
  policy: WorkflowContextPolicy;
  objective: string;
  sourceRole: string;
  targetRole: string;
  result?: string;
  files: WorkflowContextFile[];
  checks: WorkflowContextCheck[];
  plan?: string;
  relevantActivity: WorkflowContextActivity[];
  nextInstruction: string;
  redactions: WorkflowContextRedaction[];
  estimatedTokens: number;
  markdown: string;
}

export interface IntegrationStatus {
  kind: "codex" | "claude" | "antigravity" | "opencode" | "grok" | "omp" | "deepseek" | "gemini";
  label: string;
  installed: boolean;
  configured: boolean;
  canConfigure: boolean;
  canLaunch: boolean;
  directPermissions: boolean;
  detail: string;
}

export interface ResumableSession {
  id: string;
  agent: IntegrationStatus["kind"];
  name: string;
  project: string;
  workingDirectory: string;
  source: string;
  updatedAt: number;
  profile?: string;
}

export interface DiagnosticCheck {
  id: string;
  label: string;
  status: "ok" | "warning" | "error";
  detail: string;
}

export interface IntegrationDiagnostic {
  kind: IntegrationStatus["kind"];
  label: string;
  healthy: boolean;
  checks: DiagnosticCheck[];
  lastEventAt?: number;
}

export interface CompanionStatus {
  installed: boolean;
  configured: boolean;
  detail: string;
}

export type MobileScope = "monitor" | "prompt" | "approve" | "terminate";

export interface MobileGatewayStatus {
  running: boolean;
  address: string;
  networkReachable: boolean;
  discoveryAvailable?: boolean;
  transport: string;
  relayEnabled?: boolean;
  relayConnected?: boolean;
  relayUrl?: string | null;
  relayRoom?: string | null;
  relayError?: string | null;
}

export interface MobilePairingOffer {
  protocolVersion: number;
  code: string;
  expiresAt: number;
  payload: string;
  relayUrl?: string | null;
  relayRoom?: string | null;
}

export interface PairedDevice {
  id: string;
  name: string;
  createdAt: number;
  lastSeenAt?: number;
  scopes: MobileScope[];
}

export interface DiscoveredLumeNode {
  nodeId: string;
  address: string;
  port: number;
  identityFingerprint: string;
  certificateSha256: string;
  protocolMinimum: number;
  protocolMaximum: number;
}

export interface RemoteLumeNode {
  nodeId: string;
  address: string;
  port: number;
  identity: {
    algorithm: string;
    publicKey: string;
    fingerprint: string;
  };
  certificateSha256: string;
  deviceId: string;
  pairedAt: number;
  lastSeenAt?: number;
}

export interface PairingRequestHandle {
  requestId: string;
  code: string;
  expiresAt: number;
}

export interface PairingCheck {
  status: "pending" | "approved" | "denied" | "expired";
  node?: RemoteLumeNode;
  relay?: RelayLumeNode;
}

export interface PendingPairRequest {
  requestId: string;
  displayName: string;
  clientFingerprint: string;
  code: string;
  createdAt: number;
  expiresAt: number;
}

export interface RelayLumeNode {
  nodeId: string;
  relayUrl: string;
  identity: { algorithm: string; publicKey: string; fingerprint: string };
  deviceId: string;
  pairedAt: number;
}

export interface RemoteAgentSession {
  id: string;
  agent: AgentKind;
  agentLabel: string;
  name: string;
  project: string;
  status: "running" | "permission_required" | "waiting_for_input" | "completed" | "failed";
  statusLabel: string;
  startedAt: string;
  updatedAt: number;
  needsPermission: boolean;
  needsAnswer: boolean;
}

export interface RemoteSessionsSnapshot {
  generatedAt: number;
  appFound: boolean;
  /** True when the app answered with what its sessions are doing now; false for the last state it saved to disk. */
  live?: boolean;
  sessions: RemoteAgentSession[];
}

export interface RemoteConversationMessage {
  id: string;
  role: "user" | "assistant";
  text: string;
  createdAt: number;
}

export interface RemoteConversation {
  session: RemoteAgentSession;
  generatedAt: number;
  truncated: boolean;
  messages: RemoteConversationMessage[];
}

export interface RelayLumeNodeOverview {
  health: RemoteLumeNodeHealth;
  sessions?: RemoteSessionsSnapshot;
  sessionsError?: string;
}

export interface RemoteLumeNodeHealth {
  lifecycle: "disabled" | "offline" | "running";
  enabled: boolean;
  nodeId: string;
  displayName: string;
  identityFingerprint: string;
  processId?: number;
  startedAt?: number;
  heartbeatAt?: number;
  protocolMinimum: number;
  protocolMaximum: number;
  capabilities: string[];
  transports: string[];
  network?: {
    address: string;
    port: number;
    discoveryAvailable: boolean;
  };
  machine: {
    hostname: string;
    operatingSystem: string;
    architecture: string;
    logicalCpuCount: number;
    totalMemoryBytes: number;
    availableMemoryBytes: number;
  };
}

export interface RemoteLumeNodeInventory {
  nodeId: string;
  observedAt: number;
  agentsTruncated: boolean;
  agents: {
    id: string;
    agent: AgentKind;
    agentLabel: string;
    startedAt: number;
    origin: "external_observed";
    canControl: false;
  }[];
  runtimes: {
    id: string;
    availability: "available" | "unavailable" | "invalid_response";
    modelsTruncated: boolean;
    loadedStateKnown: boolean;
    models: {
      name: string;
      digest: string;
      sizeBytes?: number;
      parameterSize?: string;
      quantization?: string;
      loaded: boolean | null;
    }[];
  }[];
}

export interface TerminalWindowState {
  label: string;
  sessionId: string;
  sessionNativeId?: string;
  sessionProcessId?: number;
  sessionAgent: AgentKind;
  sessionSource: AgentSession["source"];
  sessionProject: string;
  sessionWorkingDirectory?: string;
  x: number;
  y: number;
  width: number;
  height: number;
  docked: boolean;
  groupId?: string;
  connectedSides: Array<"left" | "right" | "top" | "bottom">;
  bridgeSides: Array<"left" | "right" | "top" | "bottom">;
  workflowBridgeOpen: boolean;
  workflowEnabled: boolean;
  monitorId: string;
  layered: boolean;
  scale: number;
}

export interface RestoredTerminalPlacement {
  sessionId: string;
  x: number;
  y: number;
  width: number;
  height: number;
  groupId?: string;
  monitorId?: string;
}

export interface ExternalAgentPlugin {
  schemaVersion: number;
  id: string;
  name: string;
  executable: string;
  processNames: string[];
  commandTokens: string[];
}

export type DockSide = "left" | "right" | "top" | "bottom";

export interface DockPreviewEvent {
  movingLabel: string;
  preview: {
    targetLabel: string;
    side: DockSide;
    x: number;
    y: number;
    width: number;
    height: number;
    proximity: number;
  } | null;
}

export interface GlobalMessageHit {
  id: string;
  threadKey: string;
  sessionId?: string;
  nativeSessionId?: string;
  sessionName?: string;
  agent?: AgentKind;
  project?: string;
  role: "prompt" | "response" | string;
  excerpt: string;
  createdAt: number;
}

export interface WorkspaceFileHit {
  directory: string;
  project: string;
  path: string;
  isDirectory: boolean;
}

export type ScheduledTaskTarget = "new_session" | "existing_session";
export type ScheduleKind = "interval" | "daily" | "weekly" | "once";

export interface ScheduledTask {
  id: string;
  name: string;
  prompt: string;
  enabled: boolean;
  targetKind: ScheduledTaskTarget;
  agent: AgentKind;
  workingDirectory: string;
  sessionId?: string | null;
  scheduleKind: ScheduleKind;
  intervalMinutes?: number | null;
  timeOfDay?: string | null;
  weekdays: number[];
  runAt?: number | null;
  timezoneOffsetMinutes: number;
  notifyMobile: boolean;
  notifyDesktop: boolean;
  createdAt: number;
  updatedAt: number;
  lastRunAt?: number | null;
  lastRunStatus?: "triggered" | "failed" | string | null;
  lastRunSummary?: string | null;
  lastSessionId?: string | null;
  nextRunAt?: number | null;
}

export interface ScheduledTaskRun {
  id: string;
  taskId: string;
  taskName: string;
  status: "triggered" | "failed" | string;
  summary: string;
  sessionId?: string | null;
  startedAt: number;
  finishedAt: number;
}
