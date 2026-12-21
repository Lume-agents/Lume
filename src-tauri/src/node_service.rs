use std::{
    env,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process, thread,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use sysinfo::{Pid, System};

use crate::{
    distributed_protocol::{
        NodeCapability, TransportKind, MAX_PROTOCOL_VERSION, MIN_PROTOCOL_VERSION,
    },
    node_client,
    node_identity::{verify as verify_node_statement, NodeIdentity, SignedDeviceStatement},
    node_network::NodeNetworkServer,
    node_pairing,
    state::now_millis,
};

const CONFIG_FILE: &str = "node.json";
/// The hosted Relay a Node uses when it is turned on without one.
pub const DEFAULT_RELAY: &str = "https://relay.lumeagents.dev";
const RUNTIME_FILE: &str = "runtime.json";
const LOCK_FILE: &str = "node.lock";
const LOG_FILE: &str = "node.log";
const CONTROL_POLL_INTERVAL: Duration = Duration::from_secs(2);
const HEARTBEAT_INTERVAL_MS: i64 = 30_000;
const HEARTBEAT_STALE_MS: i64 = 90_000;
const MAX_LOG_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NodeConfig {
    pub enabled: bool,
    pub start_at_login: bool,
    pub node_id: String,
    pub display_name: String,
    pub listen_address: std::net::IpAddr,
    pub listen_port: u16,
    pub ollama_inventory_enabled: bool,
    pub ollama_port: u16,
    pub allowed_project_roots: Vec<PathBuf>,
    /// Lume Relay the Node connects to for access from other networks; `None` keeps the Node LAN-only.
    pub relay_url: Option<String>,
    /// Lets paired devices read what was said in this computer's sessions. Off until its owner turns it on.
    pub share_conversations: bool,
    /// Lets paired devices also see tool calls, command outputs, file diffs and attachment names. Off by default.
    pub share_activity_details: bool,
    /// Lets paired devices send prompts to this computer's sessions. Off until its owner turns it on.
    pub allow_prompts: bool,
    /// Lets paired devices allow once or deny what this computer's sessions wait for. Off until its owner turns it on.
    pub allow_approvals: bool,
}

impl Default for NodeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            start_at_login: false,
            node_id: new_node_id(),
            display_name: System::host_name().unwrap_or_else(|| "Lume Node".into()),
            listen_address: std::net::Ipv4Addr::LOCALHOST.into(),
            listen_port: 43_132,
            ollama_inventory_enabled: true,
            ollama_port: 11_434,
            allowed_project_roots: Vec::new(),
            relay_url: None,
            share_conversations: false,
            share_activity_details: false,
            allow_prompts: false,
            allow_approvals: false,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeLifecycle {
    Disabled,
    Offline,
    Running,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineSnapshot {
    pub hostname: String,
    pub operating_system: String,
    pub architecture: String,
    pub logical_cpu_count: usize,
    pub total_memory_bytes: u64,
    pub available_memory_bytes: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeHealth {
    pub lifecycle: NodeLifecycle,
    pub enabled: bool,
    pub node_id: String,
    pub display_name: String,
    pub identity_algorithm: String,
    pub identity_fingerprint: String,
    pub identity_attestation: SignedDeviceStatement,
    pub process_id: Option<u32>,
    pub started_at: Option<i64>,
    pub heartbeat_at: Option<i64>,
    pub protocol_minimum: u16,
    pub protocol_maximum: u16,
    pub capabilities: Vec<NodeCapability>,
    pub transports: Vec<TransportKind>,
    pub network: Option<NodeNetworkHealth>,
    pub machine: MachineSnapshot,
    /// The Relay this Node uses, and whether the running Node is connected to it now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay_connected: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NodeNetworkHealth {
    pub address: std::net::IpAddr,
    pub port: u16,
    pub discovery_available: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct NodeRuntime {
    process_id: u32,
    process_started_at: u64,
    started_at: i64,
    heartbeat_at: i64,
    #[serde(default)]
    network_port: Option<u16>,
    #[serde(default)]
    network_address: Option<std::net::IpAddr>,
    #[serde(default)]
    discovery_available: bool,
    #[serde(default)]
    otp_auth_version: u8,
}

pub fn run_cli(arguments: &[String]) -> i32 {
    crate::cli_ui::prepare_terminal();
    let plain = arguments.iter().any(|argument| argument == "--json");
    crate::cli_ui::show_qr(arguments.iter().any(|argument| argument == "--qr"));
    let arguments = arguments.iter().filter(|argument| !matches!(argument.as_str(), "--json" | "--qr")).cloned().collect::<Vec<_>>();
    // No command (only options, such as --state-dir) opens the menu in a terminal.
    let command = arguments.first().map(String::as_str).filter(|value| !value.starts_with("--")).unwrap_or("menu");
    if command == "menu" {
        return run_menu(&arguments);
    }
    match run_cli_inner(&arguments) {
        Ok(message) => {
            if let Some(message) = message {
                let rendered = (!plain && crate::cli_ui::is_terminal())
                    .then(|| serde_json::from_str::<serde_json::Value>(&message).ok())
                    .flatten()
                    .and_then(|value| crate::cli_ui::pretty(command, &value));
                match rendered {
                    Some(text) => println!("{text}"),
                    None if matches!(command, "help" | "--help" | "-h") && crate::cli_ui::is_terminal() => {
                        print!("{}", crate::cli_ui::banner());
                        println!("{message}");
                    }
                    None => println!("{message}"),
                }
            }
            0
        }
        Err(error) => {
            eprintln!("Lume Node: {error}");
            1
        }
    }
}

fn run_menu(arguments: &[String]) -> i32 {
    if !crate::cli_ui::is_interactive() {
        println!("{}", help_text());
        return 0;
    }
    // Keep `--state-dir PATH` for every action the menu runs.
    let state_arguments = arguments
        .iter()
        .position(|argument| argument == "--state-dir")
        .map(|index| arguments[index..].iter().take(2).cloned().collect::<Vec<_>>())
        .unwrap_or_default();
    match crate::cli_ui::menu(&state_arguments, &|command| run_cli_inner(command)) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Lume Node: {error}");
            1
        }
    }
}

fn run_cli_inner(arguments: &[String]) -> Result<Option<String>, String> {
    let command = arguments.first().map(String::as_str).unwrap_or("help");
    let state_directory = state_directory(arguments)?;
    match command {
        "listen" => {
            let address = positional_argument(arguments, 1)
                .ok_or("listen requires a local interface IP address")?
                .parse()
                .map_err(|_| "invalid Node listen address")?;
            let mut config = load_or_create_config(&state_directory)?;
            config.listen_address = address;
            save_config(&state_directory, &config)?;
            Ok(Some(json(&serde_json::json!({
                "listenAddress": address,
                "restartRequired": true
            }))?))
        }
        "enable" => {
            let mut config = load_or_create_config(&state_directory)?;
            config.enabled = true;
            save_config(&state_directory, &config)?;
            append_log(&state_directory, "Node enabled")?;
            Ok(Some(json(&health(&state_directory)?)?))
        }
        "disable" => {
            let mut config = load_or_create_config(&state_directory)?;
            config.enabled = false;
            save_config(&state_directory, &config)?;
            append_log(&state_directory, "Node disabled")?;
            Ok(Some(json(&health(&state_directory)?)?))
        }
        "status" | "health" => Ok(Some(json(&health(&state_directory)?)?)),
        "inventory" => Ok(Some(json(
            &crate::node_inventory::InventoryCache::default().snapshot(&state_directory)?,
        )?)),
        "pair" => {
            let config = load_or_create_config(&state_directory)?;
            if !config.enabled {
                return Err("the Node is disabled; run `lume node enable` first".into());
            }
            let identity = NodeIdentity::load_or_create(&state_directory)?;
            let offer = node_pairing::begin_pairing(&state_directory, &config.node_id, &identity)?;
            if let Some(url) = &config.relay_url {
                let relay_uri = crate::node_relay::publish_offer(&state_directory, url, &offer)?;
                let mut value = serde_json::to_value(&offer).map_err(|error| error.to_string())?;
                value["relayPairingUri"] = serde_json::Value::String(relay_uri);
                return Ok(Some(json(&value)?));
            }
            Ok(Some(json(&offer)?))
        }
        "conversations" => {
            let value = positional_argument(arguments, 1).ok_or("conversations requires `on` or `off`")?;
            let mut config = load_or_create_config(&state_directory)?;
            config.share_conversations = match value {
                "on" => true,
                "off" => false,
                _ => return Err("conversations requires `on` or `off`".into()),
            };
            save_config(&state_directory, &config)?;
            Ok(Some(json(&serde_json::json!({ "shareConversations": config.share_conversations }))?))
        }
        "details" => {
            let value = positional_argument(arguments, 1).ok_or("details requires `on` or `off`")?;
            let mut config = load_or_create_config(&state_directory)?;
            config.share_activity_details = match value {
                "on" => true,
                "off" => false,
                _ => return Err("details requires `on` or `off`".into()),
            };
            save_config(&state_directory, &config)?;
            Ok(Some(json(&serde_json::json!({ "shareActivityDetails": config.share_activity_details }))?))
        }
        "approvals" => {
            let value = positional_argument(arguments, 1).ok_or("approvals requires `on` or `off`")?;
            let mut config = load_or_create_config(&state_directory)?;
            config.allow_approvals = match value {
                "on" => true,
                "off" => false,
                _ => return Err("approvals requires `on` or `off`".into()),
            };
            save_config(&state_directory, &config)?;
            Ok(Some(json(&serde_json::json!({ "allowApprovals": config.allow_approvals }))?))
        }
        "prompts" => {
            let value = positional_argument(arguments, 1).ok_or("prompts requires `on` or `off`")?;
            let mut config = load_or_create_config(&state_directory)?;
            config.allow_prompts = match value {
                "on" => true,
                "off" => false,
                _ => return Err("prompts requires `on` or `off`".into()),
            };
            save_config(&state_directory, &config)?;
            Ok(Some(json(&serde_json::json!({ "allowPrompts": config.allow_prompts }))?))
        }
        "relay" => {
            let value = positional_argument(arguments, 1).ok_or("relay requires a Relay address, or `off`")?;
            let mut config = load_or_create_config(&state_directory)?;
            config.relay_url = (value != "off").then(|| value.trim_end_matches('/').to_string());
            if let Some(url) = &config.relay_url {
                if !(url.starts_with("https://") || url.starts_with("wss://") || url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost")) {
                    return Err("the Relay address must start with https://".into());
                }
            }
            save_config(&state_directory, &config)?;
            Ok(Some(json(&serde_json::json!({ "relayUrl": config.relay_url, "restartRequired": true }))?))
        }
        "relay-pair" => {
            let uri = positional_argument(arguments, 1).ok_or("relay-pair requires a lume://pair-relay URI")?;
            Ok(Some(json(&crate::node_relay::pair(&state_directory, uri)?)?))
        }
        "relay-remotes" => Ok(Some(json(&crate::node_relay::remotes(&state_directory)?)?)),
        "audit" => {
            let limit = positional_argument(arguments, 1).map(|value| value.parse::<usize>().map_err(|_| "audit takes a number of records")).transpose()?.unwrap_or(50);
            Ok(Some(json(&crate::node_audit::recent(&state_directory, limit))?))
        }
        "sessions" => match crate::node_bridge::live_sessions_snapshot(&state_directory) {
            Ok(snapshot) => Ok(Some(json(&snapshot)?)),
            Err(_) => Ok(Some(json(&crate::node_sessions::snapshot()?)?)),
        },
        "requests" => {
            let fingerprint = NodeIdentity::load_or_create(&state_directory)?.public().fingerprint.clone();
            Ok(Some(json(&node_pairing::pending_requests(&state_directory, &fingerprint, now_millis())?)?))
        }
        "approve" | "deny" => {
            let wanted = positional_argument(arguments, 1).ok_or("a request ID or code is required (see `lume node requests`)")?;
            let fingerprint = NodeIdentity::load_or_create(&state_directory)?.public().fingerprint.clone();
            let pending = node_pairing::pending_requests(&state_directory, &fingerprint, now_millis())?;
            let request = pending
                .iter()
                .find(|request| request.request_id == wanted || request.code == wanted)
                .ok_or("no pairing request matches that ID or code")?;
            let client = node_pairing::decide(&state_directory, &request.request_id, command == "approve", now_millis())?;
            append_log(&state_directory, &format!("Pairing request {}: {}", command, request.display_name))?;
            Ok(Some(json(&serde_json::json!({ "decision": command, "client": client }))?))
        }
        "relay-session" => {
            let node = positional_argument(arguments, 1).ok_or("a Node ID is required")?;
            let id = positional_argument(arguments, 2).ok_or("a session id is required (see `lume node relay-sessions`)")?;
            Ok(Some(json(&crate::node_relay::query_session(&state_directory, node, id)?)?))
        }
        "relay-health" | "relay-inventory" | "relay-sessions" => {
            let node = positional_argument(arguments, 1).ok_or("a Node ID is required")?;
            let what = match command {
                "relay-health" => "health",
                "relay-inventory" => "inventory",
                _ => "sessions",
            };
            Ok(Some(json(&crate::node_relay::query(&state_directory, node, what)?)?))
        }
        "clients" => Ok(Some(json(&node_pairing::clients(&state_directory)?)?)),
        "discover" => Ok(Some(json(&node_client::discover(Duration::from_secs(2))?)?)),
        "connect" => {
            let pairing_uri = positional_argument(arguments, 1)
                .ok_or_else(|| "connect requires a Lume Node pairing URI".to_string())?;
            Ok(Some(json(&node_client::pair(
                &state_directory,
                pairing_uri,
                Duration::from_secs(3),
            )?)?))
        }
        "remotes" => Ok(Some(json(&node_client::remotes(&state_directory)?)?)),
        "remote-health" => {
            let node_id = positional_argument(arguments, 1)
                .ok_or_else(|| "remote-health requires a Node ID".to_string())?;
            Ok(Some(json(&node_client::remote_health(
                &state_directory,
                node_id,
                Duration::from_secs(2),
            )?)?))
        }
        "remote-inventory" => {
            let node_id =
                positional_argument(arguments, 1).ok_or("remote-inventory requires a Node ID")?;
            Ok(Some(json(&node_client::remote_inventory(
                &state_directory,
                node_id,
                Duration::from_secs(2),
            )?)?))
        }
        "forget" => {
            let node_id = positional_argument(arguments, 1)
                .ok_or_else(|| "forget requires a Node ID".to_string())?;
            let removed = node_client::forget(&state_directory, node_id)?;
            Ok(Some(json(&serde_json::json!({
                "nodeId": node_id,
                "forgotten": removed
            }))?))
        }
        "revoke" => {
            let device_id = arguments
                .get(1)
                .filter(|value| !value.starts_with("--"))
                .ok_or_else(|| "revoke requires a device ID".to_string())?;
            let removed = node_pairing::revoke(&state_directory, device_id)?;
            Ok(Some(json(&serde_json::json!({
                "deviceId": device_id,
                "revoked": removed
            }))?))
        }
        "on" => Ok(Some(json(&turn_on(&state_directory)?)?)),
        "off" => Ok(Some(json(&turn_off(&state_directory)?)?)),
        "run" => {
            allow_ctrl_c();
            let once = arguments.iter().any(|argument| argument == "--once");
            run_service(&state_directory, once)?;
            Ok(None)
        }
        "help" | "--help" | "-h" => Ok(Some(help_text().into())),
        other => Err(format!("unknown command `{other}`\n{}", help_text())),
    }
}

fn help_text() -> &'static str {
    "Usage: lume node [menu|on|off|enable|disable|listen|status|inventory|run|pair|clients|revoke|discover|connect|remotes|remote-health|remote-inventory|forget|sessions|requests|approve|deny|conversations|relay|relay-pair|relay-remotes|relay-health|relay-inventory|relay-sessions|relay-session|audit> [VALUE] [--state-dir PATH] [--once]"
}

fn positional_argument(arguments: &[String], index: usize) -> Option<&str> {
    arguments
        .iter()
        .enumerate()
        .filter(|(_, argument)| argument.as_str() != "--state-dir")
        .filter(|(position, _)| {
            *position == 0
                || arguments
                    .get(position.saturating_sub(1))
                    .is_none_or(|previous| previous != "--state-dir")
        })
        .map(|(_, argument)| argument.as_str())
        .nth(index)
}

fn state_directory(arguments: &[String]) -> Result<PathBuf, String> {
    if let Some(index) = arguments
        .iter()
        .position(|argument| argument == "--state-dir")
    {
        return arguments
            .get(index + 1)
            .filter(|value| !value.trim().is_empty())
            .map(PathBuf::from)
            .ok_or_else(|| "--state-dir requires a path".to_string());
    }
    if let Some(directory) = env::var_os("LUME_NODE_STATE_DIR") {
        return Ok(PathBuf::from(directory));
    }
    #[cfg(target_os = "windows")]
    if let Some(directory) = env::var_os("LOCALAPPDATA") {
        return Ok(PathBuf::from(directory).join("Lume").join("node"));
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(directory) = env::var_os("XDG_STATE_HOME") {
            return Ok(PathBuf::from(directory).join("lume").join("node"));
        }
        if let Some(directory) = env::var_os("HOME") {
            return Ok(PathBuf::from(directory)
                .join(".local")
                .join("state")
                .join("lume")
                .join("node"));
        }
    }
    Err("could not resolve the Lume Node state directory".into())
}

pub fn default_state_directory() -> Result<PathBuf, String> {
    state_directory(&[])
}

pub(crate) fn load_or_create_config(directory: &Path) -> Result<NodeConfig, String> {
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    restrict_directory(directory)?;
    let path = directory.join(CONFIG_FILE);
    if path.exists() {
        let payload = fs::read(&path).map_err(|error| error.to_string())?;
        let config = serde_json::from_slice::<NodeConfig>(&payload)
            .map_err(|error| format!("invalid Node configuration: {error}"))?;
        validate_config(&config)?;
        return Ok(config);
    }
    let config = NodeConfig::default();
    save_config(directory, &config)?;
    Ok(config)
}

fn validate_config(config: &NodeConfig) -> Result<(), String> {
    crate::node_network::validate_listen_address(config.listen_address)?;
    if config.node_id.len() < 16
        || config.node_id.len() > 128
        || !config
            .node_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_.:".contains(character))
    {
        return Err("invalid Node identity".into());
    }
    if config.display_name.trim().is_empty() || config.display_name.chars().count() > 80 {
        return Err("invalid Node display name".into());
    }
    if config.listen_port < 1024 {
        return Err("invalid Node listen port".into());
    }
    if config.ollama_port < 1024 {
        return Err("invalid local Ollama port".into());
    }
    Ok(())
}

pub(crate) fn save_config(directory: &Path, config: &NodeConfig) -> Result<(), String> {
    validate_config(config)?;
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    restrict_directory(directory)?;
    write_json(&directory.join(CONFIG_FILE), config)
}

pub(crate) fn health(directory: &Path) -> Result<NodeHealth, String> {
    let config = load_or_create_config(directory)?;
    let identity = NodeIdentity::load_or_create(directory)?;
    let capabilities = vec![
        NodeCapability::AgentInventory,
        NodeCapability::ModelInventory,
        NodeCapability::ResourceTelemetry,
    ];
    let identity_attestation = identity.sign(serde_json::json!({
        "nodeId": config.node_id,
        "protocolMinimum": MIN_PROTOCOL_VERSION,
        "protocolMaximum": MAX_PROTOCOL_VERSION,
        "capabilities": capabilities
    }))?;
    verify_node_statement(&identity_attestation)?;
    let runtime = read_runtime(directory).filter(runtime_is_live);
    let lifecycle = if !config.enabled {
        NodeLifecycle::Disabled
    } else if runtime.is_some() {
        NodeLifecycle::Running
    } else {
        NodeLifecycle::Offline
    };
    let transports = runtime
        .as_ref()
        .and_then(|runtime| runtime.network_port)
        .map(|_| vec![TransportKind::LanTlsHttp])
        .unwrap_or_default();
    let network = runtime.as_ref().and_then(|runtime| {
        runtime.network_port.map(|port| NodeNetworkHealth {
            address: runtime.network_address.unwrap_or(config.listen_address),
            port,
            discovery_available: runtime.discovery_available,
        })
    });
    let mut system = System::new();
    system.refresh_memory();
    system.refresh_cpu_list(sysinfo::CpuRefreshKind::nothing());
    Ok(NodeHealth {
        lifecycle,
        enabled: config.enabled,
        node_id: config.node_id,
        display_name: config.display_name,
        identity_algorithm: identity.public().algorithm.clone(),
        identity_fingerprint: identity.public().fingerprint.clone(),
        identity_attestation,
        process_id: runtime.as_ref().map(|runtime| runtime.process_id),
        started_at: runtime.as_ref().map(|runtime| runtime.started_at),
        heartbeat_at: runtime.as_ref().map(|runtime| runtime.heartbeat_at),
        protocol_minimum: MIN_PROTOCOL_VERSION,
        protocol_maximum: MAX_PROTOCOL_VERSION,
        capabilities,
        transports,
        network,
        machine: MachineSnapshot {
            hostname: System::host_name().unwrap_or_else(|| "unknown".into()),
            operating_system: System::long_os_version().unwrap_or_else(|| env::consts::OS.into()),
            architecture: env::consts::ARCH.into(),
            logical_cpu_count: system.cpus().len(),
            total_memory_bytes: system.total_memory(),
            available_memory_bytes: system.available_memory(),
        },
        relay_connected: config.relay_url.as_ref().and(runtime.as_ref()).map(|_| crate::node_relay::relay_status(directory).is_some_and(|status| status.connected)),
        relay_url: config.relay_url.clone(),
    })
}

// ── Turning the Node on and off ──────────────────────────────────────────────

/// Turns the Node on and starts it in the background, with the hosted Relay when none was chosen. The Node keeps running
/// after the app or the terminal closes; turning it off stops it within a few seconds.
pub fn turn_on(directory: &Path) -> Result<NodeHealth, String> {
    let mut config = load_or_create_config(directory)?;
    config.enabled = true;
    if config.relay_url.is_none() {
        config.relay_url = Some(DEFAULT_RELAY.into());
    }
    save_config(directory, &config)?;
    append_log(directory, "Node enabled")?;
    start_in_background(directory)?;
    health(directory)
}

/// Turns the Node off; a running Node notices and stops by itself.
pub fn turn_off(directory: &Path) -> Result<NodeHealth, String> {
    let mut config = load_or_create_config(directory)?;
    config.enabled = false;
    save_config(directory, &config)?;
    append_log(directory, "Node disabled")?;
    health(directory)
}

/// Starts `lume node run` as a process of its own, unless one is already running for this folder.
pub fn start_in_background(directory: &Path) -> Result<(), String> {
    if read_runtime(directory).filter(runtime_is_live).is_some() {
        return Ok(());
    }
    let executable = env::current_exe().map_err(|error| error.to_string())?;
    let mut command = process::Command::new(executable);
    command
        .args(["node", "run", "--state-dir"])
        .arg(directory)
        .stdin(process::Stdio::null())
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window, and not tied to the terminal that started it.
        command.creation_flags(0x0800_0000 | 0x0000_0200);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // A session of its own: closing the terminal does not stop the Node.
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    command.spawn().map_err(|error| format!("could not start the Node: {error}"))?;
    // Wait briefly for the first heartbeat, so the caller sees it running.
    for _ in 0..25 {
        if read_runtime(directory).filter(runtime_is_live).is_some() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(200));
    }
    Ok(())
}

