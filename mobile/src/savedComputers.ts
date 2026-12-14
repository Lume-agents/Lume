// Saved computer profiles for Lume Mobile (both Android Keystore-backed metadata and Web/PWA storage).

export type SavedComputer = {
  id: string;
  name: string;
  deviceName?: string | null;
  gateway: string;
  desktopId: string | null;
  deviceId: string;
  relayUrl: string | null;
  relayRoom: string | null;
  lastConnectedAt: number;
  revoked: boolean;
  /** Stored only in Web/PWA mode; on Android, secrets stay in Android Keystore. */
  token?: string | null;
  relaySeed?: string | null;
  nativeStored?: boolean;
};

export function computeComputerId(input: {
  desktopId?: string | null;
  relayRoom?: string | null;
  gateway?: string | null;
  deviceId: string;
}): string {
  const desktopId = String(input.desktopId || "").trim();
  if (desktopId) return `desktop:${desktopId}`;
  const relayRoom = String(input.relayRoom || "").trim();
  if (relayRoom) return `room:${relayRoom}`;
  const gateway = String(input.gateway || "").trim().replace(/\/+$/, "");
  if (/^https?:\/\//.test(gateway)) return `gw:${gateway}`;
  return `dev:${String(input.deviceId || "").trim()}`;
}

export function extractGatewayHost(gateway: string | null | undefined): string {
  const raw = String(gateway || "").trim();
  if (!raw) return "";
  try {
    const parsed = new URL(raw);
    return parsed.hostname || "";
  } catch {
    return "";
  }
}

export function defaultComputerName(options: {
  desktopName?: string | null;
  gateway?: string | null;
  relayRoom?: string | null;
  language: "en" | "pt-BR";
}): string {
  const explicit = String(options.desktopName || "").trim();
  if (explicit) return explicit.slice(0, 64);
  const host = extractGatewayHost(options.gateway);
  if (host && host !== "127.0.0.1" && host !== "localhost") {
    return options.language === "pt-BR" ? `PC (${host})` : `PC (${host})`;
  }
  const room = String(options.relayRoom || "").trim();
  if (room.length >= 6) {
    const shortTag = room.slice(0, 6).toUpperCase();
    return options.language === "pt-BR" ? `Computador ${shortTag}` : `Computer ${shortTag}`;
  }
  return options.language === "pt-BR" ? "Meu computador" : "My computer";
}

export function transportKind(computer: Pick<SavedComputer, "gateway" | "relayUrl" | "relayRoom">): "both" | "relay" | "lan" {
  const hasLan = /^https?:\/\//.test(String(computer.gateway || "").trim());
  const hasRelay = Boolean(String(computer.relayUrl || "").trim() && String(computer.relayRoom || "").trim());
  if (hasLan && hasRelay) return "both";
  if (hasRelay) return "relay";
  return "lan";
}

export function upsertSavedComputer(list: SavedComputer[], incoming: SavedComputer, maxItems = 12): SavedComputer[] {
  const matching = list.find((item) =>
    item.id === incoming.id
    || (Boolean(incoming.desktopId) && item.desktopId === incoming.desktopId)
    || (Boolean(incoming.relayRoom) && item.relayRoom === incoming.relayRoom)
    || item.deviceId === incoming.deviceId,
  );
  const resolvedId = matching?.id || incoming.id;
  const incomingName = String(incoming.name || "").trim();
  const existingName = String(matching?.name || "").trim();
  const isGenericName = (name: string) => /^(Meu computador|My computer|PC \(|Computador |Computer )/i.test(name);
  const mergedName = existingName && !isGenericName(existingName) && (!incomingName || isGenericName(incomingName))
    ? existingName
    : (incomingName || existingName);

  const merged: SavedComputer = {
    ...matching,
    ...incoming,
    id: resolvedId,
    name: mergedName,
    deviceName: incoming.deviceName || matching?.deviceName || null,
    gateway: /^https?:\/\//.test(incoming.gateway) ? incoming.gateway : (matching?.gateway || ""),
    desktopId: incoming.desktopId || matching?.desktopId || null,
    relayUrl: incoming.relayUrl || matching?.relayUrl || null,
    relayRoom: incoming.relayRoom || matching?.relayRoom || null,
    token: incoming.nativeStored ? undefined : (incoming.token ?? matching?.token),
    relaySeed: incoming.nativeStored ? undefined : (incoming.relaySeed ?? matching?.relaySeed),
    lastConnectedAt: incoming.lastConnectedAt || Date.now(),
    revoked: Boolean(incoming.revoked),
  };

  return [merged, ...list.filter((item) => item.id !== resolvedId)].slice(0, maxItems);
}

export function formatLastConnected(timestamp: number | null | undefined, language: "en" | "pt-BR", now = Date.now()): string {
  const pt = language === "pt-BR";
  if (!timestamp || !Number.isFinite(timestamp) || timestamp <= 0) {
    return pt ? "Salvo neste aparelho" : "Saved on this phone";
  }
  const diffSec = Math.max(0, Math.floor((now - timestamp) / 1000));
  if (diffSec < 60) return pt ? "Conectado agora há pouco" : "Connected just now";
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return pt ? `Último acesso há ${diffMin} min` : `Last used ${diffMin}m ago`;
  const diffHours = Math.floor(diffMin / 60);
  if (diffHours < 24) return pt ? `Último acesso há ${diffHours} h` : `Last used ${diffHours}h ago`;
  const diffDays = Math.floor(diffHours / 24);
  if (diffDays === 1) return pt ? "Último acesso ontem" : "Last used yesterday";
  if (diffDays < 30) return pt ? `Último acesso há ${diffDays} dias` : `Last used ${diffDays}d ago`;
  return pt ? "Salvo anteriormente" : "Saved earlier";
}

const PERMANENT_AUTH_CODES = new Set([
  "invalid_device",
  "invalid_token",
  "device_revoked",
  "unauthorized",
]);

/** Only revoke local pairing on explicit desktop revocation, never on clock skew or network/proxy 401s. */
export function isPermanentAuthError(status: number | undefined, code: string | null | undefined): boolean {
  const normalizedCode = String(code || "").trim().toLowerCase();
  if (normalizedCode === "expired_request" || normalizedCode === "expired_auth" || normalizedCode === "replayed_auth" || normalizedCode === "relay_unauthorized") {
    return false;
  }
  if (status === 401 && PERMANENT_AUTH_CODES.has(normalizedCode)) return true;
  if (normalizedCode === "device_revoked" || normalizedCode === "invalid_device" || normalizedCode === "invalid_token") return true;
  return false;
}

export function shouldIgnoreLaunchPairingCode(options: {
  code: string | null | undefined;
  consumedCodes: string[];
  alreadyPaired: boolean;
  isColdLaunch: boolean;
}): boolean {
  const cleanCode = String(options.code || "").trim();
  if (!cleanCode) return false;
  if (options.consumedCodes.includes(cleanCode)) return true;
  if (options.isColdLaunch && options.alreadyPaired) return true;
  return false;
}
