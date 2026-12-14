import assert from "node:assert/strict";
import test from "node:test";
import {
  canLoginMcpServer,
  canLogoutMcpServer,
  canRemoveMcpServer,
  mcpAgentCapabilities,
  mcpLoginKey,
  normalizeMcpAgent,
  parseCommandLine,
  parseKeyValueLines,
  suggestMcpName,
} from "../src/lib/mcpHelpers.ts";

test("normalizes agent IDs across session and extension formats", () => {
  assert.equal(normalizeMcpAgent("claude_code"), "claude");
  assert.equal(normalizeMcpAgent("claude"), "claude");
  assert.equal(normalizeMcpAgent("codex"), "codex");
  assert.equal(normalizeMcpAgent("antigravity"), "antigravity");
  assert.equal(normalizeMcpAgent("agy"), "antigravity");
  assert.equal(normalizeMcpAgent("unknown_agent"), null);
  assert.equal(mcpLoginKey("claude_code", "atlassian"), "claude:atlassian");
});

test("exposes accurate per-agent MCP capabilities and guards", () => {
  const claude = mcpAgentCapabilities("claude_code");
  assert.equal(claude?.supportsLogin, true);
  assert.equal(claude?.supportsAdd, true);
  assert.equal(claude?.supportsProbe, true);
  assert.deepEqual(claude?.scopes, ["local", "user", "project"]);

  const codex = mcpAgentCapabilities("codex");
  assert.equal(codex?.supportsLogin, true);
  assert.equal(codex?.supportsAdd, true);
  assert.equal(codex?.supportsProbe, true);

  const agy = mcpAgentCapabilities("antigravity");
  assert.equal(agy?.supportsLogin, false);
  assert.equal(agy?.supportsAdd, true);
  assert.equal(agy?.supportsToggle, true);

  assert.equal(canLoginMcpServer("claude_code", { transport: "http", status: "needs_auth" }), true);
  assert.equal(canLoginMcpServer("claude_code", { transport: "stdio", status: "connected" }), false);
  assert.equal(canLogoutMcpServer("codex", { transport: "http", status: "connected" }), true);
  assert.equal(canLogoutMcpServer("codex", { transport: "http", status: "needs_auth" }), false);
  assert.equal(canRemoveMcpServer("claude_code", { scope: "account" }), false);
  assert.equal(canRemoveMcpServer("claude_code", { scope: "user" }), true);
});

test("parses quoted stdio command lines and suggests clean server names", () => {
  assert.deepEqual(parseCommandLine('npx -y "@modelcontextprotocol/server-filesystem" "/my folder"'), {
    command: "npx",
    args: ["-y", "@modelcontextprotocol/server-filesystem", "/my folder"],
  });

  assert.equal(suggestMcpName("https://mcp.notion.com/mcp"), "notion");
  assert.equal(suggestMcpName("https://mcp.atlassian.com/v2/mcp"), "atlassian");
  assert.equal(suggestMcpName("npx -y @modelcontextprotocol/server-filesystem /tmp"), "filesystem");
  assert.equal(suggestMcpName("uvx mcp-server-git"), "git");
});

test("parses header and env lines cleanly", () => {
  assert.deepEqual(
    parseKeyValueLines("Authorization: Bearer abc\n\nX-Org: lume\ninvalid line", ":"),
    ["Authorization: Bearer abc", "X-Org: lume"],
  );
  assert.deepEqual(parseKeyValueLines("API_KEY=123\n\nDEBUG=true", "="), ["API_KEY=123", "DEBUG=true"]);
});
