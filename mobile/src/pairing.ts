// Pairing links: the QR code shown on the desktop, a lume:// deep link, or an Android intent:// fallback.

export type PairingTarget = {
  gateway: string;
  code: string | null;
  token: string | null;
  deviceId: string | null;
  desktopId: string | null;
  relayUrl: string | null;
  relayRoom: string | null;
};

function isAllowedRelayUrl(rawUrl: string | null | undefined): boolean {
  if (!rawUrl) return false;
  try {
    const parsed = new URL(rawUrl.trim());
    if (parsed.protocol === "https:" || parsed.protocol === "wss:") return Boolean(parsed.hostname);
    if (parsed.protocol === "http:" || parsed.protocol === "ws:") {
      return parsed.hostname === "localhost" || parsed.hostname === "127.0.0.1" || parsed.hostname === "[::1]" || parsed.hostname === "::1";
    }
    return false;
  } catch {
    return false;
  }
}

export function parsePairingTarget(rawValue: string | null | undefined): PairingTarget | null {
  let value = String(rawValue || "").trim();
  if (value.startsWith("intent://")) {
    value = `lume://${value.slice("intent://".length).split("#Intent;", 1)[0]}`;
  }
  try {
    const url = new URL(value);
    const fragment = new URLSearchParams(url.hash.slice(1));
    const read = (key: string) => url.searchParams.get(key) || fragment.get(key);
    const explicitGateway = read("gateway");
    const relayUrl = read("relay");
    const relayRoom = read("room");
    const hasRelay = Boolean(
      isAllowedRelayUrl(relayUrl) && relayRoom && relayRoom.length >= 8,
    );
    const gateway = explicitGateway || (url.protocol === "lume:" || hasRelay ? "" : url.origin);
    const code = read("code");
    const token = read("token");
    const deviceId = read("deviceId");
    const hasGateway = /^https?:\/\//.test(gateway);
    if ((!hasGateway && !hasRelay) || (!code && !(token && deviceId))) return null;
    return {
      gateway: hasGateway ? gateway.replace(/\/+$/, "") : "",
      code,
      token,
      deviceId,
      desktopId: read("desktopId"),
      relayUrl: hasRelay ? relayUrl!.replace(/\/+$/, "") : null,
      relayRoom: hasRelay ? relayRoom : null,
    };
  } catch {
    return null;
  }
}

/** The link that opens the installed Android app on the same pairing, falling back to this page. */
export function pairingIntentUrl(target: PairingTarget) {
  const query = new URLSearchParams();
  if (target.gateway) query.set("gateway", target.gateway);
  if (target.relayUrl && target.relayRoom) {
    query.set("relay", target.relayUrl);
    query.set("room", target.relayRoom);
  }
  if (target.code) query.set("code", target.code);
  if (target.token && target.deviceId) {
    query.set("token", target.token);
    query.set("deviceId", target.deviceId);
  }
  if (target.desktopId) query.set("desktopId", target.desktopId);
  const fallback = encodeURIComponent(location.href);
  return `intent://pair?${query.toString()}#Intent;scheme=lume;package=com.tulerws.lume.mobile;S.browser_fallback_url=${fallback};end`;
}

export function isRelayConnectingError(error: unknown): boolean {
  const code = String((error as { code?: string })?.code || "");
  if (code === "RELAY_CONNECTING") return true;
  const detail = String((error as Error)?.message || error);
  return /relay is not connected yet|still connecting via relay|relay ainda não conectado|conectando via relay/i.test(detail);
}

export function isTransportNetworkError(error: unknown): boolean {
  const status = (error as { status?: number })?.status;
  if (typeof status === "number" && Number.isFinite(status)) return false;
  if (error instanceof TypeError) return true;
  const name = String((error as Error)?.name || "");
  const detail = String((error as Error)?.message || error);
  return name === "AbortError" || /failed to fetch|networkerror|network request failed|load failed|abort|timeout|timed out|offline|err_/i.test(detail);
}

export function formatPairingFailure(
  error: unknown,
  options: { hasRelay: boolean; platform: string; language: "en" | "pt-BR" },
): string {
  const pt = options.language === "pt-BR";
  const tr = (en: string, ptBr: string) => (pt ? ptBr : en);
  const detail = String((error as Error)?.message || error);
  if (/não está ativo|expirou|not active|expired|pairing_expired|pairing_not_open/i.test(detail)) {
    return tr(
      "Pairing code expired — generate a new QR code in Lume Desktop.",
      "O código de pareamento expirou: gere um novo QR no Lume do computador.",
    );
  }
  if (options.hasRelay) {
    if (/relay rejected|unauthorized|forbidden|pairing_invalid|invalid_pairing/i.test(detail)) {
      return tr(
        "Relay rejected pairing. Generate a new QR code in Lume Desktop while Relay is connected.",
        "O Relay recusou o pareamento. Gere um novo QR no Lume do computador com o Relay conectado.",
      );
    }
    if (
      /could not connect to relay|relay closed|relay error/i.test(detail)
      || isTransportNetworkError(error)
    ) {
      return tr(
        "Could not connect via Relay. Confirm Lume is open on your computer with Relay connected and your phone has internet access.",
        "Não foi possível conectar via Relay. Confira se o Lume está aberto no computador com o Relay conectado e se o celular tem acesso à internet.",
      );
    }
    return detail;
  }
  if (isTransportNetworkError(error)) {
    return options.platform === "ios"
      ? tr(
          "Could not reach Lume on the local network. In iPhone Settings, allow local network access and check Wi-Fi (or enable Relay on your computer to pair over 5G).",
          "Não foi possível alcançar o Lume na rede local. Nos Ajustes do iPhone, permita acesso à rede local e confira o mesmo Wi-Fi (ou ative o Relay no computador para parear pelo 5G).",
        )
      : tr(
          "Could not reach Lume on the local network. Confirm both devices are on the same Wi-Fi (or enable Relay on your computer to pair over 5G).",
          "Não foi possível alcançar o Lume na rede local. Confira se os dois aparelhos estão no mesmo Wi-Fi (ou ative o Relay no computador para parear pelo 5G).",
        );
  }
  return detail;
}

export function suggestedDeviceName() {
  if (/iPad/i.test(navigator.userAgent)) return "iPad";
  if (/iPhone/i.test(navigator.userAgent)) return "iPhone";
  if (/Android/i.test(navigator.userAgent)) {
    // The model is in the user agent ("Android 15; Pixel 9"); newer browsers report a bare "K" instead.
    const model = /Android[^;)]*;\s*([^;)]+?)(?:\s+Build\/[^;)]*)?[;)]/i.exec(navigator.userAgent)?.[1]?.trim();
    return model && model !== "K" && !/^(Linux|U)$/i.test(model) ? model : "Android phone";
  }
  return "My phone";
}
