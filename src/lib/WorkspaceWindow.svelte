<script lang="ts">
  import RemoteComputerBadge from "$lib/RemoteComputerBadge.svelte";
  import { onMount, tick, type ComponentProps } from "svelte";
  import { fade, fly, slide } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { sessionLauncherTransition } from "$lib/sessionLauncherTransition";
  import { emit, listen } from "@tauri-apps/api/event";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { appUpdates, startAppUpdatesPeer } from "$lib/appUpdateRuntime";
  import UpdateBanner from "$lib/UpdateBanner.svelte";
  import ConnectionBadges from "$lib/ConnectionBadges.svelte";
  import DevicePlatformIcon from "$lib/DevicePlatformIcon.svelte";
  import AppUpdateNotice from "$lib/AppUpdateNotice.svelte";
  import { availableMonitors, getCurrentWindow } from "@tauri-apps/api/window";
  import QRCode from "qrcode";
  import QrCode from "$lib/QrCode.svelte";
  import BrandIcon from "$lib/BrandIcon.svelte";
  import LumeLogo from "$lib/LumeLogo.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import CodexCliAssociationDialog from "$lib/CodexCliAssociationDialog.svelte";
  import CodexTakeoverDialog from "$lib/CodexTakeoverDialog.svelte";
  import { requiresCodexCliTakeover } from "$lib/sessionCapabilities";
  import AgentConnectionDialog from "$lib/AgentConnectionDialog.svelte";
  import AgentSetupCards from "$lib/AgentSetupCards.svelte";
  import CliInstallDialog from "$lib/CliInstallDialog.svelte";
  import MacosAutomationDialog from "$lib/MacosAutomationDialog.svelte";
  import { agentConnectionMessage } from "$lib/agentConnection";
  import { macosAutomationMessage } from "$lib/macosAutomation";
  import WorkspaceHeaderIcon from "$lib/WorkspaceHeaderIcon.svelte";
  import WorkspaceSidebarToggleIcon from "$lib/WorkspaceSidebarToggleIcon.svelte";
  import { copyResolvedColorTokens } from "$lib/floatingTheme";
  import { ensureCustomFonts, importCustomFont, listCustomFonts, removeCustomFont, type CustomFont } from "$lib/fonts";
  import { appearanceAttributes, appearanceThemes, backdropBackground, backdropColors, backdropEffects, normalizeBackdrop, normalizePanelOpacity, normalizePanelStyle, paintedBackdrop, workspaceCanvas } from "$lib/appearance";
  import LiveWallpaper from "$lib/LiveWallpaper.svelte";
  import LiveWallpaperPicker from "$lib/LiveWallpaperPicker.svelte";
  import { normalizeMascot } from "$lib/effortMood";
  import AppearanceSettings from "$lib/AppearanceSettings.svelte";
  import FontSettings from "$lib/FontSettings.svelte";
  import LookHero from "$lib/LookHero.svelte";
  import SettingSlider from "$lib/SettingSlider.svelte";
  import WorkspaceSettings from "$lib/WorkspaceSettings.svelte";
  import { appearanceLooks, firstPreferences, keepOwnLook, lookPatch, plainLook } from "$lib/appearanceLooks";
  import type { AppearanceTab } from "$lib/appearanceTabs";
  import type { SettingsPage } from "$lib/settingsIndex";
  import ContextCompactionSettings from "$lib/ContextCompactionSettings.svelte";
  import { isContextCompactionCustomized, mirrorLegacyContextCompaction, normalizeContextCompaction, readLegacyContextCompaction } from "$lib/contextCompaction";
  import { applyInterfaceScale } from "$lib/interfaceScale";
  import LumeSelect from "$lib/LumeSelect.svelte";
  import RemoteComputers from "$lib/RemoteComputers.svelte";
  import { collectAgentAlerts } from "$lib/agentAlerts";
  import { hasUsageAlertDismissal, usageAlertDismissals } from "$lib/usageAlertDismissals";
  import SystemBannerStack, { type SystemBannerItem } from "$lib/SystemBannerStack.svelte";
  import { PAIR_REQUEST_EVENT, pairRequestBanner } from "$lib/pairRequests";
  import WorkspaceInspector from "$lib/WorkspaceInspector.svelte";
  import WorkspaceReviewCenter from "$lib/WorkspaceReviewCenter.svelte";
  import WorkspaceSessionPane from "$lib/WorkspaceSessionPane.svelte";
  import WorkflowBoard from "$lib/WorkflowBoard.svelte";
  import WorkflowRoleIcon from "$lib/WorkflowRoleIcon.svelte";
  import { desktopWorkflowBackend } from "$lib/workflowBoardBackend";
  import { boardLayoutNames, chainGroupFromSessions, newerRun, presenceTone, runIsActive, sessionWorkflowPresence, sidebarWorkflows, workflowGroupName, type PresenceTone, type SidebarWorkflow, type WorkflowPresence, type WorkflowStripAction } from "$lib/workflowPresence";
  import { defaultRole, newGroup } from "$lib/workflowBoard";
  import WorkspaceExtensions from "$lib/WorkspaceExtensions.svelte";
  import GuidedTour from "$lib/GuidedTour.svelte";
  import { boardTour, boardTourKey, workspaceTour, workspaceTourKey } from "$lib/tours";
  import { tourDemoSession } from "$lib/tourDemoSession";
  import ThreadAvatar from "$lib/ThreadAvatar.svelte";
  import WorkspaceStart from "$lib/WorkspaceStart.svelte";
  import SessionEnvironmentMenu from "$lib/SessionEnvironmentMenu.svelte";
  import { sessionShells } from "$lib/sessionShells";
  import { hasOpenWorkspacePane, resolveLiveResumableSession, resolveWorkspaceSessionId, type WorkspaceSessionReference } from "$lib/sessionIdentity";
  import { noteSubagentInteraction, parentWaitingForSubagents, subagentsForSession } from "$lib/workspaceAgents";
  import { WorkspaceStartup } from "$lib/workspaceStartup";
  import { openPaneAlongside } from "$lib/workspacePaneLayout";
  import { sidebarGroupsKey } from "$lib/sidebarGroups";
  import { keepInView } from "$lib/keepInView";
  import { defaultComposerTriggers, normalizeComposerTriggers, validateComposerTriggers, type ComposerTriggerKey } from "$lib/composerTriggers";
  import type { PromptJumpRequest, PromptJumpTarget } from "$lib/tokenUsage";
  import WorkspaceNotes from "$lib/WorkspaceNotes.svelte";
  import WorkspaceAutomations from "$lib/WorkspaceAutomations.svelte";
  import CommandPalette from "$lib/CommandPalette.svelte";
  import type { PaletteCommand } from "$lib/commandPalette";
  import type { GlobalMessageHit, SessionNote, WorkspaceFileHit } from "$lib/domain";
  import type { AgentKind, CompanionStatus, ContextCompactionSettings as ContextCompactionConfig, ExternalAgentPlugin, IntegrationDiagnostic, IntegrationStatus, InternalService, MobileGatewayStatus, MobilePairingOffer, MobileScope, PairedDevice, PendingPairRequest, Preferences, ResumableSession, WorkflowGroupDefinition, WorkflowRole, WorkflowRoleContract, WorkflowRun } from "$lib/domain";
  import type { ExternalWriterConflict, HubSession } from "$lib/hubProtocol";
  import type { Language } from "$lib/i18n";
  import { displayText } from "$lib/i18n";
  import {
    beginMobilePairing,
    canLinkCodexCli,
    isUnidentifiedCodexCli,
    configureIntegration,
    configureVscode,
    defaultPreferences,
    diagnoseIntegration,
    disableMobileGateway,
    disableMobileRelay,
    enableMobileGateway,
    enableMobileRelay,
    installExternalPlugin,
    loadExternalPlugins,
    loadHubSnapshot,
    loadHubSession,
    listExternalWriterConflicts,
    listRemoteAuthRequired,
    loadIntegrationStatuses,
    loadCliInstallPlans,
    loadResumableSessions,
    loadMobileGatewayStatus,
    loadOverlayPosition,
    loadPairedDevices,
    loadPreferences,
    openWorkspaceFile,
    markWorkspaceFrontendReady,
    reportWorkspaceFrontendFailure,
    loadVscodeStatus,
    launchAgentSession,
    refreshAgentRateLimits,
    removeExternalPlugin,
    renameSession,
    revealBrowserCompanion,
    revealPluginDirectory,
    revokePairedDevice,
    savePreferences,
    watchShortcutRegistrationError,
    setNativeFileDialogActive,
    setPairedDeviceScopes,
    takeControlSession,
    cancelExternalWriterAttempt,
    forkCodexThread,
    terminateSession,
    returnToOrbWindow,
    type CliInstallPlan,
  } from "$lib/lume";

  type SettingsDataResource =
    | "integrations"
    | "vscode"
    | "externalPlugins"
    | "mobileStatus"
    | "pairedDevices"
    | "monitors";

  const settingsPageResources: Record<SettingsPage, SettingsDataResource[]> = {
    appearance: [],
    preferences: ["monitors"],
    agents: ["integrations"],
    companions: ["vscode"],
    externalDetectors: ["externalPlugins"],
    shortcuts: [],
    projectProfiles: ["integrations", "monitors"],
    remoteComputers: [],
    mobileAccess: ["mobileStatus", "pairedDevices"],
  };

  type WorkspaceDropIntent = {
    kind: "insert" | "replace" | "move";
    index: number;
    left: number;
    width: number;
  };

  type WorkspaceDropGeometry = {
    bounds: DOMRect;
    panes: Array<{ node: HTMLElement; bounds: DOMRect }>;
  };

  type PaneHeaderGesture = {
    pointerId: number;
    captureTarget: HTMLElement;
    sessionId: string;
    startX: number;
    startY: number;
    lastX: number;
    lastY: number;
    holdTimer: number;
    mode: "pending" | "relocating";
    layoutReady: boolean;
    previousMaximizedPaneId: string | null;
  };

  let liveSessions = $state<HubSession[]>([]);
  // With no chat open, the Workspace tour shows an example one so every step has something to point at.
  let tourDemo = $state<HubSession | null>(null);
  let tourDemoRestore: { primaryId: string | null; secondaryId: string | null; tertiaryId: string | null; focusedPaneId: string | null } | null = null;
  const sessions = $derived(tourDemo ? [tourDemo, ...liveSessions] : liveSessions);
  let externalWriterConflicts = $state<Record<string, ExternalWriterConflict>>({});
  // Only what is needed to paint the loading screen in the user's own look is remembered locally.
  const appearanceSnapshotKey = "lume:appearance-snapshot:v1";
  const appearanceKeys = [
    "language", "darkMode", "appearanceTheme", "accentColor", "accentOpacity", "darkBase", "lightBase", "uiFont", "codeFont", "interfaceScale",
    "workspaceBackgroundColor", "workspaceBackgroundOpacity", "workspaceLightBackgroundColor", "workspaceLightBackgroundOpacity",
    "workspaceDarkBackgroundColor", "workspaceDarkBackgroundOpacity", "customDarkSurfaces", "customLightSurfaces", "backdrop", "panelStyle", "panelOpacity",
  ] as const satisfies readonly (keyof Preferences)[];
  function savedAppearance(): Partial<Preferences> {
    try {
      const raw = JSON.parse(localStorage.getItem(appearanceSnapshotKey) || "{}");
      return Object.fromEntries(appearanceKeys.filter((key) => key in raw).map((key) => [key, raw[key]]));
    } catch { return {}; }
  }
  let preferences = $state<Preferences>({ ...structuredClone(defaultPreferences), ...savedAppearance() });
  $effect(() => { void applyInterfaceScale(preferences.interfaceScale); });
  $effect(() => {
    const snapshot = Object.fromEntries(appearanceKeys.map((key) => [key, preferences[key]]));
    try { localStorage.setItem(appearanceSnapshotKey, JSON.stringify(snapshot)); } catch { /* The loading screen then falls back to the defaults. */ }
  });
  let language = $state<Language>(preferences.language);
  let systemDark = $state(typeof matchMedia === "function" && matchMedia("(prefers-color-scheme: dark)").matches);
  let settingsOpen = $state(false);
  let settingsLoading = $state(false);
  let settingsLoadingSections = $state<SettingsPage[]>([]);
  /** The page open in the settings; without one they show their home. */
  let settingsPage = $state<SettingsPage | null>(null);
  let appearanceTab = $state<AppearanceTab>("looks");
  let settingsSaving = $state(false);
  let settingsError = $state("");
  let customFonts = $state<CustomFont[]>([]);
  async function importFont(target: "uiFont" | "codeFont") {
    const selected = await withNativeDialog(() => openDialog({ multiple: false, directory: false, title: tr("Import a font", "Importar uma fonte"), filters: [{ name: tr("Fonts", "Fontes"), extensions: ["ttf", "otf", "woff", "woff2"] }] }));
    if (typeof selected !== "string") return;
    try {
      const font = await importCustomFont(selected);
      customFonts = [...customFonts, font];
      await savePreferencePatch({ [target]: "custom:" + font.id } as Partial<Preferences>);
    } catch (reason) { settingsError = String(reason).replace(/^Error:\s*/, ""); }
  }
  async function deleteFont(font: CustomFont) {
    await removeCustomFont(font.id).catch(() => undefined);
    customFonts = customFonts.filter((item) => item.id !== font.id);
    const patch: Partial<Preferences> = {};
    if (preferences.uiFont === "custom:" + font.id) patch.uiFont = "default";
    if (preferences.codeFont === "custom:" + font.id) patch.codeFont = "default";
    if (Object.keys(patch).length) await savePreferencePatch(patch);
  }
  onMount(() => { void listCustomFonts().then((fonts) => { customFonts = fonts; }).catch(() => undefined); });
  const settingsResourceLoadedAt = new Map<SettingsDataResource, number>();
  const settingsResourceRequests = new Map<SettingsDataResource, Promise<void>>();
  const settingsPageRequests = new Map<SettingsPage, Promise<void>>();
  let settingsResourceLoadingCount = 0;
  let shortcutRegistrationError = $state<string | null>(null);
  let settingsMessage = $state("");
  const wallpapers = { Picture: LiveWallpaper, Scenes: LiveWallpaperPicker };
  let integrations = $state<IntegrationStatus[]>([]);
  let cliPlans = $state<CliInstallPlan[]>([]);
  let installingPlan = $state<CliInstallPlan | null>(null);
  let connectionAgent = $state<IntegrationStatus["kind"] | null>(null);
  let connectionMessage = $state("");
  let automationRequired = $state(false);
  let integrationDiagnostics = $state<Partial<Record<IntegrationStatus["kind"], IntegrationDiagnostic>>>({});
  let configuringIntegration = $state<IntegrationStatus["kind"] | null>(null);
  let diagnosingIntegration = $state<IntegrationStatus["kind"] | null>(null);
  let antigravityHookConfirmation = $state(false);
  let vscodeStatus = $state<CompanionStatus>({ installed: false, configured: false, detail: "" });
  let configuringVscode = $state(false);
  let externalPlugins = $state<ExternalAgentPlugin[]>([]);
  let installingPlugin = $state(false);
  let monitors = $state<Array<{ id: string; label: string }>>([]);
  let selectedProfileKey = $state<string | null>(null);
  let shortcutEditorKey = $state<"openShortcut" | "globalShortcut" | "newSessionShortcut" | "whiteboardShortcut" | "workspaceShortcut" | null>(null);
  let shortcutDraft = $state("");
  let mobileStatus = $state<MobileGatewayStatus | null>(null);
  let pairedDevices = $state<PairedDevice[]>([]);
  let pairingOffer = $state<MobilePairingOffer | null>(null);
  let pairingQr = $state<string | null>(null);
  let mobileBusy = $state(false);
  let dismissedAgentAlertIds = $state<string[]>([]);
  let pairRequestBanners = $state<SystemBannerItem[]>([]);
  let remoteAuthBanners = $state<SystemBannerItem[]>([]);
  let remoteAuthRevision = 0;
  let rateLimitRefreshRequested = false;
  let antigravityRateLimitRefreshRequested = false;
  let resetConfirming = $state(false);
  let loading = $state(true);
  let internalServices = $state<InternalService[]>([]);
  let expandedSubagentSessions = $state<Set<string>>(new Set());
  let sidebarCollapsed = $state(false);
  let sidebarTextHidden = $state(false);
  let sidebarElement = $state<HTMLElement | null>(null);
  const sidebarMotion = new WeakMap<HTMLElement, Animation>();
  let sidebarToggleBusy = false;
  const observedSubagentIds = new Map<string, Set<string>>();
  let subagentRevision = $state(0);
  let error = $state("");
  let query = $state("");
  let searchOpen = $state(false);
  let searchInput = $state<HTMLInputElement | null>(null);
  let headerControl = $state<"project" | null>(null);
  let sessionContextMenu = $state<{ sessionId: string; x: number; y: number; confirming: boolean; renaming: boolean } | null>(null);
  let sessionContextBusy = $state(false);
  let sessionContextError = $state("");
  let sessionContextNode = $state<HTMLDivElement | null>(null);
  let sessionRenameDraft = $state("");
  let cliAssociationSessionId = $state<string | null>(null);
  let renameTakeoverSession = $state<HubSession | null>(null);
  let streamMessages = $state(true);
  let showResponseTime = $state(false);
  let workspaceBackgroundImage = $state("");
  // The picture stays saved while something else is behind the chats.
  let workspaceBackgroundImageShown = $state(true);
  let workspaceBackgroundImageOpacity = $state(100);
  // Where the image sits when it is larger than the window: 0 is one edge, 100 the other.
  let workspaceBackgroundImageOffset = $state({ x: 50, y: 50 });
  let agentMessageSurface = $state(true);
  let workspaceBackgroundInput = $state<HTMLInputElement | null>(null);
  // The sidebar can show all chats, workflows, or workflows organized alongside chat groups.
  type SidebarTab = "all" | "workflows" | "groups";
  const sidebarTabKey = "lume:workspace-sidebar-tab:v1";
  let sidebarTab = $state<SidebarTab>((() => {
    try { const saved = localStorage.getItem(sidebarTabKey); return saved === "workflows" || saved === "groups" ? saved : "all"; }
    catch { return "all"; }
  })());
  function chooseSidebarTab(tab: SidebarTab) {
    sidebarTab = tab;
    try { localStorage.setItem(sidebarTabKey, tab); }
    catch { /* The tab still changes for this run when storage is unavailable. */ }
  }
  let projectFilter = $state("all");
  let primaryId = $state<string | null>(null);
  let secondaryId = $state<string | null>(null);
  let tertiaryId = $state<string | null>(null);
  let focusedPaneId = $state<string | null>(null);
  let maximizedPaneId = $state<string | null>(null);
  let inspectorOpen = $state(true);
  let boardOpen = $state(false);
  let extensionsOpen = $state(false);
  let notesOpen = $state(false);
  let automationsOpen = $state(false);
  let paletteOpen = $state(false);
  let automationBanners = $state<SystemBannerItem[]>([]);
  // A prompt a chat should scroll to; the pane showing that session handles it.
  let promptJumpRequest = $state<PromptJumpRequest | null>(null);
  let promptJumpNonce = 0;
  function requestPromptJump(sessionId: string, target: PromptJumpTarget) {
    promptJumpRequest = { ...target, sessionId, nonce: ++promptJumpNonce };
  }
  let activeTour = $state<"workspace" | "board" | null>(null);
  let boardTourTimer = 0;
  // The board, extensions, notes and automations take over the stage: the chats, inspector and review step aside.
  const stageTakeover = $derived(boardOpen || extensionsOpen || notesOpen || automationsOpen);
  let boardMounted = $state(false);
  let inspectorSection = $state<"session" | "repository">("session");
  let reviewOpen = $state(false);
  let reviewWide = $state(false);
  let reviewInitialPath = $state<string | undefined>();
  // A commit opened from the repository history shows its review over the chats, beside the open inspector.
  let reviewCommit = $state<{ oid: string; subject: string } | null>(null);
  let reviewOverlay = $state(false);
  let reviewWorktree = $state(false);
  let inspectorBeforeReview = $state(false);
  let splitRatio = $state(0.5);
  let tertiaryRatio = $state(0.34);
  let resizingDivider = $state<0 | 1 | null>(null);
  let draggingSessionId = $state<string | null>(null);
  let headerRelocatingSessionId = $state<string | null>(null);
  let workspaceDropIntent = $state<WorkspaceDropIntent | null>(null);
  let sidebarReleaseIntent = $state(false);
  let showDragPreview = $state(false);
  /** While the dragged agent is over the board, the board shows it as a card and the floating preview steps aside. */
  let dragOverBoard = $state(false);
  let dragPreviewElement = $state<HTMLDivElement | null>(null);
  let dragPreviewFrame = 0;
  let dragPreviewPosition: { x: number; y: number } | null = null;
  let dragPreviewTarget: { x: number; y: number } | null = null;
  let dragPreviewVelocity = { x: 0, y: 0 };
  let dragPreviewReducedMotion = false;
  let paneHeaderGesture: PaneHeaderGesture | null = null;
  let launcherOpen = $state(false);
  let launcherRoot = $state<HTMLDivElement | null>(null);
  let launcherPopoverNode: HTMLDivElement | null = null;
  let launching = $state<IntegrationStatus["kind"] | null>(null);
  let launchingSessionId = $state<string | null>(null);
  let launchingPhase = $state<"choosing" | "opening" | null>(null);
  let resumeAgent = $state<IntegrationStatus["kind"] | null>(null);
  let resumableSessions = $state<ResumableSession[]>([]);
  let loadingResumeAgent = $state<IntegrationStatus["kind"] | null>(null);

  async function openAgentSearch() {
    launcherOpen = false;
    sidebarCollapsed = false;
    searchOpen = true;
    await tick();
    searchInput?.focus();
  }

  function closeAgentSearch() {
    searchOpen = false;
    query = "";
  }

  async function toggleSidebar() {
    if (sidebarToggleBusy) return;
    sidebarToggleBusy = true;
    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (sidebarCollapsed && !reducedMotion) sidebarTextHidden = true;
    if (!sidebarCollapsed && !reducedMotion) {
      sidebarTextHidden = true;
      await new Promise<void>((resolve) => window.setTimeout(resolve, 110));
    }
    const movingNodes = sidebarElement
      ? [...sidebarElement.querySelectorAll<HTMLElement>(".brand-mark, .sidebar-toggle, .header-control-icon, .header-selectors > .inspector-button, .header-utilities button, .session-launcher > button, .session-icon")]
        .filter((node) => node.getClientRects().length && node.getBoundingClientRect().bottom > 0)
        .slice(0, 32)
      : [];
    const originalRects = new Map(movingNodes.map((node) => [node, node.getBoundingClientRect()]));
    for (const node of movingNodes) sidebarMotion.get(node)?.cancel();
    sidebarCollapsed = !sidebarCollapsed;
    if (sidebarCollapsed) {
      closeAgentSearch();
      headerControl = null;
      launcherOpen = false;
      sessionContextMenu = null;
      workflowMenu = null;
    }
    await tick();
    if (reducedMotion) {
      sidebarTextHidden = false;
      sidebarToggleBusy = false;
      return;
    }
    for (const node of movingNodes) {
      if (!node.isConnected || !node.getClientRects().length) continue;
      const before = originalRects.get(node);
      if (!before) continue;
      const after = node.getBoundingClientRect();
      const x = before.left - after.left;
      const y = before.top - after.top;
      if (Math.abs(x) < 2 && Math.abs(y) < 2) continue;
      const animation = node.animate(
        [{ transform: `translate(${x}px, ${y}px)` }, { transform: "translate(0, 0)" }],
        { duration: sidebarCollapsed ? 220 : 260, easing: "cubic-bezier(.16, 1, .3, 1)" },
      );
      sidebarMotion.set(node, animation);
    }
    if (!sidebarCollapsed) {
      await new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
    }
    sidebarTextHidden = false;
    sidebarToggleBusy = false;
  }

  function openHeaderControl(control: "project") {
    sidebarCollapsed = false;
    headerControl = control;
  }
  let launchError = $state("");
  let pendingOpenedSession: { nativeId?: string; agent: string; knownIds: Set<string>; startedAt: number; replacePaneId?: string } | null = null;
  let workbenchElement = $state<HTMLElement | null>(null);
  let workspaceDropGeometry: WorkspaceDropGeometry | null = null;

  const workspaceLayoutKey = "lume:workspace-layout:v1";
  let restoredPaneReferences: Record<string, WorkspaceSessionReference> = {};
  const workspaceStreamMessagesKey = "lume:workspace-stream-messages:v1";
  const workspaceResponseTimeKey = "lume:workspace-response-time:v1";
  const workspaceBackgroundImageKey = "lume:workspace-background-image:v1";
  const workspaceBackgroundImageOpacityKey = "lume:workspace-background-image-opacity:v1";
  const workspaceBackgroundImageHiddenKey = "lume:workspace-background-image-hidden:v1";
  const workspaceBackgroundImageOffsetKey = "lume:workspace-background-image-offset:v1";
  const agentMessageSurfaceKey = "lume:workspace-agent-message-surface:v1";

  function setShowResponseTime(enabled: boolean) {
    showResponseTime = enabled;
    try { localStorage.setItem(workspaceResponseTimeKey, String(enabled)); }
    catch { /* The preference remains active for this window. */ }
  }

  function setStreamMessages(enabled: boolean) {
    streamMessages = enabled;
    try { localStorage.setItem(workspaceStreamMessagesKey, String(enabled)); }
    catch { /* The preference remains active for this window. */ }
  }

  function loadBackgroundImage(file: File) {
    if (!file.type.startsWith("image/") || file.size > 24 * 1024 * 1024) {
      settingsError = tr("Choose an image smaller than 24 MB.", "Escolha uma imagem menor que 24 MB.");
      return;
    }
    settingsError = "";
    const source = URL.createObjectURL(file);
    const image = new Image();
    image.onload = () => {
      try {
        const maximum = 2200;
        const scale = Math.min(1, maximum / Math.max(image.naturalWidth, image.naturalHeight));
        const canvas = document.createElement("canvas");
        canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
        canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
        const context = canvas.getContext("2d");
        if (!context) throw new Error("canvas");
        context.drawImage(image, 0, 0, canvas.width, canvas.height);
        let dataUrl = canvas.toDataURL("image/webp", .84);
        if (dataUrl.length > 3_600_000) {
          const compactScale = Math.min(1, 1600 / Math.max(canvas.width, canvas.height));
          const compact = document.createElement("canvas");
          compact.width = Math.max(1, Math.round(canvas.width * compactScale));
          compact.height = Math.max(1, Math.round(canvas.height * compactScale));
          compact.getContext("2d")?.drawImage(canvas, 0, 0, compact.width, compact.height);
          dataUrl = compact.toDataURL("image/webp", .76);
        }
        if (dataUrl.length > 3_600_000) throw new Error("size");
        localStorage.setItem(workspaceBackgroundImageKey, dataUrl);
        workspaceBackgroundImage = dataUrl;
        // A new image starts with readable agent messages; the user can turn it off.
        setAgentMessageSurface(true);
        showBackgroundImage();
        settingsMessage = tr("Workspace background updated.", "Fundo do Workspace atualizado.");
      } catch {
        settingsError = tr("This image could not be saved as a background.", "Não foi possível salvar esta imagem como fundo.");
      } finally {
        URL.revokeObjectURL(source);
        if (workspaceBackgroundInput) workspaceBackgroundInput.value = "";
      }
    };
    image.onerror = () => {
      URL.revokeObjectURL(source);
      settingsError = tr("This image could not be read.", "Não foi possível ler esta imagem.");
      if (workspaceBackgroundInput) workspaceBackgroundInput.value = "";
    };
    image.src = source;
  }

  function setBackgroundImageShown(shown: boolean) {
    workspaceBackgroundImageShown = shown;
    try { if (shown) localStorage.removeItem(workspaceBackgroundImageHiddenKey); else localStorage.setItem(workspaceBackgroundImageHiddenKey, "true"); }
    catch { /* Keep the choice for this window. */ }
  }

  /** Puts the user's picture behind the chats, in the place of a scene; without one yet, asks for it. */
  function showBackgroundImage() {
    if (!workspaceBackgroundImage) { workspaceBackgroundInput?.click(); return; }
    setBackgroundImageShown(true);
    const { live, ...paint } = normalizeBackdrop(preferences.backdrop);
    if (live.scene !== "none") void savePreferencePatch({ backdrop: { ...paint, live: { ...live, scene: "none" } } });
  }

  function removeBackgroundImage() {
    workspaceBackgroundImage = "";
    try { localStorage.removeItem(workspaceBackgroundImageKey); }
    catch { /* The background still resets for this window. */ }
    settingsMessage = tr("Custom background removed.", "Fundo personalizado removido.");
  }

  function setAgentMessageSurface(enabled: boolean) {
    agentMessageSurface = enabled;
    try { localStorage.setItem(agentMessageSurfaceKey, String(enabled)); }
    catch { /* Keep the choice for this window. */ }
  }

  function setBackgroundImageOffset(axis: "x" | "y", value: number) {
    workspaceBackgroundImageOffset = { ...workspaceBackgroundImageOffset, [axis]: Math.max(0, Math.min(100, Math.round(value))) };
    try { localStorage.setItem(workspaceBackgroundImageOffsetKey, JSON.stringify(workspaceBackgroundImageOffset)); }
    catch { /* Keep the selected position for this window. */ }
  }

  function resetBackgroundImageOffset() {
    workspaceBackgroundImageOffset = { x: 50, y: 50 };
    try { localStorage.removeItem(workspaceBackgroundImageOffsetKey); }
    catch { /* The position still resets for this window. */ }
  }

  function setBackgroundImageOpacity(value: number) {
    workspaceBackgroundImageOpacity = Math.max(0, Math.min(100, Math.round(value)));
    try { localStorage.setItem(workspaceBackgroundImageOpacityKey, String(workspaceBackgroundImageOpacity)); }
    catch { /* Keep the selected opacity for this window. */ }
  }

  function floatLauncher(node: HTMLDivElement) {
    const anchorElement = node.parentElement as HTMLElement;
    launcherPopoverNode = node;
    document.body.appendChild(node);
    const position = () => {
      const anchor = anchorElement.getBoundingClientRect();
      const width = Math.min(248, window.innerWidth - 16);
      const availableBelow = window.innerHeight - anchor.bottom - 12;
      const availableAbove = anchor.top - 12;
      const above = availableBelow < 220 && availableAbove > availableBelow;
      const maxHeight = Math.max(100, Math.min(420, above ? availableAbove : availableBelow));
      node.dataset.placement = above ? "above" : "below";
      node.style.width = `${width}px`;
      node.style.left = `${Math.max(8, Math.min(window.innerWidth - width - 8, anchor.right - width))}px`;
      node.style.maxHeight = `${maxHeight}px`;
      node.style.top = above ? "auto" : `${anchor.bottom + 5}px`;
      node.style.bottom = above ? `${window.innerHeight - anchor.top + 5}px` : "auto";
      const root = anchorElement.closest<HTMLElement>(".workspace");
      if (root) {
        const styles = getComputedStyle(root);
        copyResolvedColorTokens(root, node, ["raised", "text", "strong", "muted", "line", "subtle", "accent", "accent-soft", "menu-line", "menu-shade"].map((token) => ({ source: `--workspace-${token}` })));
        node.style.fontFamily = styles.fontFamily;
      }
    };
    position();
    window.addEventListener("resize", position);
    window.addEventListener("scroll", position, true);
    return {
      destroy() {
        window.removeEventListener("resize", position);
        window.removeEventListener("scroll", position, true);
        if (launcherPopoverNode === node) launcherPopoverNode = null;
        node.remove();
      },
    };
  }
  const workspaceResizeEdges = [
    "North",
    "NorthEast",
    "East",
    "SouthEast",
    "South",
    "SouthWest",
    "West",
    "NorthWest",
  ] as const;

  // An agent another agent started from its shell (a test run, a script) is listed under the one that started it,
  // and under that one's own parent when it has one, so the list keeps the conversations a person opened.
  const childSessionsBySession = $derived.by(() => {
    const byId = new Map(sessions.map((session) => [session.id, session]));
    const rootOf = (session: HubSession) => {
      let current = session;
      for (let depth = 0; depth < 8; depth += 1) {
        const parent = current.parentSessionId ? byId.get(current.parentSessionId) : undefined;
        if (!parent || parent.id === session.id) break;
        current = parent;
      }
      return current;
    };
    const children = new Map<string, HubSession[]>();
    for (const session of sessions) {
      // One waiting for a permission stays in the list, where it can be answered.
      if (!session.parentSessionId || !byId.has(session.parentSessionId) || session.status === "permission_required" || session.pendingPermission || session.pendingQuestion) continue;
      const root = rootOf(session);
      if (root.id === session.id) continue;
      children.set(root.id, [...(children.get(root.id) ?? []), session]);
    }
    for (const list of children.values()) list.sort((left, right) => right.updatedAt - left.updatedAt);
    return children;
  });
  const childSessionIds = $derived(new Set([...childSessionsBySession.values()].flat().map((session) => session.id)));
  const orderedSessions = $derived.by(() => {
    const paneOrder = [primaryId, secondaryId, tertiaryId];
    const priority: Record<HubSession["status"], number> = {
      permission_required: 0,
      running: 1,
      completed: 2,
      failed: 3,
      waiting_for_input: 4,
    };
    return sessions.filter((session) => !isUnidentifiedCodexCli(session) && !childSessionIds.has(session.id)).sort((left, right) => {
      const leftPane = paneOrder.indexOf(left.id);
      const rightPane = paneOrder.indexOf(right.id);
      if (leftPane !== -1 || rightPane !== -1) {
        if (leftPane === -1) return 1;
        if (rightPane === -1) return -1;
        return leftPane - rightPane;
      }
      return priority[left.status] - priority[right.status] || right.updatedAt - left.updatedAt;
    });
  });
  const workspaceProjects = $derived.by(() => {
    const projects = new Map<string, string>();
    for (const session of orderedSessions) {
      const key = session.remote ? "" : projectKey(session.workingDirectory ?? session.project);
      if (key) projects.set(key, session.project || sessionName(session));
    }
    return Array.from(projects, ([value, label]) => ({ value, label })).sort((left, right) => left.label.localeCompare(right.label));
  });
  // Sessions of other computers stay in the list whatever local project is selected.
  const projectSessions = $derived(projectFilter === "all" ? orderedSessions : orderedSessions.filter((session) => session.remote || projectKey(session.workingDirectory ?? session.project) === projectFilter));
  const subagentsBySession = $derived.by(() => {
    // Expanding a parent records a recent interaction, which can keep completed
    // children visible even when the session snapshot itself did not change.
    void subagentRevision;
    return new Map(sessions.map((session) => [session.id, subagentsForSession(session)]));
  });
  const filteredSessions = $derived.by(() => {
    const needle = query.trim().toLocaleLowerCase();
    return projectSessions.filter((session) => {
      if (!needle) return true;
      return [
        sessionName(session),
        session.project,
        session.agentLabel,
        session.workingDirectory ?? "",
        ...(subagentsBySession.get(session.id) ?? []).map((agent) => agent.label),
        ...(childSessionsBySession.get(session.id) ?? []).map(sessionName),
      ].some((value) => value.toLocaleLowerCase().includes(needle));
    });
  });
  // Agent groups: folders in the sidebar. Kept on this computer; a session belongs to one group.
  type SidebarGroup = { id: string; name: string; collapsed: boolean };
  type SidebarRow =
    | { key: string; kind: "header"; group: SidebarGroup | null; count: number }
    | { key: string; kind: "workflow"; workflow: SidebarWorkflow; members: Array<HubSession | undefined>; expanded: boolean; forced: boolean }
    | { key: string; kind: "session"; session: HubSession; index: number; nested?: { workflowId: string; role: WorkflowRole; roleLabel: string } };
  let sidebarGroups = $state<SidebarGroup[]>([]);
  let groupAssignments = $state<Record<string, string>>({});
  let groupDropTarget = $state<string | null>(null);
  // Sections (the groups and the "No group" list) can be dragged into any order.
  let sectionOrder = $state<string[]>([]);
  let draggingSectionId = $state<string | null>(null);
  let reorderTarget = $state<{ id: string; after: boolean } | null>(null);
  const orderedSections = $derived.by(() => {
    const valid = new Set(["none", ...sidebarGroups.map((group) => group.id)]);
    const order = sectionOrder.filter((id) => valid.has(id));
    const missing = sidebarGroups.map((group) => group.id).filter((id) => !order.includes(id));
    const next = [...order, ...missing];
    if (!next.includes("none")) next.unshift("none");
    return next;
  });
  let renamingGroupId = $state<string | null>(null);
  let groupNameDraft = $state("");
  let confirmingGroupId = $state<string | null>(null);
  let confirmGroupTimer: ReturnType<typeof setTimeout> | undefined;
  const sessionGroupKey = (session: HubSession) => session.nativeSessionId || session.id;

  function loadSidebarGroups() {
    try {
      const raw = JSON.parse(localStorage.getItem(sidebarGroupsKey) || "{}");
      sidebarGroups = Array.isArray(raw.groups)
        ? raw.groups.filter((group: SidebarGroup) => typeof group?.id === "string" && typeof group?.name === "string").map((group: SidebarGroup) => ({ id: group.id, name: group.name, collapsed: Boolean(group.collapsed) }))
        : [];
      groupAssignments = raw.assignments && typeof raw.assignments === "object" ? raw.assignments : {};
      sectionOrder = Array.isArray(raw.order) ? raw.order.filter((id: unknown) => typeof id === "string") : [];
    } catch { /* Start without groups when the saved ones cannot be read. */ }
  }
  function saveSidebarGroups() {
    try { localStorage.setItem(sidebarGroupsKey, JSON.stringify({ groups: sidebarGroups, assignments: groupAssignments, order: sectionOrder })); }
    catch { /* Groups still work for this run when storage is unavailable. */ }
  }
  function newSidebarGroup(): SidebarGroup {
    const group = { id: crypto.randomUUID(), name: tr(`Group ${sidebarGroups.length + 1}`, `Grupo ${sidebarGroups.length + 1}`), collapsed: false };
    sidebarGroups = [...sidebarGroups, group];
    saveSidebarGroups();
    return group;
  }
  function createSidebarGroup() {
    const group = newSidebarGroup();
    renamingGroupId = group.id;
    groupNameDraft = group.name;
  }
  function assignToGroup(session: HubSession, groupId: string | null) {
    const next = { ...groupAssignments };
    if (groupId) next[sessionGroupKey(session)] = groupId;
    else delete next[sessionGroupKey(session)];
    groupAssignments = next;
    saveSidebarGroups();
  }
  function commitGroupRename() {
    const id = renamingGroupId;
    renamingGroupId = null;
    const name = groupNameDraft.trim().slice(0, 40);
    if (!id || !name) return;
    sidebarGroups = sidebarGroups.map((group) => group.id === id ? { ...group, name } : group);
    saveSidebarGroups();
  }
  function toggleSidebarGroup(id: string) {
    sidebarGroups = sidebarGroups.map((group) => group.id === id ? { ...group, collapsed: !group.collapsed } : group);
    saveSidebarGroups();
  }
  function requestDeleteGroup(id: string) {
    if (confirmingGroupId !== id) {
      confirmingGroupId = id;
      clearTimeout(confirmGroupTimer);
      confirmGroupTimer = setTimeout(() => { confirmingGroupId = null; }, 3500);
      return;
    }
    confirmingGroupId = null;
    sidebarGroups = sidebarGroups.filter((group) => group.id !== id);
    groupAssignments = Object.fromEntries(Object.entries(groupAssignments).filter(([, value]) => value !== id));
    saveSidebarGroups();
  }
  function dragOverGroup(event: DragEvent, id: string) {
    if (draggingSectionId) {
      if (draggingSectionId === id) return;
      event.preventDefault();
      event.stopPropagation();
      if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
      const rect = (event.currentTarget as HTMLElement).getBoundingClientRect();
      const after = event.clientY > rect.top + rect.height / 2;
      if (reorderTarget?.id !== id || reorderTarget.after !== after) reorderTarget = { id, after };
      return;
    }
    if (!draggingSessionId) return;
    event.preventDefault();
    event.stopPropagation();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
    groupDropTarget = id;
  }
  function dropOnGroup(event: DragEvent, id: string | null) {
    event.preventDefault();
    event.stopPropagation();
    if (draggingSectionId) {
      const target = reorderTarget;
      const moving = draggingSectionId;
      draggingSectionId = null;
      reorderTarget = null;
      if (target && target.id !== moving) {
        const order = orderedSections.filter((item) => item !== moving);
        const at = order.indexOf(target.id) + (target.after ? 1 : 0);
        order.splice(at, 0, moving);
        sectionOrder = order;
        saveSidebarGroups();
      }
      return;
    }
    const session = sessions.find((item) => item.id === draggingSessionId);
    groupDropTarget = null;
    if (session) assignToGroup(session, id);
    finishSidebarSessionDrag();
  }
  function beginSectionDrag(event: DragEvent, id: string) {
    if ((event.target as HTMLElement | null)?.closest("input, .group-actions")) { event.preventDefault(); return; }
    draggingSectionId = id;
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = "move";
      event.dataTransfer.setData("text/x-lume-section", id);
    }
  }
  function endSectionDrag() { draggingSectionId = null; reorderTarget = null; groupDropTarget = null; }
  function focusOnMount(node: HTMLInputElement) { node.focus(); node.select(); }

  // A workflow is its own row above the list, with its chats nested under it instead of repeated in the list.
  const workflowRowsKey = "lume:workspace-workflow-rows:v1";
  let collapsedWorkflowRows = $state<Set<string>>(new Set());
  function loadWorkflowRows() {
    try {
      const raw = JSON.parse(localStorage.getItem(workflowRowsKey) || "{}");
      collapsedWorkflowRows = new Set(Array.isArray(raw.collapsed) ? raw.collapsed.filter((id: unknown) => typeof id === "string") : []);
    } catch { /* Every workflow starts expanded when the saved state cannot be read. */ }
  }
  function toggleWorkflowRow(id: string) {
    const next = new Set(collapsedWorkflowRows);
    if (next.has(id)) next.delete(id); else next.add(id);
    collapsedWorkflowRows = next;
    try { localStorage.setItem(workflowRowsKey, JSON.stringify({ collapsed: [...next] })); }
    catch { /* The row still folds for this run when storage is unavailable. */ }
  }
  function sessionForStep(nativeId: string) {
    return sessions.find((session) => session.nativeSessionId === nativeId) ?? sessions.find((session) => session.id === nativeId);
  }

  // Workflows go into chat groups through the same assignments as chats, under a key no chat can have.
  const workflowGroupKey = (id: string) => "workflow:" + id;
  function assignWorkflowToGroup(id: string, groupId: string | null) {
    const next = { ...groupAssignments };
    if (groupId) next[workflowGroupKey(id)] = groupId;
    else delete next[workflowGroupKey(id)];
    groupAssignments = next;
    saveSidebarGroups();
  }

  const sidebarLayout = $derived.by(() => {
    const searching = Boolean(query.trim());
    const narrowed = searching || projectFilter !== "all";
    const needle = query.trim().toLocaleLowerCase();
    const rows: SidebarRow[] = [];
    const visible: HubSession[] = [];
    const push = (session: HubSession) => { rows.push({ key: session.id, kind: "session", session, index: visible.length }); visible.push(session); };
    const shown = new Set(filteredSessions.map((session) => session.id));
    const claimed = new Set<string>();
    const workflows = (sidebarTab === "all" ? [] : sidebarWorkflowList).flatMap((workflow) => {
      const members = workflow.members.map((member) => sessionForStep(member.nativeId));
      for (const session of members) if (session) claimed.add(session.id);
      const matching = members.some((session) => session && shown.has(session.id));
      const named = Boolean(needle) && workflow.name.toLocaleLowerCase().includes(needle);
      return !narrowed || matching || named ? [{ workflow, members, matching, named }] : [];
    });
    const pushWorkflow = ({ workflow, members, matching, named }: (typeof workflows)[number]) => {
      // A search opens the workflows whose chats match, so those chats are never hidden.
      const forced = searching && matching;
      const expanded = forced || !collapsedWorkflowRows.has(workflow.id);
      rows.push({ key: `workflow:${workflow.id}`, kind: "workflow", workflow, members, expanded, forced });
      if (!expanded) return;
      workflow.members.forEach((member, index) => {
        const session = members[index];
        if (!session || (narrowed && !named && !shown.has(session.id))) return;
        rows.push({ key: `workflow:${workflow.id}:${session.id}`, kind: "session", session, index: visible.length, nested: { workflowId: workflow.id, role: member.role, roleLabel: member.roleLabel } });
        visible.push(session);
      });
    };
    if (sidebarTab === "workflows") { workflows.forEach((entry) => pushWorkflow(entry)); return { rows, visible }; }
    // All chats retain their groups; the combined view also nests workflows in them.
    const listed = filteredSessions.filter((session) => !claimed.has(session.id));
    if (sidebarCollapsed || !sidebarGroups.length) {
      workflows.forEach((entry) => pushWorkflow(entry));
      listed.forEach(push);
      return { rows, visible };
    }
    const members = new Map<string, HubSession[]>(sidebarGroups.map((group) => [group.id, []]));
    const flows = new Map<string, typeof workflows>(sidebarGroups.map((group) => [group.id, []]));
    const loose: HubSession[] = [];
    const looseFlows: typeof workflows = [];
    for (const session of listed) {
      const list = members.get(groupAssignments[sessionGroupKey(session)]);
      if (list) list.push(session); else loose.push(session);
    }
    for (const entry of workflows) {
      const list = flows.get(groupAssignments[workflowGroupKey(entry.workflow.id)]);
      if (list) list.push(entry); else looseFlows.push(entry);
    }
    for (const id of orderedSections) {
      if (id === "none") {
        if (loose.length || looseFlows.length || (!searching && (draggingSessionId || draggingSectionId))) {
          rows.push({ key: "group:none", kind: "header", group: null, count: loose.length + looseFlows.length });
          looseFlows.forEach((entry) => pushWorkflow(entry));
          loose.forEach(push);
        }
        continue;
      }
      const group = sidebarGroups.find((item) => item.id === id);
      const list = members.get(id) ?? [];
      const groupFlows = flows.get(id) ?? [];
      if (!group || (searching && !list.length && !groupFlows.length)) continue;
      rows.push({ key: `group:${id}`, kind: "header", group, count: list.length + groupFlows.length });
      if (!group.collapsed || searching) {
        groupFlows.forEach((entry) => pushWorkflow(entry));
        list.forEach(push);
      }
    }
    return { rows, visible };
  });
  onMount(() => {
    loadSidebarGroups();
    loadWorkflowRows();
    // The Orb can collapse a group too.
    const sync = (event: StorageEvent) => { if (event.key === sidebarGroupsKey) loadSidebarGroups(); };
    window.addEventListener("storage", sync);
    return () => window.removeEventListener("storage", sync);
  });

  const filteredInternalServices = $derived(
    projectFilter === "all" && sidebarTab === "all"
      ? internalServices.filter((service) =>
          !query.trim() || `${service.label} ${service.agent}`.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase())
        )
      : []
  );

  $effect(() => {
    const currentSessions = sessions;
    const liveSessionIds = new Set(currentSessions.map((session) => session.id));
    const newlyActiveParents: string[] = [];
    for (const session of currentSessions) {
      const children = subagentsBySession.get(session.id) ?? [];
      const observed = observedSubagentIds.get(session.id) ?? new Set<string>();
      if (children.some((child) => !observed.has(child.id) && (child.status === "running" || Date.now() - child.startedAt < 2_500))) {
        newlyActiveParents.push(session.id);
      }
      const childSessions = childSessionsBySession.get(session.id) ?? [];
      if (childSessions.some((child) => !observed.has(`session:${child.id}`) && child.status === "running")) {
        newlyActiveParents.push(session.id);
      }
      observedSubagentIds.set(session.id, new Set([...children.map((child) => child.id), ...childSessions.map((child) => `session:${child.id}`)]));
    }
    for (const sessionId of observedSubagentIds.keys()) {
      if (!liveSessionIds.has(sessionId)) observedSubagentIds.delete(sessionId);
    }
    if (newlyActiveParents.length) {
      expandedSubagentSessions = new Set([...expandedSubagentSessions, ...newlyActiveParents]);
    }
  });
  const primary = $derived(sessions.find((session) => session.id === primaryId) ?? null);
  const secondary = $derived(sessions.find((session) => session.id === secondaryId) ?? null);
  const tertiary = $derived(sessions.find((session) => session.id === tertiaryId) ?? null);
  const focusedSession = $derived(
    sessions.find((session) => session.id === focusedPaneId)
      ?? primary
  );
  const contextSession = $derived.by(() => {
    const sessionId = sessionContextMenu?.sessionId;
    return sessionId ? sessions.find((session) => session.id === sessionId) ?? null : null;
  });
  const maximizedSession = $derived(
    sessions.find((session) => session.id === maximizedPaneId)
      ?? null
  );
  // While the review is open only the chat it was opened from keeps its column (the others stay mounted at
  // zero width, so drafts and streams survive), which leaves the room to the diff.
  const reviewFocusSession = $derived(reviewOpen && !stageTakeover && !maximizedSession && secondary ? focusedSession : null);
  const darkMode = $derived(preferences.darkMode ?? systemDark);
  const appearance = $derived(appearanceAttributes(preferences));
  $effect(() => { void ensureCustomFonts(preferences); });
  const selectedAppearanceTheme = $derived(
    appearanceThemes.find((theme) => theme.value === appearance.theme) ?? appearanceThemes[0]
  );
  const canvas = $derived(workspaceCanvas(preferences, darkMode));
  const workspaceCanvasColor = $derived(canvas.color);
  const backdrop = $derived(paintedBackdrop(preferences, darkMode));
  const backdropAccent = $derived(appearance.accent ?? selectedAppearanceTheme.accent);
  const backdropPaint = $derived(backdropBackground(backdrop));
  const backdropLayers = $derived(backdropEffects(backdrop, backdropAccent));
  // A live wallpaper takes the place of the background image, which stays saved for when the scene is turned off.
  const liveWallpaper = $derived(backdrop.live.scene === "none" ? null : backdrop.live);
  // Glass shows what is behind it; over a plain color there is nothing to show, so it stays solid.
  const backgroundImage = $derived(workspaceBackgroundImageShown ? workspaceBackgroundImage : "");
  const scenic = $derived(Boolean(backdropPaint || backdropLayers.glow || liveWallpaper || backgroundImage));
  const chosenPanels = $derived(normalizePanelStyle(preferences.panelStyle));
  const panelStyle = $derived(chosenPanels === "glass" && !scenic ? "solid" : chosenPanels);
  const workingAgents = $derived(sessions.filter((session) => session.status === "running").length);
  const agentAsking = $derived(sessions.some((session) => session.status === "permission_required" || session.pendingPermission || session.pendingQuestion));
  // A gradient shows through the chats, so their own canvas color steps aside.
  const workspaceCanvasOpacity = $derived(backdropPaint ? 0 : canvas.opacity);
  const detectedProjects = $derived.by(() => {
    const projects = new Map<string, string>();
    for (const [key, profile] of Object.entries(preferences.projectProfiles)) {
      if (profile.label) projects.set(key, profile.label);
    }
    for (const session of sessions) {
      const raw = session.workingDirectory ?? session.project;
      const key = raw.trim().replaceAll("\\", "/").replace(/\/+$/, "").toLocaleLowerCase();
      if (key) projects.set(key, session.project || sessionName(session));
    }
    return Array.from(projects, ([key, label]) => ({ key, label })).sort((left, right) => left.label.localeCompare(right.label));
  });
  const selectedProjectProfile = $derived(selectedProfileKey ? preferences.projectProfiles[selectedProfileKey] : undefined);

  $effect(() => {
    if (typeof document !== "undefined") {
      const root = document.documentElement;
      root.dataset.theme = darkMode ? "dark" : "light";
      root.dataset.appearance = appearance.theme;
      if (appearance.accentCss) {
        root.style.setProperty("--lume-accent", appearance.accentCss);
        root.style.setProperty("--lume-accent-strong", appearance.accentStrongCss ?? appearance.accentCss);
      } else {
        root.style.removeProperty("--lume-accent");
        root.style.removeProperty("--lume-accent-strong");
      }
    }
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

  const systemBanners = $derived.by<SystemBannerItem[]>(() => {
    const items: SystemBannerItem[] = [...automationBanners, ...remoteAuthBanners, ...pairRequestBanners];
    if (settingsError) items.push({ id: "settings-error", message: settingsError, tone: "error", onDismiss: () => { settingsError = ""; } });
    if (shortcutRegistrationError) items.push({
      id: "shortcut-registration-error",
      message: `${tr("Global shortcuts could not be registered. Review them in Settings.", "Não foi possível registrar os atalhos globais. Revise-os nas Configurações.")} ${shortcutRegistrationError}`,
      tone: "warning",
      onDismiss: () => { shortcutRegistrationError = null; },
    });
    if (launchError) items.push({ id: "launch-error", message: launchError, tone: "error", onDismiss: () => { launchError = ""; } });
    if (sessionContextError) items.push({ id: "session-error", message: sessionContextError, tone: "error", onDismiss: () => { sessionContextError = ""; } });
    const openedSessionIds = new Set([primary?.id, secondary?.id, tertiary?.id].filter(Boolean));
    for (const alert of collectAgentAlerts(orderedSessions.filter((session) => !openedSessionIds.has(session.id)), language, Date.now(), { usageScope: "active" })) {
      if (dismissedAgentAlertIds.includes(alert.id) || hasUsageAlertDismissal($usageAlertDismissals, alert.id)) continue;
      items.push({
        id: alert.id,
        message: alert.message,
        tone: alert.tone,
        duration: alert.duration,
        onDismiss: () => dismissAgentAlert(alert.id),
      });
    }
    if (settingsMessage) items.push({ id: "settings-message", message: settingsMessage, tone: "success", onDismiss: () => { settingsMessage = ""; } });
    return items;
  });

  function dismissAgentAlert(id: string) {
    usageAlertDismissals.dismiss(id);
    if (dismissedAgentAlertIds.includes(id)) return;
    dismissedAgentAlertIds = [...dismissedAgentAlertIds, id].slice(-200);
  }

  function announceRemoteAuth({ nodeId, computer }: { nodeId: string; computer: string }) {
    const id = `remote-auth:${nodeId}`;
    remoteAuthBanners = [{
      id,
      message: tr(`${computer} needs to reconnect. Open Settings > Remote computers and enter the authenticator code.`, `${computer} precisa se reconectar. Abra Ajustes > Computadores remotos e informe o código do autenticador.`),
      tone: "warning" as const,
      onDismiss: () => { remoteAuthBanners = remoteAuthBanners.filter((item) => item.id !== id); },
    }, ...remoteAuthBanners.filter((item) => item.id !== id)].slice(0, 4);
  }

  function sessionName(session: HubSession) {
    return session.sessionName?.trim() || session.project?.trim() || session.agentLabel;
  }

  function projectKey(value: string) {
    return value.trim().replaceAll("\\", "/").replace(/\/+$/, "").toLocaleLowerCase();
  }

  // The same source label the Orb shows for sessions that Lume does not control.
  function sourceLabel(session: HubSession) {
    if (session.source === "web") {
      if (session.sourceApp === "chrome") return "Chrome";
      if (session.sourceApp === "edge") return "Edge";
      if (session.sourceApp === "brave") return "Brave";
      return "Web";
    }
    return ({ cli: "CLI", vscode: "VS Code", desktop: "Lume" } as Record<string, string>)[session.source] ?? "";
  }

  function sourceIcon(session: HubSession) {
    if (session.source === "cli") return "terminal" as const;
    if (session.source === "vscode") return "vscode" as const;
    if (session.source === "web") return session.sourceApp ?? ("browsers" as const);
    return session.source === "desktop" ? ("lume" as const) : ("unknown" as const);
  }

  /** "Agent · folder"; a web chat has no folder, so it is just the agent. */
  function sessionMeta(session: HubSession) {
    return session.source === "web" ? session.agentLabel : `${session.agentLabel} · ${sessionSubtitle(session)}`;
  }

  function sessionSubtitle(session: HubSession) {
    const directory = session.workingDirectory?.trim().replace(/[\\/]+$/, "");
    return directory?.split(/[\\/]/).pop() || session.project || session.agentLabel;
  }

  function statusLabel(session: HubSession) {
    return displayText(language, session.statusLabel);
  }

  function toggleSubagents(session: HubSession) {
    const next = new Set(expandedSubagentSessions);
    if (next.has(session.id)) next.delete(session.id);
    else {
      next.add(session.id);
      for (const child of subagentsBySession.get(session.id) ?? []) noteSubagentInteraction(child.id);
      subagentRevision += 1;
    }
    expandedSubagentSessions = next;
  }

  function activateSidebarSession(session: HubSession, hasSubagents: boolean) {
    if (focusedPaneId === session.id) {
      if (hasSubagents) toggleSubagents(session);
      return;
    }
    selectSession(session);
  }

  /** Runs a chat control (prompt index, text size) from the sidebar, bringing the chat into view first. */
  async function chatCommand(session: HubSession, command: "prompts" | "text-bigger" | "text-smaller", closeMenu: boolean) {
    if (![primaryId, secondaryId, tertiaryId].includes(session.id)) selectSession(session);
    if (closeMenu) sessionContextMenu = null;
    await tick();
    window.dispatchEvent(new CustomEvent("lume:chat-command", { detail: { sessionId: session.id, command } }));
  }

  function selectSession(session: HubSession) {
    if (![primaryId, secondaryId, tertiaryId].includes(session.id)) {
      if (focusedPaneId === secondaryId) secondaryId = session.id;
      else if (focusedPaneId === tertiaryId) tertiaryId = session.id;
      else primaryId = session.id;
    }
    focusedPaneId = session.id;
    if (maximizedPaneId) maximizedPaneId = session.id;
    persistWorkspaceLayout();
  }

  // The start page offers the agents of this computer, so it looks for them once.
  let integrationsRead = $state(false);
  $effect(() => {
    if (loading || primary || integrationsRead) return;
    if (integrations.length) integrationsRead = true;
    else void loadIntegrationStatuses().then((list) => { integrations = list; integrationsRead = true; }, () => { integrationsRead = true; });
  });

  async function toggleLauncher() {
    launcherOpen = !launcherOpen;
    launchError = "";
    if (!launcherOpen) {
      resumeAgent = null;
      resumableSessions = [];
    } else if (!integrations.length) {
      try { integrations = await loadIntegrationStatuses(); }
      catch (reason) { launchError = String(reason).replace(/^Error:\s*/, ""); }
    }
  }

  async function startSession(agent: IntegrationStatus["kind"]) {
    launching = agent;
    launchingSessionId = null;
    launchingPhase = "choosing";
    launchError = "";
    try {
      const selected = await withNativeDialog(() => openDialog({ directory: true, multiple: false, title: tr("Project for the new session", "Projeto da nova sessão") }));
      if (!selected || Array.isArray(selected)) return;

      launchingPhase = "opening";
      const profile = preferences.projectProfiles[projectKey(selected)];
      pendingOpenedSession = { agent: agent === "claude" ? "claude_code" : agent, knownIds: new Set(sessions.map((session) => session.id)), startedAt: Date.now() };
      await launchAgentSession(agent, selected, false, undefined, profile?.launchTarget ?? preferences.launchTarget, profile?.permissionMode, profile?.approvalPolicy);
      launcherOpen = false;
    } catch (reason) {
      pendingOpenedSession = null;
      const connection = agentConnectionMessage(reason);
      if (connection) { connectionAgent = agent; connectionMessage = connection; }
      else if (macosAutomationMessage(reason)) automationRequired = true;
      else launchError = String(reason).replace(/^Error:\s*/, "");
    } finally {
      launching = null;
      launchingSessionId = null;
      launchingPhase = null;
    }
  }

  async function toggleResumeSessions(agent: IntegrationStatus["kind"]) {
    if (resumeAgent === agent) {
      resumeAgent = null;
      resumableSessions = [];
      return;
    }
    resumeAgent = agent;
    resumableSessions = [];
    loadingResumeAgent = agent;
    launchError = "";
    try { resumableSessions = await loadResumableSessions(agent); }
    catch (reason) { launchError = String(reason).replace(/^Error:\s*/, ""); }
    finally { loadingResumeAgent = null; }
  }

  async function resumeStoredSession(stored: ResumableSession) {
    const liveSession = resolveLiveResumableSession(stored, sessions);
    if (liveSession) {
      projectFilter = "all";
      if (!hasOpenWorkspacePane(sessions, [primaryId, secondaryId, tertiaryId])) {
        maximizedPaneId = null;
        selectSession(liveSession);
      }
      launcherOpen = false;
      return;
    }
    launching = stored.agent;
    launchingSessionId = stored.id;
    launchingPhase = "opening";
    launchError = "";
    try {
      const profile = preferences.projectProfiles[projectKey(stored.workingDirectory)];
      pendingOpenedSession = { nativeId: stored.id, agent: stored.agent === "claude" ? "claude_code" : stored.agent, knownIds: new Set(sessions.map((session) => session.id)), startedAt: Date.now() };
      await launchAgentSession(stored.agent, stored.workingDirectory, true, stored.id, profile?.launchTarget ?? preferences.launchTarget, undefined, undefined, stored.profile);
      launcherOpen = false;
      resumeAgent = null;
      resumableSessions = [];
    } catch (reason) {
      pendingOpenedSession = null;
      const connection = agentConnectionMessage(reason);
      if (connection) { connectionAgent = stored.agent; connectionMessage = connection; }
      else if (macosAutomationMessage(reason)) automationRequired = true;
      else launchError = String(reason).replace(/^Error:\s*/, "");
    } finally {
      launching = null;
      launchingSessionId = null;
      launchingPhase = null;
    }
  }

  function flagAutomationError(error: unknown): unknown {
    const automation = macosAutomationMessage(error);
    if (!automation) return error;
    automationRequired = true;
    return new Error(automation);
  }

  /** `/clear`: a fresh conversation of the same agent and project takes the place of this pane. */
  async function startNewConversation(source: HubSession) {
    const workingDirectory = source.workingDirectory?.trim();
    if (!workingDirectory) throw new Error(tr("This session has no project folder to start from.", "Esta sessão não tem uma pasta de projeto para começar."));
    const agent = (source.agent === "claude_code" ? "claude" : source.agent) as IntegrationStatus["kind"];
    const profile = preferences.projectProfiles[projectKey(workingDirectory)];
    pendingOpenedSession = {
      agent: source.agent,
      knownIds: new Set(sessions.map((session) => session.id)),
      startedAt: Date.now(),
      replacePaneId: source.id,
    };
    try {
      await launchAgentSession(agent, workingDirectory, false, undefined, profile?.launchTarget ?? preferences.launchTarget, profile?.permissionMode, profile?.approvalPolicy);
    } catch (error) {
      pendingOpenedSession = null;
      throw flagAutomationError(error);
    }
  }

  async function openForkedCodexSession(threadId: string, source: HubSession) {
    const workingDirectory = source.workingDirectory?.trim() || ".";
    const profile = preferences.projectProfiles[projectKey(workingDirectory)];
    pendingOpenedSession = {
      nativeId: threadId,
      agent: "codex",
      knownIds: new Set(sessions.map((session) => session.id)),
      startedAt: Date.now(),
    };
    try {
      await launchAgentSession(
        "codex",
        workingDirectory,
        true,
        threadId,
        profile?.launchTarget ?? preferences.launchTarget,
        profile?.permissionMode,
        profile?.approvalPolicy,
      );
    } catch (error) {
      pendingOpenedSession = null;
      throw flagAutomationError(error);
    }
  }

  function dismissExternalWriterConflict(conflict: ExternalWriterConflict) {
    if (externalWriterConflicts[conflict.sessionId]?.processId !== conflict.processId) return;
    const next = { ...externalWriterConflicts };
    delete next[conflict.sessionId];
    externalWriterConflicts = next;
  }

  async function resolveExternalWriterConflict(
    session: HubSession,
    conflict: ExternalWriterConflict,
    action: "keep_lume" | "open_branch",
  ) {
    await cancelExternalWriterAttempt(conflict);
    dismissExternalWriterConflict(conflict);
    if (action === "keep_lume") {
      await refreshSessionsAfterContextAction();
      return;
    }

    const threadId = await forkCodexThread(session.id);
    const workingDirectory = session.workingDirectory?.trim() || ".";
    const profile = preferences.projectProfiles[projectKey(workingDirectory)];
    pendingOpenedSession = {
      nativeId: threadId,
      agent: "codex",
      knownIds: new Set(sessions.map((item) => item.id)),
      startedAt: Date.now(),
    };
    try {
      await launchAgentSession(
        "codex",
        workingDirectory,
        true,
        threadId,
        "terminal",
        profile?.permissionMode,
        profile?.approvalPolicy,
      );
    } catch (reason) {
      pendingOpenedSession = null;
      throw flagAutomationError(reason);
    }
  }

  function closeSidePane(sessionId: string) {
    if (secondaryId === sessionId) {
      secondaryId = tertiaryId;
      tertiaryId = null;
    } else if (tertiaryId === sessionId) {
      tertiaryId = null;
    }
    if (focusedPaneId === sessionId) focusedPaneId = primaryId;
    if (maximizedPaneId === sessionId) maximizedPaneId = null;
    persistWorkspaceLayout();
  }

  function focusPane(sessionId: string) {
    if (focusedPaneId === sessionId) return;
    focusedPaneId = sessionId;
    persistWorkspaceLayout();
  }

  function currentPaneIds() {
    return [primaryId, secondaryId, tertiaryId].filter((id): id is string => Boolean(id));
  }

  function beginSidebarSessionDrag(event: DragEvent, sessionId: string) {
    draggingSessionId = sessionId;
    workspaceDropIntent = null;
    workspaceDropGeometry = null;
    if (!boardOpen) maximizedPaneId = null;
    if (event.dataTransfer) {
      event.dataTransfer.effectAllowed = "move";
      event.dataTransfer.setData("text/x-lume-session", sessionId);
      event.dataTransfer.setData("text/plain", sessionId);
      const image = document.createElement("canvas");
      image.width = image.height = 1;
      image.style.cssText = "position:fixed;top:0;left:0;pointer-events:none;";
      document.body.append(image);
      try {
        event.dataTransfer.setDragImage(image, 0, 0);
        dragPreviewReducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
        showDragPreview = true;
        window.addEventListener("dragover", trackSidebarDragPreview);
        void tick().then(() => {
          if (draggingSessionId === sessionId && showDragPreview) positionDragPreview(event.clientX, event.clientY);
        });
      } catch {
        // Unsupported WebViews keep their native drag image.
      } finally {
        window.setTimeout(() => image.remove(), 0);
      }
    }
  }

  function finishSidebarSessionDrag() {
    window.removeEventListener("dragover", trackSidebarDragPreview);
    if (dragPreviewFrame) cancelAnimationFrame(dragPreviewFrame);
    dragPreviewFrame = 0;
    dragPreviewPosition = null;
    dragPreviewTarget = null;
    dragPreviewVelocity = { x: 0, y: 0 };
    showDragPreview = false;
    dragOverBoard = false;
    dragOverComposer = false;
    draggingSessionId = null;
    workspaceDropIntent = null;
    workspaceDropGeometry = null;
    sidebarReleaseIntent = false;
  }

  // Dragging a visible chat out of the connected group in the sidebar hides it again.
  function sidebarReleaseTarget(event: DragEvent) {
    const sourceId = draggingSessionId;
    if (!sourceId || headerRelocatingSessionId || currentPaneIds().length < 2 || !currentPaneIds().includes(sourceId)) return false;
    const target = event.target instanceof Element ? event.target : null;
    return !target?.closest(".session-tree-item.connected");
  }

  function trackSidebarRelease(event: DragEvent) {
    const releasing = sidebarReleaseTarget(event);
    sidebarReleaseIntent = releasing;
    if (!releasing) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
  }

  function dropSidebarRelease(event: DragEvent) {
    if (sidebarReleaseTarget(event) && draggingSessionId) {
      event.preventDefault();
      removePane(draggingSessionId);
    }
    finishSidebarSessionDrag();
  }

  function removePane(sessionId: string) {
    const remaining = currentPaneIds().filter((id) => id !== sessionId);
    if (!remaining.length) return;
    [primaryId, secondaryId, tertiaryId] = [remaining[0] ?? null, remaining[1] ?? null, remaining[2] ?? null];
    if (!remaining.includes(focusedPaneId ?? "")) focusedPaneId = primaryId;
    if (maximizedPaneId === sessionId) maximizedPaneId = null;
    persistWorkspaceLayout();
  }

  function trackSidebarDragPreview(event: DragEvent) {
    if (event.clientX || event.clientY) positionDragPreview(event.clientX, event.clientY);
  }

  function animateDragPreview() {
    dragPreviewFrame = 0;
    if (!dragPreviewElement || !dragPreviewTarget || !dragPreviewPosition) return;
    const target = dragPreviewTarget;
    const position = dragPreviewPosition;
    if (dragPreviewReducedMotion) {
      position.x = target.x;
      position.y = target.y;
      dragPreviewVelocity = { x: 0, y: 0 };
    } else {
      dragPreviewVelocity.x = (dragPreviewVelocity.x + (target.x - position.x) * .18) * .68;
      dragPreviewVelocity.y = (dragPreviewVelocity.y + (target.y - position.y) * .18) * .68;
      position.x += dragPreviewVelocity.x;
      position.y += dragPreviewVelocity.y;
      const lag = Math.hypot(target.x - position.x, target.y - position.y);
      if (lag > 52) {
        position.x = target.x - (target.x - position.x) * 52 / lag;
        position.y = target.y - (target.y - position.y) * 52 / lag;
      }
    }
    const tilt = dragPreviewReducedMotion ? 0 : Math.max(-4, Math.min(4, dragPreviewVelocity.x * .55));
    dragPreviewElement.style.transform = `translate3d(${position.x}px, ${position.y}px, 0) rotate(${tilt}deg)`;
    dragPreviewElement.style.visibility = "visible";
    if (Math.abs(target.x - position.x) > .2 || Math.abs(target.y - position.y) > .2
      || Math.abs(dragPreviewVelocity.x) > .2 || Math.abs(dragPreviewVelocity.y) > .2) {
      dragPreviewFrame = requestAnimationFrame(animateDragPreview);
    }
  }

  function positionDragPreview(clientX: number, clientY: number) {
    const x = Math.max(8, Math.min(clientX + 15, window.innerWidth - 238));
    const y = Math.max(8, Math.min(clientY + 15, window.innerHeight - 80));
    dragPreviewTarget = { x, y };
    if (!dragPreviewPosition) dragPreviewPosition = { x, y };
    if (!dragPreviewFrame) dragPreviewFrame = requestAnimationFrame(animateDragPreview);
  }

  function finishPaneHeaderGesture(commit = false) {
    const gesture = paneHeaderGesture;
    if (!gesture) return;
    window.clearTimeout(gesture.holdTimer);
    window.removeEventListener("pointermove", movePaneHeaderGesture);
    window.removeEventListener("pointerup", releasePaneHeaderGesture);
    window.removeEventListener("pointercancel", cancelPaneHeaderGesture);
    window.removeEventListener("blur", cancelPaneHeaderGesture);
    window.removeEventListener("keydown", escapePaneHeaderGesture, true);
    if (gesture.captureTarget.hasPointerCapture(gesture.pointerId)) {
      gesture.captureTarget.releasePointerCapture(gesture.pointerId);
    }
    paneHeaderGesture = null;
    if (gesture.mode !== "relocating") return;
    const intent = workspaceDropIntent;
    if (commit && intent?.kind === "move" && currentPaneIds().includes(gesture.sessionId)
      && intent.index < currentPaneIds().length) applySessionDrop(gesture.sessionId, intent);
    else if (gesture.previousMaximizedPaneId) maximizedPaneId = gesture.previousMaximizedPaneId;
    headerRelocatingSessionId = null;
    finishSidebarSessionDrag();
  }

  function movePaneHeaderGesture(event: PointerEvent) {
    const gesture = paneHeaderGesture;
    if (!gesture || event.pointerId !== gesture.pointerId) return;
    if (!event.buttons) {
      finishPaneHeaderGesture();
      return;
    }
    gesture.lastX = event.clientX;
    gesture.lastY = event.clientY;
    if (gesture.mode === "pending") {
      if (Math.hypot(event.clientX - gesture.startX, event.clientY - gesture.startY) < 6) return;
      finishPaneHeaderGesture();
      event.preventDefault();
      void getCurrentWindow().startDragging();
      return;
    }
    event.preventDefault();
    positionDragPreview(event.clientX, event.clientY);
    if (gesture.layoutReady) trackWorkspaceDropAt(event.clientX, event.clientY, gesture.sessionId);
  }

  function releasePaneHeaderGesture(event: PointerEvent) {
    if (event.pointerId === paneHeaderGesture?.pointerId) finishPaneHeaderGesture(true);
  }

  function cancelPaneHeaderGesture() {
    finishPaneHeaderGesture();
  }

  function escapePaneHeaderGesture(event: KeyboardEvent) {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    finishPaneHeaderGesture();
  }

  function beginPaneHeaderGesture(event: PointerEvent) {
    if (event.button !== 0 || !event.isPrimary || paneHeaderGesture) return;
    const target = event.target instanceof Element ? event.target : null;
    const header = target?.closest(".pane-header");
    if (!(header instanceof HTMLElement) || target?.closest("button, input, textarea, select, a, summary, [role='button']")) return;
    const pane = header.closest<HTMLElement>("[data-workspace-pane]");
    const sessionId = pane?.dataset.workspacePane;
    if (!sessionId || !currentPaneIds().includes(sessionId)) return;
    if (isHeaderDoublePress(event)) {
      event.preventDefault();
      toggleWorkspaceMaximized();
      return;
    }
    const gesture: PaneHeaderGesture = {
      pointerId: event.pointerId,
      captureTarget: header,
      sessionId,
      startX: event.clientX,
      startY: event.clientY,
      lastX: event.clientX,
      lastY: event.clientY,
      holdTimer: 0,
      mode: "pending",
      layoutReady: false,
      previousMaximizedPaneId: null,
    };
    paneHeaderGesture = gesture;
    gesture.holdTimer = window.setTimeout(() => {
      if (paneHeaderGesture !== gesture) return;
      gesture.mode = "relocating";
      try { header.setPointerCapture(event.pointerId); } catch { /* The window listeners still handle the gesture. */ }
      gesture.layoutReady = !maximizedPaneId;
      gesture.previousMaximizedPaneId = maximizedPaneId;
      draggingSessionId = sessionId;
      headerRelocatingSessionId = sessionId;
      dragPreviewReducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      showDragPreview = true;
      workspaceDropIntent = null;
      workspaceDropGeometry = null;
      maximizedPaneId = null;
      void tick().then(() => {
        if (paneHeaderGesture !== gesture) return;
        gesture.layoutReady = true;
        positionDragPreview(gesture.lastX, gesture.lastY);
        trackWorkspaceDropAt(gesture.lastX, gesture.lastY, sessionId);
      });
    }, 360);
    window.addEventListener("pointermove", movePaneHeaderGesture);
    window.addEventListener("pointerup", releasePaneHeaderGesture);
    window.addEventListener("pointercancel", cancelPaneHeaderGesture);
    window.addEventListener("blur", cancelPaneHeaderGesture);
    window.addEventListener("keydown", escapePaneHeaderGesture, true);
  }

  function setWorkspaceDropIntent(next: WorkspaceDropIntent) {
    const current = workspaceDropIntent;
    if (
      current?.kind === next.kind
      && current.index === next.index
      && Math.abs(current.left - next.left) < .01
      && Math.abs(current.width - next.width) < .01
    ) return;
    workspaceDropIntent = next;
  }

  function workspaceDropBounds() {
    if (workspaceDropGeometry || !workbenchElement) return workspaceDropGeometry;
    workspaceDropGeometry = {
      bounds: workbenchElement.getBoundingClientRect(),
      panes: Array.from(workbenchElement.querySelectorAll<HTMLElement>("[data-workspace-pane]"))
        .map((node) => ({ node, bounds: node.getBoundingClientRect() }))
        .sort((left, right) => left.bounds.left - right.bounds.left),
    };
    return workspaceDropGeometry;
  }

  function paneAtCursor(clientX: number, panes: WorkspaceDropGeometry["panes"]) {
    const directIndex = panes.findIndex(({ bounds }) => clientX >= bounds.left && clientX <= bounds.right);
    if (directIndex >= 0) return directIndex;
    return panes.reduce((closest, pane, index) => {
      const distance = clientX < pane.bounds.left
        ? pane.bounds.left - clientX
        : clientX - pane.bounds.right;
      return distance < closest.distance ? { index, distance } : closest;
    }, { index: 0, distance: Number.POSITIVE_INFINITY }).index;
  }

  let dragOverComposer = $state(false);
  let composerTriggerError = $state("");
  const resolvedComposerTriggers = $derived(normalizeComposerTriggers(preferences.composerTriggers));
  const resolvedContextCompaction = $derived(normalizeContextCompaction(preferences.contextCompaction));
  const composerTriggersCustomized = $derived(
    resolvedComposerTriggers.chats !== defaultComposerTriggers.chats
    || resolvedComposerTriggers.files !== defaultComposerTriggers.files
    || resolvedComposerTriggers.commands !== defaultComposerTriggers.commands,
  );

  function handleComposerDragOver(active: boolean) {
    dragOverComposer = active;
    if (active) workspaceDropIntent = null;
  }

  function openMentionedSession(sessionId: string) {
    const target = sessions.find((item) => item.id === sessionId);
    if (target) selectSession(target);
  }

  function openSessionAlongside(sessionId: string, sourceSessionId?: string) {
    if (!sessions.some((item) => item.id === sessionId)) return;
    const previous = currentPaneIds();
    const next = openPaneAlongside(previous, sessionId, sourceSessionId ?? focusedPaneId);
    [primaryId, secondaryId, tertiaryId] = [next[0] ?? null, next[1] ?? null, next[2] ?? null];
    if (previous.length < 2 && next.length === 2) splitRatio = 0.5;
    if (previous.length < 3 && next.length === 3) {
      splitRatio = 0.5;
      tertiaryRatio = 0.34;
    }
    focusedPaneId = sessionId;
    maximizedPaneId = null;
    persistWorkspaceLayout();
  }

  async function saveHandoffAsWorkflow(sourceSessionId: string, targetSessionId: string) {
    const source = sessions.find((item) => item.id === sourceSessionId);
    const target = sessions.find((item) => item.id === targetSessionId);
    if (!source || !target) return;
    await addChatsToWorkflow([source, target], null);
  }

  async function updateComposerTrigger(key: ComposerTriggerKey, raw: string) {
    const symbol = [...raw.trim()].at(-1) ?? "";
    if (!symbol) return;
    const next = { ...resolvedComposerTriggers, [key]: symbol };
    const validationError = validateComposerTriggers(next);
    if (validationError) {
      composerTriggerError = validationError.includes("different")
        ? tr("Each composer trigger must use a different symbol.", "Cada gatilho do composer precisa usar um símbolo diferente.")
        : tr("Use a single symbol (like @, #, /, ! or $) for each trigger.", "Use um único símbolo (como @, #, /, ! ou $) para cada gatilho.");
      return;
    }
    composerTriggerError = "";
    await savePreferencePatch({ composerTriggers: next });
  }

  async function resetComposerTriggers() {
    composerTriggerError = "";
    await savePreferencePatch({ composerTriggers: { ...defaultComposerTriggers } });
  }

  async function updateContextCompaction(next: ContextCompactionConfig) {
    const normalized = normalizeContextCompaction(next);
    mirrorLegacyContextCompaction(normalized, typeof localStorage !== "undefined" ? localStorage : null);
    await savePreferencePatch({ contextCompaction: normalized });
  }

  function trackWorkspaceDrop(event: DragEvent) {
    if (dragOverComposer) return;
    const sourceId = draggingSessionId ?? event.dataTransfer?.getData("text/x-lume-session");
    if (!sourceId || !workbenchElement) return;
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
    trackWorkspaceDropAt(event.clientX, event.clientY, sourceId);
  }

  function trackWorkspaceDropAt(clientX: number, clientY: number, sourceId: string) {
    const paneIds = currentPaneIds();
    const geometry = workspaceDropBounds();
    if (!geometry) return;
    const { bounds, panes: paneNodes } = geometry;
    if (clientX < bounds.left || clientX > bounds.right || clientY < bounds.top || clientY > bounds.bottom) {
      workspaceDropIntent = null;
      return;
    }
    if (!paneNodes.length) {
      setWorkspaceDropIntent({ kind: "insert", index: 0, left: 0, width: 100 });
      return;
    }
    const cursorPaneIndex = paneAtCursor(clientX, paneNodes);
    const existingIndex = paneIds.indexOf(sourceId);
    if (existingIndex >= 0) {
      if (cursorPaneIndex === existingIndex) {
        workspaceDropIntent = null;
        return;
      }
      const target = paneNodes[cursorPaneIndex]?.bounds ?? bounds;
      setWorkspaceDropIntent({
        kind: "move",
        index: cursorPaneIndex,
        left: (target.left - bounds.left) / bounds.width * 100,
        width: target.width / bounds.width * 100,
      });
      return;
    }
    if (paneIds.length < 3) {
      const cursorPane = paneNodes[cursorPaneIndex]?.bounds ?? bounds;
      const replaceInset = Math.min(110, Math.max(54, cursorPane.width * .28));
      const replaceHysteresis = workspaceDropIntent?.kind === "replace"
        && workspaceDropIntent.index === cursorPaneIndex ? 12 : 0;
      const insideReplaceZone = clientX >= cursorPane.left + replaceInset - replaceHysteresis
        && clientX <= cursorPane.right - replaceInset + replaceHysteresis;
      if (insideReplaceZone) {
        setWorkspaceDropIntent({
          kind: "replace",
          index: cursorPaneIndex,
          left: (cursorPane.left - bounds.left) / bounds.width * 100,
          width: cursorPane.width / bounds.width * 100,
        });
        return;
      }
      const paneCenter = cursorPane.left + cursorPane.width / 2;
      let insertIndex = clientX < paneCenter ? cursorPaneIndex : cursorPaneIndex + 1;
      const currentInsertIndex = workspaceDropIntent?.kind === "insert" ? workspaceDropIntent.index : null;
      const currentBelongsToPane = currentInsertIndex === cursorPaneIndex || currentInsertIndex === cursorPaneIndex + 1;
      if (currentBelongsToPane && Math.abs(clientX - paneCenter) <= 18) {
        insertIndex = currentInsertIndex;
      }
      const nextCount = paneIds.length + 1;
      setWorkspaceDropIntent({
        kind: "insert",
        index: insertIndex,
        left: insertIndex / nextCount * 100,
        width: 100 / nextCount,
      });
      return;
    }
    const target = paneNodes[cursorPaneIndex]?.bounds ?? bounds;
    setWorkspaceDropIntent({
      kind: "replace",
      index: cursorPaneIndex,
      left: (target.left - bounds.left) / bounds.width * 100,
      width: target.width / bounds.width * 100,
    });
  }

  function leaveWorkspaceDrop(event: DragEvent) {
    const geometry = workspaceDropBounds();
    if (
      geometry
      && event.clientX >= geometry.bounds.left
      && event.clientX <= geometry.bounds.right
      && event.clientY >= geometry.bounds.top
      && event.clientY <= geometry.bounds.bottom
    ) return;
    const next = event.relatedTarget;
    if (next instanceof Node && workbenchElement?.contains(next)) return;
    workspaceDropIntent = null;
  }

  function dropSessionInWorkspace(event: DragEvent) {
    event.preventDefault();
    const sourceId = draggingSessionId
      ?? event.dataTransfer?.getData("text/x-lume-session")
      ?? event.dataTransfer?.getData("text/plain");
    const intent = workspaceDropIntent;
    if (!sourceId || !intent || !sessions.some((session) => session.id === sourceId)) {
      finishSidebarSessionDrag();
      return;
    }
    applySessionDrop(sourceId, intent);
    finishSidebarSessionDrag();
  }

  function applySessionDrop(sourceId: string, intent: WorkspaceDropIntent) {
    const paneIds = currentPaneIds();
    const previousCount = paneIds.length;
    const sourceIndex = paneIds.indexOf(sourceId);
    if (intent.kind === "insert" && sourceIndex < 0 && paneIds.length < 3) {
      paneIds.splice(Math.min(intent.index, paneIds.length), 0, sourceId);
    } else if (intent.kind === "move" && sourceIndex >= 0 && intent.index < paneIds.length && intent.index !== sourceIndex) {
      [paneIds[sourceIndex], paneIds[intent.index]] = [paneIds[intent.index], paneIds[sourceIndex]];
    } else if (intent.kind === "replace") {
      paneIds[Math.min(intent.index, paneIds.length - 1)] = sourceId;
    }
    const normalized = paneIds.filter((id, index) => paneIds.indexOf(id) === index).slice(0, 3);
    [primaryId, secondaryId, tertiaryId] = [normalized[0] ?? null, normalized[1] ?? null, normalized[2] ?? null];
    if (previousCount < 2 && normalized.length === 2) splitRatio = .5;
    if (previousCount < 3 && normalized.length === 3) {
      splitRatio = .5;
      tertiaryRatio = .34;
    }
    focusedPaneId = sourceId;
    maximizedPaneId = null;
    persistWorkspaceLayout();
  }

  function togglePaneMaximize(sessionId: string) {
    maximizedPaneId = maximizedPaneId === sessionId ? null : sessionId;
    focusedPaneId = sessionId;
    persistWorkspaceLayout();
  }

  function selectProject(value: string) {
    projectFilter = value;
    const available = value === "all"
      ? orderedSessions
      : orderedSessions.filter((session) => projectKey(session.workingDirectory ?? session.project) === value);
    if (!available.some((session) => session.id === primaryId)) primaryId = available[0]?.id ?? null;
    if (!available.some((session) => session.id === secondaryId)) secondaryId = null;
    if (!available.some((session) => session.id === tertiaryId)) tertiaryId = null;
    if (!secondaryId && tertiaryId) {
      secondaryId = tertiaryId;
      tertiaryId = null;
    }
    focusedPaneId = [primaryId, secondaryId, tertiaryId].includes(focusedPaneId) ? focusedPaneId : primaryId;
    if (![primaryId, secondaryId, tertiaryId].includes(maximizedPaneId)) maximizedPaneId = null;
    persistWorkspaceLayout();
  }

  function toggleInspector() {
    if (reviewOpen && reviewOverlay) {
      reviewOpen = false;
      reviewCommit = null;
      reviewInitialPath = undefined;
      inspectorOpen = false;
      persistWorkspaceLayout();
      return;
    }
    if (reviewOpen) {
      reviewOpen = false;
      reviewInitialPath = undefined;
      inspectorBeforeReview = false;
      inspectorOpen = true;
      persistWorkspaceLayout();
      return;
    }
    inspectorOpen = !inspectorOpen;
    persistWorkspaceLayout();
  }

  function motionDuration(duration: number) {
    return typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : duration;
  }

  // The chat keeps its own text size (see WorkspaceSessionPane); the menu shows and steps the same value.
  const chatTextZoomRange = { min: 0.8, max: 1.8 };
  let menuTextZoom = $state(1);
  function readChatTextZoom(session: HubSession) {
    try {
      const saved = Number(localStorage.getItem(`lume-workspace-text-zoom-v1:${session.id}`));
      return saved >= chatTextZoomRange.min && saved <= chatTextZoomRange.max ? saved : 1;
    } catch { return 1; }
  }
  function stepChatTextZoom(session: HubSession, direction: 1 | -1) {
    menuTextZoom = Math.round(Math.max(chatTextZoomRange.min, Math.min(chatTextZoomRange.max, menuTextZoom + direction * 0.1)) * 10) / 10;
    void chatCommand(session, direction > 0 ? "text-bigger" : "text-smaller", false);
  }

  function openSessionContextMenu(session: HubSession, x: number, y: number) {
    sessionContextError = "";
    workflowSubmenuOpen = false;
    sessionContextMenu = {
      sessionId: session.id,
      x,
      y,
      confirming: false,
      renaming: false,
    };
    menuTextZoom = readChatTextZoom(session);
    void tick().then(() => (sessionContextNode?.querySelector<HTMLButtonElement>("button:not(:disabled)") ?? sessionContextNode)?.focus());
  }

  function beginSidebarSessionRename(session: HubSession) {
    if (requiresCodexCliTakeover(session)) {
      renameTakeoverSession = session;
      return;
    }
    sessionRenameDraft = sessionName(session);
    sessionContextError = "";
    if (sessionContextMenu) {
      sessionContextMenu = { ...sessionContextMenu, confirming: false, renaming: true };
    }
    void tick().then(() => {
      const input = sessionContextNode?.querySelector<HTMLInputElement>(".session-context-rename input");
      input?.focus();
      input?.select();
    });
  }

  async function saveSidebarSessionRename(session: HubSession) {
    if (sessionContextBusy) return;
    if (requiresCodexCliTakeover(session)) {
      renameTakeoverSession = session;
      return;
    }
    const requested = sessionRenameDraft.trim();
    if (!requested) {
      sessionContextError = tr("Enter a name for this session.", "Digite um nome para esta sessão.");
      return;
    }
    sessionContextBusy = true;
    sessionContextError = "";
    try {
      const finalName = await renameSession(session.id, requested);
      liveSessions = liveSessions.map((item) => item.id === session.id ? { ...item, sessionName: finalName } : item);
      sessionContextMenu = null;
      sessionRenameDraft = "";
    } catch (reason) {
      sessionContextError = String(reason).replace(/^Error:\s*/, "");
    } finally {
      sessionContextBusy = false;
    }
  }

  async function closeSidebarAgent(session: HubSession) {
    if (sessionContextBusy || !session.capabilities.canTerminate) return;
    sessionContextBusy = true;
    sessionContextError = "";
    try {
      await terminateSession(session.id);
      sessionContextMenu = null;
      await refreshSessionsAfterContextAction();
    } catch (reason) {
      sessionContextError = String(reason).replace(/^Error:\s*/, "");
    } finally {
      sessionContextBusy = false;
    }
  }

  async function takeControlFromSidebar(session: HubSession) {
    if (sessionContextBusy || !session.capabilities.canTakeControl) return;
    sessionContextBusy = true;
    sessionContextError = "";
    try {
      await takeControlSession(session.id);
      sessionContextMenu = null;
      await refreshSessionsAfterContextAction();
    } catch (reason) {
      const detail = String(reason).replace(/^Error:\s*/, "");
      if (session.agent === "omp" && detail.includes("omp_session_maybe_live")) {
        const confirmed = window.confirm(tr(
          "Lume cannot confirm whether the terminal session is still live. Continue anyway? Close omp in the terminal first if it is open.",
          "O Lume não consegue confirmar se a sessão do terminal ainda está ativa. Continuar mesmo assim? Feche o omp no terminal antes, se estiver aberto.",
        ));
        if (confirmed) {
          try {
            await takeControlSession(session.id, "", [], true);
            sessionContextMenu = null;
            await refreshSessionsAfterContextAction();
          } catch (retryReason) {
            sessionContextError = String(retryReason).replace(/^Error:\s*/, "");
          }
        }
      } else if (session.agent === "omp" && detail.includes("omp_session_live")) {
        sessionContextError = tr("Close omp in the terminal to take control.", "Feche o omp no terminal para assumir o controle.");
      } else {
        sessionContextError = detail;
      }
    } finally {
      sessionContextBusy = false;
    }
  }

  let reloadingAgents = $state(false);
  async function reloadAgents() {
    if (reloadingAgents) return;
    reloadingAgents = true;
    try { await Promise.all([refreshSessionsAfterContextAction(), new Promise((resolve) => setTimeout(resolve, 450))]); }
    finally { reloadingAgents = false; }
  }

  async function refreshSessionsAfterContextAction() {
    try {
      const snapshot = await loadHubSnapshot();
      liveSessions = snapshot.sessions;
      internalServices = snapshot.internalServices ?? [];
      reconcileSelection();
    } catch {
      // The backend also emits a sessions-changed event; keep the successful action.
    }
  }

  function openReview(path?: string, sessionId = focusedSession?.id) {
    if (!sessionId) return;
    focusedPaneId = sessionId;
    reviewInitialPath = path;
    reviewCommit = null;
    reviewOverlay = false;
    reviewWorktree = false;
    if (!reviewOpen) inspectorBeforeReview = inspectorOpen;
    inspectorOpen = false;
    reviewOpen = true;
  }

  function openCommitReview(commit: { oid: string; subject: string }, path: string) {
    if (!focusedSession) return;
    if (reviewOpen && !reviewOverlay) closeReview();
    reviewCommit = commit;
    reviewWorktree = false;
    reviewInitialPath = path;
    reviewOverlay = true;
    reviewWide = false;
    inspectorBeforeReview = false;
    reviewOpen = true;
  }

  function openWorkingReview(path: string) {
    if (!focusedSession) return;
    if (reviewOpen && !reviewOverlay) closeReview();
    reviewCommit = null;
    reviewWorktree = true;
    reviewInitialPath = path;
    reviewOverlay = true;
    reviewWide = false;
    inspectorBeforeReview = false;
    reviewOpen = true;
  }

  function openRepository(sessionId: string) {
    focusedPaneId = sessionId;
    reviewOpen = false;
    inspectorOpen = true;
    inspectorSection = "repository";
  }

  function closeReview() {
    reviewOpen = false;
    reviewInitialPath = undefined;
    reviewCommit = null;
    reviewWorktree = false;
    if (inspectorBeforeReview) inspectorOpen = true;
    inspectorBeforeReview = false;
  }

  function persistWorkspaceLayout() {
    if (typeof localStorage === "undefined") return;
    const references: Record<string, WorkspaceSessionReference> = {};
    for (const id of [primaryId, secondaryId, tertiaryId]) {
      const session = sessions.find((item) => item.id === id);
      if (id && session?.nativeSessionId) references[id] = { agent: session.agent, nativeSessionId: session.nativeSessionId, ...(session.remote ? { remoteComputerId: session.remote.computerId } : {}) };
    }
    localStorage.setItem(workspaceLayoutKey, JSON.stringify({ primaryId, secondaryId, tertiaryId, focusedPaneId, maximizedPaneId, splitRatio, tertiaryRatio, projectFilter, inspectorOpen, references }));
  }

  function restoreWorkspaceLayout() {
    try {
      const saved = JSON.parse(localStorage.getItem(workspaceLayoutKey) ?? "null") as {
        primaryId?: string;
        secondaryId?: string;
        tertiaryId?: string;
        focusedPaneId?: string;
        maximizedPaneId?: string;
        splitRatio?: number;
        tertiaryRatio?: number;
        projectFilter?: string;
        inspectorOpen?: boolean;
        references?: Record<string, WorkspaceSessionReference>;
      } | null;
      primaryId = saved?.primaryId ?? null;
      secondaryId = saved?.secondaryId ?? null;
      tertiaryId = saved?.tertiaryId ?? null;
      focusedPaneId = saved?.focusedPaneId ?? primaryId;
      maximizedPaneId = saved?.maximizedPaneId ?? null;
      restoredPaneReferences = saved?.references && typeof saved.references === "object" ? saved.references : {};
      if (Number.isFinite(saved?.splitRatio)) {
        splitRatio = Math.min(0.75, Math.max(0.25, saved?.splitRatio ?? 0.5));
      }
      if (Number.isFinite(saved?.tertiaryRatio)) {
        tertiaryRatio = Math.min(0.5, Math.max(0.22, saved?.tertiaryRatio ?? 0.34));
      }
      projectFilter = saved?.projectFilter ?? "all";
      inspectorOpen = saved?.inspectorOpen ?? true;
    } catch {
      localStorage.removeItem(workspaceLayoutKey);
    }
  }

  function resizeSplit(clientX: number, divider: 0 | 1) {
    if (!workbenchElement) return;
    const bounds = workbenchElement.getBoundingClientRect();
    if (!bounds.width) return;
    const pointerRatio = Math.min(1, Math.max(0, (clientX - bounds.left) / bounds.width));
    if (divider === 1 && tertiary) {
      tertiaryRatio = Math.min(0.5, Math.max(0.22, 1 - pointerRatio));
      return;
    }
    const availableRatio = tertiary ? 1 - tertiaryRatio : 1;
    splitRatio = Math.min(0.75, Math.max(0.25, pointerRatio / availableRatio));
  }

  function beginSplitResize(event: PointerEvent, divider: 0 | 1) {
    if (event.button !== 0) return;
    event.preventDefault();
    resizingDivider = divider;
    event.currentTarget instanceof HTMLElement && event.currentTarget.setPointerCapture(event.pointerId);
    resizeSplit(event.clientX, divider);
  }

  function moveSplitResize(event: PointerEvent) {
    if (resizingDivider === null) return;
    resizeSplit(event.clientX, resizingDivider);
  }

  function endSplitResize(event: PointerEvent) {
    if (resizingDivider === null) return;
    resizingDivider = null;
    if (event.currentTarget instanceof HTMLElement && event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    persistWorkspaceLayout();
  }

  function handleSplitKeydown(event: KeyboardEvent, divider: 0 | 1) {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    if (divider === 1 && tertiary) {
      if (event.key === "Home") tertiaryRatio = 0.5;
      else if (event.key === "End") tertiaryRatio = 0.22;
      else tertiaryRatio = Math.min(0.5, Math.max(0.22, tertiaryRatio + (event.key === "ArrowLeft" ? 0.04 : -0.04)));
    } else if (event.key === "Home") splitRatio = 0.25;
    else if (event.key === "End") splitRatio = 0.75;
    else splitRatio = Math.min(0.75, Math.max(0.25, splitRatio + (event.key === "ArrowLeft" ? -0.04 : 0.04)));
    persistWorkspaceLayout();
  }

  function workbenchColumns() {
    if (maximizedSession || !secondary) return undefined;
    if (reviewFocusSession) {
      const shown = [primary, secondary, tertiary].filter(Boolean).map((item) => item?.id === reviewFocusSession.id ? "minmax(0, 1fr)" : "0px");
      return shown.join(" 0px ");
    }
    if (!tertiary) return `minmax(0, ${splitRatio}fr) 7px minmax(0, ${1 - splitRatio}fr)`;
    const shared = 1 - tertiaryRatio;
    return `minmax(0, ${splitRatio * shared}fr) 7px minmax(0, ${(1 - splitRatio) * shared}fr) 7px minmax(0, ${tertiaryRatio}fr)`;
  }

  // startDragging hands the press to the window manager, which can swallow the
  // browser's dblclick, so a double press is recognized from the two pointerdowns.
  let lastHeaderPress = { at: 0, x: 0, y: 0 };

  function isHeaderDoublePress(event: PointerEvent) {
    const double = event.timeStamp - lastHeaderPress.at < 420
      && Math.hypot(event.clientX - lastHeaderPress.x, event.clientY - lastHeaderPress.y) < 6;
    lastHeaderPress = double
      ? { at: 0, x: 0, y: 0 }
      : { at: event.timeStamp, x: event.clientX, y: event.clientY };
    return double;
  }

  function toggleWorkspaceMaximized() {
    void getCurrentWindow().toggleMaximize();
  }

  function beginWorkspaceDrag(event: PointerEvent) {
    if (event.button !== 0) return;
    const target = event.target instanceof Element ? event.target : null;
    if (target?.closest("button, input, textarea, select, a, summary, .header-selectors, [role='button']")) return;
    event.preventDefault();
    if (isHeaderDoublePress(event)) {
      toggleWorkspaceMaximized();
      return;
    }
    if (!/Windows/i.test(navigator.userAgent)) {
      void getCurrentWindow().startDragging();
      return;
    }
    // Windows enters its own move loop on the press and swallows the second click of a double
    // click, so the drag only starts once the pointer actually moves.
    const startX = event.clientX;
    const startY = event.clientY;
    const stop = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", stop);
      window.removeEventListener("pointercancel", stop);
    };
    const move = (next: PointerEvent) => {
      if (!next.buttons) { stop(); return; }
      if (Math.hypot(next.clientX - startX, next.clientY - startY) < 4) return;
      stop();
      void getCurrentWindow().startDragging();
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", stop);
    window.addEventListener("pointercancel", stop);
  }

  function beginWorkspaceResize(event: PointerEvent, direction: typeof workspaceResizeEdges[number]) {
    if (event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    void getCurrentWindow().startResizeDragging(direction);
  }

  async function returnToOrb() {
    // A close request is the desktop asking Lume to quit; the Orb is asked for by name.
    await returnToOrbWindow();
  }

  async function updatePreference<K extends keyof Preferences>(key: K, value: Preferences[K]) {
    return savePreferencePatch({ [key]: value } as Pick<Preferences, K>);
  }

  function showWorkflowBoard(open: boolean) {
    finishSidebarSessionDrag();
    boardOpen = open;
    if (open) {
      boardMounted = true;
      extensionsOpen = false;
      notesOpen = false;
      automationsOpen = false;
    }
    try { localStorage.setItem("lume:workflow-board:open", String(open)); }
    catch { /* Opening the board is still available when storage is disabled. */ }
    // The first time the board opens, a short tour shows how to build a workflow.
    window.clearTimeout(boardTourTimer);
    if (open && !activeTour && tourSeen(workspaceTourKey) && !tourSeen(boardTourKey)) boardTourTimer = window.setTimeout(() => { if (boardOpen && !activeTour) activeTour = "board"; }, 700);
  }

  function tourSeen(key: string) {
    try { return localStorage.getItem(key) !== null; }
    catch { return true; /* Without storage the tour would show every time; it stays in Settings. */ }
  }

  // The first time the Workspace opens, a short tour shows where things are: once the chats have loaded, so a chat
  // that was already open is never mistaken for an empty Workspace.
  $effect(() => {
    if (loading || activeTour || tourSeen(workspaceTourKey)) return;
    const timer = window.setTimeout(() => {
      if (activeTour) return;
      enterTourDemo();
      activeTour = "workspace";
    }, 900);
    return () => window.clearTimeout(timer);
  });

  /** Opens the example chat in the first pane when none is open, remembering the panes to put back afterwards. */
  function enterTourDemo() {
    if (primary || tourDemo) return;
    tourDemoRestore = { primaryId, secondaryId, tertiaryId, focusedPaneId };
    tourDemo = tourDemoSession(language);
    primaryId = tourDemo.id;
    secondaryId = null;
    tertiaryId = null;
    focusedPaneId = tourDemo.id;
  }

  function leaveTourDemo() {
    if (!tourDemo) return;
    const restore = tourDemoRestore;
    tourDemo = null;
    tourDemoRestore = null;
    primaryId = restore?.primaryId ?? null;
    secondaryId = restore?.secondaryId ?? null;
    tertiaryId = restore?.tertiaryId ?? null;
    focusedPaneId = restore?.focusedPaneId ?? primaryId;
    persistWorkspaceLayout();
  }

  function startTour(kind: "workspace" | "board") {
    closeSettings();
    if (kind === "board") showWorkflowBoard(true);
    else enterTourDemo();
    window.clearTimeout(boardTourTimer);
    activeTour = kind;
  }

  function finishTour() {
    leaveTourDemo();
    try { localStorage.setItem(activeTour === "board" ? boardTourKey : workspaceTourKey, "seen"); }
    catch { /* The tour shows again next time when storage is unavailable. */ }
    activeTour = null;
  }

  /** Each step points at something on screen: overlays that would cover it are closed first. */
  function prepareTourStep() {
    if (activeTour === "board") { if (!boardOpen) showWorkflowBoard(true); }
    else { if (boardOpen) showWorkflowBoard(false); enterTourDemo(); }
    if (extensionsOpen) showExtensions(false);
    if (notesOpen) showNotes(false);
    if (automationsOpen) showAutomations(false);
    if (paletteOpen) paletteOpen = false;
    if (settingsOpen) closeSettings();
    headerControl = null;
    launcherOpen = false;
  }

  function showExtensions(open: boolean) {
    finishSidebarSessionDrag();
    extensionsOpen = open;
    if (open) { showWorkflowBoard(false); notesOpen = false; automationsOpen = false; }
  }

  function showNotes(open: boolean) {
    finishSidebarSessionDrag();
    if (open) { showWorkflowBoard(false); extensionsOpen = false; automationsOpen = false; }
    notesOpen = open;
  }

  function showAutomations(open: boolean) {
    finishSidebarSessionDrag();
    if (open) { showWorkflowBoard(false); extensionsOpen = false; notesOpen = false; }
    automationsOpen = open;
  }

  const paletteProjectDirectories = $derived.by(() => {
    const dirs: string[] = [];
    const seen = new Set<string>();
    const add = (dir?: string | null) => {
      const value = dir?.trim();
      if (!value || seen.has(value)) return;
      seen.add(value);
      dirs.push(value);
    };
    add(focusedSession?.workingDirectory);
    for (const session of orderedSessions) {
      if (!session.remote) add(session.workingDirectory);
    }
    return dirs;
  });

  const paletteCommands = $derived.by<PaletteCommand[]>(() => {
    const items: PaletteCommand[] = [
      {
        id: "open-automations",
        title: tr("Open Automations (Scheduled Tasks)", "Abrir Automações (Tarefas agendadas)"),
        subtitle: tr("Schedule recurring prompts & Mobile alerts", "Agendar prompts recorrentes e alertas no Mobile"),
        keywords: ["schedule", "cron", "agenda", "agendar", "automacao", "tarefa", "recorrente"],
        icon: "clock",
      },
      {
        id: "open-notes",
        title: tr("Open Notes & Plans", "Abrir Notas e Planos"),
        subtitle: tr("Browse saved notes and markdown plans", "Navegar por notas e planos salvos"),
        keywords: ["notes", "notas", "plan", "plano", "markdown"],
        icon: "note",
      },
      {
        id: "open-board",
        title: tr("Open Workflow Board", "Abrir Board de Workflow"),
        subtitle: tr("Chain agents in automated multi-step flows", "Encadear agentes em fluxos automatizados"),
        keywords: ["workflow", "board", "pipeline", "fluxo"],
        icon: "split",
      },
      {
        id: "open-extensions",
        title: tr("Open Extensions & MCP", "Abrir Extensões e MCP"),
        subtitle: tr("Manage plugins, skills and MCP servers", "Gerenciar plugins, skills e servidores MCP"),
        keywords: ["extensions", "extensoes", "mcp", "plugin", "skill"],
        icon: "plug",
      },
      {
        id: "open-remote-computers",
        title: tr("Remote Computers (LAN / Relay)", "Computadores Remotos (LAN / Relay)"),
        subtitle: tr("Pair, authenticate and launch sessions on other PCs", "Parear, autenticar e abrir sessões em outros PCs"),
        keywords: ["remote", "remoto", "node", "relay", "lan", "pc", "computador"],
        icon: "server",
      },
      {
        id: "open-settings",
        title: tr("Workspace Settings", "Ajustes do Workspace"),
        subtitle: tr("Theme, triggers, compaction, shortcuts and Mobile", "Tema, gatilhos, compactação, atalhos e Mobile"),
        keywords: ["settings", "config", "ajustes", "preferencias"],
        icon: "settings",
      },
      {
        id: "open-appearance",
        title: tr("Appearance", "Aparência"),
        subtitle: tr("Looks, live scenes, colors, panels, text and mascot", "Visuais, cenários vivos, cores, painéis, texto e mascote"),
        keywords: ["look", "theme", "visual", "tema", "wallpaper", "background", "papel", "parede", "fundo", "cenario", "cores", "colors", "font", "fonte", "mascot"],
        icon: "image",
      },
      {
        id: "toggle-theme",
        title: darkMode ? tr("Switch to Light Mode", "Mudar para modo claro") : tr("Switch to Dark Mode", "Mudar para modo escuro"),
        subtitle: tr("Toggle Workspace appearance", "Alternar aparência do Workspace"),
        keywords: ["theme", "tema", "dark", "light", "escuro", "claro"],
        icon: "bolt",
      },
      {
        id: "toggle-inspector",
        title: inspectorOpen ? tr("Hide Inspector", "Ocultar Inspector") : tr("Show Inspector", "Mostrar Inspector"),
        subtitle: tr("Session details, files and git repository", "Detalhes da sessão, arquivos e repositório git"),
        keywords: ["inspector", "git", "repository", "arquivos"],
        icon: "inspector",
      },
      {
        id: "toggle-sidebar",
        title: sidebarCollapsed ? tr("Expand Sidebar", "Expandir barra lateral") : tr("Collapse Sidebar", "Recolher barra lateral"),
        subtitle: tr("Show or hide the agents list", "Mostrar ou ocultar a lista de agentes"),
        keywords: ["sidebar", "barra", "lateral"],
        icon: "columns",
      },
      {
        id: "reload-agents",
        title: tr("Reload Agents", "Recarregar agentes"),
        subtitle: tr("Refresh active sessions and remote computers", "Atualizar sessões ativas e computadores remotos"),
        keywords: ["reload", "refresh", "recarregar", "atualizar"],
        icon: "refresh",
      },
      {
        id: "return-orb",
        title: tr("Return to Orb", "Voltar ao Orb"),
        subtitle: tr("Switch back to compact floating Orb mode", "Voltar para o modo compacto do Orb"),
        keywords: ["orb", "compact", "flutuante"],
        icon: "orb",
      },
    ];

    if (focusedSession) {
      items.unshift({
        id: "open-review",
        title: tr("Open Review Center", "Abrir Central de Revisão"),
        subtitle: `${sessionName(focusedSession)} · ${focusedSession.project}`,
        keywords: ["review", "revisao", "diff", "alteracoes"],
        icon: "diff",
      });
    }

    for (const look of [...appearanceLooks, plainLook]) {
      items.push({
        id: `look:${look.id}`,
        title: `${tr("Look", "Visual")}: ${tr(look.label, look.labelPt)}`,
        subtitle: tr("Scene, colors and panels that go together", "Cenário, cores e painéis que combinam"),
        keywords: [tr(look.label, look.labelPt), "look", "visual", "theme", "tema", "wallpaper"],
        icon: "image",
        searchOnly: true,
      });
    }

    for (const integration of integrations.filter((item) => item.installed && item.canLaunch)) {
      items.push({
        id: `launch:${integration.kind}`,
        title: tr(`New ${integration.label} chat`, `Novo chat ${integration.label}`),
        subtitle: tr("Choose a project folder and start a session", "Escolher uma pasta e iniciar uma sessão"),
        keywords: ["new", "novo", "chat", "session", "sessao", integration.label, integration.kind],
        icon: "plus",
        agent: integration.kind === "claude" ? "claude_code" : integration.kind,
      });
    }

    return items;
  });

  function openPalette() {
    if (!integrations.length) {
      void loadIntegrationStatuses()
        .then((list) => { integrations = list; })
        .catch(() => undefined);
    }
    paletteOpen = true;
  }

  function closeStageOverlays() {
    if (boardOpen) showWorkflowBoard(false);
    if (extensionsOpen) showExtensions(false);
    if (notesOpen) showNotes(false);
    if (automationsOpen) showAutomations(false);
  }

  function handlePaletteChat(session: HubSession, beside: boolean) {
    closeStageOverlays();
    if (beside) openSessionAlongside(session.id);
    else selectSession(session);
  }

  function handlePaletteMessage(hit: GlobalMessageHit) {
    closeStageOverlays();
    const target =
      (hit.sessionId ? sessions.find((item) => item.id === hit.sessionId) : null)
      ?? (hit.nativeSessionId ? sessions.find((item) => item.nativeSessionId === hit.nativeSessionId) : null);
    if (target) {
      selectSession(target);
      if (hit.id.startsWith("live:")) {
        const parts = hit.id.split(":");
        const activityId = parts.slice(2).join(":");
        if (activityId) requestPromptJump(target.id, { activityId });
      }
    }
  }

  function handlePaletteNote(note: SessionNote) {
    const linked = noteSession(note);
    if (linked) {
      openNoteLink(note);
    } else {
      showNotes(true);
    }
  }

  function handlePaletteFile(file: WorkspaceFileHit) {
    void openWorkspaceFile(file.directory, file.path).catch((reason) => {
      settingsError = String(reason).replace(/^Error:\s*/, "");
    });
  }

  function handlePaletteCommand(commandId: string) {
    if (commandId.startsWith("launch:")) {
      const kind = commandId.slice("launch:".length) as IntegrationStatus["kind"];
      void startSession(kind);
      return;
    }
    if (commandId.startsWith("look:")) {
      const look = [...appearanceLooks, plainLook].find(({ id }) => commandId === `look:${id}`);
      if (!look) return;
      keepOwnLook(preferences);
      void savePreferencePatch(lookPatch(look, preferences));
      return;
    }
    switch (commandId) {
      case "open-appearance": openSettingsPage("appearance"); break;
      case "open-automations": showAutomations(true); break;
      case "open-notes": showNotes(true); break;
      case "open-board": showWorkflowBoard(true); break;
      case "open-extensions": showExtensions(true); break;
      case "open-review":
        closeStageOverlays();
        openReview();
        break;
      case "open-remote-computers":
        openSettingsPage("remoteComputers");
        break;
      case "open-settings": openSettings(); break;
      case "toggle-theme": void updatePreference("darkMode", !darkMode); break;
      case "toggle-inspector":
        closeStageOverlays();
        toggleInspector();
        break;
      case "toggle-sidebar": void toggleSidebar(); break;
      case "reload-agents": void reloadAgents(); break;
      case "return-orb": void returnToOrb(); break;
    }
  }

  function handlePaletteComputer(computerId: string) {
    const remoteSession = orderedSessions.find((session) => session.remote?.computerId === computerId);
    if (remoteSession) {
      closeStageOverlays();
      selectSession(remoteSession);
    } else {
      openSettingsPage("remoteComputers");
    }
  }

  /** The chat a note was saved from, if it is still in the workspace. */
  function noteSession(note: SessionNote) {
    return note.nativeSessionId ? sessions.find((session) => session.nativeSessionId === note.nativeSessionId) ?? null : null;
  }

  /** Leaves the Notes tab for the chat a note came from, scrolled to its prompt when it has one. */
  function openNoteLink(note: SessionNote) {
    const session = noteSession(note);
    if (!session) return;
    showNotes(false);
    selectSession(session);
    if (note.promptActivityId) requestPromptJump(session.id, { activityId: note.promptActivityId });
  }

  async function deleteWorkflowBoardGroup(id: string) {
    const deadline = Date.now() + 15_000;
    while (settingsSaving && Date.now() < deadline) {
      await new Promise<void>((resolve) => setTimeout(resolve, 50));
    }
    if (settingsSaving) throw new Error(tr("Preferences are still being saved. Try again.", "Os ajustes ainda estão sendo salvos. Tente novamente."));
    if (!preferences.workflowGroups.some((item) => item.id === id)) return;
    if (!await updatePreference("workflowGroups", preferences.workflowGroups.filter((item) => item.id !== id))) {
      throw new Error(settingsError || tr("Could not delete the workflow.", "Não foi possível excluir o workflow."));
    }
  }

  async function saveWorkflowBoardGroup(group: WorkflowGroupDefinition) {
    const deadline = Date.now() + 15_000;
    while (settingsSaving && Date.now() < deadline) {
      await new Promise<void>((resolve) => setTimeout(resolve, 50));
    }
    if (settingsSaving) throw new Error(tr("Preferences are still being saved. Try again.", "Os ajustes ainda estão sendo salvos. Tente novamente."));
    const next = preferences.workflowGroups.some((item) => item.id === group.id)
      ? preferences.workflowGroups.map((item) => item.id === group.id ? group : item)
      : [...preferences.workflowGroups, group];
    if (!await updatePreference("workflowGroups", next)) {
      throw new Error(settingsError || tr("Could not save the workflow.", "Não foi possível salvar o workflow."));
    }
  }

  // Each chat shows the workflow step it plays. The runtime sends every run change to all windows, so the Workspace
  // keeps the latest run of each saved group with the same rule as the board.
  let workflowRuns = $state<Record<string, WorkflowRun | null>>({});
  let workflowLayoutNames = $state<Record<string, string>>({});
  const requestedWorkflowRuns = new Set<string>();
  function acceptWorkflowRun(run: WorkflowRun | null) {
    if (!run || !newerRun(workflowRuns[run.workflowId], run)) return;
    workflowRuns = { ...workflowRuns, [run.workflowId]: run };
  }
  $effect(() => {
    for (const group of preferences.workflowGroups) {
      if (requestedWorkflowRuns.has(group.id)) continue;
      requestedWorkflowRuns.add(group.id);
      void desktopWorkflowBackend.loadRun(group.id).then(acceptWorkflowRun).catch(() => { requestedWorkflowRuns.delete(group.id); });
    }
  });
  // Names given on the board live with its layout on this computer; they are read again when the board opens or
  // closes and after it had time to save.
  $effect(() => {
    void boardOpen;
    void preferences.workflowGroups;
    workflowLayoutNames = boardLayoutNames();
    const timer = window.setTimeout(() => { workflowLayoutNames = boardLayoutNames(); }, 400);
    return () => window.clearTimeout(timer);
  });
  // Keyed by the chat's current native id: a Codex thread can change it, and the steps follow the new one.
  const workflowPresence = $derived(sessionWorkflowPresence(preferences.workflowGroups, workflowRuns, workflowLayoutNames, language === "pt-BR"));
  const sidebarWorkflowList = $derived(sidebarWorkflows(preferences.workflowGroups, workflowRuns, workflowLayoutNames, language === "pt-BR"));
  function workflowStepsFor(session: HubSession): WorkflowPresence[] {
    const key = session.nativeSessionId?.trim();
    return key ? workflowPresence.get(key) ?? [] : [];
  }
  function workflowToneLabel(tone: PresenceTone) {
    return {
      running: tr("Running", "Executando"),
      approval: tr("Awaiting approval", "Aguardando aprovação"),
      ready: tr("Ready for next step", "Pronto para a próxima etapa"),
      paused: tr("Paused", "Pausado"),
      failed: tr("Failed", "Falhou"),
      done: tr("Done", "Concluído"),
      idle: "",
    }[tone];
  }
  function workflowStepLabel(step: WorkflowPresence) {
    const state = workflowToneLabel(presenceTone(step));
    return [tr(`Step ${step.index}/${step.total}`, `Etapa ${step.index}/${step.total}`), step.roleLabel, step.name, state].filter(Boolean).join(" · ");
  }
  /** The step a chat shows in its strip: only while that workflow's run is active. */
  function activeWorkflowStep(session: HubSession) {
    return workflowStepsFor(session).find((step) => step.runActive) ?? null;
  }
  async function runWorkflowStripAction(step: WorkflowPresence, action: WorkflowStripAction) {
    const backend = desktopWorkflowBackend;
    const commands = { approve: backend.approve, advance: backend.advance, retry: backend.retry, skip: backend.skip };
    acceptWorkflowRun(await commands[action](step.workflowId));
  }
  // The board picks the group up once it is mounted and the group is in its list.
  let boardFocusRequest = $state<{ groupId: string; name?: string; nonce: number } | null>(null);
  function openWorkflowOnBoard(groupId: string, name?: string) {
    boardFocusRequest = { groupId, name, nonce: (boardFocusRequest?.nonce ?? 0) + 1 };
    showWorkflowBoard(true);
  }
  let workflowMenu = $state<{ id: string; x: number; y: number } | null>(null);
  let workflowMenuNode = $state<HTMLDivElement | null>(null);
  function openWorkflowMenu(id: string, x: number, y: number) {
    sessionContextMenu = null;
    workflowMenu = { id, x, y };
    void tick().then(() => workflowMenuNode?.querySelector<HTMLButtonElement>("button")?.focus());
  }
  const menuWorkflow = $derived(workflowMenu ? sidebarWorkflowList.find((item) => item.id === workflowMenu!.id) ?? null : null);
  /** A workflow row opens its chats side by side, in chain order, as many as the panes hold. */
  function openWorkflowChats(workflow: SidebarWorkflow) {
    const chats = workflow.members.map((member) => sessionForStep(member.nativeId))
      .filter((session, index, list): session is HubSession => Boolean(session) && list.indexOf(session) === index)
      .slice(0, 3);
    if (!chats.length) {
      sessionContextError = tr("None of this workflow's chats is open.", "Nenhum chat deste workflow está aberto.");
      return;
    }
    if (boardOpen) showWorkflowBoard(false);
    if (chats.some((session) => !session.remote && projectFilter !== "all" && projectKey(session.workingDirectory ?? session.project) !== projectFilter)) projectFilter = "all";
    const previousCount = currentPaneIds().length;
    [primaryId, secondaryId, tertiaryId] = [chats[0]?.id ?? null, chats[1]?.id ?? null, chats[2]?.id ?? null];
    if (chats.length > 1 && previousCount !== chats.length) {
      splitRatio = .5;
      tertiaryRatio = .34;
    }
    focusedPaneId = chats[0].id;
    maximizedPaneId = null;
    persistWorkspaceLayout();
  }
  // The sidebar menu builds the same groups the board does: one step per chat, chained from the end of the route.
  let workflowSubmenuOpen = $state(false);
  const openPaneSessions = $derived(currentPaneIds().map((id) => sessions.find((session) => session.id === id)).filter((session): session is HubSession => Boolean(session)));
  async function addChatsToWorkflow(chats: HubSession[], groupId: string | null) {
    if (sessionContextBusy) return;
    sessionContextError = "";
    const base = groupId ? preferences.workflowGroups.find((item) => item.id === groupId) : undefined;
    const refuse = (message: string) => { sessionContextMenu = null; sessionContextError = message; };
    if (groupId && !base) return refuse(tr("That workflow no longer exists.", "Esse workflow não existe mais."));
    if (base && runIsActive(workflowRuns[base.id])) {
      return refuse(tr("This workflow is running. Let it finish or cancel it on the board before adding steps.", "Este workflow está em execução. Deixe terminar ou cancele no board antes de adicionar etapas."));
    }
    const connected = chats.filter((chat) => chat.nativeSessionId?.trim());
    if (!connected.length) return refuse(tr("Connect this conversation before adding it to a workflow.", "Conecte esta conversa antes de adicioná-la a um workflow."));
    const fresh = base ? connected.filter((chat) => !base.steps.some((step) => step.sessionNativeId === chat.nativeSessionId)) : connected;
    if (!fresh.length) return refuse(tr("This conversation is already a step of that workflow.", "Esta conversa já é uma etapa desse workflow."));
    if (!base && fresh.length < 2 && chats.length > 1) return refuse(tr("Open at least two connected chats to chain them.", "Abra ao menos dois chats conectados para encadeá-los."));
    sessionContextBusy = true;
    try {
      const offset = base?.steps.length ?? 0;
      const roles = [...new Set(fresh.map((_, index) => defaultRole(offset + index)))];
      const contracts: Partial<Record<WorkflowRole, WorkflowRoleContract>> = Object.fromEntries(
        await Promise.all(roles.map(async (role) => [role, await desktopWorkflowBackend.roleContract(role)] as const)),
      );
      const { group, added } = chainGroupFromSessions(fresh, contracts, base ?? newGroup());
      if (!added.length) return refuse(tr("Could not add these chats to the workflow.", "Não foi possível adicionar esses chats ao workflow."));
      await saveWorkflowBoardGroup(group);
      sessionContextMenu = null;
      // A new group gets the name the board itself would give it; an existing one keeps its own.
      openWorkflowOnBoard(group.id, base ? undefined : "Workflow " + preferences.workflowGroups.length);
    } catch (reason) {
      sessionContextError = String(reason).replace(/^Error:\s*/, "");
    } finally {
      sessionContextBusy = false;
    }
  }
  function workflowChipTitle(steps: WorkflowPresence[]) {
    return steps.map((step) => workflowStepLabel(step) + (step.objective && step.runActive ? "\n" + step.objective : "")).join("\n\n");
  }

  async function savePreferencePatch(patch: Partial<Preferences>) {
    // A later change waits for the save in flight instead of being dropped (a slider can commit right behind another).
    while (settingsSaving) await new Promise((resolve) => setTimeout(resolve, 30));
    const previous = preferences;
    const next = { ...preferences, ...patch };
    preferences = next;
    language = next.language;
    settingsSaving = true;
    settingsError = "";
    try {
      await savePreferences(next);
      await emit("lume://preferences-changed", next);
      return true;
    } catch (reason) {
      preferences = previous;
      language = previous.language;
      settingsError = String(reason).replace(/^Error:\s*/, "");
      return false;
    } finally {
      settingsSaving = false;
    }
  }

  async function loadSettingsResource(resource: SettingsDataResource) {
    const inFlight = settingsResourceRequests.get(resource);
    if (inFlight) return inFlight;
    if (Date.now() - (settingsResourceLoadedAt.get(resource) ?? 0) < 30_000) return;

    settingsResourceLoadingCount += 1;
    settingsLoading = true;
    const request = (async () => {
      try {
        switch (resource) {
          case "integrations":
            integrations = await loadIntegrationStatuses();
            cliPlans = await loadCliInstallPlans().catch(() => []);
            break;
          case "vscode": vscodeStatus = await loadVscodeStatus(); break;
          case "externalPlugins": externalPlugins = await loadExternalPlugins(); break;
          case "mobileStatus": mobileStatus = await loadMobileGatewayStatus(); break;
          case "pairedDevices": pairedDevices = await loadPairedDevices(); break;
          case "monitors": monitors = (await availableMonitors()).map((monitor, index) => ({
            id: monitor.name ?? `monitor-${index}`,
            label: monitor.name || `${tr("Monitor", "Monitor")} ${index + 1}`,
          })); break;
        }
        settingsResourceLoadedAt.set(resource, Date.now());
        if (!selectedProfileKey) selectedProfileKey = detectedProjects[0]?.key ?? null;
      } catch (reason) {
        settingsError = String(reason).replace(/^Error:\s*/, "");
      } finally {
        settingsResourceLoadingCount = Math.max(0, settingsResourceLoadingCount - 1);
        settingsLoading = settingsResourceLoadingCount > 0;
      }
    })();
    settingsResourceRequests.set(resource, request);
    try {
      await request;
    } finally {
      if (settingsResourceRequests.get(resource) === request) settingsResourceRequests.delete(resource);
    }
  }

  async function loadSettingsPageData(page: SettingsPage) {
    const inFlight = settingsPageRequests.get(page);
    if (inFlight) return inFlight;
    const resources = settingsPageResources[page];
    if (!resources.length) return;

    settingsLoadingSections = [...settingsLoadingSections, page];
    const request = Promise.all(resources.map(loadSettingsResource)).then(() => undefined);
    settingsPageRequests.set(page, request);
    try {
      await request;
    } finally {
      settingsLoadingSections = settingsLoadingSections.filter((item) => item !== page);
      if (settingsPageRequests.get(page) === request) settingsPageRequests.delete(page);
    }
  }

  function closeSettings() {
    settingsOpen = false;
    resetConfirming = false;
  }

  /** Opens the settings on one page, or on their home without one. */
  function openSettingsPage(page: SettingsPage | null, tab?: AppearanceTab) {
    settingsOpen = true;
    settingsPage = page;
    if (tab) appearanceTab = tab;
    if (page) { void loadSettingsPageData(page); return; }
    // The home only shows how things are: what has to start a program to answer is asked once.
    for (const resource of ["mobileStatus", "pairedDevices", "externalPlugins"] as const) void loadSettingsResource(resource);
    if (!integrations.length) void loadSettingsResource("integrations");
  }

  const openSettings = () => openSettingsPage(null);

  /** The rows of the settings' home, each with how it is set now. */
  const settingsGroups = $derived.by(() => {
    const some = (names: string[]) => names.length > 2 ? `${names.slice(0, 2).join(", ")} ${tr("and", "e")} ${tr(`${names.length - 2} more`, `mais ${names.length - 2}`)}` : names.join(tr(" and ", " e "));
    const connected = integrations.filter((integration) => integration.configured).map((integration) => integration.label);
    const remotes = [...new Set(sessions.map((session) => session.remote?.computer).filter((name): name is string => Boolean(name)))];
    const startup = { ask: tr("asks how to open", "pergunta como abrir"), orb: tr("opens as the Orb", "abre no Orb"), workspace: tr("opens the Workspace", "abre no Workspace") }[preferences.startupMode];
    const phones = pairedDevices.length;
    return [
      { title: tr("General", "Geral"), rows: [
        { id: "preferences", icon: "preferences", title: tr("Preferences", "Preferências"), status: `${language === "pt-BR" ? "Português" : "English"} · ${startup}` },
        { id: "shortcuts", icon: "shortcuts", title: tr("Keyboard shortcuts", "Atalhos de teclado"), status: `${preferences.openShortcut} ${tr("opens Lume", "abre o Lume")}` },
        { id: "projectProfiles", icon: "profiles", title: tr("Project profiles", "Perfis por projeto"), status: detectedProjects.length ? some(detectedProjects.map((project) => project.label)) : tr("Sounds, screen and permissions per project", "Sons, tela e permissões de cada projeto") },
      ] },
      { title: tr("Agents", "Agentes"), rows: [
        { id: "agents", icon: "agents", title: tr("Agents", "Agentes"), status: connected.length ? some(connected) : tr("Install and connect each CLI", "Instale e conecte cada CLI") },
        { id: "companions", icon: "companions", title: tr("Companions", "Companions"), status: tr("VS Code and browsers", "VS Code e navegadores") },
        { id: "externalDetectors", icon: "detectors", title: tr("External detectors", "Detectores externos"), status: externalPlugins.length ? some(externalPlugins.map((plugin) => plugin.name)) : tr("Watch other CLIs", "Acompanhe outras CLIs") },
      ] },
      { title: tr("Connections", "Conexões"), rows: [
        { id: "mobileAccess", icon: "mobile", title: tr("Mobile access", "Acesso mobile"), status: phones
          ? `${tr(`${phones} paired ${phones === 1 ? "phone" : "phones"}`, `${phones} ${phones === 1 ? "celular pareado" : "celulares pareados"}`)} · Relay ${mobileStatus?.relayEnabled ? tr("on", "ligado") : tr("off", "desligado")}`
          : tr("Follow the agents from your phone", "Acompanhe os agentes pelo celular") },
        { id: "remoteComputers", icon: "remote", title: tr("Remote computers", "Computadores remotos"), status: remotes.length ? some(remotes) : tr("Use the agents of another computer", "Use os agentes de outro computador") },
      ] },
    ] satisfies ComponentProps<typeof WorkspaceSettings>["groups"];
  });

  async function toggleIntegration(integration: IntegrationStatus) {
    if (!integration.installed || !integration.canConfigure) return;
    if (integration.kind === "antigravity" && !integration.configured) {
      antigravityHookConfirmation = true;
      return;
    }
    await setIntegrationConfigured(integration, !integration.configured);
  }

  async function setIntegrationConfigured(integration: IntegrationStatus, enabled: boolean) {
    if (!integration.installed || !integration.canConfigure) return;
    configuringIntegration = integration.kind;
    settingsMessage = "";
    try {
      await configureIntegration(integration.kind, enabled);
      integrations = await loadIntegrationStatuses();
    } catch (reason) {
      settingsError = String(reason).replace(/^Error:\s*/, "");
    } finally {
      configuringIntegration = null;
    }
  }

  async function confirmAntigravityHooks() {
    antigravityHookConfirmation = false;
    const integration = integrations.find((item) => item.kind === "antigravity");
    if (integration) await setIntegrationConfigured(integration, true);
  }

  /** After an install attempt the CLI may be new: look for it again. */
  async function finishCliInstall() {
    installingPlan = null;
    try {
      integrations = await loadIntegrationStatuses();
      cliPlans = await loadCliInstallPlans();
    } catch (reason) {
      settingsError = String(reason).replace(/^Error:\s*/, "");
    }
  }

  async function runIntegrationDiagnostic(integration: IntegrationStatus) {
    diagnosingIntegration = integration.kind;
    try {
      integrationDiagnostics = { ...integrationDiagnostics, [integration.kind]: await diagnoseIntegration(integration.kind) };
    } catch (reason) {
      settingsError = String(reason).replace(/^Error:\s*/, "");
    } finally {
      diagnosingIntegration = null;
    }
  }

  async function toggleVscode() {
    if (!vscodeStatus.installed) return;
    configuringVscode = true;
    try {
      await configureVscode(!vscodeStatus.configured);
      vscodeStatus = await loadVscodeStatus();
    } catch (reason) {
      settingsError = String(reason).replace(/^Error:\s*/, "");
    } finally {
      configuringVscode = false;
    }
  }

  async function addExternalPlugin() {
    const selected = await withNativeDialog(() => openDialog({ multiple: false, directory: false, filters: [{ name: "Lume plugin", extensions: ["json"] }] }));
    if (!selected || Array.isArray(selected)) return;
    installingPlugin = true;
    try {
      await installExternalPlugin(selected);
      externalPlugins = await loadExternalPlugins();
    } catch (reason) {
      settingsError = String(reason).replace(/^Error:\s*/, "");
    } finally {
      installingPlugin = false;
    }
  }

  async function uninstallExternalPlugin(id: string) {
    try {
      await removeExternalPlugin(id);
      externalPlugins = await loadExternalPlugins();
    } catch (reason) {
      settingsError = String(reason).replace(/^Error:\s*/, "");
    }
  }

  function shortcutFromEvent(event: KeyboardEvent) {
    if (["Control", "Shift", "Alt", "Meta"].includes(event.key)) return null;
    const modifiers = [event.ctrlKey ? "Ctrl" : "", event.altKey ? "Alt" : "", event.shiftKey ? "Shift" : "", event.metaKey ? "Super" : ""].filter(Boolean);
    if (!modifiers.length) return null;
    const key = event.code.startsWith("Key") ? event.code.slice(3) : event.code.startsWith("Digit") ? event.code.slice(5) : event.code;
    return key && key !== "Unidentified" ? [...modifiers, key].join("+") : null;
  }

  function captureShortcut(event: KeyboardEvent) {
    event.preventDefault();
    event.stopPropagation();
    if (event.key === "Escape") {
      shortcutEditorKey = null;
      return;
    }
    const shortcut = shortcutFromEvent(event);
    if (shortcut) shortcutDraft = shortcut;
  }

  async function openShortcutEditor(key: Exclude<typeof shortcutEditorKey, null>) {
    shortcutEditorKey = key;
    shortcutDraft = preferences[key];
    await tick();
    document.querySelector<HTMLElement>("[data-shortcut-capture]")?.focus();
  }

  async function saveShortcut() {
    if (!shortcutEditorKey || !shortcutDraft) return;
    if (await updatePreference(shortcutEditorKey, shortcutDraft)) shortcutEditorKey = null;
  }

  async function updateProjectProfile(patch: Partial<Preferences["projectProfiles"][string]>) {
    if (!selectedProfileKey) return;
    const label = detectedProjects.find((project) => project.key === selectedProfileKey)?.label ?? selectedProfileKey;
    const current = selectedProjectProfile ?? { label, soundEnabled: true, preferredAgents: [] };
    await updatePreference("projectProfiles", {
      ...preferences.projectProfiles,
      [selectedProfileKey]: { ...current, ...patch },
    });
  }

  function integrationAgentKind(kind: IntegrationStatus["kind"]): AgentKind {
    return kind === "claude" ? "claude_code" : kind;
  }

  async function togglePreferredAgent(agent: AgentKind) {
    const current = selectedProjectProfile?.preferredAgents ?? [];
    await updateProjectProfile({ preferredAgents: current.includes(agent) ? current.filter((item) => item !== agent) : [...current, agent] });
  }

  async function captureProfilePosition() {
    try {
      const position = await loadOverlayPosition();
      await updateProjectProfile({ overlayX: Math.round(position.x), overlayY: Math.round(position.y) });
    } catch (reason) {
      settingsError = String(reason).replace(/^Error:\s*/, "");
    }
  }

  async function applyProjectProfile() {
    if (!selectedProjectProfile) return;
    await savePreferencePatch({
      monitorId: selectedProjectProfile.monitorId ?? preferences.monitorId,
      overlayX: selectedProjectProfile.overlayX ?? preferences.overlayX,
      overlayY: selectedProjectProfile.overlayY ?? preferences.overlayY,
    });
    settingsMessage = tr("Project profile applied.", "Perfil de projeto aplicado.");
  }

  async function toggleMobileAccess() {
    if (mobileBusy) return;
    mobileBusy = true;
    pairingOffer = null;
    pairingQr = null;
    try {
      mobileStatus = mobileStatus?.networkReachable ? await disableMobileGateway() : await enableMobileGateway();
      if (mobileStatus.networkReachable) await createMobilePairing();
    } catch (reason) {
      settingsError = String(reason).replace(/^Error:\s*/, "");
    } finally {
      mobileBusy = false;
    }
  }

  function mobileRelayStatusText(status: MobileGatewayStatus | null) {
    if (!status?.relayEnabled) {
      return tr("Use mobile data (4G/5G) · Off by default", "Usar pelos dados móveis (4G/5G) · Desligado por padrão");
    }
    if (status.relayConnected) {
      return tr("Connected to Relay · End-to-end encrypted", "Conectado ao Relay · Criptografado de ponta a ponta");
    }
    if (status.relayError) {
      return tr(`Reconnecting to Relay (${status.relayError})`, `Reconectando ao Relay (${status.relayError})`);
    }
    return tr("Connecting to Relay…", "Conectando ao Relay…");
  }

  async function toggleMobileRelay() {
    if (mobileBusy) return;
    mobileBusy = true;
    pairingOffer = null;
    pairingQr = null;
    try {
      mobileStatus = mobileStatus?.relayEnabled ? await disableMobileRelay() : await enableMobileRelay();
      if (mobileStatus.relayEnabled) {
        await createMobilePairing();
      }
    } catch (reason) {
      settingsError = String(reason).replace(/^Error:\s*/, "");
    } finally {
      mobileBusy = false;
    }
  }

  async function createMobilePairing() {
    try {
      pairingOffer = await beginMobilePairing();
      pairingQr = await QRCode.toDataURL(pairingOffer.payload, { width: 184, margin: 3, errorCorrectionLevel: "M" });
    } catch (reason) {
      settingsError = String(reason).replace(/^Error:\s*/, "");
    }
  }

  async function removePairedDevice(id: string) {
    if (mobileBusy) return;
    mobileBusy = true;
    try {
      await revokePairedDevice(id);
      pairedDevices = await loadPairedDevices();
    } catch (reason) {
      settingsError = String(reason).replace(/^Error:\s*/, "");
    } finally {
      mobileBusy = false;
    }
  }

  async function toggleDeviceScope(device: PairedDevice, scope: MobileScope) {
    const scopes = device.scopes.includes(scope) ? device.scopes.filter((item) => item !== scope) : [...device.scopes, scope];
    try {
      await setPairedDeviceScopes(device.id, scopes);
      pairedDevices = await loadPairedDevices();
    } catch (reason) {
      settingsError = String(reason).replace(/^Error:\s*/, "");
    }
  }

  async function resetSettings() {
    if (!resetConfirming) {
      resetConfirming = true;
      return;
    }
    if (await savePreferencePatch(firstPreferences(defaultPreferences))) {
      removeBackgroundImage();
      workspaceBackgroundImageOpacity = 100;
      resetBackgroundImageOffset();
      try { localStorage.removeItem(workspaceBackgroundImageOpacityKey); }
      catch { /* The image opacity still resets for this window. */ }
      resetConfirming = false;
      settingsMessage = tr("Settings restored.", "Ajustes restaurados.");
    }
  }

  function reconcileSelection() {
    if (Object.keys(restoredPaneReferences).length) {
      const resolve = (id: string | null) => resolveWorkspaceSessionId(id, id ? restoredPaneReferences[id] : undefined, sessions);
      const oldPrimary = primaryId, oldSecondary = secondaryId, oldTertiary = tertiaryId;
      const oldFocused = focusedPaneId, oldMaximized = maximizedPaneId;
      primaryId = resolve(oldPrimary);
      secondaryId = resolve(oldSecondary);
      tertiaryId = resolve(oldTertiary);
      focusedPaneId = resolve(oldFocused);
      maximizedPaneId = resolve(oldMaximized);
      restoredPaneReferences = {};
    }
    if (projectFilter !== "all" && !workspaceProjects.some((project) => project.value === projectFilter)) projectFilter = "all";
    const ids = new Set(projectSessions.map((session) => session.id));
    if (!primaryId || !ids.has(primaryId)) {
      primaryId = projectSessions[0]?.id ?? null;
    }
    if (secondaryId && (!ids.has(secondaryId) || secondaryId === primaryId)) {
      secondaryId = null;
    }
    if (tertiaryId && (!ids.has(tertiaryId) || tertiaryId === primaryId || tertiaryId === secondaryId)) {
      tertiaryId = null;
    }
    if (!secondaryId && tertiaryId) {
      secondaryId = tertiaryId;
      tertiaryId = null;
    }
    if (!focusedPaneId || ![primaryId, secondaryId, tertiaryId].includes(focusedPaneId)) {
      focusedPaneId = primaryId;
    }
    if (maximizedPaneId && ![primaryId, secondaryId, tertiaryId].includes(maximizedPaneId)) {
      maximizedPaneId = null;
    }
  }

  onMount(() => {
    let disposed = false;
    let stop: (() => void) | undefined;
    void desktopWorkflowBackend.onRunChanged(acceptWorkflowRun)
      .then((unlisten) => { if (disposed) unlisten(); else stop = unlisten; })
      .catch(() => undefined);
    let stopRelay: (() => void) | undefined;
    void listen<{
      enabled: boolean;
      connected: boolean;
      relayUrl?: string | null;
      room?: string | null;
      error?: string | null;
    }>("lume://mobile-relay-status", ({ payload }) => {
      if (disposed || !mobileStatus) return;
      mobileStatus = {
        ...mobileStatus,
        relayEnabled: payload.enabled,
        relayConnected: payload.connected,
        relayUrl: payload.relayUrl ?? null,
        relayRoom: payload.room ?? null,
        relayError: payload.error ?? null,
      };
    }).then((unlisten) => { if (disposed) unlisten(); else stopRelay = unlisten; })
      .catch(() => undefined);
    return () => { disposed = true; stop?.(); stopRelay?.(); };
  });

  onMount(() => {
    let disposed = false;
    let stop: (() => void) | undefined;
    void startAppUpdatesPeer().then((unsubscribe) => {
      if (disposed) unsubscribe(); else stop = unsubscribe;
    }).catch((reason) => { if (!disposed) settingsError = String(reason).replace(/^Error:\s*/, ""); });
    return () => { disposed = true; stop?.(); };
  });

  onMount(() => {
    // A board that overwhelmed the window must not open again on its own after a forced restart: it is only
    // restored when the window was closed normally while it was open.
    try {
      const cleanExit = localStorage.getItem("lume:workflow-board:clean-exit") !== "false";
      if (localStorage.getItem("lume:workflow-board:open") === "true" && cleanExit) showWorkflowBoard(true);
      localStorage.setItem("lume:workflow-board:clean-exit", "false");
      window.addEventListener("pagehide", () => { try { localStorage.setItem("lume:workflow-board:clean-exit", "true"); } catch { /* ignore */ } });
    }
    catch { /* Start with chats when storage is unavailable. */ }
    const narrowSidebar = window.matchMedia("(max-width: 800px)");
    const syncSidebarWidth = (event: MediaQueryListEvent | MediaQueryList) => {
      sidebarCollapsed = event.matches;
    };
    syncSidebarWidth(narrowSidebar);
    narrowSidebar.addEventListener("change", syncSidebarWidth);
    restoreWorkspaceLayout();
    try { streamMessages = localStorage.getItem(workspaceStreamMessagesKey) !== "false"; }
    catch { /* Use the default when local storage is unavailable. */ }
    try { showResponseTime = localStorage.getItem(workspaceResponseTimeKey) === "true"; }
    catch { /* Use the default when local storage is unavailable. */ }
    try { workspaceBackgroundImage = localStorage.getItem(workspaceBackgroundImageKey) ?? ""; workspaceBackgroundImageShown = localStorage.getItem(workspaceBackgroundImageHiddenKey) !== "true"; }
    catch { /* Keep the theme background when local storage is unavailable. */ }
    try { agentMessageSurface = localStorage.getItem(agentMessageSurfaceKey) !== "false"; }
    catch { /* Agent messages keep their surface by default. */ }
    try {
      const savedOpacity = Number(localStorage.getItem(workspaceBackgroundImageOpacityKey) ?? "100");
      workspaceBackgroundImageOpacity = Number.isFinite(savedOpacity) ? Math.max(0, Math.min(100, savedOpacity)) : 100;
    } catch { /* Keep the default image opacity when local storage is unavailable. */ }
    try {
      const saved = JSON.parse(localStorage.getItem(workspaceBackgroundImageOffsetKey) || "null");
      if (saved && Number.isFinite(saved.x) && Number.isFinite(saved.y)) {
        workspaceBackgroundImageOffset = { x: Math.max(0, Math.min(100, saved.x)), y: Math.max(0, Math.min(100, saved.y)) };
      }
    } catch { /* Keep the image centered when local storage is unavailable. */ }
    const colorScheme = window.matchMedia("(prefers-color-scheme: dark)");
    const syncSystemTheme = (event: MediaQueryListEvent | MediaQueryList) => {
      systemDark = event.matches;
    };
    const handleWorkspaceKeydown = (event: KeyboardEvent) => {
      // The tour owns the keyboard while it is open.
      if (activeTour) return;
      if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "k") {
        event.preventDefault();
        event.stopPropagation();
        if (paletteOpen) paletteOpen = false;
        else openPalette();
        return;
      }
      if (paletteOpen) {
        if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          paletteOpen = false;
        }
        return;
      }
      if (boardOpen && !settingsOpen && !launcherOpen && !sessionContextMenu && !headerControl && !searchOpen) return;
      if (event.key === "Escape" && (settingsOpen || launcherOpen || sessionContextMenu || headerControl || searchOpen)) {
        event.preventDefault();
        event.stopPropagation();
      }
      if (event.key === "Escape" && sessionContextMenu) {
        sessionContextMenu = null;
        return;
      }
      if (event.key === "Escape" && workflowMenu) {
        event.preventDefault();
        workflowMenu = null;
        return;
      }
      if (event.key === "Escape" && headerControl) {
        headerControl = null;
        return;
      }
      if (event.key === "Escape" && searchOpen) {
        closeAgentSearch();
        return;
      }
      if (event.key === "Escape" && launcherOpen) {
        launcherOpen = false;
        return;
      }
      if (event.key === "Escape" && reviewOpen && !stageTakeover) {
        closeReview();
        return;
      }
      if (event.key === "Escape" && settingsOpen) {
        closeSettings();
        return;
      }
      if (stageTakeover) return;
      if (event.key === "Escape" && maximizedPaneId) {
        maximizedPaneId = null;
        persistWorkspaceLayout();
        return;
      }
      const target = event.target;
      const active = document.activeElement;
      if (
        target instanceof HTMLInputElement
        || target instanceof HTMLTextAreaElement
        || target instanceof HTMLSelectElement
        || (target instanceof HTMLElement && target.isContentEditable)
        || (target instanceof Node && target.parentElement?.isContentEditable)
        || (active instanceof HTMLElement && active.isContentEditable)
      ) return;
      if (event.key === "/" && !event.altKey && !event.ctrlKey && !event.metaKey) {
        event.preventDefault();
        void openAgentSearch();
        return;
      }
      if (!event.altKey || !/^Digit[1-3]$/.test(event.code)) return;
      const sessionId = [primaryId, secondaryId, tertiaryId][Number(event.code.at(-1)) - 1];
      if (!sessionId) return;
      event.preventDefault();
      focusedPaneId = sessionId;
      void tick().then(() => document.querySelector<HTMLElement>(`[data-workspace-pane="${CSS.escape(sessionId)}"]`)?.focus());
      persistWorkspaceLayout();
    };
    syncSystemTheme(colorScheme);
    colorScheme.addEventListener("change", syncSystemTheme);
    window.addEventListener("keydown", handleWorkspaceKeydown);
    const closeLauncher = (event: PointerEvent) => {
      const target = event.target as Node;
      if (launcherOpen && launcherRoot && !launcherRoot.contains(target) && !launcherPopoverNode?.contains(target)) launcherOpen = false;
      if (sessionContextMenu && !(target instanceof Element && target.closest(".session-context-menu"))) sessionContextMenu = null;
      if (workflowMenu && !(target instanceof Element && target.closest(".workflow-row-menu, .workflow-row-more"))) workflowMenu = null;
    };
    document.addEventListener("pointerdown", closeLauncher);
    const paneDragHost = workbenchElement;
    paneDragHost?.addEventListener("pointerdown", beginPaneHeaderGesture);
    let disposed = false;
    let preferenceEventRevision = 0;
    let conflictEventRevision = 0;
    let refreshTimer: ReturnType<typeof setTimeout> | undefined;
    let refreshPromise: Promise<boolean> | undefined;
    let refreshAgain = false;
    const startup = new WorkspaceStartup();

    // A change to one chat refetches only that session; the whole snapshot (every session with its 60 activities)
    // is reloaded for anything else, and at least every few seconds so nothing the per-session path misses lingers.
    const FULL_REFRESH_INTERVAL_MS = 3_000;
    const changedSessionIds = new Set<string>();
    let fullRefreshWanted = false;
    let lastFullRefreshAt = 0;

    const refresh = (): Promise<boolean> => {
      fullRefreshWanted = true;
      return runRefresh();
    };

    function runRefresh(): Promise<boolean> {
      if (refreshPromise) {
        refreshAgain = true;
        return refreshPromise;
      }
      const ids = [...changedSessionIds];
      changedSessionIds.clear();
      const full = fullRefreshWanted || !ids.length || Date.now() - lastFullRefreshAt >= FULL_REFRESH_INTERVAL_MS;
      fullRefreshWanted = false;
      refreshPromise = (full ? fetchSnapshot() : fetchChangedSessions(ids)).finally(() => {
        refreshPromise = undefined;
        if (refreshAgain && !disposed) {
          refreshAgain = false;
          void runRefresh();
        }
      });
      return refreshPromise;
    }

    async function fetchChangedSessions(ids: string[]): Promise<boolean> {
      let fetched: (HubSession | null)[];
      try {
        fetched = await Promise.all(ids.map((id) => loadHubSession(id)));
      } catch {
        return fetchSnapshot();
      }
      if (disposed) return false;
      const byId = new Map(fetched.filter((item): item is HubSession => Boolean(item)).map((item) => [item.id, item]));
      const known = new Map(liveSessions.map((item) => [item.id, item]));
      // A session that left the list, or got its permanent thread ID, or the chat that is being opened: the full
      // snapshot handles those.
      if (pendingOpenedSession || byId.size !== ids.length || ids.some((id) => !known.has(id) || known.get(id)?.nativeSessionId !== byId.get(id)?.nativeSessionId)) {
        return fetchSnapshot();
      }
      liveSessions = liveSessions.map((item) => byId.get(item.id) ?? item);
      error = "";
      return true;
    }

    async function fetchSnapshot(): Promise<boolean> {
      lastFullRefreshAt = Date.now();
      try {
        const snapshot = await loadHubSnapshot();
        if (!disposed) {
          const hadOpenPane = hasOpenWorkspacePane(sessions, [primaryId, secondaryId, tertiaryId]);
          const previousPaneSessions = new Map(liveSessions.filter((item) => currentPaneIds().includes(item.id)).map((item) => [item.id, item.nativeSessionId]));
          liveSessions = snapshot.sessions;
          internalServices = snapshot.internalServices ?? [];
          if (!rateLimitRefreshRequested && sessions.some((session) => session.agent === "codex")) {
            rateLimitRefreshRequested = true;
            void refreshAgentRateLimits("codex").catch(() => undefined);
          }
          if (!antigravityRateLimitRefreshRequested && sessions.some((session) => session.agent === "antigravity")) {
            antigravityRateLimitRefreshRequested = true;
            void refreshAgentRateLimits("antigravity").catch(() => undefined);
          }
          error = "";
          reconcileSelection();
          if (pendingOpenedSession) {
            const pending = pendingOpenedSession;
            const opened = sessions.find((session) => session.agent === pending.agent && (
              pending.nativeId ? session.nativeSessionId === pending.nativeId && !pending.knownIds.has(session.id) : !pending.knownIds.has(session.id)
            ));
            if (opened) {
              projectFilter = "all";
              if (pending.replacePaneId && [primaryId, secondaryId, tertiaryId].includes(pending.replacePaneId)) {
                if (primaryId === pending.replacePaneId) primaryId = opened.id;
                else if (secondaryId === pending.replacePaneId) secondaryId = opened.id;
                else tertiaryId = opened.id;
                if (focusedPaneId === pending.replacePaneId) focusedPaneId = opened.id;
                if (maximizedPaneId === pending.replacePaneId) maximizedPaneId = opened.id;
                persistWorkspaceLayout();
              } else if (!hadOpenPane) {
                maximizedPaneId = null;
                selectSession(opened);
              }
              pendingOpenedSession = null;
            } else if (Date.now() - pending.startedAt > 30_000) {
              pendingOpenedSession = null;
            }
          }
          // A fresh chat can receive its permanent thread ID after it is already docked.
          // Refresh the saved identity without changing its pane or relying on its temporary ID.
          if (sessions.some((item) => currentPaneIds().includes(item.id) && previousPaneSessions.has(item.id) && item.nativeSessionId && item.nativeSessionId !== previousPaneSessions.get(item.id))) {
            persistWorkspaceLayout();
          }
        }
        return !disposed;
      } catch (reason) {
        if (!disposed) error = String(reason);
        return false;
      }
    }

    const queueRefresh = (event?: { payload?: { sessionId?: string | null } | null }) => {
      const sessionId = event?.payload?.sessionId;
      if (sessionId) changedSessionIds.add(sessionId);
      else fullRefreshWanted = true;
      if (refreshTimer) return;
      if (refreshPromise) {
        refreshAgain = true;
        return;
      }
      refreshTimer = setTimeout(() => {
        refreshTimer = undefined;
        void runRefresh();
      }, 160);
    };

    // The window opens as soon as the shell is mounted, with its loading state, instead of staying
    // hidden until the sessions have loaded. No animation frame is awaited: a hidden webview never runs one.
    void tick().then(() => { if (!disposed) void markWorkspaceFrontendReady().catch(() => undefined); });

    void startup.run(async () => {
      await Promise.all([
        startup.subscribe(() => watchShortcutRegistrationError((error) => {
          if (startup.active) shortcutRegistrationError = error;
        })),
        startup.subscribe(() => listen<ExternalWriterConflict[]>("lume://external-writer-conflicts-changed", ({ payload }) => {
          conflictEventRevision += 1;
          externalWriterConflicts = Object.fromEntries(payload.map((conflict) => [conflict.sessionId, conflict]));
        })),
        startup.subscribe(() => listen<{ sessionId?: string | null }>("lume://sessions-changed", queueRefresh)),
        startup.subscribe(() => listen<{ nodeId: string; computer: string }>("lume://remote-auth-required", ({ payload }) => { remoteAuthRevision += 1; announceRemoteAuth(payload); })),
        startup.subscribe(() => listen<{ nodeId: string }>("lume://remote-auth-resolved", ({ payload }) => {
          remoteAuthRevision += 1;
          remoteAuthBanners = remoteAuthBanners.filter((item) => item.id !== `remote-auth:${payload.nodeId}`);
        })),
        startup.subscribe(() => listen<PendingPairRequest>(PAIR_REQUEST_EVENT, ({ payload }) => {
          const item = pairRequestBanner(payload, language, Date.now(), () => {
            pairRequestBanners = pairRequestBanners.filter((banner) => banner.id !== `pair-request:${payload.requestId}`);
          });
          pairRequestBanners = [item, ...pairRequestBanners.filter((banner) => banner.id !== item.id)].slice(0, 3);
        })),
        startup.subscribe(() => listen<Preferences>("lume://preferences-changed", ({ payload }) => {
          preferenceEventRevision += 1;
          preferences = payload;
          language = payload.language;
        })),
        startup.subscribe(() => listen<{ taskId: string; taskName: string; status: string; summary: string; sessionId?: string | null; occurredAt: number }>("lume://scheduled-task-triggered", ({ payload }) => {
          const id = `automation:${payload.taskId}:${payload.occurredAt}`;
          const tone = payload.status === "failed" ? ("error" as const) : ("success" as const);
          const message = `${payload.taskName}: ${payload.summary}`;
          automationBanners = [{
            id,
            message,
            tone,
            duration: 8_000,
            onDismiss: () => { automationBanners = automationBanners.filter((item) => item.id !== id); },
          }, ...automationBanners.filter((item) => item.id !== id)].slice(0, 3);
        })),
      ]);
      if (!startup.active) return;
      const remoteAuthRevisionAtRequest = remoteAuthRevision;
      void listRemoteAuthRequired()
        .then((required) => { if (startup.active && remoteAuthRevision === remoteAuthRevisionAtRequest) required.forEach(announceRemoteAuth); })
        .catch(() => undefined);
      const conflictRevisionAtRequest = conflictEventRevision;
      void listExternalWriterConflicts()
        .then((conflicts) => {
          if (startup.active && conflictEventRevision === conflictRevisionAtRequest) {
            externalWriterConflicts = Object.fromEntries(conflicts.map((conflict) => [conflict.sessionId, conflict]));
          }
        })
        .catch(() => {
          // Older app processes may not expose the conflict query yet; live events still work.
        });
      const preferenceRevisionAtRequest = preferenceEventRevision;
      const preferencesRequest = loadPreferences().then((loadedPreferences) => {
        if (startup.active && preferenceEventRevision === preferenceRevisionAtRequest) {
          preferences = loadedPreferences;
          language = loadedPreferences.language;
          const legacyCompaction = !isContextCompactionCustomized(normalizeContextCompaction(loadedPreferences.contextCompaction))
            ? readLegacyContextCompaction(typeof localStorage !== "undefined" ? localStorage : null)
            : null;
          if (legacyCompaction) {
            void updateContextCompaction(normalizeContextCompaction({ ...loadedPreferences.contextCompaction, ...legacyCompaction }));
          }
        }
        return loadedPreferences;
      });
      const [, loadedSessions] = await Promise.all([preferencesRequest, refresh()]);
      if (!startup.active) return;
      if (!loadedSessions) throw new Error(error || tr("Could not load your sessions", "Não foi possível carregar suas sessões"));
    }, {
      onLoaded: () => { loading = false; },
      onError: (reason) => { error = reason; },
      ready: async () => { await tick(); await markWorkspaceFrontendReady(); },
      failed: reportWorkspaceFrontendFailure,
      timeoutMessage: tr("Workspace loading timed out. Try opening it again.", "O Workspace demorou demais para carregar. Tente abri-lo novamente."),
    });

    return () => {
      disposed = true;
      startup.dispose();
      if (refreshTimer) clearTimeout(refreshTimer);
      window.clearTimeout(boardTourTimer);
      narrowSidebar.removeEventListener("change", syncSidebarWidth);
      colorScheme.removeEventListener("change", syncSystemTheme);
      window.removeEventListener("keydown", handleWorkspaceKeydown);
      document.removeEventListener("pointerdown", closeLauncher);
      paneDragHost?.removeEventListener("pointerdown", beginPaneHeaderGesture);
      finishPaneHeaderGesture();
      finishSidebarSessionDrag();
    };
  });
</script>

<!-- The background and its layers: behind the chats only, or behind the whole window when the panels let it through. -->
{#snippet scenery()}
  {#if backdropPaint}<div class="workspace-backdrop" style:background={backdropPaint} aria-hidden="true"></div>{/if}
  {#if backdropLayers.glow}<div class="workspace-backdrop" style:background={backdropLayers.glow} aria-hidden="true"></div>{/if}
  {#if backdropLayers.vignette}<div class="workspace-backdrop over" style:background={backdropLayers.vignette} aria-hidden="true"></div>{/if}
  {#if backdropLayers.grain}<div class="workspace-backdrop over grain" style:background-image={backdropLayers.grain} style:opacity={backdropLayers.grainOpacity} aria-hidden="true"></div>{/if}
  {#if liveWallpaper}
    <div class="workspace-wallpaper">
      <LiveWallpaper settings={liveWallpaper} mascot={normalizeMascot(preferences.mascot)} backdrop={backdropColors(backdrop, canvas.color, backdropAccent)}
        look={`${darkMode} ${appearance.theme} ${appearance.accentCss ?? ""} ${appearance.baseCss}`} agents={workingAgents} asking={agentAsking} paused={panelStyle === "solid" && (stageTakeover || (reviewWide && reviewOpen))}
        reading={() => document.querySelectorAll("[data-reading-area]")} beside={() => document.querySelector(".sidebar")} />
    </div>
  {:else if backgroundImage}
    <div
      class="workspace-wallpaper"
      style:background-image={`url("${backgroundImage}")`}
      style:opacity={`${workspaceBackgroundImageOpacity / 100}`}
      style:background-position={`${workspaceBackgroundImageOffset.x}% ${workspaceBackgroundImageOffset.y}%`}
      aria-hidden="true"
    ></div>
  {/if}
{/snippet}

<main
  class:dark={darkMode}
  class:sidebar-collapsed={sidebarCollapsed}
  class:sidebar-text-hidden={sidebarTextHidden}
  class:searching={searchOpen}
  class:selecting={headerControl !== null}
  class="workspace terminal-window"
  class:agent-message-surface={!liveWallpaper && Boolean(backgroundImage) && agentMessageSurface}
  data-appearance={appearance.theme}
  style={appearance.baseCss}
  style:--lume-accent={appearance.accentCss}
  style:--lume-accent-strong={appearance.accentStrongCss}
  style:--workspace-background-color={workspaceCanvasColor}
  style:--workspace-background-opacity={`${workspaceCanvasOpacity}%`}
  style:--panel-fill={`${normalizePanelOpacity(preferences.panelOpacity)}%`}
  data-panels={panelStyle}
  data-scenic={scenic ? "" : undefined}
  style:background={stageTakeover && panelStyle === "solid" ? "var(--workspace-bg)" : `${backdropPaint || "linear-gradient(var(--workspace-chat-background), var(--workspace-chat-background))"}, var(--workspace-bg)`}
>
  {#if panelStyle !== "solid"}<div class="workspace-scenery">{@render scenery()}</div>{/if}
  {#if renameTakeoverSession}
    <CodexTakeoverDialog session={renameTakeoverSession} language={preferences.language} onClose={() => (renameTakeoverSession = null)} onTaken={() => { renameTakeoverSession = null; sessionContextMenu = null; void refreshSessionsAfterContextAction(); }} />
  {/if}
  <SystemBannerStack items={systemBanners} language={preferences.language} dismissLabel={tr("Dismiss", "Fechar")} />
  {#each workspaceResizeEdges as direction}
    <button
      class="window-resize-edge edge-{direction.toLocaleLowerCase()}"
      type="button"
      tabindex="-1"
      data-no-press
      aria-label={tr(`Resize ${direction}`, `Redimensionar ${direction}`)}
      onpointerdown={(event) => beginWorkspaceResize(event, direction)}
    ></button>
  {/each}
  <aside class="sidebar" bind:this={sidebarElement}>
    <header class="brand-header" role="group" aria-label={tr("Workspace controls", "Controles do Workspace")} onpointerdown={beginWorkspaceDrag}>
      <div class="brand-top">
        <span class="brand-mark"><BrandIcon name="lume" size={25} /></span>
        <span class="brand-copy"><strong>Lume</strong><small>Workspace</small></span>
        <ConnectionBadges language={preferences.language} />
        <button class="sidebar-toggle" type="button" aria-label={sidebarCollapsed ? tr("Expand sidebar", "Expandir barra lateral") : tr("Collapse sidebar", "Recolher barra lateral")} title={sidebarCollapsed ? tr("Expand sidebar", "Expandir barra lateral") : tr("Collapse sidebar", "Recolher barra lateral")} onclick={() => void toggleSidebar()}><WorkspaceSidebarToggleIcon collapsed={sidebarCollapsed} /></button>
      </div>
    <div class:expanded={headerControl !== null} class="header-selectors">
        <button class:active={extensionsOpen} class="inspector-button" data-tour="extensions" type="button" title={tr("Extensions", "Extensões")} aria-label={tr("Extensions", "Extensões")} aria-pressed={extensionsOpen} onclick={() => showExtensions(!extensionsOpen)}><WorkspaceHeaderIcon name="extensions" size={22} /></button>
        <button class:active={inspectorOpen && !stageTakeover} class="inspector-button" data-tour="inspector" type="button" title={tr("Toggle inspector", "Alternar inspector")} aria-label={tr("Toggle inspector", "Alternar inspector")} aria-pressed={inspectorOpen && !stageTakeover} onclick={() => { if (stageTakeover) { showWorkflowBoard(false); showExtensions(false); showNotes(false); showAutomations(false); if (!inspectorOpen) toggleInspector(); } else toggleInspector(); }}><WorkspaceHeaderIcon name="inspector" size={23} /></button>
        <button class:active={boardOpen} class="inspector-button" data-tour="board" type="button" title={tr("Workflow board", "Board de workflow")} aria-label={tr("Workflow board", "Board de workflow")} aria-pressed={boardOpen} onclick={() => showWorkflowBoard(!boardOpen)}><WorkspaceHeaderIcon name="workflow" size={22} /></button>
        <button class:active={notesOpen} class="inspector-button" data-tour="notes" type="button" title={tr("Notes", "Notas")} aria-label={tr("Notes", "Notas")} aria-pressed={notesOpen} onclick={() => showNotes(!notesOpen)}><WorkspaceHeaderIcon name="notes" size={22} /></button>
        <button class:active={automationsOpen} class="inspector-button" data-tour="automations" type="button" title={tr("Automations (Scheduled tasks)", "Automações (Tarefas agendadas)")} aria-label={tr("Automations", "Automações")} aria-pressed={automationsOpen} onclick={() => showAutomations(!automationsOpen)}><WorkspaceHeaderIcon name="automations" size={22} /></button>
      {#if headerControl === null}
      <div class="header-utilities">
        <button class:active={settingsOpen} class="settings-button" data-tour="settings" type="button" title={tr("Workspace settings", "Ajustes do Workspace")} aria-label={tr("Workspace settings", "Ajustes do Workspace")} aria-expanded={settingsOpen} onclick={() => settingsOpen ? closeSettings() : void openSettings()}><WorkspaceHeaderIcon name="settings" size={22} /></button>
        <button class="compact-mode" type="button" title={tr("Return to Orb", "Voltar ao Orb")} aria-label={tr("Return to Orb", "Voltar ao Orb")} onclick={() => void returnToOrb()}><WorkspaceHeaderIcon name="orb" size={22} /></button>
      </div>
      {/if}
    </div>
    </header>

    <div class:searching={searchOpen} class="session-heading">
      <button class="search-toggle" class:active={searchOpen} type="button" aria-label={tr("Search agents", "Buscar agentes")} title={tr("Search agents · /", "Buscar agentes · /")} onclick={() => (searchOpen ? closeAgentSearch() : void openAgentSearch())}><LumeIcon name="search" size={16} /></button>
      <div class="heading-fold" inert={searchOpen}>
        <strong>{tr("Agents", "Agentes")}</strong>
      </div>
      {#if searchOpen}
        <div class="search-inline" in:fly={{ x: -8, duration: motionDuration(200), easing: cubicOut }}>
          <input bind:this={searchInput} bind:value={query} placeholder={tr("Search agents", "Buscar agentes")} aria-label={tr("Search agents", "Buscar agentes")} />
          <button type="button" aria-label={tr("Close agent search", "Fechar busca de agentes")} onclick={closeAgentSearch}><LumeIcon name="close" size={14} /></button>
        </div>
      {/if}
      <div class="heading-actions" inert={searchOpen}>
      {#if !sidebarCollapsed}<button class="palette-trigger" type="button" aria-label={tr("Command palette (Ctrl+K)", "Paleta de comandos (Ctrl+K)")} title={tr("Global search & commands · Ctrl+K", "Busca global e comandos · Ctrl+K")} onclick={openPalette}><kbd>Ctrl+K</kbd></button>{/if}
      {#if !sidebarCollapsed}<button class="heading-icon" type="button" aria-label={tr("New group", "Novo grupo")} title={tr("New group", "Novo grupo")} onclick={createSidebarGroup}><LumeIcon name="folder-plus" size={18} /></button>{/if}
      <button class="heading-icon refresh-agents" class:spinning={reloadingAgents} type="button" disabled={reloadingAgents} aria-label={tr("Reload agents", "Recarregar agentes")} title={tr("Reload agents", "Recarregar agentes")} onclick={() => void reloadAgents()}><LumeIcon name="refresh" size={15} /></button>
      <div class="session-launcher" data-tour="new-chat" bind:this={launcherRoot}>
        <button class:active={launcherOpen} type="button" aria-label={launcherOpen ? tr("Close session launcher", "Fechar iniciador de sessões") : tr("New or resume chat", "Novo chat ou retomar")} title={launcherOpen ? tr("Close session launcher", "Fechar iniciador de sessões") : tr("New or resume chat", "Novo chat ou retomar")} aria-controls="workspace-session-launcher" aria-expanded={launcherOpen} onclick={() => void toggleLauncher()}><LumeIcon name="plus" size={16} /></button>
        {#if launcherOpen}
          <div id="workspace-session-launcher" class="session-launcher-popover" use:floatLauncher transition:sessionLauncherTransition={{ duration: 190, radius: 12 }} role="group" aria-label={tr("Open session", "Abrir sessão")}>
            <strong>{tr("Open session", "Abrir sessão")}</strong>
            {#each integrations.filter((item) => item.installed && item.canLaunch) as integration (integration.kind)}
              <div class="launcher-agent">
                <div class="launcher-agent-row">
                  <BrandIcon name={integration.kind} size={17} />
                  <span>{integration.label}</span>
                  <button class:loading={launching === integration.kind && launchingSessionId === null} type="button" disabled={launching !== null} onclick={() => void startSession(integration.kind)} aria-busy={launching === integration.kind && launchingSessionId === null}>
                    <span class="launcher-button-content">
                      {#if launching === integration.kind && launchingSessionId === null}<span class="launcher-spinner" aria-hidden="true"></span>{/if}
                      <span>{#if launching === integration.kind && launchingSessionId === null}{launchingPhase === "choosing" ? tr("Choose…", "Escolher…") : tr("Opening…", "Abrindo…")}{:else}{tr("New", "Novo")}{/if}</span>
                    </span>
                  </button>
                  {#if integration.kind !== "gemini"}
                    <button type="button" class:active={resumeAgent === integration.kind} class:loading={loadingResumeAgent === integration.kind} disabled={launching !== null || loadingResumeAgent !== null} onclick={() => void toggleResumeSessions(integration.kind)} aria-busy={loadingResumeAgent === integration.kind}>
                      <span class="launcher-button-content">
                        {#if loadingResumeAgent === integration.kind}<span class="launcher-spinner" aria-hidden="true"></span>{/if}
                        <span>{loadingResumeAgent === integration.kind ? tr("Loading…", "Buscando…") : tr("Resume", "Retomar")}</span>
                      </span>
                    </button>
                  {/if}
                </div>
                {#if resumeAgent === integration.kind}
                  <div class="launcher-resume-list" transition:slide={{ duration: 155, easing: cubicOut }}>
                    {#if loadingResumeAgent === integration.kind}
                      <div class="launcher-resume-skel" role="status" aria-live="polite" aria-busy="true" aria-label={tr("Finding recent sessions…", "Buscando sessões recentes…")} transition:fade={{ duration: 120 }}>
                        {#each [0, 1, 2] as idx (idx)}
                          <div class="launcher-resume-skel-row" style={`--skel-delay: ${idx * 60}ms`}>
                            <span class="lume-skel" style={`width: ${76 - idx * 12}%; height: 10px;`}></span>
                            <span class="lume-skel" style={`width: ${44 + idx * 9}%; height: 8px;`}></span>
                          </div>
                        {/each}
                      </div>
                    {:else if resumableSessions.length > 0}
                      {#each resumableSessions as stored (stored.id)}
                        <button class:loading={launchingSessionId === stored.id} type="button" disabled={launching !== null} title={stored.workingDirectory} onclick={() => void resumeStoredSession(stored)} aria-busy={launchingSessionId === stored.id}>
                          <span class="launcher-session-copy">
                            <strong>{stored.name}</strong>
                            <small>{launchingSessionId === stored.id ? tr("Opening session…", "Abrindo sessão…") : stored.project}</small>
                          </span>
                          {#if launchingSessionId === stored.id}<span class="launcher-spinner" aria-hidden="true"></span>{/if}
                        </button>
                      {/each}
                    {:else}
                      <p>{tr("No saved chats found.", "Nenhum chat salvo encontrado.")}</p>
                    {/if}
                  </div>
                {/if}
              </div>
            {:else}
              <p>{tr("No compatible CLI was found.", "Nenhuma CLI compatível foi encontrada.")}</p>
            {/each}
          </div>
        {/if}
      </div>
      </div>
    </div>

    <div class="session-tools">
    <div class="session-filters" role="tablist" aria-label={tr("Show in the sidebar", "Mostrar na barra lateral")}>
      {#each [["all", "All", "Todos"], ["workflows", "Workflows", "Workflows"], ["groups", "Flows + groups", "Fluxos + grupos"]] as [tab, english, portuguese] (tab)}
        <button class:active={sidebarTab === tab} type="button" role="tab" aria-selected={sidebarTab === tab} data-sidebar-tab={tab} onclick={() => chooseSidebarTab(tab as SidebarTab)}>{tr(english, portuguese)}</button>
      {/each}
    </div>
    </div>

    <nav class:releasing={sidebarReleaseIntent} class="session-list" data-tour="agents" aria-label={tr("Agent sessions", "Sessões de agentes")} ondragover={trackSidebarRelease} ondrop={dropSidebarRelease}>
      {#if loading}
        {#each [0, 1, 2, 3, 4] as idx (idx)}
          <div class="session-skeleton" style={`--skel-delay: ${idx * 55}ms`} aria-hidden="true">
            <span class="lume-skel session-skeleton-avatar"></span>
            <span class="session-skeleton-copy">
              <span class="lume-skel" style={`width: ${78 - (idx % 3) * 14}%; height: 11px;`}></span>
              <span class="lume-skel" style={`width: ${52 + (idx % 2) * 18}%; height: 9px;`}></span>
              <span class="lume-skel lume-skel-pill" style="width: 64px; height: 8px;"></span>
            </span>
          </div>
        {/each}
      {:else if sidebarLayout.rows.length}
        {#each sidebarLayout.rows as row (row.key)}
          {#if row.kind === "header"}
            <div class:drop-target={groupDropTarget === (row.group?.id ?? "none")} class:collapsed={row.group?.collapsed} class:dragging-section={draggingSectionId === (row.group?.id ?? "none")} class:reorder-before={reorderTarget?.id === (row.group?.id ?? "none") && !reorderTarget.after} class:reorder-after={reorderTarget?.id === (row.group?.id ?? "none") && reorderTarget.after} class="group-heading" role="group" aria-label={row.group?.name ?? tr("No group", "Sem grupo")}
              draggable={renamingGroupId === null}
              ondragstart={(event) => beginSectionDrag(event, row.group?.id ?? "none")} ondragend={endSectionDrag}
              ondragenter={(event) => dragOverGroup(event, row.group?.id ?? "none")} ondragover={(event) => dragOverGroup(event, row.group?.id ?? "none")} ondragleave={() => { groupDropTarget = null; reorderTarget = null; }} ondrop={(event) => dropOnGroup(event, row.group?.id ?? null)}>
              {#if row.group}
                {#if renamingGroupId === row.group.id}
                  <form class="group-rename" onsubmit={(event) => { event.preventDefault(); commitGroupRename(); }}>
                    <input use:focusOnMount bind:value={groupNameDraft} maxlength="40" aria-label={tr("Group name", "Nome do grupo")} onblur={commitGroupRename} onkeydown={(event) => { if (event.key === "Escape") { event.stopPropagation(); renamingGroupId = null; } }} />
                  </form>
                {:else}
                  <button class="group-toggle" type="button" aria-expanded={!row.group.collapsed} onclick={() => toggleSidebarGroup(row.group!.id)}>
                    <span class="group-chevron"><LumeIcon name="chevron-down" size={12} /></span><LumeIcon name="folder" size={13} /><strong>{row.group.name}</strong>
                  </button>
                  <span class="group-actions">
                    <button type="button" title={tr("Rename group", "Renomear grupo")} aria-label={tr("Rename group", "Renomear grupo")} onclick={() => { renamingGroupId = row.group!.id; groupNameDraft = row.group!.name; }}><LumeIcon name="rename" size={12} /></button>
                    <button class:confirm={confirmingGroupId === row.group.id} type="button" title={confirmingGroupId === row.group.id ? tr("Click again: agents stay, only the group goes", "Clique de novo: os agentes ficam, só o grupo some") : tr("Delete group", "Excluir grupo")} aria-label={tr("Delete group", "Excluir grupo")} onclick={() => requestDeleteGroup(row.group!.id)}><LumeIcon name="trash" size={12} /></button>
                  </span>
                  <small class="group-count">{row.count}</small>
                {/if}
              {:else}
                <span class="group-label">{tr("No group", "Sem grupo")}</span><small>{row.count}</small>
              {/if}
            </div>
          {:else if row.kind === "workflow"}
          {@const workflow = row.workflow}
          {@const opened = row.members.some(Boolean) && row.members.filter(Boolean).slice(0, 3).every((session) => currentPaneIds().includes(session!.id))}
          <div class:expanded={row.expanded} class:opened class="workflow-row" role="group" aria-label={workflow.name} data-sidebar-workflow={workflow.id} title={sidebarCollapsed ? `${workflow.name} · ${workflow.subtitle}` : undefined} oncontextmenu={(event) => { event.preventDefault(); openWorkflowMenu(workflow.id, event.clientX, event.clientY); }} transition:slide={{ duration: motionDuration(190), easing: cubicOut }}>
            <button class="workflow-row-select" type="button" aria-label={`${workflow.name} · ${workflow.subtitle} · ${tr("Open its chats side by side", "Abrir seus chats lado a lado")}`} onclick={() => openWorkflowChats(workflow)}>
              <span class="workflow-avatars" class:more={workflow.members.length > 3} aria-hidden="true">
                {#each workflow.members.slice(0, 3) as member, position (member.stepId)}
                  {@const session = row.members[position]}
                  <span class="workflow-avatar" style:--stack={position}><ThreadAvatar seed={session?.nativeSessionId || member.nativeId} label={session ? sessionName(session) : member.roleLabel} size={26} /></span>
                {/each}
                {#if workflow.members.length > 3}<span class="workflow-avatar workflow-avatar-more" style:--stack={3}>+{workflow.members.length - 3}</span>{/if}
                <i class="workflow-row-dot tone-{workflow.tone}"></i>
              </span>
              <span class="session-copy">
                <span class="session-title-row"><strong>{workflow.name}</strong></span>
                <em class="workflow-row-state tone-{workflow.tone}"><i></i>{workflow.subtitle}</em>
              </span>
            </button>
            {#if !sidebarCollapsed}
              <span class="workflow-row-actions">
                <button class="workflow-row-more" type="button" aria-haspopup="menu" aria-expanded={workflowMenu?.id === workflow.id} title={tr("Workflow actions", "Ações do workflow")} aria-label={tr(`Actions for ${workflow.name}`, `Ações para ${workflow.name}`)} onclick={(event) => { const rect = event.currentTarget.getBoundingClientRect(); openWorkflowMenu(workflow.id, rect.left, rect.bottom + 4); }}><LumeIcon name="menu" size={14} /></button>
                <button class="workflow-row-toggle" type="button" disabled={row.forced} aria-expanded={row.expanded} title={row.expanded ? tr("Hide its chats", "Ocultar seus chats") : tr("Show its chats", "Mostrar seus chats")} aria-label={row.expanded ? tr(`Hide the chats of ${workflow.name}`, `Ocultar os chats de ${workflow.name}`) : tr(`Show the chats of ${workflow.name}`, `Mostrar os chats de ${workflow.name}`)} onclick={() => toggleWorkflowRow(workflow.id)}><LumeIcon name="chevron-down" size={12} /></button>
              </span>
            {/if}
          </div>
          {:else}
          {@const session = row.session}
          {@const index = row.index}
          {@const nested = row.nested}
          {@const childAgents = subagentsBySession.get(session.id) ?? []}
          {@const childSessions = childSessionsBySession.get(session.id) ?? []}
          {@const childCount = childAgents.length + childSessions.length}
          {@const waitingForChildren = parentWaitingForSubagents(session, childAgents)}
          {@const selected = currentPaneIds().includes(session.id)}
          {@const workflowSteps = workflowStepsFor(session)}
          {@const workflowStep = (nested && workflowSteps.find((step) => step.workflowId === nested.workflowId)) || workflowSteps[0]}
          <div class:focused={session.id === focusedPaneId} class:secondary-selected={selected && session.id !== focusedPaneId} class:connected={selected} class:connected-above={selected && index > 0 && currentPaneIds().includes(sidebarLayout.visible[index - 1].id)} class:connected-below={selected && index < sidebarLayout.visible.length - 1 && currentPaneIds().includes(sidebarLayout.visible[index + 1].id)} class:nested={Boolean(nested)} class="session-tree-item" data-workflow-member={nested?.workflowId} transition:slide={{ duration: motionDuration(190), easing: cubicOut }}>
          <div
            class:dragging={draggingSessionId === session.id}
            class="session-row"
            role="group"
            aria-label={sessionName(session)}
            title={sidebarCollapsed ? sessionName(session) : undefined}
            draggable={true}
            ondragstart={(event) => beginSidebarSessionDrag(event, session.id)}
            ondragend={finishSidebarSessionDrag}
            oncontextmenu={(event) => { event.preventDefault(); openSessionContextMenu(session, event.clientX, event.clientY); }}
          >
            <button class="session-select" type="button" aria-label={`${sessionName(session)} · ${waitingForChildren ? tr("Waiting for subagents", "Aguardando subagentes") : statusLabel(session)}${workflowStep ? " · " + workflowStepLabel(workflowStep) + (workflowSteps.length > 1 ? " · " + tr(`+${workflowSteps.length - 1} more workflows`, `+${workflowSteps.length - 1} outros workflows`) : "") : ""}`} aria-current={session.id === focusedPaneId ? "page" : undefined} aria-expanded={childCount ? expandedSubagentSessions.has(session.id) : undefined} aria-controls={childCount ? `workspace-subagents-${session.id}` : undefined} onclick={() => activateSidebarSession(session, childCount > 0)} onkeydown={(event) => { if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) { event.preventDefault(); const rect = event.currentTarget.getBoundingClientRect(); openSessionContextMenu(session, rect.left + rect.width / 2, rect.bottom); } }}>
              <span class="session-icon"><ThreadAvatar seed={session.nativeSessionId || session.sessionName || session.id} label={sessionName(session)} size={34} /><i class="session-status-dot status-{waitingForChildren ? 'subagents' : session.status}" aria-hidden="true"></i>{#if workflowStep}<i class="session-workflow-dot tone-{presenceTone(workflowStep)}" aria-hidden="true"></i>{/if}</span>
              <span class="session-copy">
                <span class="session-title-row">
                  <strong>{sessionName(session)}</strong>
                  {#if session.remote}<RemoteComputerBadge computer={session.remote.computer} />{/if}
                  {#if session.controlOrigin === "external"}
                    <span class="source-label"><BrandIcon name={sourceIcon(session)} size={session.source === "web" ? 11 : 9} />{sourceLabel(session)}</span>
                  {/if}
                  {#if workflowStep}
                    <!-- The workflow row above carries the run; a member only names the role it plays. -->
                    <span class="workflow-role-mark role-{workflowStep.role}" title={workflowChipTitle(workflowSteps)}><WorkflowRoleIcon role={workflowStep.role} /></span>
                  {/if}
                </span>
                <small class="session-meta"><BrandIcon name={session.agent} size={10} /><span>{sessionMeta(session)}</span>{#if session.forkedFrom}<span class="session-fork" title={tr(`Forked from conversation ${session.forkedFrom.slice(0, 8)}`, `Fork da conversa ${session.forkedFrom.slice(0, 8)}`)} aria-label={tr("Fork", "Fork")}><LumeIcon name="fork" size={10} /></span>{/if}</small>
                <em class="status-{waitingForChildren ? 'subagents' : session.status}"><i></i>{waitingForChildren ? tr("Waiting for subagents", "Aguardando subagentes") : statusLabel(session)}</em>
              </span>
            {#if childCount}
              <span class:open={expandedSubagentSessions.has(session.id)} class="subagent-toggle" aria-hidden="true">
                <span>{childCount}</span><LumeIcon name="chevron-down" size={12} />
              </span>
            {/if}
            </button>
            <span class="session-environment-marker"><SessionEnvironmentMenu sessionId={session.id} {language} variant="sidebar" compact={sidebarCollapsed} shells={sessionShells(session)} /></span>
          </div>
          {#if childCount}
            <div id={`workspace-subagents-${session.id}`} class:open={expandedSubagentSessions.has(session.id)} class="subagent-list-shell" aria-hidden={!expandedSubagentSessions.has(session.id)}>
            <div class="subagent-list" role="list" style:--rows={childCount} aria-label={tr(`Agents started by ${sessionName(session)}`, `Agentes iniciados por ${sessionName(session)}`)}>
              <div class="subagent-track">
              {#each childAgents as child (child.id)}
                <div class="subagent-row" role="listitem">
                  <span class="subagent-branch" aria-hidden="true"></span>
                  <span class="subagent-avatar"><ThreadAvatar seed={`${session.id}:subagent:${child.id}`} label={child.label} size={24} /></span>
                  <span class="subagent-copy"><strong>{child.label}</strong><small class="subagent-status status-{child.status}">{child.status === "running" ? tr("Working", "Executando") : child.status === "failed" ? tr("Failed", "Falhou") : child.status === "waiting" ? tr("Waiting", "Aguardando") : child.status === "interrupted" ? tr("Interrupted", "Interrompido") : tr("Finished", "Concluído")}</small></span>
                </div>
              {/each}
              {#each childSessions as child (child.id)}
                <div class:selected={currentPaneIds().includes(child.id)} class="subagent-row child-session-row" role="listitem">
                  <span class="subagent-branch" aria-hidden="true"></span>
                  <button class="child-session-open" type="button" title={tr(`${sessionName(child)} · started by this agent from its terminal`, `${sessionName(child)} · iniciada por este agente pelo terminal`)} onclick={() => selectSession(child)} oncontextmenu={(event) => { event.preventDefault(); openSessionContextMenu(child, event.clientX, event.clientY); }}>
                    <span class="subagent-avatar"><ThreadAvatar seed={child.nativeSessionId || child.id} label={sessionName(child)} size={24} /></span>
                    <span class="subagent-copy"><strong>{sessionName(child)}</strong><small class="subagent-status status-{child.status}"><BrandIcon name={child.agent} size={9} /> {statusLabel(child)}</small></span>
                  </button>
                </div>
              {/each}
              </div>
            </div>
            </div>
          {/if}
          </div>
          {/if}
        {/each}
      {:else if sidebarTab === "workflows"}
        <p class="no-results">{query ? tr("No matching workflows", "Nenhum workflow encontrado") : tr("No workflows yet. Add a chat to one from its menu.", "Nenhum workflow ainda. Adicione um chat pelo menu dele.")}</p>
      {:else if !filteredInternalServices.length}
        <p class="no-results">{query ? tr("No matching agents", "Nenhum agente encontrado") : tr("No agents detected", "Nenhum agente detectado")}</p>
      {/if}
      {#if filteredInternalServices.length}
        <div class="internal-heading"><span>{tr("Internal services", "Serviços internos")}</span><small>{filteredInternalServices.length}</small></div>
        {#each filteredInternalServices as service (service.id)}
          <div class="internal-row" title={`${service.label} · PID ${service.processId}`}>
            <span class="session-icon"><BrandIcon name={service.agent} size={16} /></span>
            <span class="session-copy"><strong>{service.label}</strong><small>{tr("Codex service · active", "Serviço Codex · ativo")}</small></span>
            <i class="internal-live" aria-hidden="true"></i>
          </div>
        {/each}
      {/if}
    </nav>

  </aside>

  {#if workflowMenu && menuWorkflow}
    {@const assigned = groupAssignments[workflowGroupKey(menuWorkflow.id)]}
    <div class="session-context-menu workflow-row-menu" role="menu" tabindex="-1" aria-label={tr(`Actions for ${menuWorkflow.name}`, `Ações para ${menuWorkflow.name}`)} bind:this={workflowMenuNode} use:keepInView={{ x: workflowMenu.x, y: workflowMenu.y }}>
      <strong>{menuWorkflow.name}</strong>
      <button class="session-context-command" type="button" role="menuitem" data-workflow-menu="open" onclick={() => { const workflow = menuWorkflow; workflowMenu = null; openWorkflowChats(workflow); }}><LumeIcon name="columns" size={15} /><span>{tr("Open chats side by side", "Abrir chats lado a lado")}</span></button>
      <button class="session-context-command" type="button" role="menuitem" data-workflow-menu="board" onclick={() => { const id = menuWorkflow.id; workflowMenu = null; openWorkflowOnBoard(id); }}><WorkspaceHeaderIcon name="workflow" size={15} /><span>{tr("Open in board", "Abrir no board")}</span></button>
      <div class="session-context-groups" role="group" aria-label={tr("Move to group", "Mover para grupo")}>
        <small>{tr("Move to group", "Mover para grupo")}</small>
        {#each sidebarGroups as group (group.id)}
          <button class:current={assigned === group.id} class="session-context-command" type="button" role="menuitem" data-workflow-group={group.id} onclick={() => { assignWorkflowToGroup(menuWorkflow.id, group.id); workflowMenu = null; }}><LumeIcon name="folder" size={14} /><span>{group.name}</span>{#if assigned === group.id}<LumeIcon name="check" size={13} />{/if}</button>
        {/each}
        {#if assigned}
          <button class="session-context-command" type="button" role="menuitem" onclick={() => { assignWorkflowToGroup(menuWorkflow.id, null); workflowMenu = null; }}><LumeIcon name="close" size={14} /><span>{tr("Remove from group", "Tirar do grupo")}</span></button>
        {/if}
        <button class="session-context-command" type="button" role="menuitem" data-workflow-group="new" onclick={() => { const group = newSidebarGroup(); assignWorkflowToGroup(menuWorkflow.id, group.id); workflowMenu = null; renamingGroupId = group.id; groupNameDraft = group.name; }}><LumeIcon name="plus" size={14} /><span>{tr("New group…", "Novo grupo…")}</span></button>
      </div>
    </div>
  {/if}
  {#if sessionContextMenu && contextSession}
    <div
      class="session-context-menu"
      role="menu"
      aria-label={tr(`Actions for ${sessionName(contextSession)}`, `Ações para ${sessionName(contextSession)}`)}
      tabindex="-1"
      bind:this={sessionContextNode}
      use:keepInView={{ x: sessionContextMenu.x, y: sessionContextMenu.y }}
    >
      <strong>{sessionName(contextSession)}</strong>
      {#if sessionContextMenu.renaming}
        <form class="session-context-rename" onsubmit={(event) => { event.preventDefault(); void saveSidebarSessionRename(contextSession); }}>
          <label for={`workspace-session-name-${contextSession.id}`}>{tr("Session name", "Nome da sessão")}</label>
          <input id={`workspace-session-name-${contextSession.id}`} bind:value={sessionRenameDraft} maxlength="80" autocomplete="off" />
          <div class="session-context-actions">
            <button type="button" disabled={sessionContextBusy} onclick={() => (sessionContextMenu = null)}>{tr("Cancel", "Cancelar")}</button>
            <button class="primary" type="submit" disabled={sessionContextBusy}>{sessionContextBusy ? tr("Saving…", "Salvando…") : tr("Save", "Salvar")}</button>
          </div>
        </form>
      {:else if sessionContextMenu.confirming && contextSession.capabilities.canTerminate}
          <p>{tr("This closes the original CLI and stops its current task.", "Isso fecha a CLI original e interrompe a tarefa atual.")}</p>
          <div class="session-context-actions">
            <button type="button" role="menuitem" onclick={() => (sessionContextMenu = null)}>{tr("Cancel", "Cancelar")}</button>
            <button class="danger" type="button" role="menuitem" disabled={sessionContextBusy} onclick={() => void closeSidebarAgent(contextSession)}>{sessionContextBusy ? tr("Closing…", "Encerrando…") : tr("Close agent", "Encerrar agente")}</button>
          </div>
      {:else}
        <button class="session-context-command" type="button" role="menuitem" disabled={sessionContextBusy} onclick={() => beginSidebarSessionRename(contextSession)}>
          <LumeIcon name="rename" size={15} />
          <span>{tr("Rename session", "Renomear sessão")}</span>
        </button>
        <button class="session-context-command" type="button" role="menuitem" onclick={() => void chatCommand(contextSession, "prompts", true)}>
          <LumeIcon name="task-list" size={15} />
          <span>{tr("Browse prompts", "Navegar pelos prompts")}</span>
        </button>
        <div class="session-context-zoom" role="group" aria-label={tr("Chat text size", "Tamanho do texto do chat")}>
          <span>{tr("Text size", "Tamanho do texto")}</span>
          <div class="zoom-stepper">
            <button type="button" disabled={menuTextZoom <= chatTextZoomRange.min} aria-label={tr("Decrease text size", "Diminuir textos")} onclick={() => stepChatTextZoom(contextSession, -1)}>−</button>
            <output>{Math.round(menuTextZoom * 100)}%</output>
            <button type="button" disabled={menuTextZoom >= chatTextZoomRange.max} aria-label={tr("Increase text size", "Aumentar textos")} onclick={() => stepChatTextZoom(contextSession, 1)}>+</button>
          </div>
        </div>
        <div class="session-context-groups" role="group" aria-label={tr("Group", "Grupo")}>
          <small>{tr("Group", "Grupo")}</small>
          {#each sidebarGroups as group (group.id)}
            <button class:current={groupAssignments[sessionGroupKey(contextSession)] === group.id} class="session-context-command" type="button" role="menuitem" onclick={() => { assignToGroup(contextSession, group.id); sessionContextMenu = null; }}>
              <LumeIcon name="folder" size={14} /><span>{group.name}</span>{#if groupAssignments[sessionGroupKey(contextSession)] === group.id}<LumeIcon name="check" size={13} />{/if}
            </button>
          {/each}
          {#if groupAssignments[sessionGroupKey(contextSession)]}
            <button class="session-context-command" type="button" role="menuitem" onclick={() => { assignToGroup(contextSession, null); sessionContextMenu = null; }}><LumeIcon name="close" size={14} /><span>{tr("Remove from group", "Tirar do grupo")}</span></button>
          {/if}
          <button class="session-context-command" type="button" role="menuitem" onclick={() => { const group = newSidebarGroup(); assignToGroup(contextSession, group.id); sessionContextMenu = null; renamingGroupId = group.id; groupNameDraft = group.name; }}><LumeIcon name="plus" size={14} /><span>{tr("New group…", "Novo grupo…")}</span></button>
        </div>
        <div class="session-context-groups session-context-workflows" role="group" aria-label={tr("Workflow", "Workflow")}>
          <button class="session-context-command" type="button" role="menuitem" aria-haspopup="true" aria-expanded={workflowSubmenuOpen} disabled={sessionContextBusy} onclick={() => { workflowSubmenuOpen = !workflowSubmenuOpen; }}>
            <WorkspaceHeaderIcon name="workflow" size={15} /><span>{tr("Add to workflow", "Adicionar ao workflow")}</span><span class:open={workflowSubmenuOpen} class="submenu-chevron"><LumeIcon name="chevron-down" size={12} /></span>
          </button>
          {#if workflowSubmenuOpen}
            {#each preferences.workflowGroups as group, index (group.id)}
              {@const present = Boolean(contextSession.nativeSessionId && group.steps.some((step) => step.sessionNativeId === contextSession.nativeSessionId))}
              <button class:current={present} class="session-context-command workflow-target" type="button" role="menuitem" disabled={sessionContextBusy} data-workflow-target={group.id} onclick={() => void addChatsToWorkflow([contextSession], group.id)}>
                <span class="workflow-target-name">{workflowGroupName(group, index, workflowLayoutNames, language === "pt-BR")}</span><small>{group.steps.length}</small>{#if present}<LumeIcon name="check" size={13} />{/if}
              </button>
            {/each}
            <button class="session-context-command workflow-target" type="button" role="menuitem" disabled={sessionContextBusy} data-workflow-target="new" onclick={() => void addChatsToWorkflow([contextSession], null)}><LumeIcon name="plus" size={14} /><span>{tr("New workflow", "Novo workflow")}</span></button>
          {/if}
          {#if openPaneSessions.length > 1}
            <button class="session-context-command" type="button" role="menuitem" disabled={sessionContextBusy} data-workflow-chain onclick={() => void addChatsToWorkflow(openPaneSessions, null)}><LumeIcon name="split" size={15} /><span>{tr("Chain open chats into a workflow", "Encadear os chats abertos em um workflow")}</span></button>
          {/if}
        </div>
        {#if canLinkCodexCli(contextSession)}
          <button class="session-context-command" type="button" role="menuitem" onclick={() => { cliAssociationSessionId = contextSession.id; sessionContextMenu = null; }}>
            <LumeIcon name="split" size={15} />
            <span>{tr("Link conversation", "Vincular conversa")}</span>
          </button>
        {/if}
        {#if contextSession.capabilities.canTakeControl}
          <button class="session-context-command" type="button" role="menuitem" disabled={sessionContextBusy} onclick={() => void takeControlFromSidebar(contextSession)}>
            <LumeIcon name="take-control" size={15} />
            <span>{sessionContextBusy ? tr("Taking control…", "Assumindo controle…") : tr("Take control", "Assumir controle")}</span>
          </button>
        {/if}
        {#if contextSession.capabilities.canTerminate}
          <button class="session-context-command danger-command" type="button" role="menuitem" disabled={sessionContextBusy} onclick={() => { if (sessionContextMenu) sessionContextMenu = { ...sessionContextMenu, confirming: true }; }}>
            <LumeIcon name="stop" size={14} />
            <span>{tr("Close agent", "Encerrar agente")}</span>
          </button>
        {/if}
      {/if}
    </div>
  {/if}

  {#if cliAssociationSessionId}
    {#key cliAssociationSessionId}
      <CodexCliAssociationDialog sessionId={cliAssociationSessionId} language={preferences.language} dark={darkMode} onClose={() => { cliAssociationSessionId = null; }} onLinked={refreshSessionsAfterContextAction} />
    {/key}
  {/if}

  {#if settingsOpen}
    <WorkspaceSettings {language} page={settingsPage} groups={settingsGroups} busy={settingsLoading} onopen={openSettingsPage} onclose={closeSettings}>
      {#snippet hero()}
        <LookHero {preferences} {language} dark={darkMode} {wallpapers} image={backgroundImage} onopen={() => openSettingsPage("appearance")} onmode={(dark) => void updatePreference("darkMode", dark)} />
      {/snippet}
      {#snippet footer()}
        <UpdateBanner state={$appUpdates} language={preferences.language} dark={darkMode} />
        <div class="reset-control">
          {#if resetConfirming}<span>{tr("Restore every Lume setting?", "Restaurar todos os ajustes do Lume?")}</span><button type="button" onclick={() => resetConfirming = false}>{tr("Cancel", "Cancelar")}</button>{/if}
          <button class:danger={resetConfirming} type="button" onclick={() => void resetSettings()}>{resetConfirming ? tr("Confirm reset", "Confirmar redefinição") : tr("Reset settings", "Redefinir ajustes")}</button>
        </div>
      {/snippet}
      {#snippet body(page)}
        {#if page === "appearance"}
          <AppearanceSettings {preferences} {language} dark={darkMode} onpatch={savePreferencePatch} {wallpapers} preview={false} bind:tab={appearanceTab}
            image={{ url: workspaceBackgroundImage, shown: workspaceBackgroundImageShown, show: showBackgroundImage, hide: () => setBackgroundImageShown(false) }}>
            {#snippet typography()}
              <FontSettings {preferences} {language} fonts={customFonts} sizes onpatch={savePreferencePatch} onimport={importFont} onremove={deleteFont} />
            {/snippet}
            {#snippet backdropImage()}
              <div class="workspace-setting-row">
                <span><strong>{tr("Background image", "Imagem de fundo")}</strong><small>{tr("Stored only on this computer", "Fica salva só neste computador")}</small></span>
                <button class="setting-action" type="button" onclick={() => workspaceBackgroundInput?.click()}>{tr("Change", "Trocar")}</button>
                <button class="setting-action" type="button" onclick={removeBackgroundImage}>{tr("Remove", "Remover")}</button>
              </div>
              <label class="workspace-setting-row wallpaper-opacity-setting">
                <span><strong>{tr("Image opacity", "Transparência da imagem")}</strong><small>{workspaceBackgroundImageOpacity}%</small></span>
                <SettingSlider value={workspaceBackgroundImageOpacity} label={tr("Background image opacity", "Transparência da imagem de fundo")} oninput={setBackgroundImageOpacity} />
              </label>
              <div class="workspace-setting-row wallpaper-offset-setting" data-tooltip={tr("Moves the image when it is larger than the window", "Move a imagem quando ela é maior que a janela")}>
                <span><strong>{tr("Image position", "Posição da imagem")}</strong><small>{workspaceBackgroundImageOffset.x}% · {workspaceBackgroundImageOffset.y}%</small></span>
                <div class="wallpaper-offset-controls">
                  <SettingSlider step={1} value={workspaceBackgroundImageOffset.x} label={tr("Horizontal position of the background image", "Posição horizontal da imagem de fundo")} oninput={(value) => setBackgroundImageOffset("x", value)} />
                  <SettingSlider step={1} value={workspaceBackgroundImageOffset.y} label={tr("Vertical position of the background image", "Posição vertical da imagem de fundo")} oninput={(value) => setBackgroundImageOffset("y", value)} />
                </div>
                <button type="button" class="wallpaper-center" disabled={workspaceBackgroundImageOffset.x === 50 && workspaceBackgroundImageOffset.y === 50} onclick={resetBackgroundImageOffset}>{tr("Center", "Centralizar")}</button>
              </div>
              <label class="workspace-setting-row" data-tooltip={tr("Keeps replies readable over the image", "Mantém as respostas legíveis sobre a imagem")}>
                <span><strong>{tr("Agent message background", "Fundo nas mensagens do agente")}</strong></span>
                <input class="workspace-switch" type="checkbox" checked={agentMessageSurface} onchange={(event) => setAgentMessageSurface(event.currentTarget.checked)} />
              </label>
            {/snippet}
          </AppearanceSettings>
        {:else if page === "preferences"}
          {#if settingsLoadingSections.includes("preferences")}<p class="settings-loading-hint" role="status">{tr("Loading display information…", "Carregando informações de tela…")}</p>{/if}
          <section class="settings-group">
            <h3>{tr("General", "Geral")}</h3>
            <div class="settings-card">
              <label class="workspace-setting-row">
                <span><strong>{tr("Language", "Idioma")}</strong><small>{tr("Used across Lume", "Usado em todo o Lume")}</small></span>
                <LumeSelect
                  ariaLabel={tr("Language", "Idioma")}
                  value={preferences.language}
                  options={[{ value: "en", label: "English" }, { value: "pt-BR", label: "Português" }]}
                  minWidth={118}
                  onValueChange={(value) => void updatePreference("language", value as Preferences["language"])}
                />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("Open Lume as", "Abrir o Lume como")}</strong><small>{tr("Default view for the next launch", "Visualização padrão da próxima abertura")}</small></span>
                <LumeSelect
                  ariaLabel={tr("Default startup view", "Visualização inicial padrão")}
                  value={preferences.startupMode}
                  options={[
                    { value: "ask", label: tr("Always ask", "Perguntar sempre") },
                    { value: "orb", label: "Orb" },
                    { value: "workspace", label: "Workspace" },
                  ]}
                  minWidth={126}
                  onValueChange={(value) => void updatePreference("startupMode", value as Preferences["startupMode"])}
                />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("Open sessions in", "Abrir sessões em")}</strong><small>{tr("Default launch target", "Destino padrão")}</small></span>
                <LumeSelect ariaLabel={tr("Session destination", "Destino das sessões")} value={preferences.launchTarget} options={[{ value: "auto", label: "Auto" }, { value: "terminal", label: "Terminal" }, { value: "vscode", label: "VS Code" }]} minWidth={112} onValueChange={(value) => void updatePreference("launchTarget", value as Preferences["launchTarget"])} />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("Start with the system", "Iniciar com o sistema")}</strong><small>{tr("Keep Lume available", "Mantenha o Lume disponível")}</small></span>
                <input class="workspace-switch" type="checkbox" checked={preferences.autostart} disabled={settingsSaving} onchange={(event) => void updatePreference("autostart", event.currentTarget.checked)} />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("Keep the computer awake", "Manter o computador acordado")}</strong><small>{tr("Stops automatic sleep. Closing the lid can still suspend it", "Evita a suspensão automática. Fechar a tampa ainda pode suspender")}</small></span>
                <LumeSelect ariaLabel={tr("Keep the computer awake", "Manter o computador acordado")} value={preferences.keepAwake} options={[{ value: "off", label: tr("Never", "Nunca") }, { value: "working", label: tr("While agents work", "Com agentes trabalhando") }, { value: "remote", label: tr("Also with phone access on", "Também com acesso pelo celular") }]} minWidth={190} onValueChange={(value) => void updatePreference("keepAwake", value as Preferences["keepAwake"])} />
              </label>
              {#if preferences.keepAwake !== "off"}
                <label class="workspace-setting-row">
                  <span><strong>{tr("Keep awake on battery", "Manter acordado na bateria")}</strong><small>{tr("Uses more battery", "Gasta mais bateria")}</small></span>
                  <input class="workspace-switch" type="checkbox" checked={preferences.keepAwakeOnBattery} disabled={settingsSaving} onchange={(event) => void updatePreference("keepAwakeOnBattery", event.currentTarget.checked)} />
                </label>
              {/if}
            </div>
          </section>
          <section class="settings-group">
            <h3>{tr("Chats", "Conversas")}</h3>
            <div class="settings-card">
              <label class="workspace-setting-row">
                <span><strong>{tr("Stream agent messages", "Mensagens em Stream")}</strong><small>{tr("Reveal new replies as they arrive", "Mostra novas respostas à medida que chegam")}</small></span>
                <input class="workspace-switch" type="checkbox" checked={streamMessages} onchange={(event) => setStreamMessages(event.currentTarget.checked)} />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("Always show reply time", "Sempre mostrar o horário da resposta")}</strong><small>{tr("Show when the final reply arrived", "Mostra a hora em que a resposta final chegou")}</small></span>
                <input class="workspace-switch" type="checkbox" checked={showResponseTime} onchange={(event) => setShowResponseTime(event.currentTarget.checked)} />
              </label>
              <label class="workspace-setting-row" data-tooltip={tr("Ask for confirmation before dispatching automatic @chat handoffs", "Pedir confirmação antes de disparar handoffs automáticos de @chat")}>
                <span><strong>{tr("Confirm chat handoffs", "Confirmar handoffs entre chats")}</strong><small>{tr("Review delegated tasks before sending to another chat", "Revisar tarefas delegadas antes de enviar ao outro chat")}</small></span>
                <input class="workspace-switch" type="checkbox" checked={preferences.confirmChatHandoffs} disabled={settingsSaving} onchange={(event) => void updatePreference("confirmChatHandoffs", event.currentTarget.checked)} />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("History", "Histórico")}</strong><small>{tr("Local retention", "Retenção local")}</small></span>
                <LumeSelect ariaLabel={tr("History retention", "Retenção do histórico")} value={String(preferences.historyRetentionDays)} options={[{ value: "7", label: tr("7 days", "7 dias") }, { value: "30", label: tr("30 days", "30 dias") }, { value: "90", label: tr("90 days", "90 dias") }]} minWidth={112} onValueChange={(value) => void updatePreference("historyRetentionDays", Number(value))} />
              </label>
              <div class="workspace-setting-row composer-triggers-setting">
                <span>
                  <strong>{tr("Composer triggers", "Gatilhos do composer")}</strong>
                  <small>{tr("Customize the symbols for chats, files and commands", "Personalize os símbolos para chats, arquivos e comandos")}</small>
                </span>
                {#if composerTriggersCustomized}
                  <button class="setting-action" type="button" disabled={settingsSaving} onclick={() => void resetComposerTriggers()}>{tr("Reset", "Padrão")}</button>
                {/if}
              </div>
              <div class="composer-triggers-grid">
                {#each [
                  ["chats", tr("Mention chats", "Marcar chats")],
                  ["files", tr("Files & folders", "Arquivos e pastas")],
                  ["commands", tr("Commands", "Comandos")],
                ] as [triggerKey, label] (triggerKey)}
                  <label class="composer-trigger-field">
                    <span>{label}</span>
                    <input
                      type="text"
                      maxlength="2"
                      autocomplete="off"
                      spellcheck="false"
                      aria-label={label}
                      value={resolvedComposerTriggers[triggerKey as ComposerTriggerKey]}
                      disabled={settingsSaving}
                      oninput={(event) => {
                        const input = event.currentTarget;
                        void updateComposerTrigger(triggerKey as ComposerTriggerKey, input.value);
                      }}
                    />
                  </label>
                {/each}
              </div>
              {#if composerTriggerError}
                <p class="settings-trigger-error" role="alert">{composerTriggerError}</p>
              {/if}
            </div>
          </section>
          <ContextCompactionSettings
            settings={resolvedContextCompaction}
            {language}
            dark={darkMode}
            disabled={settingsSaving}
            onChange={updateContextCompaction}
          />
          <section class="settings-group">
            <h3>{tr("Alerts and sounds", "Avisos e sons")}</h3>
            <div class="settings-card">
              <label class="workspace-setting-row">
                <span><strong>{tr("Desktop notifications", "Notificações no desktop")}</strong><small>{tr("Alerts outside Lume", "Alertas fora do Lume")}</small></span>
                <input class="workspace-switch" type="checkbox" checked={preferences.popupNotificationsEnabled} disabled={settingsSaving} onchange={(event) => void updatePreference("popupNotificationsEnabled", event.currentTarget.checked)} />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("Subtle sounds", "Sons sutis")}</strong><small>{tr("Task and permission feedback", "Retorno de tarefas e permissões")}</small></span>
                <input class="workspace-switch" type="checkbox" checked={preferences.soundEnabled} disabled={settingsSaving} onchange={(event) => void updatePreference("soundEnabled", event.currentTarget.checked)} />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("Sound volume", "Volume dos sons")}</strong><small>{preferences.soundVolume}%</small></span>
                <SettingSlider value={preferences.soundVolume} label={tr("Sound volume", "Volume dos sons")} disabled={!preferences.soundEnabled} onchange={(value) => void updatePreference("soundVolume", value)} />
              </label>
            </div>
          </section>
          <section class="settings-group">
            <h3>{tr("Orb window", "Janela do Orb")}</h3>
            <div class="settings-card">
              <label class="workspace-setting-row">
                <span><strong>{tr("Show over fullscreen", "Sobre tela cheia")}</strong><small>{tr("Keep Lume above fullscreen apps", "Mantém o Lume sobre apps em tela cheia")}</small></span>
                <input class="workspace-switch" type="checkbox" checked={preferences.showOverFullscreen} disabled={settingsSaving} onchange={(event) => void updatePreference("showOverFullscreen", event.currentTarget.checked)} />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("Monitor", "Monitor")}</strong><small>{tr("Primary display by default", "Tela principal por padrão")}</small></span>
                <LumeSelect ariaLabel={tr("Monitor", "Monitor")} value={preferences.monitorId ?? ""} options={[{ value: "", label: tr("Primary", "Principal") }, ...monitors.map((monitor) => ({ value: monitor.id, label: monitor.label }))]} minWidth={128} onValueChange={(value) => void updatePreference("monitorId", value || undefined)} />
              </label>
            </div>
          </section>
          <section class="settings-group">
            <h3>{tr("Guides", "Guias")}</h3>
            <div class="settings-card">
              <div class="workspace-setting-row">
                <span><strong>{tr("Workspace tour", "Tour do Workspace")}</strong><small>{tr("Where things are, in a minute", "Onde fica cada coisa, em um minuto")}</small></span>
                <button class="setting-action" type="button" onclick={() => startTour("workspace")}>{tr("Show again", "Ver de novo")}</button>
              </div>
              <div class="workspace-setting-row">
                <span><strong>{tr("Workflow tour", "Tour do workflow")}</strong><small>{tr("Building a workflow on the board", "Como montar um workflow no board")}</small></span>
                <button class="setting-action" type="button" onclick={() => startTour("board")}>{tr("Show again", "Ver de novo")}</button>
              </div>
            </div>
          </section>
        {:else if page === "agents"}
          {#if settingsLoadingSections.includes("agents") && !integrations.length}
            <div class="settings-skel-list" role="status" aria-busy="true" aria-label={tr("Loading agent integrations…", "Carregando integrações de agentes…")}>
              {#each [0, 1, 2] as idx (idx)}
                <div class="settings-skel-row" style={`--skel-delay: ${idx * 60}ms`}>
                  <span class="lume-skel lume-skel-circle" style="width: 26px; height: 26px;"></span>
                  <span class="settings-skel-copy">
                    <span class="lume-skel" style={`width: ${56 + idx * 10}%; height: 10px;`}></span>
                    <span class="lume-skel" style="width: 78%; height: 8px;"></span>
                  </span>
                  <span class="lume-skel lume-skel-pill" style="width: 58px; height: 24px;"></span>
                </div>
              {/each}
            </div>
          {:else}
          {#if settingsLoadingSections.includes("agents")}<p class="settings-loading-hint" role="status">{tr("Loading agent integrations…", "Carregando integrações de agentes…")}</p>{/if}
          <div class="agent-setup-host">
            <AgentSetupCards
              {language}
              {integrations}
              plans={cliPlans}
              diagnostics={integrationDiagnostics}
              configuring={configuringIntegration}
              diagnosing={diagnosingIntegration}
              onInstall={(plan) => (installingPlan = plan)}
              onConnect={(integration) => void toggleIntegration(integration)}
              onDisconnect={(integration) => void setIntegrationConfigured(integration, false)}
              onTest={(integration) => void runIntegrationDiagnostic(integration)}
            />
          </div>
          {/if}
          <div class="settings-card">
            <label class="workspace-setting-row" data-tooltip={tr("Close idle, completed Lume-controlled omp sessions after this interval. Use 0 to keep them open.", "Fecha sessões omp controladas pelo Lume que estejam concluídas e inativas após este intervalo. Use 0 para mantê-las abertas.")}>
              <span><strong>{tr("Oh My Pi idle timeout", "Tempo limite de inatividade do Oh My Pi")}</strong><small>{preferences.ompIdleTimeoutMinutes === 0 ? tr("Never close", "Nunca fechar") : tr(`${preferences.ompIdleTimeoutMinutes} minutes`, `${preferences.ompIdleTimeoutMinutes} minutos`)}</small></span>
              <LumeSelect ariaLabel={tr("Oh My Pi idle timeout", "Tempo limite de inatividade do Oh My Pi")} value={String(preferences.ompIdleTimeoutMinutes)} disabled={settingsSaving} options={[0, 5, 10, 15, 30, 60].map((minutes) => ({ value: String(minutes), label: minutes === 0 ? tr("Never", "Nunca") : `${minutes} ${tr("min", "min")}` }))} minWidth={104} onValueChange={(value) => void updatePreference("ompIdleTimeoutMinutes", Number(value))} />
            </label>
          </div>
        {:else if page === "companions"}
          {#if settingsLoadingSections.includes("companions")}<p class="settings-loading-hint" role="status">{tr("Loading companions…", "Carregando companions…")}</p>{/if}
          <div class="settings-card">
            <div class="integration-row">
              <span class="integration-icon"><BrandIcon name="vscode" size={18} /></span>
              <span><strong>VS Code Companion</strong><small>{vscodeStatus.detail}</small><small>{tr("Does not control Antigravity IDE or Gemini Code Assist chats.", "Não controla chats da IDE Antigravity nem do Gemini Code Assist.")}</small></span>
              <button class:active={vscodeStatus.configured} type="button" disabled={!vscodeStatus.installed || configuringVscode} onclick={() => void toggleVscode()}>{configuringVscode ? "…" : vscodeStatus.configured ? tr("Uninstall", "Desinstalar") : tr("Install", "Instalar")}</button>
            </div>
            <div class="integration-row">
              <span class="integration-icon"><BrandIcon name="browsers" size={18} /></span>
              <span><strong>{tr("Browsers", "Navegadores")}</strong><small>{tr("Browser companion extension", "Extensão companion do navegador")}</small></span>
              <button type="button" onclick={() => void revealBrowserCompanion()}>{tr("Open", "Abrir")}</button>
            </div>
          </div>
        {:else if page === "externalDetectors"}
          {#if settingsLoadingSections.includes("externalDetectors")}<p class="settings-loading-hint" role="status">{tr("Loading external detectors…", "Carregando detectores externos…")}</p>{/if}
          {#if externalPlugins.length}
            <div class="settings-card">
              {#each externalPlugins as plugin (plugin.id)}
                <div class="integration-row">
                  <span class="integration-icon"><BrandIcon name="unknown" size={17} /></span>
                  <span><strong>{plugin.name}</strong><small>{plugin.executable}</small></span>
                  <button type="button" onclick={() => void uninstallExternalPlugin(plugin.id)}>{tr("Remove", "Remover")}</button>
                </div>
              {/each}
            </div>
          {:else}
            <p class="settings-hint">{tr("Install a JSON manifest to monitor another CLI. Detectors do not launch agents or change their tools.", "Instale um manifesto JSON para monitorar outra CLI. Detectores não iniciam agentes nem alteram suas ferramentas.")}</p>
          {/if}
          <div class="inline-actions">
            <button type="button" disabled={installingPlugin} onclick={() => void addExternalPlugin()}>{installingPlugin ? "…" : tr("Install manifest", "Instalar manifesto")}</button>
            <button type="button" onclick={() => void revealPluginDirectory()}>{tr("Open detector folder", "Abrir pasta dos detectores")}</button>
          </div>
        {:else if page === "shortcuts"}
          <div class="settings-card">
            {#each [
              ["openShortcut", tr("Open Lume", "Abrir o Lume")],
              ["globalShortcut", tr("Command palette", "Paleta de comandos")],
              ["newSessionShortcut", tr("New session", "Nova sessão")],
              ["whiteboardShortcut", tr("Terminals", "Terminais")],
              ["workspaceShortcut", "Workspace"],
            ] as shortcut}
              <div class="workspace-setting-row">
                <span><strong>{shortcut[1]}</strong></span>
                <button class="shortcut-button" type="button" onclick={() => void openShortcutEditor(shortcut[0] as Exclude<typeof shortcutEditorKey, null>)}>{preferences[shortcut[0] as Exclude<typeof shortcutEditorKey, null>]}</button>
              </div>
            {/each}
          </div>
        {:else if page === "projectProfiles"}
          {#if settingsLoadingSections.includes("projectProfiles")}<p class="settings-loading-hint" role="status">{tr("Loading project options…", "Carregando opções do projeto…")}</p>{/if}
          {#if detectedProjects.length}
            <div class="settings-card">
              <label class="workspace-setting-row">
                <span><strong>{tr("Project", "Projeto")}</strong></span>
                <LumeSelect ariaLabel={tr("Project", "Projeto")} value={selectedProfileKey ?? ""} options={detectedProjects.map((project) => ({ value: project.key, label: project.label }))} minWidth={150} onValueChange={(value) => selectedProfileKey = value} />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("Project sounds", "Sons do projeto")}</strong></span>
                <input class="workspace-switch" type="checkbox" checked={selectedProjectProfile?.soundEnabled ?? true} onchange={(event) => void updateProjectProfile({ soundEnabled: event.currentTarget.checked })} />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("Session destination", "Destino das sessões")}</strong></span>
                <LumeSelect ariaLabel={tr("Session destination", "Destino das sessões")} value={selectedProjectProfile?.launchTarget ?? ""} options={[{ value: "", label: tr("Global", "Global") }, { value: "auto", label: "Auto" }, { value: "terminal", label: "Terminal" }, { value: "vscode", label: "VS Code" }]} minWidth={112} onValueChange={(value) => void updateProjectProfile({ launchTarget: (value || undefined) as Preferences["launchTarget"] | undefined })} />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("Profile monitor", "Monitor do perfil")}</strong></span>
                <LumeSelect ariaLabel={tr("Profile monitor", "Monitor do perfil")} value={selectedProjectProfile?.monitorId ?? ""} options={[{ value: "", label: tr("Global", "Global") }, ...monitors.map((monitor) => ({ value: monitor.id, label: monitor.label }))]} minWidth={128} onValueChange={(value) => void updateProjectProfile({ monitorId: value || undefined })} />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("Permission preset", "Preset de permissão")}</strong></span>
                <LumeSelect ariaLabel={tr("Permission preset", "Preset de permissão")} value={selectedProjectProfile?.permissionMode ?? ""} options={[{ value: "", label: tr("Agent default", "Padrão do agente") }, { value: "plan", label: "Plan" }, { value: "read_only", label: tr("Read only", "Somente leitura") }, { value: "workspace_write", label: "Workspace write" }, { value: "full_access", label: tr("Full access", "Acesso total") }]} minWidth={135} onValueChange={(value) => void updateProjectProfile({ permissionMode: (value || undefined) as Preferences["projectProfiles"][string]["permissionMode"] })} />
              </label>
              <label class="workspace-setting-row">
                <span><strong>{tr("Approval policy", "Política de aprovação")}</strong></span>
                <LumeSelect ariaLabel={tr("Approval policy", "Política de aprovação")} value={selectedProjectProfile?.approvalPolicy ?? ""} options={[{ value: "", label: tr("Agent default", "Padrão do agente") }, { value: "untrusted", label: "Untrusted" }, { value: "on-request", label: "On request" }, { value: "never", label: "Never" }]} minWidth={130} onValueChange={(value) => void updateProjectProfile({ approvalPolicy: (value || undefined) as Preferences["projectProfiles"][string]["approvalPolicy"] })} />
              </label>
              <label class="workspace-setting-row">
                <span><strong>Whiteboard</strong></span>
                <LumeSelect ariaLabel="Whiteboard" value={selectedProjectProfile?.whiteboardLayoutId ?? ""} options={[{ value: "", label: tr("No layout", "Sem layout") }, ...preferences.whiteboardLayouts.map((layout) => ({ value: layout.id, label: layout.name }))]} minWidth={130} onValueChange={(value) => void updateProjectProfile({ whiteboardLayoutId: value || undefined })} />
              </label>
            </div>
            <div class="preferred-agents">
              <strong>{tr("Preferred agents", "Agentes preferidos")}</strong>
              <span>{#each integrations.filter((integration) => integration.canLaunch) as integration (integration.kind)}<button class:active={(selectedProjectProfile?.preferredAgents ?? []).includes(integrationAgentKind(integration.kind))} type="button" onclick={() => void togglePreferredAgent(integrationAgentKind(integration.kind))}><BrandIcon name={integrationAgentKind(integration.kind)} size={13} />{integration.label}</button>{/each}</span>
            </div>
            <div class="inline-actions"><button type="button" onclick={() => void captureProfilePosition()}>{tr("Use current position", "Usar posição atual")}</button><button class="primary" type="button" onclick={() => void applyProjectProfile()}>{tr("Apply profile", "Aplicar perfil")}</button></div>
          {:else}
            <p class="settings-empty">{tr("Profiles appear after a project is detected.", "Os perfis aparecem quando um projeto é detectado.")}</p>
          {/if}
        {:else if page === "remoteComputers"}
          <RemoteComputers language={preferences.language} dark={darkMode} />
        {:else if page === "mobileAccess"}
          {#if settingsLoadingSections.includes("mobileAccess") && !mobileStatus}
            <div class="settings-skel-list" role="status" aria-busy="true" aria-label={tr("Checking mobile access…", "Verificando acesso mobile…")}>
              {#each [0, 1] as idx (idx)}
                <div class="settings-skel-row" style={`--skel-delay: ${idx * 70}ms`}>
                  <span class="settings-skel-copy">
                    <span class="lume-skel" style={`width: ${62 + idx * 14}%; height: 10px;`}></span>
                    <span class="lume-skel" style="width: 82%; height: 8px;"></span>
                  </span>
                  <span class="lume-skel lume-skel-pill" style="width: 36px; height: 20px;"></span>
                </div>
              {/each}
            </div>
          {:else}
          {#if settingsLoadingSections.includes("mobileAccess")}<p class="settings-loading-hint" role="status">{tr("Checking mobile access…", "Verificando acesso mobile…")}</p>{/if}
          <div class="settings-card">
            <label class="workspace-setting-row">
              <span><strong>{tr("Local network access", "Acesso na rede local")}</strong><small>{mobileStatus?.address || tr("Paired devices only", "Apenas dispositivos pareados")}</small></span>
              <input class="workspace-switch" type="checkbox" checked={mobileStatus?.networkReachable ?? false} disabled={mobileBusy} onchange={() => void toggleMobileAccess()} />
            </label>
            <label class="workspace-setting-row">
              <span><strong>{tr("Access outside local network (Relay)", "Acesso fora da rede local (Relay)")}</strong><small>{mobileRelayStatusText(mobileStatus)}</small></span>
              <input class="workspace-switch" type="checkbox" checked={mobileStatus?.relayEnabled ?? false} disabled={mobileBusy} onchange={() => void toggleMobileRelay()} />
            </label>
          </div>
          {#if mobileStatus?.networkReachable || mobileStatus?.relayEnabled}
            <div class="mobile-pairing-action"><button type="button" onclick={() => void createMobilePairing()}>{pairingOffer ? tr("New QR code", "Novo QR Code") : tr("Pair device", "Parear dispositivo")}</button></div>
            {#if pairingQr && pairingOffer}<div class="pairing-qr"><QrCode src={pairingQr} alt={tr("Pairing QR code", "QR Code de pareamento")} label={pairingOffer.code} /><span><strong>{pairingOffer.code}</strong><small>{mobileStatus?.relayEnabled ? tr("Wi-Fi or mobile data (Relay)", "Wi-Fi ou dados móveis (Relay)") : tr("Same local network. An iPhone needs the Relay.", "Mesma rede local. O iPhone precisa do Relay.")}</small></span></div>{/if}
          {/if}
          {#each pairedDevices as device (device.id)}
            <div class="device-card">
              <header><DevicePlatformIcon name={device.name} size={24} /><span><strong>{device.name}</strong><small>{device.lastSeenAt ? new Date(device.lastSeenAt).toLocaleString(language, { dateStyle: "medium", timeStyle: "short" }) : tr("Not used yet", "Ainda não utilizado")}</small></span><button type="button" onclick={() => void removePairedDevice(device.id)}>{tr("Revoke", "Revogar")}</button></header>
              {#each [["prompt", tr("Send prompts", "Enviar prompts")], ["approve", tr("Manage approvals", "Gerenciar aprovações")], ["terminate", tr("Stop agents", "Encerrar agentes")]] as permission}
                <label class="workspace-setting-row"><span><strong>{permission[1]}</strong></span><input class="workspace-switch" type="checkbox" checked={device.scopes.includes(permission[0] as MobileScope)} onchange={() => void toggleDeviceScope(device, permission[0] as MobileScope)} /></label>
              {/each}
            </div>
          {/each}
          {/if}
        {/if}
      {/snippet}
    </WorkspaceSettings>
    <input bind:this={workspaceBackgroundInput} class="wallpaper-input" type="file" accept="image/png,image/jpeg,image/webp" aria-hidden="true" tabindex="-1" onchange={(event) => { const file = event.currentTarget.files?.[0]; if (file) loadBackgroundImage(file); }} />
  {/if}

  <AppUpdateNotice language={preferences.language} dark={darkMode} ready={!loading} noticeVisible={!settingsOpen} />

  {#if shortcutEditorKey}
    <div class="shortcut-scrim" role="presentation" transition:fade={{ duration: motionDuration(150) }}>
      <div class="shortcut-dialog" data-shortcut-capture role="dialog" aria-modal="true" aria-label={tr("Shortcut editor", "Editor de atalho")} tabindex="0" onkeydown={captureShortcut} in:fly={{ y: 8, duration: motionDuration(190), easing: cubicOut }}>
        <strong>{tr("Press a new shortcut", "Pressione um novo atalho")}</strong>
        <kbd>{shortcutDraft || "…"}</kbd>
        <span><button type="button" onclick={() => shortcutEditorKey = null}>{tr("Cancel", "Cancelar")}</button><button class="primary" type="button" onclick={() => void saveShortcut()}>{tr("Save", "Salvar")}</button></span>
      </div>
    </div>
  {/if}

  {#if antigravityHookConfirmation}
    <div class="shortcut-scrim" role="presentation" transition:fade={{ duration: motionDuration(150) }}>
      <div class="integration-warning-dialog" role="alertdialog" aria-modal="true" aria-labelledby="antigravity-hook-title" aria-describedby="antigravity-hook-description" in:fly={{ y: 8, duration: motionDuration(190), easing: cubicOut }}>
        <span class="integration-warning-icon"><BrandIcon name="antigravity" size={22} /></span>
        <strong id="antigravity-hook-title">{tr("Connect Antigravity CLI?", "Conectar a CLI Antigravity?")}</strong>
        <p id="antigravity-hook-description">{tr("Lume installs monitoring hooks only for Antigravity CLI. Tool approvals follow the CLI's native policy; Lume does not auto-approve them. In headless sessions, tools that need an interactive approval are denied unless you have granted a specific rule in Antigravity. This does not configure Antigravity IDE or Gemini Code Assist.", "O Lume instala hooks de monitoramento somente na CLI Antigravity. As aprovações seguem a política nativa da CLI; o Lume não aprova ferramentas automaticamente. Em sessões sem terminal, ações que exigem confirmação são bloqueadas, salvo se você tiver uma regra específica no Antigravity. Isso não configura a IDE Antigravity nem o Gemini Code Assist.")}</p>
        <span>
          <button type="button" onclick={() => antigravityHookConfirmation = false}>{tr("Cancel", "Cancelar")}</button>
          <button class="primary" type="button" onclick={() => void confirmAntigravityHooks()}>{tr("Enable CLI hooks", "Ativar hooks da CLI")}</button>
        </span>
      </div>
    </div>
  {/if}

  <section class:inspector-open={inspectorOpen && !stageTakeover} class:review-open={reviewOpen && !reviewOverlay && !stageTakeover} class:review-overlay={reviewOverlay && !stageTakeover} class:maximized={Boolean(maximizedSession) && !stageTakeover} class:review-wide={reviewWide && reviewOpen && !stageTakeover} class="workspace-stage">
    <section
      bind:this={workbenchElement}
      class:split={Boolean(secondary) && !maximizedSession}
      class:three-pane={Boolean(tertiary) && !maximizedSession}
      class:resizing={resizingDivider !== null}
      class:review-focus={Boolean(reviewFocusSession)}
      inert={reviewWide && reviewOpen && !stageTakeover}
      class:drag-active={draggingSessionId !== null}
      class:header-relocating={headerRelocatingSessionId !== null}
      class="workbench"
      data-tour="workbench"
      aria-label={tr("Workspace layout", "Layout do Workspace")}
      style:grid-template-columns={workbenchColumns()}
      ondragover={trackWorkspaceDrop}
      ondragleave={leaveWorkspaceDrop}
      ondrop={dropSessionInWorkspace}
    >
    <div class:covered={stageTakeover} class="board-chat-layer" inert={stageTakeover} aria-hidden={stageTakeover}>
    {#if panelStyle === "solid"}{@render scenery()}{/if}
    {#if maximizedSession}
      {#key maximizedSession.id}
        <WorkspaceSessionPane
          promptJump={promptJumpRequest}
          session={maximizedSession}
          externalWriterConflict={externalWriterConflicts[maximizedSession.id] ?? null}
          {language}
          {streamMessages}
          {showResponseTime}
          focused
          maximized
          onFocus={() => focusPane(maximizedSession.id)}
          onFork={(threadId) => openForkedCodexSession(threadId, maximizedSession)}
          onNewConversation={() => startNewConversation(maximizedSession)}
          onContextMenu={(x, y) => openSessionContextMenu(maximizedSession, x, y)}
          onOpenReview={(path) => openReview(path, maximizedSession.id)}
          onOpenRepository={() => openRepository(maximizedSession.id)}
          onToggleMaximize={() => togglePaneMaximize(maximizedSession.id)}
          onDismissExternalWriterConflict={dismissExternalWriterConflict}
          onResolveExternalWriterConflict={(action) => resolveExternalWriterConflict(maximizedSession, externalWriterConflicts[maximizedSession.id]!, action)}
          workflow={activeWorkflowStep(maximizedSession)}
          onWorkflowAction={runWorkflowStripAction}
          onOpenWorkflow={(groupId) => openWorkflowOnBoard(groupId)}
          availableSessions={sessions}
          composerTriggers={resolvedComposerTriggers}
          contextCompaction={resolvedContextCompaction}
          onUpdateContextCompaction={updateContextCompaction}
          {draggingSessionId}
          onComposerDragOver={handleComposerDragOver}
          onDropSessionMention={finishSidebarSessionDrag}
          onOpenSession={openMentionedSession}
          onOpenSessionAlongside={(targetId) => openSessionAlongside(targetId, maximizedSession.id)}
          onSaveHandoffWorkflow={saveHandoffAsWorkflow}
        />
      {/key}
    {:else if primary}
      {#key primary.id}
        <WorkspaceSessionPane
          promptJump={promptJumpRequest}
          session={primary}
          externalWriterConflict={externalWriterConflicts[primary.id] ?? null}
          {language}
          {streamMessages}
          {showResponseTime}
          focused={focusedPaneId === primary.id}
          onFocus={() => focusPane(primary.id)}
          onFork={(threadId) => openForkedCodexSession(threadId, primary)}
          onNewConversation={() => startNewConversation(primary)}
          onContextMenu={(x, y) => openSessionContextMenu(primary, x, y)}
          onOpenReview={(path) => openReview(path, primary.id)}
          onOpenRepository={() => openRepository(primary.id)}
          onToggleMaximize={() => togglePaneMaximize(primary.id)}
          onDismissExternalWriterConflict={dismissExternalWriterConflict}
          onResolveExternalWriterConflict={(action) => resolveExternalWriterConflict(primary, externalWriterConflicts[primary.id]!, action)}
          workflow={activeWorkflowStep(primary)}
          onWorkflowAction={runWorkflowStripAction}
          onOpenWorkflow={(groupId) => openWorkflowOnBoard(groupId)}
          availableSessions={sessions}
          composerTriggers={resolvedComposerTriggers}
          contextCompaction={resolvedContextCompaction}
          onUpdateContextCompaction={updateContextCompaction}
          {draggingSessionId}
          onComposerDragOver={handleComposerDragOver}
          onDropSessionMention={finishSidebarSessionDrag}
          onOpenSession={openMentionedSession}
          onOpenSessionAlongside={(targetId) => openSessionAlongside(targetId, primary.id)}
          onSaveHandoffWorkflow={saveHandoffAsWorkflow}
        />
      {/key}
      {#if secondary}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (ARIA separator becomes interactive when focusable and exposes aria-valuenow) -->
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions (pointer and keyboard input resize the separator) -->
        <div
          class="pane-divider"
          role="separator"
          tabindex="0"
          aria-label={tr("Resize chat panes", "Redimensionar painéis de chat")}
          aria-orientation="vertical"
          aria-valuemin="25"
          aria-valuemax="75"
          aria-valuenow={Math.round(splitRatio * 100)}
          onpointerdown={(event) => beginSplitResize(event, 0)}
          onpointermove={moveSplitResize}
          onpointerup={endSplitResize}
          onpointercancel={endSplitResize}
          onkeydown={(event) => handleSplitKeydown(event, 0)}
        ></div>
        {#key secondary.id}
        <WorkspaceSessionPane
          promptJump={promptJumpRequest}
          session={secondary}
            externalWriterConflict={externalWriterConflicts[secondary.id] ?? null}
            {language}
            {streamMessages}
            {showResponseTime}
            closable
            focused={focusedPaneId === secondary.id}
            onClose={() => closeSidePane(secondary.id)}
            onFocus={() => focusPane(secondary.id)}
            onFork={(threadId) => openForkedCodexSession(threadId, secondary)}
          onNewConversation={() => startNewConversation(secondary)}
          onContextMenu={(x, y) => openSessionContextMenu(secondary, x, y)}
          onOpenReview={(path) => openReview(path, secondary.id)}
          onOpenRepository={() => openRepository(secondary.id)}
            onToggleMaximize={() => togglePaneMaximize(secondary.id)}
            onDismissExternalWriterConflict={dismissExternalWriterConflict}
            onResolveExternalWriterConflict={(action) => resolveExternalWriterConflict(secondary, externalWriterConflicts[secondary.id]!, action)}
          workflow={activeWorkflowStep(secondary)}
          onWorkflowAction={runWorkflowStripAction}
          onOpenWorkflow={(groupId) => openWorkflowOnBoard(groupId)}
          availableSessions={sessions}
          composerTriggers={resolvedComposerTriggers}
          contextCompaction={resolvedContextCompaction}
          onUpdateContextCompaction={updateContextCompaction}
          {draggingSessionId}
          onComposerDragOver={handleComposerDragOver}
          onDropSessionMention={finishSidebarSessionDrag}
          onOpenSession={openMentionedSession}
          onOpenSessionAlongside={(targetId) => openSessionAlongside(targetId, secondary.id)}
          onSaveHandoffWorkflow={saveHandoffAsWorkflow}
          />
        {/key}
        {#if tertiary}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex (ARIA separator becomes interactive when focusable and exposes aria-valuenow) -->
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions (pointer and keyboard input resize the separator) -->
          <div
            class="pane-divider"
            role="separator"
            tabindex="0"
            aria-label={tr("Resize third chat pane", "Redimensionar terceiro painel de chat")}
            aria-orientation="vertical"
            aria-valuemin="22"
            aria-valuemax="50"
            aria-valuenow={Math.round(tertiaryRatio * 100)}
              onpointerdown={(event) => beginSplitResize(event, 1)}
            onpointermove={moveSplitResize}
            onpointerup={endSplitResize}
            onpointercancel={endSplitResize}
            onkeydown={(event) => handleSplitKeydown(event, 1)}
          ></div>
          {#key tertiary.id}
            <WorkspaceSessionPane
              promptJump={promptJumpRequest}
              session={tertiary}
              externalWriterConflict={externalWriterConflicts[tertiary.id] ?? null}
              {language}
              {streamMessages}
              {showResponseTime}
              closable
              focused={focusedPaneId === tertiary.id}
              onClose={() => closeSidePane(tertiary.id)}
              onFocus={() => focusPane(tertiary.id)}
              onFork={(threadId) => openForkedCodexSession(threadId, tertiary)}
          onNewConversation={() => startNewConversation(tertiary)}
          onContextMenu={(x, y) => openSessionContextMenu(tertiary, x, y)}
              onOpenReview={(path) => openReview(path, tertiary.id)}
              onOpenRepository={() => openRepository(tertiary.id)}
              onToggleMaximize={() => togglePaneMaximize(tertiary.id)}
              onDismissExternalWriterConflict={dismissExternalWriterConflict}
              onResolveExternalWriterConflict={(action) => resolveExternalWriterConflict(tertiary, externalWriterConflicts[tertiary.id]!, action)}
          workflow={activeWorkflowStep(tertiary)}
          onWorkflowAction={runWorkflowStripAction}
          onOpenWorkflow={(groupId) => openWorkflowOnBoard(groupId)}
          availableSessions={sessions}
          composerTriggers={resolvedComposerTriggers}
          contextCompaction={resolvedContextCompaction}
          onUpdateContextCompaction={updateContextCompaction}
          {draggingSessionId}
          onComposerDragOver={handleComposerDragOver}
          onDropSessionMention={finishSidebarSessionDrag}
          onOpenSession={openMentionedSession}
          onOpenSessionAlongside={(targetId) => openSessionAlongside(targetId, tertiary.id)}
          onSaveHandoffWorkflow={saveHandoffAsWorkflow}
            />
          {/key}
        {/if}
      {/if}
    {:else if loading}
      <div class="workspace-empty workspace-loading" role="status" aria-busy="true" in:fade={{ duration: motionDuration(160) }}>
        <span class="empty-mark"><BrandIcon name="lume" size={34} /></span>
        <strong>{tr("Loading your workspace…", "Carregando seu workspace…")}</strong>
        <i class="workspace-loading-bar" aria-hidden="true"></i>
        <div class="workspace-loading-preview" aria-hidden="true">
          <span class="lume-skel" style="width: 68%; height: 10px; margin-left: auto;"></span>
          <span class="lume-skel" style="width: 92%; height: 10px;"></span>
          <span class="lume-skel" style="width: 74%; height: 10px;"></span>
        </div>
      </div>
    {:else}
      <WorkspaceStart {language} integrations={integrationsRead || integrations.length ? integrations : null} scenic={Boolean(liveWallpaper)} {launching} onstart={(agent) => void startSession(agent)}
        onresume={(agent) => { launcherOpen = true; if (resumeAgent !== agent) void toggleResumeSessions(agent); }} onsetup={() => openSettingsPage("agents")} onpalette={openPalette} />
    {/if}
      {#if error && !orderedSessions.length}<p class="workspace-error">{error}</p>{/if}
      {#if !stageTakeover && draggingSessionId && workspaceDropIntent && !dragOverComposer}
        <div
          class="layout-drop-preview {workspaceDropIntent.kind}"
          style:left={`${workspaceDropIntent.left}%`}
          style:width={`${workspaceDropIntent.width}%`}
          aria-hidden="true"
        >
          <span>
            <LumeIcon name={workspaceDropIntent.kind === "insert" ? "plus" : workspaceDropIntent.kind === "move" ? "layout" : "split"} size={15} />
            {workspaceDropIntent.kind === "insert"
              ? tr("Add pane", "Adicionar painel")
              : workspaceDropIntent.kind === "move"
                ? tr("Swap positions", "Trocar posições")
                : tr("Replace pane", "Substituir painel")}
          </span>
        </div>
      {/if}
    </div>
    {#if boardMounted}
      <WorkflowBoard
        {sessions}
        {preferences}
        {language}
        active={boardOpen}
        keyboardEnabled={!activeTour && !paletteOpen && !settingsOpen && !launcherOpen && !sessionContextMenu && !headerControl && !searchOpen}
        onSaveGroup={saveWorkflowBoardGroup}
        onDeleteGroup={deleteWorkflowBoardGroup}
        onOpenChat={(session) => { showWorkflowBoard(false); selectSession(session); }}
        onClose={() => showWorkflowBoard(false)}
        onFinishSidebarDrag={finishSidebarSessionDrag}
        {draggingSessionId}
        onSidebarDragOverBoard={(over) => dragOverBoard = over}
        focusRequest={boardFocusRequest}
      />
    {/if}
    {#if extensionsOpen}
      <WorkspaceExtensions {language} project={focusedSession?.workingDirectory} onClose={() => showExtensions(false)} />
    {/if}
    {#if notesOpen}
      <WorkspaceNotes {language} project={focusedSession?.workingDirectory} canOpenLinked={(note) => Boolean(noteSession(note))} onOpenLinked={openNoteLink} onClose={() => showNotes(false)} />
    {/if}
    {#if automationsOpen}
      <WorkspaceAutomations
        {language}
        defaultProject={focusedSession?.workingDirectory ?? ""}
        sessions={orderedSessions}
        {integrations}
        sessionNameOf={sessionName}
        onOpenSession={(sessionId) => {
          const found = sessions.find((item) => item.id === sessionId);
          if (found) {
            showAutomations(false);
            selectSession(found);
          }
        }}
        onClose={() => showAutomations(false)}
      />
    {/if}
    </section>
    <div class:open={inspectorOpen && !stageTakeover} class="inspector-shell" aria-hidden={!inspectorOpen || stageTakeover} inert={!inspectorOpen || stageTakeover}>
      {#if inspectorOpen}
        <div class="inspector-content" in:fade={{ duration: motionDuration(140) }} out:fade={{ duration: motionDuration(100) }}>
          <WorkspaceInspector session={focusedSession} {language} {loading} bind:section={inspectorSection} onClose={toggleInspector} onOpenReview={openReview} onOpenCommitFile={openCommitReview} onOpenWorkingFile={openWorkingReview} onJumpToPrompt={(target) => focusedSession && requestPromptJump(focusedSession.id, target)} />
        </div>
      {/if}
    </div>
    <div class:open={reviewOpen && !stageTakeover} class="review-shell" aria-hidden={!reviewOpen || stageTakeover} inert={!reviewOpen || stageTakeover}>
      {#if reviewOpen && focusedSession}
        <div class="review-content" in:fly={{ x: 22, duration: motionDuration(220), easing: cubicOut }} out:fly={{ x: 16, duration: motionDuration(145), easing: cubicOut }}>
          <WorkspaceReviewCenter session={focusedSession} {language} initialPath={reviewInitialPath} commit={reviewCommit} worktree={reviewWorktree} wide={reviewWide} onToggleWide={reviewOverlay ? undefined : () => (reviewWide = !reviewWide)} onClose={closeReview} />
        </div>
      {/if}
    </div>
  </section>
  {#if paletteOpen}
    <CommandPalette
      {language}
      sessions={orderedSessions}
      commands={paletteCommands}
      projectDirectories={paletteProjectDirectories}
      sessionNameOf={sessionName}
      statusLabelOf={statusLabel}
      onSelectChat={handlePaletteChat}
      onSelectMessage={handlePaletteMessage}
      onSelectNote={handlePaletteNote}
      onSelectFile={handlePaletteFile}
      onRunCommand={handlePaletteCommand}
      onSelectComputer={handlePaletteComputer}
      onClose={() => { paletteOpen = false; }}
    />
  {/if}
  {#if showDragPreview && draggingSessionId && !dragOverBoard}
    {@const dragSession = sessions.find((session) => session.id === draggingSessionId)}
    {#if dragSession}
      <div class="session-drag-preview" bind:this={dragPreviewElement} aria-hidden="true">
        <ThreadAvatar seed={dragSession.nativeSessionId || dragSession.sessionName || dragSession.id} label={sessionName(dragSession)} size={34} />
        <span><strong>{sessionName(dragSession)}</strong><small><BrandIcon name={dragSession.agent} size={11} />{sessionMeta(dragSession)}</small></span>
        <LumeIcon name="layout" size={15} />
      </div>
    {/if}
  {/if}
  {#if connectionAgent}
    <AgentConnectionDialog agent={connectionAgent} message={connectionMessage} {language} onClose={() => { connectionAgent = null; }} />
  {/if}
  {#if installingPlan}
    <CliInstallDialog plan={installingPlan} {language} onClose={() => void finishCliInstall()} />
  {/if}
  {#if automationRequired}
    <MacosAutomationDialog {language} onClose={() => { automationRequired = false; }} />
  {/if}
  {#if activeTour}
    <GuidedTour steps={activeTour === "board" ? boardTour : workspaceTour(resolvedComposerTriggers)} {language} onPrepare={prepareTourStep} onDone={finishTour} />
  {/if}
</main>

<style>
  .workspace {
    --workspace-background-color: var(--lume-canvas-light);
    --workspace-background-opacity: 96%;
    --workspace-bg: var(--lume-canvas-light);
    --workspace-sidebar: var(--lume-sidebar-light);
    --workspace-pane: color-mix(in srgb, var(--lume-surface-light) 96%, transparent);
    --workspace-chat-background: color-mix(in srgb, var(--workspace-background-color) var(--workspace-background-opacity), transparent);
    --workspace-raised: var(--lume-raised-light);
    --workspace-line: var(--lume-line-light);
    --workspace-strong: var(--lume-ink-strong-light);
    --workspace-text: var(--lume-ink-light);
    --workspace-muted: var(--lume-ink-muted-light);
    --workspace-faint: var(--lume-ink-faint-light);
    --workspace-accent: var(--lume-accent-strong);
    --workspace-on-accent: var(--lume-on-accent-light);
    --workspace-accent-soft: var(--lume-accent-soft-light);
    --workspace-subtle: var(--lume-subtle-light);
    --workspace-message: var(--lume-message-light);
    --workspace-user: var(--lume-user-light);
    --workspace-user-line: var(--lume-user-line-light);
    --workspace-code: var(--lume-code-light);
    --workspace-scroll-thumb: var(--lume-scroll-light);
    /* What opens over the chat has nearly the chat's own color: a firmer edge and a deeper shadow tell them apart. */
    --workspace-menu-line: color-mix(in srgb, var(--workspace-strong) 24%, var(--workspace-raised));
    --workspace-menu-shade: rgba(16, 28, 22, .24);
    --file-monochrome-filter: grayscale(1) brightness(0) contrast(.82);
    --file-monochrome-opacity: .78;
    --chat-small-font-size: 10px;
    --chat-tiny-font-size: 10px;
    --workspace-lift: 0 10px 30px rgba(16, 28, 34, .1);
    width: 100%;
    max-width: 100vw;
    min-width: 0;
    height: 100vh;
    display: grid;
    --sidebar-open: 256px;
    grid-template-columns: var(--sidebar-open) minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
    overflow: hidden;
    color: var(--workspace-text);
    background: var(--workspace-bg);
    font-family: var(--lume-font-ui, "Segoe UI Variable", "SF Pro Text", ui-sans-serif, system-ui, sans-serif);
    accent-color: var(--workspace-accent);
    transition: grid-template-columns 260ms var(--lume-ease-apple);
  }
  .workspace.dark {
    --workspace-background-color: var(--lume-canvas-dark);
    --workspace-bg: var(--lume-canvas-dark);
    --workspace-sidebar: var(--lume-sidebar-dark);
    --workspace-pane: color-mix(in srgb, var(--lume-surface-dark) 96%, transparent);
    --workspace-raised: var(--lume-raised-dark);
    --workspace-line: var(--lume-line-dark);
    --workspace-strong: var(--lume-ink-strong-dark);
    --workspace-text: var(--lume-ink-dark);
    --workspace-muted: var(--lume-ink-muted-dark);
    --workspace-faint: var(--lume-ink-faint-dark);
    --workspace-accent: var(--lume-accent);
    --workspace-on-accent: var(--lume-on-accent-dark);
    --workspace-accent-soft: var(--lume-accent-soft-dark);
    --workspace-subtle: var(--lume-subtle-dark);
    --workspace-message: var(--lume-message-dark);
    --workspace-user: var(--lume-user-dark);
    --workspace-user-line: var(--lume-user-line-dark);
    --workspace-code: var(--lume-code-dark);
    --workspace-scroll-thumb: var(--lume-scroll-dark);
    --workspace-menu-shade: rgba(0, 0, 0, .55);
    --file-monochrome-filter: grayscale(1) brightness(0) invert(.94) contrast(.9);
    --file-monochrome-opacity: .88;
    --workspace-lift: 0 12px 34px rgba(0, 0, 0, .28);
  }
  /* Translucent panels: the same background runs behind the whole window, and bars, heads and full pages let it through. */
  .workspace:not([data-panels="solid"]) {
    --workspace-bar: color-mix(in srgb, var(--workspace-sidebar) var(--panel-fill), transparent);
    --workspace-head: color-mix(in srgb, var(--workspace-background-color) var(--panel-fill), transparent);
    --workspace-page: color-mix(in srgb, var(--workspace-bg) calc(80% + var(--panel-fill) * .15), transparent);
    position: relative;
    isolation: isolate;
  }
  .workspace[data-panels="floating"] { --workspace-page-radius: 18px; --workspace-page-edge: 1px solid var(--workspace-line); padding: 10px; column-gap: 10px; }
  .workspace[data-panels="floating"] .sidebar { border: 1px solid var(--workspace-line); border-radius: 18px; box-shadow: var(--workspace-lift); }
  .workspace[data-panels="floating"] .sidebar > * { width: calc(var(--sidebar-open) - 2px); }
  .workspace[data-panels="floating"].sidebar-collapsed .sidebar > * { width: 54px; }
  .workspace[data-panels="floating"] .inspector-shell { margin-left: 10px; border-radius: 18px; }
  .workspace[data-panels="floating"] .review-shell.open { border: 1px solid var(--workspace-line); border-radius: 18px; }
  .workspace[data-panels="floating"] .workspace-stage.review-open:not(.review-wide) .review-shell { margin-left: 10px; }
  .workspace[data-panels="floating"] .workspace-stage { overflow: visible; }
  .workspace-scenery { position: absolute; z-index: -1; inset: 0; overflow: hidden; pointer-events: none; }
  ::selection { color: var(--workspace-strong); background: var(--workspace-accent-soft); }
  button, input { font: inherit; }
  button:focus-visible, input:focus-visible { outline: 2px solid color-mix(in srgb, var(--workspace-accent) 70%, white); outline-offset: 2px; }
  .window-resize-edge { position: fixed; z-index: 60; margin: 0; padding: 0; border: 0; outline: 0; background: transparent; }
  .edge-north, .edge-south { right: 6px; left: 6px; height: 5px; cursor: ns-resize; }.edge-north { top: 0; }.edge-south { bottom: 0; }
  .edge-east, .edge-west { top: 6px; bottom: 6px; width: 5px; cursor: ew-resize; }.edge-east { right: 0; }.edge-west { left: 0; }
  .edge-northeast, .edge-northwest, .edge-southeast, .edge-southwest { width: 9px; height: 9px; }
  .edge-northeast { top: 0; right: 0; cursor: nesw-resize; }.edge-northwest { top: 0; left: 0; cursor: nwse-resize; }
  .edge-southeast { right: 0; bottom: 0; cursor: nwse-resize; }.edge-southwest { bottom: 0; left: 0; cursor: nesw-resize; }
  .sidebar { min-width: 0; display: grid; grid-template-rows: auto auto auto minmax(0, 1fr); overflow: hidden; border-right: 1px solid var(--workspace-line); border-radius: 0 14px 14px 0; background: var(--workspace-bar, var(--workspace-sidebar)); }
  .brand-header { position: relative; z-index: 24; min-width: 0; padding: 0 13px 11px; display: grid; gap: 1px; border-bottom: 1px solid var(--workspace-line); user-select: none; }
  .brand-top { min-width: 0; height: 52px; display: flex; align-items: center; gap: 10px; cursor: grab; }
  .brand-top:active { cursor: grabbing; }
  .brand-mark { width: 34px; height: 34px; display: grid; place-items: center; flex: 0 0 auto; color: var(--workspace-accent); }
  .brand-copy { min-width: 0; flex: 1; display: grid; opacity: 1; transform: translateX(0); transition: opacity 130ms ease, transform 180ms cubic-bezier(.16, 1, .3, 1); }
  .sidebar-toggle { width: 29px; height: 29px; padding: 0; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 8px; color: var(--workspace-muted); background: transparent; cursor: pointer; transition: color 140ms ease, background 140ms ease; }
  .sidebar-toggle:hover, .sidebar-toggle:focus-visible { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .brand-header strong { color: var(--workspace-strong); font-size: 14px; letter-spacing: -.02em; }
  .brand-header small { color: var(--workspace-muted); font-size: 10px; font-weight: 650; letter-spacing: .01em; }
  .compact-mode, .settings-button, .inspector-button { width: 29px; height: 29px; padding: 0; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 8px; color: color-mix(in srgb, var(--workspace-text) 82%, var(--workspace-muted)); background: transparent; cursor: pointer; transition: color 140ms ease, background 140ms ease; }
  .compact-mode:hover, .settings-button:hover, .settings-button.active { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .inspector-button:hover, .inspector-button.active { color: var(--workspace-accent); background: var(--workspace-subtle); }
  /* The settings pages. */
  .settings-group { min-width: 0; display: grid; gap: 9px; }
  .settings-group > h3 { margin: 0 2px; color: var(--workspace-muted); font-size: 12px; font-weight: 650; }
  .settings-card { min-width: 0; overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 16px; background: var(--settings-card); }
  .settings-loading-hint { margin: 0 2px; color: var(--workspace-muted); font-size: 11.5px; line-height: 1.4; }
  .settings-skel-list { display: grid; gap: 6px; padding: 4px 0 8px; }
  .settings-skel-row { min-height: 48px; display: flex; align-items: center; gap: 10px; border-bottom: 1px solid color-mix(in srgb, var(--workspace-line) 55%, transparent); }
  .settings-skel-row:last-child { border-bottom: 0; }
  .settings-skel-row .lume-skel { animation-delay: var(--skel-delay, 0ms); }
  .settings-skel-copy { flex: 1; min-width: 0; display: grid; gap: 6px; }
  .settings-hint { margin: 0 2px; color: var(--workspace-muted); font-size: 12px; line-height: 1.55; }
  .wallpaper-input { position: absolute; width: 1px; height: 1px; overflow: hidden; opacity: 0; pointer-events: none; }
  .wallpaper-offset-setting { flex-wrap: wrap; }
  .wallpaper-offset-controls { min-width: 0; flex: 1 1 140px; display: grid; gap: 4px; }
  .wallpaper-offset-controls :global(.setting-slider) { width: 100%; }
  .wallpaper-center { height: 30px; padding: 0 11px; border: 1px solid var(--workspace-line); border-radius: 9px; color: var(--workspace-muted); background: transparent; font: inherit; font-size: 11.5px; font-weight: 650; cursor: pointer; }
  .wallpaper-center:hover:not(:disabled) { color: var(--workspace-accent); border-color: color-mix(in srgb, var(--workspace-accent) 38%, var(--workspace-line)); }
  .wallpaper-center:disabled { opacity: .4; cursor: default; }
  .workspace-setting-row { position: relative; width: 100%; box-sizing: border-box; min-width: 0; min-height: 54px; padding: 9px 13px; display: flex; align-items: center; gap: 12px; }
  .settings-card > .workspace-setting-row + .workspace-setting-row, .settings-card > .integration-row + .integration-row, .device-card .workspace-setting-row { border-top: 1px solid var(--workspace-line); }
  .setting-action { height: 30px; padding: 0 12px; flex: 0 0 auto; border: 1px solid var(--workspace-line); border-radius: 9px; color: var(--workspace-strong); background: var(--workspace-raised); font: 650 12px/1 var(--lume-font-ui, Inter, sans-serif); cursor: pointer; transition: color 140ms ease, border-color 140ms ease; }
  .setting-action:hover { border-color: color-mix(in srgb, var(--workspace-accent) 45%, var(--workspace-line)); color: var(--workspace-accent); }
  .composer-triggers-setting { padding-bottom: 5px; }
  .composer-triggers-grid { padding: 2px 13px 13px; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; }
  .composer-trigger-field { min-width: 0; padding: 8px 9px 9px; display: grid; gap: 6px; border: 1px solid var(--workspace-line); border-radius: 11px; }
  .composer-trigger-field > span { overflow: hidden; color: var(--workspace-muted); font-size: 11px; font-weight: 600; text-overflow: ellipsis; white-space: nowrap; }
  .composer-trigger-field > input { width: 100%; min-width: 0; height: 28px; padding: 0 6px; border: 1px solid var(--workspace-line); border-radius: 7px; color: var(--workspace-accent); background: var(--workspace-raised); font: 780 13px/1 var(--lume-font-code, ui-monospace, monospace); text-align: center; }
  .composer-trigger-field > input:focus-visible { outline: 2px solid color-mix(in srgb, var(--workspace-accent) 65%, transparent); outline-offset: 1px; }
  .settings-trigger-error { margin: 0 13px 12px; color: #d85c64; font-size: 11.5px; line-height: 1.4; }
  .workspace-setting-row > span { min-width: 0; flex: 1; display: grid; gap: 2px; }
  .workspace-setting-row > span strong { color: var(--workspace-strong); font-size: 12.5px; font-weight: 650; }.workspace-setting-row > span small { color: var(--workspace-muted); font-size: 11.5px; line-height: 1.35; }
  .workspace-switch { position: relative; width: 38px; height: 22px; flex: 0 0 auto; margin: 0; appearance: none; border: 0; border-radius: 999px; background: color-mix(in srgb, var(--workspace-strong) 20%, transparent); cursor: pointer; transition: background-color 220ms var(--lume-ease-apple); }
  .workspace-switch::after { position: absolute; top: 2.5px; left: 2.5px; width: 17px; height: 17px; border-radius: 999px; background: #fff; box-shadow: 0 1px 4px rgba(10, 22, 16, .24); content: ""; transition: transform 260ms var(--lume-ease-spring), width 160ms var(--lume-ease-apple), background-color 160ms ease; }
  .workspace-switch:active:not(:disabled)::after { width: 20px; }
  .workspace-switch:checked { background: var(--workspace-accent); }
  .workspace-switch:checked::after { background: #fff; transform: translateX(16px); }
  .workspace-switch:checked:active:not(:disabled)::after { transform: translateX(13px); }
  .workspace-switch:disabled { cursor: wait; opacity: .58; }
  .group-label { display: block; margin: 8px 0 5px; color: var(--workspace-faint); font-size: 10px; font-weight: 780; letter-spacing: .07em; text-transform: uppercase; }
  .agent-setup-host { color: var(--workspace-text); }
  .integration-row { min-height: 58px; padding: 9px 13px; display: flex; align-items: center; gap: 10px; }
  .integration-row > span:nth-child(2) { min-width: 0; display: grid; gap: 2px; flex: 1; }
  .integration-row strong, .preferred-agents > strong, .device-card strong { color: var(--workspace-strong); font-size: 12.5px; font-weight: 650; }
  .integration-row small, .device-card small { overflow: hidden; color: var(--workspace-muted); font-size: 11.5px; line-height: 1.35; text-overflow: ellipsis; }
  .integration-icon { width: 34px; height: 34px; display: grid; place-items: center; flex: 0 0 auto; border-radius: 10px; color: var(--workspace-accent); background: color-mix(in srgb, var(--workspace-strong) 6%, transparent); }
  .integration-row button, .inline-actions button, .mobile-pairing-action button, .reset-control button { min-height: 32px; padding: 0 13px; flex: 0 0 auto; border: 1px solid var(--workspace-line); border-radius: 10px; color: var(--workspace-text); background: transparent; font: inherit; font-size: 12px; font-weight: 650; cursor: pointer; transition: color 140ms ease, border-color 140ms ease, background 140ms ease; }
  .integration-row button:hover, .integration-row button.active, .inline-actions button:hover, .mobile-pairing-action button:hover { color: var(--workspace-accent); border-color: color-mix(in srgb, var(--workspace-accent) 35%, var(--workspace-line)); background: var(--workspace-subtle); }
  button.primary { color: var(--workspace-on-accent); border-color: transparent; background: var(--workspace-accent); }
  .diagnostic-list { padding: 6px 0 8px 35px; display: grid; gap: 5px; }
  .diagnostic-list > span { display: grid; grid-template-columns: 6px auto 1fr; align-items: center; gap: 5px; color: var(--workspace-muted); font-size: 11.5px; }
  .diagnostic-list i { width: 5px; height: 5px; border-radius: 50%; background: #c38b3e; }
  .diagnostic-list b { color: var(--workspace-text); font-weight: 700; }
  .inline-actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; }
  .shortcut-button { padding: 7px 10px; border: 1px solid var(--workspace-line); border-radius: 9px; color: var(--workspace-accent); background: var(--workspace-subtle); font: 700 11.5px/1.2 var(--lume-font-code, ui-monospace, monospace); cursor: pointer; transition: border-color 140ms ease; }
  .shortcut-button:hover { border-color: var(--workspace-accent); }
  .preferred-agents { padding: 0 2px; display: grid; gap: 9px; }
  .preferred-agents > span { display: flex; flex-wrap: wrap; gap: 7px; }
  .preferred-agents button { min-height: 32px; padding: 0 11px; display: inline-flex; align-items: center; gap: 6px; border: 1px solid var(--workspace-line); border-radius: 10px; color: var(--workspace-muted); background: transparent; font: inherit; font-size: 12px; cursor: pointer; }
  .preferred-agents button.active { color: var(--workspace-accent); border-color: color-mix(in srgb, var(--workspace-accent) 40%, transparent); background: var(--workspace-accent-soft); }
  .settings-empty { margin: 0 2px; color: var(--workspace-muted); font-size: 12px; line-height: 1.5; }
  .mobile-pairing-action { display: grid; }
  .mobile-pairing-action button { min-height: 38px; border-color: transparent; border-radius: 12px; color: var(--workspace-on-accent); background: var(--workspace-accent); font-size: 12.5px; }
  .mobile-pairing-action button:hover { color: var(--workspace-raised); background: color-mix(in srgb, var(--workspace-accent) 88%, var(--workspace-strong)); }
  .pairing-qr { padding: 13px; display: flex; align-items: center; gap: 15px; border: 1px solid var(--workspace-line); border-radius: 16px; background: var(--settings-card); }
  .pairing-qr :global(.qr) { width: 112px; height: 112px; border-radius: 10px; }
  .pairing-qr span { display: grid; gap: 4px; }
  .pairing-qr strong { color: var(--workspace-strong); font: 750 15px var(--lume-font-code, ui-monospace, monospace); letter-spacing: .04em; }
  .pairing-qr small { color: var(--workspace-muted); font-size: 11.5px; }
  .device-card { overflow: hidden; border: 1px solid var(--workspace-line); border-radius: 16px; background: var(--settings-card); }
  .device-card header { padding: 11px 13px; display: flex; align-items: center; gap: 10px; }
  .device-card header span { min-width: 0; display: grid; gap: 2px; flex: 1; }
  .device-card header button { padding: 6px 4px; border: 0; color: #c56a66; background: transparent; font: inherit; font-size: 12px; font-weight: 650; cursor: pointer; }
  .reset-control { min-height: 32px; display: flex; align-items: center; justify-content: center; gap: 8px; }
  .reset-control > span { margin-right: auto; color: var(--workspace-muted); font-size: 12px; }
  .reset-control button { border-color: transparent; color: var(--workspace-muted); }
  .reset-control button:hover { color: var(--workspace-strong); background: var(--settings-card); }
  .reset-control .danger, .reset-control .danger:hover { color: #d0625d; border-color: rgba(208, 98, 93, .4); }
  .shortcut-scrim { position: fixed; z-index: 60; inset: 0; display: grid; place-items: center; background: rgba(5, 11, 8, .45); backdrop-filter: blur(4px); }
  .shortcut-dialog { width: min(310px, calc(100vw - 36px)); padding: 20px; display: grid; justify-items: center; gap: 15px; border: 1px solid var(--workspace-line); border-radius: 15px; outline: none; color: var(--workspace-text); background: var(--workspace-raised); box-shadow: 0 20px 60px rgba(0, 0, 0, .25); }.shortcut-dialog > strong { color: var(--workspace-strong); font-size: 12px; }.shortcut-dialog > kbd { min-width: 160px; padding: 10px; border: 1px solid var(--workspace-line); border-radius: 8px; color: var(--workspace-accent); background: var(--workspace-subtle); font: 750 10px var(--lume-font-code, ui-monospace, monospace); text-align: center; }.shortcut-dialog > span { display: flex; gap: 7px; }.shortcut-dialog button { min-height: 30px; padding: 0 11px; border: 1px solid var(--workspace-line); border-radius: 8px; color: var(--workspace-muted); background: transparent; font-size: 10px; font-weight: 730; cursor: pointer; }.shortcut-dialog button.primary { color: var(--workspace-on-accent); background: var(--workspace-accent); }
  .integration-warning-dialog { width: min(440px, calc(100vw - 36px)); padding: 22px; display: grid; justify-items: start; gap: 12px; border: 1px solid var(--workspace-line); border-radius: 16px; color: var(--workspace-text); background: var(--workspace-raised); box-shadow: 0 20px 60px rgba(0, 0, 0, .28); }
  .integration-warning-icon { width: 38px; height: 38px; display: grid; place-items: center; border: 1px solid var(--workspace-line); border-radius: 11px; color: var(--workspace-accent); background: var(--workspace-subtle); }
  .integration-warning-dialog > strong { color: var(--workspace-strong); font-size: 14px; }
  .integration-warning-dialog > p { margin: 0; color: var(--workspace-muted); font-size: 11px; line-height: 1.55; }
  .integration-warning-dialog > span { width: 100%; display: flex; justify-content: flex-end; gap: 7px; padding-top: 4px; }
  .integration-warning-dialog button { min-height: 32px; padding: 0 12px; border: 1px solid var(--workspace-line); border-radius: 8px; color: var(--workspace-muted); background: transparent; font-size: 10px; font-weight: 730; cursor: pointer; }
  .integration-warning-dialog button.primary { border-color: transparent; color: var(--workspace-on-accent); background: var(--workspace-accent); }
  .header-selectors { min-width: 0; display: flex; align-items: center; gap: 5px; }
  .header-selectors.expanded { flex-wrap: wrap; }
  .header-utilities { margin-left: auto; display: flex; align-items: center; gap: 5px; }
  .header-selectors.expanded .header-utilities { width: 100%; justify-content: flex-end; }
  .header-selectors.expanded { animation: layout-editor-arrive 160ms cubic-bezier(.16, 1, .3, 1) both; }
  .session-heading { position: relative; z-index: 20; padding: 13px 15px 8px; display: flex; align-items: center; gap: 7px; color: var(--workspace-muted); }
  .session-heading strong { flex: 1; color: var(--workspace-strong); font-size: 10px; font-weight: 720; }
  .session-heading span { font-size: 10px; font-variant-numeric: tabular-nums; }
  .search-inline { min-width: 0; height: 30px; padding: 0 8px; display: flex; align-items: center; gap: 6px; flex: 1; border: 1px solid var(--workspace-line); border-radius: 8px; color: var(--workspace-faint); background: var(--workspace-raised); animation: layout-editor-arrive 160ms cubic-bezier(.16, 1, .3, 1) both; }
  .search-inline:focus-within { border-color: var(--workspace-accent); }
  .search-inline input { min-width: 0; width: 100%; border: 0; outline: 0; color: var(--workspace-strong); background: transparent; font-size: 10px; }
  .search-inline input::placeholder { color: var(--workspace-faint); }
  .search-inline button { width: 22px; height: 22px; padding: 0; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 5px; color: var(--workspace-muted); background: transparent; cursor: pointer; }
  .search-inline button:hover { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .search-toggle { width: 26px; height: 26px; padding: 0; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 7px; color: var(--workspace-muted); background: transparent; cursor: pointer; }
  .search-toggle:hover, .search-toggle.active { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .palette-trigger { height: 22px; padding: 0 6px; border: 1px solid var(--workspace-line); border-radius: 6px; display: inline-flex; align-items: center; background: var(--workspace-subtle); color: var(--workspace-muted); cursor: pointer; transition: color 130ms ease, border-color 130ms ease, background-color 130ms ease; }
  .palette-trigger kbd { font-family: inherit; font-size: 9.5px; font-weight: 700; letter-spacing: 0.01em; }
  .palette-trigger:hover { color: var(--workspace-accent); border-color: color-mix(in srgb, var(--workspace-accent) 42%, var(--workspace-line)); background: color-mix(in srgb, var(--workspace-accent) 10%, var(--workspace-subtle)); }
  .session-launcher { position: relative; }
  .heading-fold { min-width: 0; max-width: 220px; display: flex; align-items: center; gap: 4px; overflow: hidden; white-space: nowrap; transition: max-width 220ms cubic-bezier(.16, 1, .3, 1), opacity 160ms ease; }
  .heading-actions { margin-left: auto; max-width: 120px; display: flex; align-items: center; gap: 2px; transition: max-width 220ms cubic-bezier(.16, 1, .3, 1), opacity 160ms ease, transform 220ms cubic-bezier(.16, 1, .3, 1); }
  .session-heading.searching .heading-fold { max-width: 0; opacity: 0; }
  .session-heading.searching .heading-actions { max-width: 0; margin-left: 0; overflow: hidden; opacity: 0; transform: translateX(8px); pointer-events: none; }
  .heading-icon { width: 26px; height: 26px; padding: 0; display: grid; place-items: center; flex: 0 0 auto; border: 0; border-radius: 7px; color: var(--workspace-muted); background: transparent; cursor: pointer; transition: color 120ms ease, background-color 120ms ease; }
  .heading-icon:hover:not(:disabled) { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .heading-icon.spinning :global(svg) { animation: heading-spin 700ms linear infinite; }
  @keyframes heading-spin { to { transform: rotate(360deg); } }
  .session-launcher > button { width: 26px; height: 26px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 7px; color: var(--workspace-muted); background: transparent; cursor: pointer; transition: color 120ms ease, background-color 120ms ease, transform 120ms cubic-bezier(.16, 1, .3, 1); }
  .session-launcher > button:hover, .session-launcher > button.active { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .session-launcher > button:active { transform: scale(.94); }
  .session-launcher > button :global(svg) { transition: transform 180ms cubic-bezier(.16, 1, .3, 1); }
  .session-launcher > button.active :global(svg) { transform: rotate(45deg); }
  .session-launcher-popover { position: fixed; z-index: 1000; box-sizing: border-box; padding: 10px; overflow-y: auto; border: 1px solid var(--workspace-menu-line, var(--workspace-line)); border-radius: 13px; color: var(--workspace-text); background: color-mix(in srgb, var(--workspace-raised) 92%, transparent); backdrop-filter: blur(18px) saturate(150%); -webkit-backdrop-filter: blur(18px) saturate(150%); box-shadow: 0 18px 46px var(--workspace-menu-shade, rgba(8, 18, 13, .22)); }
  .session-launcher-popover > strong { display: block; margin: 1px 3px 9px; color: var(--workspace-strong); font-size: 10px; }
  .launcher-agent { border-top: 1px solid var(--workspace-line); }
  .launcher-agent-row { min-height: 44px; display: flex; align-items: center; gap: 5px; }
  .launcher-agent-row > span { min-width: 0; flex: 1; overflow: hidden; color: var(--workspace-strong); font-size: 10px; font-weight: 690; text-overflow: ellipsis; white-space: nowrap; }
  .launcher-agent-row button { box-sizing: border-box; min-width: 64px; min-height: 27px; padding: 0 7px; display: inline-flex; align-items: center; justify-content: center; border: 0; border-radius: 6px; color: var(--workspace-accent); background: var(--workspace-subtle); font-size: 10px; font-weight: 720; cursor: pointer; transition: color 120ms ease, background-color 120ms ease, transform 120ms cubic-bezier(.16, 1, .3, 1); }
  .launcher-agent-row button:not(:disabled):active { transform: scale(.96); }
  .launcher-agent-row button:focus-visible, .launcher-resume-list button:focus-visible { outline: 2px solid color-mix(in srgb, var(--workspace-accent) 48%, transparent); outline-offset: 2px; }
  .launcher-agent-row button:disabled { opacity: .45; cursor: default; }
  .launcher-agent-row button.active { background: var(--workspace-accent-soft); }
  .launcher-agent-row button.loading { color: var(--workspace-accent); background: var(--workspace-accent-soft); opacity: .92; }
  .launcher-button-content { display: inline-flex; align-items: center; justify-content: center; gap: 5px; white-space: nowrap; }
  .launcher-spinner { width: 9px; height: 9px; flex: 0 0 auto; border: 1.4px solid currentColor; border-right-color: transparent; border-radius: 50%; animation: session-launcher-spin 720ms linear infinite; }
  @keyframes session-launcher-spin { to { transform: rotate(360deg); } }
  .launcher-resume-list { max-height: 180px; padding: 0 0 7px 21px; overflow-y: auto; }
  .launcher-resume-list button { width: 100%; min-height: 39px; padding: 5px 7px; display: flex; align-items: center; justify-content: space-between; gap: 8px; border: 0; border-radius: 7px; color: var(--workspace-text); background: transparent; text-align: left; cursor: pointer; transition: background-color 120ms ease, transform 120ms cubic-bezier(.16, 1, .3, 1); }
  .launcher-resume-list button:hover { background: var(--workspace-subtle); }
  .launcher-resume-list button:disabled { opacity: .45; cursor: default; }
  .launcher-resume-list button.loading { background: var(--workspace-accent-soft); opacity: .9; }
  .launcher-session-copy { min-width: 0; display: grid; gap: 2px; }
  .launcher-resume-list strong { overflow: hidden; color: var(--workspace-strong); font-size: 10px; text-overflow: ellipsis; white-space: nowrap; }
  .launcher-resume-list small { overflow: hidden; color: var(--workspace-muted); font-size: 10px; text-overflow: ellipsis; white-space: nowrap; }
  .launcher-resume-skel { padding: 3px 0; display: grid; gap: 4px; }
  .launcher-resume-skel-row { min-height: 36px; padding: 6px 7px; display: grid; align-content: center; gap: 5px; border-radius: 7px; }
  .launcher-resume-skel-row .lume-skel { animation-delay: var(--skel-delay, 0ms); }
  .session-launcher-popover p { margin: 8px 3px; color: var(--workspace-muted); font-size: 10px; line-height: 1.45; }
  .session-filters { margin: 0 11px 10px; padding: 3px; display: grid; grid-template-columns: minmax(0, .7fr) minmax(0, 1fr) minmax(0, 1.4fr); border: 1px solid var(--workspace-line); border-radius: 9px; background: color-mix(in srgb, var(--workspace-sidebar) 76%, var(--workspace-bg)); }
  .session-filters button { min-width: 0; height: 25px; padding: 0 5px; overflow: hidden; border: 0; border-radius: 6px; color: var(--workspace-muted); background: transparent; font-size: 10px; font-weight: 700; text-overflow: ellipsis; white-space: nowrap; cursor: pointer; transition: color 140ms ease, background 140ms ease, transform 180ms cubic-bezier(.16, 1, .3, 1); }
  .session-filters button:hover { color: var(--workspace-strong); }
  .session-filters button.active { color: var(--workspace-accent); background: var(--workspace-raised); box-shadow: 0 1px 3px rgba(26, 42, 34, .08); }
  .session-filters button:active { transform: scale(.97); }
  .group-heading { margin: 9px 0 3px; padding: 2px 4px 2px 2px; display: flex; align-items: center; gap: 4px; border-radius: 8px; color: var(--workspace-faint); transition: background 120ms ease; }
  .group-heading { cursor: grab; }
  .group-heading.dragging-section { opacity: .45; }
  .group-heading.reorder-before { box-shadow: 0 -2px 0 var(--workspace-accent); }
  .group-heading.reorder-after { box-shadow: 0 2px 0 var(--workspace-accent); }
  .group-heading.drop-target { background: var(--workspace-accent-soft); outline: 1px dashed var(--workspace-accent); }
  .group-toggle { min-width: 0; height: 24px; padding: 0 6px 0 2px; flex: 1; display: flex; align-items: center; gap: 6px; border: 0; border-radius: 6px; color: var(--workspace-muted); background: transparent; font: inherit; text-align: left; cursor: pointer; }
  .group-toggle strong { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--workspace-strong); font-size: 10px; font-weight: 720; }
  .group-count, .group-label + small { margin-left: 2px; padding-right: 4px; color: var(--workspace-muted); font-size: 10px; font-variant-numeric: tabular-nums; }
  .group-label { flex: 1; }
  .group-chevron { display: grid; transition: transform 160ms ease; }
  .group-heading.collapsed .group-chevron { transform: rotate(-90deg); }
  .group-label { padding: 0 6px; font-size: 10px; font-weight: 720; letter-spacing: .04em; text-transform: uppercase; }
  .group-actions { display: flex; opacity: 0; transition: opacity 120ms ease; }
  .group-heading:hover .group-actions, .group-actions:focus-within { opacity: 1; }
  .group-actions button { width: 22px; height: 22px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 6px; color: var(--workspace-muted); background: transparent; cursor: pointer; }
  .group-actions button:hover { color: var(--workspace-accent); background: var(--workspace-subtle); }
  .group-actions button.confirm { color: #c0554f; background: color-mix(in srgb, #c0554f 14%, transparent); }
  .group-rename { flex: 1; min-width: 0; }
  .group-rename input { box-sizing: border-box; width: 100%; height: 24px; padding: 0 7px; border: 1px solid var(--workspace-accent); border-radius: 6px; outline: 0; color: var(--workspace-strong); background: var(--workspace-raised); font: inherit; font-size: 11px; }
  .session-context-zoom { min-height: 36px; padding: 2px 6px 2px 9px; display: flex; align-items: center; justify-content: space-between; gap: 10px; color: var(--workspace-text); font-size: 11px; font-weight: 600; }
  .zoom-stepper { width: 122px; padding: 3px; display: grid; grid-template-columns: 28px 1fr 28px; align-items: center; gap: 2px; border: 1px solid var(--workspace-line); border-radius: 9px; background: var(--workspace-subtle); }
  .zoom-stepper output { color: var(--workspace-strong); font-size: 11px; font-weight: 700; text-align: center; font-variant-numeric: tabular-nums; }
  .zoom-stepper button { width: 28px; height: 26px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 7px; color: var(--workspace-muted); background: transparent; font-size: 15px; cursor: pointer; }
  .zoom-stepper button:hover:not(:disabled) { color: var(--workspace-accent); background: var(--workspace-raised); }
  .zoom-stepper button:disabled { opacity: .35; cursor: default; }
  .session-context-groups { margin: 2px 0; padding: 4px 0; display: grid; border-block: 1px solid var(--workspace-line); }
  .session-context-groups > small { padding: 2px 9px 3px; color: var(--workspace-faint); font-size: 10px; font-weight: 700; text-transform: uppercase; letter-spacing: .05em; }
  .session-context-groups .current { color: var(--workspace-accent); }
  .session-context-workflows > small { display: none; }
  .session-context-workflows .submenu-chevron { margin-left: auto; display: inline-flex; color: var(--workspace-faint); transition: transform 160ms ease; }
  .session-context-workflows .submenu-chevron.open { transform: rotate(180deg); }
  .session-context-workflows .workflow-target { padding-left: 24px; }
  .session-context-workflows .workflow-target-name { min-width: 0; flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .session-context-workflows .workflow-target small { color: var(--workspace-faint); font-size: 10px; }
  .session-list.releasing { box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--workspace-accent) 35%, transparent); }
  .session-list { min-height: 0; padding: 0 8px 14px; overflow-y: auto; scrollbar-width: thin; scrollbar-color: var(--workspace-scroll-thumb) transparent; }
  .session-row { position: relative; display: flex; align-items: stretch; border-radius: 10px; cursor: grab; transition: background 140ms ease, opacity 140ms ease, transform 180ms cubic-bezier(.16, 1, .3, 1); }
  .session-tree-item { position: relative; min-width: 0; margin-bottom: 2px; border-radius: 10px; transition: background 140ms ease; }
  .session-tree-item.focused { background: var(--workspace-accent-soft); }
  .session-tree-item.focused::before { position: absolute; top: 13px; bottom: 13px; left: 0; width: 1px; border-radius: 1px; background: var(--workspace-accent); content: ""; }
  .session-tree-item.secondary-selected { background: color-mix(in srgb, var(--workspace-accent-soft) 42%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--workspace-accent) 25%, transparent); }
  .session-tree-item.connected { border: 1px solid color-mix(in srgb, var(--workspace-accent) 25%, transparent); background: color-mix(in srgb, var(--workspace-accent-soft) 72%, var(--workspace-sidebar)); box-shadow: none; }
  .session-tree-item.connected-above { border-top: 0; border-top-left-radius: 0; border-top-right-radius: 0; }
  .session-tree-item.connected-below { margin-bottom: 0; border-bottom: 0; border-bottom-left-radius: 0; border-bottom-right-radius: 0; }
  .session-tree-item.connected.focused { background: color-mix(in srgb, var(--workspace-accent-soft) 72%, var(--workspace-sidebar)); }
  .session-row:hover { background: var(--workspace-subtle); }
  .session-row:active { cursor: grabbing; }
  .session-row.dragging { opacity: .48; transform: scale(.98); }
  .session-tree-item.focused .session-row:hover { background: color-mix(in srgb, var(--workspace-accent) 7%, transparent); }
  .session-tree-item.secondary-selected .session-row:hover { background: color-mix(in srgb, var(--workspace-accent) 5%, transparent); }
  .session-select { min-width: 0; min-height: 62px; padding: 9px 4px 9px 10px; display: flex; align-items: flex-start; gap: 9px; flex: 1; border: 0; color: inherit; background: transparent; text-align: left; cursor: inherit; }
  .session-icon { position: relative; width: 34px; height: 34px; display: grid; place-items: center; flex: 0 0 auto; color: var(--workspace-accent); }
  .session-icon :global(.thread-avatar) { transition: transform 230ms cubic-bezier(.16, 1, .3, 1); }
  .session-status-dot { position: absolute; top: 0; right: 0; width: 9px; height: 9px; box-sizing: border-box; border: 2px solid var(--workspace-sidebar); border-radius: 50%; background: #8a9891; opacity: 0; transform: scale(.55); pointer-events: none; transition: opacity 130ms ease, transform 180ms cubic-bezier(.16, 1, .3, 1); }
  .session-copy { min-width: 0; display: grid; gap: 2px; flex: 1; opacity: 1; transform: translateX(0); transition: opacity 120ms ease, transform 180ms cubic-bezier(.16, 1, .3, 1); }
  .session-copy strong, .session-copy small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .session-title-row { min-width: 0; display: flex; align-items: center; gap: 6px; }
  .session-title-row strong { min-width: 0; flex: 0 1 auto; }
  .source-label { flex: 0 0 auto; display: inline-flex; align-items: center; gap: 3px; padding: 2px 5px; border-radius: 999px; color: var(--workspace-muted); background: color-mix(in srgb, var(--workspace-muted) 11%, transparent); font-size: 8px; font-weight: 720; letter-spacing: .045em; line-height: 1.25; text-transform: uppercase; }
  .workflow-role-mark { width: 15px; height: 15px; flex: 0 0 auto; display: grid; place-items: center; color: var(--workspace-muted); }
  .workflow-row { position: relative; min-width: 0; margin-bottom: 2px; display: flex; align-items: center; border-radius: 10px; transition: background 140ms ease; }
  .workflow-row:hover { background: var(--workspace-subtle); }
  .workflow-row.opened { background: color-mix(in srgb, var(--workspace-accent-soft) 42%, transparent); }
  .workflow-row-select { min-width: 0; min-height: 56px; padding: 8px 4px 8px 10px; display: flex; align-items: center; gap: 9px; flex: 1; border: 0; border-radius: inherit; color: inherit; background: transparent; text-align: left; cursor: pointer; }
  .workflow-row-select:focus-visible, .workflow-row-actions button:focus-visible { outline: 2px solid var(--workspace-accent); outline-offset: -2px; }
  /* Up to three avatars overlap from left to right, the first on top, like the order of the chain. */
  .workflow-avatars { position: relative; width: 52px; height: 34px; flex: 0 0 auto; }
  .workflow-avatar { position: absolute; top: 4px; left: calc(var(--stack) * 13px); z-index: calc(4 - var(--stack)); width: 26px; height: 26px; display: grid; place-items: center; border-radius: 27%; box-shadow: 0 0 0 2px var(--workspace-sidebar); }
  .workflow-avatar-more { top: auto; bottom: -1px; left: auto; right: -3px; z-index: 5; width: auto; min-width: 16px; height: 14px; padding: 0 3px; box-sizing: border-box; border-radius: 999px; color: var(--workspace-strong); background: var(--workspace-raised); font-size: 8px; font-weight: 750; line-height: 1; font-variant-numeric: tabular-nums; }
  .workflow-row-dot { position: absolute; top: 1px; left: -3px; z-index: 6; width: 9px; height: 9px; box-sizing: border-box; border: 2px solid var(--workspace-sidebar); border-radius: 50%; background: #8a9891; }
  .workflow-row-dot.tone-running, .workflow-row-state.tone-running i { background: #4d99cc; animation: live-pulse 1.8s steps(3) infinite; }
  .workflow-row-dot.tone-approval, .workflow-row-state.tone-approval i, .workflow-row-dot.tone-paused, .workflow-row-state.tone-paused i, .session-workflow-dot.tone-approval, .session-workflow-dot.tone-paused { background: #d6a441; }
  .workflow-row-dot.tone-ready, .workflow-row-state.tone-ready i, .session-workflow-dot.tone-ready { background: var(--workspace-accent); }
  .workflow-row-dot.tone-failed, .workflow-row-state.tone-failed i, .session-workflow-dot.tone-failed { background: #c86662; }
  .workflow-row-dot.tone-done, .workflow-row-state.tone-done i, .session-workflow-dot.tone-done { background: #4daa77; }
  .session-workflow-dot.tone-running { background: #4d99cc; animation: live-pulse 1.8s steps(3) infinite; }
  .workflow-row-state.tone-idle i, .workflow-row-dot.tone-idle { display: none; }
  .workflow-row-actions { display: flex; align-items: center; gap: 1px; padding-right: 5px; }
  .workflow-row-actions button { width: 24px; height: 24px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 7px; color: var(--workspace-muted); background: transparent; cursor: pointer; }
  .workflow-row-actions button:hover:not(:disabled) { color: var(--workspace-accent); background: color-mix(in srgb, var(--workspace-accent) 9%, transparent); }
  .workflow-row-actions button:disabled { opacity: .4; cursor: default; }
  .workflow-row-more { opacity: 0; transition: opacity 120ms ease; }
  .workflow-row:hover .workflow-row-more, .workflow-row-more:focus-visible, .workflow-row-more[aria-expanded="true"] { opacity: 1; }
  .workflow-row-toggle :global(.lume-icon) { transition: transform 180ms cubic-bezier(.16, 1, .3, 1); }
  .workflow-row:not(.expanded) .workflow-row-toggle :global(.lume-icon) { transform: rotate(-90deg); }
  /* The chats of a workflow hang from its row, with a guide line along their left edge. */
  .session-tree-item.nested { margin-left: 16px; }
  .session-tree-item.nested::after { position: absolute; top: 0; bottom: 0; left: -8px; width: 1px; background: var(--workspace-line); content: ""; pointer-events: none; }
  .session-tree-item.nested .session-select { min-height: 54px; padding-top: 7px; padding-bottom: 7px; }
  .session-workflow-dot { position: absolute; left: 0; bottom: 0; width: 9px; height: 9px; box-sizing: border-box; border: 2px solid var(--workspace-sidebar); border-radius: 50%; background: #8a9891; display: none; pointer-events: none; }
  .workspace.sidebar-collapsed .session-workflow-dot { display: block; }
  .workspace.sidebar-collapsed .workflow-row { height: 44px; }
  .workspace.sidebar-collapsed .workflow-row-select { min-height: 44px; padding: 5px 2px; justify-content: center; }
  /* Collapsed, the avatars gather into a small cluster the size of one chat avatar. */
  .workspace.sidebar-collapsed .workflow-avatars { width: 34px; }
  .workspace.sidebar-collapsed .workflow-avatar { top: 0; left: 0; width: 20px; height: 20px; }
  .workspace.sidebar-collapsed .workflow-avatar :global(.thread-avatar) { transform: scale(.77); }
  .workspace.sidebar-collapsed .workflow-avatar:nth-child(2) { left: 14px; }
  .workspace.sidebar-collapsed .workflow-avatar:nth-child(3) { top: 14px; left: 7px; }
  .workspace.sidebar-collapsed .workflow-avatar-more { top: auto; left: auto; width: auto; height: 14px; }
  .workspace.sidebar-collapsed .session-tree-item.nested { margin-left: 0; }
  .workspace.sidebar-collapsed .session-tree-item.nested::after { left: 1px; top: 6px; bottom: 6px; }
  .session-copy strong { color: var(--workspace-strong); font-size: 11px; font-weight: 720; letter-spacing: -.01em; }
  .session-copy small { color: var(--workspace-muted); font-size: 10px; line-height: 1.3; }
  .session-copy .session-meta { display: flex; align-items: center; gap: 4px; }
  .session-meta span { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .session-meta .session-fork { flex: 0 0 auto; min-width: auto; display: inline-flex; color: var(--workspace-accent); }
  .session-environment-marker { position: absolute; right: 8px; bottom: 5px; z-index: 2; }
  .workspace.sidebar-collapsed .session-environment-marker { right: 0; bottom: 0; }
  .session-copy em { display: flex; align-items: center; gap: 5px; color: var(--workspace-muted); font-size: 10px; font-style: normal; font-weight: 650; }
  .session-copy em i { width: 5px; height: 5px; border-radius: 50%; background: #8a9891; }
  .session-copy em.status-running i { background: #4d99cc; }.session-copy em.status-completed i { background: #4daa77; }.session-copy em.status-permission_required i { background: #d6a441; }.session-copy em.status-failed i { background: #c86662; }
  .session-copy em.status-running i { animation: live-pulse 1.8s steps(3) infinite; }
  .session-copy em.status-subagents i { background: var(--workspace-accent); }
  .subagent-toggle { min-width: 22px; margin: auto 1px auto auto; display: flex; align-items: center; justify-content: center; gap: 2px; flex: 0 0 auto; color: var(--workspace-muted); font-size: 10px; font-weight: 750; pointer-events: none; }
  .session-select:hover .subagent-toggle, .subagent-toggle.open { color: var(--workspace-accent); }
  .subagent-toggle :global(.lume-icon) { transition: transform 160ms cubic-bezier(.16, 1, .3, 1); }.subagent-toggle.open :global(.lume-icon) { transform: rotate(180deg); }
  /* One line leaves from under the parent's avatar; each subagent grows a branch off it, and past ten the list scrolls. */
  .subagent-list-shell { display: grid; grid-template-rows: 0fr; transition: grid-template-rows 220ms cubic-bezier(.16, 1, .3, 1), margin-top 220ms cubic-bezier(.16, 1, .3, 1); }.subagent-list-shell.open { grid-template-rows: 1fr; margin-top: -17px; }
  .subagent-list { --subagent-line: color-mix(in srgb, var(--workspace-muted) 45%, transparent); min-height: 0; max-height: calc(16px + 10 * 35px); margin: 0 8px 3px 0; overflow-x: hidden; overflow-y: auto; scrollbar-width: none; pointer-events: none; }
  .subagent-list::-webkit-scrollbar { display: none; }
  .subagent-track { position: relative; padding-top: 16px; }
  .subagent-track::before { position: absolute; top: 0; left: 26px; height: 16px; width: 2px; border-radius: 1px; background: var(--subagent-line); content: ""; transform-origin: top; animation: subagent-rail-grow 300ms cubic-bezier(.16, 1, .3, 1) both; }
  .subagent-row { position: relative; height: 35px; padding: 0 6px 0 44px; display: flex; align-items: center; gap: 7px; color: var(--workspace-muted); pointer-events: auto; }
  .subagent-list-shell.open .subagent-row { animation: subagent-enter 240ms cubic-bezier(.16, 1, .3, 1) 120ms both; }
  .subagent-branch { position: absolute; top: 0; left: 26px; box-sizing: border-box; width: 15px; height: 50%; border-bottom: 2px solid var(--subagent-line); border-left: 2px solid var(--subagent-line); border-bottom-left-radius: 9px; transform-origin: top left; animation: subagent-branch-in 300ms cubic-bezier(.16, 1, .3, 1) 40ms both; }
  .subagent-row:not(:last-child)::after { position: absolute; top: 50%; bottom: 0; left: 26px; border-left: 2px solid var(--subagent-line); content: ""; transform-origin: top; animation: subagent-rail-grow 280ms cubic-bezier(.16, 1, .3, 1) 160ms both; }
  .child-session-row { border-radius: 8px; }
  .child-session-row:hover, .child-session-row.selected { background: color-mix(in srgb, var(--workspace-text) 6%, transparent); }
  .child-session-open { min-width: 0; height: 100%; flex: 1; padding: 0; display: flex; align-items: center; gap: 7px; border: 0; border-radius: 8px; color: inherit; background: transparent; font: inherit; text-align: left; cursor: pointer; }
  .child-session-open:focus-visible { outline: 2px solid var(--workspace-accent, #4d99cc); outline-offset: -2px; }
  .subagent-copy small :global(.brand-icon) { vertical-align: -1px; }
  .subagent-avatar { position: relative; width: 24px; height: 24px; display: grid; place-items: center; flex: 0 0 auto; }
  .subagent-copy { min-width: 0; display: grid; gap: 1px; }.subagent-copy strong { max-width: 165px; overflow: hidden; color: var(--workspace-text); font-size: 10px; font-weight: 690; text-overflow: ellipsis; white-space: nowrap; }.subagent-copy small { color: var(--workspace-faint); font-size: 10px; }.subagent-copy small.status-running { color: #4d99cc; }.subagent-copy small.status-failed { color: #c86662; }
  .internal-heading { margin: 14px 7px 5px; padding-top: 11px; display: flex; align-items: center; gap: 7px; border-top: 1px solid var(--workspace-line); color: var(--workspace-faint); font-size: 10px; font-weight: 750; letter-spacing: .02em; }.internal-heading span { flex: 1; }.internal-heading small { color: var(--workspace-muted); font-size: 10px; }
  .internal-row { min-width: 0; min-height: 49px; padding: 7px 9px; display: flex; align-items: center; gap: 9px; border-radius: 9px; color: var(--workspace-muted); background: var(--workspace-subtle); }.internal-row .session-copy { gap: 3px; }.internal-live { width: 6px; height: 6px; flex: 0 0 auto; border-radius: 50%; background: var(--workspace-accent); }
  .no-results { margin: 36px 20px; color: var(--workspace-muted); font-size: 10px; text-align: center; }
  .session-skeleton { min-height: 62px; margin-bottom: 4px; padding: 9px 10px; display: flex; align-items: flex-start; gap: 9px; border-radius: 10px; }
  .session-skeleton .lume-skel { animation-delay: var(--skel-delay, 0ms); }
  .session-skeleton-avatar { width: 34px; height: 34px; flex: 0 0 auto; border-radius: 10px; }
  .session-skeleton-copy { flex: 1; min-width: 0; padding-top: 2px; display: grid; gap: 6px; }
  .session-context-menu { position: fixed; z-index: 29; width: min(214px, calc(100vw - 16px)); max-height: calc(100vh - 16px); box-sizing: border-box; padding: 8px; display: grid; gap: 7px; overflow-y: auto; border: 1px solid var(--workspace-menu-line, var(--workspace-line)); border-radius: 13px; color: var(--workspace-text); background: color-mix(in srgb, var(--workspace-raised) 92%, transparent); backdrop-filter: blur(18px) saturate(150%); -webkit-backdrop-filter: blur(18px) saturate(150%); box-shadow: 0 14px 40px var(--workspace-menu-shade, rgba(6, 19, 11, .22)); animation: session-menu-in 150ms var(--lume-ease-apple) both; }
  .session-context-menu > strong { padding: 3px 5px 5px; overflow: hidden; color: var(--workspace-strong); font-size: 10px; text-overflow: ellipsis; white-space: nowrap; }
  .session-context-menu p { margin: 0; padding: 0 5px; color: var(--workspace-muted); font-size: 10px; line-height: 1.5; }
  .session-context-rename { display: grid; gap: 7px; }
  .session-context-rename label { padding: 0 2px; color: var(--workspace-muted); font-size: 10px; font-weight: 700; }
  .session-context-rename input { width: 100%; min-width: 0; height: 33px; padding: 0 9px; border: 1px solid var(--workspace-line); border-radius: 8px; outline: 0; color: var(--workspace-strong); background: var(--workspace-subtle); font-size: 10px; }
  .session-context-rename input:focus { border-color: color-mix(in srgb, var(--workspace-accent) 55%, var(--workspace-line)); box-shadow: 0 0 0 2px var(--workspace-accent-soft); }
  .session-context-command, .session-context-actions button { min-height: 32px; padding: 0 9px; border: 0; border-radius: 8px; color: var(--workspace-text); background: transparent; font-size: 10px; cursor: pointer; }
  .session-context-command { display: flex; align-items: center; gap: 8px; text-align: left; transition: color 130ms ease, background 130ms ease, transform 130ms cubic-bezier(.16, 1, .3, 1); }
  .session-context-command:hover, .session-context-actions button:hover { color: var(--workspace-strong); background: var(--workspace-line); }
  .session-context-command.danger-command { color: #b45c58; }
  .session-context-command:disabled { opacity: .55; cursor: wait; transform: none; }
  .session-context-actions { display: flex; gap: 5px; }
  .session-context-actions button { flex: 1; }
  .session-context-actions .danger { color: #b45c58; background: color-mix(in srgb, #b45c58 12%, var(--workspace-raised)); }
  .session-context-actions .danger:hover { background: color-mix(in srgb, #b45c58 20%, var(--workspace-raised)); }
  .session-context-actions .primary { color: var(--workspace-on-accent); background: var(--workspace-accent); }
  .session-context-actions .primary:hover { color: var(--workspace-raised); background: color-mix(in srgb, var(--workspace-accent) 84%, var(--workspace-strong)); }
  .session-context-actions button:disabled { opacity: .55; cursor: wait; }
  .workspace-stage { position: relative; min-width: 0; min-height: 0; display: grid; grid-template-columns: minmax(0, 1fr) 0px 0px; grid-template-rows: minmax(0, 1fr); overflow: hidden; background: transparent; transition: grid-template-columns 230ms var(--lume-ease-apple); }
  .workspace-stage.inspector-open { grid-template-columns: minmax(0, 1fr) clamp(270px, 23vw, 350px) 0px; }
  .workspace-stage.review-open { grid-template-columns: minmax(340px, 38fr) 0px minmax(480px, 62fr); }
  .workspace-stage.review-open.review-wide { grid-template-columns: 0px 0px minmax(0, 1fr); }
  .workspace-stage.review-wide .workbench { visibility: hidden; }
  .workspace-stage.maximized { grid-template-columns: minmax(0, 1fr) 0px 0px; }
  .inspector-shell { min-width: 0; min-height: 0; height: 100%; overflow: hidden; border-radius: 14px 0 0 14px; pointer-events: none; }
  .inspector-shell.open { pointer-events: auto; }
  .inspector-content { min-width: 0; width: 100%; height: 100%; }
  .review-shell { min-width: 0; min-height: 0; height: 100%; overflow: hidden; border-left: 0 solid transparent; pointer-events: none; }
  .review-shell.open { border-left-width: 1px; border-left-color: var(--workspace-line); pointer-events: auto; }
  .review-content { min-width: 0; width: 100%; height: 100%; }
  .workspace-stage.review-overlay .review-shell { position: absolute; z-index: 30; top: 0; bottom: 0; left: 0; right: clamp(270px, 23vw, 350px); border-left: 0; border-right: 1px solid transparent; background: transparent; }
  .workspace-stage.review-overlay .review-shell.open { border-right-color: var(--workspace-line); background: var(--workspace-pane, var(--workspace-bg)); box-shadow: 12px 0 34px rgba(4, 15, 9, .14); }
  .workbench { position: relative; width: 100%; max-width: 100%; min-width: 0; min-height: 0; isolation: isolate; contain: inline-size; display: grid; grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(0, 1fr); overflow: hidden; background: transparent; }
  .board-chat-layer { display: contents; }
  /* The board covers the chats: they stay mounted (scroll and drafts survive) but stop painting and animating. */
  .board-chat-layer.covered { visibility: hidden; }
  .board-chat-layer.covered :global(*), .board-chat-layer.covered :global(*::before), .board-chat-layer.covered :global(*::after) { animation-play-state: paused !important; }
  /* Painted behind the chats' content, in this order: gradient and glow, wallpaper, vignette, grain. An opaque gradient under the wallpaper would hide it. */
  .workspace-backdrop { position: absolute; z-index: -2; inset: 0; pointer-events: none; }
  .workspace-backdrop.over { z-index: -1; }
  .workspace-wallpaper { position: absolute; z-index: -2; inset: 0; width: 100%; height: 100%; background-position: center; background-size: cover; background-repeat: no-repeat; pointer-events: none; }
  .workbench.split { grid-template-columns: minmax(0, 1fr) 7px minmax(0, 1fr); }
  .workbench.resizing { user-select: none; }
  .workbench.drag-active { cursor: move; }
  .workbench.header-relocating { cursor: grabbing; }
  .layout-drop-preview { position: absolute; z-index: 20; top: 8px; bottom: 8px; min-width: 0; padding: 0 7px; box-sizing: border-box; pointer-events: none; }
  .layout-drop-preview::before { position: absolute; inset: 0 7px; border: 1px solid color-mix(in srgb, var(--workspace-accent) 64%, var(--workspace-line)); border-radius: 15px; background: color-mix(in srgb, var(--workspace-accent) 10%, var(--workspace-raised)); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--workspace-accent) 9%, transparent), 0 10px 34px color-mix(in srgb, var(--workspace-accent) 11%, transparent); content: ""; animation: drop-preview-arrive 150ms cubic-bezier(.16, 1, .3, 1) both; }
  .layout-drop-preview span { position: absolute; top: 50%; left: 50%; min-width: max-content; padding: 6px 9px; display: flex; align-items: center; gap: 6px; border: 1px solid color-mix(in srgb, var(--workspace-accent) 34%, var(--workspace-line)); border-radius: 999px; color: var(--workspace-accent); background: var(--workspace-raised); box-shadow: 0 7px 20px rgba(7, 20, 13, .14); font-size: 10px; font-weight: 760; transform: translate(-50%, -50%); }
  .layout-drop-preview.insert::before { background: color-mix(in srgb, var(--workspace-accent) 17%, var(--workspace-raised)); animation: add-pane-preview 540ms cubic-bezier(.16, 1, .3, 1) both; }
  .layout-drop-preview.insert span { animation: add-label-pulse 1.1s ease-in-out infinite alternate; }
  .layout-drop-preview.replace::before { border-style: dashed; opacity: .72; }
  .layout-drop-preview.move::before { background: color-mix(in srgb, var(--workspace-accent) 8%, var(--workspace-raised)); }
  .session-drag-preview { position: fixed; z-index: 80; top: 0; left: 0; width: 220px; min-height: 58px; box-sizing: border-box; padding: 9px 11px; display: flex; align-items: center; gap: 9px; visibility: hidden; pointer-events: none; border: 1px solid color-mix(in srgb, var(--workspace-accent) 30%, var(--workspace-line)); border-radius: 11px; color: var(--workspace-text); background: var(--workspace-raised); box-shadow: 0 12px 32px rgba(0, 0, 0, .22); animation: drag-card-appear 140ms ease-out both; will-change: transform; }
  .session-drag-preview > span { min-width: 0; display: grid; gap: 3px; flex: 1; }
  .session-drag-preview strong, .session-drag-preview small { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .session-drag-preview strong { color: var(--workspace-strong); font-size: 10px; font-weight: 720; }
  .session-drag-preview small { display: flex; align-items: center; gap: 4px; color: var(--workspace-muted); font-size: 10px; }
  .session-drag-preview > :global(.lume-icon) { flex: 0 0 auto; color: var(--workspace-accent); }
  @keyframes drag-card-appear { from { opacity: .65; } to { opacity: 1; } }
  .workbench.review-focus .pane-divider { width: 0; min-width: 0; visibility: hidden; pointer-events: none; }
  .pane-divider { position: relative; width: 7px; min-width: 7px; padding: 0; border: 0; outline: 0; background: transparent; cursor: col-resize; touch-action: none; }
  .pane-divider::before { position: absolute; inset: 0 3px; background: var(--workspace-line); content: ""; transition: inset 120ms ease, background 120ms ease; }
  .pane-divider:hover::before,
  .pane-divider:focus-visible::before,
  .workbench.resizing .pane-divider::before { inset: 0 2px; background: color-mix(in srgb, var(--workspace-accent) 58%, var(--workspace-line)); }
  .workspace-empty { margin: auto; display: grid; justify-items: center; gap: 10px; color: var(--workspace-muted); text-align: center; }
  .empty-mark { width: 58px; height: 58px; display: grid; place-items: center; color: var(--workspace-accent); }
  .workspace-empty strong { color: var(--workspace-strong); font-size: 17px; letter-spacing: -.03em; }
  .workspace-loading .empty-mark { animation: loading-breathe 1.4s ease-in-out infinite alternate; }
  .workspace-loading-bar { width: 96px; height: 3px; overflow: hidden; border-radius: 2px; background: var(--workspace-line); }
  .workspace-loading-bar::after { display: block; width: 40%; height: 100%; border-radius: inherit; background: var(--workspace-accent); content: ""; animation: loading-slide 1.1s ease-in-out infinite; }
  .workspace-loading-preview { width: min(280px, 72vw); margin-top: 10px; padding: 14px 16px; display: grid; gap: 9px; border: 1px solid var(--workspace-line); border-radius: 14px; background: color-mix(in srgb, var(--workspace-raised) 76%, transparent); backdrop-filter: blur(12px); -webkit-backdrop-filter: blur(12px); }
  @keyframes loading-breathe { from { opacity: .45; transform: scale(.96); } to { opacity: 1; transform: scale(1); } }
  @keyframes loading-slide { from { transform: translateX(-100%); } to { transform: translateX(250%); } }
  .workspace-error { position: fixed; right: 18px; bottom: 18px; max-width: 420px; margin: 0; padding: 10px 12px; border: 1px solid rgba(198, 102, 98, .28); border-radius: 10px; color: #b45c58; background: var(--workspace-pane); font-size: 10px; }
  /* Steps, here and in whatever else moves for as long as an agent works: a smooth pulse of a dot this small has the
     whole window drawn again 60 times a second, which costs more than everything else on the screen. */
  @keyframes live-pulse { 50% { box-shadow: 0 0 0 4px rgba(77, 153, 204, .24); } }
  @keyframes session-menu-in { from { opacity: 0; transform: translateY(-4px); } }
  @keyframes subagent-enter { from { opacity: 0; transform: translateY(3px); } }
  @keyframes subagent-rail-grow { from { transform: scaleY(0); } }
  @keyframes subagent-branch-in { from { opacity: 0; transform: scale(.4); } }
  @keyframes layout-editor-arrive { from { opacity: 0; transform: translateY(-3px); } }
  @keyframes drop-preview-arrive { from { opacity: 0; transform: scale(.985); } }
  @keyframes add-pane-preview { 0% { opacity: 0; transform: scaleX(.76); } 65% { opacity: 1; transform: scaleX(1.015); } 100% { transform: scaleX(1); } }
  @keyframes add-label-pulse { from { box-shadow: 0 7px 20px rgba(7, 20, 13, .12), 0 0 0 0 color-mix(in srgb, var(--workspace-accent) 20%, transparent); } to { box-shadow: 0 7px 20px rgba(7, 20, 13, .14), 0 0 0 5px transparent; } }
  @media (max-width: 980px) { .workspace { --sidebar-open: 216px; } }
  .workspace.sidebar-collapsed { grid-template-columns: 56px minmax(0, 1fr); }
  /* While the column animates, the sidebar's content keeps the width it ends at: icons do not slide a second time
     as the edge moves, and the open layout is revealed rather than squeezed. The sidebar clips the rest. */
  .sidebar > * { width: calc(var(--sidebar-open) - 1px); }
  .workspace.sidebar-collapsed .sidebar > * { width: 55px; }
  .workspace.sidebar-collapsed .brand-header { padding: 2px 3px 7px; border-bottom: 0; }
  .workspace.sidebar-collapsed .brand-top { height: 69px; flex-direction: column; justify-content: center; gap: 5px; }
  .workspace.sidebar-collapsed .brand-mark { width: 27px; height: 27px; }
  .workspace.sidebar-collapsed .sidebar-toggle { width: 27px; height: 27px; }
  .workspace.sidebar-text-hidden .brand-copy,
  .workspace.sidebar-text-hidden .session-copy { opacity: 0; transform: translateX(-6px); }
  .workspace.sidebar-collapsed .brand-copy,
  .workspace.sidebar-collapsed .session-copy { display: none; }
  .workspace.sidebar-collapsed .session-heading > .search-toggle,
  .workspace.sidebar-collapsed .heading-fold,
  .workspace.sidebar-collapsed .refresh-agents,
  .workspace.sidebar-collapsed .session-filters { display: none; }
  .workspace.sidebar-collapsed .header-selectors,
  .workspace.sidebar-collapsed .header-utilities { margin: 0; padding: 0; width: 100%; display: flex; flex-direction: column; align-items: center; gap: 3px; }
  .workspace.sidebar-collapsed .header-selectors { padding-top: 10px; }
  .workspace.sidebar-collapsed .session-heading { padding: 5px 0 9px; flex-direction: column; justify-content: center; gap: 0; border-bottom: 1px solid var(--workspace-line); }
  .workspace.sidebar-collapsed .session-launcher, .workspace.sidebar-collapsed .heading-actions { margin: 0; }
  .workspace.sidebar-collapsed .session-list { padding: 7px 3px 12px; }
  .workspace.sidebar-collapsed .session-skeleton { min-height: 44px; padding: 5px; justify-content: center; align-items: center; }
  .workspace.sidebar-collapsed .session-skeleton-avatar { width: 28px; height: 28px; }
  .workspace.sidebar-collapsed .session-skeleton-copy { display: none; }
  .workspace.sidebar-collapsed .session-row { height: 44px; }
  .workspace.sidebar-collapsed .session-select { min-height: 44px; padding: 5px; gap: 0; align-items: center; justify-content: center; }
  .workspace.sidebar-collapsed .session-icon :global(.thread-avatar) { transform: scale(.8); }
  .workspace.sidebar-collapsed .session-status-dot { opacity: 1; transform: scale(1); }
  .workspace.sidebar-collapsed .session-status-dot.status-running { background: #4d99cc; }
  .workspace.sidebar-collapsed .session-status-dot.status-completed { background: #4daa77; }
  .workspace.sidebar-collapsed .session-status-dot.status-permission_required,
  .workspace.sidebar-collapsed .session-status-dot.status-waiting_for_input { background: #d6a441; }
  .workspace.sidebar-collapsed .session-status-dot.status-failed { background: #c86662; }
  .workspace.sidebar-collapsed .session-status-dot.status-subagents { background: var(--workspace-accent); }
  .workspace.sidebar-collapsed .subagent-toggle,
  .workspace.sidebar-collapsed .subagent-list-shell,
  .workspace.sidebar-collapsed .internal-heading span,
  .workspace.sidebar-collapsed .internal-heading small,
  .workspace.sidebar-collapsed .internal-live { display: none; }
  .workspace.sidebar-collapsed .internal-heading { height: 1px; margin: 12px 8px 5px; padding: 0; }
  .workspace.sidebar-collapsed .internal-row { justify-content: center; padding: 7px 0; }
  .workspace.sidebar-collapsed .session-tree-item.focused::before { top: 10px; bottom: 10px; }
  @media (max-width: 1100px) {
    .workspace-stage.inspector-open { grid-template-columns: minmax(0, 1fr) 0px 0px; }
    .inspector-shell { position: absolute; z-index: 34; top: 0; right: 0; bottom: 0; width: min(350px, calc(100% - 44px)); opacity: 0; transform: translateX(20px); transition: opacity 130ms ease, transform 170ms cubic-bezier(.16, 1, .3, 1); }
    .inspector-shell.open { opacity: 1; transform: translateX(0); box-shadow: -16px 0 40px rgba(4, 15, 9, .16); }
    .workspace-stage.review-open { grid-template-columns: minmax(300px, 1fr) 0px minmax(420px, 48vw); }
    .workspace-stage.review-overlay .review-shell { right: min(350px, calc(100% - 44px)); }
  }
  /* Small or low-resolution screens get a larger list, so names and folders stay readable. */
  @media (max-width: 1366px), (max-height: 760px) { .session-copy strong { font-size: 12px; } .session-copy small, .session-copy em { font-size: 10px; } }
  @media (max-height: 640px) { .brand-top { height: 46px; }.session-heading { padding-top: 8px; }.session-tree-item { margin-bottom: 0; } }
  @media (prefers-reduced-motion: reduce) { .workspace-loading .empty-mark, .workspace-loading-bar::after { animation: none; } .workspace, .brand-copy, .session-copy, .session-icon :global(.thread-avatar), .session-status-dot, .session-row, .session-tree-item, .subagent-toggle :global(.lume-icon), .subagent-list-shell, .sidebar-toggle, .compact-mode, .settings-button, .session-filters button, .pane-divider::before, .appearance-option, .workspace-switch, .workspace-switch::after, .header-control-icon, .header-control-close, .workspace-stage, .session-launcher > button, .session-launcher > button :global(svg), .launcher-agent-row button, .launcher-resume-list button { transition: none; }.launcher-spinner { animation: none !important; }.session-copy em.status-running i, .session-context-menu, .header-selectors.expanded, .layout-drop-preview::before, .layout-drop-preview span, .subagent-row, .session-drag-preview { animation: none; } }
</style>