/// Lets Ctrl+C stop `lume node run` on Windows, where the `lume` launcher starts it with Ctrl+C ignored.
fn allow_ctrl_c() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn SetConsoleCtrlHandler(handler: *const core::ffi::c_void, add: i32) -> i32;
        }
        // SAFETY: a null handler with `add = 0` restores the default Ctrl+C handling of the process.
        unsafe {
            SetConsoleCtrlHandler(std::ptr::null(), 0);
        }
    }
}

fn run_service(directory: &Path, once: bool) -> Result<(), String> {
    run_service_inner(directory, once, true)
}

fn run_service_inner(directory: &Path, once: bool, start_network: bool) -> Result<(), String> {
    let config = load_or_create_config(directory)?;
    if !config.enabled {
        return Err("the Node is disabled; run `lume node enable` first".into());
    }
    let identity = NodeIdentity::load_or_create(directory)?;
    let _lock = NodeLock::acquire(directory)?;
    let network = start_network
        .then(|| {
            NodeNetworkServer::start(
                directory,
                &config.node_id,
                config.listen_address,
                config.listen_port,
                &identity,
            )
        })
        .transpose()?;
    let _relay = start_network
        .then(|| config.relay_url.clone())
        .flatten()
        .map(|url| crate::node_relay::RelayWorker::start(directory, url));
    let process_started_at = process_start_time(process::id())
        .ok_or_else(|| "could not identify the running Node process".to_string())?;
    let started_at = now_millis();
    append_log(
        directory,
        &format!("Node started with pid {}", process::id()),
    )?;
    let mut last_heartbeat = 0;

    loop {
        let now = now_millis();
        if now.saturating_sub(last_heartbeat) >= HEARTBEAT_INTERVAL_MS {
            let runtime = NodeRuntime {
                process_id: process::id(),
                process_started_at,
                started_at,
                heartbeat_at: now,
                network_port: network.as_ref().map(|server| server.port),
                network_address: network.as_ref().map(|server| server.address),
                discovery_available: network
                    .as_ref()
                    .is_some_and(|server| server.discovery_available),
                otp_auth_version: 1,
            };
            write_json(&directory.join(RUNTIME_FILE), &runtime)?;
            last_heartbeat = now;
        }
        if once {
            break;
        }
        thread::sleep(CONTROL_POLL_INTERVAL);
        if !load_or_create_config(directory)?.enabled {
            append_log(directory, "Node stopped because it was disabled")?;
            break;
        }
    }
    let _ = fs::remove_file(directory.join(RUNTIME_FILE));
    Ok(())
}

