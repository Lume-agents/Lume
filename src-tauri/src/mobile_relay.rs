use std::{
    collections::{HashMap, HashSet},
    env,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::{
    domain::MobileScope,
    mobile_gateway::{relay_public_key_fingerprint, MobileGateway, MobileRelayConfig},
    mobile_server::{
        decrypt_json, emit_paired_device, encrypt_json, execute_authenticated_secure_payload,
        mobile_snapshot, timestamp_is_recent, EncryptedEnvelope, SecurePairPayload,
        SecureRequestPayload, SecureStreamAuthPayload,
    },
    mobile_updates::PhoneFeed,
    node_identity::NodeIdentity,
    node_service::DEFAULT_RELAY,
    protocol::{self, HubStreamMessage},
    relay_link::{RelayEvent, RelayLink, Role},
    state::AppState,
};

const RELAY_CHUNK_BYTES: usize = 96 * 1024;
const MAX_CHUNKS_PER_TRANSFER: usize = 300;
const MAX_PENDING_TRANSFERS_PER_PEER: usize = 4;
const MAX_PENDING_BYTES_PER_PEER: usize = 32 * 1024 * 1024;
const MAX_TOTAL_PENDING_BYTES: usize = 64 * 1024 * 1024;
const MAX_PENDING_PEERS: usize = 32;
const MAX_UNAUTH_FRAME_BYTES: usize = 64 * 1024;
const MAX_INFLIGHT_SECURE_REQUESTS: usize = 16;
const CHUNK_TRANSFER_TTL: Duration = Duration::from_secs(30);
const CHUNK_PRUNE_INTERVAL: Duration = Duration::from_secs(10);
const RELAY_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(25);
const RELAY_HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(65);
const RELAY_HEALTHY_SESSION_RESET: Duration = Duration::from_secs(5);
const STREAM_POLL_INTERVAL: Duration = Duration::from_millis(80);
const RELAY_STREAM_COALESCE_INTERVAL: Duration = Duration::from_millis(300);
/// The part of what the Relay accepts that updates leave free, for the answers to what the phone asks.
const RELAY_RESERVE: f64 = 0.35;
const RECEIVE_TIMEOUT_ACTIVE: Duration = Duration::from_millis(40);
const RECEIVE_TIMEOUT_IDLE: Duration = Duration::from_millis(100);
const RELAY_STATUS_EVENT: &str = "lume://mobile-relay-status";

static NEXT_RELAY_MSG_ID: AtomicU64 = AtomicU64::new(1);

fn next_message_id() -> String {
    format!("m{}", NEXT_RELAY_MSG_ID.fetch_add(1, Ordering::Relaxed))
}

fn decode_public_key(public_key: &str) -> Result<[u8; 32], String> {
    let bytes = URL_SAFE_NO_PAD
        .decode(public_key.trim())
        .map_err(|_| "Chave pública do Relay inválida".to_string())?;
    bytes
        .try_into()
        .map_err(|_| "Chave pública do Relay inválida".to_string())
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileRelayStatus {
    pub enabled: bool,
    pub connected: bool,
    pub relay_url: Option<String>,
    pub room: Option<String>,
    pub error: Option<String>,
}

enum RelayCommand {
    OpenPairing,
    Authorize(String),
    RevokeKey(String),
    Revoke {
        device_id: String,
        public_key: Option<String>,
    },
    SendWire {
        to: String,
        wire: RelayMobileWire,
    },
    Stop,
}

#[derive(Clone)]
pub struct MobileRelayController {
    inner: Arc<Mutex<RelayRuntime>>,
    status: Arc<Mutex<MobileRelayStatus>>,
    state: Option<AppState>,
    gateway: Option<MobileGateway>,
    app: Option<AppHandle>,
    data_dir: Option<PathBuf>,
    relay_url_override: Option<String>,
}

struct RelayRuntime {
    running: Option<Arc<AtomicBool>>,
    commands: Option<Sender<RelayCommand>>,
    handle: Option<JoinHandle<()>>,
}

impl Default for MobileRelayController {
    fn default() -> Self {
        Self {
            inner: Arc::new(Mutex::new(RelayRuntime {
                running: None,
                commands: None,
                handle: None,
            })),
            status: Arc::new(Mutex::new(MobileRelayStatus::default())),
            state: None,
            gateway: None,
            app: None,
            data_dir: None,
            relay_url_override: None,
        }
    }
}

impl MobileRelayController {
    pub fn new(
        state: AppState,
        gateway: MobileGateway,
        app: Option<AppHandle>,
        data_dir: &Path,
    ) -> Self {
        Self {
            inner: Arc::new(Mutex::new(RelayRuntime {
                running: None,
                commands: None,
                handle: None,
            })),
            status: Arc::new(Mutex::new(MobileRelayStatus::default())),
            state: Some(state),
            gateway: Some(gateway),
            app,
            data_dir: Some(data_dir.to_path_buf()),
            relay_url_override: None,
        }
    }

    #[cfg(test)]
    pub fn with_relay_url(mut self, url: String) -> Self {
        self.relay_url_override = Some(url);
        self
    }

    pub fn status(&self) -> MobileRelayStatus {
        self.status
            .lock()
            .map(|status| status.clone())
            .unwrap_or_default()
    }

    pub fn enable(&self) -> Result<MobileRelayStatus, String> {
        let mut runtime = self
            .inner
            .lock()
            .map_err(|_| "Não foi possível ativar o Relay mobile".to_string())?;
        if runtime.running.is_some() {
            return Ok(self.status());
        }
        let state = self
            .state
            .clone()
            .ok_or_else(|| "O gateway mobile local não está disponível".to_string())?;
        let gateway = self
            .gateway
            .clone()
            .ok_or_else(|| "O pareamento mobile não está disponível".to_string())?;
        let data_dir = self
            .data_dir
            .clone()
            .ok_or_else(|| "Pasta de dados do Lume indisponível".to_string())?;
        let identity = NodeIdentity::load_or_create(&data_dir.join("mobile").join("relay"))?;
        let room = identity.public().fingerprint.clone();
        let relay_url = self
            .relay_url_override
            .clone()
            .or_else(|| {
                env::var("LUME_RELAY_URL")
                    .ok()
                    .map(|value| value.trim().to_string())
                    .filter(|value| !value.is_empty())
            })
            .unwrap_or_else(|| DEFAULT_RELAY.to_string());

        gateway.set_relay_config(Some(MobileRelayConfig {
            relay_url: relay_url.clone(),
            room: room.clone(),
        }));

        let running = Arc::new(AtomicBool::new(true));
        let (tx, rx) = mpsc::channel::<RelayCommand>();
        let hook_tx = tx.clone();
        gateway.set_relay_authorize_hook(Some(Arc::new(move |public_key| {
            let _ = hook_tx.send(RelayCommand::Authorize(public_key));
        })));
        let revoke_tx = tx.clone();
        gateway.set_relay_revoke_key_hook(Some(Arc::new(move |public_key| {
            let _ = revoke_tx.send(RelayCommand::RevokeKey(public_key));
        })));

        let initial_status = MobileRelayStatus {
            enabled: true,
            connected: false,
            relay_url: Some(relay_url.clone()),
            room: Some(room.clone()),
            error: None,
        };
        if let Ok(mut slot) = self.status.lock() {
            *slot = initial_status.clone();
        }
        emit_relay_status(self.app.as_ref(), &initial_status);

        let worker_running = running.clone();
        let worker_status = self.status.clone();
        let worker_tx = tx.clone();
        let app = self.app.clone();
        let handle = thread::Builder::new()
            .name("lume-mobile-relay".into())
            .spawn(move || {
                run_worker(
                    worker_running,
                    worker_tx,
                    rx,
                    worker_status,
                    state,
                    gateway,
                    app,
                    identity,
                    relay_url,
                    room,
                );
            })
            .map_err(|error| format!("Não foi possível iniciar o Relay mobile: {error}"))?;

        runtime.running = Some(running);
        runtime.commands = Some(tx);
        runtime.handle = Some(handle);
        Ok(initial_status)
    }

    pub fn disable(&self) -> MobileRelayStatus {
        let handle = {
            let Ok(mut runtime) = self.inner.lock() else {
                return self.status();
            };
            if let Some(running) = runtime.running.take() {
                running.store(false, Ordering::Relaxed);
            }
            if let Some(tx) = runtime.commands.take() {
                let _ = tx.send(RelayCommand::Stop);
            }
            runtime.handle.take()
        };
        if let Some(gateway) = &self.gateway {
            gateway.set_relay_config(None);
            gateway.set_relay_authorize_hook(None);
            gateway.set_relay_revoke_key_hook(None);
        }
        let status = MobileRelayStatus::default();
        if let Ok(mut slot) = self.status.lock() {
            *slot = status.clone();
        }
        emit_relay_status(self.app.as_ref(), &status);
        if let Some(handle) = handle {
            let _ = handle.join();
        }
        status
    }

    pub fn notify_pairing_opened(&self) {
        if let Ok(runtime) = self.inner.lock() {
            if let Some(tx) = &runtime.commands {
                let _ = tx.send(RelayCommand::OpenPairing);
            }
        }
    }

    pub fn revoke_device(&self, device_id: &str, public_key: Option<String>) {
        if let Ok(runtime) = self.inner.lock() {
            if let Some(tx) = &runtime.commands {
                let _ = tx.send(RelayCommand::Revoke {
                    device_id: device_id.to_string(),
                    public_key,
                });
            }
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum RelayMobileWire {
    Chunk {
        #[serde(rename = "transferId")]
        transfer_id: String,
        index: usize,
        total: usize,
        data: String,
    },
    PairRequest {
        #[serde(rename = "requestId")]
        request_id: String,
        nonce: String,
        ciphertext: String,
    },
    PairResponse {
        #[serde(rename = "requestId")]
        request_id: String,
        status: u16,
        #[serde(skip_serializing_if = "Option::is_none")]
        nonce: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ciphertext: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<RelayErrorBody>,
    },
    SecureRequest {
        #[serde(rename = "requestId")]
        request_id: String,
        #[serde(rename = "deviceId")]
        device_id: String,
        nonce: String,
        ciphertext: String,
    },
    SecureResponse {
        #[serde(rename = "requestId")]
        request_id: String,
        status: u16,
        #[serde(skip_serializing_if = "Option::is_none")]
        nonce: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        ciphertext: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<RelayErrorBody>,
    },
    StreamAuth {
        #[serde(rename = "deviceId")]
        device_id: String,
        nonce: String,
        ciphertext: String,
    },
    StreamMessage {
        sequence: u64,
        nonce: String,
        ciphertext: String,
    },
    StreamError {
        code: String,
        message: String,
    },
    StreamClose {
        /// The stream that ends. Phones before 1.1.0 do not say which one.
        #[serde(rename = "streamNonce", default, skip_serializing_if = "Option::is_none")]
        stream_nonce: Option<String>,
    },
}

#[derive(Deserialize, Serialize)]
struct RelayErrorBody {
    code: String,
    message: String,
}

struct StreamSubscriber {
    device_id: String,
    key: [u8; 32],
    stream_nonce: String,
    message_sequence: u64,
    event_sequence: u64,
    last_push_at: Instant,
    feed: PhoneFeed,
}

struct PendingTransfer {
    total: usize,
    parts: Vec<Option<Vec<u8>>>,
    received: usize,
    bytes: usize,
    created_at: Instant,
}

#[derive(Default)]
struct ChunkReassembler {
    peers: HashMap<String, HashMap<String, PendingTransfer>>,
    total_bytes: usize,
}

impl ChunkReassembler {
    fn push(
        &mut self,
        peer: &str,
        transfer_id: String,
        index: usize,
        total: usize,
        data_b64: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        if total == 0 || total > MAX_CHUNKS_PER_TRANSFER || index >= total {
            return Err("Quadro fragmentado inválido".into());
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(data_b64)
            .map_err(|_| "Dados fragmentados inválidos".to_string())?;
        if bytes.len() > RELAY_CHUNK_BYTES + 1024 {
            return Err("Fragmento excede o limite".into());
        }
        self.prune_peer_expired(peer);
        if !self.peers.contains_key(peer) && self.peers.len() >= MAX_PENDING_PEERS {
            self.prune_expired();
            if self.peers.len() >= MAX_PENDING_PEERS {
                return Err("Muitos pares fragmentando simultaneamente".into());
            }
        }
        let peer_bytes: usize = self
            .peers
            .get(peer)
            .map(|map| map.values().map(|transfer| transfer.bytes).sum())
            .unwrap_or(0);
        if peer_bytes.saturating_add(bytes.len()) > MAX_PENDING_BYTES_PER_PEER
            || self.total_bytes.saturating_add(bytes.len()) > MAX_TOTAL_PENDING_BYTES
        {
            return Err("Limite de memória para fragmentos excedido".into());
        }
        let peer_map = self.peers.entry(peer.to_string()).or_default();
        if !peer_map.contains_key(&transfer_id) && peer_map.len() >= MAX_PENDING_TRANSFERS_PER_PEER
        {
            return Err("Muitas transferências simultâneas".into());
        }
        let transfer = peer_map
            .entry(transfer_id.clone())
            .or_insert_with(|| PendingTransfer {
                total,
                parts: vec![None; total],
                received: 0,
                bytes: 0,
                created_at: Instant::now(),
            });
        if transfer.total != total {
            let removed = peer_map.remove(&transfer_id);
            if let Some(removed) = removed {
                self.total_bytes = self.total_bytes.saturating_sub(removed.bytes);
            }
            return Err("Total de fragmentos inconsistente".into());
        }
        if transfer.parts[index].is_none() {
            let chunk_len = bytes.len();
            transfer.parts[index] = Some(bytes);
            transfer.received += 1;
            transfer.bytes = transfer.bytes.saturating_add(chunk_len);
            self.total_bytes = self.total_bytes.saturating_add(chunk_len);
        }
        if transfer.received == transfer.total {
            let completed = peer_map.remove(&transfer_id).expect("completed transfer");
            self.total_bytes = self.total_bytes.saturating_sub(completed.bytes);
            if peer_map.is_empty() {
                self.peers.remove(peer);
            }
            let total_len: usize = completed
                .parts
                .iter()
                .filter_map(|part| part.as_ref().map(Vec::len))
                .sum();
            let mut joined = Vec::with_capacity(total_len);
            for part in completed.parts.into_iter().flatten() {
                joined.extend_from_slice(&part);
            }
            return Ok(Some(joined));
        }
        Ok(None)
    }

    fn prune_peer_expired(&mut self, peer: &str) {
        let mut empty = false;
        if let Some(peer_map) = self.peers.get_mut(peer) {
            let mut removed_bytes = 0_usize;
            peer_map.retain(|_, transfer| {
                let keep = transfer.created_at.elapsed() <= CHUNK_TRANSFER_TTL;
                if !keep {
                    removed_bytes = removed_bytes.saturating_add(transfer.bytes);
                }
                keep
            });
            self.total_bytes = self.total_bytes.saturating_sub(removed_bytes);
            empty = peer_map.is_empty();
        }
        if empty {
            self.peers.remove(peer);
        }
    }

    fn prune_expired(&mut self) {
        let mut removed_bytes = 0_usize;
        self.peers.retain(|_, peer_map| {
            peer_map.retain(|_, transfer| {
                let keep = transfer.created_at.elapsed() <= CHUNK_TRANSFER_TTL;
                if !keep {
                    removed_bytes = removed_bytes.saturating_add(transfer.bytes);
                }
                keep
            });
            !peer_map.is_empty()
        });
        self.total_bytes = self.total_bytes.saturating_sub(removed_bytes);
    }

    fn remove_peer(&mut self, peer: &str) {
        if let Some(removed) = self.peers.remove(peer) {
            let removed_bytes: usize = removed.values().map(|transfer| transfer.bytes).sum();
            self.total_bytes = self.total_bytes.saturating_sub(removed_bytes);
        }
    }

    fn clear(&mut self) {
        self.peers.clear();
        self.total_bytes = 0;
    }
}

#[derive(Debug)]
enum SendWireError {
    Encode(String),
    Transport(String),
}

fn encode_wire_frames(message: &RelayMobileWire) -> Result<Vec<Vec<u8>>, String> {
    let raw = serde_json::to_vec(message).map_err(|error| error.to_string())?;
    if raw.len() <= RELAY_CHUNK_BYTES {
        return Ok(vec![raw]);
    }
    let total = raw.len().div_ceil(RELAY_CHUNK_BYTES);
    if total > MAX_CHUNKS_PER_TRANSFER {
        return Err("Mensagem excede o limite do Relay".into());
    }
    let mut id_bytes = [0_u8; 9];
    getrandom::getrandom(&mut id_bytes).map_err(|error| error.to_string())?;
    let transfer_id = URL_SAFE_NO_PAD.encode(id_bytes);
    let mut frames = Vec::with_capacity(total);
    for (index, slice) in raw.chunks(RELAY_CHUNK_BYTES).enumerate() {
        let chunk = RelayMobileWire::Chunk {
            transfer_id: transfer_id.clone(),
            index,
            total,
            data: URL_SAFE_NO_PAD.encode(slice),
        };
        frames.push(serde_json::to_vec(&chunk).map_err(|error| error.to_string())?);
    }
    Ok(frames)
}

fn send_wire(
    link: &mut RelayLink,
    to: Option<&str>,
    message: &RelayMobileWire,
) -> Result<(), SendWireError> {
    let frames = encode_wire_frames(message).map_err(SendWireError::Encode)?;
    for frame in frames {
        link.wait_for_room(frame.len());
        let id = next_message_id();
        link.send(to, &id, &frame)
            .map_err(SendWireError::Transport)?;
    }
    Ok(())
}

struct InflightGuard(Arc<AtomicUsize>);

impl Drop for InflightGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

#[allow(clippy::too_many_arguments)]
fn run_worker(
    running: Arc<AtomicBool>,
    tx: Sender<RelayCommand>,
    rx: Receiver<RelayCommand>,
    status: Arc<Mutex<MobileRelayStatus>>,
    state: AppState,
    gateway: MobileGateway,
    app: Option<AppHandle>,
    identity: NodeIdentity,
    relay_url: String,
    room: String,
) {
    let mut backoff = Duration::from_secs(1);
    let mut subscribers: HashMap<String, StreamSubscriber> = HashMap::new();
    let mut authorized_fingerprints: HashSet<String> = HashSet::new();
    let mut reassembler = ChunkReassembler::default();
    let inflight_requests = Arc::new(AtomicUsize::new(0));

    while running.load(Ordering::Relaxed) {
        while let Ok(command) = rx.try_recv() {
            if matches!(command, RelayCommand::Stop) {
                return;
            }
        }
        match RelayLink::connect(&relay_url, &room, &identity, Role::Node, None) {
            Ok(mut link) => {
                let mut active_timeout = false;
                if let Err(error) = link.set_read_timeout(Some(RECEIVE_TIMEOUT_IDLE)) {
                    update_status(&running, &status, app.as_ref(), false, Some(error));
                    link.close();
                } else {
                    subscribers.clear();
                    authorized_fingerprints.clear();
                    reassembler.clear();

                    let mut setup_error = None;
                    if let Ok(keys) = state.mobile_device_relay_keys() {
                        for (_, key) in keys {
                            if let Ok(raw_key) = decode_public_key(&key) {
                                if let Err(error) = link.authorize(&raw_key) {
                                    setup_error = Some(error);
                                    break;
                                }
                                if let Ok(fp) = relay_public_key_fingerprint(&key) {
                                    authorized_fingerprints.insert(fp);
                                }
                            }
                        }
                    }
                    if setup_error.is_none() {
                        if let Some((secret, ttl)) = gateway.active_relay_pairing_offer() {
                            if let Err(error) =
                                link.open_pairing(&secret, ttl.min(u32::MAX as u64) as u32)
                            {
                                setup_error = Some(error);
                            }
                        }
                    }
                    if let Some(error) = setup_error {
                        update_status(&running, &status, app.as_ref(), false, Some(error));
                        link.close();
                    } else {
                        update_status(&running, &status, app.as_ref(), true, None);
                        let connected_at = Instant::now();
                        let mut last_relay_heartbeat = Instant::now();
                        let mut last_stream_poll = Instant::now();
                        let mut last_chunk_prune = Instant::now();

                        'connected: while running.load(Ordering::Relaxed) {
                    while let Ok(command) = rx.try_recv() {
                        match command {
                            RelayCommand::Stop => {
                                link.close();
                                return;
                            }
                            RelayCommand::OpenPairing => {
                                if let Some((secret, ttl)) = gateway.active_relay_pairing_offer() {
                                    if let Err(error) =
                                        link.open_pairing(&secret, ttl.min(u32::MAX as u64) as u32)
                                    {
                                        update_status(
                                            &running,
                                            &status,
                                            app.as_ref(),
                                            false,
                                            Some(error),
                                        );
                                        break 'connected;
                                    }
                                }
                            }
                            RelayCommand::Authorize(public_key) => {
                                if let Ok(raw_key) = decode_public_key(&public_key) {
                                    if let Err(error) = link.authorize(&raw_key) {
                                        update_status(
                                            &running,
                                            &status,
                                            app.as_ref(),
                                            false,
                                            Some(error),
                                        );
                                        break 'connected;
                                    }
                                    if let Ok(fp) = relay_public_key_fingerprint(&public_key) {
                                        authorized_fingerprints.insert(fp);
                                    }
                                }
                            }
                            RelayCommand::RevokeKey(public_key) => {
                                if let Ok(fingerprint) = relay_public_key_fingerprint(&public_key) {
                                    authorized_fingerprints.remove(&fingerprint);
                                    subscribers.remove(&fingerprint);
                                    reassembler.remove_peer(&fingerprint);
                                    if let Err(error) = link.revoke(&fingerprint) {
                                        update_status(
                                            &running,
                                            &status,
                                            app.as_ref(),
                                            false,
                                            Some(error),
                                        );
                                        break 'connected;
                                    }
                                }
                            }
                            RelayCommand::Revoke {
                                device_id,
                                public_key,
                            } => {
                                let revoked_peers: Vec<String> = subscribers
                                    .iter()
                                    .filter(|(_, sub)| sub.device_id == device_id)
                                    .map(|(peer, _)| peer.clone())
                                    .collect();
                                for peer in revoked_peers {
                                    subscribers.remove(&peer);
                                    reassembler.remove_peer(&peer);
                                    let _ = send_wire(
                                        &mut link,
                                        Some(&peer),
                                        &RelayMobileWire::StreamError {
                                            code: "unauthorized".into(),
                                            message: "Dispositivo revogado".into(),
                                        },
                                    );
                                }
                                if let Some(key) = public_key {
                                    if let Ok(fingerprint) = relay_public_key_fingerprint(&key) {
                                        authorized_fingerprints.remove(&fingerprint);
                                        if let Err(error) = link.revoke(&fingerprint) {
                                            update_status(
                                                &running,
                                                &status,
                                                app.as_ref(),
                                                false,
                                                Some(error),
                                            );
                                            break 'connected;
                                        }
                                    }
                                }
                            }
                            RelayCommand::SendWire { to, wire } => {
                                match send_wire(&mut link, Some(&to), &wire) {
                                    Ok(()) => {}
                                    Err(SendWireError::Encode(err)) => {
                                        eprintln!("Lume mobile relay response encode error: {err}");
                                    }
                                    Err(SendWireError::Transport(error)) => {
                                        update_status(
                                            &running,
                                            &status,
                                            app.as_ref(),
                                            false,
                                            Some(error),
                                        );
                                        break 'connected;
                                    }
                                }
                            }
                        }
                    }

                    let want_active = !subscribers.is_empty()
                        || inflight_requests.load(Ordering::Relaxed) > 0;
                    if want_active != active_timeout {
                        let next_timeout = if want_active {
                            RECEIVE_TIMEOUT_ACTIVE
                        } else {
                            RECEIVE_TIMEOUT_IDLE
                        };
                        if let Err(error) = link.set_read_timeout(Some(next_timeout)) {
                            update_status(&running, &status, app.as_ref(), false, Some(error));
                            break 'connected;
                        }
                        active_timeout = want_active;
                    }

                    match link.receive() {
                        Ok(RelayEvent::Message { from, payload, .. }) => {
                            if let Err(error) = handle_incoming_frame(
                                &mut link,
                                &from,
                                &payload,
                                &state,
                                &gateway,
                                app.as_ref(),
                                &tx,
                                &inflight_requests,
                                &mut authorized_fingerprints,
                                &mut subscribers,
                                &mut reassembler,
                            ) {
                                update_status(
                                    &running,
                                    &status,
                                    app.as_ref(),
                                    false,
                                    Some(error),
                                );
                                break 'connected;
                            }
                        }
                        Ok(RelayEvent::Presence {
                            fingerprint,
                            online: false,
                            ..
                        }) => {
                            subscribers.remove(&fingerprint);
                            reassembler.remove_peer(&fingerprint);
                        }
                        Ok(RelayEvent::Malformed(detail)) => {
                            eprintln!("Lume mobile relay malformed frame: {detail}");
                        }
                        Ok(
                            RelayEvent::Idle
                            | RelayEvent::Pong
                            | RelayEvent::Presence { online: true, .. }
                            | RelayEvent::Authorized { .. }
                            | RelayEvent::Revoked { .. }
                            | RelayEvent::PairingOpen { .. },
                        ) => {}
                        Err(error) => {
                            update_status(&running, &status, app.as_ref(), false, Some(error));
                            break 'connected;
                        }
                    }

                    if !subscribers.is_empty() && last_stream_poll.elapsed() >= STREAM_POLL_INTERVAL
                    {
                        last_stream_poll = Instant::now();
                        if let Err(error) = poll_subscribers(&mut link, &state, &mut subscribers) {
                            update_status(&running, &status, app.as_ref(), false, Some(error));
                            break 'connected;
                        }
                    }

                    if last_chunk_prune.elapsed() >= CHUNK_PRUNE_INTERVAL {
                        last_chunk_prune = Instant::now();
                        reassembler.prune_expired();
                    }

                    if link.since_last_activity() >= RELAY_HEARTBEAT_TIMEOUT {
                        update_status(
                            &running,
                            &status,
                            app.as_ref(),
                            false,
                            Some("Relay heartbeat timed out".into()),
                        );
                        break 'connected;
                    }

                    if last_relay_heartbeat.elapsed() >= RELAY_HEARTBEAT_INTERVAL {
                        if let Err(error) = link.heartbeat() {
                            update_status(&running, &status, app.as_ref(), false, Some(error));
                            break 'connected;
                        }
                        last_relay_heartbeat = Instant::now();
                    }
                }
                        if connected_at.elapsed() >= RELAY_HEALTHY_SESSION_RESET {
                            backoff = Duration::from_secs(1);
                        }
                        link.close();
                    }
                }
            }
            Err(error) => {
                update_status(&running, &status, app.as_ref(), false, Some(error));
            }
        }

        let mut jitter_bytes = [0u8; 2];
        let jitter_ms = if getrandom::getrandom(&mut jitter_bytes).is_ok() {
            u64::from(u16::from_le_bytes(jitter_bytes)) % 500
        } else {
            0
        };
        let deadline = Instant::now() + backoff + Duration::from_millis(jitter_ms);
        while running.load(Ordering::Relaxed) && Instant::now() < deadline {
            if matches!(rx.try_recv(), Ok(RelayCommand::Stop)) {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
        backoff = (backoff * 2).min(Duration::from_secs(30));
    }
}

fn emit_relay_status(app: Option<&AppHandle>, status: &MobileRelayStatus) {
    if let Some(app) = app {
        let _ = app.emit(RELAY_STATUS_EVENT, status);
    }
}

fn update_status(
    running: &AtomicBool,
    status: &Arc<Mutex<MobileRelayStatus>>,
    app: Option<&AppHandle>,
    connected: bool,
    error: Option<String>,
) {
    if !running.load(Ordering::Relaxed) {
        return;
    }
    let snapshot = if let Ok(mut slot) = status.lock() {
        if slot.connected == connected && slot.error == error {
            return;
        }
        slot.connected = connected;
        slot.error = error;
        slot.clone()
    } else {
        return;
    };
    emit_relay_status(app, &snapshot);
}

#[allow(clippy::too_many_arguments)]
fn handle_incoming_frame(
    link: &mut RelayLink,
    from: &str,
    raw: &[u8],
    state: &AppState,
    gateway: &MobileGateway,
    app: Option<&AppHandle>,
    tx: &Sender<RelayCommand>,
    inflight_requests: &Arc<AtomicUsize>,
    authorized_fingerprints: &mut HashSet<String>,
    subscribers: &mut HashMap<String, StreamSubscriber>,
    reassembler: &mut ChunkReassembler,
) -> Result<(), String> {
    let is_authorized = authorized_fingerprints.contains(from);
    if !is_authorized && raw.len() > MAX_UNAUTH_FRAME_BYTES {
        return Ok(());
    }
    let Ok(wire) = serde_json::from_slice::<RelayMobileWire>(raw) else {
        return Ok(());
    };
    let wire = match wire {
        RelayMobileWire::Chunk {
            transfer_id,
            index,
            total,
            data,
        } => {
            if !is_authorized {
                return Ok(());
            }
            match reassembler.push(from, transfer_id, index, total, &data) {
                Ok(Some(joined)) => match serde_json::from_slice::<RelayMobileWire>(&joined) {
                    Ok(inner) => inner,
                    Err(_) => return Ok(()),
                },
                Ok(None) | Err(_) => return Ok(()),
            }
        }
        other => other,
    };

    match wire {
        RelayMobileWire::PairRequest {
            request_id,
            nonce,
            ciphertext,
        } => {
            let (reply, paired_fp, transport_err) = handle_pair_request(
                link, from, request_id, nonce, ciphertext, state, gateway, app,
            );
            if let Some(fp) = paired_fp {
                authorized_fingerprints.insert(fp);
            }
            if let Some(err) = transport_err {
                return Err(err);
            }
            if let Err(SendWireError::Transport(err)) = send_wire(link, Some(from), &reply) {
                return Err(err);
            }
        }
        RelayMobileWire::SecureRequest {
            request_id,
            device_id,
            nonce,
            ciphertext,
        } => {
            // Only a key the Relay was told about can ask for anything; a peer that merely holds the pairing
            // secret must not be able to use up the slots a paired phone's requests need.
            if !is_authorized {
                return Ok(());
            }
            let current = inflight_requests.fetch_add(1, Ordering::Relaxed);
            if current >= MAX_INFLIGHT_SECURE_REQUESTS {
                inflight_requests.fetch_sub(1, Ordering::Relaxed);
                let busy = RelayMobileWire::SecureResponse {
                    request_id,
                    status: 503,
                    nonce: None,
                    ciphertext: None,
                    error: Some(RelayErrorBody {
                        code: "busy".into(),
                        message: "Muitas solicitações simultâneas no Relay".into(),
                    }),
                };
                if let Err(SendWireError::Transport(err)) = send_wire(link, Some(from), &busy) {
                    return Err(err);
                }
                return Ok(());
            }
            let guard = InflightGuard(inflight_requests.clone());
            let from_owned = from.to_string();
            let state = state.clone();
            let gateway = gateway.clone();
            let app = app.cloned();
            let reply_tx = tx.clone();
            if thread::Builder::new()
                .name("lume-relay-req".into())
                .spawn(move || {
                    let _guard = guard;
                    let reply = handle_secure_request(
                        &from_owned,
                        request_id,
                        device_id,
                        nonce,
                        ciphertext,
                        &state,
                        &gateway,
                        app.as_ref(),
                    );
                    let _ = reply_tx.send(RelayCommand::SendWire {
                        to: from_owned,
                        wire: reply,
                    });
                })
                .is_err()
            {
                // guard already dropped above if spawn returned Err
            }
        }
        RelayMobileWire::StreamAuth {
            device_id,
            nonce,
            ciphertext,
        } => {
            if !is_authorized {
                return Ok(());
            }
            handle_stream_auth(
                link,
                from,
                device_id,
                nonce,
                ciphertext,
                state,
                gateway,
                subscribers,
            )?;
        }
        RelayMobileWire::StreamClose { stream_nonce } => {
            // The phone's background connection may say goodbye after the app opened a new one with the same key: only
            // the stream it names ends here. When the last connection goes, the Relay says that the phone is offline.
            if stream_nonce.is_some_and(|nonce| subscribers.get(from).is_some_and(|sub| sub.stream_nonce == nonce)) {
                subscribers.remove(from);
            }
        }
        _ => {}
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn handle_pair_request(
    link: &mut RelayLink,
    from: &str,
    request_id: String,
    nonce: String,
    ciphertext: String,
    state: &AppState,
    gateway: &MobileGateway,
    app: Option<&AppHandle>,
) -> (RelayMobileWire, Option<String>, Option<String>) {
    let fail = |status: u16, code: &str, message: String| {
        (
            RelayMobileWire::PairResponse {
                request_id: request_id.clone(),
                status,
                nonce: None,
                ciphertext: None,
                error: Some(RelayErrorBody {
                    code: code.into(),
                    message,
                }),
            },
            None,
            None,
        )
    };
    let key = match gateway.active_pairing_key() {
        Ok(key) => key,
        Err(message) => return fail(401, "pairing_failed", message),
    };
    let pairing = match decrypt_json::<SecurePairPayload>(
        &key,
        &EncryptedEnvelope { nonce, ciphertext },
        b"lume-pair-request-v1",
    ) {
        Ok(pairing) if timestamp_is_recent(pairing.timestamp) => pairing,
        Ok(_) => {
            return fail(
                401,
                "pairing_expired",
                "Solicitação de pareamento expirada".into(),
            )
        }
        Err(_) => {
            let _ = gateway.record_failed_encrypted_pairing(&key);
            return fail(
                401,
                "pairing_failed",
                "O QR Code não corresponde ao pareamento ativo".into(),
            );
        }
    };
    let Some(relay_public_key) = pairing
        .relay_public_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return fail(
            400,
            "missing_relay_key",
            "Chave pública do Relay ausente no pareamento".into(),
        );
    };
    let raw_key = match decode_public_key(relay_public_key) {
        Ok(raw_key) => raw_key,
        Err(message) => return fail(400, "invalid_relay_key", message),
    };
    let fingerprint = match relay_public_key_fingerprint(relay_public_key) {
        Ok(fp) => fp,
        Err(message) => return fail(400, "invalid_relay_key", message),
    };
    if fingerprint != from {
        return fail(
            401,
            "relay_key_mismatch",
            "A chave pública do dispositivo não corresponde ao remetente do Relay".into(),
        );
    }

    let credentials = match gateway.complete_pairing_with_key(state, &key, &pairing.device_name) {
        Ok(credentials) => credentials,
        Err(message) => return fail(401, "pairing_failed", message),
    };
    if let Err(message) = state.set_mobile_device_relay_key(&credentials.device.id, relay_public_key)
    {
        return fail(500, "relay_key_save_failed", message);
    }
    if let Err(error) = link.authorize(&raw_key) {
        emit_paired_device(app, &credentials.device);
        return (
            RelayMobileWire::PairResponse {
                request_id,
                status: 503,
                nonce: None,
                ciphertext: None,
                error: Some(RelayErrorBody {
                    code: "relay_authorize_failed".into(),
                    message: error.clone(),
                }),
            },
            Some(fingerprint),
            Some(error),
        );
    }
    emit_paired_device(app, &credentials.device);

    match encrypt_json(&key, &credentials, b"lume-pair-response-v1") {
        Ok(envelope) => (
            RelayMobileWire::PairResponse {
                request_id,
                status: 201,
                nonce: Some(envelope.nonce),
                ciphertext: Some(envelope.ciphertext),
                error: None,
            },
            Some(fingerprint),
            None,
        ),
        Err(message) => fail(500, "encryption_failed", message),
    }
}

fn verify_peer_for_device(state: &AppState, device_id: &str, from: &str) -> Result<(), String> {
    let Some(stored_key) = state.mobile_device_relay_key(device_id)? else {
        return Err("Dispositivo não autorizado para o Relay".into());
    };
    let expected = relay_public_key_fingerprint(&stored_key)?;
    if expected != from {
        return Err("Identidade do Relay não corresponde ao dispositivo pareado".into());
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn handle_secure_request(
    from: &str,
    request_id: String,
    device_id: String,
    nonce: String,
    ciphertext: String,
    state: &AppState,
    gateway: &MobileGateway,
    app: Option<&AppHandle>,
) -> RelayMobileWire {
    let fail = |status: u16, code: &str, message: String| RelayMobileWire::SecureResponse {
        request_id: request_id.clone(),
        status,
        nonce: None,
        ciphertext: None,
        error: Some(RelayErrorBody {
            code: code.into(),
            message,
        }),
    };
    let (device, key) = match gateway.authenticate_encrypted(state, &device_id) {
        Ok(Some(value)) => value,
        Ok(None) => return fail(401, "invalid_device", "Dispositivo não pareado".into()),
        Err(message) => return fail(500, "authentication_failed", message),
    };
    if let Err(message) = verify_peer_for_device(state, &device.id, from) {
        return fail(401, "relay_unauthorized", message);
    }
    let payload = match decrypt_json::<SecureRequestPayload>(
        &key,
        &EncryptedEnvelope { nonce, ciphertext },
        b"lume-secure-request-v1",
    ) {
        Ok(payload) => payload,
        Err(_) => return fail(401, "invalid_envelope", "Solicitação inválida".into()),
    };
    match execute_authenticated_secure_payload(device, &key, payload, state, gateway, app) {
        Ok(envelope) => RelayMobileWire::SecureResponse {
            request_id,
            status: 200,
            nonce: Some(envelope.nonce),
            ciphertext: Some(envelope.ciphertext),
            error: None,
        },
        Err((status, code, message)) => fail(status, code, message),
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_stream_auth(
    link: &mut RelayLink,
    from: &str,
    device_id: String,
    nonce: String,
    ciphertext: String,
    state: &AppState,
    gateway: &MobileGateway,
    subscribers: &mut HashMap<String, StreamSubscriber>,
) -> Result<(), String> {
    let send_err = |link: &mut RelayLink, code: &str, message: &str| -> Result<(), String> {
        match send_wire(
            link,
            Some(from),
            &RelayMobileWire::StreamError {
                code: code.into(),
                message: message.into(),
            },
        ) {
            Ok(()) | Err(SendWireError::Encode(_)) => Ok(()),
            Err(SendWireError::Transport(err)) => Err(err),
        }
    };
    let (device, key) = match gateway.authenticate_encrypted(state, &device_id) {
        Ok(Some(value)) => value,
        Ok(None) => return send_err(link, "unauthorized", "Dispositivo não pareado"),
        Err(message) => return send_err(link, "authentication_failed", &message),
    };
    if !device.scopes.contains(&MobileScope::Monitor) {
        return send_err(link, "scope_required", "Monitoramento não autorizado");
    }
    if let Err(message) = verify_peer_for_device(state, &device.id, from) {
        return send_err(link, "relay_unauthorized", &message);
    }
    let payload = match decrypt_json::<SecureStreamAuthPayload>(
        &key,
        &EncryptedEnvelope { nonce, ciphertext },
        b"lume-stream-auth-v1",
    ) {
        Ok(payload) => payload,
        Err(_) => return send_err(link, "invalid_auth", "Autenticação do canal inválida"),
    };
    if !timestamp_is_recent(payload.timestamp)
        || payload.stream_nonce.len() < 16
        || payload.stream_nonce.len() > 128
    {
        return send_err(link, "expired_auth", "Autenticação do canal expirada");
    }
    match gateway.accept_request_nonce(&device_id, &payload.request_nonce, payload.timestamp) {
        Ok(true) => {}
        Ok(false) => {
            return send_err(
                link,
                "replayed_auth",
                "Autenticação do canal expirada ou repetida",
            );
        }
        Err(message) => return send_err(link, "authentication_failed", &message),
    }

    let event_sequence = protocol::latest_event_sequence();
    let mut subscriber = StreamSubscriber {
        device_id,
        key,
        stream_nonce: payload.stream_nonce,
        message_sequence: 0,
        event_sequence,
        last_push_at: Instant::now()
            .checked_sub(RELAY_STREAM_COALESCE_INTERVAL)
            .unwrap_or_else(Instant::now),
        feed: PhoneFeed::new(payload.patches),
    };
    match send_stream_message(link, from, &mut subscriber, &HubStreamMessage::hello()) {
        Ok(()) => {}
        Err(SendWireError::Encode(_)) => return Ok(()),
        Err(SendWireError::Transport(err)) => return Err(err),
    }
    let snapshot = match mobile_snapshot(state) {
        Ok(snapshot) => snapshot,
        Err(message) => {
            if let Err(SendWireError::Transport(err)) = send_stream_message(
                link,
                from,
                &mut subscriber,
                &HubStreamMessage::Error {
                    code: "snapshot_failed".into(),
                    message,
                    retryable: true,
                },
            ) {
                return Err(err);
            }
            return Ok(());
        }
    };
    if let Err(error) = subscriber
        .feed
        .start(&snapshot, subscriber.message_sequence + 1)
    {
        eprintln!("Lume mobile relay initial snapshot error for {from}: {error}");
        return Ok(());
    }
    match send_stream_message(
        link,
        from,
        &mut subscriber,
        &HubStreamMessage::Snapshot {
            sequence: event_sequence,
            snapshot,
        },
    ) {
        Ok(()) => {
            subscribers.insert(from.to_string(), subscriber);
            Ok(())
        }
        Err(SendWireError::Encode(err)) => {
            eprintln!("Lume mobile relay initial snapshot encode error for {from}: {err}");
            Ok(())
        }
        Err(SendWireError::Transport(err)) => Err(err),
    }
}

fn send_stream_message(
    link: &mut RelayLink,
    peer: &str,
    subscriber: &mut StreamSubscriber,
    message: &HubStreamMessage,
) -> Result<(), SendWireError> {
    let sequence = subscriber.message_sequence.saturating_add(1);
    let aad = format!("lume-stream-message-v1:{}:{sequence}", subscriber.stream_nonce);
    let encrypted = encrypt_json(&subscriber.key, message, aad.as_bytes())
        .map_err(SendWireError::Encode)?;
    send_wire(
        link,
        Some(peer),
        &RelayMobileWire::StreamMessage {
            sequence,
            nonce: encrypted.nonce,
            ciphertext: encrypted.ciphertext,
        },
    )?;
    subscriber.message_sequence = sequence;
    Ok(())
}

fn poll_subscribers(
    link: &mut RelayLink,
    state: &AppState,
    subscribers: &mut HashMap<String, StreamSubscriber>,
) -> Result<(), String> {
    // The Relay closes a connection that sends too much. What waits here goes together in the next update.
    if link.room_left() < RELAY_RESERVE {
        return Ok(());
    }
    let peers: Vec<String> = subscribers.keys().cloned().collect();
    let mut shared_snapshot = None;

    for peer in peers {
        let Some(sub) = subscribers.get_mut(&peer) else {
            continue;
        };
        if sub.last_push_at.elapsed() < RELAY_STREAM_COALESCE_INTERVAL {
            continue;
        }
        let events = protocol::events_since(sub.event_sequence);
        if !events.is_empty() {
            let snapshot = match &shared_snapshot {
                Some(snapshot) => Ok(snapshot),
                None => match mobile_snapshot(state) {
                    Ok(snapshot) => {
                        shared_snapshot = Some(snapshot);
                        Ok(shared_snapshot.as_ref().expect("snapshot"))
                    }
                    Err(error) => Err(error),
                },
            };
            let latest = events
                .last()
                .map(|event| event.sequence)
                .unwrap_or(sub.event_sequence);
            let update = snapshot
                .and_then(|snapshot| sub.feed.update(events, snapshot, sub.message_sequence + 1));
            match update {
                Ok(None) => {
                    sub.event_sequence = latest;
                    sub.last_push_at = Instant::now();
                }
                Ok(Some((message, view))) => {
                    match send_stream_message(link, &peer, sub, &message) {
                        Ok(()) => {
                            sub.feed.sent(view);
                            sub.event_sequence = latest;
                            sub.last_push_at = Instant::now();
                        }
                        Err(SendWireError::Encode(err)) => {
                            eprintln!("Lume mobile relay update encode error for {peer}: {err}");
                            sub.event_sequence = latest;
                            sub.last_push_at = Instant::now();
                        }
                        Err(SendWireError::Transport(err)) => return Err(err),
                    }
                }
                Err(message) => {
                    match send_stream_message(
                        link,
                        &peer,
                        sub,
                        &HubStreamMessage::Error {
                            code: "snapshot_failed".into(),
                            message,
                            retryable: true,
                        },
                    ) {
                        Ok(()) => {
                            sub.last_push_at = Instant::now();
                        }
                        Err(SendWireError::Encode(err)) => {
                            eprintln!("Lume mobile relay error encode failure for {peer}: {err}");
                        }
                        Err(SendWireError::Transport(err)) => return Err(err),
                    }
                }
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::HashSet,
        net::TcpListener,
        time::{SystemTime, UNIX_EPOCH},
    };
    use sha2::{Digest, Sha256};
    use tungstenite::{accept, Message as WsMessage};

    use crate::{
        mobile_gateway::relay_pairing_secret,
        mobile_server::SecureResponsePayload,
        relay_e2e::Signer,
        relay_link::pairing_hash,
    };

    fn temp_dir(label: &str) -> PathBuf {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time")
            .as_nanos();
        std::env::temp_dir().join(format!(
            "lume-mobile-relay-test-{label}-{}-{suffix}",
            std::process::id()
        ))
    }

    #[test]
    fn chunk_encoding_and_reassembly_handles_large_payloads() {
        let big = "x".repeat(RELAY_CHUNK_BYTES * 2 + 1234);
        let original = RelayMobileWire::StreamError {
            code: "large".into(),
            message: big.clone(),
        };
        let frames = encode_wire_frames(&original).expect("frames");
        assert_eq!(frames.len(), 3);
        let mut reassembler = ChunkReassembler::default();
        let mut assembled = None;
        for frame in frames {
            let wire: RelayMobileWire = serde_json::from_slice(&frame).expect("chunk wire");
            match wire {
                RelayMobileWire::Chunk {
                    transfer_id,
                    index,
                    total,
                    data,
                } => {
                    assembled = reassembler
                        .push("peer-a", transfer_id, index, total, &data)
                        .expect("push");
                }
                _ => panic!("expected chunk"),
            }
        }
        let joined = assembled.expect("joined bytes");
        let decoded: RelayMobileWire = serde_json::from_slice(&joined).expect("decoded");
        match decoded {
            RelayMobileWire::StreamError { code, message } => {
                assert_eq!(code, "large");
                assert_eq!(message, big);
            }
            _ => panic!("unexpected variant"),
        }
    }

    #[test]
    fn chunk_reassembler_enforces_concurrent_transfer_limits() {
        let mut reassembler = ChunkReassembler::default();
        for idx in 0..MAX_PENDING_TRANSFERS_PER_PEER {
            let res = reassembler.push("peer-a", format!("t{idx}"), 0, 2, "YQ");
            assert!(res.expect("within cap").is_none());
        }
        let overflow = reassembler.push("peer-a", "overflow".into(), 0, 2, "YQ");
        assert!(overflow.is_err());
        reassembler.remove_peer("peer-a");
        assert_eq!(reassembler.total_bytes, 0);
    }

    struct MockRelay {
        url: String,
        stop: Arc<AtomicBool>,
        handle: Option<JoinHandle<()>>,
    }

    impl MockRelay {
        fn start() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock relay");
            listener.set_nonblocking(true).expect("nonblocking");
            let addr = listener.local_addr().expect("addr");
            let stop = Arc::new(AtomicBool::new(false));
            let stop_flag = stop.clone();

            let handle = thread::spawn(move || {
                struct PeerConn {
                    fp: String,
                    role: String,
                    socket: tungstenite::WebSocket<std::net::TcpStream>,
                }
                let mut peers: Vec<PeerConn> = Vec::new();
                let mut authorized: HashSet<String> = HashSet::new();
                let mut pairing_secret_hash: Option<String> = None;

                while !stop_flag.load(Ordering::Relaxed) {
                    if let Ok((stream, _)) = listener.accept() {
                        stream.set_nonblocking(false).expect("blocking handshake");
                        if let Ok(mut ws) = accept(stream) {
                            let nonce = "test-nonce-1234";
                            let _ = ws.send(WsMessage::Text(
                                serde_json::json!({"t":"challenge","v":1,"room":"room","nonce":nonce})
                                    .to_string()
                                    .into(),
                            ));
                            if let Ok(WsMessage::Text(text)) = ws.read() {
                                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                                    let pk = v["publicKey"].as_str().unwrap_or_default();
                                    let role = v["role"].as_str().unwrap_or("client").to_string();
                                    let fp = relay_public_key_fingerprint(pk).unwrap_or_default();
                                    let pairing = v["pairing"].as_str().map(pairing_hash);
                                    let ok = role == "node"
                                        || authorized.contains(&fp)
                                        || (pairing.is_some()
                                            && pairing == pairing_secret_hash);
                                    if ok {
                                        let node_online =
                                            peers.iter().any(|peer| peer.role == "node");
                                        let _ = ws.send(WsMessage::Text(
                                            serde_json::json!({
                                                "t":"ready",
                                                "role":role,
                                                "fingerprint":fp,
                                                "nodeOnline":node_online,
                                            })
                                            .to_string()
                                            .into(),
                                        ));
                                        let _ = ws.get_mut().set_nonblocking(true);
                                        peers.push(PeerConn {
                                            fp,
                                            role,
                                            socket: ws,
                                        });
                                    } else {
                                        let _ = ws.send(WsMessage::Text(
                                            serde_json::json!({"t":"error","code":"unauthorized"})
                                                .to_string()
                                                .into(),
                                        ));
                                        let _ = ws.close(None);
                                    }
                                }
                            }
                        }
                    }

                    let mut forwards: Vec<(String, Option<String>, String, String)> = Vec::new();
                    let mut dead = Vec::new();
                    for (idx, peer) in peers.iter_mut().enumerate() {
                        match peer.socket.read() {
                            Ok(WsMessage::Text(text)) if text.as_str() == "ping" => {
                                let _ = peer.socket.send(WsMessage::Text("pong".into()));
                            }
                            Ok(WsMessage::Text(text)) => {
                                if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
                                    match v["t"].as_str().unwrap_or_default() {
                                        "open-pairing" => {
                                            pairing_secret_hash =
                                                v["hash"].as_str().map(str::to_string);
                                        }
                                        "authorize" => {
                                            if let Some(pk) = v["publicKey"].as_str() {
                                                if let Ok(fp) = relay_public_key_fingerprint(pk) {
                                                    authorized.insert(fp);
                                                }
                                            }
                                        }
                                        "revoke" => {
                                            if let Some(fp) = v["fingerprint"].as_str() {
                                                authorized.remove(fp);
                                            }
                                        }
                                        "msg" => {
                                            let to = v["to"].as_str().map(str::to_string);
                                            let id = v["id"].as_str().unwrap_or_default().to_string();
                                            let c = v["c"].as_str().unwrap_or_default().to_string();
                                            forwards.push((peer.fp.clone(), to, id, c));
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            Ok(WsMessage::Close(_)) => dead.push(idx),
                            Ok(_) => {}
                            Err(tungstenite::Error::Io(e))
                                if matches!(
                                    e.kind(),
                                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                                ) => {}
                            Err(_) => dead.push(idx),
                        }
                    }
                    for idx in dead.into_iter().rev() {
                        peers.remove(idx);
                    }
                    for (from, to, id, c) in forwards {
                        for peer in peers.iter_mut() {
                            let matches = match &to {
                                Some(target) => peer.fp == *target,
                                None => peer.role == "node",
                            };
                            if matches {
                                let _ = peer.socket.send(WsMessage::Text(
                                    serde_json::json!({
                                        "t":"msg",
                                        "id":id,
                                        "from":from,
                                        "c":c,
                                        "replayed":false,
                                    })
                                    .to_string()
                                    .into(),
                                ));
                            }
                        }
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            });

            Self {
                url: format!("http://{addr}"),
                stop,
                handle: Some(handle),
            }
        }
    }

    impl Drop for MockRelay {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    fn wait_for_wire(link: &mut RelayLink, timeout: Duration) -> RelayMobileWire {
        link.set_read_timeout(Some(Duration::from_millis(25)))
            .expect("read timeout");
        let mut reassembler = ChunkReassembler::default();
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if let Ok(RelayEvent::Message { from, payload, .. }) = link.receive() {
                let wire: RelayMobileWire = serde_json::from_slice(&payload).expect("wire");
                match wire {
                    RelayMobileWire::Chunk {
                        transfer_id,
                        index,
                        total,
                        data,
                    } => {
                        if let Some(joined) = reassembler
                            .push(&from, transfer_id, index, total, &data)
                            .expect("chunk")
                        {
                            return serde_json::from_slice(&joined).expect("joined wire");
                        }
                    }
                    other => return other,
                }
            }
        }
        panic!("timed out waiting for relay message");
    }

    #[test]
    fn mobile_relay_pairs_serves_secure_requests_and_streams_over_mock_relay() {
        let relay = MockRelay::start();
        let data_dir = temp_dir("e2e");
        let phone_dir = temp_dir("phone");

        let state = AppState::new(Path::new(":memory:")).expect("state");
        let gateway = MobileGateway::default();
        gateway.set_desktop_id("desktop-relay-test".into());
        let controller = MobileRelayController::new(state.clone(), gateway.clone(), None, &data_dir)
            .with_relay_url(relay.url.clone());

        let initial = controller.enable().expect("enable relay");
        assert!(initial.enabled);
        let room = initial.room.expect("room");

        let deadline = Instant::now() + Duration::from_secs(3);
        while !controller.status().connected && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
        assert!(controller.status().connected, "relay controller connected");

        let offer = gateway.begin_pairing().expect("offer");
        assert!(offer.payload.contains("relay="));
        assert!(offer.payload.contains(&format!("room={room}")));
        controller.notify_pairing_opened();
        thread::sleep(Duration::from_millis(180));

        let phone_id = NodeIdentity::load_or_create(&phone_dir).expect("phone identity");
        let phone_pubkey = URL_SAFE_NO_PAD.encode(phone_id.public_key());
        let pairing_secret = relay_pairing_secret(&offer.code);
        let mut phone_link = RelayLink::connect(
            &relay.url,
            &room,
            &phone_id,
            Role::Client,
            Some(&pairing_secret),
        )
        .expect("phone connects to relay with pairing secret");

        let pairing_key: [u8; 32] = Sha256::digest(offer.code.as_bytes()).into();
        let pair_env = encrypt_json(
            &pairing_key,
            &serde_json::json!({
                "deviceName": "Pixel 9",
                "timestamp": crate::state::now_millis(),
                "relayPublicKey": phone_pubkey,
            }),
            b"lume-pair-request-v1",
        )
        .expect("encrypt pair");
        send_wire(
            &mut phone_link,
            None,
            &RelayMobileWire::PairRequest {
                request_id: "pair-1".into(),
                nonce: pair_env.nonce,
                ciphertext: pair_env.ciphertext,
            },
        )
        .expect("send pair request");

        let pair_reply = wait_for_wire(&mut phone_link, Duration::from_secs(3));
        let (device_id, token) = match pair_reply {
            RelayMobileWire::PairResponse {
                request_id,
                status,
                nonce: Some(nonce),
                ciphertext: Some(ciphertext),
                ..
            } => {
                assert_eq!(request_id, "pair-1");
                assert_eq!(status, 201);
                let creds: serde_json::Value = decrypt_json(
                    &pairing_key,
                    &EncryptedEnvelope { nonce, ciphertext },
                    b"lume-pair-response-v1",
                )
                .expect("decrypt credentials");
                assert_eq!(creds["relay"]["room"], room);
                (
                    creds["device"]["id"].as_str().expect("device id").to_string(),
                    creds["token"].as_str().expect("token").to_string(),
                )
            }
            _ => panic!("expected PairResponse"),
        };

        // Encrypted GET /api/v1/me over Relay
        let transport_key: [u8; 32] = Sha256::digest(token.as_bytes()).into();
        let req_nonce = URL_SAFE_NO_PAD.encode([9_u8; 16]);
        let req_env = encrypt_json(
            &transport_key,
            &serde_json::json!({
                "method": "GET",
                "path": "/api/v1/me",
                "body": null,
                "timestamp": crate::state::now_millis(),
                "requestNonce": req_nonce,
            }),
            b"lume-secure-request-v1",
        )
        .expect("encrypt me");
        send_wire(
            &mut phone_link,
            None,
            &RelayMobileWire::SecureRequest {
                request_id: "req-me".into(),
                device_id: device_id.clone(),
                nonce: req_env.nonce,
                ciphertext: req_env.ciphertext,
            },
        )
        .expect("send secure request");

        match wait_for_wire(&mut phone_link, Duration::from_secs(3)) {
            RelayMobileWire::SecureResponse {
                request_id,
                status,
                nonce: Some(nonce),
                ciphertext: Some(ciphertext),
                ..
            } => {
                assert_eq!(request_id, "req-me");
                assert_eq!(status, 200);
                let decoded: SecureResponsePayload = decrypt_json(
                    &transport_key,
                    &EncryptedEnvelope { nonce, ciphertext },
                    format!("lume-secure-response-v1:{req_nonce}").as_bytes(),
                )
                .expect("decrypt me response");
                assert_eq!(decoded.status, 200);
                assert_eq!(decoded.body["name"], "Pixel 9");
            }
            _ => panic!("expected SecureResponse"),
        }

        let step = |id: &str, kind: &str, title: &str| {
            let event = serde_json::from_value(serde_json::json!({
                "event": "activity",
                "sessionId": "claude:relay-test",
                "agent": "claude_code",
                "project": "lume",
                "activity": { "id": id, "kind": kind, "title": title, "status": "completed", "createdAt": crate::state::now_millis() },
            }))
            .expect("hook event");
            state.ingest(event).expect("ingest");
            protocol::record_test_sessions_changed();
        };
        step("read-1", "read", "AGENTS.md");

        // Realtime stream auth + hello + snapshot over Relay
        let stream_nonce = URL_SAFE_NO_PAD.encode([5_u8; 18]);
        let auth_env = encrypt_json(
            &transport_key,
            &serde_json::json!({
                "timestamp": crate::state::now_millis(),
                "requestNonce": URL_SAFE_NO_PAD.encode([6_u8; 16]),
                "streamNonce": stream_nonce,
                "patches": true,
            }),
            b"lume-stream-auth-v1",
        )
        .expect("encrypt stream auth");
        send_wire(
            &mut phone_link,
            None,
            &RelayMobileWire::StreamAuth {
                device_id: device_id.clone(),
                nonce: auth_env.nonce,
                ciphertext: auth_env.ciphertext,
            },
        )
        .expect("send stream auth");

        for (expected_seq, expected_type) in [(1_u64, "hello"), (2_u64, "snapshot")] {
            match wait_for_wire(&mut phone_link, Duration::from_secs(3)) {
                RelayMobileWire::StreamMessage {
                    sequence,
                    nonce,
                    ciphertext,
                } => {
                    assert_eq!(sequence, expected_seq);
                    let msg: serde_json::Value = decrypt_json(
                        &transport_key,
                        &EncryptedEnvelope { nonce, ciphertext },
                        format!("lume-stream-message-v1:{stream_nonce}:{sequence}").as_bytes(),
                    )
                    .expect("decrypt stream message");
                    assert_eq!(msg["type"], expected_type);
                }
                _ => panic!("expected StreamMessage"),
            }
        }

        // A message between two tools reaches the phone at once, and on its own: not the whole snapshot again.
        let mut base = 2;
        for (id, kind, title) in [("say-1", "message", "Achei o arquivo."), ("run-1", "command", "ls"), ("run-2", "command", "pwd")] {
            if id == "run-2" {
                // The connection the phone had in the background says goodbye after the app opened this one.
                for goodbye in [r#"{"kind":"stream_close"}"#, r#"{"kind":"stream_close","streamNonce":"the-one-before"}"#] {
                    phone_link.send(None, &next_message_id(), goodbye.as_bytes()).expect("send goodbye");
                }
                thread::sleep(Duration::from_millis(400));
            }
            step(id, kind, title);
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                assert!(Instant::now() < deadline, "{id} reaches the phone");
                let RelayMobileWire::StreamMessage { sequence, nonce, ciphertext } =
                    wait_for_wire(&mut phone_link, Duration::from_secs(3))
                else {
                    panic!("expected StreamMessage");
                };
                let msg: serde_json::Value = decrypt_json(
                    &transport_key,
                    &EncryptedEnvelope { nonce, ciphertext },
                    format!("lume-stream-message-v1:{stream_nonce}:{sequence}").as_bytes(),
                )
                .expect("decrypt stream message");
                assert_eq!(msg["type"], "patch");
                assert_eq!(msg["patch"]["base"], base);
                base = sequence;
                let items = msg["patch"]["sessions"][0]["lists"]["activities"]["items"].as_array();
                if let Some(items) = items {
                    assert_eq!(items.iter().map(|item| &item["id"]).collect::<Vec<_>>(), [id]);
                    break;
                }
            }
        }

        // Revocation disconnects the stream
        let stored_key = state.mobile_device_relay_key(&device_id).expect("stored key");
        gateway.revoke(&state, &device_id).expect("revoke");
        controller.revoke_device(&device_id, stored_key);
        // Events other tests publish reach the stream too, so updates may come first.
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match wait_for_wire(&mut phone_link, Duration::from_secs(3)) {
                RelayMobileWire::StreamError { code, .. } => {
                    assert_eq!(code, "unauthorized");
                    break;
                }
                RelayMobileWire::StreamMessage { .. } if Instant::now() < deadline => continue,
                _ => panic!("expected StreamError after revoke"),
            }
        }

        phone_link.close();
        controller.disable();
        let _ = std::fs::remove_dir_all(data_dir);
        let _ = std::fs::remove_dir_all(phone_dir);
    }
}
