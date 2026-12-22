use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use tauri::{AppHandle, Url};

use crate::{
    codex_bridge::{
        CodexModelOption, CodexReasoningEffortOption, CodexThreadModelSettings, SessionModeOption,
        SessionModeSettings,
    },
    domain::{
        AccessMode, AgentKind, HookEvent, HookEventKind, PermissionAction, PermissionProfile,
        PermissionRequest, SessionActivity, SessionControlOrigin, SessionSource,
    },
    event_server,
    state::{now_millis, AppState},
};

const MAX_ACP_LINE: usize = 8 * 1024 * 1024;
const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const TURN_TIMEOUT: Duration = Duration::from_secs(60 * 60);
const UNAVAILABLE_RETRY: Duration = Duration::from_secs(10 * 60);
/// Set on every ACP agent Lume starts, so hooks running inside it know Lume already follows it.
pub const MANAGED_ACP_ENV: &str = "LUME_MANAGED_ACP";
type Pending = Arc<Mutex<HashMap<u64, mpsc::Sender<Result<Value, String>>>>>;
type InboundPermissions = Arc<Mutex<HashMap<String, Vec<(Value, Arc<AtomicBool>)>>>>;
type PromptQueues = Arc<Mutex<HashMap<String, PromptQueue>>>;

/// A message sent while the agent was busy, waiting for the running turn to end.
struct QueuedPrompt {
    activity_id: String,
    cwd: String,
    prompt: String,
    files: Vec<PromptFile>,
}

#[derive(Default)]
struct PromptQueue {
    prompts: VecDeque<QueuedPrompt>,
    /// A cancel or a failure holds the queue until you send the next message yourself.
    paused: bool,
    /// The running turn was stopped so the next queued message takes its place.
    steer: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TurnEnd {
    Completed,
    /// The agent asked a question; the next message you send is the answer.
    Question,
    Cancelled,
    Failed,
}

/// The queued message that follows a turn that ended this way, if any.
fn next_after_turn(
    queues: &mut HashMap<String, PromptQueue>,
    session_id: &str,
    end: TurnEnd,
) -> Option<QueuedPrompt> {
    let queue = queues.get_mut(session_id)?;
    if std::mem::take(&mut queue.steer) {
        queue.paused = false;
        return queue.prompts.pop_front();
    }
    match end {
        TurnEnd::Completed if !queue.paused => queue.prompts.pop_front(),
        TurnEnd::Completed | TurnEnd::Question => None,
        TurnEnd::Cancelled | TurnEnd::Failed => {
            queue.paused = true;
            None
        }
    }
}
type SessionConfigs = Arc<Mutex<HashMap<String, Value>>>;
type LoadingSessions = Arc<Mutex<HashMap<String, LoadReplay>>>;
type SessionLocks = Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>;

enum LoadReplay {
    /// Conversation history is already stored in Lume; drop replayed notifications.
    Suppress,
    /// Importing a session not yet stored in Lume; buffer replay until `session/load` completes
    /// so all historical activities publish once atomically on `SessionStarted`.
    Buffer(ReplayBuffer),
}

#[derive(Default)]
struct ReplayBuffer {
    activities: Vec<SessionActivity>,
    session_name: Option<String>,
    turn_sequence: u64,
    last_update_kind: Option<String>,
}

impl ReplayBuffer {
    fn push(&mut self, mut activity: SessionActivity) {
        if let Some(existing) = self
            .activities
            .iter_mut()
            .find(|existing| existing.id == activity.id)
        {
            if activity.append_detail {
                if let Some(delta) = activity.detail.take() {
                    let detail = existing.detail.get_or_insert_with(String::new);
                    detail.push_str(&delta);
                    *detail = detail.chars().take(32 * 1024).collect();
                }
                existing.status = activity.status;
                for file in activity.files {
                    if !existing.files.contains(&file) {
                        existing.files.push(file);
                    }
                }
                return;
            }
            *existing = activity;
            return;
        }
        self.activities.push(activity);
    }

    fn finalize(
        mut self,
        load_started_at: i64,
    ) -> (Vec<SessionActivity>, Option<String>, Option<String>, u64) {
        let count = self.activities.len() as i64;
        // Historical timestamps end strictly before `session/load` began so the UI
        // never treats replayed messages as freshly streamed live output.
        let base_ts = load_started_at.saturating_sub(1_000 + count);
        for (index, activity) in self.activities.iter_mut().enumerate() {
            if activity.status == "running" {
                activity.status = "completed".into();
            }
            activity.append_detail = false;
            activity.created_at = base_ts.saturating_add(index as i64);
        }
        let last_response = self
            .activities
            .iter()
            .rev()
            .find(|activity| activity.kind == "message")
            .and_then(|activity| activity.detail.clone());
        (
            self.activities,
            last_response,
            self.session_name,
            self.turn_sequence,
        )
    }
}

struct LoadReplayGuard {
    loading_sessions: LoadingSessions,
    session_id: Option<String>,
}

impl LoadReplayGuard {
    fn new(loading_sessions: LoadingSessions, session_id: String, mode: LoadReplay) -> Self {
        if let Ok(mut map) = loading_sessions.lock() {
            map.insert(session_id.clone(), mode);
        }
        Self {
            loading_sessions,
            session_id: Some(session_id),
        }
    }

    fn take(&mut self) -> Option<LoadReplay> {
        let id = self.session_id.take()?;
        self.loading_sessions.lock().ok()?.remove(&id)
    }
}

impl Drop for LoadReplayGuard {
    fn drop(&mut self) {
        if let Some(id) = self.session_id.take() {
            if let Ok(mut map) = self.loading_sessions.lock() {
                map.remove(&id);
            }
        }
    }
}

pub struct PromptFile {
    pub path: String,
    pub mime_type: String,
    pub is_image: bool,
}

struct Process {
    child: Child,
    writer: Arc<Mutex<ChildStdin>>,
    pending: Pending,
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
struct Runtime {
    process: Option<Process>,
    initialized: bool,
    can_resume: bool,
    can_load: bool,
    can_list: bool,
    can_images: bool,
    loaded: HashSet<String>,
    active: HashSet<String>,
    cancelled: HashSet<String>,
}

/// An agent Lume drives through the Agent Client Protocol over stdio.
pub struct AcpAgent {
    pub label: &'static str,
    executable: &'static str,
    args: &'static [&'static str],
    /// Environment variable that carries a random loopback password, when the agent opens one.
    loopback_secret_env: Option<&'static str>,
    /// Activity IDs start with `<prefix>-`.
    prefix: &'static str,
    /// Lume session IDs are `<session_scheme>:<native ID>`.
    session_scheme: &'static str,
    /// Set on the agent process, for hooks that run inside it.
    extra_env: &'static [(&'static str, &'static str)],
    pub agent: fn() -> AgentKind,
    pub integration: fn() -> crate::integrations::IntegrationKind,
}

pub const OPENCODE: AcpAgent = AcpAgent {
    label: "OpenCode",
    executable: "opencode",
    args: &["acp", "--hostname", "127.0.0.1", "--port", "0"],
    loopback_secret_env: Some("OPENCODE_SERVER_PASSWORD"),
    prefix: "opencode",
    session_scheme: "opencode-acp",
    extra_env: &[],
    agent: || AgentKind::OpenCode,
    integration: || crate::integrations::IntegrationKind::OpenCode,
};

pub const GROK: AcpAgent = AcpAgent {
    label: "Grok",
    executable: "grok",
    // Without --always-approve, Grok asks for each tool through session/request_permission.
    args: &["agent", "stdio"],
    loopback_secret_env: None,
    prefix: "grok",
    session_scheme: "grok-acp",
    extra_env: &[],
    agent: || AgentKind::Grok,
    integration: || crate::integrations::IntegrationKind::Grok,
};

/// `agy acp`. Its sessions keep the IDs of the stream sessions they replace, and its hooks are
/// told they run inside a Lume-driven conversation, as they were for the stream.
pub const ANTIGRAVITY: AcpAgent = AcpAgent {
    label: "Antigravity",
    executable: "agy",
    args: &["acp"],
    loopback_secret_env: None,
    prefix: "agy",
    session_scheme: "antigravity-stream",
    extra_env: &[
        ("LUME_ANTIGRAVITY_STREAM", "1"),
        ("LUME_MANAGED_SESSION", "1"),
    ],
    agent: || AgentKind::Antigravity,
    integration: || crate::integrations::IntegrationKind::Antigravity,
};

impl AcpAgent {
    pub fn session_id(&self, native_id: &str) -> String {
        format!("{}:{native_id}", self.session_scheme)
    }

    fn is_antigravity(&self) -> bool {
        self.session_scheme == ANTIGRAVITY.session_scheme
    }
}

/// One bridge per ACP agent, so each keeps its own process and sessions.
pub struct AcpBridges {
    pub opencode: AcpBridge,
    pub grok: AcpBridge,
    pub antigravity: AcpBridge,
}

impl AcpBridges {
    pub fn new(state: AppState, app: AppHandle) -> Self {
        Self {
            opencode: AcpBridge::new(&OPENCODE, state.clone(), app.clone()),
            grok: AcpBridge::new(&GROK, state.clone(), app.clone()),
            antigravity: AcpBridge::new(&ANTIGRAVITY, state, app),
        }
    }

    pub fn for_agent(&self, agent: &AgentKind) -> Option<&AcpBridge> {
        match agent {
            AgentKind::OpenCode => Some(&self.opencode),
            AgentKind::Grok => Some(&self.grok),
            _ => None,
        }
    }