fn read_runtime(directory: &Path) -> Option<NodeRuntime> {
    let payload = fs::read(directory.join(RUNTIME_FILE)).ok()?;
    serde_json::from_slice(&payload).ok()
}

/// An older detached Node ignores the OTP policy. Never enable it until the live daemon supports it.
pub(crate) fn otp_runtime_supported(directory: &Path) -> bool {
    read_runtime(directory).filter(runtime_is_live).is_some_and(|runtime| runtime.otp_auth_version >= 1)
}

fn runtime_is_live(runtime: &NodeRuntime) -> bool {
    if now_millis().saturating_sub(runtime.heartbeat_at) > HEARTBEAT_STALE_MS {
        return false;
    }
    process_instance_is_live(runtime.process_id, runtime.process_started_at)
}

pub(crate) fn process_start_time(process_id: u32) -> Option<u64> {
    let mut system = System::new();
    let pid = Pid::from_u32(process_id);
    system.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[pid]),
        true,
        sysinfo::ProcessRefreshKind::nothing().without_tasks(),
    );
    system.process(pid).map(|process| process.start_time())
}

pub(crate) fn process_instance_is_live(process_id: u32, started_at: u64) -> bool {
    process_start_time(process_id).is_some_and(|actual| actual == started_at)
}

struct NodeLock {
    path: PathBuf,
}

