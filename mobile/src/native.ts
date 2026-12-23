// The Capacitor bridges the Android and iOS shells add to the page. In a browser none of them exist.
import type { HubSnapshot } from "$lib/hubProtocol";

type Listener = { remove: () => Promise<void> };

export type NativeComputerStatus = {
  id: string;
  status?: "connected" | "connecting" | "authenticating" | "reconnecting" | "disconnected" | string;
  transport?: "lan" | "relay" | string;
  reconnectAttempt?: number;
};

export type RealtimeState = {
  computerId?: string | null;
  isPrimary?: boolean;
  status?: "connected" | "connecting" | "authenticating" | "reconnecting" | "disconnected" | string;
  transport?: "lan" | "relay" | string;
  credentialsStored?: boolean;
  activeId?: string | null;
  monitoredIds?: string[];
  computers?: NativeComputerStatus[];
};
export type MonitoringStatus = { notificationsEnabled?: boolean; backgroundEnabled?: boolean };

export type NativeSavedConnection = {
  id: string;
  name?: string | null;
  deviceName?: string | null;
  gateway: string;
  desktopId?: string | null;
  deviceId: string;
  relayUrl?: string | null;
  relayRoom?: string | null;
  lastConnectedAt?: number;
  revoked?: boolean;
};

export interface LumeNativePlugin {
  getStoredConnection(): Promise<{
    paired: boolean;
    autoConnect?: boolean;
    hasSaved?: boolean;
    monitoredIds?: string[];
    id?: string;
    desktopName?: string | null;
    deviceName?: string | null;
    gateway: string;
    deviceId: string;
    desktopId?: string;
    relayUrl?: string | null;
    relayRoom?: string | null;
  }>;
  listSavedConnections?(): Promise<{
    activeId?: string | null;
    autoConnect?: boolean;
    monitoredIds?: string[];
    connections: NativeSavedConnection[];
  }>;
  connect(options?: {
    gateway: string;
    desktopId: string | null;
    desktopName?: string | null;
    deviceName?: string | null;
    deviceId: string;
    token: string;
    relayUrl?: string | null;
    relayRoom?: string | null;
    relaySeed?: string | null;
  }): Promise<RealtimeState>;
  connectSaved?(options: { id: string }): Promise<RealtimeState>;
  setMonitoredConnections?(options: { ids: string[]; activeId?: string | null }): Promise<RealtimeState>;
  setComputerMonitored?(options: { id: string; enabled: boolean }): Promise<RealtimeState>;
  renameSavedConnection?(options: { id: string; name: string }): Promise<{ updated: boolean }>;
  removeSavedConnection?(options: { id: string }): Promise<{ removed: boolean }>;
  updateConnectionMetadata?(options: {
    deviceId: string;
    desktopName?: string | null;
    desktopId?: string | null;
    deviceName?: string | null;
  }): Promise<{ updated: boolean }>;
  setAutoConnect?(options: { enabled: boolean }): Promise<{ autoConnect: boolean }>;
  disconnect?(): Promise<RealtimeState>;
  request(options: { method: string; path: string; body: unknown; computerId?: string | null }): Promise<any>;
  sendCommand(options: { command: unknown; computerId?: string | null }): Promise<any>;
  clearCredentials(): Promise<void>;
  getStatus(): Promise<MonitoringStatus>;
  /** The snapshot Android has now, and its revision (what a "sessionPatch" event builds on). */
  getSnapshot?(options: { computerId?: string | null }): Promise<{ snapshot: HubSnapshot | null; revision?: number }>;
  setMonitoringPreferences?(options: { notificationsEnabled: boolean; backgroundEnabled: boolean; biometricEnabled?: boolean }): Promise<MonitoringStatus>;
  consumePendingSession?(): Promise<{ sessionId?: string | null; computerId?: string | null }>;
  addListener(event: string, callback: (payload: any) => void): Promise<Listener>;
}

export interface LumeUpdaterPlugin {
  getInfo(): Promise<{ version?: string; openedFromUpdateNotification?: boolean }>;
  getUpdateManifest(): Promise<{ version?: string; android?: { url?: string; sha256?: string } }>;
  installUpdate(options: { url: string; sha256: string }): Promise<void>;
}

export interface LumeImagesPlugin {
  prepareImage?(options: { dataBase64: string }): Promise<{ mimeType: string; dataBase64: string; previewDataUrl: string }>;
  readClipboardImage?(): Promise<{ name: string; mimeType: string; dataBase64: string; previewDataUrl: string } | null>;
}

type CapacitorGlobal = {
  getPlatform?: () => string;
  isNativePlatform?: () => boolean;
  Plugins?: Record<string, any>;
};

const capacitor = () => (window as unknown as { Capacitor?: CapacitorGlobal }).Capacitor;

export function nativePlatform(): "android" | "ios" | "web" | string {
  return capacitor()?.getPlatform?.() || "web";
}

export function isNativeShell() {
  return Boolean(capacitor()?.isNativePlatform?.()) || nativePlatform() !== "web";
}

export function plugin<T = any>(name: string): T | null {
  return (capacitor()?.Plugins?.[name] as T | undefined) ?? null;
}

/** Android keeps the encrypted connection in a native service, so it survives the app going to the background. */
export function realtimePlugin(): LumeNativePlugin | null {
  return nativePlatform() === "android" ? plugin<LumeNativePlugin>("LumeNative") : null;
}

export function updaterPlugin(): LumeUpdaterPlugin | null {
  return nativePlatform() === "android" ? plugin<LumeUpdaterPlugin>("LumeUpdater") : null;
}

export function imagesPlugin(): LumeImagesPlugin | null {
  return nativePlatform() === "android" ? plugin<LumeImagesPlugin>("LumeImages") : null;
}
