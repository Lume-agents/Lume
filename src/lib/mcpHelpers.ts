export type NormalizedMcpAgent = "claude" | "codex" | "antigravity" | "opencode" | "gemini";

export type McpAgentCapabilities = {
  agent: NormalizedMcpAgent;
  supportsLogin: boolean;
  supportsLogout: boolean;
  supportsAdd: boolean;
  supportsRemove: boolean;
  supportsToggle: boolean;
  supportsProbe: boolean;
  supportsSse: boolean;
  supportsHttpHeaders: boolean;
  scopes: ("local" | "user" | "project")[];
};

export function normalizeMcpAgent(agent?: string | null): NormalizedMcpAgent | null {
  switch ((agent ?? "").trim().toLowerCase()) {
    case "claude":
    case "claude_code":
    case "claudecode":
      return "claude";
    case "codex":
      return "codex";
    case "antigravity":
    case "agy":
      return "antigravity";
    case "opencode":
      return "opencode";
    case "gemini":
    case "gemini_cli":
      return "gemini";
    default:
      return null;
  }
}

export function mcpAgentCapabilities(agent?: string | null): McpAgentCapabilities | null {
  const normalized = normalizeMcpAgent(agent);
  if (!normalized) return null;
  switch (normalized) {
    case "claude":
      return {
        agent: "claude",
        supportsLogin: true,
        supportsLogout: true,
        supportsAdd: true,
        supportsRemove: true,
        supportsToggle: false,
        supportsProbe: true,
        supportsSse: true,
        supportsHttpHeaders: true,
        scopes: ["local", "user", "project"],
      };
    case "codex":
      return {
        agent: "codex",
        supportsLogin: true,
        supportsLogout: true,
        supportsAdd: true,
        supportsRemove: true,
        supportsToggle: false,
        supportsProbe: true,
        supportsSse: false,
        supportsHttpHeaders: false,
        scopes: ["user"],
      };
    case "antigravity":
      return {
        agent: "antigravity",
        supportsLogin: false,
        supportsLogout: false,
        supportsAdd: true,
        supportsRemove: true,
        supportsToggle: true,
        supportsProbe: false,
        supportsSse: false,
        supportsHttpHeaders: true,
        scopes: ["user"],
      };
    case "opencode":
      return {
        agent: "opencode",
        supportsLogin: true,
        supportsLogout: false,
        supportsAdd: false,
        supportsRemove: false,
        supportsToggle: false,
        supportsProbe: false,
        supportsSse: false,
        supportsHttpHeaders: false,
        scopes: ["user"],
      };
    case "gemini":
      return {
        agent: "gemini",
        supportsLogin: false,
        supportsLogout: false,
        supportsAdd: false,
        supportsRemove: false,
        supportsToggle: false,
        supportsProbe: false,
        supportsSse: false,
        supportsHttpHeaders: false,
        scopes: ["user"],
      };
  }
}

export function mcpLoginKey(agent: string, serverName: string): string {
  const normalized = normalizeMcpAgent(agent) ?? agent.trim().toLowerCase();
  return `${normalized}:${serverName.trim()}`;
}

export function canLoginMcpServer(
  agent: string | null | undefined,
  server: { transport?: string | null; status?: string | null },
): boolean {
  const caps = mcpAgentCapabilities(agent);
  if (!caps?.supportsLogin) return false;
  if (server.status === "needs_auth") return true;
  return server.transport !== "stdio" && server.status !== "disabled";
}

export function canLogoutMcpServer(
  agent: string | null | undefined,
  server: { transport?: string | null; status?: string | null },
): boolean {
  const caps = mcpAgentCapabilities(agent);
  if (!caps?.supportsLogout) return false;
  return server.transport !== "stdio" && server.status === "connected";
}

export function canRemoveMcpServer(
  agent: string | null | undefined,
  server: { scope?: string | null },
): boolean {
  const caps = mcpAgentCapabilities(agent);
  if (!caps?.supportsRemove) return false;
  return server.scope !== "account" && server.scope !== "plugin";
}

/** Splits a shell-like command string into `{ command, args }` respecting single/double quotes. */
export function parseCommandLine(input: string): { command: string; args: string[] } {
  const tokens: string[] = [];
  let current = "";
  let quote: "'" | '"' | null = null;
  let escaping = false;

  for (let index = 0; index < input.length; index += 1) {
    const ch = input[index];
    if (escaping) {
      current += ch;
      escaping = false;
      continue;
    }
    if (ch === "\\" && quote !== "'") {
      escaping = true;
      continue;
    }
    if (quote) {
      if (ch === quote) {
        quote = null;
      } else {
        current += ch;
      }
      continue;
    }
    if (ch === "'" || ch === '"') {
      quote = ch;
      continue;
    }
    if (/\s/.test(ch)) {
      if (current) {
        tokens.push(current);
        current = "";
      }
      continue;
    }
    current += ch;
  }
  if (current) tokens.push(current);

  return {
    command: tokens[0] ?? "",
    args: tokens.slice(1),
  };
}

/** Suggests a clean slug name from an MCP URL or stdio command line. */
export function suggestMcpName(value: string): string {
  const trimmed = value.trim();
  if (!trimmed) return "";

  if (/^https?:\/\//i.test(trimmed)) {
    try {
      const parsed = new URL(trimmed);
      const parts = parsed.hostname
        .toLowerCase()
        .split(".")
        .filter((part) => part && !["www", "mcp", "api", "app", "com", "io", "dev", "ai", "org", "net", "co", "cloud"].includes(part));
      const candidate = parts[0] || parsed.hostname.split(".")[0] || "";
      return sanitizeMcpSlug(candidate);
    } catch {
      return "";
    }
  }

  const { command, args } = parseCommandLine(trimmed);
  const runners = new Set(["npx", "pnpx", "bunx", "uvx", "uv", "node", "python", "python3", "docker", "deno"]);
  if (runners.has(command.toLowerCase())) {
    const pkg = args.find((arg) => !arg.startsWith("-") && arg !== "run" && arg !== "exec");
    if (pkg) {
      const lastSegment = pkg.split("/").pop() ?? pkg;
      const cleaned = lastSegment
        .replace(/^mcp-server-/, "")
        .replace(/^server-/, "")
        .replace(/-mcp(-server)?$/, "")
        .replace(/@[\d.a-z-]+$/i, "");
      return sanitizeMcpSlug(cleaned || lastSegment);
    }
  }
  const base = command.split(/[\\/]/).pop() ?? command;
  return sanitizeMcpSlug(base.replace(/\.(exe|cmd|bat|js|mjs|ts|py|sh)$/i, ""));
}

export function sanitizeMcpSlug(raw: string): string {
  return raw
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9._-]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 48);
}

export function parseKeyValueLines(raw: string, separator: ":" | "="): string[] {
  return raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0 && line.includes(separator));
}