impl NodeLock {
    fn acquire(directory: &Path) -> Result<Self, String> {
        let path = directory.join(LOCK_FILE);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                let started_at = process_start_time(process::id())
                    .ok_or_else(|| "could not identify the Node process".to_string())?;
                writeln!(file, "{} {started_at}", process::id())
                    .map_err(|error| error.to_string())?;
                restrict_file(&path)?;
                Ok(Self { path })
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let owner_is_live = fs::read_to_string(&path).ok().is_some_and(|value| {
                    let mut parts = value.split_whitespace();
                    let process_id = parts.next().and_then(|part| part.parse::<u32>().ok());
                    let started_at = parts.next().and_then(|part| part.parse::<u64>().ok());
                    process_id
                        .zip(started_at)
                        .is_some_and(|(id, start)| process_instance_is_live(id, start))
                });
                if owner_is_live {
                    return Err("another Lume Node process is already running".into());
                }
                fs::remove_file(&path).map_err(|error| error.to_string())?;
                Self::acquire(directory)
            }
            Err(error) => Err(error.to_string()),
        }
    }
}

impl Drop for NodeLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let payload = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
    let temporary = path.with_extension(format!("tmp-{}", process::id()));
    fs::write(&temporary, payload).map_err(|error| error.to_string())?;
    restrict_file(&temporary)?;
    if path.exists() {
        fs::remove_file(path).map_err(|error| error.to_string())?;
    }
    fs::rename(&temporary, path).map_err(|error| error.to_string())?;
    Ok(())
}

