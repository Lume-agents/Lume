use std::{
    collections::{HashMap, HashSet},
    fs::{self, OpenOptions},
    io::{Read, Write},
    net::{IpAddr, SocketAddr, TcpStream},
    path::Path,
    process,
    sync::{atomic::{AtomicU64, Ordering}, mpsc, Arc, Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

use mdns_sd::{ServiceDaemon, ServiceEvent};
use rustls::{
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{verify_tls12_signature, verify_tls13_signature, WebPkiSupportedAlgorithms},
    pki_types::{CertificateDer, ServerName, UnixTime},
    CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, Error as TlsError,
    SignatureScheme, StreamOwned,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use zeroize::Zeroize;

use crate::{
    distributed_protocol::{NodeScope, MAX_PROTOCOL_VERSION, MIN_PROTOCOL_VERSION},
    node_auth,
    node_http::{self, DeadlineStream},
    node_identity::{verify, NodeIdentity, PublicDeviceIdentity},
    node_inventory::NodeInventory,
    node_network::{authenticated_request_with_auth, authenticated_request_with_command, NodeServerIdentity},
    node_pairing::{self, NodePairingOffer, PairedNodeClient},
    node_service::NodeHealth,
    state::now_millis,
};

const MDNS_SERVICE_TYPE: &str = "_lume-node._tcp.local.";
const REMOTE_STATE_FILE: &str = "remote-nodes.json";
const CLIENT_IDENTITY_DIRECTORY: &str = "client-identity";
const MAX_HTTP_RESPONSE_BYTES: usize = 3 * 1024 * 1024;
const REQUEST_DEADLINE: Duration = Duration::from_secs(10);
const LAST_SEEN_WRITE_INTERVAL_MS: i64 = 30_000;
static REMOTE_STATE_LOCK: Mutex<()> = Mutex::new(());
static LAN_ANCHORS: OnceLock<Mutex<HashMap<String, (u64, mpsc::Sender<()>)>>> = OnceLock::new();
static NEXT_LAN_ANCHOR: AtomicU64 = AtomicU64::new(1);
const CONNECTION_TIMEOUT: Duration = Duration::from_secs(4);

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoveredNode {
    pub node_id: String,
    pub address: String,
    pub port: u16,
    pub identity_fingerprint: String,
    pub certificate_sha256: String,
    pub protocol_minimum: u16,
    pub protocol_maximum: u16,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteNode {
    pub node_id: String,
    pub address: String,
    pub port: u16,
    pub identity: PublicDeviceIdentity,
    pub certificate_sha256: String,
    pub device_id: String,
    pub paired_at: i64,
    pub last_seen_at: Option<i64>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct RemoteNodeState {
    nodes: Vec<RemoteNode>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct PairingUri {
    node_id: String,
    offer_id: String,
    secret: String,
    identity_fingerprint: String,
}

pub fn discover(timeout: Duration) -> Result<Vec<DiscoveredNode>, String> {
    let daemon = ServiceDaemon::new().map_err(|error| error.to_string())?;
    let receiver = daemon
        .browse(MDNS_SERVICE_TYPE)
        .map_err(|error| error.to_string())?;
    let deadline = Instant::now() + timeout;
    let mut nodes = HashMap::<(String, String, u16), DiscoveredNode>::new();
    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        let event = match receiver.recv_timeout(remaining.min(Duration::from_millis(250))) {
            Ok(event) => event,
            Err(_) if Instant::now() < deadline => continue,
            Err(_) => break,
        };
        let ServiceEvent::ServiceResolved(service) = event else {
            continue;
        };
        let Some(node_id) = service.get_property_val_str("id") else {
            continue;
        };
        let Some(identity_fingerprint) = service.get_property_val_str("fingerprint") else {
            continue;
        };
        let Some(certificate_sha256) = service.get_property_val_str("certificate") else {
            continue;
        };
        let protocol_minimum = service
            .get_property_val_str("protocolMin")
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(0);
        let protocol_maximum = service
            .get_property_val_str("protocolMax")
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(0);
        if !valid_identifier(node_id, 128)
            || !valid_fingerprint(identity_fingerprint)
            || !valid_fingerprint(certificate_sha256)
            || protocol_minimum > MAX_PROTOCOL_VERSION
            || protocol_maximum < MIN_PROTOCOL_VERSION
        {
            continue;
        }
        for address in service
            .get_addresses()
            .iter()
            .map(|address| address.to_ip_addr())
            .filter(|address| address.is_ipv4() && !address.is_unspecified())
        {
            let node = DiscoveredNode {
                node_id: node_id.into(),
                address: address.to_string(),
                port: service.get_port(),
                identity_fingerprint: identity_fingerprint.into(),
                certificate_sha256: certificate_sha256.into(),
                protocol_minimum,
                protocol_maximum,
            };
            nodes.insert(
                (node.node_id.clone(), node.address.clone(), node.port),
                node,
            );
        }
    }
    let _ = daemon.stop_browse(MDNS_SERVICE_TYPE);
    let _ = daemon.shutdown();
    let mut nodes = nodes.into_values().collect::<Vec<_>>();
    nodes.sort_by(|left, right| {
        left.node_id
            .cmp(&right.node_id)
            .then_with(|| left.address.cmp(&right.address))
    });
    Ok(nodes)
}

pub fn pair(
    directory: &Path,
    pairing_uri: &str,
    discovery_timeout: Duration,
) -> Result<RemoteNode, String> {
    let pairing = parse_pairing_uri(pairing_uri)?;
    let discovered = discover(discovery_timeout)?
        .into_iter()
        .find(|node| {
            node.node_id == pairing.node_id
                && node.identity_fingerprint == pairing.identity_fingerprint
        })
        .ok_or_else(|| "the paired Lume Node was not found on this LAN".to_string())?;
    pair_at(directory, &pairing, &discovered)
}

fn pair_at(
    directory: &Path,
    pairing: &PairingUri,
    discovered: &DiscoveredNode,
) -> Result<RemoteNode, String> {
    if pairing.node_id != discovered.node_id
        || pairing.identity_fingerprint != discovered.identity_fingerprint
    {
        return Err("the discovered Node does not match the pairing offer".into());
    }
    let identity_response = tls_json_request(
        discovered,
        "GET",
        "/v1/identity",
        None,
        &discovered.certificate_sha256,
    )?;
    let server_identity = serde_json::from_value::<NodeServerIdentity>(identity_response)
        .map_err(|_| "invalid Node identity response".to_string())?;
    validate_server_identity(pairing, discovered, &server_identity)?;

    let client_identity = NodeIdentity::load_or_create(&directory.join(CLIENT_IDENTITY_DIRECTORY))?;
    let offer = NodePairingOffer {
        offer_id: pairing.offer_id.clone(),
        node_id: pairing.node_id.clone(),
        node_identity: server_identity.identity.clone(),
        secret: pairing.secret.clone(),
        expires_at: 0,
        qr_payload: String::new(),
    };
    let display_name = sysinfo::System::host_name().unwrap_or_else(|| "Lume client".into());
    let request = node_pairing::pairing_request(
        &client_identity,
        &offer,
        &display_name,
        vec![NodeScope::Observe, NodeScope::ReadConversations, NodeScope::Prompt, NodeScope::Approve, NodeScope::Interrupt],
    )?;
    let response = tls_json_request(
        discovered,
        "POST",
        "/v1/pair",
        Some(serde_json::to_value(request).map_err(|error| error.to_string())?),
        &server_identity.certificate_sha256,
    )?;
    let paired = response
        .get("client")
        .cloned()
        .ok_or_else(|| "the Node did not return paired client credentials".to_string())?;
    let paired = serde_json::from_value::<PairedNodeClient>(paired)
        .map_err(|_| "invalid paired client response".to_string())?;
    if paired.identity != *client_identity.public() || !paired.scopes.contains(&NodeScope::Observe)
    {
        return Err("the Node returned a different client identity or scope".into());
    }
    let remote = RemoteNode {
        node_id: server_identity.node_id,
        address: discovered.address.clone(),
        port: discovered.port,
        identity: server_identity.identity,
        certificate_sha256: server_identity.certificate_sha256,
        device_id: paired.device_id,
        paired_at: paired.paired_at,
        last_seen_at: None,
    };
    upsert_remote(directory, remote.clone())?;
    Ok(remote)
}

pub fn remote_health(
    directory: &Path,
    node_id: &str,
    rediscovery_timeout: Duration,
) -> Result<NodeHealth, String> {
    query_remote(directory, node_id, rediscovery_timeout, health_at)
}

pub fn remote_inventory(
    directory: &Path,
    node_id: &str,
    rediscovery_timeout: Duration,
) -> Result<NodeInventory, String> {
    query_remote(
        directory,
        node_id,
        rediscovery_timeout,
        |directory, remote| {
            let inventory = serde_json::from_value::<NodeInventory>(observe_at(
                directory,
                remote,
                "/v1/inventory",
            )?)
            .map_err(|_| "invalid remote Node inventory response".to_string())?;
            let mut agent_ids = HashSet::new();
            let mut runtime_ids = HashSet::new();
            if inventory.node_id != remote.node_id
                || inventory.agents.len() > 128
                || inventory.runtimes.len() > 8
                || inventory.runtimes.iter().any(|runtime| {
                    let mut model_names = HashSet::new();
                    runtime.id.is_empty()
                        || runtime.id.len() > 128
                        || !runtime_ids.insert(&runtime.id)
                        || runtime.models.len() > 128
                        || runtime.models.iter().any(|model| {
                            model.name.is_empty()
                                || model.name.chars().count() > 256
                                || !model_names.insert(&model.name)
                        })
                })
                || inventory.agents.iter().any(|agent| {
                    agent.can_control
                        || agent.id.is_empty()
                        || agent.id.len() > 128
                        || !agent_ids.insert(&agent.id)
                        || agent.agent_label.chars().count() > 256
                        || agent.origin
                            != crate::distributed_protocol::ExecutionOrigin::ExternalObserved
                })
            {
                return Err("remote Node inventory does not match the read-only contract".into());
            }
            Ok(inventory)
        },
    )
}

fn query_remote<T>(
    directory: &Path,
    node_id: &str,
    rediscovery_timeout: Duration,
    query: impl Fn(&Path, &RemoteNode) -> Result<T, String>,
) -> Result<T, String> {
    let mut remote = remotes(directory)?
        .into_iter()
        .find(|remote| remote.node_id == node_id)
        .ok_or_else(|| "remote Node is not paired on this client".to_string())?;
    match query(directory, &remote) {
        Ok(snapshot) => {
            update_remote_contact(directory, &remote)?;
            Ok(snapshot)
        }
        Err(first_error) => {
            // Rejected keys, unsupported endpoints and quotas are not address changes.
            if ["(HTTP 401)", "(HTTP 403)", "(HTTP 404)", "(HTTP 429)"]
                .iter()
                .any(|status| first_error.ends_with(status))
            {
                return Err(first_error);
            }
            let Some(discovered) = discover(rediscovery_timeout)?.into_iter().find(|node| {
                node.node_id == remote.node_id
                    && node.identity_fingerprint == remote.identity.fingerprint
                    && node.certificate_sha256 == remote.certificate_sha256
            }) else {
                return Err(first_error);
            };
            remote.address = discovered.address;
            remote.port = discovered.port;
            let snapshot = query(directory, &remote)?;
            update_remote_contact(directory, &remote)?;
            Ok(snapshot)
        }
    }
}

fn health_at(directory: &Path, remote: &RemoteNode) -> Result<NodeHealth, String> {
    let health = serde_json::from_value::<NodeHealth>(observe_at(directory, remote, "/v1/health")?)
        .map_err(|_| "invalid remote Node health response".to_string())?;
    verify(&health.identity_attestation)?;
    if health.node_id != remote.node_id
        || health.identity_fingerprint != remote.identity.fingerprint
        || health.identity_attestation.identity != remote.identity
        || health.identity_attestation.payload["nodeId"] != remote.node_id
    {
        return Err("remote Node health identity mismatch".into());
    }
    Ok(health)
}

fn observe_at(directory: &Path, remote: &RemoteNode, path: &str) -> Result<Value, String> {
    request_with_auth(directory, remote, path, None)
}

fn request_with_auth(directory: &Path, remote: &RemoteNode, path: &str, code: Option<&str>) -> Result<Value, String> {
    request_with_command(directory, remote, path, code, None)
}

fn request_with_command(
    directory: &Path,
    remote: &RemoteNode,
    path: &str,
    code: Option<&str>,
    command: Option<&Value>,
) -> Result<Value, String> {
    let identity = NodeIdentity::load_or_create(&directory.join(CLIENT_IDENTITY_DIRECTORY))?;
    let token = node_auth::client_token(&remote.identity.fingerprint);
    let request = authenticated_request_with_command(
        &identity,
        &remote.device_id,
        &remote.node_id,
        "POST",
        path,
        now_millis(),
        token.as_deref().map(String::as_str),
        code,
        command,
    )?;
    let discovered = DiscoveredNode {
        node_id: remote.node_id.clone(),
        address: remote.address.clone(),
        port: remote.port,
        identity_fingerprint: remote.identity.fingerprint.clone(),
        certificate_sha256: remote.certificate_sha256.clone(),
        protocol_minimum: MIN_PROTOCOL_VERSION,
        protocol_maximum: MAX_PROTOCOL_VERSION,
    };
    let result = tls_json_request(
        &discovered,
        "POST",
        path,
        Some(serde_json::to_value(request).map_err(|error| error.to_string())?),
        &remote.certificate_sha256,
    );
    match &result {
        Ok(_) => node_auth::touch_client_if_matches(&remote.identity.fingerprint, token.as_deref().map(String::as_str)),
        Err(error) if error.contains(node_auth::OTP_REQUIRED) || !["(HTTP 403)", "(HTTP 404)", "(HTTP 429)"].iter().any(|status| error.ends_with(status)) => {
            if node_auth::forget_client_if_matches(&remote.identity.fingerprint, token.as_deref().map(String::as_str)) {
                stop_lan_anchor(&remote.identity.fingerprint);
                crate::remote_sessions::connection_lost(&remote.node_id);
            }
        }
        Err(_) => {}
    }
    result
}

/// Runs several read-only commands on a paired LAN Node over its pinned TLS connection.
pub fn query_many(
    directory: &Path,
    node_id: &str,
    commands: &[&str],
) -> Result<Vec<Result<Value, String>>, String> {
    let commands: Vec<Value> = commands
        .iter()
        .map(|command| serde_json::json!({ "cmd": command }))
        .collect();
    query_commands(directory, node_id, &commands)
}

pub(crate) fn query_commands(
    directory: &Path,
    node_id: &str,
    commands: &[Value],
) -> Result<Vec<Result<Value, String>>, String> {
    query_remote(
        directory,
        node_id,
        Duration::from_millis(750),
        |directory, remote| {
            if crate::node_relay::can_batch_commands(commands) {
                let batch = serde_json::json!({ "cmd": "batch", "commands": commands });
                let answer = request_with_command(directory, remote, "/v1/command", None, Some(&batch))?;
                if answer["ok"] == true {
                    if let Some(items) = answer["result"]["answers"].as_array() {
                        if items.len() == commands.len() {
                            return Ok(items.iter().map(crate::node_relay::decode_command_answer).collect());
                        }
                    }
                } else if answer["error"].as_str() != Some("unsupported command") {
                    let error = answer["error"]
                        .as_str()
                        .unwrap_or("the Node refused the command")
                        .to_string();
                    return Ok(vec![Err(error); commands.len()]);
                }
            }
            let mut results = Vec::with_capacity(commands.len());
            for command in commands {
                let answer = request_with_command(directory, remote, "/v1/command", None, Some(command))?;
                results.push(crate::node_relay::decode_command_answer(&answer));
            }
            Ok(results)
        },
    )
}

fn act(directory: &Path, node_id: &str, command: Value) -> Result<Value, String> {
    let answers = match query_commands(directory, node_id, std::slice::from_ref(&command)) {
        Ok(answers) => answers,
        Err(error) if ["(HTTP 401)", "(HTTP 403)", "(HTTP 404)", "(HTTP 429)"]
            .iter()
            .any(|status| error.ends_with(status)) =>
        {
            return Err(error);
        }
        Err(_) => {
            let mut command = command;
            command["sentAt"] = serde_json::json!(now_millis());
            query_commands(directory, node_id, &[command])?
        }
    };
    answers
        .into_iter()
        .next()
        .ok_or_else(|| "the Node did not answer".to_string())?
}

pub(crate) fn run_acting_command(
    directory: &Path,
    node_id: &str,
    command: Value,
) -> Result<Value, String> {
    act(directory, node_id, command)
}

pub(crate) fn run_read_command(
    directory: &Path,
    node_id: &str,
    command: Value,
) -> Result<Value, String> {
    query_commands(directory, node_id, &[command])?
        .into_iter()
        .next()
        .ok_or_else(|| "the Node did not answer".to_string())?
}

/// Sends a prompt to a session of a paired LAN computer, when its owner allows it.
pub fn send_prompt(
    directory: &Path,
    node_id: &str,
    session_id: &str,
    request_id: &str,
    prompt: &str,
) -> Result<Value, String> {
    let command = serde_json::json!({ "cmd": "prompt", "id": session_id, "requestId": request_id, "prompt": prompt, "sentAt": now_millis() });
    act(directory, node_id, command)
}

/// Allows once or denies a session's pending permission on a paired LAN computer.
pub fn answer_permission(
    directory: &Path,
    node_id: &str,
    session_id: &str,
    permission_id: &str,
    action: &str,
    request_id: &str,
) -> Result<Value, String> {
    let command = serde_json::json!({ "cmd": "approve", "id": session_id, "permissionId": permission_id, "action": action, "requestId": request_id, "sentAt": now_millis() });
    act(directory, node_id, command)
}

/// Stops the turn a session of a paired LAN computer is running, when its owner allows prompts.
pub fn interrupt_session(
    directory: &Path,
    node_id: &str,
    session_id: &str,
    request_id: &str,
) -> Result<Value, String> {
    let command = serde_json::json!({ "cmd": "interrupt", "id": session_id, "requestId": request_id, "sentAt": now_millis() });
    act(directory, node_id, command)
}

/// Authenticates a paired LAN device over its pinned TLS connection. The grant stays in memory.
pub fn authenticate(directory: &Path, node_id: &str, code: &str) -> Result<(), String> {
    if code.len() != 6 || !code.bytes().all(|byte| byte.is_ascii_digit()) { return Err("Invalid authenticator code".into()); }
    let remote = remotes(directory)?.into_iter().find(|remote| remote.node_id == node_id || remote.identity.fingerprint == node_id).ok_or("that Node is not paired on this client")?;
    let mut response = request_with_auth(directory, &remote, "/v1/authenticate", Some(code))?;
    let token = response["token"].as_str().filter(|value| value.len() == 43 && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')).ok_or("the Node returned an invalid session")?;
    let token = zeroize::Zeroizing::new(token.to_string());
    if let Some(Value::String(value)) = response.get_mut("token") { value.zeroize(); }
    start_lan_anchor(directory, &remote, token)
}

pub fn disconnect(directory: &Path, node_id: &str) -> Result<(), String> {
    let remote = remotes(directory)?.into_iter().find(|remote| remote.node_id == node_id || remote.identity.fingerprint == node_id).ok_or("that Node is not paired on this client")?;
    let result = request_with_auth(directory, &remote, "/v1/disconnect", None).map(|_| ());
    node_auth::forget_client(&remote.identity.fingerprint);
    stop_lan_anchor(&remote.identity.fingerprint);
    result
}

fn stop_lan_anchor(fingerprint: &str) {
    if let Ok(mut anchors) = LAN_ANCHORS.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        if let Some((_, stop)) = anchors.remove(fingerprint) { let _ = stop.send(()); }
    }
}

fn start_lan_anchor(directory: &Path, remote: &RemoteNode, token: zeroize::Zeroizing<String>) -> Result<(), String> {
    let identity = NodeIdentity::load_or_create(&directory.join(CLIENT_IDENTITY_DIRECTORY))?;
    let authentication = authenticated_request_with_auth(
        &identity, &remote.device_id, &remote.node_id, "POST", "/v1/keepalive", now_millis(), Some(&token), None,
    )?;
    let address = remote.address.parse::<IpAddr>().map_err(|_| "invalid Node address".to_string())?;
    let stream = TcpStream::connect_timeout(&SocketAddr::new(address, remote.port), CONNECTION_TIMEOUT)
        .map_err(|error| format!("could not connect to the Lume Node: {error}"))?;
    let stream = DeadlineStream::new(stream, Instant::now() + REQUEST_DEADLINE);
    let verifier = Arc::new(PinnedCertificateVerifier::new(&remote.certificate_sha256)?);
    let config = ClientConfig::builder().dangerous().with_custom_certificate_verifier(verifier).with_no_client_auth();
    let server_name = ServerName::try_from("localhost").map_err(|_| "invalid Node TLS server name".to_string())?.to_owned();
    let connection = ClientConnection::new(Arc::new(config), server_name).map_err(|error| error.to_string())?;
    let mut stream = StreamOwned::new(connection, stream);
    let body = zeroize::Zeroizing::new(serde_json::to_vec(&authentication).map_err(|error| error.to_string())?);
    let header = format!("POST /v1/keepalive HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: keep-alive\r\n\r\n", body.len());
    stream.write_all(header.as_bytes()).and_then(|_| stream.write_all(&body)).and_then(|_| stream.flush()).map_err(|error| error.to_string())?;
    let mut ready = [0u8; 1];
    stream.read_exact(&mut ready).map_err(|error| format!("could not establish the Node session: {error}"))?;
    if ready[0] != 1 { return Err("The Node could not establish the authenticated session".into()); }

    let fingerprint = remote.identity.fingerprint.clone();
    let worker_fingerprint = fingerprint.clone();
    let worker_node_id = remote.node_id.clone();
    let worker_token = zeroize::Zeroizing::new(token.to_string());
    let generation = NEXT_LAN_ANCHOR.fetch_add(1, Ordering::Relaxed);
    let (stop, receiver) = mpsc::channel();
    {
        let mut anchors = LAN_ANCHORS.get_or_init(|| Mutex::new(HashMap::new())).lock().map_err(|_| "Node connection is unavailable")?;
        if let Some((_, previous)) = anchors.insert(fingerprint.clone(), (generation, stop)) { let _ = previous.send(()); }
    }
    node_auth::remember_client(&fingerprint, token);
    let launched = thread::Builder::new().name("lume-lan-auth".into()).spawn(move || {
        let mut failed = false;
        loop {
            match receiver.recv_timeout(Duration::from_secs(4)) {
                Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            stream.sock.refresh_deadline(Duration::from_secs(12), Duration::from_secs(8));
            let mut reply = [0u8; 1];
            if stream.write_all(&[1]).and_then(|_| stream.flush()).and_then(|_| stream.read_exact(&mut reply)).is_err() || reply[0] != 1 { failed = true; break; }
            node_auth::touch_client_if_matches(&worker_fingerprint, Some(&worker_token));
        }
        if node_auth::forget_client_if_matches(&worker_fingerprint, Some(&worker_token)) && failed {
            crate::remote_sessions::connection_lost(&worker_node_id);
        }
        if let Ok(mut anchors) = LAN_ANCHORS.get_or_init(|| Mutex::new(HashMap::new())).lock() {
            if anchors.get(&worker_fingerprint).is_some_and(|(current, _)| *current == generation) { anchors.remove(&worker_fingerprint); }
        }
        stream.conn.send_close_notify();
        let _ = stream.conn.complete_io(&mut stream.sock);
    });
    if launched.is_err() {
        node_auth::forget_client(&fingerprint);
        stop_lan_anchor(&fingerprint);
        return Err("Could not maintain the authenticated Node connection".into());
    }
    Ok(())
}

pub fn remotes(directory: &Path) -> Result<Vec<RemoteNode>, String> {
    let _lock = REMOTE_STATE_LOCK
        .lock()
        .map_err(|_| "remote Node state is unavailable")?;
    let mut nodes = load_remote_state(directory)?.nodes;
    nodes.sort_by(|left, right| left.node_id.cmp(&right.node_id));
    Ok(nodes)
}

pub fn forget(directory: &Path, node_id: &str) -> Result<bool, String> {
    let _lock = REMOTE_STATE_LOCK
        .lock()
        .map_err(|_| "remote Node state is unavailable")?;
    let mut state = load_remote_state(directory)?;
    let fingerprint = state.nodes.iter().find(|node| node.node_id == node_id).map(|node| node.identity.fingerprint.clone());
    let previous = state.nodes.len();
    state.nodes.retain(|node| node.node_id != node_id);
    let removed = state.nodes.len() != previous;
    if removed {
        save_remote_state(directory, &state)?;
        if let Some(fingerprint) = fingerprint { node_auth::forget_client(&fingerprint); stop_lan_anchor(&fingerprint); }
    }
    Ok(removed)
}

fn validate_server_identity(
    pairing: &PairingUri,
    discovered: &DiscoveredNode,
    server: &NodeServerIdentity,
) -> Result<(), String> {
    verify(&server.binding_attestation)?;
    let payload = &server.binding_attestation.payload;
    if server.node_id != pairing.node_id
        || server.node_id != discovered.node_id
        || server.identity.fingerprint != pairing.identity_fingerprint
        || server.identity.fingerprint != discovered.identity_fingerprint
        || server.certificate_sha256 != discovered.certificate_sha256
        || server.binding_attestation.identity != server.identity
        || payload["nodeId"] != server.node_id
        || payload["certificateSha256"] != server.certificate_sha256
        || payload["protocolMinimum"].as_u64() != Some(server.protocol_minimum.into())
        || payload["protocolMaximum"].as_u64() != Some(server.protocol_maximum.into())
        || server.protocol_minimum > MAX_PROTOCOL_VERSION
        || server.protocol_maximum < MIN_PROTOCOL_VERSION
    {
        return Err("the Node identity or TLS binding does not match the pairing offer".into());
    }
    Ok(())
}

fn validate_discovered_identity(discovered: &DiscoveredNode, server: &NodeServerIdentity) -> Result<(), String> {
    verify(&server.binding_attestation)?;
    let payload = &server.binding_attestation.payload;
    if server.node_id != discovered.node_id
        || server.identity.fingerprint != discovered.identity_fingerprint
        || server.certificate_sha256 != discovered.certificate_sha256
        || server.binding_attestation.identity != server.identity
        || payload["nodeId"] != server.node_id
        || payload["certificateSha256"] != server.certificate_sha256
        || server.protocol_minimum > MAX_PROTOCOL_VERSION
        || server.protocol_maximum < MIN_PROTOCOL_VERSION
    {
        return Err("the Node identity or TLS binding does not match what was announced on the network".into());
    }
    Ok(())
}

/// A pairing request waiting for the person at the Node to confirm the same code.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingRequestHandle {
    pub request_id: String,
    pub code: String,
    pub expires_at: i64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingCheck {
    /// `pending`, `approved`, `denied` or `expired`.
    pub status: String,
    pub node: Option<RemoteNode>,
    /// Set when the Node also lets this device reach it through a Relay.
    pub relay: Option<crate::node_relay::RelayRemote>,
}

fn fetch_identity(discovered: &DiscoveredNode) -> Result<NodeServerIdentity, String> {
    let response = tls_json_request(discovered, "GET", "/v1/identity", None, &discovered.certificate_sha256)?;
    let identity = serde_json::from_value::<NodeServerIdentity>(response).map_err(|_| "invalid Node identity response".to_string())?;
    validate_discovered_identity(discovered, &identity)?;
    Ok(identity)
}

/// Asks a Node found on the network to pair, with no secret. The person at the Node approves it after
/// comparing the returned code with the one the Node shows.
pub fn request_pairing(directory: &Path, discovered: &DiscoveredNode) -> Result<PairingRequestHandle, String> {
    let server = fetch_identity(discovered)?;
    let identity = NodeIdentity::load_or_create(&directory.join(CLIENT_IDENTITY_DIRECTORY))?;
    let display_name = sysinfo::System::host_name().unwrap_or_else(|| "Lume client".into());
    let (statement, nonce) = node_pairing::pair_request_statement(&identity, &server.node_id, &display_name, &[NodeScope::Observe, NodeScope::ReadConversations, NodeScope::Prompt, NodeScope::Approve, NodeScope::Interrupt])?;
    let response = tls_json_request(
        discovered,
        "POST",
        "/v1/pair-request",
        Some(serde_json::to_value(&statement).map_err(|error| error.to_string())?),
        &server.certificate_sha256,
    )
    .map_err(|error| {
        if error.contains("invalid client pairing nonce") {
            // What a Node answers when it is older than the commitment.
            return "The other computer has an older Lume. Update it, or pair with a link instead.".to_string();
        }
        error.replace(" (HTTP 403)", "")
    })?;
    let request_id = response["requestId"].as_str().ok_or("the Node did not accept the request")?.to_string();
    let expires_at = response["expiresAt"].as_i64().ok_or("the Node did not accept the request")?;
    // Only now, with the id settled, does the Node learn the nonce: the code cannot be chosen by anyone.
    let reveal = node_pairing::pair_reveal_statement(&identity, &request_id, &nonce)?;
    tls_json_request(
        discovered,
        "POST",
        "/v1/pair-status",
        Some(serde_json::to_value(&reveal).map_err(|error| error.to_string())?),
        &server.certificate_sha256,
    )
    .map_err(|error| error.replace(" (HTTP 403)", ""))?;
    // Derived here from what this device saw, never taken from the Node's answer.
    let code = node_pairing::pair_code(&server.identity.fingerprint, &identity.public().fingerprint, &nonce, &request_id);
    Ok(PairingRequestHandle { request_id, code, expires_at })
}

/// Asks the Node whether the request was answered; when approved, records the computer on this device.
pub fn check_pairing(directory: &Path, discovered: &DiscoveredNode, request_id: &str) -> Result<PairingCheck, String> {
    let server = fetch_identity(discovered)?;
    let identity = NodeIdentity::load_or_create(&directory.join(CLIENT_IDENTITY_DIRECTORY))?;
    let statement = node_pairing::pair_status_statement(&identity, request_id)?;
    let response = tls_json_request(
        discovered,
        "POST",
        "/v1/pair-status",
        Some(serde_json::to_value(&statement).map_err(|error| error.to_string())?),
        &server.certificate_sha256,
    )?;
    let status = response["status"].as_str().unwrap_or("pending").to_string();
    if status != "approved" {
        return Ok(PairingCheck { status, node: None, relay: None });
    }
    let paired = serde_json::from_value::<PairedNodeClient>(response["client"].clone()).map_err(|_| "invalid paired client response".to_string())?;
    if paired.identity != *identity.public() || !paired.scopes.contains(&NodeScope::Observe) {
        return Err("the Node returned a different client identity or scope".into());
    }
    let remote = RemoteNode {
        node_id: server.node_id.clone(),
        address: discovered.address.clone(),
        port: discovered.port,
        identity: server.identity.clone(),
        certificate_sha256: server.certificate_sha256.clone(),
        device_id: paired.device_id.clone(),
        paired_at: paired.paired_at,
        last_seen_at: None,
    };
    upsert_remote(directory, remote.clone())?;
    let relay = match response["relayUrl"].as_str() {
        Some(url) if url.starts_with("https://") || url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost") => {
            let relay = crate::node_relay::RelayRemote {
                node_id: server.node_id,
                relay_url: url.trim_end_matches('/').to_string(),
                identity: server.identity,
                device_id: paired.device_id,
                paired_at: paired.paired_at,
            };
            crate::node_relay::save_remote(directory, relay.clone())?;
            Some(relay)
        }
        _ => None,
    };
    Ok(PairingCheck { status, node: Some(remote), relay })
}

fn parse_pairing_uri(uri: &str) -> Result<PairingUri, String> {
    let query = uri
        .trim()
        .strip_prefix("lume://pair-node?")
        .ok_or_else(|| "invalid Lume Node pairing URI".to_string())?;
    let values = query
        .split('&')
        .filter_map(|item| item.split_once('='))
        .collect::<HashMap<_, _>>();
    if values.get("v") != Some(&"1") {
        return Err("unsupported Lume Node pairing version".into());
    }
    let node_id = values.get("node").copied().unwrap_or_default();
    let offer_id = values.get("offer").copied().unwrap_or_default();
    let secret = values.get("secret").copied().unwrap_or_default();
    let identity_fingerprint = values.get("fingerprint").copied().unwrap_or_default();
    if !valid_identifier(node_id, 128)
        || !valid_token(offer_id, 128)
        || !valid_token(secret, 128)
        || !valid_fingerprint(identity_fingerprint)
    {
        return Err("invalid Lume Node pairing URI".into());
    }
    Ok(PairingUri {
        node_id: node_id.into(),
        offer_id: offer_id.into(),
        secret: secret.into(),
        identity_fingerprint: identity_fingerprint.into(),
    })
}

fn tls_json_request(
    node: &DiscoveredNode,
    method: &str,
    path: &str,
    body: Option<Value>,
    certificate_sha256: &str,
) -> Result<Value, String> {
    let deadline = Instant::now() + REQUEST_DEADLINE;
    let address = node
        .address
        .parse::<IpAddr>()
        .map_err(|_| "invalid Node address".to_string())?;
    let socket = SocketAddr::new(address, node.port);
    let stream = TcpStream::connect_timeout(&socket, CONNECTION_TIMEOUT)
        .map_err(|error| format!("could not connect to the Lume Node: {error}"))?;
    let stream = DeadlineStream::new(stream, deadline);
    let verifier = Arc::new(PinnedCertificateVerifier::new(certificate_sha256)?);
    let config = ClientConfig::builder()
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let server_name = ServerName::try_from("localhost")
        .map_err(|_| "invalid Node TLS server name".to_string())?
        .to_owned();
    let connection =
        ClientConnection::new(Arc::new(config), server_name).map_err(|error| error.to_string())?;
    let mut stream = StreamOwned::new(connection, stream);
    let body = body
        .map(|mut body| {
            let result = serde_json::to_vec(&body).map(zeroize::Zeroizing::new).map_err(|error| error.to_string());
            for path in ["/secret", "/proof/signedPayload", "/proof/payload/otpCode", "/proof/payload/authToken"] {
                if let Some(Value::String(secret)) = body.pointer_mut(path) { secret.zeroize(); }
            }
            result
        })
        .transpose()?
        .unwrap_or_else(|| zeroize::Zeroizing::new(Vec::new()));
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .and_then(|_| stream.write_all(&body))
        .and_then(|_| stream.flush())
        .map_err(|error| error.to_string())?;
    node_http::read_json_response(&mut stream, MAX_HTTP_RESPONSE_BYTES)
}

#[cfg(test)]
fn parse_http_response(response: &[u8]) -> Result<Value, String> {
    node_http::parse_json_response(response)
}

#[derive(Debug)]
struct PinnedCertificateVerifier {
    expected_sha256: String,
    algorithms: WebPkiSupportedAlgorithms,
}

impl PinnedCertificateVerifier {
    fn new(expected_sha256: &str) -> Result<Self, String> {
        if !valid_fingerprint(expected_sha256) {
            return Err("invalid pinned Node certificate fingerprint".into());
        }
        Ok(Self {
            expected_sha256: expected_sha256.into(),
            algorithms: rustls::crypto::ring::default_provider().signature_verification_algorithms,
        })
    }
}

impl ServerCertVerifier for PinnedCertificateVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        if sha256_hex(end_entity.as_ref()) != self.expected_sha256 {
            return Err(TlsError::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            ));
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls12_signature(message, certificate, signature, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        verify_tls13_signature(message, certificate, signature, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

fn update_remote_contact(directory: &Path, remote: &RemoteNode) -> Result<(), String> {
    let _lock = REMOTE_STATE_LOCK
        .lock()
        .map_err(|_| "remote Node state is unavailable")?;
    let mut state = load_remote_state(directory)?;
    let Some(stored) = state.nodes.iter_mut().find(|node| {
        node.node_id == remote.node_id
            && node.device_id == remote.device_id
            && node.identity == remote.identity
            && node.certificate_sha256 == remote.certificate_sha256
    }) else {
        // A concurrent Forget or re-pair must not be undone by a delayed response.
        return Ok(());
    };
    let now = now_millis();
    let address_changed = stored.address != remote.address || stored.port != remote.port;
    let seen_due = stored
        .last_seen_at
        .is_none_or(|at| now.saturating_sub(at) >= LAST_SEEN_WRITE_INTERVAL_MS);
    if address_changed || seen_due {
        stored.address = remote.address.clone();
        stored.port = remote.port;
        stored.last_seen_at = Some(now);
        save_remote_state(directory, &state)?;
    }
    Ok(())
}

fn upsert_remote(directory: &Path, remote: RemoteNode) -> Result<(), String> {
    let _lock = REMOTE_STATE_LOCK
        .lock()
        .map_err(|_| "remote Node state is unavailable")?;
    let mut state = load_remote_state(directory)?;
    state.nodes.retain(|node| node.node_id != remote.node_id);
    state.nodes.push(remote);
    state
        .nodes
        .sort_by(|left, right| left.node_id.cmp(&right.node_id));
    save_remote_state(directory, &state)
}

fn load_remote_state(directory: &Path) -> Result<RemoteNodeState, String> {
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    restrict_directory(directory)?;
    let path = directory.join(REMOTE_STATE_FILE);
    if !path.exists() {
        return Ok(RemoteNodeState::default());
    }
    let payload = fs::read(path).map_err(|error| error.to_string())?;
    serde_json::from_slice(&payload).map_err(|error| format!("invalid remote Node state: {error}"))
}

fn save_remote_state(directory: &Path, state: &RemoteNodeState) -> Result<(), String> {
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    restrict_directory(directory)?;
    let path = directory.join(REMOTE_STATE_FILE);
    let temporary = directory.join(format!("{REMOTE_STATE_FILE}.tmp-{}", process::id()));
    let payload = serde_json::to_vec_pretty(state).map_err(|error| error.to_string())?;
    write_restricted(&temporary, &payload)?;
    if path.exists() {
        fs::remove_file(&path).map_err(|error| error.to_string())?;
    }
    fs::rename(temporary, path).map_err(|error| error.to_string())
}

fn valid_identifier(value: &str, maximum: usize) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value.len() <= maximum
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_.:".contains(character))
}

fn valid_token(value: &str, maximum: usize) -> bool {
    !value.is_empty()
        && value.len() <= maximum
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || "-_".contains(character))
}

fn valid_fingerprint(value: &str) -> bool {
    value.len() == 64 && value.chars().all(|character| character.is_ascii_hexdigit())
}

fn sha256_hex(value: &[u8]) -> String {
    Sha256::digest(value)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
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
fn write_restricted(path: &Path, value: &[u8]) -> Result<(), String> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|error| error.to_string())?;
    file.write_all(value).map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())
}

#[cfg(not(unix))]
fn write_restricted(path: &Path, value: &[u8]) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    file.write_all(value).map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, path::PathBuf};

    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};

    use crate::node_network::NodeNetworkServer;

    fn test_directory(name: &str) -> PathBuf {
        let mut random = [0_u8; 8];
        getrandom::getrandom(&mut random).expect("random test directory");
        env::temp_dir().join(format!(
            "lume-node-client-{name}-{}",
            URL_SAFE_NO_PAD.encode(random)
        ))
    }

    #[test]
    fn pairing_uri_requires_all_high_entropy_fields() {
        let parsed = parse_pairing_uri(
            "lume://pair-node?v=1&node=node-home&offer=abc_DEF-123&secret=secret_ABC-123&fingerprint=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        )
        .expect("pairing URI");
        assert_eq!(parsed.node_id, "node-home");
        assert!(parse_pairing_uri("lume://pair-node?v=1&node=node-home").is_err());
    }

    #[test]
    fn pinned_verifier_rejects_a_different_certificate() {
        let verifier = PinnedCertificateVerifier::new(&"a".repeat(64)).expect("verifier");
        let certificate = CertificateDer::from(vec![1, 2, 3]);
        assert!(verifier
            .verify_server_cert(
                &certificate,
                &[],
                &ServerName::try_from("localhost").expect("server name"),
                &[],
                UnixTime::since_unix_epoch(Duration::from_secs(1))
            )
            .is_err());
    }

    #[test]
    fn http_errors_do_not_hide_the_remote_status() {
        let response = b"HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\n\r\n{\"error\":\"Node authentication failed\"}";
        assert_eq!(
            parse_http_response(response).err().as_deref(),
            Some("Node authentication failed (HTTP 401)")
        );
    }

    #[test]
    #[ignore = "requires a loopback socket"]
    fn client_pairs_and_reads_remote_health() {
        let server_directory = test_directory("server");
        let client_directory = test_directory("client");
        let initial_health = crate::node_service::health(&server_directory).expect("Node health");
        let identity = NodeIdentity::load_or_create(&server_directory).expect("Node identity");
        let server = NodeNetworkServer::start(
            &server_directory,
            &initial_health.node_id,
            std::net::Ipv4Addr::LOCALHOST.into(),
            0,
            &identity,
        )
        .expect("Node server");
        let offer =
            node_pairing::begin_pairing(&server_directory, &initial_health.node_id, &identity)
                .expect("pairing offer");
        let pairing = PairingUri {
            node_id: offer.node_id,
            offer_id: offer.offer_id,
            secret: offer.secret,
            identity_fingerprint: offer.node_identity.fingerprint,
        };
        let discovered = DiscoveredNode {
            node_id: server.identity.node_id.clone(),
            address: "127.0.0.1".into(),
            port: server.port,
            identity_fingerprint: server.identity.identity.fingerprint.clone(),
            certificate_sha256: server.identity.certificate_sha256.clone(),
            protocol_minimum: server.identity.protocol_minimum,
            protocol_maximum: server.identity.protocol_maximum,
        };

        let remote = pair_at(&client_directory, &pairing, &discovered).expect("paired Node");
        let health = remote_health(&client_directory, &remote.node_id, Duration::ZERO)
            .expect("authenticated remote health");
        assert_eq!(health.node_id, remote.node_id);
        assert_eq!(health.identity_fingerprint, remote.identity.fingerprint);

        drop(server);
        let _ = fs::remove_dir_all(server_directory);
        let _ = fs::remove_dir_all(client_directory);
    }

    #[test]
    #[ignore = "requires a loopback socket and a disposable unlocked OS credential store"]
    fn lan_otp_session_survives_actions_but_not_a_detected_disconnect() {
        let server_directory = test_directory("otp-server");
        let client_directory = test_directory("otp-client");
        let initial = crate::node_service::health(&server_directory).unwrap();
        let identity = NodeIdentity::load_or_create(&server_directory).unwrap();
        let server = NodeNetworkServer::start(&server_directory, &initial.node_id, std::net::Ipv4Addr::LOCALHOST.into(), 0, &identity).unwrap();
        let offer = node_pairing::begin_pairing(&server_directory, &initial.node_id, &identity).unwrap();
        let pairing = PairingUri { node_id: offer.node_id, offer_id: offer.offer_id, secret: offer.secret, identity_fingerprint: offer.node_identity.fingerprint };
        let discovered = DiscoveredNode {
            node_id: server.identity.node_id.clone(), address: "127.0.0.1".into(), port: server.port,
            identity_fingerprint: server.identity.identity.fingerprint.clone(), certificate_sha256: server.identity.certificate_sha256.clone(),
            protocol_minimum: server.identity.protocol_minimum, protocol_maximum: server.identity.protocol_maximum,
        };
        let mut remote = pair_at(&client_directory, &pairing, &discovered).unwrap();
        let (code, next_code) = crate::node_auth::prepare_test_authenticator_codes(&server_directory).unwrap();
        assert!(remote_health(&client_directory, &remote.node_id, Duration::ZERO).unwrap_err().contains(node_auth::OTP_REQUIRED));
        authenticate(&client_directory, &remote.node_id, &code).unwrap();
        assert!(remote_health(&client_directory, &remote.node_id, Duration::ZERO).is_ok());
        assert!(remote_health(&client_directory, &remote.node_id, Duration::ZERO).is_ok(), "ordinary actions do not require another code");

        drop(server);
        assert!(remote_health(&client_directory, &remote.node_id, Duration::ZERO).is_err(), "the client detects a lost transport");
        assert!(node_auth::client_token(&remote.identity.fingerprint).is_none(), "the detected failure drops the local grant immediately");
        let restarted = NodeNetworkServer::start(&server_directory, &initial.node_id, std::net::Ipv4Addr::LOCALHOST.into(), 0, &identity).unwrap();
        remote.port = restarted.port;
        upsert_remote(&client_directory, remote.clone()).unwrap();
        assert!(remote_health(&client_directory, &remote.node_id, Duration::ZERO).unwrap_err().contains(node_auth::OTP_REQUIRED));
        assert!(authenticate(&client_directory, &remote.node_id, &code).is_err(), "a used OTP cannot be replayed after disconnect");
        authenticate(&client_directory, &remote.node_id, &next_code).expect("a fresh OTP restores the authenticated LAN session");
        assert!(remote_health(&client_directory, &remote.node_id, Duration::ZERO).is_ok());

        // Revoking the device cuts off access immediately even with an active authenticated session.
        node_pairing::revoke(&server_directory, &remote.device_id).unwrap();
        assert!(remote_health(&client_directory, &remote.node_id, Duration::ZERO).is_err(), "revoked device loses LAN access immediately");
        stop_lan_anchor(&remote.identity.fingerprint);
        crate::node_auth::disable(&server_directory).unwrap();
        drop(restarted);
        let _ = fs::remove_dir_all(server_directory);
        let _ = fs::remove_dir_all(client_directory);
    }

    #[test]
    #[ignore = "requires a loopback socket"]
    fn client_pairs_by_comparing_a_code() {
        let server_directory = test_directory("code-server");
        let client_directory = test_directory("code-client");
        let initial_health = crate::node_service::health(&server_directory).expect("Node health");
        let identity = NodeIdentity::load_or_create(&server_directory).expect("Node identity");
        let server = NodeNetworkServer::start(&server_directory, &initial_health.node_id, std::net::Ipv4Addr::LOCALHOST.into(), 0, &identity).expect("Node server");
        let discovered = DiscoveredNode {
            node_id: server.identity.node_id.clone(),
            address: "127.0.0.1".into(),
            port: server.port,
            identity_fingerprint: server.identity.identity.fingerprint.clone(),
            certificate_sha256: server.identity.certificate_sha256.clone(),
            protocol_minimum: server.identity.protocol_minimum,
            protocol_maximum: server.identity.protocol_maximum,
        };

        let handle = request_pairing(&client_directory, &discovered).expect("request");
        assert_eq!(check_pairing(&client_directory, &discovered, &handle.request_id).expect("pending").status, "pending");
        assert!(remotes(&client_directory).unwrap().is_empty(), "nothing is paired before the approval");
        // The person at the Node sees the same code the device shows.
        let waiting = node_pairing::pending_requests(&server_directory, &identity.public().fingerprint, now_millis()).unwrap();
        assert_eq!(waiting.len(), 1);
        assert_eq!(waiting[0].code, handle.code);
        node_pairing::decide(&server_directory, &handle.request_id, true, now_millis()).unwrap();
        let check = check_pairing(&client_directory, &discovered, &handle.request_id).expect("approved");
        assert_eq!(check.status, "approved");
        assert!(check.relay.is_none(), "this Node has no Relay configured");
        let remote = check.node.expect("remote recorded");
        let health = remote_health(&client_directory, &remote.node_id, Duration::ZERO).expect("authenticated remote health");
        assert_eq!(health.node_id, remote.node_id);

        drop(server);
        let _ = fs::remove_dir_all(server_directory);
        let _ = fs::remove_dir_all(client_directory);
    }
}