    pub fn for_integration(
        &self,
        kind: &crate::integrations::IntegrationKind,
    ) -> Option<&AcpBridge> {
        match kind {
            crate::integrations::IntegrationKind::OpenCode => Some(&self.opencode),
            crate::integrations::IntegrationKind::Grok => Some(&self.grok),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct AcpBridge {
    agent: &'static AcpAgent,
    runtime: Arc<Mutex<Runtime>>,
    startup: Arc<Mutex<()>>,
    next_id: Arc<AtomicU64>,
    turn_text: Arc<Mutex<HashMap<String, String>>>,
    inbound_permissions: InboundPermissions,
    turn_sequence: Arc<Mutex<HashMap<String, u64>>>,
    session_configs: SessionConfigs,
    loading_sessions: LoadingSessions,
    session_locks: SessionLocks,
    reader_generation: Arc<AtomicU64>,
    /// When starting the agent last failed, so a CLI without ACP is not retried on every call.
    unavailable_since: Arc<Mutex<Option<Instant>>>,
    queues: PromptQueues,
    state: AppState,
    app: AppHandle,
}

impl AcpBridge {
    /// Whether the agent speaks ACP; a failure is remembered for a few minutes.
    pub fn available(&self) -> bool {
        if let Ok(since) = self.unavailable_since.lock() {
            if since.is_some_and(|since| since.elapsed() < UNAVAILABLE_RETRY) {
                return false;
            }
        }
        let started = self.ensure_started().is_ok();
        if let Ok(mut since) = self.unavailable_since.lock() {
            *since = (!started).then(Instant::now);
        }
        started
    }

    pub fn agent(&self) -> &'static AcpAgent {
        self.agent
    }

    pub(crate) fn environment_roots(&self) -> Vec<(String, u32)> {
        self.runtime
            .lock()
            .map(|runtime| {
                runtime
                    .process
                    .as_ref()
                    .map(|process| {
                        runtime
                            .loaded
                            .iter()
                            .map(|id| (id.clone(), process.child.id()))
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .unwrap_or_default()
    }

    pub fn new(agent: &'static AcpAgent, state: AppState, app: AppHandle) -> Self {
        Self {
            agent,
            runtime: Arc::new(Mutex::new(Runtime::default())),
            startup: Arc::new(Mutex::new(())),
            next_id: Arc::new(AtomicU64::new(1)),
            turn_text: Arc::new(Mutex::new(HashMap::new())),
            inbound_permissions: Arc::new(Mutex::new(HashMap::new())),
            turn_sequence: Arc::new(Mutex::new(HashMap::new())),
            session_configs: Arc::new(Mutex::new(HashMap::new())),
            loading_sessions: Arc::new(Mutex::new(HashMap::new())),
            session_locks: Arc::new(Mutex::new(HashMap::new())),
            reader_generation: Arc::new(AtomicU64::new(0)),
            unavailable_since: Arc::new(Mutex::new(None)),
            queues: Arc::new(Mutex::new(HashMap::new())),
            state,
            app,
        }
    }

    fn ensure_started(&self) -> Result<(), String> {
        let _startup = self.startup.lock().map_err(|_| "ACP startup lock failed")?;
        {
            let mut runtime = self.runtime.lock().map_err(|_| "ACP state lock failed")?;
            if let Some(process) = runtime.process.as_mut() {
                if process
                    .child
                    .try_wait()
                    .map_err(|error| error.to_string())?
                    .is_none()
                    && runtime.initialized
                {
                    return Ok(());
                }
            }
            let generation = self.reader_generation.fetch_add(1, Ordering::SeqCst) + 1;
            runtime.process = None;
            runtime.initialized = false;
            runtime.can_resume = false;
            runtime.can_load = false;
            runtime.can_list = false;
            runtime.can_images = false;
            runtime.loaded.clear();
            runtime.active.clear();
            runtime.cancelled.clear();
            self.session_configs
                .lock()
                .map_err(|_| "ACP config lock failed")?
                .clear();
            self.turn_text
                .lock()
                .map_err(|_| "ACP stream lock failed")?
                .clear();
            if let Ok(mut loading) = self.loading_sessions.lock() {
                loading.clear();
            }
            if let Ok(mut permissions) = self.inbound_permissions.lock() {
                for requests in permissions.values() {
                    for (_, answered) in requests {
                        answered.store(true, Ordering::SeqCst);
                    }
                }
                permissions.clear();
            }

            let label = self.agent.label;
            let mut command = crate::executables::command(self.agent.executable)?;
            command.args(self.agent.args);
            // Tells Lume's own hooks, which Grok also runs, that this session is already driven here.
            command.env(MANAGED_ACP_ENV, "1");
            command.envs(self.agent.extra_env.iter().copied());
            if let Some(name) = self.agent.loopback_secret_env {
                let mut password = [0u8; 24];
                getrandom::getrandom(&mut password)
                    .map_err(|error| format!("Could not secure {label} loopback: {error}"))?;
                let secret = password
                    .iter()
                    .map(|value| format!("{value:02x}"))
                    .collect::<String>();
                command.env(name, secret);
            }
            command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                command.creation_flags(0x0800_0000);
            }
            let mut child = command
                .spawn()
                .map_err(|error| format!("Could not launch {label} ACP: {error}"))?;
            let stderr_tail = crate::stderr_tail::collect(child.stderr.take());
            let writer = Arc::new(Mutex::new(
                child.stdin.take().ok_or("ACP stdin unavailable")?,
            ));
            let output = child.stdout.take().ok_or("ACP stdout unavailable")?;
            let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
            let reader_pending = pending.clone();
            let reader_writer = writer.clone();
            let reader_state = self.state.clone();
            let reader_app = self.app.clone();
            let turn_text = self.turn_text.clone();
            let inbound_permissions = self.inbound_permissions.clone();
            let turn_sequence = self.turn_sequence.clone();
            let session_configs = self.session_configs.clone();
            let loading_sessions = self.loading_sessions.clone();
            let reader_generation = self.reader_generation.clone();
            let agent = self.agent;
            thread::Builder::new()
                .name(format!("lume-{}-acp", agent.prefix))
                .spawn(move || {
                    read_messages(
                        agent,
                        output,
                        reader_writer,
                        reader_pending,
                        reader_state,
                        reader_app,
                        turn_text,
                        inbound_permissions,
                        turn_sequence,
                        session_configs,
                        loading_sessions,
                        reader_generation,
                        generation,
                        stderr_tail,
                    )
                })
                .map_err(|error| error.to_string())?;
            runtime.process = Some(Process {
                child,
                writer,
                pending,
            });
        }
        let initialized = self.raw_request("initialize", json!({
            "protocolVersion": 1,
            "clientCapabilities": {"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false},
            "clientInfo": {"name": "Lume", "version": env!("CARGO_PKG_VERSION")}
        }), REQUEST_TIMEOUT);
        let initialized = match initialized {
            Ok(initialized) => initialized,
            Err(error) => {
                if let Ok(mut runtime) = self.runtime.lock() {
                    runtime.process = None;
                }
                return Err(error);
            }
        };
        if initialized.get("protocolVersion").and_then(Value::as_u64) != Some(1) {
            if let Ok(mut runtime) = self.runtime.lock() {
                runtime.process = None;
            }
            return Err(format!(
                "{} ACP protocol version is not supported",
                self.agent.label
            ));
        }
        let mut runtime = self.runtime.lock().map_err(|_| "ACP state lock failed")?;
        runtime.can_resume = initialized["agentCapabilities"]["sessionCapabilities"]
            .get("resume")
            .is_some();
        runtime.can_load = initialized["agentCapabilities"]["loadSession"].as_bool() == Some(true);
        runtime.can_list = initialized["agentCapabilities"]["sessionCapabilities"]
            .get("list")
            .is_some();
        runtime.can_images =
            initialized["agentCapabilities"]["promptCapabilities"]["image"].as_bool() == Some(true);
        runtime.initialized = true;
        Ok(())
    }

    fn raw_request(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        let (writer, pending) = {
            let runtime = self.runtime.lock().map_err(|_| "ACP state lock failed")?;
            let process = runtime.process.as_ref().ok_or("ACP agent is not running")?;
            (process.writer.clone(), process.pending.clone())
        };
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = mpsc::channel();
        pending
            .lock()
            .map_err(|_| "ACP response lock failed")?
            .insert(id, sender);
        let payload = json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params});
        let write_result = writer
            .lock()
            .map_err(|_| "ACP write lock failed".to_string())?
            .write_all(format!("{payload}\n").as_bytes());
        if let Err(error) = write_result {
            let _ = pending.lock().map(|mut requests| requests.remove(&id));
            return Err(format!(
                "{} ACP connection closed: {error}",
                self.agent.label
            ));
        }
        match receiver.recv_timeout(timeout) {
            Ok(result) => result,
            Err(error) => {
                let _ = pending.lock().map(|mut requests| requests.remove(&id));
                Err(format!(
                    "{} ACP {method} did not complete: {error}",
                    self.agent.label
                ))
            }
        }
    }

    fn session_lock(&self, session_id: &str) -> Result<Arc<Mutex<()>>, String> {
        let mut locks = self
            .session_locks
            .lock()
            .map_err(|_| "ACP session lock failed")?;
        Ok(locks
            .entry(session_id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone())
    }

    pub fn launch(
        &self,
        working_directory: &str,
        resume_id: Option<&str>,
    ) -> Result<String, String> {
        let cwd = std::fs::canonicalize(working_directory)
            .map_err(|_| format!("A pasta do projeto do {} não existe", self.agent.label))?;
        if !cwd.is_dir() {
            return Err(format!(
                "A pasta do projeto do {} não é um diretório",
                self.agent.label
            ));
        }
        let cwd = cwd.to_string_lossy().to_string();
        self.ensure_started()?;
        let session_mutex = resume_id.map(|id| self.session_lock(id)).transpose()?;
        let _session_guard = session_mutex
            .as_ref()
            .map(|lock| lock.lock().map_err(|_| "ACP session lock failed"))
            .transpose()?;
        if let Some(id) = resume_id {
            let already_loaded = self
                .runtime
                .lock()
                .map_err(|_| "ACP state lock failed")?
                .loaded
                .contains(id);
            if already_loaded
                && self
                    .state
                    .connected_session(&self.agent.session_id(id))
                    .is_ok()
            {
                return Ok(id.to_string());
            }
        }
        let load_started_at = now_millis();
        let mut replay_guard: Option<LoadReplayGuard> = None;
        let (method, params) = if let Some(id) = resume_id {
            let session_id = self.agent.session_id(id);
            let agent_kind = (self.agent.agent)();
            let has_history = self
                .state
                .has_conversation_history(&agent_kind, &session_id, id);
            if has_history {
                let stored_seq = self.state.max_acp_turn_sequence(
                    &agent_kind,
                    &session_id,
                    id,
                    self.agent.prefix,
                );
                if let Ok(mut turns) = self.turn_sequence.lock() {
                    let entry = turns.entry(id.into()).or_default();
                    *entry = (*entry).max(stored_seq);
                }
            }
            let runtime = self.runtime.lock().map_err(|_| "ACP state lock failed")?;
            // Replay only for imported chats. Reattaching a conversation already
            // stored in Lume must not duplicate all of its historical messages.
            let method = resume_method(runtime.can_load, runtime.can_resume, has_history)
                .map_err(|error| format!("{}: {error}", self.agent.label))?;
            drop(runtime);
            if method == "session/load" {
                let mode = if has_history {
                    LoadReplay::Suppress
                } else {
                    LoadReplay::Buffer(ReplayBuffer::default())
                };
                replay_guard = Some(LoadReplayGuard::new(
                    self.loading_sessions.clone(),
                    id.to_string(),
                    mode,
                ));
            }
            (method, json!({"sessionId":id,"cwd":cwd,"mcpServers":[]}))
        } else {
            ("session/new", json!({"cwd":cwd,"mcpServers":[]}))
        };
        let response = self.raw_request(method, params, REQUEST_TIMEOUT)?;
        let replay = replay_guard.as_mut().and_then(LoadReplayGuard::take);
        let id = resume_id
            .map(str::to_string)
            .or_else(|| {
                response
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .ok_or_else(|| format!("{} did not return a session ID", self.agent.label))?;
        self.cache_config(&id, &response)?;
        self.runtime
            .lock()
            .map_err(|_| "ACP state lock failed")?
            .loaded
            .insert(id.clone());
        drop(_session_guard);
        let project = Path::new(&cwd)
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_string);
        let mut event = base_event(self.agent, &id, HookEventKind::SessionStarted);
        event.project = project;
        event.working_directory = Some(cwd.clone());
        event.permission_profile = Some(if self.agent.is_antigravity() {
            crate::antigravity_acp::permission_profile(&crate::antigravity_acp::permission_mode(
                &self.state,
                &id,
            ))
        } else {
            permission_profile(self.agent)
        });
        if let Some(LoadReplay::Buffer(buffer)) = replay {
            let (activities, last_response, session_name, replay_seq) =
                buffer.finalize(load_started_at);
            if let Ok(mut turns) = self.turn_sequence.lock() {
                let entry = turns.entry(id.clone()).or_default();
                *entry = (*entry).max(replay_seq);
            }
            event.session_name = session_name;
            event.last_response = last_response;
            event.activities = activities;
        }
        if let Err(error) = event_server::publish_event(&self.state, &self.app, event) {
            let _ = self.close(&id);
            return Err(error);
        }
        self.apply_stored_choices(&id, &cwd);
        Ok(id)
    }

    /// The model, effort and permission mode Lume stored for the conversation, so a restarted
    /// agent runs it as the user left it. A stored choice the agent no longer offers is skipped.
    fn apply_stored_choices(&self, id: &str, cwd: &str) {
        let Ok(mut config) = self.config_options(id, cwd) else {
            return;
        };
        let choice = self
            .state
            .session_model_override_for_native_id((self.agent.agent)(), id)
            .unwrap_or_default();
        let wanted = [
            ("model", choice.model),
            ("thought_level", choice.reasoning_effort),
            (
                "mode",
                self.agent.is_antigravity().then(|| {
                    crate::antigravity_acp::acp_mode_for_permission(
                        &crate::antigravity_acp::permission_mode(&self.state, id),
                    )
                    .to_string()
                }),
            ),
        ];
        for (category, value) in wanted {
            let Some(value) = value.filter(|value| !value.trim().is_empty()) else {
                continue;
            };
            let Some(option) = config_option(&config, category).cloned() else {
                continue;
            };
            if option["currentValue"].as_str() == Some(value.as_str())
                || validate_config_value(&option, &value).is_err()
            {
                continue;
            }
            if let Ok(updated) = self.set_config_option(id, &option, &value) {
                config = updated;
            }
        }
    }

    /// Whether a turn of this conversation is still running, even if it is closing.
    pub fn is_busy(&self, session_id: &str) -> bool {
        self.runtime
            .lock()
            .is_ok_and(|runtime| runtime.active.contains(session_id))
    }

    /// Keeps a message for when the running turn ends; its activity is already recorded.
    pub fn queue_prompt(
        &self,
        session_id: &str,
        cwd: &str,
        activity_id: String,
        prompt: String,
        files: Vec<PromptFile>,
    ) -> Result<(), String> {
        self.queues
            .lock()
            .map_err(|_| "ACP queue lock failed")?
            .entry(session_id.into())
            .or_default()
            .prompts
            .push_back(QueuedPrompt {
                activity_id,
                cwd: cwd.into(),
                prompt,
                files,
            });
        Ok(())
    }

    pub fn queued_count(&self, session_id: &str) -> usize {
        self.queues
            .lock()
            .ok()
            .and_then(|queues| queues.get(session_id).map(|queue| queue.prompts.len()))
            .unwrap_or(0)
    }

    /// Sends the next queued message now: a running turn is stopped so it takes its place.
    pub fn send_queued_now(&self, session_id: &str) -> Result<(), String> {
        if self.queued_count(session_id) == 0 {
            return Err("There is no queued message to send".into());
        }
        if self.is_busy(session_id) {
            if let Some(queue) = self
                .queues
                .lock()
                .map_err(|_| "ACP queue lock failed")?
                .get_mut(session_id)
            {
                queue.steer = true;
            }
            return self.cancel(session_id);
        }
        let next = self
            .queues
            .lock()
            .map_err(|_| "ACP queue lock failed")?
            .get_mut(session_id)
            .and_then(|queue| {
                queue.paused = false;
                queue.prompts.pop_front()
            });
        if let Some(next) = next {
            self.start_queued(session_id, next);
        }
        Ok(())
    }

    fn start_queued(&self, session_id: &str, next: QueuedPrompt) {
        let lume_id = self.agent.session_id(session_id);
        let _ = self
            .state
            .promote_queued_prompt_activity(&lume_id, &next.activity_id);
        if let Err(error) = self.prompt(session_id, &next.cwd, next.prompt, next.files) {
            let _ = self
                .state
                .mark_queued_prompt_needs_attention(&lume_id, &next.activity_id);
            let mut event = base_event(self.agent, session_id, HookEventKind::Failed);
            event.status_label = Some(error.chars().take(160).collect());
            let _ = event_server::publish_event(&self.state, &self.app, event);
        }
        crate::protocol::emit_sessions_changed(&self.app);
    }

    /// Sends `prompt` once the running turn ends: an answer to an agent's question arrives
    /// while that turn may still be closing.
    pub fn prompt_when_idle(&self, session_id: &str, cwd: &str, prompt: String) {
        let bridge = self.clone();
        let id = session_id.to_string();
        let cwd = cwd.to_string();
        let _ = thread::Builder::new()
            .name(format!("lume-{}-answer", self.agent.prefix))
            .spawn(move || {
                for _ in 0..600 {
                    let busy = bridge
                        .runtime
                        .lock()
                        .is_ok_and(|runtime| runtime.active.contains(&id));
                    if !busy {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                if let Err(error) = bridge.prompt(&id, &cwd, prompt, Vec::new()) {
                    let mut event = base_event(bridge.agent, &id, HookEventKind::Failed);
                    event.status_label = Some(error.chars().take(160).collect());
                    let _ = event_server::publish_event(&bridge.state, &bridge.app, event);
                }
            });
    }

    pub fn resumable_sessions(&self) -> Result<Vec<crate::integrations::ResumableSession>, String> {
        self.ensure_started()?;
        if !self
            .runtime
            .lock()
            .map_err(|_| "ACP state lock failed")?
            .can_list
        {
            return Err(format!(
                "This {} version cannot list sessions through ACP",
                self.agent.label
            ));
        }
        let mut sessions = Vec::new();
        let mut cursor: Option<String> = None;
        let mut seen = HashSet::new();
        for _ in 0..5 {
            let params = cursor
                .as_ref()
                .map(|cursor| json!({"cursor":cursor}))
                .unwrap_or_else(|| json!({}));
            let result = self.raw_request("session/list", params, REQUEST_TIMEOUT)?;
            if let Some(items) = result["sessions"].as_array() {
                for item in items {
                    let (Some(id), Some(cwd)) = (item["sessionId"].as_str(), item["cwd"].as_str())
                    else {
                        continue;
                    };
                    if !seen.insert(id.to_string()) {
                        continue;
                    }
                    let project = Path::new(cwd)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or(cwd);
                    let updated_at = item["updatedAt"]
                        .as_str()
                        .and_then(|stamp| chrono::DateTime::parse_from_rfc3339(stamp).ok())
                        .map(|stamp| stamp.timestamp_millis())
                        .unwrap_or(0);
                    sessions.push(crate::integrations::ResumableSession {
                        id: id.to_string(),
                        agent: (self.agent.integration)(),
                        name: item["title"]
                            .as_str()
                            .filter(|title| !title.trim().is_empty())
                            .unwrap_or(&format!("{} session", self.agent.label))
                            .to_string(),
                        project: project.to_string(),
                        working_directory: cwd.to_string(),
                        source: format!("{} ACP", self.agent.label),
                        updated_at,
                        profile: None,
                    });
                    if sessions.len() == 250 {
                        break;
                    }
                }
            }
            if sessions.len() == 250 {
                break;
            }
            let Some(next) = result["nextCursor"]
                .as_str()
                .filter(|next| !next.is_empty())
            else {
                break;
            };
            if cursor.as_deref() == Some(next) {
                break;
            }
            cursor = Some(next.to_string());
        }
        sessions.sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
        Ok(sessions)
    }

    pub fn prompt(
        &self,
        session_id: &str,
        cwd: &str,
        prompt: String,
        files: Vec<PromptFile>,
    ) -> Result<(), String> {
        self.ensure_started()?;
        let loaded = self
            .runtime
            .lock()
            .map_err(|_| "ACP state lock failed")?
            .loaded
            .contains(session_id);
        if !loaded {
            self.launch(cwd, Some(session_id))?;
        }
        let can_images = self
            .runtime
            .lock()
            .map_err(|_| "ACP state lock failed")?
            .can_images;
        let content = prompt_content(&prompt, &files, can_images)?;
        {
            let mut runtime = self.runtime.lock().map_err(|_| "ACP state lock failed")?;
            if !runtime.active.insert(session_id.into()) {
                return Err(format!(
                    "Este prompt do {} já está em execução",
                    self.agent.label
                ));
            }
            runtime.cancelled.remove(session_id);
        }
        let prepared = (|| -> Result<(), String> {
            *self
                .turn_sequence
                .lock()
                .map_err(|_| "ACP stream lock failed")?
                .entry(session_id.into())
                .or_default() += 1;
            self.turn_text
                .lock()
                .map_err(|_| "ACP stream lock failed")?
                .insert(session_id.into(), String::new());
            event_server::publish_event(
                &self.state,
                &self.app,
                base_event(self.agent, session_id, HookEventKind::Running),
            )
            .map(|_| ())
        })();
        if let Err(error) = prepared {
            if let Ok(mut runtime) = self.runtime.lock() {
                runtime.active.remove(session_id);
            }
            return Err(error);
        }
        let bridge = self.clone();
        let id = session_id.to_string();
        let generation = self.reader_generation.load(Ordering::SeqCst);
        let prompt_at = now_millis();
        let compacting = prompt.trim().eq_ignore_ascii_case("/compact");
        thread::Builder::new()
            .name(format!("lume-{}-prompt", self.agent.prefix))
            .spawn(move || {
                let result = bridge.raw_request(
                    "session/prompt",
                    json!({
                        "sessionId": id, "prompt": content
                    }),
                    TURN_TIMEOUT,
                );
                // A retired reader must not clear a new process's turn or emit
                // an old failure into a recovered conversation.
                if generation != bridge.reader_generation.load(Ordering::SeqCst) {
                    return;
                }
                if !bridge
                    .runtime
                    .lock()
                    .ok()
                    .is_some_and(|runtime| runtime.loaded.contains(&id))
                {
                    return;
                }
                let response = bridge
                    .turn_text
                    .lock()
                    .ok()
                    .and_then(|mut values| values.remove(&id));
                let cancelled = bridge
                    .runtime
                    .lock()
                    .ok()
                    .is_some_and(|runtime| runtime.cancelled.contains(&id));
                let stop_reason = result
                    .as_ref()
                    .ok()
                    .and_then(|value| value["stopReason"].as_str());
                let event_kind = if cancelled || stop_reason == Some("cancelled") {
                    HookEventKind::WaitingForInput
                } else if result.is_ok() {
                    HookEventKind::Completed
                } else {
                    HookEventKind::Failed
                };
                let waiting_question = bridge.agent.is_antigravity()
                    && crate::antigravity_acp::take_waiting_question(&id)
                    && event_kind == HookEventKind::Completed;
                let event_kind = if waiting_question {
                    HookEventKind::WaitingForInput
                } else {
                    event_kind
                };
                let end = if cancelled || stop_reason == Some("cancelled") {
                    TurnEnd::Cancelled
                } else if waiting_question {
                    TurnEnd::Question
                } else if result.is_ok() {
                    TurnEnd::Completed
                } else {
                    TurnEnd::Failed
                };
                let mut event = base_event(bridge.agent, &id, event_kind);
                event.last_response = response;
                let model = bridge.session_configs.lock().ok().and_then(|configs| {
                    configs
                        .get(&id)
                        .and_then(|config| config_value(config, "model"))
                        .map(str::to_string)
                });
                if let Some(usage) = result.as_ref().ok().and_then(|result| {
                    crate::antigravity_acp::turn_usage_activity(
                        bridge.agent.prefix,
                        &id,
                        result,
                        Some(prompt_at),
                        model.as_deref(),
                    )
                }) {
                    event.activities.push(usage);
                }
                // `/compact` answers with nothing, so the chat marks where the context was summarized.
                if compacting && matches!(end, TurnEnd::Completed) {
                    let after = event
                        .activities
                        .last()
                        .map_or(prompt_at, |usage| usage.created_at);
                    event
                        .activities
                        .push(crate::antigravity_acp::compaction_activity(
                            bridge.agent.prefix,
                            &id,
                            after,
                        ));
                }
                if cancelled || stop_reason == Some("cancelled") {
                    event.status_label = Some("Interrompido".into());
                } else if let Err(error) = result {
                    event.status_label = Some(format!(
                        "{}: {}",
                        bridge.agent.label,
                        error.chars().take(160).collect::<String>()
                    ));
                }
                let _ = event_server::publish_event(&bridge.state, &bridge.app, event);
                if let Ok(mut runtime) = bridge.runtime.lock() {
                    runtime.active.remove(&id);
                    runtime.cancelled.remove(&id);
                }
                let next = bridge
                    .queues
                    .lock()
                    .ok()
                    .and_then(|mut queues| next_after_turn(&mut queues, &id, end));
                if let Some(next) = next {
                    bridge.start_queued(&id, next);
                }
            })
            .map_err(|error| {
                if let Ok(mut runtime) = self.runtime.lock() {
                    runtime.active.remove(session_id);
                }
                error.to_string()
            })?;
        Ok(())
    }

    fn cache_config(&self, session_id: &str, response: &Value) -> Result<(), String> {
        if response.get("configOptions").is_some() {
            self.session_configs
                .lock()
                .map_err(|_| "ACP config lock failed")?
                .insert(session_id.into(), response["configOptions"].clone());
        }
        Ok(())
    }

    fn config_options(&self, session_id: &str, cwd: &str) -> Result<Value, String> {
        self.ensure_started()?;
        if !self
            .runtime
            .lock()
            .map_err(|_| "ACP state lock failed")?
            .loaded
            .contains(session_id)
        {
            self.launch(cwd, Some(session_id))?;
        }
        self.session_configs
            .lock()
            .map_err(|_| "ACP config lock failed")?
            .get(session_id)
            .cloned()
            .ok_or_else(|| {
                format!(
                    "Esta versão do {} não informou as opções da sessão",
                    self.agent.label
                )
            })
    }

    pub fn slash_commands(
        &self,
        session_id: &str,
        cwd: &str,
    ) -> Result<Vec<crate::agent_commands::AgentSlashCommand>, String> {
        // Loading the session makes the agent announce its commands over ACP.
        let _ = self.config_options(session_id, cwd);
        for _ in 0..40 {
            if let Some(commands) =
                crate::agent_commands::acp_commands(&self.agent.session_id(session_id))
            {
                return Ok(commands);
            }
            thread::sleep(Duration::from_millis(25));
        }
        Ok(Vec::new())
    }

    pub fn model_settings(
        &self,
        session_id: &str,
        cwd: &str,
    ) -> Result<CodexThreadModelSettings, String> {
        model_settings_from_config(&self.config_options(session_id, cwd)?)
    }

    fn set_config_option(
        &self,
        session_id: &str,
        option: &Value,
        value: &str,
    ) -> Result<Value, String> {
        validate_config_value(option, value)?;
        let config_id = option["id"]
            .as_str()
            .ok_or("O agente retornou uma opção sem identificador")?;
        let response = self.raw_request(
            "session/set_config_option",
            json!({"sessionId":session_id,"configId":config_id,"value":value}),
            REQUEST_TIMEOUT,
        )?;
        let returned = &response["configOptions"];
        if config_value(returned, config_id) == Some(value) {
            self.cache_config(session_id, &response)?;
            return Ok(returned.clone());
        }
        // Some agent versions report the new selection in a separate
        // config_option_update notification. Do not replace that newer cache
        // with a stale set_config_option response.
        for _ in 0..20 {
            let cached = self
                .session_configs
                .lock()
                .map_err(|_| "ACP config lock failed")?
                .get(session_id)
                .cloned();
            if let Some(config) = cached {
                if config_value(&config, config_id) == Some(value) {
                    return Ok(config);
                }
            }
            thread::sleep(Duration::from_millis(25));
        }
        Err(format!(
            "{} não confirmou a troca de modelo. A seleção anterior foi mantida.",
            self.agent.label
        ))
    }

    pub fn set_model_settings(
        &self,
        session_id: &str,
        cwd: &str,
        model: &str,
        effort: &str,
    ) -> Result<CodexThreadModelSettings, String> {
        let mut config = self.config_options(session_id, cwd)?;
        let option =
            config_option(&config, "model").ok_or("Este agente não oferece seleção de modelo")?;
        validate_config_value(option, model)?;
        let changing_model = option["currentValue"].as_str() != Some(model);
        // A model change supplies its own effort catalog and default. Do not apply
        // an effort borrowed from the previous model.
        if !changing_model && !effort.is_empty() {
            let option = config_option(&config, "thought_level")
                .ok_or("Este modelo não oferece níveis de effort")?;
            validate_config_value(option, effort)?;
        }
        if changing_model {
            config = self.set_config_option(session_id, option, model)?;
        }
        if !effort.is_empty() {
            let option = config_option(&config, "thought_level")
                .ok_or("Este modelo não oferece níveis de effort")?;
            if option["currentValue"].as_str() != Some(effort) {
                config = self.set_config_option(session_id, option, effort)?;
            }
        }
        model_settings_from_config(&config)
    }

    pub fn set_mode(
        &self,
        session_id: &str,
        cwd: &str,
        mode: &str,
    ) -> Result<CodexThreadModelSettings, String> {
        let config = self.config_options(session_id, cwd)?;
        let option =
            config_option(&config, "mode").ok_or("Este agente não oferece seleção de modo")?;
        model_settings_from_config(&self.set_config_option(session_id, option, mode)?)
    }

    pub fn cancel(&self, session_id: &str) -> Result<(), String> {
        self.runtime
            .lock()
            .map_err(|_| "ACP state lock failed")?
            .cancelled
            .insert(session_id.into());
        let writer = self
            .runtime
            .lock()
            .map_err(|_| "ACP state lock failed")?
            .process
            .as_ref()
            .ok_or("ACP agent is not running")?
            .writer
            .clone();
        if let Ok(mut pending) = self.inbound_permissions.lock() {
            for (request_id, answered) in pending.remove(session_id).unwrap_or_default() {
                if !answered.swap(true, Ordering::SeqCst) {
                    let _ = send_json(
                        &writer,
                        json!({"jsonrpc":"2.0","id":request_id,"result":{"outcome":{"outcome":"cancelled"}}}),
                    );
                }
            }
        }
        send_json(
            &writer,
            json!({"jsonrpc":"2.0","method":"session/cancel","params":{"sessionId":session_id}}),
        )
    }

    pub fn close(&self, session_id: &str) -> Result<(), String> {
        // Drop the waiting messages first so ending the turn cannot start the next one.
        if let Ok(mut queues) = self.queues.lock() {
            queues.remove(session_id);
        }
        let mut runtime = self.runtime.lock().map_err(|_| "ACP state lock failed")?;
        if !runtime.loaded.contains(session_id) {
            return Ok(());
        }
        let alive = match runtime.process.as_mut() {
            Some(process) => process
                .child
                .try_wait()
                .map_err(|error| error.to_string())?
                .is_none(),
            None => false,
        };
        if !alive {
            runtime.process = None;
            runtime.loaded.remove(session_id);
            runtime.active.remove(session_id);
            self.session_configs
                .lock()
                .map_err(|_| "ACP config lock failed")?
                .remove(session_id);
            return Ok(());
        }
        drop(runtime);
        self.cancel(session_id)?;
        self.raw_request(
            "session/close",
            json!({"sessionId":session_id}),
            REQUEST_TIMEOUT,
        )?;
        let mut runtime = self.runtime.lock().map_err(|_| "ACP state lock failed")?;
        runtime.loaded.remove(session_id);
        runtime.active.remove(session_id);
        runtime.cancelled.remove(session_id);
        // Keep the shared service only while another Lume session needs it.
        if runtime.loaded.is_empty() {
            runtime.process = None;
            runtime.initialized = false;
        }
        drop(runtime);
        self.session_configs
            .lock()
            .map_err(|_| "ACP config lock failed")?
            .remove(session_id);
        Ok(())
    }
}

fn permission_profile(agent: &AcpAgent) -> PermissionProfile {
    PermissionProfile {
        mode: AccessMode::WorkspaceWrite,
        label: format!("{} ACP", agent.label),
        approval_policy: "user".into(),
        approvals_reviewer: None,
        can_respond_from_lume: true,
        available_actions: vec![
            PermissionAction::AllowOnce,
            PermissionAction::AllowSession,
            PermissionAction::Deny,
        ],
    }
}

fn base_event(agent: &AcpAgent, id: &str, event: HookEventKind) -> HookEvent {
    HookEvent {
        event,
        session_id: agent.session_id(id),
        agent: (agent.agent)(),
        agent_label: Some(agent.label.into()),
        session_name: None,
        project: None,
        source: Some(SessionSource::Desktop),
        source_app: None,
        control_origin: SessionControlOrigin::Lume,
        status_label: None,
        started_at: None,
        process_id: None,
        native_session_id: Some(id.into()),
        working_directory: None,
        permission_profile: None,
        permission: None,
        question: None,
        last_response: None,
        activity: None,
        activities: Vec::new(),
        wait_for_decision: false,
        parent_native_session_id: None,
    }
}

fn send_json(writer: &Arc<Mutex<ChildStdin>>, value: Value) -> Result<(), String> {
    writer
        .lock()
        .map_err(|_| "ACP write lock failed".to_string())?
        .write_all(format!("{value}\n").as_bytes())
        .map_err(|error| error.to_string())
}

fn read_messages(
    agent: &'static AcpAgent,
    output: impl Read,
    writer: Arc<Mutex<ChildStdin>>,
    pending: Pending,
    state: AppState,
    app: AppHandle,
    turn_text: Arc<Mutex<HashMap<String, String>>>,
    inbound_permissions: InboundPermissions,
    turn_sequence: Arc<Mutex<HashMap<String, u64>>>,
    session_configs: SessionConfigs,
    loading_sessions: LoadingSessions,
    reader_generation: Arc<AtomicU64>,
    generation: u64,
    stderr_tail: crate::stderr_tail::Tail,
) {
    let mut reader = BufReader::new(output);
    while let Ok(Some(line)) = read_bounded_line(&mut reader) {
        if generation != reader_generation.load(Ordering::SeqCst) {
            break;
        }
        if line.is_empty() {
            continue;
        }
        let Ok(message) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        if let Some(id_value) = message.get("id") {
            if message.get("method").is_some() {
                answer_agent_request(
                    agent,
                    id_value.clone(),
                    &message,
                    &writer,
                    &state,
                    &app,
                    &inbound_permissions,
                );
            } else if let Some(id) = id_value.as_u64() {
                if let Ok(mut requests) = pending.lock() {
                    if let Some(sender) = requests.remove(&id) {
                        let answer = message
                            .get("error")
                            .map(|error| {
                                Err(error
                                    .get("message")
                                    .and_then(Value::as_str)
                                    .unwrap_or("ACP agent error")
                                    .to_string())
                            })
                            .unwrap_or_else(|| {
                                Ok(message.get("result").cloned().unwrap_or(Value::Null))
                            });
                        let _ = sender.send(answer);
                    }
                }
            }
        } else if message.get("method").and_then(Value::as_str) == Some("session/update") {
            handle_update(
                agent,
                &message,
                &state,
                &app,
                &turn_text,
                &turn_sequence,
                &session_configs,
                &loading_sessions,
            );
        }
    }
    if let Ok(mut requests) = pending.lock() {
        if !requests.is_empty() {
            // What the agent printed before it went away is the only clue to why a turn stopped.
            let mut message = format!("{} ACP process disconnected", agent.label);
            if let Some(reason) = crate::stderr_tail::last_lines(&stderr_tail, 6) {
                message.push_str(": ");
                message.push_str(&reason);
            }
            for (_, sender) in requests.drain() {
                let _ = sender.send(Err(message.clone()));
            }
        }
    }
    if generation != reader_generation.load(Ordering::SeqCst) {
        return;
    }
    if let Ok(mut permissions) = inbound_permissions.lock() {
        for requests in permissions.values() {
            for (_, answered) in requests {
                answered.store(true, Ordering::SeqCst);
            }
        }
        permissions.clear();
    }
    if let Ok(mut turns) = turn_text.lock() {
        turns.clear();
    }
}

pub(crate) fn read_bounded_line(reader: &mut impl BufRead) -> std::io::Result<Option<Vec<u8>>> {
    let mut line = Vec::new();
    let mut oversized = false;
    loop {
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            return Ok((!line.is_empty()).then_some(line));
        }
        let consumed = buffer
            .iter()
            .position(|byte| *byte == b'\n')
            .map(|index| index + 1)
            .unwrap_or(buffer.len());
        let ended = buffer.get(consumed - 1) == Some(&b'\n');
        if !oversized && line.len() + consumed <= MAX_ACP_LINE {
            line.extend_from_slice(&buffer[..consumed]);
        } else {
            line.clear();
            oversized = true;
        }
        reader.consume(consumed);
        if ended {
            return Ok(Some(line));
        }
    }
}

fn handle_update(
    agent: &AcpAgent,
    message: &Value,
    state: &AppState,
    app: &AppHandle,
    turn_text: &Arc<Mutex<HashMap<String, String>>>,
    turn_sequence: &Arc<Mutex<HashMap<String, u64>>>,
    session_configs: &SessionConfigs,
    loading_sessions: &LoadingSessions,
) {
    let params = &message["params"];
    let Some(id) = params["sessionId"].as_str() else {
        return;
    };
    let update = &params["update"];
    let kind = update["sessionUpdate"].as_str().unwrap_or("");
    if kind == "available_commands_update" {
        crate::agent_commands::record_acp_commands(
            &agent.session_id(id),
            &update["availableCommands"],
        );
        return;
    }
    if kind == "config_option_update" {
        if update["configOptions"].is_array() {
            if let Ok(mut configs) = session_configs.lock() {
                configs.insert(id.into(), update["configOptions"].clone());
            }
        }
        return;
    }
    if kind == "usage_update" {
        crate::antigravity_acp::record_context(id, update);
        return;
    }
    if let Ok(mut loading) = loading_sessions.lock() {
        if let Some(replay) = loading.get_mut(id) {
            match replay {
                LoadReplay::Suppress => return,
                LoadReplay::Buffer(buffer) => {
                    buffer_replayed_update(agent, id, kind, update, buffer);
                    return;
                }
            }
        }
    }
    let previous_kind = last_update_kind(id, kind);
    if agent.is_antigravity() && matches!(kind, "tool_call" | "tool_call_update") {
        if let Some(tool) = crate::antigravity_acp::tool_update(id, update) {
            if let Some(question) = tool.question {
                let mut event = base_event(agent, id, HookEventKind::QuestionRequest);
                event.question = Some(question);
                let _ = event_server::publish_event(state, app, event);
            }
            for activity in [tool.activity, tool.artifact].into_iter().flatten() {
                let mut event = base_event(agent, id, HookEventKind::Activity);
                event.activity = Some(activity);
                let _ = event_server::publish_event(state, app, event);
            }
            return;
        }
    }
    if kind == "session_info_update" {
        if let Some(title) = update["title"]
            .as_str()
            .filter(|title| !title.trim().is_empty())
        {
            let mut event = base_event(agent, id, HookEventKind::Activity);
            event.session_name = Some(title.chars().take(140).collect());
            let _ = event_server::publish_event(state, app, event);
        }
        return;
    }
    let activity = match kind {
        "user_message_chunk" | "agent_message_chunk" | "agent_thought_chunk" => {
            let Some(text) = update["content"]["text"].as_str() else {
                return;
            };
            if text.is_empty() {
                return;
            }
            let live = turn_text
                .lock()
                .ok()
                .is_some_and(|turns| turns.contains_key(id));
            // Lume records outgoing prompts itself. ACP replays must retain users'
            // messages, but live echoes must not duplicate those messages.
            if live && kind == "user_message_chunk" {
                return;
            }
            // Outside a live turn (replays, or text the agent sends after the
            // prompt already ended) chunks of one message must share a bubble;
            // only a change of speaker or a tool call in between starts a new one.
            if !live && previous_kind.as_deref() != Some(kind) {
                if let Ok(mut turns) = turn_sequence.lock() {
                    *turns.entry(id.into()).or_default() += 1;
                }
            }
            if live && kind == "agent_message_chunk" {
                if let Ok(mut turns) = turn_text.lock() {
                    let full = turns.entry(id.into()).or_default();
                    if full.len() < 128 * 1024 {
                        full.push_str(text);
                    }
                }
            }
            SessionActivity {
                id: format!(
                    "{}-{kind}:{id}:{}:{}",
                    agent.prefix,
                    turn_sequence
                        .lock()
                        .ok()
                        .and_then(|turns| turns.get(id).copied())
                        .unwrap_or(0),
                    update["messageId"].as_str().unwrap_or("current")
                ),
                kind: if kind == "user_message_chunk" {
                    "prompt"
                } else if kind == "agent_message_chunk" {
                    "message"
                } else {
                    "analysis"
                }
                .into(),
                title: if kind == "user_message_chunk" {
                    "Você"
                } else if kind == "agent_message_chunk" {
                    agent.label
                } else {
                    "Pensando"
                }
                .into(),
                detail: Some(text.chars().take(32 * 1024).collect()),
                status: if live { "running" } else { "completed" }.into(),
                created_at: now_millis(),
                files: Vec::new(),
                attachments: Vec::new(),
                append_detail: true,
            }
        }
        "tool_call" | "tool_call_update" => tool_activity(agent, id, update),
        "plan" => SessionActivity {
            id: format!("{}-plan:{id}", agent.prefix),
            kind: "plan".into(),
            title: "Plano atualizado".into(),
            detail: Some(plan_detail(update)),
            status: "running".into(),
            created_at: now_millis(),
            files: Vec::new(),
            attachments: Vec::new(),
            append_detail: false,
        },
        _ => return,
    };
    let mut event = base_event(agent, id, HookEventKind::Activity);
    event.activity = Some(activity);
    let _ = event_server::publish_event(state, app, event);
}

fn buffer_replayed_update(
    agent: &AcpAgent,
    id: &str,
    kind: &str,
    update: &Value,
    buffer: &mut ReplayBuffer,
) {
    if kind == "session_info_update" {
        if let Some(title) = update["title"]
            .as_str()
            .filter(|title| !title.trim().is_empty())
        {
            buffer.session_name = Some(title.chars().take(140).collect());
        }
        return;
    }
    let previous_kind = buffer.last_update_kind.replace(kind.to_string());
    if agent.is_antigravity() && matches!(kind, "tool_call" | "tool_call_update") {
        if let Some(tool) = crate::antigravity_acp::tool_update(id, update) {
            if tool.question.is_some() {
                let _ = crate::antigravity_acp::take_waiting_question(id);
            }
            for activity in [tool.activity, tool.artifact].into_iter().flatten() {
                buffer.push(activity);
            }
            return;
        }
    }
    let activity = match kind {
        "user_message_chunk" | "agent_message_chunk" | "agent_thought_chunk" => {
            let Some(text) = update["content"]["text"].as_str() else {
                return;
            };
            if text.is_empty() {
                return;
            }
            if previous_kind.as_deref() != Some(kind) {
                buffer.turn_sequence += 1;
            }
            SessionActivity {
                id: format!(
                    "{}-{kind}:{id}:{}:{}",
                    agent.prefix,
                    buffer.turn_sequence,
                    update["messageId"].as_str().unwrap_or("current")
                ),
                kind: if kind == "user_message_chunk" {
                    "prompt"
                } else if kind == "agent_message_chunk" {
                    "message"
                } else {
                    "analysis"
                }
                .into(),
                title: if kind == "user_message_chunk" {
                    "Você"
                } else if kind == "agent_message_chunk" {
                    agent.label
                } else {
                    "Pensando"
                }
                .into(),
                detail: Some(text.chars().take(32 * 1024).collect()),
                status: "completed".into(),
                created_at: now_millis(),
                files: Vec::new(),
                attachments: Vec::new(),
                append_detail: true,
            }
        }
        "tool_call" | "tool_call_update" => tool_activity(agent, id, update),
        "plan" => SessionActivity {
            id: format!("{}-plan:{id}", agent.prefix),
            kind: "plan".into(),
            title: "Plano atualizado".into(),
            detail: Some(plan_detail(update)),
            status: "completed".into(),
            created_at: now_millis(),
            files: Vec::new(),
            attachments: Vec::new(),
            append_detail: false,
        },
        _ => return,
    };
    buffer.push(activity);
}

/// Records `kind` as the latest update of `session` and returns the previous one.
fn last_update_kind(session: &str, kind: &str) -> Option<String> {
    static LAST: std::sync::OnceLock<Mutex<HashMap<String, String>>> = std::sync::OnceLock::new();
    LAST.get_or_init(Default::default)
        .lock()
        .ok()?
        .insert(session.into(), kind.into())
}

fn plan_detail(update: &Value) -> String {
    update["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .take(200)
        .filter_map(|entry| {
            let content = entry["content"].as_str()?;
            let marker = match entry["status"].as_str() {
                Some("completed") => "✓",
                Some("in_progress") => "●",
                _ => "○",
            };
            Some(format!(
                "{marker} {}",
                content.chars().take(512).collect::<String>()
            ))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn tool_activity(agent: &AcpAgent, session_id: &str, update: &Value) -> SessionActivity {
    let tool_id = update["toolCallId"].as_str().unwrap_or("tool");
    let title = update["title"].as_str().unwrap_or("Ferramenta em execução");
    let tool_kind = update["kind"].as_str().unwrap_or("other");
    let title = match tool_kind {
        "read" => format!("Read · {title}"),
        "search" | "fetch" => format!("Search · {title}"),
        _ => title.to_string(),
    };
    let mut files = Vec::new();
    for path in update["locations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|location| location["path"].as_str())
        .chain(
            update["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|content| content["path"].as_str()),
        )
        .take(64)
    {
        let path = path.chars().take(4096).collect::<String>();
        if !files.contains(&path) {
            files.push(path);
        }
    }
    let detail = crate::antigravity_acp::content_diff(update)
        .or_else(|| update["rawInput"]["command"].as_str().map(str::to_string))
        .or_else(|| {
            let lines = update["content"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|content| content["content"]["text"].as_str())
                .take(16)
                .collect::<Vec<_>>();
            (!lines.is_empty()).then(|| lines.join("\n"))
        })
        .map(|text| text.chars().take(16 * 1024).collect());
    SessionActivity {
        id: format!("{}-tool:{session_id}:{tool_id}", agent.prefix),
        kind: match tool_kind {
            "edit" | "delete" | "move" => "file",
            "read" | "search" | "fetch" => "tool",
            "execute" => "command",
            _ => "tool",
        }
        .into(),
        title: title.chars().take(180).collect(),
        detail,
        status: match update["status"].as_str() {
            Some("completed") => "completed",
            Some("failed") => "failed",
            _ => "running",
        }
        .into(),
        created_at: now_millis(),
        files,
        attachments: Vec::new(),
        // ACP updates can contain only a status. Retain the original tool's
        // title, kind and file locations when merging a partial update.
        append_detail: update["sessionUpdate"] == "tool_call_update",
    }
}

fn resume_method(
    can_load: bool,
    can_resume: bool,
    has_history: bool,
) -> Result<&'static str, String> {
    if can_resume && has_history {
        Ok("session/resume")
    } else if can_load {
        Ok("session/load")
    } else if can_resume {
        Ok("session/resume")
    } else {
        Err("this version cannot resume sessions through ACP".into())
    }
}

fn select_values(option: &Value) -> Vec<&Value> {
    option["options"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|item| match item.get("options").and_then(Value::as_array) {
            Some(group) => group.iter().collect::<Vec<_>>(),
            None => vec![item],
        })
        .filter(|item| item["value"].is_string())
        .collect()
}

fn config_option<'a>(config: &'a Value, category: &str) -> Option<&'a Value> {
    let options = config.as_array()?;
    options
        .iter()
        .find(|option| option["type"] == "select" && option["category"] == category)
        .or_else(|| {
            options.iter().find(|option| {
                option["type"] == "select"
                    && (option["id"] == category
                        || (category == "thought_level" && option["id"] == "effort"))
            })
        })
}

fn config_value<'a>(config: &'a Value, id: &str) -> Option<&'a str> {
    config
        .as_array()?
        .iter()
        .find(|option| option["id"] == id)?["currentValue"]
        .as_str()
}

fn validate_config_value(option: &Value, value: &str) -> Result<(), String> {
    if !select_values(option)
        .iter()
        .any(|item| item["value"].as_str() == Some(value))
    {
        return Err("A opção selecionada não está disponível nesta sessão".into());
    }
    Ok(())
}

fn model_settings_from_config(config: &Value) -> Result<CodexThreadModelSettings, String> {
    let option =
        config_option(config, "model").ok_or("O agente não informou os modelos da sessão")?;
    let model = option["currentValue"]
        .as_str()
        .ok_or("O agente não informou o modelo atual")?
        .to_string();
    let effort = config_option(config, "thought_level");
    let reasoning_effort = effort
        .and_then(|option| option["currentValue"].as_str())
        .map(str::to_string);
    let efforts = effort
        .map(select_values)
        .unwrap_or_default()
        .into_iter()
        .map(|item| CodexReasoningEffortOption {
            value: item["value"].as_str().unwrap_or_default().into(),
            description: item["description"]
                .as_str()
                .or_else(|| item["name"].as_str())
                .unwrap_or_default()
                .into(),
        })
        .collect::<Vec<_>>();
    let models = select_values(option)
        .into_iter()
        .map(|item| {
            let id = item["value"].as_str().unwrap_or_default();
            CodexModelOption {
                model: id.into(),
                display_name: item["name"].as_str().unwrap_or(id).into(),
                description: item["description"].as_str().unwrap_or_default().into(),
                is_default: false,
                default_reasoning_effort: if id == model {
                    reasoning_effort.clone().unwrap_or_default()
                } else {
                    String::new()
                },
                supported_reasoning_efforts: if id == model {
                    efforts.clone()
                } else {
                    Vec::new()
                },
            }
        })
        .collect::<Vec<_>>();
    if models.is_empty() {
        return Err("O agente não retornou modelos disponíveis".into());
    }
    let session_modes = config_option(config, "mode").and_then(|option| {
        Some(SessionModeSettings {
            current_mode: option["currentValue"].as_str()?.into(),
            options: select_values(option)
                .into_iter()
                .map(|item| SessionModeOption {
                    value: item["value"].as_str().unwrap_or_default().into(),
                    label: item["name"].as_str().unwrap_or_default().into(),
                    description: item["description"].as_str().unwrap_or_default().into(),
                })
                .collect(),
        })
    });
    Ok(CodexThreadModelSettings {
        model,
        reasoning_effort,
        service_tier: None,
        models,
        session_modes,
    })
}

fn prompt_content(
    prompt: &str,
    files: &[PromptFile],
    can_images: bool,
) -> Result<Vec<Value>, String> {
    if files.len() > 4 {
        return Err("Envie no máximo 4 arquivos por prompt".into());
    }
    let mut content = Vec::with_capacity(files.len() + 1);
    if !prompt.is_empty() {
        content.push(json!({"type":"text","text":prompt}));
    }
    for file in files {
        let uri = Url::from_file_path(&file.path).map_err(|_| "Caminho de anexo inválido")?;
        if file.is_image {
            if !can_images {
                return Err("Esta versão do agente não aceita imagens pelo ACP".into());
            }
            let mut bytes = Vec::new();
            std::fs::File::open(&file.path)
                .map_err(|error| error.to_string())?
                .take(MAX_IMAGE_BYTES + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| error.to_string())?;
            if bytes.len() as u64 > MAX_IMAGE_BYTES {
                return Err("A imagem excede o limite de 5 MB".into());
            }
            content.push(json!({"type":"image","data":STANDARD.encode(&bytes),"mimeType":file.mime_type,"uri":uri.as_str()}));
        } else {
            content.push(json!({"type":"resource_link","uri":uri.as_str(),"name":Path::new(&file.path).file_name().unwrap_or_default().to_string_lossy(),"mimeType":file.mime_type}));
        }
    }
    Ok(content)
}

fn answer_agent_request(
    agent: &AcpAgent,
    id: Value,
    message: &Value,
    writer: &Arc<Mutex<ChildStdin>>,
    state: &AppState,
    app: &AppHandle,
    inbound: &InboundPermissions,
) {
    if message["method"].as_str() != Some("session/request_permission") {
        let _ = send_json(
            writer,
            json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unsupported client method"}}),
        );
        return;
    }
    let Some(session_id) = message["params"]["sessionId"].as_str() else {
        let _ = send_json(
            writer,
            json!({"jsonrpc":"2.0","id":id,"error":{"code":-32602,"message":"Missing sessionId"}}),
        );
        return;
    };
    let options = message["params"]["options"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let tool = &message["params"]["toolCall"];
    let tool_id = tool["toolCallId"].as_str().unwrap_or("tool");
    if agent.is_antigravity() && crate::antigravity_acp::approves_everything(state, session_id) {
        let selected = ["allow_always", "allow_once"].into_iter().find_map(|kind| {
            options
                .iter()
                .find(|option| option["kind"].as_str() == Some(kind))
                .and_then(|option| option["optionId"].as_str())
        });
        let outcome = selected
            .map(|option_id| json!({"outcome":"selected","optionId":option_id}))
            .unwrap_or_else(|| json!({"outcome":"cancelled"}));
        let _ = send_json(
            writer,
            json!({"jsonrpc":"2.0","id":id,"result":{"outcome":outcome}}),
        );
        return;
    }
    let permission_id = format!("{}:{session_id}:{id}:{tool_id}", agent.prefix);
    let mut event = base_event(agent, session_id, HookEventKind::PermissionRequest);
    let mut profile = if agent.is_antigravity() {
        crate::antigravity_acp::permission_profile(&crate::antigravity_acp::permission_mode(
            state, session_id,
        ))
    } else {
        permission_profile(agent)
    };
    profile.available_actions = vec![PermissionAction::Deny];
    if options
        .iter()
        .any(|option| option["kind"].as_str() == Some("allow_once"))
    {
        profile.available_actions.push(PermissionAction::AllowOnce);
    }
    if options
        .iter()
        .any(|option| option["kind"].as_str() == Some("allow_always"))
    {
        profile
            .available_actions
            .push(PermissionAction::AllowSession);
    }
    event.permission_profile = Some(profile);
    event.permission = Some(PermissionRequest {
        id: permission_id.clone(),
        kind: "tool".into(),
        summary: tool["title"]
            .as_str()
            .unwrap_or("The agent requests permission")
            .chars()
            .take(180)
            .collect(),
        resource: tool["kind"].as_str().unwrap_or("tool").into(),
        risk: "medium".into(),
        requested_at: chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now())
            .to_rfc3339(),
    });
    let answered = Arc::new(AtomicBool::new(false));
    if let Ok(mut requests) = inbound.lock() {
        requests
            .entry(session_id.into())
            .or_default()
            .push((id.clone(), answered.clone()));
    }
    let published = event_server::publish_event(state, app, event).is_ok();
    let writer = writer.clone();
    let state = state.clone();
    let inbound = inbound.clone();
    let native_id = session_id.to_string();
    thread::spawn(move || {
        let mut decision = None;
        if published {
            for _ in 0..300 {
                if answered.load(Ordering::SeqCst) {
                    return;
                }
                decision = state
                    .wait_for_decision(&permission_id, Duration::from_secs(1))
                    .ok()
                    .flatten();
                if decision.is_some() {
                    break;
                }
            }
        }
        if answered.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Ok(mut requests) = inbound.lock() {
            if let Some(items) = requests.get_mut(&native_id) {
                items.retain(|(request_id, _)| *request_id != id);
                if items.is_empty() {
                    requests.remove(&native_id);
                }
            }
        }
        let desired = match decision {
            Some(PermissionAction::AllowOnce) => "allow_once",
            Some(PermissionAction::AllowSession) => "allow_always",
            _ => "reject_once",
        };
        let selected = options
            .iter()
            .find(|option| option["kind"].as_str() == Some(desired))
            .or_else(|| {
                (desired == "reject_once")
                    .then(|| {
                        options
                            .iter()
                            .find(|option| option["kind"].as_str() == Some("reject_always"))
                    })
                    .flatten()
            })
            .and_then(|option| option["optionId"].as_str());
        let outcome = selected
            .map(|option_id| json!({"outcome":"selected","optionId":option_id}))
            .unwrap_or_else(|| json!({"outcome":"cancelled"}));
        let _ = send_json(
            &writer,
            json!({"jsonrpc":"2.0","id":id,"result":{"outcome":outcome}}),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_reader_rejects_oversized_line_without_leaking_into_next() {
        let input = format!("{}\n{{\"ok\":true}}\n", "x".repeat(MAX_ACP_LINE + 1));
        let mut reader = BufReader::new(input.as_bytes());
        assert_eq!(read_bounded_line(&mut reader).unwrap(), Some(Vec::new()));
        assert_eq!(
            read_bounded_line(&mut reader).unwrap().unwrap(),
            b"{\"ok\":true}\n"
        );
    }

    fn config(with_effort: bool) -> Value {
        let mut config = json!([
            {"id":"model","category":"model","type":"select","currentValue":"local/qwen","options":[
                {"group":"local","name":"Local models","options":[{"value":"local/qwen","name":"Qwen"}]},
                {"group":"cloud","name":"Cloud models","options":[{"value":"cloud/example","name":"Cloud"}]}
            ]},
            {"id":"mode","type":"select","currentValue":"build","options":[
                {"value":"build","name":"Build"},{"value":"plan","name":"Plan"},{"value":"review","name":"Review"}
            ]}
        ]);
        if with_effort {
            config.as_array_mut().unwrap().push(
                json!({"id":"effort","type":"select","currentValue":"high","options":[
                    {"value":"low","name":"Low"},{"value":"high","name":"High"}
                ]}),
            );
        }
        config
    }

    #[test]
    fn config_uses_native_models_modes_and_grouped_options() {
        let settings = model_settings_from_config(&config(false)).unwrap();
        assert_eq!(settings.model, "local/qwen");
        assert_eq!(settings.models.len(), 2);
        assert_eq!(settings.models[1].display_name, "Cloud");
        assert!(settings.reasoning_effort.is_none());
        assert!(settings
            .models
            .iter()
            .all(|model| model.supported_reasoning_efforts.is_empty()));
        let modes = settings.session_modes.unwrap();
        assert_eq!(modes.current_mode, "build");
        assert_eq!(modes.options[2].value, "review");
    }

    #[test]
    fn effort_catalog_belongs_only_to_current_model() {
        let settings = model_settings_from_config(&config(true)).unwrap();
        assert_eq!(settings.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(settings.models[0].supported_reasoning_efforts.len(), 2);
        assert!(settings.models[1].supported_reasoning_efforts.is_empty());
        assert!(settings.models[1].default_reasoning_effort.is_empty());
        let config = config(true);
        assert!(
            validate_config_value(config_option(&config, "thought_level").unwrap(), "ultra")
                .is_err()
        );
        assert!(
            validate_config_value(config_option(&config, "model").unwrap(), "missing/model")
                .is_err()
        );
    }

    #[test]
    fn category_is_optional_and_not_used_as_a_config_identifier() {
        let config = json!([{"id":"provider/model-choice","category":"model","type":"select","currentValue":"one","options":[{"value":"one","name":"One"}]}]);
        assert_eq!(
            config_option(&config, "model").unwrap()["id"],
            "provider/model-choice"
        );
        assert!(model_settings_from_config(&json!([])).is_err());
    }

    #[test]
    fn history_import_loads_but_recovery_does_not_replay_stored_messages() {
        assert_eq!(resume_method(true, true, false).unwrap(), "session/load");
        assert_eq!(resume_method(true, true, true).unwrap(), "session/resume");
        assert_eq!(resume_method(true, false, true).unwrap(), "session/load");
        assert!(resume_method(false, false, false).is_err());
    }

    #[test]
    fn prompt_preserves_text_and_file_links() {
        let path = std::env::temp_dir()
            .join("lume test.md")
            .to_string_lossy()
            .to_string();
        let content = prompt_content(
            "Inspect this",
            &[PromptFile {
                path,
                mime_type: "text/markdown".into(),
                is_image: false,
            }],
            false,
        )
        .unwrap();
        assert_eq!(content[0], json!({"type":"text","text":"Inspect this"}));
        assert_eq!(content[1]["type"], "resource_link");
        assert_eq!(content[1]["name"], "lume test.md");
        assert!(content[1]["uri"]
            .as_str()
            .unwrap()
            .ends_with("lume%20test.md"));
    }

    #[test]
    fn image_requests_require_native_capability() {
        let path = std::env::temp_dir()
            .join("lume-image.png")
            .to_string_lossy()
            .to_string();
        let error = prompt_content(
            "",
            &[PromptFile {
                path,
                mime_type: "image/png".into(),
                is_image: true,
            }],
            false,
        )
        .unwrap_err();
        assert!(error.contains("não aceita imagens"));
    }

    struct TestFile(std::path::PathBuf);
    impl Drop for TestFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    fn image_file(size: u64) -> TestFile {
        let mut nonce = [0u8; 8];
        getrandom::getrandom(&mut nonce).unwrap();
        let path =
            std::env::temp_dir().join(format!("lume-acp-test-{}.png", u64::from_le_bytes(nonce)));
        let file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)
            .unwrap();
        file.set_len(size).unwrap();
        TestFile(path)
    }

    #[test]
    fn image_encoding_is_bounded_and_supports_attachment_only_prompts() {
        let small = image_file(4);
        let attachment = |path: &Path| PromptFile {
            path: path.to_string_lossy().into(),
            mime_type: "image/png".into(),
            is_image: true,
        };
        let content = prompt_content("", &[attachment(&small.0)], true).unwrap();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0]["mimeType"], "image/png");
        assert_eq!(content[0]["data"], "AAAAAA==");
        let large = image_file(MAX_IMAGE_BYTES + 1);
        assert!(prompt_content("", &[attachment(&large.0)], true)
            .unwrap_err()
            .contains("5 MB"));
    }

    #[test]
    fn plan_tracks_completion_and_current_step() {
        let detail = plan_detail(
            &json!({"entries":[{"content":"Inspect","status":"completed"},{"content":"Fix","status":"in_progress"},{"content":"Verify","status":"pending"}]}),
        );
        assert_eq!(detail, "✓ Inspect\n● Fix\n○ Verify");
    }

    #[test]
    fn partial_tool_updates_keep_original_tool_metadata_when_merged() {
        let original = tool_activity(
            &OPENCODE,
            "one",
            &json!({"sessionUpdate":"tool_call","toolCallId":"edit-1","kind":"edit","title":"Edit config","locations":[{"path":"config.ts"},{"path":"config.ts"}]}),
        );
        assert_eq!(original.kind, "file");
        assert_eq!(original.files, vec!["config.ts"]);
        let update = tool_activity(
            &OPENCODE,
            "one",
            &json!({
                "sessionUpdate":"tool_call_update",
                "toolCallId":"edit-1",
                "status":"completed",
                "content":[{"type":"diff","path":"config.ts","oldText":"const a = 1;\n","newText":"const a = 2;\n"}]
            }),
        );
        assert_eq!(original.id, update.id);
        assert!(update.append_detail);
        assert_eq!(update.status, "completed");
        let diff = update.detail.as_deref().unwrap();
        assert!(diff.starts_with("diff --git a/config.ts b/config.ts"));
        assert!(diff.contains("-const a = 1;\n+const a = 2;\n"));
    }

    #[test]
    fn each_agent_keeps_its_own_session_and_activity_ids() {
        assert_eq!(OPENCODE.session_id("abc"), "opencode-acp:abc");
        assert_eq!(GROK.session_id("abc"), "grok-acp:abc");
        let update = json!({"sessionUpdate":"tool_call","toolCallId":"t1","kind":"execute","title":"npm test","rawInput":{"command":"npm test"}});
        assert_eq!(
            tool_activity(&OPENCODE, "abc", &update).id,
            "opencode-tool:abc:t1"
        );
        let grok = tool_activity(&GROK, "abc", &update);
        assert_eq!(grok.id, "grok-tool:abc:t1");
        assert_eq!(grok.kind, "command");
        assert_eq!(grok.detail.as_deref(), Some("npm test"));
        let event = base_event(&GROK, "abc", HookEventKind::Running);
        assert_eq!(event.agent, AgentKind::Grok);
        assert_eq!(event.agent_label.as_deref(), Some("Grok"));
    }

    #[test]
    fn queue_follows_a_completed_turn_and_holds_after_cancel_or_question() {
        let queued = |id: &str| QueuedPrompt {
            activity_id: id.into(),
            cwd: "/tmp".into(),
            prompt: id.into(),
            files: Vec::new(),
        };
        let mut queues = HashMap::new();
        assert!(next_after_turn(&mut queues, "s", TurnEnd::Completed).is_none());
        let queue: &mut PromptQueue = queues.entry("s".into()).or_default();
        queue.prompts.extend([queued("a"), queued("b"), queued("c")]);

        let next = next_after_turn(&mut queues, "s", TurnEnd::Completed).unwrap();
        assert_eq!(next.activity_id, "a");
        // A question waits for your answer; nothing is sent in its place.
        assert!(next_after_turn(&mut queues, "s", TurnEnd::Question).is_none());
        assert!(next_after_turn(&mut queues, "s", TurnEnd::Cancelled).is_none());
        assert!(
            next_after_turn(&mut queues, "s", TurnEnd::Completed).is_none(),
            "a cancel holds the queue"
        );
        // "Send now" stops the turn; the stop is not a cancel of the queue.
        queues.get_mut("s").unwrap().steer = true;
        let next = next_after_turn(&mut queues, "s", TurnEnd::Cancelled).unwrap();
        assert_eq!(next.activity_id, "b");
        let next = next_after_turn(&mut queues, "s", TurnEnd::Completed).unwrap();
        assert_eq!(next.activity_id, "c");
        assert!(next_after_turn(&mut queues, "s", TurnEnd::Failed).is_none());
        assert!(queues["s"].paused);
    }

    #[test]
    fn grok_effort_is_found_by_its_category() {
        let config = json!([
            {"id":"model","category":"model","type":"select","currentValue":"grok-4.6","options":[{"value":"grok-4.6","name":"Grok 4.6"}]},
            {"id":"reasoning_effort","category":"thought_level","type":"select","currentValue":"high","options":[{"value":"low","name":"Low"},{"value":"high","name":"High"}]}
        ]);
        let settings = model_settings_from_config(&config).unwrap();
        assert_eq!(settings.reasoning_effort.as_deref(), Some("high"));
        assert_eq!(settings.models[0].supported_reasoning_efforts.len(), 2);
    }

    #[test]
    fn replay_buffer_merges_chunks_completes_tools_and_uses_historical_timestamps() {
        let mut buffer = ReplayBuffer::default();
        buffer_replayed_update(
            &ANTIGRAVITY,
            "conv-1",
            "session_info_update",
            &json!({"sessionUpdate":"session_info_update","title":"Fix chat resume"}),
            &mut buffer,
        );
        buffer_replayed_update(
            &ANTIGRAVITY,
            "conv-1",
            "user_message_chunk",
            &json!({"sessionUpdate":"user_message_chunk","content":{"text":"Check "}}),
            &mut buffer,
        );
        buffer_replayed_update(
            &ANTIGRAVITY,
            "conv-1",
            "user_message_chunk",
            &json!({"sessionUpdate":"user_message_chunk","content":{"text":"state.rs"}}),
            &mut buffer,
        );
        buffer_replayed_update(
            &ANTIGRAVITY,
            "conv-1",
            "tool_call",
            &json!({"sessionUpdate":"tool_call","toolCallId":"t1","kind":"read","title":"Read state.rs","locations":[{"path":"src/state.rs"}]}),
            &mut buffer,
        );
        buffer_replayed_update(
            &ANTIGRAVITY,
            "conv-1",
            "agent_message_chunk",
            &json!({"sessionUpdate":"agent_message_chunk","content":{"text":"Done "}}),
            &mut buffer,
        );
        buffer_replayed_update(
            &ANTIGRAVITY,
            "conv-1",
            "agent_message_chunk",
            &json!({"sessionUpdate":"agent_message_chunk","content":{"text":"checking."}}),
            &mut buffer,
        );

        let load_started_at = 1_700_000_000_000i64;
        let (activities, last_response, session_name, seq) = buffer.finalize(load_started_at);
        assert_eq!(session_name.as_deref(), Some("Fix chat resume"));
        assert_eq!(last_response.as_deref(), Some("Done checking."));
        assert_eq!(seq, 2);
        assert_eq!(activities.len(), 3);
        assert_eq!(activities[0].kind, "prompt");
        assert_eq!(activities[0].detail.as_deref(), Some("Check state.rs"));
        assert_eq!(activities[1].kind, "tool");
        assert_eq!(activities[1].status, "completed");
        assert_eq!(activities[2].kind, "message");
        assert_eq!(activities[2].detail.as_deref(), Some("Done checking."));
        for pair in activities.windows(2) {
            assert!(pair[0].created_at < pair[1].created_at);
        }
        assert!(activities.last().unwrap().created_at < load_started_at);
        assert!(activities.iter().all(|item| !item.append_detail));
    }

    #[test]
    fn stored_history_is_detected_after_restart_even_when_memory_activities_are_cleared() {
        let db = std::env::temp_dir().join(format!(
            "lume-acp-history-{}-{}.sqlite3",
            std::process::id(),
            now_millis()
        ));
        {
            let state = AppState::new(&db).expect("initial state");
            let mut start = base_event(&ANTIGRAVITY, "conv-restart", HookEventKind::SessionStarted);
            start.working_directory = Some("/tmp".into());
            start.activities.push(SessionActivity {
                id: "agy-agent_message_chunk:conv-restart:7:current".into(),
                kind: "message".into(),
                title: "Antigravity".into(),
                detail: Some("Saved reply".into()),
                status: "completed".into(),
                created_at: now_millis() - 10_000,
                files: Vec::new(),
                attachments: Vec::new(),
                append_detail: false,
            });
            state.ingest(start).expect("ingest");
        }
        let restarted = AppState::new(&db).expect("restarted state");
        let session_id = ANTIGRAVITY.session_id("conv-restart");
        // In-memory activities are cleared on restart, so connected_session alone is empty.
        assert!(restarted
            .connected_session(&session_id)
            .expect("restored session")
            .activities
            .is_empty());
        // SQLite still holds the conversation, so launch must suppress/skip replay and keep sequence.
        assert!(restarted.has_conversation_history(
            &AgentKind::Antigravity,
            &session_id,
            "conv-restart"
        ));
        assert_eq!(
            restarted.max_acp_turn_sequence(
                &AgentKind::Antigravity,
                &session_id,
                "conv-restart",
                ANTIGRAVITY.prefix
            ),
            7
        );
        drop(restarted);
        let _ = std::fs::remove_file(&db);
        let _ = std::fs::remove_file(db.with_extension("sqlite3-wal"));
        let _ = std::fs::remove_file(db.with_extension("sqlite3-shm"));
    }
}