pub(crate) fn append_log_public(directory: &Path, message: &str) -> Result<(), String> {
    append_log(directory, message)
}

fn append_log(directory: &Path, message: &str) -> Result<(), String> {
    let path = directory.join(LOG_FILE);
    if fs::metadata(&path).is_ok_and(|metadata| metadata.len() >= MAX_LOG_BYTES) {
        let previous = directory.join("node.previous.log");
        let _ = fs::remove_file(&previous);
        fs::rename(&path, previous).map_err(|error| error.to_string())?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|error| error.to_string())?;
    writeln!(file, "{} {message}", now_millis()).map_err(|error| error.to_string())?;
    restrict_file(&path)
}

fn json(value: &impl Serialize) -> Result<String, String> {
    serde_json::to_string_pretty(value).map_err(|error| error.to_string())
}

fn new_node_id() -> String {
    let mut bytes = [0_u8; 16];
    if getrandom::getrandom(&mut bytes).is_err() {
        return format!("node-{}-{}", process::id(), now_millis());
    }
    let encoded = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!("node-{encoded}")
}

#[cfg(unix)]
fn restrict_directory(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|error| error.to_string())
}

#[cfg(not(unix))]
fn restrict_directory(_path: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(unix)]
fn restrict_file(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|error| error.to_string())
}

