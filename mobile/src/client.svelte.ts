import type { HubCommand, HubCommandResponse, HubEventEnvelope, HubSession, HubSnapshot } from "$lib/hubProtocol";
import type { Backdrop, ChatMentionMode, ComposerTriggers, ContextCompactionSettings, Preferences, PromptDelivery, SessionNote, SurfacePalette, WorkflowGroupDefinition, WorkflowRun } from "$lib/domain";
import type { WorkflowBoardBackend } from "$lib/workflowBoardBackend";
import type { AgentSlashCommand } from "$lib/slashCommands";
import type { CodexThreadModelSettings, McpActionResult, McpAddRequest, McpServer, PathMention, PreparedChatMentions } from "$lib/lume";
import { normalizeBackdrop } from "$lib/appearance";
import { defaultComposerTriggers, normalizeComposerTriggers } from "$lib/composerTriggers";
import { defaultContextCompactionSettings, normalizeContextCompaction } from "$lib/contextCompaction";
import { emptyAgentListPrefs, normalizeAgentListPrefs, reorderSessionInList, sortMobileSessions, togglePinnedSession, type AgentListPrefs } from "./agentOrder";
import { decodeBytes, decryptPayload, encodeBytes, encryptPayload, keyFromSecret, randomBytes, type Envelope } from "./crypto";
import { ed25519PublicKey, generateEd25519Seed } from "./ed25519";
import { isNativeShell, nativePlatform, plugin, realtimePlugin, updaterPlugin, type MonitoringStatus, type RealtimeState } from "./native";
import { isAppleMobile, isHomeScreenApp } from "./iphone";
import { formatPairingFailure, isRelayConnectingError, isTransportNetworkError, pairingIntentUrl, parsePairingTarget, suggestedDeviceName, type PairingTarget } from "./pairing";
import { isAllowedRelayUrl, MobileRelayClient, pairOverRelay, RelayHttpError } from "./relay";
import { computeComputerId, defaultComputerName, isPermanentAuthError, shouldIgnoreLaunchPairingCode, upsertSavedComputer, type SavedComputer } from "./savedComputers";
import { MAX_MONITORED_COMPUTERS, mergeMultiComputerSessions, normalizeMonitoredIds, summarizeMultiConnection, type ComputerRuntimeState, type MobileSession, type SessionRouteTarget } from "./multiComputer";
import type { PreparedImage } from "./images";
import { applySnapshotPatch, type NativePatch } from "./snapshotPatch";
import { usageResetNotice } from "./usageReset";

// Everything the phone keeps between launches. The keys are the first mobile app's, so an update keeps
// the pairing, the device verification and the notification choices.
const keys = {
  token: "lume-mobile-token-v1",
  gateway: "lume-mobile-gateway-v1",
  device: "lume-mobile-device-v1",
  desktop: "lume-mobile-desktop-v1",
  relayUrl: "lume-mobile-relay-url-v1",
  relayRoom: "lume-mobile-relay-room-v1",
  relaySeed: "lume-mobile-relay-seed-v1",
  biometric: "lume-mobile-biometric-v1",
  notifications: "lume-mobile-notifications-v1",
  background: "lume-mobile-background-v1",
  updateCheck: "lume-mobile-update-check-v1",
  language: "lume-mobile-language-v1",
  appearance: "lume-mobile-appearance-v1",
  desktopAppearance: "lume-mobile-desktop-appearance-v1",
  savedComputers: "lume-mobile-saved-computers-v1",
  activeComputer: "lume-mobile-active-computer-v1",
  monitoredComputers: "lume-mobile-monitored-computers-v1",
  autoConnect: "lume-mobile-auto-connect-v1",
  consumedCodes: "lume-mobile-consumed-codes-v1",
  agentListPrefs: "lume-mobile-agent-prefs-v1",
  homeScreenGuide: "lume-mobile-home-screen-guide-v1",
};
const UPDATE_INTERVAL = 6 * 60 * 60 * 1000;

const read = (key: string) => { try { return localStorage.getItem(key); } catch { return null; } };
const write = (key: string, value: string | null) => {
  try { value === null ? localStorage.removeItem(key) : localStorage.setItem(key, value); } catch { /* Private mode keeps the state for this visit only. */ }
};

export type Language = "en" | "pt-BR";
/** The phone's look, with the desktop's own options (see $lib/appearance). */
export type MobileAppearance = {
  theme: "lume" | "forest" | "ocean" | "violet" | "ember";
  mode: "system" | "dark" | "light";
  darkBase: Preferences["darkBase"];
  lightBase: Preferences["lightBase"];
  accentColor: string;
  accentOpacity: number;
  customDarkSurfaces?: SurfacePalette;
  customLightSurfaces?: SurfacePalette;
  /** What is painted behind the screens; without it they are plain. */
  backdrop?: Backdrop;
  /** Without one, the computer's. */
  mascot?: Preferences["mascot"];
  uiFont: string;
  codeFont: string;
  textSize: "small" | "default" | "large";
  /** Use the computer's look (theme, accent, surfaces, fonts, mode) instead of the choices above. */
  followDesktop: boolean;
};
/** The desktop preferences that make up its look (control.rs, get_desktop_appearance). */
export type DesktopAppearance = {
  appearanceTheme: string;
  accentColor?: string | null;
  accentOpacity?: number;
  darkBase: string;
  lightBase: string;
  customDarkSurfaces?: unknown;
  customLightSurfaces?: unknown;
  backdrop?: unknown;
  uiFont: string;
  codeFont: string;
  darkMode?: boolean | null;
  mascot?: Preferences["mascot"];
};
const defaultAppearance: MobileAppearance = { theme: "lume", mode: "system", darkBase: "theme", lightBase: "theme", accentColor: "", accentOpacity: 100, uiFont: "", codeFont: "", textSize: "default", followDesktop: false };
function storedAppearance(): MobileAppearance {
  try { return { ...defaultAppearance, ...JSON.parse(read(keys.appearance) || "{}") }; } catch { return { ...defaultAppearance }; }
}
function storedDesktopAppearance(): DesktopAppearance | null {
  try { const saved = JSON.parse(read(keys.desktopAppearance) || "null"); return saved && typeof saved === "object" ? saved : null; } catch { return null; }
}
export type Phase = "starting" | "pair" | "empty" | "loading" | "app" | "failed";
export type Device = { id: string; name: string; scopes: string[]; desktopId?: string; desktopName?: string };
export type Banner = { message: string; kind: "info" | "error" | "success"; source: string };
// The hub protocol's commands, plus the ones the desktop added for the phone (see protocol.rs).
type CommandInput = HubCommand | { type: string; [field: string]: unknown };

function compareVersions(left: string | undefined, right: string | undefined) {
  const parts = (value: string | undefined) => String(value || "").split("-")[0].split(".").map((part) => Number.parseInt(part, 10) || 0);
  const [a, b] = [parts(left), parts(right)];
  for (let index = 0; index < Math.max(a.length, b.length, 4); index += 1) {
    const difference = (a[index] || 0) - (b[index] || 0);
    if (difference) return difference;
  }
  return 0;
}

export class MobileClient {
  // Connection and pairing.
  phase = $state<Phase>("starting");
  pairingCode = $state<string | null>(null);
  apiBase = $state(read(keys.gateway) || "");
  relayUrl = $state(read(keys.relayUrl) || "");
  relayRoom = $state(read(keys.relayRoom) || "");
  transport = $state<"lan" | "relay" | null>(null);
  deviceName = $state(suggestedDeviceName());
  pairing = $state(false);
  pairMessage = $state("");
  installPromptDismissed = $state(false);
  /** The web app on an iPhone or iPad. */
  readonly onIphone = nativePlatform() === "web" && isAppleMobile(navigator);
  readonly homeScreenApp = isHomeScreenApp();
  private homeScreenGuideDismissed = $state(read(keys.homeScreenGuide) === "off");
  /** The browser's camera is open to read a pairing code (QrScanner.svelte). */
  scannerOpen = $state(false);
  connection = $state<{ state: "online" | "connecting" | "offline" | "idle"; label: string }>({ state: "idle", label: "Starting" });
  initialLoading = $state(false);
  banner = $state<Banner | null>(null);

  // Saved computers (so the user can reconnect with 1 tap and monitor 2+ PCs simultaneously).
  savedComputers = $state<SavedComputer[]>([]);
  activeComputerId = $state<string | null>(read(keys.activeComputer) || null);
  monitoredComputerIds = $state<string[]>([]);
  autoConnect = $state<boolean>(read(keys.autoConnect) !== "off");
  connectingComputerId = $state<string | null>(null);
  desktopName = $state<string | null>(null);

  // Per-computer runtime state for simultaneous multi-PC monitoring.
  computerSnapshots = $state.raw<Record<string, HubSnapshot>>({});
  computerDevices = $state<Record<string, Device>>({});
  computerStatuses = $state<Record<string, { status: "online" | "connecting" | "offline"; transport: "lan" | "relay" | null; label: string }>>({});

  // What the desktop reports (primary computer). Snapshots are replaced, never edited, and what did not change is the
  // same object in the next one, so they stay raw: only the chat that changed is drawn again.
  snapshot = $state.raw<HubSnapshot | null>(null);
  device = $state<Device | null>(null);
  cached = $state(false);

  // Preferences that live on the phone.
  language = $state<Language>((read(keys.language) as Language) || (navigator.language?.toLowerCase().startsWith("pt") ? "pt-BR" : "en"));
  biometric = $state(Boolean(read(keys.biometric)));
  notifications = $state(read(keys.notifications) === "on");
  appearance = $state<MobileAppearance>(storedAppearance());
  /** The computer's look; the last one seen dresses the app while it connects. */
  desktopAppearance = $state<DesktopAppearance | null>(storedDesktopAppearance());
  /** The system's color mode, kept up to date by App.svelte. */
  systemDark = $state(typeof matchMedia === "function" ? matchMedia("(prefers-color-scheme: dark)").matches : true);
  private desktopAppearanceAt = 0;
  desktopComposerTriggers = $state<ComposerTriggers>({ ...defaultComposerTriggers });
  desktopContextCompaction = $state<ContextCompactionSettings>({ ...defaultContextCompactionSettings });
  private desktopComposerAt = 0;
  agentListPrefs = $state<AgentListPrefs>(emptyAgentListPrefs);
  private loadedAgentPrefsKey = "";
  background = $state(read(keys.background) === "on");

  // Updates of the mobile app itself.
  appVersion = $state(typeof __LUME_MOBILE_VERSION__ === "string" ? __LUME_MOBILE_VERSION__ : "");
  update = $state<{ busy: boolean; detail: string; version: string; available: string | null; managed: boolean }>({ busy: false, detail: "", version: "", available: null, managed: false });
  /** A screen the app asks to show (an update notification opens Settings). */
  requestedView = $state<string | null>(null);
  /** A chat requested from an Android notification tap. */
  requestedSessionId = $state<string | null>(null);
  requestedComputerId = $state<string | null>(null);

  // Composer state per session, so a draft survives leaving the chat.
  drafts = $state<Record<string, string>>({});
  attachments = $state<Record<string, PreparedImage[]>>({});
  attachedNotes = $state<Record<string, SessionNote[]>>({});
  deliveries = $state<Record<string, PromptDelivery>>({});
  sending = $state<Record<string, boolean>>({});
  responseImages = $state<Record<string, string>>({});

  private token = read(keys.token);
  private deviceId = read(keys.device);
  private desktopId = read(keys.desktop);
  private nativeCredentials = false;
  private transportKey: Promise<CryptoKey> | undefined;
  private webRelay: MobileRelayClient | null = null;
  private webRelayConnecting: Promise<MobileRelayClient> | null = null;
  private lastRelaySyncAt = 0;
  private relaySyncInFlight = false;
  private lanProbeInFlight = false;
  private lastSequence = 0;
  private realtimeConnected = false;
  private realtimeConnecting = false;
  private realtimeListeners = false;
  private pollTimer: ReturnType<typeof setTimeout> | undefined;
  private polling = false;
  private loadingDevice = false;
  private deviceAskedAt = 0;
  private bannerTimer: ReturnType<typeof setTimeout> | undefined;
  private autoPairTimer: ReturnType<typeof setTimeout> | undefined;
  private previousStatuses = new Map<string, string>();
  private previousPermissions = new Map<string, string>();
  private previousQuestions = new Map<string, string>();
  private tracked = false;
  private updatesReady = false;
  private companionBusy = false;
  private companionAttempts = new Map<string, number>();
  private versionReport = { key: "", at: 0 };
  private installedVersion: string | undefined;
  private responseLoads = new Set<string>();
  private rateLimitRefreshes = new Map<string, number>();
  private usageEventsSeeded = false;
  private seenUsageResets = new Set<string>();
  private manifestUrl: string | null = null;
  private manifestSha: string | null = null;
  /** The snapshot of each computer as Android last handed it over, and its revision. */
  private nativeSnapshots = new Map<string, { snapshot: HubSnapshot; revision: number }>();
  private nativeResyncs = new Map<string, Promise<void>>();
  private runListeners = new Set<(run: WorkflowRun) => void>();
  private runVersions = new Map<string, number>();
  private extraWebPeers = new Map<string, {
    computer: SavedComputer;
    relay: MobileRelayClient | null;
    relayConnecting: Promise<MobileRelayClient> | null;
    transportKey?: Promise<CryptoKey>;
    lastSequence: number;
    pollTimer?: ReturnType<typeof setTimeout>;
    closed: boolean;
  }>();

  constructor() {
    const params = new URLSearchParams(location.hash.slice(1) || location.search);
    this.pairingCode = params.get("code");
    const explicitGateway = params.get("gateway");
    const relay = params.get("relay");
    const room = params.get("room");
    if (relay && room && isAllowedRelayUrl(relay)) {
      this.relayUrl = relay.replace(/\/+$/, "");
      this.relayRoom = room;
      if (this.pairingCode && !explicitGateway) this.apiBase = "";
    }
    if (explicitGateway && /^https?:\/\//.test(explicitGateway)) {
      this.apiBase = explicitGateway.replace(/\/+$/, "");
    }
  }

  get pt() { return this.language === "pt-BR"; }
  tr = (english: string, portuguese: string) => (this.language === "pt-BR" ? portuguese : english);
  get multiComputer(): boolean { return this.monitoredComputerIds.length > 1; }

  private mergedSessions = $derived.by((): { sessions: MobileSession[]; routing: Map<string, SessionRouteTarget> } => {
    const activeId = this.activeComputerId || "__primary__";
    const activeName = this.activeComputer?.name || this.desktopName || this.tr("Computer", "Computador");
    const ids = this.monitoredComputerIds.length > 0 ? this.monitoredComputerIds : [activeId];
    const groups = ids.map((id) => {
      const saved = this.savedComputers.find((item) => item.id === id);
      const name = saved?.name || (id === activeId ? activeName : id);
      const snap = id === activeId
        ? (this.snapshot ?? this.computerSnapshots[id])
        : this.computerSnapshots[id];
      return {
        computerId: id,
        computerName: name,
        sessions: snap?.sessions ?? [],
      };
    });
    return mergeMultiComputerSessions(groups);
  });

  get sessions(): MobileSession[] { return this.mergedSessions.sessions; }
  get orderedSessions(): MobileSession[] { return sortMobileSessions(this.sessions, this.agentListPrefs); }

  get computerStates(): ComputerRuntimeState[] {
    const activeId = this.activeComputerId;
    const ids = this.monitoredComputerIds.length > 0
      ? this.monitoredComputerIds
      : (activeId ? [activeId] : []);
    return ids.map((id) => {
      const saved = this.savedComputers.find((item) => item.id === id);
      const name = saved?.name || (id === activeId ? (this.desktopName || this.tr("Computer", "Computador")) : id);
      const runtime = this.computerStatuses[id];
      const isPrimary = id === activeId;
      const status = runtime?.status
        ?? (isPrimary
          ? (this.connection.state === "online" ? "online" : this.connection.state === "connecting" ? "connecting" : "offline")
          : "connecting");
      const transport = runtime?.transport ?? (isPrimary ? this.transport : null);
      const label = runtime?.label
        ?? (isPrimary ? this.connection.label : this.tr("Connecting…", "Conectando…"));
      const device = this.computerDevices[id] ?? (isPrimary ? this.device : null);
      const snap = isPrimary ? (this.snapshot ?? this.computerSnapshots[id]) : this.computerSnapshots[id];
      const list = snap?.sessions ?? [];
      return {
        id,
        name,
        status,
        transport,
        label,
        scopes: device?.scopes ?? (isPrimary ? this.scopes : []),
        deviceName: device?.name,
        sessionCount: list.length,
        activeCount: list.filter((s) => s.status === "running").length,
        attentionCount: list.filter((s) => s.status === "permission_required" || Boolean(s.pendingQuestion)).length,
      };
    });
  }

  get aggregateConnection(): { state: "online" | "connecting" | "offline" | "idle"; label: string } {
    if (this.monitoredComputerIds.length <= 1) return this.connection;
    return summarizeMultiConnection(this.computerStates, this.language);
  }

  get scopes(): string[] { return this.device?.scopes ?? []; }
  get paired() { return Boolean(this.token || this.nativeCredentials); }
  get hasRelay() { return Boolean(this.relayUrl && this.relayRoom); }
  get activeComputer(): SavedComputer | null {
    return this.savedComputers.find((item) => item.id === this.activeComputerId)
      ?? (this.deviceId ? this.savedComputers.find((item) => item.deviceId === this.deviceId) ?? null : null);
  }

