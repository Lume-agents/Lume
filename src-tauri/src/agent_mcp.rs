//! The MCP servers each agent has configured, and whether they are connected.
//!
//! Configuration is read from the files each agent owns. Claude Code can also report live
//! health through `claude mcp list`, which is slow, so that probe is separate and cached.

use std::{
    collections::HashMap,
    env, fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

use crate::domain::AgentKind;

pub const MCP_LOGIN_EVENT: &str = "lume://mcp-login-event";
pub const MCP_CHANGED_EVENT: &str = "lume://mcp-changed";
const MCP_LOGIN_TIMEOUT: Duration = Duration::from_secs(300);
const MCP_ACTION_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServer {
    pub name: String,
    /// `stdio`, `http` or `sse`.
    pub transport: String,
    /// The URL, or the command with its arguments. Never environment values or headers.
    pub target: String,
    /// `user`, `project`, `local` or `account`.
    pub scope: String,
    /// `connected`, `needs_auth`, `failed`, `disabled` or `unknown`.
    pub status: String,
    /// What the server offers, when the agent reports it.
    pub tools: Vec<McpTool>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpTool {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpLoginEvent {
    pub login_id: String,
    pub agent: String,
    pub server_name: String,
    /// `starting`, `waiting_browser`, `succeeded`, `failed`, or `cancelled`.
    pub status: String,
    pub auth_url: Option<String>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpAddRequest {
    pub agent: String,
    pub name: String,
    /// `http`, `sse`, or `stdio`.
    pub transport: String,
    pub url: Option<String>,
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    /// `local`, `user`, or `project`.
    pub scope: Option<String>,
    #[serde(default)]
    pub headers: Vec<String>,
    #[serde(default)]
    pub env: Vec<String>,
    pub cwd: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpActionResult {
    pub ok: bool,
    pub message: String,
}

fn home() -> Option<PathBuf> {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn server(name: &str, transport: &str, target: String, scope: &str, status: &str) -> McpServer {
    McpServer {
        name: name.into(),
        transport: transport.into(),
        target,
        scope: scope.into(),
        status: status.into(),
        tools: Vec::new(),
    }
}

/// `mcp_status` entries of a Claude conversation, as servers.
pub fn parse_claude_live(entries: &[Value]) -> Vec<McpServer> {
    entries
        .iter()
        .filter_map(|entry| {
            let name = entry.get("name").and_then(Value::as_str)?;
            let config = entry.get("config").unwrap_or(&Value::Null);
            let mut item = from_json_entry(
                name,
                config,
                match entry.get("scope").and_then(Value::as_str) {
                    Some("claudeai") => "account",
                    Some(other) => other,
                    None => "user",
                },
            );
            if item.transport == "claudeai-proxy" {
                item.transport = "http".into();
            }
            item.status = match entry.get("status").and_then(Value::as_str) {
                Some("connected") => "connected",
                Some("needs-auth") => "needs_auth",
                Some("failed") => "failed",
                Some("disabled") => "disabled",
                _ => "unknown",
            }
            .into();
            item.tools = entry
                .get("tools")
                .and_then(Value::as_array)
                .map(|tools| {
                    tools
                        .iter()
                        .filter_map(|tool| {
                            Some(McpTool {
                                name: tool.get("name").and_then(Value::as_str)?.to_string(),
                                description: tool
                                    .get("description")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .lines()
                                    .next()
                                    .unwrap_or("")
                                    .chars()
                                    .take(160)
                                    .collect(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(item)
        })
        .collect()
}

fn from_json_entry(name: &str, entry: &Value, scope: &str) -> McpServer {
    // Antigravity still writes the legacy `serverUrl` key.
    let url = entry
        .get("url")
        .or_else(|| entry.get("serverUrl"))
        .and_then(Value::as_str);
    let transport = entry
        .get("type")
        .and_then(Value::as_str)
        .map(|kind| match kind {
            "local" => "stdio",
            "remote" => "http",
            other => other,
        })
        .unwrap_or(if url.is_some() { "http" } else { "stdio" });
    let command = match entry.get("command") {
        Some(Value::String(command)) => Some(command.clone()),
        Some(Value::Array(parts)) => Some(
            parts
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" "),
        ),
        _ => None,
    };
    let args = entry
        .get("args")
        .and_then(Value::as_array)
        .map(|args| {
            args.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    let target = url.map(str::to_string).unwrap_or_else(|| {
        format!("{} {}", command.unwrap_or_default(), args)
            .trim()
            .to_string()
    });
    let disabled = entry.get("enabled").and_then(Value::as_bool) == Some(false)
        || entry.get("disabled").and_then(Value::as_bool) == Some(true);
    server(
        name,
        transport,
        target,
        scope,
        if disabled { "disabled" } else { "unknown" },
    )
}

fn json_servers(value: &Value, key: &str, scope: &str) -> Vec<McpServer> {
    value
        .get(key)
        .and_then(Value::as_object)
        .map(|servers| {
            servers
                .iter()
                .map(|(name, entry)| from_json_entry(name, entry, scope))
                .collect()
        })
        .unwrap_or_default()
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

pub fn claude_configured(cwd: Option<&str>) -> Vec<McpServer> {
    let mut servers = Vec::new();
    if let Some(config) = home().and_then(|home| read_json(&home.join(".claude.json"))) {
        servers.extend(json_servers(&config, "mcpServers", "user"));
        if let Some(project) =
            cwd.and_then(|cwd| config.pointer(&format!("/projects/{}", pointer_escape(cwd))))
        {
            servers.extend(json_servers(project, "mcpServers", "local"));
        }
    }
    if let Some(project) = cwd.and_then(|cwd| read_json(&Path::new(cwd).join(".mcp.json"))) {
        servers.extend(json_servers(&project, "mcpServers", "project"));
    }
    servers
}

fn pointer_escape(value: &str) -> String {
    value.replace('~', "~0").replace('/', "~1")
}

/// Removes `//` and `/* */` comments outside of strings so JSONC parses as JSON.
fn strip_jsonc(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;
    while let Some(character) = chars.next() {
        if in_string {
            output.push(character);
            if character == '\\' {
                if let Some(next) = chars.next() {
                    output.push(next);
                }
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }
        match (character, chars.peek()) {
            ('"', _) => {
                in_string = true;
                output.push(character);
            }
            ('/', Some('/')) => {
                for next in chars.by_ref() {
                    if next == '\n' {
                        output.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut previous = ' ';
                for next in chars.by_ref() {
                    if previous == '*' && next == '/' {
                        break;
                    }
                    previous = next;
                }
            }
            _ => output.push(character),
        }
    }
    output
}

pub fn opencode_configured(cwd: Option<&str>) -> Vec<McpServer> {
    let mut servers = Vec::new();
    let mut read = |path: PathBuf, scope: &str| {
        if let Ok(text) = fs::read_to_string(path) {
            if let Ok(value) = serde_json::from_str::<Value>(&strip_jsonc(&text)) {
                servers.extend(json_servers(&value, "mcp", scope));
            }
        }
    };
    if let Some(home) = home() {
        read(home.join(".config/opencode/opencode.jsonc"), "user");
        read(home.join(".config/opencode/opencode.json"), "user");
    }
    if let Some(cwd) = cwd {
        read(Path::new(cwd).join("opencode.jsonc"), "project");
        read(Path::new(cwd).join("opencode.json"), "project");
    }
    servers
}

pub fn gemini_configured(cwd: Option<&str>) -> Vec<McpServer> {
    let mut servers = Vec::new();
    if let Some(config) = home().and_then(|home| read_json(&home.join(".gemini/settings.json"))) {
        servers.extend(json_servers(&config, "mcpServers", "user"));
    }
    if let Some(project) =
        cwd.and_then(|cwd| read_json(&Path::new(cwd).join(".gemini/settings.json")))
    {
        servers.extend(json_servers(&project, "mcpServers", "project"));
    }
    servers
}

/// Antigravity's global `mcp_config.json`, and the one each installed plugin may ship.
pub fn antigravity_configured() -> Vec<McpServer> {
    let Some(home) = home() else {
        return Vec::new();
    };
    let mut servers = read_json(&home.join(".gemini/config/mcp_config.json"))
        .map(|config| json_servers(&config, "mcpServers", "user"))
        .unwrap_or_default();
    if let Ok(entries) = fs::read_dir(home.join(".gemini/antigravity-cli/plugins")) {
        let mut plugins: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        plugins.sort();
        for plugin in plugins {
            if let Some(config) = read_json(&plugin.join("mcp_config.json")) {
                servers.extend(json_servers(&config, "mcpServers", "plugin"));
            }
        }
    }
    servers
}

/// `[mcp_servers.name]` tables of a Codex `config.toml`. Only the keys shown are read, so a
/// small line parser is enough and keeps secrets in `env` tables untouched.
pub fn parse_codex_config(text: &str, scope: &str) -> Vec<McpServer> {
    let mut servers: Vec<McpServer> = Vec::new();
    let mut current: Option<usize> = None;
    let mut command = String::new();
    let mut args = String::new();
    let flush = |servers: &mut Vec<McpServer>,
                 index: Option<usize>,
                 command: &mut String,
                 args: &mut String| {
        if let Some(index) = index {
            if servers[index].target.is_empty() {
                servers[index].target = format!("{command} {args}").trim().to_string();
            }
        }
        command.clear();
        args.clear();
    };
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            flush(&mut servers, current, &mut command, &mut args);
            current = None;
            if let Some(rest) = header.strip_prefix("mcp_servers.") {
                if !rest.contains('.')
                    || rest.starts_with('"')
                        && rest.matches('"').count() == 2
                        && rest.ends_with('"')
                {
                    let name = rest.trim_matches('"').to_string();
                    servers.push(server(&name, "stdio", String::new(), scope, "unknown"));
                    current = Some(servers.len() - 1);
                }
            }
            continue;
        }
        let Some(index) = current else { continue };
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        let unquoted = value.trim_matches('"').to_string();
        match key {
            "url" => {
                servers[index].transport = "http".into();
                servers[index].target = unquoted;
            }
            "command" => command = unquoted,
            "args" => {
                args = value
                    .trim_matches(['[', ']'])
                    .split(',')
                    .map(|part| part.trim().trim_matches('"'))
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
            }
            "enabled" if value == "false" => servers[index].status = "disabled".into(),
            _ => {}
        }
    }
    flush(&mut servers, current, &mut command, &mut args);
    servers
}

pub fn codex_configured(cwd: Option<&str>) -> Vec<McpServer> {
    let mut servers = Vec::new();
    let root = env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| home().map(|home| home.join(".codex")));
    if let Some(text) = root.and_then(|root| fs::read_to_string(root.join("config.toml")).ok()) {
        servers.extend(parse_codex_config(&text, "user"));
    }
    if let Some(text) =
        cwd.and_then(|cwd| fs::read_to_string(Path::new(cwd).join(".codex/config.toml")).ok())
    {
        servers.extend(parse_codex_config(&text, "project"));
    }
    servers
}

/// One status per line of `claude mcp list`: `name: target - ✔ Connected`.
pub fn parse_claude_health(output: &str) -> Vec<(String, String, String)> {
    output
        .lines()
        .filter_map(|line| {
            let (head, status) = line.rsplit_once(" - ")?;
            let (name, target) = head.split_once(": ")?;
            let lower = status.to_lowercase();
            let status = if lower.contains("connected") && !lower.contains("failed") {
                "connected"
            } else if lower.contains("auth") {
                "needs_auth"
            } else if lower.contains("fail") {
                "failed"
            } else {
                "unknown"
            };
            Some((
                name.trim().to_string(),
                target.trim().to_string(),
                status.to_string(),
            ))
        })
        .collect()
}

fn health_cache() -> &'static Mutex<HashMap<String, (Instant, Vec<(String, String, String)>)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, Vec<(String, String, String)>)>>> =
        OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn codex_health_cache() -> &'static Mutex<HashMap<String, (Instant, Vec<McpServer>)>> {
    static CACHE: OnceLock<Mutex<HashMap<String, (Instant, Vec<McpServer>)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Clears cached MCP live probes so the next read reflects recent login, add, or remove changes.
pub fn invalidate_cache() {
    if let Ok(mut cache) = health_cache().lock() {
        cache.clear();
    }
    if let Ok(mut cache) = codex_health_cache().lock() {
        cache.clear();
    }
}

/// Parses `codex mcp list --json` output into `McpServer` entries with live auth status.
pub fn parse_codex_live(output: &str) -> Vec<McpServer> {
    let Ok(Value::Array(entries)) = serde_json::from_str::<Value>(output.trim()) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            let name = entry.get("name").and_then(Value::as_str)?.trim();
            if name.is_empty() {
                return None;
            }
            let enabled = entry.get("enabled").and_then(Value::as_bool) != Some(false);
            let transport_obj = entry.get("transport");
            let raw_kind = transport_obj
                .and_then(|value| value.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("stdio");
            let (transport, target) = match raw_kind {
                "streamable_http" | "http" => (
                    "http",
                    transport_obj
                        .and_then(|value| value.get("url"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                ),
                "sse" => (
                    "sse",
                    transport_obj
                        .and_then(|value| value.get("url"))
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                ),
                _ => {
                    let cmd = transport_obj
                        .and_then(|value| value.get("command"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let args = transport_obj
                        .and_then(|value| value.get("args"))
                        .and_then(Value::as_array)
                        .map(|list| {
                            list.iter()
                                .filter_map(Value::as_str)
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .unwrap_or_default();
                    ("stdio", format!("{cmd} {args}").trim().to_string())
                }
            };
            let auth = entry
                .get("auth_status")
                .or_else(|| entry.get("authStatus"))
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_ascii_lowercase();
            let status = if !enabled {
                "disabled"
            } else {
                match auth.as_str() {
                    "not_logged_in" | "needs_auth" | "needs-auth" | "unauthenticated" => {
                        "needs_auth"
                    }
                    "oauth" | "bearer_token" | "authenticated" | "connected" => "connected",
                    _ => "unknown",
                }
            };
            Some(server(name, transport, target, "user", status))
        })
        .collect()
}

fn codex_health(cwd: Option<&str>) -> Result<Vec<McpServer>, String> {
    let cache_key = cwd.unwrap_or("").to_string();
    if let Ok(cache) = codex_health_cache().lock() {
        if let Some((at, value)) = cache.get(&cache_key) {
            if at.elapsed() < Duration::from_secs(60) {
                return Ok(value.clone());
            }
        }
    }
    let mut command = crate::executables::command("codex")?;
    command
        .args(["mcp", "list", "--json"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Some(dir) = cwd.map(Path::new).filter(|path| path.is_dir()) {
        command.current_dir(dir);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not start Codex: {error}"))?;
    let stdout = child.stdout.take().ok_or("Codex closed its output")?;
    let reader = thread::spawn(move || {
        let mut text = String::new();
        let _ = Read::read_to_string(&mut BufReader::new(stdout), &mut text);
        text
    });
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(20) {
        if child
            .try_wait()
            .map_err(|error| error.to_string())?
            .is_some()
        {
            break;
        }
        thread::sleep(Duration::from_millis(120));
    }
    let _ = child.kill();
    let _ = child.wait();
    let parsed = parse_codex_live(&reader.join().unwrap_or_default());
    if let Ok(mut cache) = codex_health_cache().lock() {
        cache.insert(cache_key, (Instant::now(), parsed.clone()));
    }
    Ok(parsed)
}

fn claude_health(cwd: &str) -> Result<Vec<(String, String, String)>, String> {
    if let Ok(cache) = health_cache().lock() {
        if let Some((at, value)) = cache.get(cwd) {
            if at.elapsed() < Duration::from_secs(60) {
                return Ok(value.clone());
            }
        }
    }
    let mut command = crate::executables::command("claude")?;
    command
        .args(["mcp", "list"])
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not start Claude: {error}"))?;
    let stdout = child.stdout.take().ok_or("Claude closed its output")?;
    let reader = thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut std::io::BufReader::new(stdout), &mut text);
        text
    });
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(45) {
        if child
            .try_wait()
            .map_err(|error| error.to_string())?
            .is_some()
        {
            break;
        }
        thread::sleep(Duration::from_millis(150));
    }
    let _ = child.kill();
    let _ = child.wait();
    let parsed = parse_claude_health(&reader.join().unwrap_or_default());
    if let Ok(mut cache) = health_cache().lock() {
        cache.insert(cwd.to_string(), (Instant::now(), parsed.clone()));
    }
    Ok(parsed)
}

/// The agent's MCP servers. With `probe`, Claude Code's live health is merged in and servers
/// that only exist on the account (claude.ai connectors) are added.
pub fn servers_for(
    agent: &AgentKind,
    cwd: Option<&str>,
    probe: bool,
) -> Result<Vec<McpServer>, String> {
    let mut servers = match agent {
        AgentKind::ClaudeCode | AgentKind::Claude => claude_configured(cwd),
        AgentKind::Codex => codex_configured(cwd),
        AgentKind::OpenCode => opencode_configured(cwd),
        AgentKind::Antigravity => antigravity_configured(),
        AgentKind::Gemini => gemini_configured(cwd),
        _ => Vec::new(),
    };
    if probe && matches!(agent, AgentKind::ClaudeCode | AgentKind::Claude) {
        let fallback_home = home().map(|path| path.to_string_lossy().into_owned());
        let probe_cwd = cwd
            .filter(|dir| Path::new(dir).is_dir())
            .or(fallback_home.as_deref());
        if let Some(cwd) = probe_cwd {
            // The control protocol answers with status and tools; the slower `claude mcp list` is the fallback.
            if let Ok(entries) = crate::claude_control::mcp_status(cwd) {
                let live = parse_claude_live(&entries);
                if !live.is_empty() {
                    servers = live;
                    servers.sort_by_key(|item| item.name.to_lowercase());
                    return Ok(servers);
                }
            }
            for (name, target, status) in claude_health(cwd)? {
                match servers.iter_mut().find(|item| item.name == name) {
                    Some(item) => item.status = status,
                    None => servers.push(server(
                        &name,
                        if target.starts_with("http") {
                            "http"
                        } else {
                            "stdio"
                        },
                        target,
                        "account",
                        &status,
                    )),
                }
            }
        }
    } else if probe && *agent == AgentKind::Codex {
        if let Ok(live) = codex_health(cwd) {
            for live_item in live {
                match servers.iter_mut().find(|item| item.name == live_item.name) {
                    Some(existing) => {
                        if existing.status != "disabled" || live_item.status == "disabled" {
                            existing.status = live_item.status;
                        }
                        if existing.target.is_empty() && !live_item.target.is_empty() {
                            existing.target = live_item.target;
                        }
                    }
                    None => servers.push(live_item),
                }
            }
        }
    }
    servers.sort_by(|left, right| left.name.to_lowercase().cmp(&right.name.to_lowercase()));
    servers.dedup_by(|left, right| left.name == right.name && left.scope == right.scope);
    Ok(servers)
}

pub fn normalize_agent_id(agent: &str) -> Option<&'static str> {
    match agent.trim().to_ascii_lowercase().as_str() {
        "claude" | "claude_code" | "claudecode" => Some("claude"),
        "codex" => Some("codex"),
        "antigravity" | "agy" => Some("antigravity"),
        "opencode" => Some("opencode"),
        "gemini" | "gemini_cli" => Some("gemini"),
        _ => None,
    }
}

pub fn servers_for_agent_id(
    agent: &str,
    cwd: Option<&str>,
    probe: bool,
) -> Result<Vec<McpServer>, String> {
    let kind = match normalize_agent_id(agent) {
        Some("claude") => AgentKind::ClaudeCode,
        Some("codex") => AgentKind::Codex,
        Some("antigravity") => AgentKind::Antigravity,
        Some("opencode") => AgentKind::OpenCode,
        Some("gemini") => AgentKind::Gemini,
        _ => return Ok(Vec::new()),
    };
    servers_for(&kind, cwd, probe)
}

struct ActiveLogin {
    cancelled: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
}

fn active_logins() -> &'static Mutex<HashMap<String, ActiveLogin>> {
    static MAP: OnceLock<Mutex<HashMap<String, ActiveLogin>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn next_login_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(1);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("mcp-login-{seq}")
}

fn strip_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\x1b' {
            match chars.peek() {
                Some('[') => {
                    chars.next();
                    for next in chars.by_ref() {
                        if next.is_ascii_alphabetic() {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    let mut prev = '\0';
                    for next in chars.by_ref() {
                        if next == '\x07' || (prev == '\x1b' && next == '\\') {
                            break;
                        }
                        prev = next;
                    }
                }
                _ => {}
            }
            continue;
        }
        if ch != '\r' {
            output.push(ch);
        }
    }
    output
}

/// Extracts the first non-localhost HTTP(S) authorization URL from CLI output.
pub fn extract_auth_url(line: &str) -> Option<String> {
    let cleaned = strip_ansi(line);
    for token in cleaned.split_whitespace() {
        let trimmed = token.trim_matches(|ch: char| {
            matches!(
                ch,
                '"' | '\'' | '(' | ')' | '[' | ']' | '<' | '>' | '{' | '}' | ',' | ';' | '.'
            )
        });
        let lower = trimmed.to_ascii_lowercase();
        if !(lower.starts_with("https://") || lower.starts_with("http://")) {
            continue;
        }
        let after_scheme = lower
            .strip_prefix("https://")
            .or_else(|| lower.strip_prefix("http://"))
            .unwrap_or("");
        if after_scheme.starts_with("localhost")
            || after_scheme.starts_with("127.0.0.1")
            || after_scheme.starts_with("[::1]")
        {
            continue;
        }
        if trimmed.len() >= 12 {
            return Some(trimmed.to_string());
        }
    }
    None
}

fn validate_server_name_for_login(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.chars().any(|ch| ch.is_control())
    {
        return Err("Invalid MCP server name".into());
    }
    Ok(trimmed.to_string())
}

fn validate_new_server_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.len() > 80
        || trimmed
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '/' | '\\'))
    {
        return Err("Server name must not contain spaces or slashes".into());
    }
    Ok(trimmed.to_string())
}

pub fn build_login_args(agent: &str, server_name: &str) -> Result<(&'static str, Vec<String>), String> {
    let name = validate_server_name_for_login(server_name)?;
    let normalized = normalize_agent_id(agent).ok_or_else(|| format!("Unsupported agent: {agent}"))?;
    match normalized {
        "claude" => Ok(("claude", vec!["mcp".into(), "login".into(), name])),
        "codex" => Ok(("codex", vec!["mcp".into(), "login".into(), name])),
        "opencode" => Ok(("opencode", vec!["mcp".into(), "auth".into(), name])),
        _ => Err(format!("MCP OAuth login is not supported via CLI for {normalized}")),
    }
}

pub fn build_logout_args(agent: &str, server_name: &str) -> Result<(&'static str, Vec<String>), String> {
    let name = validate_server_name_for_login(server_name)?;
    let normalized = normalize_agent_id(agent).ok_or_else(|| format!("Unsupported agent: {agent}"))?;
    match normalized {
        "claude" => Ok(("claude", vec!["mcp".into(), "logout".into(), name])),
        "codex" => Ok(("codex", vec!["mcp".into(), "logout".into(), name])),
        _ => Err(format!("MCP logout is not supported via CLI for {normalized}")),
    }
}

pub fn build_remove_args(
    agent: &str,
    server_name: &str,
    scope: Option<&str>,
) -> Result<(&'static str, Vec<String>), String> {
    let name = validate_server_name_for_login(server_name)?;
    let normalized = normalize_agent_id(agent).ok_or_else(|| format!("Unsupported agent: {agent}"))?;
    match normalized {
        "claude" => {
            let mut args = vec!["mcp".into(), "remove".into()];
            if let Some(scope) = scope.filter(|s| matches!(*s, "local" | "user" | "project")) {
                args.push("--scope".into());
                args.push(scope.into());
            }
            args.push(name);
            Ok(("claude", args))
        }
        "codex" => Ok(("codex", vec!["mcp".into(), "remove".into(), name])),
        "antigravity" => Ok(("agy", vec!["mcp".into(), "remove".into(), name])),
        _ => Err(format!("Removing MCP servers is not supported via CLI for {normalized}")),
    }
}

pub fn build_toggle_args(
    agent: &str,
    server_name: &str,
    enabled: bool,
) -> Result<(&'static str, Vec<String>), String> {
    let name = validate_server_name_for_login(server_name)?;
    let normalized = normalize_agent_id(agent).ok_or_else(|| format!("Unsupported agent: {agent}"))?;
    match normalized {
        "antigravity" => Ok((
            "agy",
            vec![
                "mcp".into(),
                if enabled { "enable" } else { "disable" }.into(),
                name,
            ],
        )),
        _ => Err(format!("Toggling MCP servers is not supported via CLI for {normalized}")),
    }
}

pub fn build_add_args(request: &McpAddRequest) -> Result<(&'static str, Vec<String>), String> {
    let normalized =
        normalize_agent_id(&request.agent).ok_or_else(|| format!("Unsupported agent: {}", request.agent))?;
    let name = validate_new_server_name(&request.name)?;
    let transport = request.transport.trim().to_ascii_lowercase();
    if !matches!(transport.as_str(), "http" | "sse" | "stdio") {
        return Err(format!("Unsupported transport: {}", request.transport));
    }
    let clean_headers: Vec<String> = request
        .headers
        .iter()
        .map(|h| h.trim())
        .filter(|h| !h.is_empty())
        .map(|h| {
            if !h.contains(':') || h.chars().any(char::is_control) {
                Err("HTTP headers must be in 'Header-Name: value' format".into())
            } else {
                Ok(h.to_string())
            }
        })
        .collect::<Result<Vec<_>, String>>()?;
    let clean_env: Vec<String> = request
        .env
        .iter()
        .map(|e| e.trim())
        .filter(|e| !e.is_empty())
        .map(|e| {
            let valid = e
                .split_once('=')
                .is_some_and(|(k, _)| !k.trim().is_empty() && !k.chars().any(char::is_whitespace))
                && !e.chars().any(char::is_control);
            if !valid {
                Err("Environment variables must be in 'KEY=value' format".into())
            } else {
                Ok(e.to_string())
            }
        })
        .collect::<Result<Vec<_>, String>>()?;

    let validated_url = || -> Result<String, String> {
        let url = request.url.as_deref().unwrap_or("").trim();
        let lower = url.to_ascii_lowercase();
        if !(lower.starts_with("https://") || lower.starts_with("http://"))
            || url.chars().any(|ch| ch.is_whitespace() || ch.is_control())
        {
            return Err("Enter a valid http:// or https:// MCP server URL".into());
        }
        Ok(url.to_string())
    };
    let validated_command = || -> Result<(String, Vec<String>), String> {
        let cmd = request.command.as_deref().unwrap_or("").trim();
        if cmd.is_empty() || cmd.starts_with('-') || cmd.chars().any(char::is_control) {
            return Err("Enter a valid command to launch the MCP server".into());
        }
        let args: Vec<String> = request
            .args
            .iter()
            .filter(|arg| !arg.is_empty())
            .map(|arg| {
                if arg.chars().any(char::is_control) {
                    Err("Command arguments cannot contain control characters".into())
                } else {
                    Ok(arg.clone())
                }
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok((cmd.to_string(), args))
    };

    match normalized {
        "claude" => {
            let scope = match request.scope.as_deref().unwrap_or("user") {
                "local" => "local",
                "project" => "project",
                _ => "user",
            };
            let mut args = vec![
                "mcp".into(),
                "add".into(),
                "--scope".into(),
                scope.into(),
                "--transport".into(),
                transport.clone(),
            ];
            if transport == "stdio" {
                let (cmd, cmd_args) = validated_command()?;
                // Note: `-e` is variadic in Commander.js, so `<name>` goes before `-e` and `--` terminates `-e`.
                args.push(name);
                for pair in clean_env {
                    args.push("-e".into());
                    args.push(pair);
                }
                args.push("--".into());
                args.push(cmd);
                args.extend(cmd_args);
            } else {
                let url = validated_url()?;
                // Note: `--header` is variadic in Commander.js, so `<name> <url>` go before `--header`.
                args.push(name);
                args.push(url);
                for header in clean_headers {
                    args.push("--header".into());
                    args.push(header);
                }
            }
            Ok(("claude", args))
        }
        "codex" => {
            let mut args = vec!["mcp".into(), "add".into(), name];
            if transport == "stdio" {
                let (cmd, cmd_args) = validated_command()?;
                for pair in clean_env {
                    args.push("--env".into());
                    args.push(pair);
                }
                args.push("--".into());
                args.push(cmd);
                args.extend(cmd_args);
            } else {
                let url = validated_url()?;
                args.push("--url".into());
                args.push(url);
            }
            Ok(("codex", args))
        }
        "antigravity" => {
            // `agy mcp add` requires all flags BEFORE `<name>`.
            let agy_transport = if transport == "stdio" { "stdio" } else { "http" };
            let mut args = vec!["mcp".into(), "add".into(), "-t".into(), agy_transport.into()];
            if agy_transport == "stdio" {
                let (cmd, cmd_args) = validated_command()?;
                for pair in clean_env {
                    args.push("-e".into());
                    args.push(pair);
                }
                args.push(name);
                args.push("--".into());
                args.push(cmd);
                args.extend(cmd_args);
            } else {
                let url = validated_url()?;
                for header in clean_headers {
                    args.push("-H".into());
                    args.push(header);
                }
                args.push(name);
                args.push(url);
            }
            Ok(("agy", args))
        }
        _ => Err(format!("Adding MCP servers is not supported via CLI for {normalized}")),
    }
}

fn run_mcp_cli(cli: &str, args: &[String], cwd: Option<&str>) -> Result<McpActionResult, String> {
    let mut command = crate::executables::command(cli)?;
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd.map(Path::new).filter(|path| path.is_dir()) {
        command.current_dir(dir);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not start {cli}: {error}"))?;
    let _owned = (cli == "claude").then(|| crate::claude_control::OwnedProcess::new(child.id()));
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let out_reader = thread::spawn(move || {
        let mut text = String::new();
        if let Some(stream) = stdout {
            let _ = Read::read_to_string(&mut BufReader::new(stream), &mut text);
        }
        text
    });
    let err_reader = thread::spawn(move || {
        let mut text = String::new();
        if let Some(stream) = stderr {
            let _ = Read::read_to_string(&mut BufReader::new(stream), &mut text);
        }
        text
    });
    let started = Instant::now();
    let mut exit_status = None;
    while started.elapsed() < MCP_ACTION_TIMEOUT {
        if let Some(status) = child.try_wait().map_err(|error| error.to_string())? {
            exit_status = Some(status);
            break;
        }
        thread::sleep(Duration::from_millis(120));
    }
    if exit_status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
        return Err(format!("{cli} timed out while updating MCP configuration"));
    }
    let stdout_text = strip_ansi(&out_reader.join().unwrap_or_default());
    let stderr_text = strip_ansi(&err_reader.join().unwrap_or_default());
    let ok = exit_status.is_some_and(|status| status.success());
    let pick_line = |text: &str| {
        text.lines()
            .map(str::trim)
            .rfind(|line| !line.is_empty())
            .unwrap_or_default()
            .to_string()
    };
    let message = if ok {
        let line = pick_line(&stdout_text);
        if line.is_empty() {
            pick_line(&stderr_text)
        } else {
            line
        }
    } else {
        let line = pick_line(&stderr_text);
        if line.is_empty() {
            pick_line(&stdout_text)
        } else {
            line
        }
    };
    Ok(McpActionResult { ok, message })
}

fn emit_mcp_changed(app: &AppHandle, agent: &str, cwd: Option<&str>) {
    invalidate_cache();
    let _ = app.emit(
        MCP_CHANGED_EVENT,
        json!({
            "agent": normalize_agent_id(agent).unwrap_or(agent),
            "cwd": cwd,
        }),
    );
}

/// Starts an interactive OAuth login flow via the agent's CLI (`claude mcp login` / `codex mcp login`)
/// in the background, streaming status & any captured authorization URL through `lume://mcp-login-event`.
pub fn start_mcp_login(
    app: AppHandle,
    agent: String,
    server_name: String,
    cwd: Option<String>,
) -> Result<String, String> {
    let (cli, args) = build_login_args(&agent, &server_name)?;
    let normalized_agent = normalize_agent_id(&agent).unwrap_or(&agent).to_string();
    let login_id = next_login_id();

    let mut command = crate::executables::command(cli)?;
    command
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(dir) = cwd.as_deref().map(Path::new).filter(|path| path.is_dir()) {
        command.current_dir(dir);
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }

    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not start {cli}: {error}"))?;
    let pid = child.id();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let cancelled = Arc::new(AtomicBool::new(false));
    let child_handle = Arc::new(Mutex::new(Some(child)));
    if let Ok(mut map) = active_logins().lock() {
        map.insert(
            login_id.clone(),
            ActiveLogin {
                cancelled: Arc::clone(&cancelled),
                child: Arc::clone(&child_handle),
            },
        );
    }

    let _ = app.emit(
        MCP_LOGIN_EVENT,
        McpLoginEvent {
            login_id: login_id.clone(),
            agent: normalized_agent.clone(),
            server_name: server_name.clone(),
            status: "waiting_browser".into(),
            auth_url: None,
            message: None,
        },
    );

    let captured_url = Arc::new(Mutex::new(None::<String>));
    let recent_lines = Arc::new(Mutex::new(Vec::<String>::new()));

    let spawn_reader = |stream: Option<Box<dyn Read + Send>>,
                        app: AppHandle,
                        login_id: String,
                        agent: String,
                        server_name: String,
                        captured_url: Arc<Mutex<Option<String>>>,
                        recent_lines: Arc<Mutex<Vec<String>>>| {
        thread::spawn(move || {
            let Some(stream) = stream else { return };
            for raw in BufReader::new(stream).lines().map_while(Result::ok) {
                let cleaned = strip_ansi(&raw).trim().to_string();
                if cleaned.is_empty() {
                    continue;
                }
                if let Ok(mut lines) = recent_lines.lock() {
                    lines.push(cleaned.clone());
                    if lines.len() > 24 {
                        let excess = lines.len() - 24;
                        lines.drain(0..excess);
                    }
                }
                if let Some(url) = extract_auth_url(&cleaned) {
                    let should_emit = captured_url
                        .lock()
                        .ok()
                        .map(|mut slot| {
                            if slot.as_deref() == Some(url.as_str()) {
                                false
                            } else {
                                *slot = Some(url.clone());
                                true
                            }
                        })
                        .unwrap_or(false);
                    if should_emit {
                        let _ = app.emit(
                            MCP_LOGIN_EVENT,
                            McpLoginEvent {
                                login_id: login_id.clone(),
                                agent: agent.clone(),
                                server_name: server_name.clone(),
                                status: "waiting_browser".into(),
                                auth_url: Some(url),
                                message: None,
                            },
                        );
                    }
                }
            }
        })
    };

    let out_thread = spawn_reader(
        stdout.map(|s| Box::new(s) as Box<dyn Read + Send>),
        app.clone(),
        login_id.clone(),
        normalized_agent.clone(),
        server_name.clone(),
        Arc::clone(&captured_url),
        Arc::clone(&recent_lines),
    );
    let err_thread = spawn_reader(
        stderr.map(|s| Box::new(s) as Box<dyn Read + Send>),
        app.clone(),
        login_id.clone(),
        normalized_agent.clone(),
        server_name.clone(),
        Arc::clone(&captured_url),
        Arc::clone(&recent_lines),
    );

    let returned_id = login_id.clone();
    thread::spawn(move || {
        let _owned = (cli == "claude").then(|| crate::claude_control::OwnedProcess::new(pid));
        let started = Instant::now();
        let mut final_status = None;
        let mut timed_out = false;
        loop {
            if cancelled.load(Ordering::Relaxed) {
                if let Ok(mut guard) = child_handle.lock() {
                    if let Some(child) = guard.as_mut() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                }
                break;
            }
            let wait_result = child_handle
                .lock()
                .ok()
                .and_then(|mut guard| guard.as_mut().and_then(|child| child.try_wait().ok().flatten()));
            if let Some(status) = wait_result {
                final_status = Some(status);
                break;
            }
            if started.elapsed() >= MCP_LOGIN_TIMEOUT {
                timed_out = true;
                if let Ok(mut guard) = child_handle.lock() {
                    if let Some(child) = guard.as_mut() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                }
                break;
            }
            thread::sleep(Duration::from_millis(150));
        }

        if let Ok(mut map) = active_logins().lock() {
            map.remove(&login_id);
        }
        let _ = out_thread.join();
        let _ = err_thread.join();

        let auth_url = captured_url.lock().ok().and_then(|guard| guard.clone());
        let last_line = recent_lines
            .lock()
            .ok()
            .and_then(|lines| lines.iter().rev().find(|l| !l.is_empty()).cloned());

        if cancelled.load(Ordering::Relaxed) {
            let _ = app.emit(
                MCP_LOGIN_EVENT,
                McpLoginEvent {
                    login_id,
                    agent: normalized_agent,
                    server_name,
                    status: "cancelled".into(),
                    auth_url,
                    message: None,
                },
            );
        } else if timed_out {
            let _ = app.emit(
                MCP_LOGIN_EVENT,
                McpLoginEvent {
                    login_id,
                    agent: normalized_agent,
                    server_name,
                    status: "failed".into(),
                    auth_url,
                    message: Some("Sign-in timed out before completing in the browser.".into()),
                },
            );
        } else if final_status.is_some_and(|status| status.success()) {
            emit_mcp_changed(&app, &normalized_agent, cwd.as_deref());
            let _ = app.emit(
                MCP_LOGIN_EVENT,
                McpLoginEvent {
                    login_id,
                    agent: normalized_agent,
                    server_name,
                    status: "succeeded".into(),
                    auth_url,
                    message: last_line,
                },
            );
        } else {
            let _ = app.emit(
                MCP_LOGIN_EVENT,
                McpLoginEvent {
                    login_id,
                    agent: normalized_agent,
                    server_name,
                    status: "failed".into(),
                    auth_url,
                    message: Some(
                        last_line.unwrap_or_else(|| "MCP sign-in did not complete.".into()),
                    ),
                },
            );
        }
    });

    Ok(returned_id)
}

pub fn cancel_mcp_login(login_id: &str) -> bool {
    let entry = active_logins()
        .lock()
        .ok()
        .and_then(|mut map| map.remove(login_id));
    let Some(entry) = entry else {
        return false;
    };
    entry.cancelled.store(true, Ordering::Relaxed);
    if let Ok(mut guard) = entry.child.lock() {
        if let Some(child) = guard.as_mut() {
            let _ = child.kill();
        }
    }
    true
}

pub fn logout_mcp_server(
    app: &AppHandle,
    agent: &str,
    server_name: &str,
    cwd: Option<&str>,
) -> Result<McpActionResult, String> {
    let (cli, args) = build_logout_args(agent, server_name)?;
    let result = run_mcp_cli(cli, &args, cwd)?;
    if result.ok {
        emit_mcp_changed(app, agent, cwd);
    }
    Ok(result)
}

pub fn add_mcp_server(app: &AppHandle, request: &McpAddRequest) -> Result<McpActionResult, String> {
    let (cli, args) = build_add_args(request)?;
    let result = run_mcp_cli(cli, &args, request.cwd.as_deref())?;
    if result.ok {
        emit_mcp_changed(app, &request.agent, request.cwd.as_deref());
    }
    Ok(result)
}

pub fn remove_mcp_server(
    app: &AppHandle,
    agent: &str,
    server_name: &str,
    scope: Option<&str>,
    cwd: Option<&str>,
) -> Result<McpActionResult, String> {
    let (cli, args) = build_remove_args(agent, server_name, scope)?;
    let result = run_mcp_cli(cli, &args, cwd)?;
    if result.ok {
        emit_mcp_changed(app, agent, cwd);
    }
    Ok(result)
}

pub fn toggle_mcp_server(
    app: &AppHandle,
    agent: &str,
    server_name: &str,
    enabled: bool,
    cwd: Option<&str>,
) -> Result<McpActionResult, String> {
    let (cli, args) = build_toggle_args(agent, server_name, enabled)?;
    let result = run_mcp_cli(cli, &args, cwd)?;
    if result.ok {
        emit_mcp_changed(app, agent, cwd);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn codex_config_lists_servers_without_secrets() {
        let servers = parse_codex_config(
            "model = \"x\"\n[mcp_servers.docs]\nurl = \"https://mcp.example.com/mcp\"\n[mcp_servers.atlassian]\ncommand = \"npx\"\nargs = [\"-y\", \"mcp-remote\"]\nenabled = false\n[mcp_servers.atlassian.env]\nTOKEN = \"secret\"\n[other]\nkey = 1\n",
            "user",
        );
        assert_eq!(servers.len(), 2);
        assert_eq!(
            (servers[0].transport.as_str(), servers[0].target.as_str()),
            ("http", "https://mcp.example.com/mcp")
        );
        assert_eq!(servers[1].target, "npx -y mcp-remote");
        assert_eq!(servers[1].status, "disabled");
        assert!(servers.iter().all(|item| !item.target.contains("secret")));
    }

    #[test]
    fn jsonc_comments_are_removed_but_urls_survive() {
        let text = "{ // comment\n \"mcp\": { \"a\": { \"type\": \"remote\", \"url\": \"https://x.test/mcp\" /* c */ } } }";
        let value: Value = serde_json::from_str(&strip_jsonc(text)).expect("json");
        let servers = json_servers(&value, "mcp", "user");
        assert_eq!(servers[0].target, "https://x.test/mcp");
        assert_eq!(servers[0].transport, "http");
    }

    #[test]
    fn claude_live_status_carries_tools() {
        let entries = vec![
            json!({
                "name": "docs", "status": "connected", "scope": "user",
                "config": { "type": "http", "url": "https://x.test/mcp" },
                "tools": [{ "name": "search", "description": "Search the docs.\nMore text" }]
            }),
            json!({ "name": "claude.ai Claude Docs", "status": "needs-auth", "scope": "claudeai", "config": { "type": "claudeai-proxy", "url": "https://x.test/p" } }),
        ];
        let servers = parse_claude_live(&entries);
        assert_eq!(servers[0].tools[0].description, "Search the docs.");
        assert_eq!(
            (
                servers[1].status.as_str(),
                servers[1].scope.as_str(),
                servers[1].transport.as_str()
            ),
            ("needs_auth", "account", "http")
        );
    }

    #[test]
    fn claude_entries_and_health_lines_are_understood() {
        let entry = json!({ "command": "node", "args": ["server.js"], "env": { "KEY": "secret" } });
        let item = from_json_entry("local", &entry, "user");
        assert_eq!(
            (item.transport.as_str(), item.target.as_str()),
            ("stdio", "node server.js")
        );
        let health = parse_claude_health(
            "Checking MCP server health…\n\nclaude.ai Claude Docs: https://api.anthropic.com/v1/pages/mcp - ✔ Connected\nplaywright: npx playwright-mcp - ✗ Failed to connect\nnotion: https://mcp.notion.com/mcp - ⚠ Needs authentication\n",
        );
        assert_eq!(
            health
                .iter()
                .map(|item| item.2.as_str())
                .collect::<Vec<_>>(),
            ["connected", "failed", "needs_auth"]
        );
        assert_eq!(health[0].0, "claude.ai Claude Docs");
    }

    #[test]
    fn antigravity_entries_written_by_agy_mcp_add_are_understood() {
        let config = json!({ "mcpServers": {
            "demo": { "command": "npx", "args": ["-y", "some-mcp"], "disabled": false },
            "web": { "serverUrl": "https://example.com/mcp", "disabled": true,
                     "headers": { "Authorization": "Bearer secret" } }
        }});
        let servers = json_servers(&config, "mcpServers", "user");
        let shown: Vec<_> = servers
            .iter()
            .map(|item| {
                (
                    item.name.as_str(),
                    item.transport.as_str(),
                    item.target.as_str(),
                    item.status.as_str(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("demo", "stdio", "npx -y some-mcp", "unknown"),
                ("web", "http", "https://example.com/mcp", "disabled"),
            ]
        );
    }

    #[test]
    fn codex_live_json_maps_auth_status_and_transports() {
        let output = r#"[
            {
                "name": "atlassian",
                "enabled": true,
                "transport": { "type": "streamable_http", "url": "https://mcp.atlassian.com/v2/mcp" },
                "auth_status": "not_logged_in"
            },
            {
                "name": "notion",
                "enabled": true,
                "transport": { "type": "streamable_http", "url": "https://mcp.notion.com/mcp" },
                "auth_status": "oauth"
            },
            {
                "name": "localfs",
                "enabled": false,
                "transport": { "type": "stdio", "command": "npx", "args": ["-y", "fs-mcp"] },
                "auth_status": "unsupported"
            }
        ]"#;
        let servers = parse_codex_live(output);
        assert_eq!(servers.len(), 3);
        assert_eq!(
            (servers[0].name.as_str(), servers[0].status.as_str(), servers[0].transport.as_str()),
            ("atlassian", "needs_auth", "http")
        );
        assert_eq!(
            (servers[1].name.as_str(), servers[1].status.as_str()),
            ("notion", "connected")
        );
        assert_eq!(
            (servers[2].name.as_str(), servers[2].status.as_str(), servers[2].target.as_str()),
            ("localfs", "disabled", "npx -y fs-mcp")
        );
    }

    #[test]
    fn auth_url_extraction_strips_ansi_and_skips_loopback() {
        assert_eq!(
            extract_auth_url("Listening on http://127.0.0.1:41923/callback"),
            None
        );
        assert_eq!(
            extract_auth_url("Open \x1b[4mhttps://auth.atlassian.com/authorize?client_id=abc\x1b[0m."),
            Some("https://auth.atlassian.com/authorize?client_id=abc".to_string())
        );
    }

    #[test]
    fn build_add_args_formats_each_cli_safely() {
        let claude_http = build_add_args(&McpAddRequest {
            agent: "claude_code".into(),
            name: "notion".into(),
            transport: "http".into(),
            url: Some("https://mcp.notion.com/mcp".into()),
            command: None,
            args: vec![],
            scope: Some("local".into()),
            headers: vec!["Authorization: Bearer tok".into()],
            env: vec![],
            cwd: None,
        })
        .expect("claude http");
        assert_eq!(
            claude_http,
            (
                "claude",
                vec![
                    "mcp".into(),
                    "add".into(),
                    "--scope".into(),
                    "local".into(),
                    "--transport".into(),
                    "http".into(),
                    "notion".into(),
                    "https://mcp.notion.com/mcp".into(),
                    "--header".into(),
                    "Authorization: Bearer tok".into(),
                ]
            )
        );

        let claude_stdio = build_add_args(&McpAddRequest {
            agent: "claude".into(),
            name: "fs".into(),
            transport: "stdio".into(),
            url: None,
            command: Some("npx".into()),
            args: vec!["-y".into(), "@modelcontextprotocol/server-filesystem".into()],
            scope: Some("user".into()),
            headers: vec![],
            env: vec!["ROOT=/tmp".into()],
            cwd: None,
        })
        .expect("claude stdio");
        assert_eq!(
            claude_stdio.1,
            vec![
                "mcp",
                "add",
                "--scope",
                "user",
                "--transport",
                "stdio",
                "fs",
                "-e",
                "ROOT=/tmp",
                "--",
                "npx",
                "-y",
                "@modelcontextprotocol/server-filesystem",
            ]
        );

        let codex_http = build_add_args(&McpAddRequest {
            agent: "codex".into(),
            name: "atlassian".into(),
            transport: "http".into(),
            url: Some("https://mcp.atlassian.com/v2/mcp".into()),
            command: None,
            args: vec![],
            scope: None,
            headers: vec![],
            env: vec![],
            cwd: None,
        })
        .expect("codex http");
        assert_eq!(
            codex_http,
            (
                "codex",
                vec![
                    "mcp".into(),
                    "add".into(),
                    "atlassian".into(),
                    "--url".into(),
                    "https://mcp.atlassian.com/v2/mcp".into(),
                ]
            )
        );

        let agy_http = build_add_args(&McpAddRequest {
            agent: "antigravity".into(),
            name: "linear".into(),
            transport: "http".into(),
            url: Some("https://mcp.linear.app/mcp".into()),
            command: None,
            args: vec![],
            scope: None,
            headers: vec!["X-Key: 123".into()],
            env: vec![],
            cwd: None,
        })
        .expect("agy http");
        assert_eq!(
            agy_http,
            (
                "agy",
                vec![
                    "mcp".into(),
                    "add".into(),
                    "-t".into(),
                    "http".into(),
                    "-H".into(),
                    "X-Key: 123".into(),
                    "linear".into(),
                    "https://mcp.linear.app/mcp".into(),
                ]
            )
        );

        // Login allows spaces (claude.ai connectors), rejects flags.
        assert_eq!(
            build_login_args("claude_code", "claude.ai Claude Docs").expect("connector login"),
            ("claude", vec!["mcp".into(), "login".into(), "claude.ai Claude Docs".into()])
        );
        assert!(build_login_args("claude", "--bad").is_err());
    }
}