#[cfg(not(unix))]
fn restrict_file(_path: &Path) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_directory(name: &str) -> PathBuf {
        let mut random = [0_u8; 8];
        getrandom::getrandom(&mut random).expect("random test directory");
        env::temp_dir().join(format!(
            "lume-node-{name}-{}",
            random
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        ))
    }

    #[test]
    fn config_starts_disabled_and_keeps_a_stable_identity() {
        let directory = test_directory("identity");
        let first = load_or_create_config(&directory).expect("first config");
        let second = load_or_create_config(&directory).expect("second config");
        assert!(!first.enabled);
        assert_eq!(first.node_id, second.node_id);
        assert!(first.node_id.starts_with("node-"));
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn enable_and_disable_are_explicit_and_persisted() {
        let directory = test_directory("lifecycle");
        run_cli_inner(&[
            "enable".into(),
            "--state-dir".into(),
            directory.to_string_lossy().into_owned(),
        ])
        .expect("enable Node");
        assert!(load_or_create_config(&directory).expect("config").enabled);
        run_cli_inner(&[
            "disable".into(),
            "--state-dir".into(),
            directory.to_string_lossy().into_owned(),
        ])
        .expect("disable Node");
        assert!(!load_or_create_config(&directory).expect("config").enabled);
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn stale_runtime_is_not_reported_as_running() {
        let directory = test_directory("stale");
        let mut config = load_or_create_config(&directory).expect("config");
        config.enabled = true;
        save_config(&directory, &config).expect("save config");
        write_json(
            &directory.join(RUNTIME_FILE),
            &NodeRuntime {
                process_id: process::id(),
                process_started_at: process_start_time(process::id()).expect("process start"),
                started_at: 1,
                heartbeat_at: 1,
                network_port: None,
                network_address: None,
                discovery_available: false,
                otp_auth_version: 1,
            },
        )
        .expect("runtime");
        assert_eq!(
            health(&directory).expect("health").lifecycle,
            NodeLifecycle::Offline
        );
        assert!(!otp_runtime_supported(&directory), "a stale Node cannot be trusted to enforce OTP");
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn legacy_node_runtime_does_not_claim_otp_support() {
        let runtime: NodeRuntime = serde_json::from_value(serde_json::json!({
            "processId": 1, "processStartedAt": 1, "startedAt": 1, "heartbeatAt": 1
        })).unwrap();
        assert_eq!(runtime.otp_auth_version, 0);
    }

    #[test]
    fn one_shot_run_cleans_runtime_and_lock_files() {
        let directory = test_directory("once");
        let mut config = load_or_create_config(&directory).expect("config");
        config.enabled = true;
        save_config(&directory, &config).expect("save config");
        run_service_inner(&directory, true, false).expect("one-shot service");
        assert!(!directory.join(RUNTIME_FILE).exists());
        assert!(!directory.join(LOCK_FILE).exists());
        let _ = fs::remove_dir_all(directory);
    }

    #[test]
    fn lock_rejects_a_second_live_node() {
        let directory = test_directory("lock");
        fs::create_dir_all(&directory).expect("state directory");
        let first = NodeLock::acquire(&directory).expect("first lock");
        assert_eq!(
            NodeLock::acquire(&directory).err().as_deref(),
            Some("another Lume Node process is already running")
        );
        drop(first);
        let _ = fs::remove_dir_all(directory);
    }
}
