import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  cancelMcpLogin,
  logoutMcpServer,
  removeMcpServer,
  startMcpLogin,
  toggleMcpServer,
  type McpActionResult,
  type McpLoginEvent,
} from "$lib/lume";
import { mcpLoginKey } from "$lib/mcpHelpers";

export type McpLoginState = {
  loginId: string;
  agent: string;
  serverName: string;
  status: "starting" | "waiting_browser" | "succeeded" | "failed" | "cancelled";
  authUrl: string | null;
  message: string | null;
  updatedAt: number;
};

type McpChangedPayload = {
  agent?: string;
  cwd?: string | null;
};

type McpChangedListener = (payload: McpChangedPayload) => void;

const loginStates = $state<Record<string, McpLoginState>>({});
const changeListeners = new Set<McpChangedListener>();
let listenersInitialized = false;
let loginUnlisten: UnlistenFn | null = null;
let changedUnlisten: UnlistenFn | null = null;

function ensureListeners() {
  if (listenersInitialized || typeof window === "undefined") return;
  listenersInitialized = true;
  void listen<McpLoginEvent>("lume://mcp-login-event", (event) => {
    const payload = event.payload;
    if (!payload?.serverName || !payload?.agent) return;
    const key = mcpLoginKey(payload.agent, payload.serverName);
    const previous = loginStates[key];
    // Ignore stale events from an older login attempt once a newer attempt replaced it.
    if (previous && previous.loginId && previous.loginId !== payload.loginId && previous.status === "waiting_browser") {
      return;
    }
    loginStates[key] = {
      loginId: payload.loginId,
      agent: payload.agent,
      serverName: payload.serverName,
      status: payload.status,
      authUrl: payload.authUrl ?? previous?.authUrl ?? null,
      message: payload.message ?? null,
      updatedAt: Date.now(),
    };
    if (payload.status === "succeeded" || payload.status === "cancelled") {
      const id = payload.loginId;
      window.setTimeout(() => {
        if (loginStates[key]?.loginId === id && loginStates[key]?.status === payload.status) {
          delete loginStates[key];
        }
      }, payload.status === "succeeded" ? 3500 : 1200);
    }
  }).then((unlisten) => {
    loginUnlisten = unlisten;
  }).catch(() => {});

  void listen<McpChangedPayload>("lume://mcp-changed", (event) => {
    const payload = event.payload ?? {};
    for (const listener of changeListeners) {
      try {
        listener(payload);
      } catch {
        // Isolate subscriber errors so every panel still updates.
      }
    }
  }).then((unlisten) => {
    changedUnlisten = unlisten;
  }).catch(() => {});
}

export function subscribeMcpChanged(listener: McpChangedListener): () => void {
  ensureListeners();
  changeListeners.add(listener);
  return () => {
    changeListeners.delete(listener);
  };
}

export function getMcpLoginState(agent: string, serverName: string): McpLoginState | null {
  ensureListeners();
  return loginStates[mcpLoginKey(agent, serverName)] ?? null;
}

export function clearMcpLoginState(agent: string, serverName: string) {
  delete loginStates[mcpLoginKey(agent, serverName)];
}

export async function beginMcpLogin(agent: string, serverName: string, cwd?: string | null, sessionId?: string | null): Promise<string> {
  ensureListeners();
  const key = mcpLoginKey(agent, serverName);
  const existing = loginStates[key];
  if (existing && (existing.status === "starting" || existing.status === "waiting_browser")) {
    return existing.loginId;
  }
  loginStates[key] = {
    loginId: "",
    agent,
    serverName,
    status: "starting",
    authUrl: null,
    message: null,
    updatedAt: Date.now(),
  };
  try {
    const loginId = await startMcpLogin(agent, serverName, cwd, sessionId);
    const current = loginStates[key];
    if (!current || !current.loginId) {
      loginStates[key] = {
        loginId,
        agent,
        serverName,
        status: "waiting_browser",
        authUrl: current?.authUrl ?? null,
        message: current?.message ?? null,
        updatedAt: Date.now(),
      };
    }
    return loginId;
  } catch (error) {
    loginStates[key] = {
      loginId: "",
      agent,
      serverName,
      status: "failed",
      authUrl: null,
      message: String(error),
      updatedAt: Date.now(),
    };
    throw error;
  }
}

export async function abortMcpLogin(agent: string, serverName: string): Promise<void> {
  const key = mcpLoginKey(agent, serverName);
  const current = loginStates[key];
  if (!current?.loginId) {
    delete loginStates[key];
    return;
  }
  await cancelMcpLogin(current.loginId).catch(() => false);
  if (loginStates[key]?.loginId === current.loginId) {
    delete loginStates[key];
  }
}

export async function openMcpAuthUrl(url: string): Promise<void> {
  await openUrl(url);
}

export async function performMcpLogout(
  agent: string,
  serverName: string,
  cwd?: string | null,
  sessionId?: string | null,
): Promise<McpActionResult> {
  ensureListeners();
  return logoutMcpServer(agent, serverName, cwd, sessionId);
}

export async function performMcpRemove(
  agent: string,
  serverName: string,
  scope?: string | null,
  cwd?: string | null,
): Promise<McpActionResult> {
  ensureListeners();
  return removeMcpServer(agent, serverName, scope, cwd);
}

export async function performMcpToggle(
  agent: string,
  serverName: string,
  enabled: boolean,
  cwd?: string | null,
  sessionId?: string | null,
): Promise<McpActionResult> {
  ensureListeners();
  return toggleMcpServer(agent, serverName, enabled, cwd, sessionId);
}

export function disposeMcpListeners() {
  loginUnlisten?.();
  changedUnlisten?.();
  loginUnlisten = null;
  changedUnlisten = null;
  listenersInitialized = false;
}