  /** One computer for a screen about its things: the chosen one, or the main one when it is no longer watched. */
  computerView(chosen: string | null): { id: string | null; status: ComputerRuntimeState["status"]; scopes: string[]; features: string[] | null } {
    const id = chosen && this.monitoredComputerIds.includes(chosen) ? chosen : this.activeComputerId;
    const state = this.computerStates.find((item) => item.id === id);
    const snapshot = id && id !== this.activeComputerId ? this.computerSnapshots[id] : this.snapshot;
    return {
      id,
      status: state?.status ?? (this.connection.state === "idle" ? "connecting" : this.connection.state),
      scopes: state?.scopes ?? this.scopes,
      features: snapshot?.features ?? null,
    };
  }

  isComputerMonitored(id: string): boolean {
    return this.monitoredComputerIds.includes(id);
  }

  /** False until the computer says what this phone may do; until then nothing may be called turned off. */
  permissionsKnown(session: HubSession | MobileSession): boolean {
    const cid = (session as Partial<MobileSession>).computerId;
    return Boolean((cid && this.computerDevices[cid]) || this.device);
  }

  scopesForSession(session: HubSession | MobileSession): string[] {
    const cid = (session as Partial<MobileSession>).computerId;
    if (cid && this.computerDevices[cid]?.scopes) {
      return this.computerDevices[cid].scopes;
    }
    return this.scopes;
  }

  resolveSessionTarget(sessionOrId: string | HubSession | MobileSession): SessionRouteTarget {
    if (typeof sessionOrId !== "string") {
      const mobile = sessionOrId as Partial<MobileSession>;
      if (mobile.computerId && mobile.rawSessionId) {
        return { computerId: mobile.computerId, rawSessionId: mobile.rawSessionId };
      }
      const mapped = this.mergedSessions.routing.get(sessionOrId.id);
      if (mapped) return mapped;
      return { computerId: this.activeComputerId || "__primary__", rawSessionId: sessionOrId.id };
    }
    const mapped = this.mergedSessions.routing.get(sessionOrId);
    if (mapped) return mapped;
    return { computerId: this.activeComputerId || "__primary__", rawSessionId: sessionOrId };
  }
  get platform() { return nativePlatform(); }
  get nativeBackground() { return nativePlatform() === "android" && Boolean(realtimePlugin()); }
  get showInstallPrompt() {
    return Boolean(this.pairingCode) && /Android/i.test(navigator.userAgent) && !isNativeShell() && !this.installPromptDismissed;
  }
  get canScan() { return nativePlatform() === "android" || (this.onIphone && Boolean(navigator.mediaDevices?.getUserMedia)); }
  /** Safari on an iPhone, where the app should go to the Home Screen before it is paired. */
  get showHomeScreenGuide() { return this.onIphone && window.isSecureContext && !this.homeScreenApp && !this.homeScreenGuideDismissed; }

  /** The look in use: the computer's while the phone follows it, or the phone's own. */
  get look(): Preferences {
    return ((this.appearance.followDesktop ? this.desktopAppearance : null) as unknown as Preferences | null) ?? this.appearancePreferences;
  }
  get dark(): boolean {
    return this.look.darkMode ?? this.systemDark;
  }

  /** The phone's look as the desktop's Preferences, so the shared appearance settings can edit it. */
  get appearancePreferences(): Preferences {
    const look = this.appearance;
    return {
      language: this.language,
      appearanceTheme: look.theme,
      accentColor: look.accentColor || undefined,
      accentOpacity: look.accentOpacity,
      darkMode: look.mode === "system" ? undefined : look.mode === "dark",
      darkBase: look.darkBase,
      lightBase: look.lightBase,
      customDarkSurfaces: look.customDarkSurfaces,
      customLightSurfaces: look.customLightSurfaces,
      backdrop: normalizeBackdrop(look.backdrop),
      mascot: look.mascot ?? this.desktopAppearance?.mascot,
      uiFont: look.uiFont || "default",
      codeFont: look.codeFont || "default",
    } as unknown as Preferences;
  }

  /** A change made in the shared appearance settings, kept as the phone's own look. */
  patchAppearancePreferences(patch: Partial<Preferences>) {
    const next: Partial<MobileAppearance> = {};
    if ("appearanceTheme" in patch) next.theme = patch.appearanceTheme as MobileAppearance["theme"];
    if ("accentColor" in patch) next.accentColor = patch.accentColor ?? "";
    if ("accentOpacity" in patch) next.accentOpacity = patch.accentOpacity ?? 100;
    if ("darkMode" in patch) next.mode = patch.darkMode === undefined ? "system" : patch.darkMode ? "dark" : "light";
    if ("darkBase" in patch) next.darkBase = patch.darkBase;
    if ("lightBase" in patch) next.lightBase = patch.lightBase;
    if ("customDarkSurfaces" in patch) next.customDarkSurfaces = patch.customDarkSurfaces;
    if ("customLightSurfaces" in patch) next.customLightSurfaces = patch.customLightSurfaces;
    if ("backdrop" in patch) next.backdrop = patch.backdrop;
    if ("mascot" in patch) next.mascot = patch.mascot;
    if ("uiFont" in patch) next.uiFont = patch.uiFont ?? "";
    if ("codeFont" in patch) next.codeFont = patch.codeFont ?? "";
    this.setAppearance(next);
  }

  setAppearance(patch: Partial<MobileAppearance>) {
    this.appearance = { ...this.appearance, ...patch };
    write(keys.appearance, JSON.stringify(this.appearance));
    if (patch.followDesktop) void this.loadDesktopAppearance(true);
  }

  /** The computer's look, asked again at most every half minute while the phone follows it. */
  async loadDesktopAppearance(force = false) {
    if (!this.appearance.followDesktop || !this.paired) return;
    if (!force && Date.now() - this.desktopAppearanceAt < 30_000) return;
    this.desktopAppearanceAt = Date.now();
    try {
      this.desktopAppearance = (await this.command({ type: "get_desktop_appearance" }, { refresh: false })).data as DesktopAppearance;
      write(keys.desktopAppearance, JSON.stringify(this.desktopAppearance));
    } catch {
      // Older desktops do not know the command; the phone keeps its own look.
    }
  }

  /** Syncs the desktop's composer triggers (`@`, `#`, `/`) and context compaction thresholds. */
  async loadDesktopComposerSettings(force = false) {
    if (!this.paired) return;
    if (!force && Date.now() - this.desktopComposerAt < 30_000) return;
    this.desktopComposerAt = Date.now();
    try {
      const data = (await this.command({ type: "get_desktop_composer_settings" }, { refresh: false })).data as {
        composerTriggers?: Partial<ComposerTriggers>;
        contextCompaction?: Partial<ContextCompactionSettings>;
      } | undefined;
      if (data?.composerTriggers) {
        this.desktopComposerTriggers = normalizeComposerTriggers(data.composerTriggers);
      }
      if (data?.contextCompaction) {
        this.desktopContextCompaction = normalizeContextCompaction(data.contextCompaction);
      }
    } catch {
      // Older desktops keep default triggers and compaction settings.
    }
  }

  async updateContextCompaction(patch: Partial<ContextCompactionSettings>) {
    const previous = this.desktopContextCompaction;
    const next = normalizeContextCompaction({ ...previous, ...patch });
    this.desktopContextCompaction = next;
    try {
      const response = await this.command({ type: "update_context_compaction", settings: next }, { refresh: false });
      if (response.data) {
        this.desktopContextCompaction = normalizeContextCompaction(response.data as Partial<ContextCompactionSettings>);
      }
      return true;
    } catch (error) {
      this.desktopContextCompaction = previous;
      this.showBanner((error as Error).message || this.tr("Could not save compaction settings.", "Não foi possível salvar a compactação."), "error");
      return false;
    }
  }

  // ---------------------------------------------------------------- mobile agent list pinning & custom order

  private agentListPrefsStorageKey() {
    const scope = this.activeComputerId || this.desktopId || this.relayRoom || this.apiBase || "default";
    return `${keys.agentListPrefs}:${scope}`;
  }

  private reloadAgentListPrefs() {
    const key = this.agentListPrefsStorageKey();
    if (key === this.loadedAgentPrefsKey) return;
    this.loadedAgentPrefsKey = key;
    try {
      const raw = read(key);
      this.agentListPrefs = raw ? normalizeAgentListPrefs(JSON.parse(raw)) : emptyAgentListPrefs;
    } catch {
      this.agentListPrefs = emptyAgentListPrefs;
    }
  }

  private persistAgentListPrefs(next: AgentListPrefs) {
    this.agentListPrefs = next;
    const key = this.agentListPrefsStorageKey();
    this.loadedAgentPrefsKey = key;
    write(key, JSON.stringify(next));
  }

  isSessionPinned(sessionId: string): boolean {
    return this.agentListPrefs.pinnedIds.includes(sessionId);
  }

  togglePinSession(sessionId: string): boolean {
    this.reloadAgentListPrefs();
    const { prefs, pinned } = togglePinnedSession(
      this.agentListPrefs,
      sessionId,
      this.orderedSessions.map((session) => session.id),
    );
    this.persistAgentListPrefs(prefs);
    return pinned;
  }

  reorderSession(fromId: string, toId: string) {
    this.reloadAgentListPrefs();
    const next = reorderSessionInList(
      this.agentListPrefs,
      this.orderedSessions.map((session) => session.id),
      fromId,
      toId,
    );
    if (next !== this.agentListPrefs) {
      this.persistAgentListPrefs(next);
    }
  }

  setLanguage(language: Language) {
    this.language = language;
    write(keys.language, language);
  }

  showBanner(message: string, kind: Banner["kind"] = "info", source = "general") {
    clearTimeout(this.bannerTimer);
    this.banner = { message: String(message || this.tr("Something went wrong.", "Algo deu errado.")), kind, source };
    this.bannerTimer = setTimeout(() => { if (this.banner?.source === source) this.banner = null; }, kind === "error" ? 7000 : 4500);
  }

  hideBanner(source?: string) {
    if (source && this.banner?.source !== source) return;
    clearTimeout(this.bannerTimer);
    this.banner = null;
  }

  // ---------------------------------------------------------------- transport

  private connectedLabel() {
    return this.transport === "relay"
      ? this.tr("Connected (Relay)", "Conectado (Relay)")
      : this.tr("Connected", "Conectado");
  }

  private connectingLabel(reconnecting = false) {
    const viaRelay = this.transport === "relay" || (this.hasRelay && (!this.apiBase.startsWith("http://") || this.skipsLocalNetwork()));
    if (reconnecting) {
      return viaRelay
        ? this.tr("Reconnecting (Relay)…", "Reconectando (Relay)…")
        : this.tr("Reconnecting…", "Reconectando…");
    }
    return viaRelay
      ? this.tr("Connecting (Relay)…", "Conectando (Relay)…")
      : this.tr("Connecting…", "Conectando…");
  }

  private getOrCreateRelaySeed(): Uint8Array {
    const stored = read(keys.relaySeed);
    if (stored) {
      try {
        const bytes = decodeBytes(stored);
        if (bytes.byteLength === 32) return bytes;
      } catch { /* regenerate below */ }
    }
    const seed = generateEd25519Seed();
    write(keys.relaySeed, encodeBytes(seed));
    return seed;
  }

  private async getRelayPublicKeyB64(): Promise<string> {
    const seed = this.getOrCreateRelaySeed();
    return encodeBytes(await ed25519PublicKey(seed));
  }

  private setRelayConfig(relayUrl: string | null | undefined, relayRoom: string | null | undefined) {
    const cleanUrl = String(relayUrl || "").trim().replace(/\/+$/, "");
    const cleanRoom = String(relayRoom || "").trim();
    if (cleanUrl && cleanRoom && isAllowedRelayUrl(cleanUrl)) {
      this.relayUrl = cleanUrl;
      this.relayRoom = cleanRoom;
      write(keys.relayUrl, cleanUrl);
      write(keys.relayRoom, cleanRoom);
    }
  }

  private clearRelayConfig() {
    this.relayUrl = "";
    this.relayRoom = "";
    write(keys.relayUrl, null);
    write(keys.relayRoom, null);
  }

  private closeWebRelay() {
    const current = this.webRelay;
    this.webRelay = null;
    this.webRelayConnecting = null;
    if (current) {
      current.close();
      if (!realtimePlugin()) this.realtimeConnected = false;
    }
  }

  private async ensureWebRelay(): Promise<MobileRelayClient> {
    if (this.webRelay?.connected) return this.webRelay;
    if (this.webRelayConnecting) return this.webRelayConnecting;
    if (!this.hasRelay || !this.token || !this.deviceId) {
      throw new Error(this.tr("Relay is not configured for this device.", "O Relay não está configurado para este aparelho."));
    }
    const promise = (async () => {
      this.transportKey ||= keyFromSecret(this.token!);
      const key = await this.transportKey;
      const client = new MobileRelayClient(
        this.relayUrl,
        this.relayRoom,
        this.getOrCreateRelaySeed(),
        this.deviceId!,
        key,
      );
      await client.connect();
      this.webRelay = client;
      this.transport = "relay";
      await client.startStream({
        onSnapshot: (snapshot, sequence) => {
          this.realtimeConnected = true;
          this.transport = "relay";
          this.applyRealtimeSnapshot(snapshot, sequence, false);
        },
        onUpdate: (snapshot, events) => {
          this.realtimeConnected = true;
          this.transport = "relay";
          this.announceEvents(events, this.activeComputerId);
          this.notifyUsageResetEvents(events);
          for (const event of events) this.lastSequence = Math.max(this.lastSequence, Number(event.sequence || 0));
          this.applyRealtimeSnapshot(snapshot, undefined, false);
        },
        onStreamError: (code, message) => {
          if (isPermanentAuthError(401, code)) {
            void this.markCurrentComputerRevoked(message);
          } else {
            this.showBanner(message || this.tr("Relay stream error.", "Erro no canal do Relay."), "error", "connection");
          }
        },
        onClose: () => {
          if (this.webRelay === client) {
            this.webRelay = null;
            this.realtimeConnected = false;
            if (this.paired) {
              this.connection = { state: "connecting", label: this.connectingLabel(true) };
              clearTimeout(this.pollTimer);
              this.pollTimer = setTimeout(() => void this.poll(), 1_500);
            }
          }
        },
        onNodePresence: (online) => {
          if (!online) {
            this.connection = { state: "offline", label: this.tr("Computer offline", "Computador offline") };
          } else if (this.webRelay === client) {
            this.connection = { state: "connecting", label: this.connectingLabel(true) };
          }
        },
      });
      this.realtimeConnected = true;
      return client;
    })().finally(() => {
      this.webRelayConnecting = null;
    });
    this.webRelayConnecting = promise;
    return promise;
  }

  private async syncRelayRegistration() {
    if (this.relaySyncInFlight || this.nativeCredentials || !this.paired || !this.apiBase) return;
    const minInterval = this.hasRelay ? 300_000 : 30_000;
    if (Date.now() - this.lastRelaySyncAt < minInterval) return;
    this.relaySyncInFlight = true;
    try {
      const publicKey = await this.getRelayPublicKeyB64();
      const response = await this.secureApi("/api/v1/relay/register", "POST", { publicKey }, 4_000);
      this.lastRelaySyncAt = Date.now();
      if (response?.enabled && response.relayUrl && response.room) {
        this.setRelayConfig(response.relayUrl, response.room);
      } else if (response && response.enabled === false) {
        this.clearRelayConfig();
      }
    } catch {
      // Retry on a subsequent LAN refresh.
    } finally {
      this.relaySyncInFlight = false;
    }
  }

  private async maybeReturnToLan() {
    if (this.onIphone || this.lanProbeInFlight || this.nativeCredentials || !this.paired || !this.webRelay?.connected) return;
    if (!this.apiBase.startsWith("http://")) return;
    this.lanProbeInFlight = true;
    try {
      const response = await this.localFetch(`${this.apiBase}/api/v1/health`, { method: "GET", cache: "no-store" }, 1_500);
      if (response.ok && this.webRelay?.connected) {
        this.closeWebRelay();
        await this.refresh();
      }
    } catch {
      // Still outside the local network; stay on Relay.
    } finally {
      this.lanProbeInFlight = false;
    }
  }

  private localFetch(url: string, options: RequestInit, timeoutMs?: number) {
    if (!timeoutMs) return fetch(url, { ...options, targetAddressSpace: "local" } as RequestInit);
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), timeoutMs);
    return fetch(url, { ...options, signal: controller.signal, targetAddressSpace: "local" } as RequestInit)
      .finally(() => clearTimeout(timer));
  }

  /** On mobile data the computer is out of reach, and Safari never lets the web app talk to an address on the Wi-Fi. */
  private skipsLocalNetwork() {
    if (this.onIphone) return true;
    const connection = (navigator as Navigator & { connection?: { type?: string } }).connection;
    return connection?.type === "cellular";
  }

  private async securePair(body: { code: string | null; deviceName: string }, timeoutMs?: number) {
    const key = await keyFromSecret(this.pairingCode || body.code || "");
    const relayPublicKey = await this.getRelayPublicKeyB64();
    const envelope = await encryptPayload(
      key,
      { deviceName: body.deviceName, timestamp: Date.now(), relayPublicKey },
      "lume-pair-request-v1",
    );
    const response = await this.localFetch(`${this.apiBase}/api/v1/pair-secure`, {
      method: "POST", cache: "no-store", headers: { "Content-Type": "application/json" }, body: JSON.stringify(envelope),
    }, timeoutMs);
    const payload = await response.json().catch(() => ({}));
    if (!response.ok) {
      const err = new Error(payload.error?.message || `Lume returned ${response.status}`) as Error & { status?: number };
      err.status = response.status;
      throw err;
    }
    return decryptPayload<any>(key, payload as Envelope, "lume-pair-response-v1");
  }

  private async pairViaRelay(body: { code: string | null; deviceName: string }) {
    return pairOverRelay({
      relayUrl: this.relayUrl,
      room: this.relayRoom,
      seed: this.getOrCreateRelaySeed(),
      code: this.pairingCode || body.code || "",
      deviceName: body.deviceName,
    });
  }

  private async secureApi(path: string, method: string, body: unknown, timeoutMs?: number) {
    if (!this.token || !this.deviceId) {
      await this.switchComputer();
      throw new Error(this.tr("Choose a saved computer or pair this phone with Lume.", "Escolha um computador salvo ou pareie este celular com o Lume."));
    }
    this.transportKey ||= keyFromSecret(this.token);
    const key = await this.transportKey;
    const requestNonce = encodeBytes(randomBytes(16));
    const envelope = await encryptPayload(key, { method, path, body, timestamp: Date.now(), requestNonce }, "lume-secure-request-v1");
    const response = await this.localFetch(`${this.apiBase}/api/v1/secure`, {
      method: "POST", cache: "no-store", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ deviceId: this.deviceId, ...envelope }),
    }, timeoutMs);
    const outer = await response.json().catch(() => ({}));
    if (!response.ok) {
      if (isPermanentAuthError(response.status, outer.error?.code)) {
        await this.markCurrentComputerRevoked(outer.error?.message);
      }
      const err = new Error(outer.error?.message || `Lume returned ${response.status}`) as Error & { status?: number };
      err.status = response.status;
      throw err;
    }
    const secure = await decryptPayload<{ status: number; body: any }>(key, outer as Envelope, `lume-secure-response-v1:${requestNonce}`);
    if (secure.status < 200 || secure.status >= 300) {
      if (isPermanentAuthError(secure.status, secure.body?.error?.code)) {
        await this.markCurrentComputerRevoked(secure.body?.error?.message);
      }
      const err = new Error(secure.body?.error?.message || `Lume returned ${secure.status}`) as Error & { status?: number };
      err.status = secure.status;
      throw err;
    }
    this.transport = "lan";
    return secure.body;
  }

  private async relayApi(path: string, method: string, body: unknown) {
    try {
      const relay = await this.ensureWebRelay();
      const result = await relay.request(path, method, body);
      this.transport = "relay";
      return result;
    } catch (error) {
      if (error instanceof RelayHttpError && error.status === 401) {
        if (!error.fromRelay && isPermanentAuthError(error.status, error.code)) {
          await this.markCurrentComputerRevoked(error.message);
        } else {
          this.closeWebRelay();
        }
      }
      throw error;
    }
  }

  async api(path: string, method = "GET", body: unknown = null): Promise<any> {
    const realtime = this.nativeCredentials ? realtimePlugin() : null;
    if (realtime && path !== "/api/v1/pair") return realtime.request({ method, path, body: body ?? {} });
    if (path === "/api/v1/pair") {
      const pairBody = body as { code: string | null; deviceName: string };
      if (this.hasRelay) {
        if (this.apiBase.startsWith("http://") && !this.skipsLocalNetwork()) {
          try {
            return await this.securePair(pairBody, 2_000);
          } catch (error) {
            if (typeof (error as { status?: number })?.status !== "number") {
              this.pairMessage = this.tr("Local network unavailable — connecting via Relay…", "Rede local indisponível — conectando via Relay…");
              return await this.pairViaRelay(pairBody);
            }
            throw error;
          }
        }
        this.pairMessage = this.tr("Connecting via Relay…", "Conectando via Relay…");
        return await this.pairViaRelay(pairBody);
      }
      if (this.apiBase.startsWith("http://")) {
        return await this.securePair(pairBody);
      }
    }
    if (this.webRelay?.connected) {
      return this.relayApi(path, method, body);
    }
    if (this.hasRelay && (this.skipsLocalNetwork() || !this.apiBase.startsWith("http://"))) {
      return this.relayApi(path, method, body);
    }
    if (this.apiBase.startsWith("http://")) {
      try {
        return await this.secureApi(path, method, body, this.hasRelay ? 3_500 : undefined);
      } catch (error) {
        if (this.hasRelay && this.isNetworkFailure(error)) {
          return await this.relayApi(path, method, body);
        }
        throw error;
      }
    }
    const headers: Record<string, string> = { "Content-Type": "application/json" };
    if (this.token) headers.Authorization = `Bearer ${this.token}`;
    const response = await fetch(`${this.apiBase}${path}`, { method, headers, cache: "no-store", body: body === null ? undefined : JSON.stringify(body) });
    const payload = await response.json().catch(() => ({}));
    if (!response.ok) {
      if (path !== "/api/v1/pair" && isPermanentAuthError(response.status, payload.error?.code)) {
        await this.markCurrentComputerRevoked(payload.error?.message);
      }
      throw new Error(payload.error?.message || `Lume returned ${response.status}`);
    }
    return payload;
  }

  private isNetworkFailure(error: unknown) {
    return isTransportNetworkError(error);
  }

  async command(
    command: CommandInput,
    { refresh = true, computerId = null }: { refresh?: boolean; computerId?: string | null } = {},
  ): Promise<HubCommandResponse> {
    const targetComputerId = computerId && computerId !== "__primary__" ? computerId : this.activeComputerId;
    const isSecondary = Boolean(targetComputerId && this.activeComputerId && targetComputerId !== this.activeComputerId);
    const request = { requestId: crypto.randomUUID?.() || `${Date.now()}-${Math.random()}`, ...command };
    const realtime = realtimePlugin();
    let response: HubCommandResponse;
    if (realtime && this.nativeCredentials) {
      response = await realtime.sendCommand({ command: request, computerId: targetComputerId ?? undefined });
    } else if (isSecondary && targetComputerId) {
      response = await this.webPeerApi(targetComputerId, "/api/v1/commands", "POST", request);
    } else {
      response = await this.api("/api/v1/commands", "POST", request);
    }
    if (!response.ok) throw new Error(response.error?.message || this.tr("The command failed", "O comando falhou"));
    // A live stream brings the result by itself; asking for the whole snapshot would only delay it.
    if (refresh && !this.isLive(isSecondary ? targetComputerId : null)) {
      if (isSecondary && targetComputerId) await this.refreshComputer(targetComputerId);
      else await this.refresh();
    }
    return response;
  }

  /** True while the computer's stream is open (the main one's without an id), so its changes arrive on their own. */
  private isLive(secondaryId: string | null): boolean {
    if (!secondaryId) return this.realtimeConnected;
    if (realtimePlugin() && this.nativeCredentials) return this.computerStatuses[secondaryId]?.status === "online";
    return Boolean(this.extraWebPeers.get(secondaryId)?.relay?.connected);
  }

  // ---------------------------------------------------------------- lifecycle

  async start() {
    window.addEventListener("beforeinstallprompt", (event) => event.preventDefault());
    document.addEventListener("visibilitychange", () => this.onVisible());
    window.addEventListener("online", () => { void this.maybeReturnToLan(); });
    this.registerServiceWorker();
    if (this.token && !this.deviceId) {
      write(keys.token, null);
      this.token = null;
      this.transportKey = undefined;
    }
    if (this.pairingCode && this.hasConsumedPairingCode(this.pairingCode)) {
      this.pairingCode = null;
      history.replaceState({}, "", new URL("./", location.href).pathname);
    }
    try {
      await this.loadSavedComputers();
      const restoredNative = await this.restoreNativeCredentials();
      if (!restoredNative) this.restoreActiveWebComputer();
      const handled = await this.initializeDeepLinks();
      void this.initializeUpdates();
      if (handled) return;
      if (this.paired && this.autoConnect) await this.showDashboard();
      else this.showEntry();
    } catch (error) {
      this.phase = "failed";
      this.connection = { state: "offline", label: this.tr("Setup needed", "Configuração necessária") };
      this.showBanner((error as Error)?.message || this.tr("Lume Mobile could not finish starting. Scan the pairing QR code again.", "O Lume Mobile não terminou de abrir. Escaneie o QR de pareamento de novo."), "error", "connection");
    }
  }

  private showEntry() {
    clearTimeout(this.pollTimer);
    this.connectingComputerId = null;
    this.phase = this.pairingCode ? "pair" : "empty";
    this.connection = { state: "idle", label: this.tr("Not paired", "Não pareado") };
  }

  private consumedPairingCodes(): string[] {
    try {
      const parsed = JSON.parse(read(keys.consumedCodes) || "[]");
      return Array.isArray(parsed) ? parsed.filter((item): item is string => typeof item === "string") : [];
    } catch {
      return [];
    }
  }

  private hasConsumedPairingCode(code: string | null | undefined): boolean {
    const clean = String(code || "").trim();
    return Boolean(clean) && this.consumedPairingCodes().includes(clean);
  }

  private markPairingCodeConsumed(code: string | null | undefined) {
    const clean = String(code || "").trim();
    if (!clean) return;
    const next = [clean, ...this.consumedPairingCodes().filter((item) => item !== clean)].slice(0, 24);
    write(keys.consumedCodes, JSON.stringify(next));
  }

  private readWebSavedComputers(): SavedComputer[] {
    try {
      const parsed = JSON.parse(read(keys.savedComputers) || "[]");
      if (!Array.isArray(parsed)) return [];
      return parsed.filter((item): item is SavedComputer => Boolean(item && typeof item === "object" && item.id && item.deviceId));
    } catch {
      return [];
    }
  }

  private persistWebSavedComputers(list: SavedComputer[]) {
    write(keys.savedComputers, JSON.stringify(list));
  }

  private readWebMonitoredIds(): string[] {
    try {
      const parsed = JSON.parse(read(keys.monitoredComputers) || "[]");
      return Array.isArray(parsed) ? parsed.filter((item): item is string => typeof item === "string") : [];
    } catch {
      return [];
    }
  }

  private persistWebMonitoredIds(ids: string[]) {
    write(keys.monitoredComputers, JSON.stringify(ids));
  }

  async loadSavedComputers() {
    const realtime = realtimePlugin();
    if (realtime?.listSavedConnections) {
      try {
        const stored = await realtime.listSavedConnections();
        if (typeof stored.autoConnect === "boolean") {
          this.autoConnect = stored.autoConnect;
          write(keys.autoConnect, stored.autoConnect ? "on" : "off");
        }
        if (stored.activeId !== undefined) {
          this.activeComputerId = stored.activeId || null;
          write(keys.activeComputer, this.activeComputerId);
        }
        this.savedComputers = (stored.connections || []).map((item) => ({
          id: item.id,
          name: defaultComputerName({ desktopName: item.name, gateway: item.gateway, relayRoom: item.relayRoom, language: this.language }),
          deviceName: item.deviceName ?? null,
          gateway: item.gateway || "",
          desktopId: item.desktopId ?? null,
          deviceId: item.deviceId,
          relayUrl: item.relayUrl ?? null,
          relayRoom: item.relayRoom ?? null,
          lastConnectedAt: Number(item.lastConnectedAt || 0),
          revoked: Boolean(item.revoked),
          nativeStored: true,
        }));
        this.monitoredComputerIds = normalizeMonitoredIds(
          stored.monitoredIds ?? [],
          this.savedComputers,
          this.activeComputerId,
        );
        return;
      } catch {
        // Fall through to local metadata if native bridge isn't ready yet.
      }
    }
    let list = this.readWebSavedComputers();
    if (!list.length && this.token && this.deviceId) {
      const migratedId = computeComputerId({
        desktopId: this.desktopId,
        relayRoom: this.relayRoom || null,
        gateway: this.apiBase,
        deviceId: this.deviceId,
      });
      list = upsertSavedComputer([], {
        id: migratedId,
        name: defaultComputerName({ desktopName: this.desktopName, gateway: this.apiBase, relayRoom: this.relayRoom || null, language: this.language }),
        deviceName: this.deviceName,
        gateway: this.apiBase || "",
        desktopId: this.desktopId,
        deviceId: this.deviceId,
        relayUrl: this.relayUrl || null,
        relayRoom: this.relayRoom || null,
        token: this.token,
        relaySeed: read(keys.relaySeed),
        lastConnectedAt: Date.now(),
        revoked: false,
      });
      this.persistWebSavedComputers(list);
      this.activeComputerId = migratedId;
      write(keys.activeComputer, migratedId);
    }
    this.savedComputers = list;
    this.monitoredComputerIds = normalizeMonitoredIds(
      this.readWebMonitoredIds(),
      this.savedComputers,
      this.activeComputerId,
    );
  }

  private restoreActiveWebComputer() {
    if (realtimePlugin() || this.token) return false;
    const active = this.activeComputerId
      ? this.savedComputers.find((item) => item.id === this.activeComputerId && !item.revoked && item.token)
      : null;
    if (!active) return false;
    this.token = active.token ?? null;
    this.deviceId = active.deviceId;
    this.desktopId = active.desktopId || null;
    this.desktopName = active.name || null;
    this.apiBase = active.gateway || "";
    this.transportKey = undefined;
    if (active.relayUrl && active.relayRoom) this.setRelayConfig(active.relayUrl, active.relayRoom);
    else this.clearRelayConfig();
    if (active.relaySeed) write(keys.relaySeed, active.relaySeed);
    return true;
  }

  private saveCurrentComputerLocally(input: {
    desktopName?: string | null;
    deviceName?: string | null;
    nativeStored?: boolean;
  } = {}) {
    if (!this.deviceId) return null;
    const id = computeComputerId({
      desktopId: this.desktopId,
      relayRoom: this.relayRoom || null,
      gateway: this.apiBase,
      deviceId: this.deviceId,
    });
    const resolvedName = defaultComputerName({
      desktopName: input.desktopName ?? this.desktopName,
      gateway: this.apiBase,
      relayRoom: this.relayRoom || null,
      language: this.language,
    });
    const entry: SavedComputer = {
      id,
      name: resolvedName,
      deviceName: input.deviceName ?? this.device?.name ?? this.deviceName,
      gateway: this.apiBase || "",
      desktopId: this.desktopId,
      deviceId: this.deviceId,
      relayUrl: this.relayUrl || null,
      relayRoom: this.relayRoom || null,
      lastConnectedAt: Date.now(),
      revoked: false,
      nativeStored: Boolean(input.nativeStored),
      token: input.nativeStored ? undefined : this.token,
      relaySeed: input.nativeStored ? undefined : read(keys.relaySeed),
    };
    this.savedComputers = upsertSavedComputer(this.savedComputers, entry);
    this.activeComputerId = this.savedComputers[0]?.id ?? id;
    write(keys.activeComputer, this.activeComputerId);
    if (!input.nativeStored) this.persistWebSavedComputers(this.savedComputers);
    return this.activeComputerId;
  }

  private async syncActiveComputerMetadata(device: Device) {
    if (device.desktopId) {
      this.desktopId = device.desktopId;
      write(keys.desktop, device.desktopId);
    }
    if (device.desktopName) {
      this.desktopName = device.desktopName;
    }
    const realtime = realtimePlugin();
    if (realtime?.updateConnectionMetadata && this.deviceId) {
      await realtime.updateConnectionMetadata({
        deviceId: this.deviceId,
        desktopName: device.desktopName ?? null,
        desktopId: device.desktopId ?? null,
        deviceName: device.name ?? null,
      }).catch(() => undefined);
      await this.loadSavedComputers();
      return;
    }
    if (this.deviceId && !realtime) {
      this.saveCurrentComputerLocally({
        desktopName: device.desktopName ?? this.desktopName,
        deviceName: device.name,
        nativeStored: false,
      });
    }
  }

  private clearActiveSessionMemory() {
    clearTimeout(this.pollTimer);
    this.closeWebRelay();
    this.closeAllExtraWebPeers();
    for (const key of [keys.token, keys.device, keys.desktop, keys.relayUrl, keys.relayRoom, keys.relaySeed, keys.activeComputer]) {
      write(key, null);
    }
    this.token = null;
    this.deviceId = null;
    this.desktopId = null;
    this.desktopName = null;
    this.activeComputerId = null;
    this.monitoredComputerIds = [];
    this.computerSnapshots = {};
    this.nativeSnapshots.clear();
    this.computerDevices = {};
    this.computerStatuses = {};
    this.relayUrl = "";
    this.relayRoom = "";
    this.transport = null;
    this.lastRelaySyncAt = 0;
    this.relaySyncInFlight = false;
    this.nativeCredentials = false;
    this.realtimeConnected = false;
    this.realtimeConnecting = false;
    this.initialLoading = false;
    this.usageEventsSeeded = false;
    this.seenUsageResets.clear();
    this.transportKey = undefined;
    this.device = null;
    this.snapshot = null;
    this.cached = false;
  }

  private async markCurrentComputerRevoked(message?: string) {
    const revokedDeviceId = this.deviceId;
    const revokedId = this.activeComputerId;
    this.clearActiveSessionMemory();
    const realtime = realtimePlugin();
    if (realtime?.listSavedConnections) {
      await this.loadSavedComputers();
    } else if (revokedDeviceId || revokedId) {
      this.savedComputers = this.savedComputers.map((item) =>
        item.id === revokedId || (revokedDeviceId && item.deviceId === revokedDeviceId)
          ? { ...item, revoked: true }
          : item,
      );
      this.persistWebSavedComputers(this.savedComputers);
    }
    this.showEntry();
    this.showBanner(
      message || this.tr(
        "This phone was revoked on your computer. Scan a new QR code to pair again.",
        "Este celular foi revogado no computador. Escaneie um novo QR Code para parear novamente.",
      ),
      "error",
      "connection",
    );
  }

  /** Leaves the active computer cleanly without erasing saved computers, so the user can pick one later. */
  async switchComputer() {
    const realtime = realtimePlugin();
    this.clearActiveSessionMemory();
    if (realtime?.disconnect) {
      await realtime.disconnect().catch(() => undefined);
    }
    await this.loadSavedComputers();
    this.pairMessage = "";
    this.hideBanner("connection");
    this.showEntry();
  }

  /** Connects to a previously paired computer with one tap — no QR code required. */
  async connectSavedComputer(id: string) {
    const target = this.savedComputers.find((item) => item.id === id);
    if (!target || this.connectingComputerId) return;
    this.connectingComputerId = id;
    this.pairMessage = "";
    this.hideBanner("connection");
    try {
      const realtime = realtimePlugin();
      this.apiBase = target.gateway || "";
      this.deviceId = target.deviceId;
      this.desktopId = target.desktopId || null;
      this.desktopName = target.name || null;
      this.activeComputerId = target.id;
      this.pairingCode = null;
      this.transportKey = undefined;
      if (target.relayUrl && target.relayRoom) this.setRelayConfig(target.relayUrl, target.relayRoom);
      else this.clearRelayConfig();
      write(keys.gateway, this.apiBase || null);
      write(keys.device, this.deviceId);
      if (this.desktopId) write(keys.desktop, this.desktopId);
      write(keys.activeComputer, target.id);

      if (realtime?.connectSaved && target.nativeStored) {
        this.token = null;
        this.nativeCredentials = true;
        await this.showDashboard({ savedId: target.id });
      } else {
        if (!target.token) {
          throw new Error(this.tr("This saved computer needs a new QR code scan.", "Este computador salvo precisa de um novo QR Code."));
        }
        this.token = target.token;
        this.nativeCredentials = false;
        write(keys.token, this.token);
        if (target.relaySeed) write(keys.relaySeed, target.relaySeed);
        this.savedComputers = upsertSavedComputer(this.savedComputers, { ...target, lastConnectedAt: Date.now(), revoked: false });
        this.persistWebSavedComputers(this.savedComputers);
        await this.showDashboard();
      }
    } catch (error) {
      this.showEntry();
      this.showBanner((error as Error)?.message || this.tr("Could not connect to this computer.", "Não foi possível conectar a este computador."), "error", "connection");
    } finally {
      this.connectingComputerId = null;
    }
  }

  /** Connects all non-revoked saved computers simultaneously (up to 6). */
  async connectAllSavedComputers() {
    const candidates = this.savedComputers.filter((item) => !item.revoked).slice(0, MAX_MONITORED_COMPUTERS);
    if (!candidates.length) return;
    const ids = candidates.map((item) => item.id);
    const primary = candidates[0];
    this.connectingComputerId = primary.id;
    this.pairMessage = "";
    this.hideBanner("connection");
    try {
      const realtime = realtimePlugin();
      this.apiBase = primary.gateway || "";
      this.deviceId = primary.deviceId;
      this.desktopId = primary.desktopId || null;
      this.desktopName = primary.name || null;
      this.activeComputerId = primary.id;
      this.monitoredComputerIds = ids;
      this.pairingCode = null;
      this.transportKey = undefined;
      if (primary.relayUrl && primary.relayRoom) this.setRelayConfig(primary.relayUrl, primary.relayRoom);
      else this.clearRelayConfig();
      write(keys.gateway, this.apiBase || null);
      write(keys.device, this.deviceId);
      if (this.desktopId) write(keys.desktop, this.desktopId);
      write(keys.activeComputer, primary.id);
      this.persistWebMonitoredIds(ids);

      if (realtime?.setMonitoredConnections && primary.nativeStored) {
        this.token = null;
        this.nativeCredentials = true;
        await realtime.setMonitoredConnections({ ids, activeId: primary.id });
        await this.showDashboard({ savedId: primary.id });
      } else {
        if (!primary.token) {
          throw new Error(this.tr("This saved computer needs a new QR code scan.", "Este computador salvo precisa de um novo QR Code."));
        }
        this.token = primary.token;
        this.nativeCredentials = false;
        write(keys.token, this.token);
        if (primary.relaySeed) write(keys.relaySeed, primary.relaySeed);
        await this.showDashboard();
      }
    } catch (error) {
      this.showEntry();
      this.showBanner((error as Error)?.message || this.tr("Could not connect to your computers.", "Não foi possível conectar aos computadores."), "error", "connection");
    } finally {
      this.connectingComputerId = null;
    }
  }

  /** Toggles a saved computer in or out of simultaneous live monitoring. */
  async toggleMonitoredComputer(id: string, forceEnabled?: boolean) {
    const target = this.savedComputers.find((item) => item.id === id);
    if (!target) return;
    const currentlyOn = this.monitoredComputerIds.includes(id);
    const nextEnabled = forceEnabled ?? !currentlyOn;
    if (nextEnabled === currentlyOn) return;
    if (nextEnabled && target.revoked) {
      this.showBanner(
        this.tr("This computer revoked this phone. Scan a new QR code to pair again.", "Este computador revogou este celular. Escaneie um novo QR Code."),
        "error",
      );
      return;
    }
    if (nextEnabled && this.monitoredComputerIds.length >= MAX_MONITORED_COMPUTERS) {
      this.showBanner(
        this.tr(`You can monitor up to ${MAX_MONITORED_COMPUTERS} computers at once.`, `Você pode monitorar até ${MAX_MONITORED_COMPUTERS} computadores ao mesmo tempo.`),
        "info",
      );
      return;
    }

    const nextIds = nextEnabled
      ? normalizeMonitoredIds([...this.monitoredComputerIds, id], this.savedComputers, this.activeComputerId)
      : this.monitoredComputerIds.filter((item) => item !== id);

    if (nextIds.length === 0) {
      await this.switchComputer();
      return;
    }

    const realtime = realtimePlugin();
    if (realtime?.setComputerMonitored && this.nativeCredentials) {
      try {
        const state = await realtime.setComputerMonitored({ id, enabled: nextEnabled });
        await this.loadSavedComputers();
        if (!nextEnabled) {
          this.dropComputerRuntime(id);
          if (id === this.activeComputerId && state.activeId) {
            await this.promotePrimaryComputer(state.activeId);
          }
        } else {
          this.computerStatuses = {
            ...this.computerStatuses,
            [id]: { status: "connecting", transport: null, label: this.tr("Connecting…", "Conectando…") },
          };
          void this.refreshComputer(id);
        }
        this.applyNativeMultiStatus(state);
      } catch (error) {
        this.showBanner((error as Error)?.message || this.tr("Could not update monitored computers.", "Não foi possível atualizar os computadores monitorados."), "error");
      }
      return;
    }

    // Web/PWA path
    this.monitoredComputerIds = nextIds;
    this.persistWebMonitoredIds(nextIds);
    if (!nextEnabled) {
      this.closeExtraWebPeer(id);
      this.dropComputerRuntime(id);
      if (id === this.activeComputerId && nextIds[0]) {
        await this.connectSavedComputer(nextIds[0]);
      }
    } else {
      this.syncExtraWebPeers();
    }
  }

  /** Lets the user pair an additional PC without erasing currently saved computers. */
  async startPairingAnotherComputer() {
    if (this.canScan) {
      await this.scanPairingCode();
      return;
    }
    await this.switchComputer();
  }

  private dropComputerRuntime(id: string) {
    const nextSnapshots = { ...this.computerSnapshots };
    delete nextSnapshots[id];
    this.computerSnapshots = nextSnapshots;
    this.nativeSnapshots.delete(id);
    const nextDevices = { ...this.computerDevices };
    delete nextDevices[id];
    this.computerDevices = nextDevices;
    const nextStatuses = { ...this.computerStatuses };
    delete nextStatuses[id];
    this.computerStatuses = nextStatuses;
  }

  private async promotePrimaryComputer(nextId: string) {
    const target = this.savedComputers.find((item) => item.id === nextId);
    if (!target) return;
    this.activeComputerId = target.id;
    this.apiBase = target.gateway || "";
    this.deviceId = target.deviceId;
    this.desktopId = target.desktopId || null;
    this.desktopName = target.name || null;
    if (target.relayUrl && target.relayRoom) this.setRelayConfig(target.relayUrl, target.relayRoom);
    else this.clearRelayConfig();
    write(keys.activeComputer, target.id);
    this.snapshot = this.computerSnapshots[target.id] ?? null;
    this.device = this.computerDevices[target.id] ?? null;
    await this.refresh({ silentConnecting: true });
  }

  private closeExtraWebPeer(id: string) {
    const peer = this.extraWebPeers.get(id);
    if (!peer) return;
    peer.closed = true;
    clearTimeout(peer.pollTimer);
    peer.relay?.close();
    this.extraWebPeers.delete(id);
  }

  private closeAllExtraWebPeers() {
    for (const id of [...this.extraWebPeers.keys()]) {
      this.closeExtraWebPeer(id);
    }
  }

  private syncExtraWebPeers() {
    if (this.nativeCredentials && realtimePlugin()) return;
    const secondaryIds = this.monitoredComputerIds.filter((id) => id !== this.activeComputerId);
    for (const existingId of [...this.extraWebPeers.keys()]) {
      if (!secondaryIds.includes(existingId)) {
        this.closeExtraWebPeer(existingId);
      }
    }
    for (const id of secondaryIds) {
      if (this.extraWebPeers.has(id)) continue;
      const computer = this.savedComputers.find((item) => item.id === id && !item.revoked && item.token);
      if (!computer) continue;
      const peer = {
        computer,
        relay: null as MobileRelayClient | null,
        relayConnecting: null as Promise<MobileRelayClient> | null,
        transportKey: undefined as Promise<CryptoKey> | undefined,
        lastSequence: 0,
        pollTimer: undefined as ReturnType<typeof setTimeout> | undefined,
        closed: false,
      };
      this.extraWebPeers.set(id, peer);
      this.computerStatuses = {
        ...this.computerStatuses,
        [id]: { status: "connecting", transport: null, label: this.tr("Connecting…", "Conectando…") },
      };
      void this.refreshComputer(id).then(() => this.pollExtraWebPeer(id));
    }
  }

  private async ensureExtraWebRelay(id: string): Promise<MobileRelayClient> {
    const peer = this.extraWebPeers.get(id);
    if (!peer || peer.closed) throw new Error("Computer is not monitored.");
    if (peer.relay?.connected) return peer.relay;
    if (peer.relayConnecting) return peer.relayConnecting;
    const { computer } = peer;
    if (!computer.relayUrl || !computer.relayRoom || !computer.token) {
      throw new Error("Relay is not configured for this computer.");
    }
    const promise = (async () => {
      peer.transportKey ||= keyFromSecret(computer.token!);
      const key = await peer.transportKey;
      const seedBytes = computer.relaySeed ? decodeBytes(computer.relaySeed) : this.getOrCreateRelaySeed();
      const relay = new MobileRelayClient(computer.relayUrl!, computer.relayRoom!, seedBytes, computer.deviceId, key);
      await relay.connect();
      if (peer.closed) {
        relay.close();
        throw new Error("Peer closed");
      }
      peer.relay = relay;
      await relay.startStream({
        onSnapshot: (snapshot, sequence) => {
          if (peer.closed) return;
          peer.lastSequence = Math.max(peer.lastSequence, Number(sequence || 0));
          this.applySecondarySnapshot(id, snapshot, "relay");
        },
        onUpdate: (snapshot, events) => {
          if (peer.closed) return;
          this.announceEvents(events, id);
          for (const event of events) peer.lastSequence = Math.max(peer.lastSequence, Number(event.sequence || 0));
          this.applySecondarySnapshot(id, snapshot, "relay");
        },
        onStreamError: (code, message) => {
          if (isPermanentAuthError(401, code)) {
            void this.handleSecondaryComputerRevoked(id, message);
          }
        },
        onClose: () => {
          if (peer.relay === relay) {
            peer.relay = null;
            if (!peer.closed) {
              this.computerStatuses = {
                ...this.computerStatuses,
                [id]: { status: "connecting", transport: "relay", label: this.tr("Reconnecting…", "Reconectando…") },
              };
            }
          }
        },
        onNodePresence: (online) => {
          if (peer.closed) return;
          this.computerStatuses = {
            ...this.computerStatuses,
            [id]: online
              ? { status: "connecting", transport: "relay", label: this.tr("Connecting (Relay)…", "Conectando (Relay)…") }
              : { status: "offline", transport: "relay", label: this.tr("Offline", "Offline") },
          };
        },
      });
      return relay;
    })().finally(() => {
      peer.relayConnecting = null;
    });
    peer.relayConnecting = promise;
    return promise;
  }

  private async webPeerApi(id: string, path: string, method = "GET", body: unknown = null): Promise<any> {
    const peer = this.extraWebPeers.get(id);
    if (!peer || peer.closed || !peer.computer.token) {
      throw new Error(this.tr("This computer is not connected.", "Este computador não está conectado."));
    }
    const { computer } = peer;
    const hasRelay = Boolean(computer.relayUrl && computer.relayRoom);
    const hasLan = computer.gateway.startsWith("http://");

    const viaRelay = async () => {
      const relay = await this.ensureExtraWebRelay(id);
      const result = await relay.request(path, method, body);
      this.computerStatuses = {
        ...this.computerStatuses,
        [id]: { status: "online", transport: "relay", label: this.tr("Connected (Relay)", "Conectado (Relay)") },
      };
      return result;
    };

    const viaLan = async (timeoutMs?: number) => {
      peer.transportKey ||= keyFromSecret(computer.token!);
      const key = await peer.transportKey;
      const requestNonce = encodeBytes(randomBytes(16));
      const envelope = await encryptPayload(key, { method, path, body, timestamp: Date.now(), requestNonce }, "lume-secure-request-v1");
      const response = await this.localFetch(`${computer.gateway}/api/v1/secure`, {
        method: "POST",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ deviceId: computer.deviceId, ...envelope }),
      }, timeoutMs);
      const outer = await response.json().catch(() => ({}));
      if (!response.ok) {
        if (isPermanentAuthError(response.status, outer.error?.code)) {
          await this.handleSecondaryComputerRevoked(id, outer.error?.message);
        }
        throw new Error(outer.error?.message || `Lume returned ${response.status}`);
      }
      const secure = await decryptPayload<{ status: number; body: any }>(key, outer as Envelope, `lume-secure-response-v1:${requestNonce}`);
      if (secure.status < 200 || secure.status >= 300) {
        if (isPermanentAuthError(secure.status, secure.body?.error?.code)) {
          await this.handleSecondaryComputerRevoked(id, secure.body?.error?.message);
        }
        throw new Error(secure.body?.error?.message || `Lume returned ${secure.status}`);
      }
      this.computerStatuses = {
        ...this.computerStatuses,
        [id]: { status: "online", transport: "lan", label: this.tr("Connected", "Conectado") },
      };
      return secure.body;
    };

    if (peer.relay?.connected) return viaRelay();
    if (hasRelay && (this.skipsLocalNetwork() || !hasLan)) return viaRelay();
    if (hasLan) {
      try {
        return await viaLan(hasRelay ? 3_500 : undefined);
      } catch (error) {
        if (hasRelay && this.isNetworkFailure(error)) return viaRelay();
        throw error;
      }
    }
    throw new Error(this.tr("No route to this computer.", "Sem rota para este computador."));
  }

  private async pollExtraWebPeer(id: string) {
    const peer = this.extraWebPeers.get(id);
    if (!peer || peer.closed) return;
    if (peer.relay?.connected) {
      peer.pollTimer = setTimeout(() => void this.pollExtraWebPeer(id), 10_000);
      return;
    }
    try {
      const payload = await this.webPeerApi(id, `/api/v1/events?since=${peer.lastSequence}`);
      const events: HubEventEnvelope[] = payload.events || [];
      if (events.length) {
        this.announceEvents(events, id);
        peer.lastSequence = Math.max(peer.lastSequence, ...events.map((event) => event.sequence || 0));
        await this.refreshComputer(id);
      }
    } catch {
      this.computerStatuses = {
        ...this.computerStatuses,
        [id]: { status: "offline", transport: null, label: this.tr("Offline", "Offline") },
      };
    } finally {
      if (!peer.closed) {
        peer.pollTimer = setTimeout(() => void this.pollExtraWebPeer(id), 2_200);
      }
    }
  }

  private applySecondarySnapshot(computerId: string, snapshot: HubSnapshot, transport: "lan" | "relay" | null) {
    if (!snapshot?.sessions) return;
    this.computerSnapshots = { ...this.computerSnapshots, [computerId]: snapshot };
    const prev = this.computerStatuses[computerId];
    const resolvedTransport = transport ?? prev?.transport ?? null;
    this.computerStatuses = {
      ...this.computerStatuses,
      [computerId]: {
        status: "online",
        transport: resolvedTransport,
        label: resolvedTransport === "relay" ? this.tr("Connected (Relay)", "Conectado (Relay)") : this.tr("Connected", "Conectado"),
      },
    };
    if (!this.computerDevices[computerId]) {
      void this.loadComputerDevice(computerId);
    }
  }

  private async loadComputerDevice(computerId: string) {
    try {
      const realtime = realtimePlugin();
      const device: Device = realtime && this.nativeCredentials
        ? await realtime.request({ method: "GET", path: "/api/v1/me", body: {}, computerId })
        : await this.webPeerApi(computerId, "/api/v1/me");
      this.computerDevices = { ...this.computerDevices, [computerId]: device };
    } catch {
      // Retry on next snapshot or manual refresh.
    }
  }

  async refreshComputer(computerId: string) {
    if (!computerId || computerId === this.activeComputerId) {
      await this.refresh({ silentConnecting: true });
      return;
    }
    try {
      const realtime = realtimePlugin();
      const [snapshot, device]: [HubSnapshot, Device] = realtime && this.nativeCredentials
        ? await Promise.all([
            realtime.request({ method: "GET", path: "/api/v1/snapshot", body: {}, computerId }),
            realtime.request({ method: "GET", path: "/api/v1/me", body: {}, computerId }),
          ])
        : await Promise.all([
            this.webPeerApi(computerId, "/api/v1/snapshot"),
            this.webPeerApi(computerId, "/api/v1/me"),
          ]);
      this.computerDevices = { ...this.computerDevices, [computerId]: device };
      this.applySecondarySnapshot(computerId, snapshot, this.computerStatuses[computerId]?.transport ?? null);
    } catch (error) {
      if (isRelayConnectingError(error)) {
        this.computerStatuses = {
          ...this.computerStatuses,
          [computerId]: { status: "connecting", transport: "relay", label: this.tr("Connecting (Relay)…", "Conectando (Relay)…") },
        };
      } else {
        this.computerStatuses = {
          ...this.computerStatuses,
          [computerId]: { status: "offline", transport: null, label: this.tr("Offline", "Offline") },
        };
      }
    }
  }

  private async handleSecondaryComputerRevoked(computerId: string, message?: string) {
    this.closeExtraWebPeer(computerId);
    this.dropComputerRuntime(computerId);
    this.monitoredComputerIds = this.monitoredComputerIds.filter((item) => item !== computerId);
    this.persistWebMonitoredIds(this.monitoredComputerIds);
    const computerName = this.savedComputers.find((item) => item.id === computerId)?.name ?? computerId;
    const realtime = realtimePlugin();
    if (realtime?.listSavedConnections) {
      await this.loadSavedComputers();
    } else {
      this.savedComputers = this.savedComputers.map((item) => (item.id === computerId ? { ...item, revoked: true } : item));
      this.persistWebSavedComputers(this.savedComputers);
    }
    this.showBanner(
      message || this.tr(
        `${computerName} revoked this phone. Scan a new QR code to re-pair it.`,
        `${computerName} revogou este celular. Escaneie um novo QR Code para parear novamente.`,
      ),
      "error",
    );
  }

  private applyNativeMultiStatus(state: RealtimeState = {}) {
    if (Array.isArray(state.monitoredIds)) {
      this.monitoredComputerIds = normalizeMonitoredIds(
        state.monitoredIds,
        this.savedComputers,
        state.activeId ?? this.activeComputerId,
      );
    }
    if (Array.isArray(state.computers)) {
      const next = { ...this.computerStatuses };
      for (const item of state.computers) {
        const transport = item.transport === "relay" ? "relay" : item.transport === "lan" ? "lan" : null;
        const status = item.status === "connected"
          ? "online"
          : item.status === "connecting" || item.status === "authenticating" || item.status === "reconnecting"
            ? "connecting"
            : "offline";
        const label = status === "online"
          ? (transport === "relay" ? this.tr("Connected (Relay)", "Conectado (Relay)") : this.tr("Connected", "Conectado"))
          : status === "connecting"
            ? this.tr("Connecting…", "Conectando…")
            : this.tr("Offline", "Offline");
        next[item.id] = { status, transport, label };
      }
      this.computerStatuses = next;
    }
  }

  async renameSavedComputer(id: string, name: string) {
    const clean = name.trim().slice(0, 64);
    if (!clean) return;
    const realtime = realtimePlugin();
    if (realtime?.renameSavedConnection) {
      await realtime.renameSavedConnection({ id, name: clean }).catch(() => undefined);
      await this.loadSavedComputers();
    } else {
      this.savedComputers = this.savedComputers.map((item) => (item.id === id ? { ...item, name: clean } : item));
      this.persistWebSavedComputers(this.savedComputers);
    }
    if (this.activeComputerId === id) this.desktopName = clean;
  }

  async removeSavedComputer(id: string) {
    const wasActive = this.activeComputerId === id
      || Boolean(this.deviceId && this.savedComputers.some((item) => item.id === id && item.deviceId === this.deviceId));
    this.closeExtraWebPeer(id);
    this.dropComputerRuntime(id);
    const realtime = realtimePlugin();
    if (realtime?.removeSavedConnection) {
      await realtime.removeSavedConnection({ id }).catch(() => undefined);
      await this.loadSavedComputers();
      if (wasActive) {
        if (this.activeComputerId && this.monitoredComputerIds.length > 0) {
          await this.promotePrimaryComputer(this.activeComputerId);
          return;
        }
        this.clearActiveSessionMemory();
        write(keys.gateway, null);
        this.apiBase = "";
        this.showEntry();
      }
      return;
    }
    this.savedComputers = this.savedComputers.filter((item) => item.id !== id);
    this.monitoredComputerIds = this.monitoredComputerIds.filter((item) => item !== id);
    this.persistWebSavedComputers(this.savedComputers);
    this.persistWebMonitoredIds(this.monitoredComputerIds);
    if (wasActive) {
      if (this.monitoredComputerIds[0]) {
        await this.connectSavedComputer(this.monitoredComputerIds[0]);
        return;
      }
      this.clearActiveSessionMemory();
      write(keys.gateway, null);
      this.apiBase = "";
      this.showEntry();
    }
  }

  async setAutoConnect(enabled: boolean) {
    this.autoConnect = enabled;
    write(keys.autoConnect, enabled ? "on" : "off");
    const realtime = realtimePlugin();
    if (realtime?.setAutoConnect) {
      await realtime.setAutoConnect({ enabled }).catch(() => undefined);
    }
  }

  async disconnect() {
    const activeId = this.activeComputer?.id ?? this.activeComputerId;
    if (activeId) {
      await this.removeSavedComputer(activeId);
      return;
    }
    this.clearActiveSessionMemory();
    const realtime = realtimePlugin();
    if (realtime) await realtime.clearCredentials().catch(() => undefined);
    write(keys.gateway, null);
    this.apiBase = "";
    this.showEntry();
  }

  private async restoreNativeCredentials() {
    const realtime = realtimePlugin();
    if (!realtime || this.token) return false;
    try {
      const stored = await realtime.getStoredConnection();
      if (typeof stored.autoConnect === "boolean") {
        this.autoConnect = stored.autoConnect;
        write(keys.autoConnect, stored.autoConnect ? "on" : "off");
      }
      if (!stored.paired) return false;
      this.apiBase = stored.gateway || "";
      this.deviceId = stored.deviceId;
      this.desktopId = stored.desktopId || null;
      this.desktopName = stored.desktopName || null;
      this.activeComputerId = stored.id || computeComputerId({
        desktopId: this.desktopId,
        relayRoom: stored.relayRoom || null,
        gateway: this.apiBase,
        deviceId: this.deviceId,
      });
      this.setRelayConfig(stored.relayUrl, stored.relayRoom);
      this.nativeCredentials = true;
      write(keys.gateway, this.apiBase || null);
      write(keys.device, this.deviceId);
      if (this.desktopId) write(keys.desktop, this.desktopId);
      write(keys.activeComputer, this.activeComputerId);
      return true;
    } catch {
      return false;
    }
  }

  private async showDashboard(options: { savedId?: string } = {}) {
    this.reloadAgentListPrefs();
    if (this.activeComputerId && !this.monitoredComputerIds.includes(this.activeComputerId)) {
      this.monitoredComputerIds = normalizeMonitoredIds(
        [this.activeComputerId, ...this.monitoredComputerIds],
        this.savedComputers,
        this.activeComputerId,
      );
      this.persistWebMonitoredIds(this.monitoredComputerIds);
    }
    this.initialLoading = !this.snapshot;
    this.connection = { state: "connecting", label: this.connectingLabel(false) };
    this.hideBanner("connection");
    // Enter the app shell immediately so skeleton states render smoothly instead of a jarring flash.
    this.phase = "app";
    await Promise.race([
      this.syncNotificationPreference(),
      new Promise((_, reject) => setTimeout(() => reject(new Error("Native monitoring startup timed out")), 2_000)),
    ]).catch(() => undefined);
    await Promise.race([this.initializeRealtime(options.savedId), new Promise((resolve) => setTimeout(() => resolve(false), 4_000))]);
    this.syncExtraWebPeers();
    void this.consumePendingNotificationSession();
    if (!this.snapshot || !this.device) {
      await this.refresh({ silentConnecting: true });
    }
    void this.poll();
  }

  /** What this phone may do on the main computer. Kept as soon as it arrives: a list of chats that fails does not lose it. */
  private async loadDevice(): Promise<Device> {
    const computerId = this.activeComputerId;
    const device: Device = await this.api("/api/v1/me");
    if (computerId === this.activeComputerId) {
      this.device = device;
      if (computerId) this.computerDevices = { ...this.computerDevices, [computerId]: device };
    }
    return device;
  }

  /** The live connection brings only chats, so permissions that failed to load are asked for again here. */
  private retryDevice() {
    if (this.device || this.loadingDevice || !this.paired || Date.now() - this.deviceAskedAt < 3_000) return;
    this.loadingDevice = true;
    this.deviceAskedAt = Date.now();
    void this.loadDevice().catch(() => undefined).finally(() => { this.loadingDevice = false; });
  }

  async refresh({ silentConnecting = false } = {}) {
    try {
      const [snapshot, device] = await Promise.all([this.api("/api/v1/snapshot"), this.loadDevice()]);
      void this.syncActiveComputerMetadata(device);
      this.applySnapshot(snapshot);
      if (this.transport === "lan") void this.syncRelayRegistration();
      this.reloadAgentListPrefs();
      void this.loadDesktopAppearance();
      void this.loadDesktopComposerSettings();
      this.cached = false;
      this.initialLoading = false;
      this.connection = { state: "online", label: this.connectedLabel() };
      if (this.activeComputerId) {
        this.computerStatuses = {
          ...this.computerStatuses,
          [this.activeComputerId]: { status: "online", transport: this.transport, label: this.connectedLabel() },
        };
      }
      this.hideBanner("connection");
      for (const id of this.monitoredComputerIds) {
        if (id !== this.activeComputerId) void this.refreshComputer(id);
      }
    } catch (error) {
      if (isRelayConnectingError(error) || (silentConnecting && this.realtimeConnecting)) {
        this.connection = { state: "connecting", label: this.connectingLabel(Boolean(this.snapshot)) };
        if (this.activeComputerId) {
          this.computerStatuses = {
            ...this.computerStatuses,
            [this.activeComputerId]: { status: "connecting", transport: this.transport, label: this.connection.label },
          };
        }
        this.hideBanner("connection");
        return;
      }
      this.initialLoading = false;
      this.connection = { state: "offline", label: this.tr("Offline", "Offline") };
      if (this.activeComputerId) {
        this.computerStatuses = {
          ...this.computerStatuses,
          [this.activeComputerId]: { status: "offline", transport: null, label: this.tr("Offline", "Offline") },
        };
      }
      this.showBanner((error as Error).message, "error", "connection");
    }
  }

  private async poll() {
    if (!this.paired || this.polling) return;
    if (this.realtimeConnected) {
      this.retryDevice();
      this.pollTimer = setTimeout(() => void this.poll(), this.device ? 10_000 : 3_000);
      return;
    }
    // While Android's native realtime service is actively connecting/reconnecting, let it finish quietly.
    if (this.realtimeConnecting && this.nativeCredentials && realtimePlugin()) {
      this.pollTimer = setTimeout(() => void this.poll(), 1_500);
      return;
    }
    this.polling = true;
    try {
      const payload = await this.api(`/api/v1/events?since=${this.lastSequence}`);
      const events: HubEventEnvelope[] = payload.events || [];
      if (this.usageEventsSeeded) this.notifyUsageResetEvents(events);
      this.usageEventsSeeded = true;
      this.announceEvents(events, this.activeComputerId);
      if (events.length) {
        this.lastSequence = Math.max(this.lastSequence, ...events.map((event) => event.sequence || 0));
        await this.refresh({ silentConnecting: true });
      }
    } catch (error) {
      if (isRelayConnectingError(error)) {
        this.connection = { state: "connecting", label: this.connectingLabel(Boolean(this.snapshot)) };
        this.hideBanner("connection");
      } else {
        this.connection = { ...this.connection, state: "offline" };
        this.showBanner((error as Error).message, "error", "connection");
      }
    } finally {
      this.polling = false;
      this.pollTimer = setTimeout(() => void this.poll(), 1400);
    }
  }

  /** New snapshot: notify about what changed since the last one, then keep it. */
  private applySnapshot(snapshot: HubSnapshot) {
    const sessions = snapshot.sessions || [];
    if (this.tracked && this.notifications) {
      for (const session of sessions) {
        const permissionId = session.pendingPermission?.id;
        const questionId = session.pendingQuestion?.id;
        const newPermission = session.status === "permission_required" && permissionId && this.previousPermissions.get(session.id) !== permissionId;
        const transition = session.status !== "permission_required" && this.previousStatuses.get(session.id) !== session.status;
        const newQuestion = questionId && this.previousQuestions.get(session.id) !== questionId;
        if (newPermission || newQuestion || transition) {
          void this.notify(session).catch((error) => this.showBanner(error?.message || this.tr("Could not deliver the notification.", "Não foi possível mostrar a notificação."), "error"));
        }
      }
    }
    this.previousStatuses = new Map(sessions.map((session) => [session.id, session.status]));
    const open = new Set(sessions.map((session) => session.id));
    for (const session of sessions) {
      if (session.pendingPermission?.id) this.previousPermissions.set(session.id, session.pendingPermission.id);
      if (session.pendingQuestion?.id) this.previousQuestions.set(session.id, session.pendingQuestion.id);
    }
    for (const map of [this.previousPermissions, this.previousQuestions]) {
      for (const id of map.keys()) if (!open.has(id)) map.delete(id);
    }
    this.tracked = true;
    this.snapshot = snapshot;
    if (this.activeComputerId) {
      this.computerSnapshots = { ...this.computerSnapshots, [this.activeComputerId]: snapshot };
    }
    this.initialLoading = false;
    // The board listens for run changes; on the phone they arrive with each snapshot.
    for (const record of snapshot.workflowHistory ?? []) {
      const version = record.run.updatedAt;
      if ((this.runVersions.get(record.run.id) ?? 0) >= version) continue;
      this.runVersions.set(record.run.id, version);
      for (const listener of this.runListeners) listener(record.run);
    }
    void this.coordinateCompanionUpdates(snapshot);
  }

  // ---------------------------------------------------------------- Android realtime service

  private applyRealtimeState = (state: RealtimeState = {}) => {
    this.applyNativeMultiStatus(state);
    const computerId = state.computerId || null;
    const isPrimary = state.isPrimary !== false && (!computerId || computerId === this.activeComputerId);
    const connected = state.status === "connected";
    const connecting = state.status === "connecting" || state.status === "authenticating" || state.status === "reconnecting";
    const transport = state.transport === "lan" || state.transport === "relay" ? state.transport : null;

    if (computerId) {
      const label = connected
        ? (transport === "relay" ? this.tr("Connected (Relay)", "Conectado (Relay)") : this.tr("Connected", "Conectado"))
        : connecting
          ? this.tr("Connecting…", "Conectando…")
          : this.tr("Offline", "Offline");
      this.computerStatuses = {
        ...this.computerStatuses,
        [computerId]: { status: connected ? "online" : connecting ? "connecting" : "offline", transport, label },
      };
      if (!isPrimary) {
        if (connected && !this.computerDevices[computerId]) {
          void this.loadComputerDevice(computerId);
        }
        return;
      }
    }

    const changed = this.realtimeConnected !== connected;
    this.realtimeConnected = connected;
    this.realtimeConnecting = connecting;
    if (transport) {
      this.transport = transport;
    }
    if (connected) {
      this.connection = { state: "online", label: this.connectedLabel() };
      this.hideBanner("connection");
      if (!this.device || !this.snapshot) {
        void this.refresh({ silentConnecting: true });
      }
    } else if (connecting) {
      this.connection = { state: "connecting", label: this.connectingLabel(state.status === "reconnecting") };
      this.hideBanner("connection");
    }
    if (changed && this.paired) {
      clearTimeout(this.pollTimer);
      this.pollTimer = setTimeout(() => void this.poll(), connected ? 10_000 : 1_500);
    }
  };

  private applyRealtimeSnapshot(
    snapshot: HubSnapshot | undefined,
    sequence?: number,
    cached = false,
    computerId?: string | null,
    isPrimary = true,
  ) {
    if (!snapshot?.sessions) return;
    if (computerId && (!isPrimary || (this.activeComputerId && computerId !== this.activeComputerId))) {
      this.applySecondarySnapshot(computerId, snapshot, this.computerStatuses[computerId]?.transport ?? null);
      return;
    }
    if (Number.isFinite(Number(sequence))) this.lastSequence = Math.max(this.lastSequence, Number(sequence));
    this.applySnapshot(snapshot);
    this.cached = cached;
    if (cached) {
      if (this.realtimeConnecting) {
        this.connection = { state: "connecting", label: this.connectingLabel(false) };
      } else {
        this.connection = { state: "offline", label: this.tr("Cached", "Em cache") };
        this.showBanner(this.tr("Showing the last state saved on this phone.", "Mostrando o último estado salvo neste celular."), "info", "connection");
      }
    } else {
      this.connection = { state: "online", label: this.connectedLabel() };
      this.hideBanner("connection");
      this.retryDevice();
    }
  }

  /** An update that carries only what changed. When the page missed an earlier one, it takes the whole snapshot. */
  private async applyNativePatch(update: NativePatch) {
    const key = update.computerId ?? "";
    this.announceEvents(update.events ?? [], update.computerId ?? this.activeComputerId);
    this.notifyUsageResetEvents(update.events ?? []);
    if (update.isPrimary !== false) {
      for (const event of update.events ?? []) this.lastSequence = Math.max(this.lastSequence, Number(event.sequence || 0));
    }
    await this.nativeResyncs.get(key);
    const current = this.nativeSnapshots.get(key);
    if (current && current.revision >= update.revision) return;
    const next = current?.revision === update.baseRevision ? applySnapshotPatch(current.snapshot, update.patch) : null;
    if (next) {
      this.nativeSnapshots.set(key, { snapshot: next, revision: update.revision });
      this.applyRealtimeSnapshot(next, undefined, false, update.computerId, update.isPrimary !== false);
      return;
    }
    let resync = this.nativeResyncs.get(key);
    if (!resync) {
      resync = this.resyncNative(update).finally(() => this.nativeResyncs.delete(key));
      this.nativeResyncs.set(key, resync);
    }
    await resync;
  }

  private async resyncNative({ computerId, isPrimary }: NativePatch) {
    try {
      const { snapshot, revision = 0 } = (await realtimePlugin()?.getSnapshot?.({ computerId })) ?? { snapshot: null };
      if (!snapshot) return;
      this.nativeSnapshots.set(computerId ?? "", { snapshot, revision });
      this.applyRealtimeSnapshot(snapshot, undefined, false, computerId, isPrimary !== false);
    } catch {
      // The next update asks again.
    }
  }

  private async initializeRealtime(savedId?: string) {
    const realtime = realtimePlugin();
    if (!realtime || !this.deviceId || (!this.apiBase && !this.hasRelay) || (!this.token && !this.nativeCredentials)) return false;
    if (!this.realtimeListeners) {
      await realtime.addListener("connectionChanged", this.applyRealtimeState);
      await realtime.addListener("openSession", ({ sessionId, computerId }: { sessionId?: string; computerId?: string }) => {
        if (sessionId) {
          this.requestedSessionId = sessionId;
          this.requestedComputerId = computerId || null;
        }
      });
      await realtime.addListener("sessionSnapshot", ({ snapshot, sequence, cached, computerId, isPrimary, revision }) => {
        // One sent for the app coming back may arrive after a newer change.
        if (revision && (this.nativeSnapshots.get(computerId ?? "")?.revision ?? 0) > revision) return;
        if (snapshot && revision) this.nativeSnapshots.set(computerId ?? "", { snapshot, revision });
        this.applyRealtimeSnapshot(snapshot, sequence, cached, computerId, isPrimary !== false);
      });
      await realtime.addListener("sessionPatch", (update: NativePatch) => void this.applyNativePatch(update));
      await realtime.addListener("sessionDelta", ({ snapshot, events = [], cached, computerId, isPrimary }) => {
        if (!cached) {
          this.announceEvents(events, computerId ?? this.activeComputerId);
          this.notifyUsageResetEvents(events);
        }
        if (isPrimary !== false) {
          for (const event of events || []) this.lastSequence = Math.max(this.lastSequence, Number(event.sequence || 0));
        }
        this.applyRealtimeSnapshot(snapshot, undefined, cached, computerId, isPrimary !== false);
      });
      await realtime.addListener("streamError", ({ code, message, retryable, computerId, isPrimary }) => {
        if (code === "authentication_failed") {
          if (computerId && isPrimary === false) {
            void this.handleSecondaryComputerRevoked(computerId, message);
            return;
          }
          void this.markCurrentComputerRevoked(message);
          return;
        }
        if (code === "background_service_unavailable") {
          void realtime.getStatus().then((status) => this.applyMonitoringStatus(status)).catch(() => undefined);
          this.showBanner(message || this.tr("Android could not start background monitoring.", "O Android não conseguiu iniciar o monitoramento em segundo plano."), "error", "connection");
        } else if (!retryable) {
          this.showBanner(message || this.tr("The live connection failed.", "A conexão ao vivo falhou."), "error", "connection");
        }
      });
      this.realtimeListeners = true;
    }
    try {
      const relaySeed = encodeBytes(this.getOrCreateRelaySeed());
      const state = savedId && realtime.connectSaved
        ? await realtime.connectSaved({ id: savedId })
        : this.token
          ? await realtime.connect({
              gateway: this.apiBase,
              desktopId: this.desktopId,
              desktopName: this.desktopName,
              deviceName: this.device?.name ?? this.deviceName,
              deviceId: this.deviceId,
              token: this.token,
              relayUrl: this.relayUrl || null,
              relayRoom: this.relayRoom || null,
              relaySeed,
            })
          : await realtime.connect();
      this.nativeCredentials = Boolean(state.credentialsStored || this.nativeCredentials);
      // Once Android holds the credentials in its keystore, the page forgets the token and relay seed.
      if (this.nativeCredentials && this.token) {
        write(keys.token, null);
        write(keys.relaySeed, null);
        this.token = null;
        this.transportKey = undefined;
      }
      await this.loadSavedComputers();
      this.applyRealtimeState(state);
      return true;
    } catch {
      this.realtimeConnected = false;
      this.realtimeConnecting = false;
      return false;
    }
  }

  // ---------------------------------------------------------------- pairing

  private async initializeDeepLinks() {
    let handled = this.pairingCode && location.protocol === "https:"
      ? this.handlePairingUrl(location.href, { isColdLaunch: true })
      : false;
    const app = plugin<any>("App");
    if (!app) return handled;
    try { await app.addListener("appUrlOpen", ({ url }: { url: string }) => this.handlePairingUrl(url, { isColdLaunch: false })); } catch { /* The dashboard still starts without the deep-link bridge. */ }
    try {
      const launch = await app.getLaunchUrl();
      handled = this.handlePairingUrl(launch?.url, { isColdLaunch: true }) || handled;
    } catch { /* The warm-start listener stays active. */ }
    return handled;
  }

  handlePairingUrl(url: string | null | undefined, options: { isColdLaunch?: boolean } = {}) {
    const target = parsePairingTarget(url);
    if (!target) return false;
    if (shouldIgnoreLaunchPairingCode({
      code: target.code,
      consumedCodes: this.consumedPairingCodes(),
      alreadyPaired: this.paired,
      isColdLaunch: Boolean(options.isColdLaunch),
    })) {
      return false;
    }
    this.applyPairingTarget(target);
    return true;
  }

  private applyPairingTarget(target: PairingTarget) {
    this.apiBase = target.gateway || "";
    if (target.relayUrl && target.relayRoom) {
      this.setRelayConfig(target.relayUrl, target.relayRoom);
    } else {
      this.relayUrl = "";
      this.relayRoom = "";
      write(keys.relayUrl, null);
      write(keys.relayRoom, null);
    }
    if (target.token && target.deviceId) {
      this.token = target.token;
      this.deviceId = target.deviceId;
      this.desktopId = target.desktopId || null;
      this.pairingCode = null;
      this.transportKey = undefined;
      write(keys.gateway, this.apiBase || null);
      write(keys.token, this.token);
      write(keys.device, this.deviceId);
      if (this.desktopId) write(keys.desktop, this.desktopId);
      this.saveCurrentComputerLocally({ nativeStored: Boolean(realtimePlugin()) });
      history.replaceState({}, "", new URL("./", location.href).pathname);
      void this.showDashboard();
      return;
    }
    this.pairingCode = target.code;
    this.desktopId = target.desktopId || null;
    this.installPromptDismissed = sessionStorage.getItem(`lume-install-prompt-dismissed:${this.pairingCode}`) === "1";
    write(keys.gateway, this.apiBase || null);
    this.pairMessage = "";
    this.showEntry();
    this.prepareNativeLaunch(target);
    this.scheduleAutomaticPairing();
  }

  /** In Android's browser, a pairing link first tries to open the installed app on the same pairing. */
  private prepareNativeLaunch(target: PairingTarget) {
    if (!/Android/i.test(navigator.userAgent) || isNativeShell()) return;
    const attempt = `lume-pairing-launch-${target.code}`;
    if (sessionStorage.getItem(attempt)) return;
    sessionStorage.setItem(attempt, "1");
    setTimeout(() => { location.href = pairingIntentUrl(target); }, 120);
  }

  get appLink() {
    const target = parsePairingTarget(location.href);
    return target ? pairingIntentUrl(target) : "#";
  }

  private scheduleAutomaticPairing() {
    clearTimeout(this.autoPairTimer);
    // The code works once: spent here, it would be missing in the Home Screen app.
    if (this.showHomeScreenGuide) return;
    this.autoPairTimer = setTimeout(() => {
      if (!this.pairingCode || this.phase !== "pair" || document.hidden || this.pairing) return;
      void this.pair();
    }, nativePlatform() === "web" ? 900 : 80);
  }

  dismissInstallPrompt() {
    this.installPromptDismissed = true;
    if (this.pairingCode) sessionStorage.setItem(`lume-install-prompt-dismissed:${this.pairingCode}`, "1");
  }

  dismissHomeScreenGuide() {
    this.homeScreenGuideDismissed = true;
    write(keys.homeScreenGuide, "off");
    if (this.pairingCode) this.scheduleAutomaticPairing();
  }

  private pairingFailure(error: unknown) {
    return formatPairingFailure(error, {
      hasRelay: this.hasRelay,
      platform: nativePlatform(),
      language: this.language,
    });
  }

  cancelPairing() {
    clearTimeout(this.autoPairTimer);
    if (this.pairingCode) this.markPairingCodeConsumed(this.pairingCode);
    this.pairingCode = null;
    this.pairMessage = "";
    this.pairing = false;
    this.clearRelayConfig();
    history.replaceState({}, "", new URL("./", location.href).pathname);
    this.showEntry();
  }

  /** Pairs with the code from the link (or typed by hand, with its gateway). */
  async pair(manual?: { gateway: string; code: string }) {
    if (this.pairing) return;
    if (manual) {
      const trimmedGateway = manual.gateway.trim();
      const parsedLink = parsePairingTarget(trimmedGateway) || parsePairingTarget(manual.code.trim());
      if (parsedLink) {
        this.applyPairingTarget(parsedLink);
        return;
      }
      const gateway = trimmedGateway.replace(/\/+$/, "");
      if (!/^https?:\/\//.test(gateway) || !manual.code.trim()) return;
      this.clearRelayConfig();
      this.apiBase = gateway;
      this.pairingCode = manual.code.trim();
    }
    if (this.onIphone && !this.hasRelay) {
      this.pairMessage = this.tr(
        "On an iPhone, Lume connects through the Relay. On your computer, open Settings → Mobile access, turn on “Access outside local network (Relay)” and generate a new QR code.",
        "No iPhone, o Lume se conecta pelo Relay. No computador, abra Ajustes → Acesso mobile, ligue “Acesso fora da rede local (Relay)” e gere um novo QR Code.",
      );
      return;
    }
    this.pairing = true;
    this.pairMessage = this.hasRelay && (!this.apiBase.startsWith("http://") || this.skipsLocalNetwork())
      ? this.tr("Connecting via Relay…", "Conectando via Relay…")
      : this.tr("Pairing…", "Pareando…");
    try {
      const usedCode = this.pairingCode;
      const credentials = await this.api("/api/v1/pair", "POST", { code: usedCode, deviceName: this.deviceName.trim() });
      this.markPairingCodeConsumed(usedCode);
      this.token = credentials.token;
      this.deviceId = credentials.device.id;
      this.desktopId = credentials.desktopId || this.desktopId;
      this.desktopName = credentials.desktopName || this.desktopName;
      if (credentials.relay?.relayUrl && credentials.relay?.room) {
        this.setRelayConfig(credentials.relay.relayUrl, credentials.relay.room);
      }
      this.pairingCode = null;
      write(keys.gateway, this.apiBase || null);
      write(keys.token, this.token);
      write(keys.device, this.deviceId);
      if (this.desktopId) write(keys.desktop, this.desktopId);
      this.saveCurrentComputerLocally({
        desktopName: this.desktopName,
        deviceName: credentials.device?.name ?? this.deviceName.trim(),
        nativeStored: Boolean(realtimePlugin()),
      });
      history.replaceState({}, "", new URL("./", location.href).pathname);
      this.pairMessage = "";
      await this.showDashboard();
    } catch (error) {
      this.pairMessage = this.pairingFailure(error);
    } finally {
      this.pairing = false;
    }
  }

  closeScanner() {
    this.scannerOpen = false;
  }

  /** What the browser's camera read. False when it is no pairing code of Lume. */
  finishScan(text: string): boolean {
    if (!this.handlePairingUrl(text)) return false;
    this.scannerOpen = false;
    return true;
  }

  async scanPairingCode() {
    if (nativePlatform() === "web") {
      this.pairMessage = "";
      this.scannerOpen = true;
      return;
    }
    const scanner = plugin<any>("CapacitorBarcodeScanner");
    if (!scanner) {
      this.showBanner(this.tr("QR scanner is unavailable. Restart the app and try again.", "O leitor de QR não está disponível. Reabra o app e tente de novo."), "error");
      return;
    }
    this.pairMessage = "";
    try {
      const result = await scanner.scanBarcode({
        hint: 0,
        scanInstructions: this.tr("Scan the QR code shown in Lume Desktop", "Escaneie o QR mostrado no Lume do computador"),
        scanButton: false,
        cameraDirection: 1,
        scanOrientation: 3,
        cancelButtonAccessibilityLabel: this.tr("Cancel", "Cancelar"),
        android: { scanningLibrary: "mlkit" },
      });
      if (!this.handlePairingUrl(result.ScanResult)) throw new Error(this.tr("This is not a valid Lume pairing QR code.", "Este não é um QR de pareamento do Lume."));
    } catch (error) {
      const detail = String((error as Error)?.message || error);
      if (/cancel/i.test(detail)) this.pairMessage = this.tr("Scan cancelled.", "Leitura cancelada.");
      else this.showBanner(detail, "error");
    }
  }

  // ---------------------------------------------------------------- notifications and verification

  private eventListeners = new Set<(event: HubEventEnvelope, computerId: string | null) => void>();

  /** Hears what a watched computer reports, as it arrives. Returns how to stop. */
  onEvent(listener: (event: HubEventEnvelope, computerId: string | null) => void): () => void {
    this.eventListeners.add(listener);
    return () => this.eventListeners.delete(listener);
  }

  private announceEvents(events: HubEventEnvelope[], computerId: string | null) {
    for (const event of events) for (const listener of this.eventListeners) listener(event, computerId);
  }

  private notifyUsageResetEvents(events: HubEventEnvelope[]) {
    if (!this.notifications || (nativePlatform() === "android" && this.nativeCredentials && realtimePlugin())) return;
    for (const event of events) {
      if (event.type === "scheduled_task") {
        const key = `scheduled:${event.eventId || `${event.taskId || ""}:${event.occurredAt || 0}`}`;
        if (this.seenUsageResets.has(key)) continue;
        this.seenUsageResets.add(key);
        if (this.seenUsageResets.size > 200) this.seenUsageResets.delete(this.seenUsageResets.values().next().value!);
        const name = event.taskName || this.tr("Automation", "Automação");
        const title = event.status === "failed"
          ? this.tr(`Lume · ${name} failed`, `Lume · Falha em ${name}`)
          : `Lume · ${name}`;
        const body = event.summary || this.tr("Scheduled automation ran.", "Tarefa agendada executada.");
        void this.notifyUsageReset({ id: key, title, body, sessionId: event.sessionId }).catch((error) => this.showBanner(error?.message || this.tr("Could not deliver the notification.", "Não foi possível mostrar a notificação."), "error"));
        continue;
      }
      const notice = usageResetNotice(event, this.language);
      if (!notice || this.seenUsageResets.has(notice.id)) continue;
      this.seenUsageResets.add(notice.id);
      if (this.seenUsageResets.size > 200) this.seenUsageResets.delete(this.seenUsageResets.values().next().value!);
      void this.notifyUsageReset(notice).catch((error) => this.showBanner(error?.message || this.tr("Could not deliver the notification.", "Não foi possível mostrar a notificação."), "error"));
    }
  }

  private async notifyUsageReset(notice: { id: string; title: string; body: string; sessionId?: string }) {
    const local = plugin<any>("LocalNotifications");
    if (isNativeShell() && local) {
      let identifier = 17;
      for (const character of `usage-reset-${notice.id}`) identifier = ((identifier * 31) + character.charCodeAt(0)) & 0x7fffffff;
      await local.schedule({ notifications: [{ id: identifier || 1, title: notice.title, body: notice.body, channelId: "lume-agent-events", smallIcon: "ic_lume_notification", ...(notice.sessionId ? { extra: { sessionId: notice.sessionId } } : {}) }] });
      return;
    }
    if (!("Notification" in window) || Notification.permission !== "granted") return;
    const registration = await navigator.serviceWorker?.ready.catch(() => null);
    if (registration) await registration.showNotification(notice.title, { body: notice.body, tag: `lume-usage-reset-${notice.id}`, icon: "./lume-mobile-icon.svg" });
    else new Notification(notice.title, { body: notice.body, tag: `lume-usage-reset-${notice.id}` });
  }

  private async notify(session: HubSession) {
    const name = sessionName(session);
    const messages: Record<string, string> = {
      permission_required: this.tr(`${name} needs a permission decision.`, `${name} precisa de uma decisão de permissão.`),
      completed: this.tr(`${name} finished a task.`, `${name} terminou uma tarefa.`),
      failed: this.tr(`${name} reported an error.`, `${name} relatou um erro.`),
    };
    const body = session.pendingQuestion ? this.tr(`${name} is waiting for your answer.`, `${name} está esperando a sua resposta.`) : messages[session.status];
    if (!body) return;
    const key = session.pendingQuestion?.id || session.status;
    // With background monitoring Android's own service notifies; the page would only repeat it.
    if (nativePlatform() === "android" && this.nativeCredentials && realtimePlugin()) return;
    const local = plugin<any>("LocalNotifications");
    if (nativePlatform() === "android" && local) {
      let identifier = 17;
      for (const character of `${session.id}-${key}`) identifier = ((identifier * 31) + character.charCodeAt(0)) & 0x7fffffff;
      await local.schedule({ notifications: [{ id: identifier || 1, title: "Lume", body, channelId: "lume-agent-events", smallIcon: "ic_lume_notification", extra: { sessionId: session.id, status: session.status } }] });
      return;
    }
    if (!("Notification" in window) || Notification.permission !== "granted") return;
    const registration = await navigator.serviceWorker?.ready.catch(() => null);
    if (registration) registration.showNotification("Lume", { body, tag: `lume-${session.id}-${key}`, icon: "./lume-mobile-icon.svg" });
    else new Notification("Lume", { body, tag: `lume-${session.id}-${key}` });
  }

  private async syncNotificationPreference() {
    const local = plugin<any>("LocalNotifications");
    if (nativePlatform() === "android" && local && this.notifications) {
      const permission = await local.checkPermissions();
      if (permission.display !== "granted") this.setMonitoring(false, false);
    }
    await this.syncMonitoring();
  }

  private setMonitoring(notifications: boolean, background: boolean) {
    this.notifications = notifications;
    this.background = background;
    write(keys.notifications, notifications ? "on" : null);
    write(keys.background, background ? "on" : null);
  }

  private async syncMonitoring() {
    const realtime = realtimePlugin();
    if (nativePlatform() !== "android" || !realtime?.setMonitoringPreferences) return undefined;
    const status = await realtime.setMonitoringPreferences({
      notificationsEnabled: this.notifications,
      backgroundEnabled: this.background,
      biometricEnabled: this.biometric,
    });
    return this.applyMonitoringStatus(status);
  }

  private applyMonitoringStatus(status: MonitoringStatus = {}) {
    this.setMonitoring(Boolean(status.notificationsEnabled), Boolean(status.backgroundEnabled));
    return status;
  }

  async toggleNotifications() {
    if (this.notifications) {
      const backgroundWas = this.background;
      this.setMonitoring(false, false);
      try { await this.syncMonitoring(); } catch (error) {
        this.setMonitoring(true, backgroundWas);
        this.showBanner((error as Error)?.message || this.tr("Could not turn off notifications.", "Não foi possível desligar as notificações."), "error");
      }
      return;
    }
    const local = plugin<any>("LocalNotifications");
    if (nativePlatform() === "android" && local) {
      try {
        let permission = await local.checkPermissions();
        if (permission.display !== "granted") permission = await local.requestPermissions();
        if (permission.display !== "granted") {
          this.setMonitoring(false, this.background);
          this.showBanner(this.tr("Notification access is blocked. Enable it in Android Settings → Apps → Lume → Notifications.", "As notificações estão bloqueadas. Ative em Configurações do Android → Apps → Lume → Notificações."), "error");
          return;
        }
        await local.createChannel({ id: "lume-agent-events", name: "Agent activity", description: "Task completion, usage resets, errors and permission requests", importance: 4, visibility: 1 });
        this.setMonitoring(true, this.background);
        await this.syncMonitoring();
        this.showBanner(this.tr("Notifications enabled for agent activity and usage resets.", "Notificações ativadas para atividades e limites renovados."), "success");
      } catch (error) {
        this.setMonitoring(false, false);
        void this.syncMonitoring().catch(() => undefined);
        this.showBanner((error as Error)?.message || this.tr("Could not enable Android notifications.", "Não foi possível ativar as notificações do Android."), "error");
      }
      return;
    }
    if (!("Notification" in window)) {
      this.showBanner(this.tr("Notifications are not supported in this browser.", "Este navegador não tem notificações."), "error");
      return;
    }
    const permission = await Notification.requestPermission();
    if (permission === "granted") {
      this.setMonitoring(true, this.background);
      this.showBanner(this.tr("Notifications enabled while Lume Mobile is active.", "Notificações ativadas enquanto o Lume Mobile estiver aberto."), "success");
    } else {
      this.showBanner(this.tr("Notification permission was not granted.", "A permissão de notificação não foi concedida."), "error");
    }
  }

  async toggleBackground() {
    if (!this.nativeBackground) return;
    if (this.background) {
      this.setMonitoring(this.notifications, false);
      try {
        await this.syncMonitoring();
        this.showBanner(this.tr("Background monitoring turned off.", "Monitoramento em segundo plano desligado."), "success");
      } catch (error) {
        this.setMonitoring(this.notifications, true);
        this.showBanner((error as Error)?.message || this.tr("Could not turn off background monitoring.", "Não foi possível desligar o monitoramento em segundo plano."), "error");
      }
      return;
    }
    if (!this.notifications) {
      await this.toggleNotifications();
      if (!this.notifications) return;
    }
    this.setMonitoring(true, true);
    try {
      const status = await this.syncMonitoring();
      if (!status?.backgroundEnabled) throw new Error(this.tr("Android did not enable background monitoring.", "O Android não ativou o monitoramento em segundo plano."));
      this.showBanner(this.tr("Background monitoring is on. Android will keep a quiet Lume notification visible.", "Monitoramento em segundo plano ligado. O Android vai manter uma notificação discreta do Lume."), "success");
    } catch (error) {
      this.setMonitoring(this.notifications, false);
      this.showBanner((error as Error)?.message || this.tr("Could not enable background monitoring.", "Não foi possível ligar o monitoramento em segundo plano."), "error");
    }
  }

  async toggleBiometric() {
    if (this.biometric) {
      if (confirm(this.tr("Turn off device verification for remote actions?", "Desligar a verificação do aparelho para ações remotas?"))) {
        write(keys.biometric, null);
        this.biometric = false;
        void this.syncMonitoring().catch(() => undefined);
      }
      return;
    }
    if (!window.PublicKeyCredential) {
      this.showBanner(this.tr("Device verification is not supported in this browser.", "Este navegador não suporta a verificação do aparelho."), "error");
      return;
    }
    try {
      const credential = (await navigator.credentials.create({
        publicKey: {
          challenge: randomBytes(32),
          rp: { name: "Lume Local" },
          user: { id: randomBytes(16), name: "lume-mobile", displayName: this.device?.name || "Lume Mobile" },
          pubKeyCredParams: [{ type: "public-key", alg: -7 }, { type: "public-key", alg: -257 }],
          authenticatorSelection: { authenticatorAttachment: "platform", residentKey: "preferred", userVerification: "required" },
          timeout: 60000,
          attestation: "none",
        },
      })) as PublicKeyCredential;
      write(keys.biometric, encodeBytes(credential.rawId));
      this.biometric = true;
      void this.syncMonitoring().catch(() => undefined);
      this.showBanner(this.tr("Device verification enabled for remote actions.", "Verificação do aparelho ativada para ações remotas."), "success");
    } catch (error) {
      this.showBanner((error as Error).name === "NotAllowedError"
        ? this.tr("Device verification was cancelled.", "A verificação foi cancelada.")
        : this.tr("Could not enable device verification.", "Não foi possível ativar a verificação."), "error");
    }
  }

  /** Remote actions (prompts, approvals, stopping) ask for the fingerprint or face when verification is on. */
  async verify() {
    const encoded = read(keys.biometric);
    if (!encoded) return true;
    try {
      await navigator.credentials.get({
        publicKey: {
          challenge: randomBytes(32),
          allowCredentials: [{ type: "public-key", id: decodeBytes(encoded), transports: ["internal"] }],
          userVerification: "required",
          timeout: 60000,
        },
      });
      return true;
    } catch {
      this.showBanner(this.tr("Device verification was not completed.", "A verificação do aparelho não foi concluída."), "error");
      return false;
    }
  }

  // ---------------------------------------------------------------- updates of the phone app

  private async initializeUpdates() {
    const updater = updaterPlugin();
    if (nativePlatform() === "android" && updater) {
      try {
        const info = await updater.getInfo();
        this.installedVersion = info.version || this.appVersion || undefined;
        if (info.version) this.appVersion = info.version;
        if (info.openedFromUpdateNotification) this.requestedView = "settings";
        this.update.version = this.installedVersion
          ? this.tr(`Installed version ${this.installedVersion}`, `Versão instalada ${this.installedVersion}`)
          : this.tr("Android application", "Aplicativo Android");
      } catch {
        this.update.version = this.appVersion
          ? this.tr(`Installed version ${this.appVersion}`, `Versão instalada ${this.appVersion}`)
          : this.tr("Android application", "Aplicativo Android");
      }
    }
    const last = Number(read(keys.updateCheck) || 0);
    const interval = this.paired ? UPDATE_INTERVAL : 30 * 60 * 1000;
    if (Date.now() - last >= interval) await this.checkUpdate();
    else if (nativePlatform() === "web") {
      this.update.version = this.appVersion
        ? this.tr(`Web app v${this.appVersion}`, `App web v${this.appVersion}`)
        : this.tr("Web app", "App web");
      this.update.detail = this.tr("The web app updates automatically.", "O app web se atualiza sozinho.");
    }
    setInterval(() => void this.checkUpdate(), UPDATE_INTERVAL);
    this.updatesReady = true;
    if (this.snapshot) void this.coordinateCompanionUpdates(this.snapshot);
  }

  /** Drops the phone's cached copy of the web app and loads it again, which picks up a newer build. */
  async reloadWebApp() {
    try {
      const registration = await navigator.serviceWorker?.getRegistration();
      await registration?.update();
      for (const key of await caches.keys()) await caches.delete(key);
    } catch { /* The reload below still fetches the page again. */ }
    location.reload();
  }

  async checkUpdate(manual = false): Promise<string> {
    if (this.update.busy) return "busy";
    const platform = nativePlatform();
    if (platform === "web") {
      this.update.busy = true;
      this.update.detail = this.tr("Checking the installed web app…", "Verificando o app web instalado…");
      try {
        const registration = await navigator.serviceWorker?.getRegistration();
        await registration?.update();
        this.update.detail = this.tr("The web app updates automatically.", "O app web se atualiza sozinho.");
        this.update.version = this.appVersion
          ? this.tr(`Web app v${this.appVersion}`, `App web v${this.appVersion}`)
          : this.tr("Web app", "App web");
        return "up_to_date";
      } catch {
        this.update.detail = this.tr("Could not check the web app right now.", "Não foi possível verificar o app web agora.");
        return "error";
      } finally {
        this.update.busy = false;
      }
    }
    if (platform === "ios") {
      this.update.detail = this.tr("Updates are managed securely by TestFlight or the App Store.", "As atualizações chegam pelo TestFlight ou pela App Store.");
      this.update.version = this.appVersion
        ? this.tr(`iOS app v${this.appVersion}`, `App iOS v${this.appVersion}`)
        : this.tr("iOS application", "Aplicativo iOS");
      this.update.managed = true;
      return "managed";
    }
    const updater = updaterPlugin();
    if (!updater) {
      this.update.detail = this.tr("The native updater is unavailable in this build.", "O atualizador nativo não está disponível nesta versão.");
      this.update.managed = true;
      return "unavailable";
    }
    this.update.busy = true;
    this.update.detail = this.tr("Checking for a new version…", "Procurando uma versão nova…");
    try {
      const info = await updater.getInfo();
      this.installedVersion = info.version || this.appVersion || undefined;
      if (info.version) this.appVersion = info.version;
      if (info.openedFromUpdateNotification) this.requestedView = "settings";
      if (this.installedVersion) this.update.version = this.tr(`Installed version ${this.installedVersion}`, `Versão instalada ${this.installedVersion}`);
      const manifest = await updater.getUpdateManifest();
      if (!manifest.version || !manifest.android?.url || !/^[a-f0-9]{64}$/i.test(manifest.android?.sha256 || "")) {
        throw new Error(this.tr("Invalid mobile update manifest", "Manifesto de atualização inválido"));
      }
      write(keys.updateCheck, String(Date.now()));
      if (compareVersions(manifest.version, info.version) > 0) {
        this.update.available = manifest.version;
        this.manifestUrl = manifest.android.url;
        this.manifestSha = manifest.android.sha256!;
        this.update.detail = this.tr(`Version ${manifest.version} is ready to install.`, `A versão ${manifest.version} está pronta para instalar.`);
        return "available";
      }
      this.update.available = null;
      this.update.detail = this.tr("You are using the latest version.", "Você está na versão mais recente.");
      return "up_to_date";
    } catch (error) {
      this.update.detail = manual
        ? (error as Error)?.message || this.tr("Could not check for updates right now.", "Não foi possível procurar atualizações agora.")
        : this.tr("Automatic update checks will retry later.", "A verificação automática tenta de novo mais tarde.");
      return "error";
    } finally {
      this.update.busy = false;
    }
  }

  async installUpdate() {
    const updater = updaterPlugin();
    if (!updater || !this.update.available || !this.manifestUrl || !this.manifestSha || this.update.busy) return;
    this.update.busy = true;
    this.update.detail = this.tr("Downloading and verifying the update…", "Baixando e verificando a atualização…");
    try {
      await updater.installUpdate({ url: this.manifestUrl, sha256: this.manifestSha });
      this.update.detail = this.tr("Complete the update in the Android installer.", "Conclua a atualização no instalador do Android.");
    } catch (error) {
      this.update.detail = (error as { code?: string }).code === "INSTALL_PERMISSION_REQUIRED"
        ? this.tr("Allow Lume to install updates, then return and tap Install again.", "Permita que o Lume instale atualizações, volte e toque em Instalar de novo.")
        : (error as Error).message || this.tr("The update could not be installed.", "Não foi possível instalar a atualização.");
    } finally {
      this.update.busy = false;
    }
  }

  /** The phone app follows the desktop: an older phone updates itself, a newer one tells the desktop. */
  private async coordinateCompanionUpdates(snapshot: HubSnapshot) {
    if (nativePlatform() !== "android" || !this.updatesReady || this.companionBusy || !snapshot.desktopVersion) return;
    const updater = updaterPlugin();
    if (!updater) return;
    try { this.installedVersion ||= (await updater.getInfo()).version; } catch { return; }
    const mobile = this.installedVersion;
    const desktop = snapshot.desktopVersion;
    if (!mobile) return;
    if (compareVersions(desktop, mobile) > 0) {
      const key = `mobile:${mobile}->${desktop}`;
      if (Date.now() - (this.companionAttempts.get(key) || 0) < 5 * 60_000) return;
      this.companionAttempts.set(key, Date.now());
      this.companionBusy = true;
      try {
        if ((await this.checkUpdate(true)) === "available") {
          this.requestedView = "settings";
          await this.installUpdate();
        }
      } finally {
        this.companionBusy = false;
      }
      return;
    }
    if (compareVersions(mobile, desktop) > 0) {
      const key = `${mobile}->${desktop}`;
      if (this.versionReport.key === key && Date.now() - this.versionReport.at < 60_000) return;
      this.versionReport = { key, at: Date.now() };
      try { await this.command({ type: "report_mobile_version", version: mobile }); } catch { /* The next snapshot retries. */ }
    }
  }

  private async consumePendingNotificationSession() {
    const realtime = realtimePlugin();
    if (!realtime?.consumePendingSession) return;
    try {
      const result = await realtime.consumePendingSession();
      if (result?.sessionId) {
        this.requestedSessionId = result.sessionId;
        this.requestedComputerId = result.computerId || null;
      }
    } catch { /* ignore */ }
  }

  private onVisible() {
    if (document.hidden) return;
    if (this.pairingCode && !this.paired) this.scheduleAutomaticPairing();
    if (this.webRelay?.connected) void this.maybeReturnToLan();
    if (nativePlatform() === "web") this.wakeConnections();
    if (nativePlatform() !== "android") return;
    const realtime = realtimePlugin();
    if (realtime?.getStatus) void realtime.getStatus().then((status) => this.applyMonitoringStatus(status)).catch(() => undefined);
    void this.consumePendingNotificationSession();
    if (Date.now() - Number(read(keys.updateCheck) || 0) >= UPDATE_INTERVAL) {
      void this.checkUpdate();
      return;
    }
    void updaterPlugin()?.getInfo().then((info) => {
      if (!info.openedFromUpdateNotification) return;
      this.requestedView = "settings";
      void this.checkUpdate(true);
    }).catch(() => undefined);
  }

  /** A browser freezes a page it hides. The connections may have died meanwhile without the page hearing about it. */
  private wakeConnections() {
    if (!this.paired || this.phase !== "app") return;
    const reconnect = () => {
      if (this.realtimeConnected) return;
      clearTimeout(this.pollTimer);
      void this.poll();
    };
    // A connection that died waits for nothing else: the next one opens as soon as it is known.
    void this.webRelay?.checkAlive().then((alive) => { if (!alive) reconnect(); });
    for (const peer of this.extraWebPeers.values()) void peer.relay?.checkAlive();
    reconnect();
  }

  private registerServiceWorker() {
    if (!("serviceWorker" in navigator)) return;
    let refreshing = false;
    navigator.serviceWorker.addEventListener("controllerchange", () => {
      if (refreshing || !navigator.serviceWorker.controller) return;
      refreshing = true;
      location.reload();
    });
    navigator.serviceWorker.register("./sw.js").then((registration) => registration.update()).catch(() => undefined);
  }

  // ---------------------------------------------------------------- session actions

  canPrompt(session: HubSession) {
    return this.scopesForSession(session).includes("prompt") && (session.capabilities?.canPrompt || session.capabilities?.canTakeControl);
  }

  canApprove(session: HubSession) {
    return this.scopesForSession(session).includes("approve") && Boolean(session.capabilities?.canApprove);
  }

  canTerminate(session: HubSession) {
    return this.scopesForSession(session).includes("terminate") && Boolean(session.capabilities?.canInterrupt || session.capabilities?.canTerminate);
  }

  /** Sends the composer's prompt; a session open in someone else's terminal asks to take it over first. */
  async sendPrompt(
    session: HubSession,
    takeoverConfirmed = false,
    options: { promptOverride?: string; clearDraft?: boolean } = {},
  ): Promise<"sent" | "takeover" | "skipped"> {
    const canTakeControl = this.scopesForSession(session).includes("prompt") && Boolean(session.capabilities?.canTakeControl);
    const steers = session.capabilities?.promptDeliveries?.includes("steer");
    if (session.status === "running" && !steers && !canTakeControl) return "skipped";
    const prompt = (options.promptOverride ?? this.drafts[session.id] ?? "").trim();
    const attachments = this.attachments[session.id] || [];
    if ((!prompt && !attachments.length) || this.sending[session.id]) return "skipped";
    if (canTakeControl && !takeoverConfirmed) return "takeover";
    if (!(await this.verify())) return "skipped";
    const delivery = session.status === "running" ? this.deliveries[session.id] || "queue" : "new_turn";
    const target = this.resolveSessionTarget(session);
    this.sending = { ...this.sending, [session.id]: true };
    try {
      await this.command(
        canTakeControl
          ? { type: "take_control_session", sessionId: target.rawSessionId, prompt, attachments }
          : { type: "submit_prompt", sessionId: target.rawSessionId, prompt, attachments, delivery },
        { computerId: target.computerId },
      );
      if (options.clearDraft !== false) {
        this.drafts = { ...this.drafts, [session.id]: "" };
        this.attachments = { ...this.attachments, [session.id]: [] };
        this.attachedNotes = { ...this.attachedNotes, [session.id]: [] };
      }
      return "sent";
    } catch (error) {
      this.showBanner((error as Error).message, "error");
      return "skipped";
    } finally {
      this.sending = { ...this.sending, [session.id]: false };
    }
  }

  async resolvePermission(session: HubSession, action: string) {
    if (!session.pendingPermission || !(await this.verify())) return;
    const target = this.resolveSessionTarget(session);
    try {
      await this.command(
        { type: "resolve_permission", sessionId: target.rawSessionId, permissionId: session.pendingPermission.id, action: action as never },
        { computerId: target.computerId },
      );
    } catch (error) {
      this.showBanner((error as Error).message, "error");
    }
  }

  async answerQuestion(session: HubSession, answers: Array<{ questionId: string; answers: string[] }>) {
    if (!session.pendingQuestion || !(await this.verify())) return false;
    const target = this.resolveSessionTarget(session);
    try {
      await this.command(
        { type: "resolve_question", sessionId: target.rawSessionId, questionId: session.pendingQuestion.id, answers },
        { computerId: target.computerId },
      );
      return true;
    } catch (error) {
      this.showBanner((error as Error).message, "error");
      return false;
    }
  }

  async stop(session: HubSession) {
    const interrupt = this.scopesForSession(session).includes("terminate") && session.capabilities?.canInterrupt;
    if (!interrupt && !confirm(this.tr("Stop this agent and its commands?", "Parar este agente e os comandos dele?"))) return;
    if (!(await this.verify())) return;
    const target = this.resolveSessionTarget(session);
    try {
      if (interrupt) {
        await this.command({ type: "interrupt_prompt", sessionId: target.rawSessionId }, { computerId: target.computerId });
        this.showBanner(this.tr("Prompt interrupted.", "Prompt interrompido."), "success");
      } else {
        await this.command({ type: "terminate_session", sessionId: target.rawSessionId }, { computerId: target.computerId });
        this.showBanner(this.tr("Agent stopped.", "Agente parado."), "success");
      }
    } catch (error) {
      this.showBanner((error as Error).message, "error");
    }
  }

  private async responseFile(sessionId: string, attachmentId: string) {
    const target = this.resolveSessionTarget(sessionId);
    const response = await this.command(
      { type: "download_response_file", sessionId: target.rawSessionId, attachmentId },
      { refresh: false, computerId: target.computerId },
    );
    const data = response.data as { dataBase64?: string; mimeType?: string; name?: string } | undefined;
    if (!data?.dataBase64) throw new Error(this.tr("The response file is unavailable", "O arquivo da resposta não está disponível"));
    return data as { dataBase64: string; mimeType?: string; name?: string };
  }

  /** Images an agent attached to a reply are fetched once and kept as data URLs. */
  async loadResponseImages(session: HubSession) {
    const images = (session.activities || [])
      .filter((activity) => activity.kind === "message")
      .flatMap((activity) => activity.attachments || [])
      .filter((attachment) => attachment?.id && attachment.path && String(attachment.mimeType || "").startsWith("image/")
        && !(attachment.id in this.responseImages) && !this.responseLoads.has(attachment.id));
    for (const attachment of images) {
      this.responseLoads.add(attachment.id);
      try {
        const file = await this.responseFile(session.id, attachment.id);
        this.responseImages = { ...this.responseImages, [attachment.id]: `data:${file.mimeType || attachment.mimeType};base64,${file.dataBase64}` };
      } catch {
        this.responseImages = { ...this.responseImages, [attachment.id]: "" };
      } finally {
        this.responseLoads.delete(attachment.id);
      }
    }
  }

  /** The whole image of a prompt. The chat itself only has a small preview of it. */
  async promptImage(sessionId: string, attachmentId: string): Promise<string> {
    const file = await this.responseFile(sessionId, attachmentId);
    return `data:${file.mimeType || "image/jpeg"};base64,${file.dataBase64}`;
  }

  async downloadResponseFile(sessionId: string, attachmentId: string) {
    try {
      const file = await this.responseFile(sessionId, attachmentId);
      const binary = atob(file.dataBase64);
      const bytes = Uint8Array.from(binary, (character) => character.charCodeAt(0));
      const url = URL.createObjectURL(new Blob([bytes], { type: file.mimeType || "application/octet-stream" }));
      const anchor = Object.assign(document.createElement("a"), { href: url, download: file.name || "lume-response-file" });
      document.body.append(anchor);
      anchor.click();
      anchor.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1_000);
    } catch (error) {
      this.showBanner((error as Error)?.message || this.tr("Could not download the response file.", "Não foi possível baixar o arquivo da resposta."), "error");
    }
  }

  /** Codex reports its limits only when asked; the chat asks at most once a minute. */
  async refreshRateLimits(session: HubSession) {
    if (session.agent !== "codex") return;
    const target = this.resolveSessionTarget(session);
    const cacheKey = `${target.computerId}:${session.agent}`;
    if (Date.now() - (this.rateLimitRefreshes.get(cacheKey) || 0) < 60_000) return;
    this.rateLimitRefreshes.set(cacheKey, Date.now());
    try {
      await this.command({ type: "refresh_rate_limits", agent: session.agent }, { computerId: target.computerId });
    } catch {
      this.rateLimitRefreshes.delete(cacheKey);
    }
  }

  /** The board's requests, sent through the gateway: the same board as the Workspace runs on the phone. */
  get workflowBackend(): WorkflowBoardBackend {
    const data = async <T>(command: CommandInput, refresh = false) => (await this.command(command, { refresh })).data as T;
    const run = (type: "approve_workflow_handoff" | "advance_workflow" | "pause_workflow" | "resume_workflow" | "retry_workflow_step" | "skip_workflow_step" | "cancel_workflow") =>
      async (workflowId: string) => {
        if (!(await this.verify())) throw new Error(this.tr("Device verification was not completed.", "A verificação do aparelho não foi concluída."));
        return data<WorkflowRun>({ type, workflowId }, true);
      };
    return {
      roleContract: (role) => data({ type: "get_workflow_role_contract", role } as CommandInput),
      previewContext: (group, connectionId, objective) => data({ type: "preview_workflow_context", group, connectionId, objective } as CommandInput),
      loadRun: async (workflowId) => (this.snapshot?.workflowHistory ?? [])
        .filter((record) => record.run.workflowId === workflowId)
        .sort((left, right) => right.run.updatedAt - left.run.updatedAt)[0]?.run ?? null,
      startRun: async (group, objective) => {
        if (!(await this.verify())) throw new Error(this.tr("Device verification was not completed.", "A verificação do aparelho não foi concluída."));
        await this.command({ type: "save_workflow_group", group } as CommandInput, { refresh: false });
        return data<WorkflowRun>({ type: "start_workflow", workflowId: group.id, objective }, true);
      },
      approve: run("approve_workflow_handoff"),
      answer: async (workflowId, answer) => {
        if (!(await this.verify())) throw new Error(this.tr("Device verification was not completed.", "A verificação do aparelho não foi concluída."));
        return data<WorkflowRun>({ type: "answer_workflow_question", workflowId, answer }, true);
      },
      advance: run("advance_workflow"),
      pause: run("pause_workflow"),
      resume: run("resume_workflow"),
      retry: run("retry_workflow_step"),
      skip: run("skip_workflow_step"),
      cancel: run("cancel_workflow"),
      onRunChanged: async (callback) => {
        this.runListeners.add(callback);
        return () => this.runListeners.delete(callback);
      },
    };
  }

  private slashRequests = new Map<string, Promise<AgentSlashCommand[]>>();

  /** The agent's commands and skills, asked once per session (a failure is retried next time). */
  slashCommands(sessionId: string): Promise<AgentSlashCommand[]> {
    let request = this.slashRequests.get(sessionId);
    if (!request) {
      const target = this.resolveSessionTarget(sessionId);
      request = this.command({ type: "list_slash_commands", sessionId: target.rawSessionId }, { refresh: false, computerId: target.computerId })
        .then((response) => (response.data as AgentSlashCommand[]) ?? [])
        .catch((error) => { this.slashRequests.delete(sessionId); throw error; });
      this.slashRequests.set(sessionId, request);
    }
    return request;
  }

  async searchPaths(sessionId: string, query: string): Promise<PathMention[]> {
    const target = this.resolveSessionTarget(sessionId);
    const response = await this.command({ type: "search_paths", sessionId: target.rawSessionId, query }, { refresh: false, computerId: target.computerId });
    return (response.data as PathMention[]) ?? [];
  }

  async modelSettings(sessionId: string): Promise<CodexThreadModelSettings | null> {
    const target = this.resolveSessionTarget(sessionId);
    try {
      return (await this.command({ type: "get_model_settings", sessionId: target.rawSessionId }, { refresh: false, computerId: target.computerId })).data as CodexThreadModelSettings;
    } catch {
      return null;
    }
  }

  async setModelSettings(sessionId: string, model: string, effort: string): Promise<CodexThreadModelSettings | null> {
    const target = this.resolveSessionTarget(sessionId);
    try {
      return (await this.command({ type: "set_model_settings", sessionId: target.rawSessionId, model, effort }, { refresh: false, computerId: target.computerId })).data as CodexThreadModelSettings;
    } catch (error) {
      this.showBanner((error as Error).message, "error");
      return null;
    }
  }

  async subagentTimeline(sessionId: string, activityId: string) {
    const target = this.resolveSessionTarget(sessionId);
    return ((await this.command({ type: "get_subagent_timeline", sessionId: target.rawSessionId, activityId }, { refresh: false, computerId: target.computerId })).data ?? []) as import("$lib/domain").SessionActivity[];
  }

  async saveWorkflowGroup(group: WorkflowGroupDefinition) {
    await this.command({ type: "save_workflow_group", group } as CommandInput);
  }

  async deleteWorkflowGroup(workflowId: string) {
    await this.command({ type: "delete_workflow_group", workflowId } as CommandInput);
  }

  async compactSession(session: HubSession): Promise<boolean> {
    if (!(await this.verify())) return false;
    const target = this.resolveSessionTarget(session);
    try {
      await this.command({ type: "compact_session", sessionId: target.rawSessionId }, { computerId: target.computerId });
      this.showBanner(this.tr("Context compaction started.", "Compactação de contexto iniciada."), "success");
      return true;
    } catch (error) {
      this.showBanner((error as Error).message || this.tr("Could not compact this session.", "Não foi possível compactar esta sessão."), "error");
      return false;
    }
  }

  async listMcpServers(sessionId: string, probe = false): Promise<McpServer[]> {
    const target = this.resolveSessionTarget(sessionId);
    const response = await this.command({ type: "list_mcp_servers", sessionId: target.rawSessionId, probe }, { refresh: false, computerId: target.computerId });
    return (response.data as McpServer[]) ?? [];
  }

  async startMcpLogin(sessionId: string, serverName: string): Promise<{ loginId: string }> {
    if (!(await this.verify())) throw new Error(this.tr("Device verification was not completed.", "A verificação do aparelho não foi concluída."));
    const target = this.resolveSessionTarget(sessionId);
    const response = await this.command({ type: "start_mcp_login", sessionId: target.rawSessionId, serverName }, { refresh: false, computerId: target.computerId });
    return (response.data as { loginId: string }) ?? { loginId: "" };
  }

  async cancelMcpLogin(loginId: string, sessionId?: string): Promise<boolean> {
    const target = sessionId ? this.resolveSessionTarget(sessionId) : null;
    const response = await this.command({ type: "cancel_mcp_login", loginId }, { refresh: false, computerId: target?.computerId ?? null });
    return Boolean((response.data as { cancelled?: boolean } | undefined)?.cancelled);
  }

  async logoutMcpServer(sessionId: string, serverName: string): Promise<McpActionResult> {
    if (!(await this.verify())) return { ok: false, message: this.tr("Verification cancelled.", "Verificação cancelada.") };
    const target = this.resolveSessionTarget(sessionId);
    const response = await this.command({ type: "logout_mcp_server", sessionId: target.rawSessionId, serverName }, { refresh: false, computerId: target.computerId });
    return (response.data as McpActionResult) ?? { ok: true, message: "" };
  }

  async toggleMcpServer(sessionId: string, serverName: string, enabled: boolean): Promise<McpActionResult> {
    if (!(await this.verify())) return { ok: false, message: this.tr("Verification cancelled.", "Verificação cancelada.") };
    const target = this.resolveSessionTarget(sessionId);
    const response = await this.command({ type: "toggle_mcp_server", sessionId: target.rawSessionId, serverName, enabled }, { refresh: false, computerId: target.computerId });
    return (response.data as McpActionResult) ?? { ok: true, message: "" };
  }

  async removeMcpServer(sessionId: string, serverName: string, scope?: string): Promise<McpActionResult> {
    if (!(await this.verify())) return { ok: false, message: this.tr("Verification cancelled.", "Verificação cancelada.") };
    const target = this.resolveSessionTarget(sessionId);
    const response = await this.command({ type: "remove_mcp_server", sessionId: target.rawSessionId, serverName, scope: scope ?? null }, { refresh: false, computerId: target.computerId });
    return (response.data as McpActionResult) ?? { ok: true, message: "" };
  }

  async addMcpServer(sessionId: string, request: Omit<McpAddRequest, "agent" | "cwd">): Promise<McpActionResult> {
    if (!(await this.verify())) return { ok: false, message: this.tr("Verification cancelled.", "Verificação cancelada.") };
    const target = this.resolveSessionTarget(sessionId);
    const response = await this.command(
      {
        type: "add_mcp_server",
        sessionId: target.rawSessionId,
        name: request.name,
        transport: request.transport,
        url: request.url ?? null,
        command: request.command ?? null,
        args: request.args ?? [],
        scope: request.scope ?? null,
        headers: request.headers ?? [],
        env: request.env ?? [],
      },
      { refresh: false, computerId: target.computerId },
    );
    return (response.data as McpActionResult) ?? { ok: true, message: "" };
  }

  async prepareChatMentions(
    sourceSessionId: string,
    mentions: Array<{ sessionId: string; mode: ChatMentionMode }>,
    budget: number,
  ): Promise<PreparedChatMentions> {
    const sourceTarget = this.resolveSessionTarget(sourceSessionId);
    const normalizedMentions = mentions.map((mention) => ({
      sessionId: this.resolveSessionTarget(mention.sessionId).rawSessionId,
      mode: mention.mode,
    }));
    const response = await this.command(
      { type: "prepare_chat_mentions", sourceSessionId: sourceTarget.rawSessionId, mentions: normalizedMentions, budget },
      { refresh: false, computerId: sourceTarget.computerId },
    );
    return (response.data as PreparedChatMentions) ?? { transport: "", delegatableCount: 0, redactions: 0, skipped: 0 };
  }

  async sendChatHandoff(
    sourceSessionId: string,
    targetSessionId: string,
    instruction: string,
    includeContext = true,
  ): Promise<unknown> {
    if (!(await this.verify())) throw new Error(this.tr("Device verification was not completed.", "A verificação do aparelho não foi concluída."));
    const sourceTarget = this.resolveSessionTarget(sourceSessionId);
    const destTarget = this.resolveSessionTarget(targetSessionId);
    const response = await this.command(
      { type: "send_chat_handoff", sourceSessionId: sourceTarget.rawSessionId, targetSessionId: destTarget.rawSessionId, instruction, includeContext },
      { refresh: true, computerId: sourceTarget.computerId },
    );
    return response.data;
  }

  async listNotes(sessionId: string, query: string): Promise<SessionNote[]> {
    const target = this.resolveSessionTarget(sessionId);
    const response = await this.command({ type: "list_notes", sessionId: target.rawSessionId, query }, { refresh: false, computerId: target.computerId });
    return (response.data as SessionNote[]) ?? [];
  }

  async prepareAttachedNotes(noteIds: string[], budget: number, sessionId?: string): Promise<{ transport: string; redactions: number; skipped: number }> {
    const target = sessionId ? this.resolveSessionTarget(sessionId) : null;
    const response = await this.command({ type: "prepare_attached_notes", noteIds, budget }, { refresh: false, computerId: target?.computerId ?? null });
    return (response.data as { transport: string; redactions: number; skipped: number }) ?? { transport: "", redactions: 0, skipped: 0 };
  }
}

export function sessionName(session: HubSession) {
  const custom = String(session.sessionName || "").trim();
  return custom || String(session.project || "").trim() || String(session.agentLabel || "AI").trim();
}
