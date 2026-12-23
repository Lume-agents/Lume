use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
use crate::state::now_millis;
use crate::{
    domain::{
        AccessMode, AgentKind, HookEvent, HookEventKind, SessionActivity, SessionControlOrigin,
    },
    event_server,
    integrations::IntegrationKind,
    state::AppState,
};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRequest {
    pub agent: IntegrationKind,
    pub working_directory: String,
    pub resume: bool,
    pub resume_id: Option<String>,
    pub target: String,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub initial_prompt: Option<String>,
    #[serde(default)]
    pub permission_mode: Option<AccessMode>,
    #[serde(default)]
    pub approval_policy: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub reasoning_effort: Option<String>,
    #[serde(default)]
    pub fast_mode: Option<bool>,
}

#[derive(Debug, Deserialize, Serialize)]
struct TerminalPayload {
    command: String,
    arguments: Vec<String>,
    working_directory: String,
    #[serde(default)]
    retry_quick_resume: bool,
}

const QUICK_RESUME_MAX_ATTEMPTS: usize = 4;
const QUICK_RESUME_EXIT_WINDOW: Duration = Duration::from_secs(8);
static LAUNCH_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub fn launch(
    request: LaunchRequest,
    executable: &Path,
    app_data_dir: &Path,
    codex_remote: Option<&str>,
) -> Result<(), String> {
    if request.agent == IntegrationKind::OpenCode {
        return Err("OpenCode is launched through its ACP bridge, not a terminal".into());
    }
    let mut payload = payload_for(&request, codex_remote);
    if request.agent == IntegrationKind::Claude {
        add_scoped_claude_hooks(&mut payload, executable)?;
    }
    if request.target == "vscode" {
        if crate::integrations::vscode_status().configured {
            return launch_vscode(&payload, &request.agent);
        }
        return Err("Conecte o Lume Companion ao VS Code nos Ajustes".into());
    }
    if request.agent == IntegrationKind::Claude
        && request
            .initial_prompt
            .as_deref()
            .is_some_and(|prompt| !prompt.trim().is_empty())
    {
        return Err("Um prompt do Claude precisa da execução observável do Lume".into());
    }
    launch_terminal(payload, executable, app_data_dir)
}

pub fn run_terminal_payload(path: &str) -> i32 {
    let path = PathBuf::from(path);
    let payload = match fs::read_to_string(&path)
        .map_err(|error| error.to_string())
        .and_then(|value| {
            serde_json::from_str::<TerminalPayload>(&value).map_err(|error| error.to_string())
        }) {
        Ok(payload) => payload,
        Err(error) => {
            eprintln!("Não foi possível abrir a sessão do Lume: {error}");
            return 1;
        }
    };
    let _ = fs::remove_file(path);
    for attempt in 0..QUICK_RESUME_MAX_ATTEMPTS {
        let mut command = match crate::executables::command(&payload.command) {
            Ok(command) => command,
            Err(error) => {
                eprintln!("{error}");
                return 1;
            }
        };
        let started_at = Instant::now();
        match command
            .args(&payload.arguments)
            .env("LUME_MANAGED_SESSION", "1")
            .current_dir(&payload.working_directory)
            .status()
        {
            Ok(status)
                if should_retry_quick_resume(
                    payload.retry_quick_resume,
                    attempt,
                    status.code(),
                    started_at.elapsed(),
                ) =>
            {
                eprintln!("Lume: the resumed session ended during startup. Retrying…");
                thread::sleep(quick_resume_retry_delay(attempt));
            }
            Ok(status) => return status.code().unwrap_or(1),
            Err(error) => {
                eprintln!("Não foi possível iniciar {}: {error}", payload.command);
                return 1;
            }
        }
    }
    1
}

fn should_retry_quick_resume(
    enabled: bool,
    attempt: usize,
    exit_code: Option<i32>,
    elapsed: Duration,
) -> bool {
    enabled
        && attempt + 1 < QUICK_RESUME_MAX_ATTEMPTS
        && exit_code == Some(1)
        && elapsed <= QUICK_RESUME_EXIT_WINDOW
}

fn quick_resume_retry_delay(attempt: usize) -> Duration {
    Duration::from_millis(350 * (attempt as u64 + 1))
}

fn payload_for(request: &LaunchRequest, codex_remote: Option<&str>) -> TerminalPayload {
    let (command, mut arguments) = match request.agent {
        IntegrationKind::Codex => {
            let mut arguments = Vec::new();
            if let Some(remote) = codex_remote {
                arguments.extend(["--remote".into(), remote.into()]);
            }
            ("codex".to_string(), arguments)
        }
        IntegrationKind::Claude => ("claude".to_string(), Vec::new()),
        IntegrationKind::Antigravity => ("agy".to_string(), Vec::new()),
        IntegrationKind::DeepSeek => ("dsh".to_string(), vec!["--profile".into(), "tui".into()]),
        IntegrationKind::Gemini => ("gemini".to_string(), Vec::new()),
        IntegrationKind::OpenCode => ("opencode".to_string(), Vec::new()),
        IntegrationKind::Omp => ("omp".to_string(), Vec::new()),
        IntegrationKind::Grok => ("grok".to_string(), Vec::new()),
    };
    if request.agent == IntegrationKind::Omp {
        if let Some(profile) = request
            .profile
            .as_deref()
            .filter(|profile| !profile.is_empty())
        {
            arguments.extend(["--profile".into(), profile.into()]);
        }
    }
    if request.agent == IntegrationKind::Claude
        && request
            .initial_prompt
            .as_deref()
            .is_some_and(|prompt| !prompt.trim().is_empty())
    {
        arguments.push("--print".into());
    }
    apply_permission_profile(request, &mut arguments);
    if request.agent == IntegrationKind::Claude {
        if let Some(enabled) = request.fast_mode {
            arguments.extend([
                "--settings".into(),
                serde_json::json!({ "fastMode": enabled }).to_string(),
            ]);
        }
        if let Some(model) = request
            .model
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        {
            arguments.extend(["--model".into(), model.into()]);
        }
        if let Some(effort) = request
            .reasoning_effort
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        {
            arguments.extend(["--effort".into(), effort.into()]);
        }
    }
    if request.resume {
        match request.agent {
            IntegrationKind::Codex => {
                arguments.push("resume".into());
                if let Some(id) = &request.resume_id {
                    arguments.push(id.clone());
                }
            }
            IntegrationKind::Claude | IntegrationKind::Gemini | IntegrationKind::Grok => {
                arguments.push("--resume".into());
                if let Some(id) = &request.resume_id {
                    arguments.push(id.clone());
                }
            }
            IntegrationKind::Antigravity => {
                if let Some(id) = &request.resume_id {
                    arguments.extend(["--conversation".into(), id.clone()]);
                } else {
                    arguments.push("--continue".into());
                }
            }
            IntegrationKind::DeepSeek => {}
            IntegrationKind::OpenCode => {}
            IntegrationKind::Omp => {
                arguments.push("--resume".into());
                if let Some(id) = &request.resume_id {
                    arguments.push(id.clone());
                }
            }
        }
    }
    if let Some(prompt) = request
        .initial_prompt
        .as_deref()
        .map(str::trim)
        .filter(|prompt| !prompt.is_empty())
    {
        if request.agent == IntegrationKind::Antigravity {
            arguments.extend(["-i".into(), prompt.to_string()]);
        } else {
            arguments.push(prompt.to_string());
        }
    }
    TerminalPayload {
        command,
        arguments,
        working_directory: request.working_directory.clone(),
        retry_quick_resume: request.resume
            && matches!(
                request.agent,
                IntegrationKind::Codex | IntegrationKind::Claude
            ),
    }
}

/// Messages sent while a Claude prompt runs. Each one is its own `claude --print`,
/// so the queue lives here and the next one starts when the running one ends.
struct QueuedClaudePrompt {
    activity_id: String,
    prompt: String,
}

#[derive(Default)]
struct ClaudeQueue {
    prompts: std::collections::VecDeque<QueuedClaudePrompt>,
    /// After a cancel the queue waits for you instead of running on by itself.
    paused: bool,
}

/// Why a running prompt was stopped from Lume.
#[derive(Clone, Copy, PartialEq)]
pub enum ClaudeInterrupt {
    Cancel,
    /// Stopped so the next queued message can take its place.
    Steer,
}

fn claude_queues() -> &'static Mutex<HashMap<String, ClaudeQueue>> {
    static QUEUES: OnceLock<Mutex<HashMap<String, ClaudeQueue>>> = OnceLock::new();
    QUEUES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn claude_interrupts() -> &'static Mutex<HashMap<String, ClaudeInterrupt>> {
    static INTERRUPTS: OnceLock<Mutex<HashMap<String, ClaudeInterrupt>>> = OnceLock::new();
    INTERRUPTS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn queue_claude_prompt(session_id: &str, activity_id: String, prompt: String) {
    if let Ok(mut queues) = claude_queues().lock() {
        queues
            .entry(session_id.to_string())
            .or_default()
            .prompts
            .push_back(QueuedClaudePrompt {
                activity_id,
                prompt,
            });
    }
}

/// A message that must go before the ones already waiting: one sent to steer the running turn.
pub fn queue_claude_prompt_first(session_id: &str, activity_id: String, prompt: String) {
    if let Ok(mut queues) = claude_queues().lock() {
        queues
            .entry(session_id.to_string())
            .or_default()
            .prompts
            .push_front(QueuedClaudePrompt {
                activity_id,
                prompt,
            });
    }
}

/// Drops the messages waiting to be sent to a conversation that is being closed.
pub fn clear_claude_queue(session_id: &str) {
    if let Ok(mut queues) = claude_queues().lock() {
        queues.remove(session_id);
    }
}

pub fn claude_queue_len(session_id: &str) -> usize {
    claude_queues()
        .lock()
        .ok()
        .and_then(|queues| queues.get(session_id).map(|queue| queue.prompts.len()))
        .unwrap_or(0)
}

/// Records that the next exit of this session's prompt is Lume stopping it.
pub fn note_claude_interrupt(session_id: &str, kind: ClaudeInterrupt) {
    if let Ok(mut interrupts) = claude_interrupts().lock() {
        interrupts.insert(session_id.to_string(), kind);
    }
}

pub fn forget_claude_interrupt(session_id: &str) {
    if let Ok(mut interrupts) = claude_interrupts().lock() {
        interrupts.remove(session_id);
    }
}

fn take_claude_interrupt(session_id: &str) -> Option<ClaudeInterrupt> {
    claude_interrupts()
        .lock()
        .ok()
        .and_then(|mut interrupts| interrupts.remove(session_id))
}

/// Sessions with a `claude --print` prompt running, and how many.
fn claude_print_runs() -> &'static Mutex<HashMap<String, usize>> {
    static RUNS: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
    RUNS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Held for as long as a `claude --print` prompt of a session runs.
struct ClaudePrintRun(String);

impl ClaudePrintRun {
    fn begin(session_id: &str) -> Self {
        if let Ok(mut runs) = claude_print_runs().lock() {
            *runs.entry(session_id.to_string()).or_default() += 1;
        }
        Self(session_id.to_string())
    }
}

impl Drop for ClaudePrintRun {
    fn drop(&mut self) {
        if let Ok(mut runs) = claude_print_runs().lock() {
            if let Some(count) = runs.get_mut(&self.0) {
                *count = count.saturating_sub(1);
                if *count == 0 {
                    runs.remove(&self.0);
                }
            }
        }
    }
}

/// Whether a Claude process this Lume or an earlier one started is working on a turn of this conversation.
/// False means a chat that reads as running has nothing behind it: its turn ended without Lume hearing it.
pub fn claude_turn_alive(session_id: &str) -> bool {
    claude_print_runs()
        .lock()
        .is_ok_and(|runs| runs.contains_key(session_id))
        || crate::claude_session::get(session_id).is_some_and(|live| live.is_running())
        || crate::claude_survivors::is_followed(session_id)
}

/// After a cancel, the queue waits for you instead of running on by itself.
pub fn pause_claude_queue(session_id: &str) {
    set_claude_queue_paused(session_id, true);
}

/// What is behind a Lume Claude chat that reads as running.
#[derive(Debug, PartialEq)]
enum ClaudeTurnStall {
    /// No process at all: it died or was closed without its turn being reported.
    NoProcess,
    /// The process is there but idle: the turn ended and something marked the chat running again
    /// (a hook of a background task, an event that arrived late).
    IdleProcess,
}

/// A chat with nothing behind it waits this long, since its last update, before its turn is ended.
const STALLED_TURN_GRACE_MS: i64 = 30_000;
/// A chat whose process is idle waits much longer: Claude may be working on its own (a background
/// task it woke up for) in a long, quiet tool call.
const IDLE_TURN_GRACE_MS: i64 = 10 * 60_000;

fn stalled_claude_turn(
    status: &crate::domain::SessionStatus,
    quiet_for_ms: i64,
    process: Option<bool>,
    print_run: bool,
    interrupt_pending: bool,
) -> Option<ClaudeTurnStall> {
    use crate::domain::SessionStatus;
    if print_run || interrupt_pending {
        return None;
    }
    match (status, process) {
        (SessionStatus::Running | SessionStatus::PermissionRequired, None)
            if quiet_for_ms >= STALLED_TURN_GRACE_MS =>
        {
            Some(ClaudeTurnStall::NoProcess)
        }
        (SessionStatus::Running, Some(false)) if quiet_for_ms >= IDLE_TURN_GRACE_MS => {
            Some(ClaudeTurnStall::IdleProcess)
        }
        _ => None,
    }
}

/// Ends the turns of Lume Claude chats that read as running with nothing working on them, so the
/// chat shows what happened and takes the next message instead of running forever.
pub fn reconcile_stalled_claude_turns(state: &AppState, app: &AppHandle) {
    static LAST_RUN: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    {
        let Ok(mut last_run) = LAST_RUN.get_or_init(|| Mutex::new(None)).lock() else {
            return;
        };
        if last_run.is_some_and(|at| at.elapsed() < Duration::from_secs(10)) {
            return;
        }
        *last_run = Some(Instant::now());
    }
    let Ok(sessions) = state.sessions() else {
        return;
    };
    let now = crate::state::now_millis();
    for session in sessions {
        if session.agent != AgentKind::ClaudeCode
            || session.control_origin != crate::domain::SessionControlOrigin::Lume
            || !matches!(
                session.source,
                crate::domain::SessionSource::Desktop | crate::domain::SessionSource::Cli
            )
            || crate::remote_sessions::is_remote(&session.id)
        {
            continue;
        }
        let Some(native_id) = session.native_session_id.as_deref() else {
            continue;
        };
        let process = crate::claude_session::get(&session.id).map(|live| live.is_running());
        // A process bound to the chat that is not Lume's (the CLI open in a terminal) is not ours to judge.
        if process.is_none() && session.process_id.is_some() {
            continue;
        }
        let print_run = claude_print_runs()
            .lock()
            .is_ok_and(|runs| runs.contains_key(&session.id));
        let reads_as_running = matches!(
            session.status,
            crate::domain::SessionStatus::Running | crate::domain::SessionStatus::PermissionRequired
        );
        // The Claude of a Lume that ended abruptly may still be working on it.
        let first_look = crate::claude_survivors::first_look(&session.id);
        if process.is_none()
            && !print_run
            && (reads_as_running || first_look)
            && crate::claude_survivors::follow(app, state, &session.id, native_id)
        {
            continue;
        }
        let stall = stalled_claude_turn(
            &session.status,
            now - session.updated_at,
            process,
            print_run,
            claude_interrupt_pending(&session.id),
        );
        match stall {
            Some(ClaudeTurnStall::NoProcess) => {
                end_stalled_claude_turn(app, state, &session.id, native_id)
            }
            // The reply, if Claude recorded one, is shown; otherwise the turn reads as ended without one.
            Some(ClaudeTurnStall::IdleProcess) => {
                settle_claude_prompt(app, state, &session.id, native_id, Ok(String::new()), true)
            }
            None => {}
        }
    }
}

/// Whether a Lume Claude chat reads as running with nothing of Lume's behind it, so a new message
/// would wait forever for a turn that already ended.
pub fn claude_turn_stalled(session: &crate::domain::AgentSession) -> bool {
    session.agent == AgentKind::ClaudeCode
        && session.control_origin == SessionControlOrigin::Lume
        && matches!(
            session.status,
            crate::domain::SessionStatus::Running | crate::domain::SessionStatus::PermissionRequired
        )
        && session.process_id.is_none()
        && !claude_interrupt_pending(&session.id)
        && !claude_turn_alive(&session.id)
        && crate::claude_session::get(&session.id).is_none()
}

/// Ends a turn whose process is gone with a notice saying so, and lets the chat take messages again.
pub fn end_stalled_claude_turn(app: &AppHandle, state: &AppState, session_id: &str, native_id: &str) {
    // The process can go away after its last reply is already in the chat (its closing result
    // never reached Lume). That turn finished; ending it with an error would put a failure under
    // the answer.
    let answered = state
        .connected_session(session_id)
        .is_ok_and(|session| turn_ended_with_reply(&session.activities));
    if answered {
        settle_claude_prompt(app, state, session_id, native_id, Ok(String::new()), true);
        return;
    }
    finish_claude_prompt(app, state, session_id, native_id, Err(STALLED_TURN_NOTICE.into()));
}

/// Shows a chat as working when the Claude behind it was started by an earlier Lume.
pub fn report_claude_working(app: &AppHandle, state: &AppState, session_id: &str, native_id: &str) {
    let _ = event_server::publish_event(state, app, claude_prompt_event(session_id, native_id));
    crate::protocol::emit_sessions_changed(app);
}

/// How long the last steps of a process that ended take to arrive from its hooks.
const LAST_STEPS_GRACE: Duration = Duration::from_millis(1_500);

/// Ends the turn of a Claude an earlier Lume left working, now that its process is gone, and lets the next message go.
pub fn finish_left_behind_claude(app: &AppHandle, state: &AppState, session_id: &str, native_id: &str) {
    if let Some(interrupt) = take_claude_interrupt(session_id) {
        follow_claude_interrupt(app, state, session_id, interrupt);
        return;
    }
    thread::sleep(LAST_STEPS_GRACE);
    let Ok(session) = state.connected_session(session_id) else {
        return;
    };
    if matches!(
        session.status,
        crate::domain::SessionStatus::Running | crate::domain::SessionStatus::PermissionRequired
    ) {
        end_stalled_claude_turn(app, state, session_id, native_id);
    } else {
        let _ = run_next_queued_claude_prompt(app, state, session_id, false);
    }
}

/// Whether the latest turn's last step is a reply from Claude, with no tool or other step after it.
fn turn_ended_with_reply(activities: &[SessionActivity]) -> bool {
    let start = activities
        .iter()
        .rposition(|activity| activity.kind == "prompt")
        .map_or(0, |index| index + 1);
    activities[start..]
        .iter()
        .rev()
        .find(|activity| activity.title != "Thinking")
        .is_some_and(|activity| {
            activity.kind == "message"
                && activity
                    .detail
                    .as_deref()
                    .is_some_and(|detail| !detail.trim().is_empty())
        })
}

const STALLED_TURN_NOTICE: &str =
    "O processo do Claude parou sem concluir a resposta. Envie a mensagem de novo para continuar.";

fn set_claude_queue_paused(session_id: &str, paused: bool) {
    if let Ok(mut queues) = claude_queues().lock() {
        if let Some(queue) = queues.get_mut(session_id) {
            queue.paused = paused;
        }
    }
}

/// Starts the next queued message. `force` is for when you ask for it: it runs even
/// when a cancel paused the queue.
pub fn run_next_queued_claude_prompt(
    app: &AppHandle,
    state: &AppState,
    session_id: &str,
    force: bool,
) -> Result<bool, String> {
    let next = {
        let mut queues = claude_queues()
            .lock()
            .map_err(|_| "Could not read the Claude queue".to_string())?;
        let Some(queue) = queues.get_mut(session_id) else {
            return Ok(false);
        };
        if queue.paused && !force {
            return Ok(false);
        }
        queue.paused = false;
        queue.prompts.pop_front()
    };
    let Some(next) = next else {
        return Ok(false);
    };
    let started = (|| {
        let session = state.connected_session(session_id)?;
        let (request, permission_mode) =
            crate::control::claude_launch_request(state, &session, &next.prompt)?;
        state.promote_queued_prompt_activity(session_id, &next.activity_id)?;
        state.mark_prompt_started(session_id)?;
        launch_claude_prompt(
            request,
            app.clone(),
            state.clone(),
            session_id.to_string(),
            permission_mode,
        )
    })();
    if let Err(error) = started {
        let _ = state.mark_queued_prompt_needs_attention(session_id, &next.activity_id);
        // The session may already read as running; report the failure so it does not stay so.
        if let Some(native_id) = state
            .connected_session(session_id)
            .ok()
            .and_then(|session| session.native_session_id)
        {
            let mut event = claude_prompt_event(session_id, &native_id);
            event.event = HookEventKind::Failed;
            event.status_label = Some(error.chars().take(240).collect());
            event.activity = Some(claude_error_activity(&native_id, &error));
            let _ = event_server::publish_event(state, app, event);
        }
        crate::protocol::emit_sessions_changed(app);
        return Err(error);
    }
    crate::protocol::emit_sessions_changed(app);
    Ok(true)
}

/// Prompts Lume has handed to Claude that have not finished yet.
static CLAUDE_PROMPTS_IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

/// Whether a Claude prompt is running. Background probes (usage, MCP status) stay out of its way: each is a
/// `claude` process too, and two of them starting together can fight over the account's token refresh.
pub fn claude_prompt_in_flight() -> bool {
    CLAUDE_PROMPTS_IN_FLIGHT.load(Ordering::SeqCst) > 0
}

pub(crate) struct InFlight;

impl InFlight {
    pub(crate) fn begin() -> Self {
        CLAUDE_PROMPTS_IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

impl Drop for InFlight {
    fn drop(&mut self) {
        CLAUDE_PROMPTS_IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Claude's own message when two of its processes refresh the login at the same moment. It passes by itself.
const OAUTH_COLLISION: &str = "failed to refresh oauth token";
const OAUTH_RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(1_500), Duration::from_millis(4_000)];

/// How long the output may keep arriving after Claude exited.
const EXIT_OUTPUT_DRAIN: Duration = Duration::from_secs(2);

/// Waits for the process to exit, not for its output to close: a command the agent left running
/// (a dev server, a `&` job) inherits the output and would otherwise hold the turn open forever.
fn wait_for_exit_output(mut child: Child) -> std::io::Result<std::process::Output> {
    use std::io::Read;
    fn drain(pipe: Option<impl Read + Send + 'static>) -> std::sync::mpsc::Receiver<Vec<u8>> {
        let (sender, receiver) = std::sync::mpsc::channel();
        if let Some(mut pipe) = pipe {
            let _ = thread::Builder::new()
                .name("lume-claude-output".into())
                .spawn(move || {
                    let mut buffer = [0u8; 8192];
                    while let Ok(read) = pipe.read(&mut buffer) {
                        if read == 0 || sender.send(buffer[..read].to_vec()).is_err() {
                            break;
                        }
                    }
                });
        }
        receiver
    }
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let status = child.wait()?;
    let deadline = Instant::now() + EXIT_OUTPUT_DRAIN;
    let collect = |receiver: std::sync::mpsc::Receiver<Vec<u8>>| {
        let mut bytes = Vec::new();
        while let Ok(chunk) =
            receiver.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        {
            bytes.extend(chunk);
        }
        bytes
    };
    let stdout = collect(stdout);
    let stderr = collect(stderr);
    Ok(std::process::Output { status, stdout, stderr })
}

fn is_oauth_collision(output: &std::process::Output) -> bool {
    [&output.stdout, &output.stderr]
        .into_iter()
        .any(|bytes| String::from_utf8_lossy(bytes).to_lowercase().contains(OAUTH_COLLISION))
}

pub(crate) fn claude_interrupt_pending(session_id: &str) -> bool {
    claude_interrupts().lock().map(|interrupts| interrupts.contains_key(session_id)).unwrap_or(false)
}

fn spawn_claude_prompt(payload: &TerminalPayload) -> Result<Child, String> {
    let mut command = crate::executables::command(&payload.command)?;
    command
        .args(&payload.arguments)
        .env("LUME_MANAGED_SESSION", "1")
        .env("LUME_CLAUDE_PROMPT_CAPTURE", "1")
        .current_dir(&payload.working_directory)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
        .spawn()
        .map_err(|error| format!("Não foi possível iniciar o Claude: {error}"))
}

pub fn launch_claude_prompt(
    request: LaunchRequest,
    app: AppHandle,
    state: AppState,
    session_id: String,
    permission_mode: Option<String>,
) -> Result<(), String> {
    let native_id = request
        .resume_id
        .clone()
        .ok_or("A sessão Claude não informou o ID para retomada")?;
    if crate::integrations::claude_session_open_interactively(&native_id) {
        return Err("Esta conversa do Claude está aberta no terminal. Envie a mensagem por lá ou feche o terminal para continuar pelo Lume.".into());
    }
    if crate::claude_survivors::is_followed(&session_id) {
        return Err("O Claude que já estava nesta conversa ainda está trabalhando. Espere ele terminar ou pare a tarefa.".into());
    }
    // A stop that raced the previous run's exit must not be taken for this run's.
    forget_claude_interrupt(&session_id);
    if crate::claude_session::enabled() {
        return launch_claude_stream_prompt(
            request,
            app,
            state,
            session_id,
            permission_mode,
            native_id,
        );
    }
    launch_claude_print_prompt(request, app, state, session_id, permission_mode, native_id)
}

/// The command line of a Claude prompt in the chosen mode, with Lume's hooks.
fn claude_prompt_payload(
    request: &LaunchRequest,
    permission_mode: Option<&str>,
    native_id: &str,
) -> Result<TerminalPayload, String> {
    let mut payload = payload_for(request, None);
    if let Some(mode) = permission_mode {
        apply_claude_permission_mode(&mut payload.arguments, mode);
    }
    if !crate::integrations::claude_transcript_can_resume(native_id) {
        start_claude_session_with_id(&mut payload.arguments, native_id);
    }
    add_scoped_claude_hooks(&mut payload, &crate::integrations::lume_executable()?)?;
    Ok(payload)
}

/// Sends the message to the conversation's long-lived process, starting one when there is none or
/// its flags changed while idle. A process that cannot start falls back to one `claude --print`.
fn launch_claude_stream_prompt(
    request: LaunchRequest,
    app: AppHandle,
    state: AppState,
    session_id: String,
    permission_mode: Option<String>,
    native_id: String,
) -> Result<(), String> {
    let prompt = request
        .initial_prompt
        .as_deref()
        .map(str::trim)
        .filter(|prompt| !prompt.is_empty())
        .ok_or("Mensagem vazia")?
        .to_string();
    let mut bare = request.clone();
    bare.initial_prompt = None;
    let payload = claude_prompt_payload(&bare, permission_mode.as_deref(), &native_id)?;
    let signature = crate::claude_session::signature(&payload.arguments);
    if let Some(live) = crate::claude_session::get(&session_id) {
        // A changed model or mode needs a new process, unless a turn is running: then the
        // message joins it and the change applies to the next process. With a background task still
        // running the process itself takes the change, so Claude hears when the task ends.
        if live.matches(&signature)
            || live.is_running()
            || (live.has_background_work() && live.adopt(&signature))
        {
            return live.send_prompt(&prompt);
        }
        crate::claude_session::close(&session_id);
    }
    let mut command = crate::executables::command(&payload.command)?;
    command
        .args(crate::claude_session::stream_arguments(&payload.arguments))
        .env("LUME_MANAGED_SESSION", "1")
        .env("LUME_CLAUDE_PROMPT_CAPTURE", "1")
        .env("LUME_CLAUDE_STREAM", "1")
        .current_dir(&payload.working_directory);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let events = std::sync::Arc::new(ClaudeStreamEvents {
        app: app.clone(),
        state: state.clone(),
        session_id: session_id.clone(),
        native_id: native_id.clone(),
        permission_mode: permission_mode.clone(),
        fallback: Mutex::new(Some((request.clone(), permission_mode.clone()))),
    });
    let live = match crate::claude_session::Live::start(command, signature, events) {
        Ok(live) => live,
        Err(_) => {
            return launch_claude_print_prompt(
                request,
                app,
                state,
                session_id,
                permission_mode,
                native_id,
            )
        }
    };
    crate::claude_session::insert(&session_id, live.clone());
    live.send_prompt(&prompt)
}

/// Turns the long-lived process's output into session events.
struct ClaudeStreamEvents {
    app: AppHandle,
    state: AppState,
    session_id: String,
    native_id: String,
    permission_mode: Option<String>,
    /// The first message, sent through `claude --print` instead if the process never starts.
    fallback: Mutex<Option<(LaunchRequest, Option<String>)>>,
}

impl ClaudeStreamEvents {
    fn started(&self) {
        if let Ok(mut fallback) = self.fallback.lock() {
            fallback.take();
        }
    }
}

impl crate::claude_session::SessionEvents for ClaudeStreamEvents {
    fn turn_finished(
        &self,
        _live: &std::sync::Arc<crate::claude_session::Live>,
        is_error: bool,
        text: Option<String>,
    ) {
        self.started();
        if let Some(interrupt) = take_claude_interrupt(&self.session_id) {
            follow_claude_interrupt(&self.app, &self.state, &self.session_id, interrupt);
            return;
        }
        let outcome = if is_error {
            Err(text.unwrap_or_else(|| "Claude encerrou o turno com erro".into()))
        } else {
            Ok(text.unwrap_or_default())
        };
        finish_claude_prompt(
            &self.app,
            &self.state,
            &self.session_id,
            &self.native_id,
            outcome,
        );
    }

    fn control_request(
        &self,
        live: &std::sync::Arc<crate::claude_session::Live>,
        id: String,
        request: serde_json::Value,
    ) {
        self.started();
        let (app, state, live) = (self.app.clone(), self.state.clone(), live.clone());
        let (session_id, native_id, mode) = (
            self.session_id.clone(),
            self.native_id.clone(),
            live.permission_mode().or_else(|| self.permission_mode.clone()),
        );
        // Each request waits on you, so it gets its own thread and the output keeps flowing.
        let _ = thread::Builder::new()
            .name("lume-claude-permission".into())
            .spawn(move || {
                let response = if request.get("subtype").and_then(serde_json::Value::as_str)
                    == Some("can_use_tool")
                {
                    crate::claude_permissions::answer_can_use_tool(
                        &app,
                        &state,
                        &session_id,
                        &native_id,
                        mode.as_deref(),
                        &request,
                    )
                } else {
                    crate::claude_session::deny("Lume does not answer this request")
                };
                let _ = live.respond(&id, response);
            });
    }

    fn exited(
        &self,
        live: &std::sync::Arc<crate::claude_session::Live>,
        exit: crate::claude_session::Exit,
    ) {
        crate::claude_session::remove(&self.session_id, live);
        let fallback = self
            .fallback
            .lock()
            .ok()
            .and_then(|mut fallback| fallback.take());
        if exit.by_lume {
            return;
        }
        if let (false, Some((request, permission_mode))) = (exit.started, fallback) {
            // Streaming did not start (an older CLI, a login race): run this message the old way.
            if launch_claude_print_prompt(
                request,
                self.app.clone(),
                self.state.clone(),
                self.session_id.clone(),
                permission_mode,
                self.native_id.clone(),
            )
            .is_ok()
            {
                return;
            }
        }
        if let Some(interrupt) = take_claude_interrupt(&self.session_id) {
            follow_claude_interrupt(&self.app, &self.state, &self.session_id, interrupt);
            return;
        }
        let detail = claude_exit_notice(&exit);
        if exit.was_running || !exit.started {
            finish_claude_prompt(
                &self.app,
                &self.state,
                &self.session_id,
                &self.native_id,
                Err(detail),
            );
        } else {
            // Idle, so no turn fails; the notice says the next message starts a new process.
            let mut event = claude_prompt_event(&self.session_id, &self.native_id);
            event.event = HookEventKind::Activity;
            event.activity = Some(claude_error_activity(&self.native_id, &detail));
            let _ = event_server::publish_event(&self.state, &self.app, event);
        }
    }
}

/// The chat notice for a Claude process that ended without Lume asking it to.
fn claude_exit_notice(exit: &crate::claude_session::Exit) -> String {
    let code = exit
        .code
        .map_or_else(|| "no exit code".to_string(), |code| format!("exit code {code}"));
    let mut notice = format!("Claude process ended unexpectedly ({code})");
    if !exit.stderr.is_empty() {
        notice.push_str(": ");
        notice.push_str(&exit.stderr.chars().take(2 * 1024).collect::<String>());
    }
    notice
}

/// After Lume stopped a prompt: a cancel pauses the queue; a steer moves on.
fn follow_claude_interrupt(
    app: &AppHandle,
    state: &AppState,
    session_id: &str,
    interrupt: ClaudeInterrupt,
) {
    match interrupt {
        ClaudeInterrupt::Cancel => set_claude_queue_paused(session_id, true),
        ClaudeInterrupt::Steer => {
            let _ = run_next_queued_claude_prompt(app, state, session_id, true);
        }
    }
}

/// Reports how a prompt ended and starts the next queued one. `Ok` carries Claude's reply.
fn finish_claude_prompt(
    app: &AppHandle,
    state: &AppState,
    session_id: &str,
    native_id: &str,
    outcome: Result<String, String>,
) {
    settle_claude_prompt(app, state, session_id, native_id, outcome, false);
}

/// How long an empty result waits for Claude to keep going before the turn reads as failed.
const EMPTY_RESULT_GRACE: Duration = Duration::from_secs(5);

/// Gives Claude a moment after an empty result: if it starts working again, that turn's own result
/// ends it; otherwise the turn ends now, with the reply if one was recorded meanwhile.
fn defer_empty_claude_result(app: &AppHandle, state: &AppState, session_id: &str, native_id: &str) {
    let last_prompt = |state: &AppState, session_id: &str| {
        state.connected_session(session_id).ok().and_then(|session| {
            session
                .activities
                .iter()
                .rposition(|activity| activity.kind == "prompt")
                .map(|index| session.activities[index].id.clone())
        })
    };
    let prompt = last_prompt(state, session_id);
    let (app, state) = (app.clone(), state.clone());
    let (session_id, native_id) = (session_id.to_string(), native_id.to_string());
    let _ = thread::Builder::new()
        .name("lume-claude-empty-result".into())
        .spawn(move || {
            thread::sleep(EMPTY_RESULT_GRACE);
            if crate::claude_session::get(&session_id).is_some_and(|live| live.is_running()) {
                return;
            }
            let still_this_turn = state.connected_session(&session_id).is_ok_and(|session| {
                matches!(
                    session.status,
                    crate::domain::SessionStatus::Running
                        | crate::domain::SessionStatus::PermissionRequired
                )
            }) && last_prompt(&state, &session_id) == prompt;
            if still_this_turn {
                settle_claude_prompt(&app, &state, &session_id, &native_id, Ok(String::new()), true);
            }
        });
}

/// `settled`: the grace after an empty result already ran, so an empty turn now fails.
fn settle_claude_prompt(
    app: &AppHandle,
    state: &AppState,
    session_id: &str,
    native_id: &str,
    outcome: Result<String, String>,
    settled: bool,
) {
    let mut event = claude_prompt_event(session_id, native_id);
    match outcome {
        Ok(response) => {
            let response = response.trim().chars().take(32 * 1024).collect::<String>();
            if response.is_empty() {
                let recorded_response = state
                    .connected_session(session_id)
                    .ok()
                    .and_then(|session| current_claude_reply(&session.activities, None));
                if let Some(recorded_response) = recorded_response {
                    event.event = HookEventKind::Completed;
                    event.last_response = Some(recorded_response);
                } else if state
                    .connected_session(session_id)
                    .is_ok_and(|session| turn_was_compaction(&session.activities))
                {
                    // Compacting answers with a notice, not a message: nothing went wrong.
                    event.event = HookEventKind::Completed;
                    event.status_label = Some("Contexto compactado".into());
                } else if !settled {
                    // An empty result can belong to something Claude ran on its own (a background
                    // task notice) that took your message along: the reply comes right after it.
                    defer_empty_claude_result(app, state, session_id, native_id);
                    return;
                } else {
                    event.event = HookEventKind::Failed;
                    let detail = "Claude terminou sem enviar uma resposta";
                    event.status_label = Some(detail.into());
                    event.activity = Some(claude_error_activity(native_id, detail));
                }
            } else {
                event.event = HookEventKind::Completed;
                event.last_response = Some(response.clone());
                let already_recorded = state
                    .connected_session(session_id)
                    .ok()
                    .and_then(|session| current_claude_reply(&session.activities, Some(&response)))
                    .is_some();
                if !already_recorded {
                    event.activity = Some(SessionActivity {
                        id: format!(
                            "claude:{native_id}:managed-response:{}",
                            crate::state::now_millis()
                        ),
                        kind: "message".into(),
                        title: "Resposta do agente".into(),
                        detail: Some(response),
                        status: "completed".into(),
                        created_at: crate::state::now_millis(),
                        files: Vec::new(),
                        attachments: Vec::new(),
                        append_detail: false,
                    });
                }
            }
        }
        Err(detail) => {
            event.event = HookEventKind::Failed;
            event.status_label = Some(detail.chars().take(240).collect());
            event.activity = Some(claude_error_activity(native_id, &detail));
        }
    }
    let failed = matches!(event.event, HookEventKind::Failed);
    let _ = event_server::publish_event(state, app, event);
    // The next queued message follows a prompt that finished; after a failure
    // the queue waits, so one error does not send everything behind it.
    if failed {
        set_claude_queue_paused(session_id, true);
    } else {
        let _ = run_next_queued_claude_prompt(app, state, session_id, false);
    }
}

/// One `claude --print` per message: the fallback when streaming is off or cannot start.
fn launch_claude_print_prompt(
    request: LaunchRequest,
    app: AppHandle,
    state: AppState,
    session_id: String,
    permission_mode: Option<String>,
    native_id: String,
) -> Result<(), String> {
    let payload = claude_prompt_payload(&request, permission_mode.as_deref(), &native_id)?;
    let child = spawn_claude_prompt(&payload)?;
    let in_flight = InFlight::begin();
    let print_run = ClaudePrintRun::begin(&session_id);
    thread::Builder::new()
        .name("lume-claude-prompt".into())
        .spawn(move || {
            let _in_flight = in_flight;
            let _print_run = print_run;
            let mut child = child;
            let mut _owned = crate::claude_control::OwnedProcess::new(child.id());
            let mut retries = OAUTH_RETRY_DELAYS.iter();
            // Two Claude processes refreshing the login together make one of them fail with a message that says
            // to retry in a minute. Retrying right away succeeds, so the person never sees it.
            let output = loop {
                let output = wait_for_exit_output(child);
                let collided = output.as_ref().is_ok_and(is_oauth_collision);
                let Some(delay) = retries.next().filter(|_| collided && !claude_interrupt_pending(&session_id)) else {
                    break output;
                };
                thread::sleep(*delay);
                match spawn_claude_prompt(&payload) {
                    Ok(next) => {
                        _owned = crate::claude_control::OwnedProcess::new(next.id());
                        child = next;
                    }
                    Err(_) => break output,
                }
            };
            // Lume stopped this prompt: it is already marked as interrupted, so the
            // process dying is not a failure.
            if let Some(interrupt) = take_claude_interrupt(&session_id) {
                follow_claude_interrupt(&app, &state, &session_id, interrupt);
                return;
            }
            let outcome = match output {
                Ok(output) if output.status.success() => {
                    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
                }
                Ok(output) => {
                    let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
                    Err(if detail.is_empty() {
                        format!("Claude encerrou com código {}", output.status)
                    } else {
                        detail
                    })
                }
                Err(error) => Err(format!("Falha ao aguardar o Claude: {error}")),
            };
            finish_claude_prompt(&app, &state, &session_id, &native_id, outcome);
        })
        .map_err(|error| error.to_string())?;
    Ok(())
}

// O Claude só grava o transcript após a primeira mensagem, então uma sessão aberta
// sem prompt ainda não pode ser retomada; criamos a conversa com o mesmo ID.
fn start_claude_session_with_id(arguments: &mut Vec<String>, native_id: &str) {
    if let Some(index) = arguments
        .windows(2)
        .position(|pair| pair[0] == "--resume" && pair[1] == native_id)
    {
        arguments[index] = "--session-id".into();
    } else if !arguments.iter().any(|argument| argument == "--session-id") {
        let insert_at = if arguments
            .first()
            .is_some_and(|argument| argument == "--print")
        {
            1
        } else {
            0
        };
        arguments.splice(
            insert_at..insert_at,
            ["--session-id".into(), native_id.into()],
        );
    }
}

/// Runs the prompt in the chosen mode, replacing whatever the profile put there.
fn apply_claude_permission_mode(arguments: &mut Vec<String>, mode: &str) {
    let mut index = 0;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--permission-mode" => {
                arguments.drain(index..(index + 2).min(arguments.len()));
            }
            "--allow-dangerously-skip-permissions" => {
                arguments.remove(index);
            }
            _ => index += 1,
        }
    }
    let mut flags = Vec::new();
    if mode == "bypassPermissions" {
        flags.push("--allow-dangerously-skip-permissions".to_string());
    }
    flags.extend(["--permission-mode".into(), mode.to_string()]);
    arguments.splice(0..0, flags);
}

/// Whether the latest turn is a `/compact`: its prompt says so, or Claude already recorded the compaction.
fn turn_was_compaction(activities: &[SessionActivity]) -> bool {
    let Some(index) = activities.iter().rposition(|activity| activity.kind == "prompt") else {
        return false;
    };
    let command = activities[index].detail.as_deref().unwrap_or_default().trim();
    let is_compact_prompt = command == "/compact" || command.starts_with("/compact ");
    is_compact_prompt || activities[index + 1..].iter().any(|activity| activity.kind == "compact")
}

fn current_claude_reply(activities: &[SessionActivity], response: Option<&str>) -> Option<String> {
    let last_prompt = activities
        .iter()
        .rposition(|activity| activity.kind == "prompt")
        .map_or(activities.len(), |index| index + 1);
    activities[last_prompt..]
        .iter()
        .rev()
        .find(|activity| {
            activity.kind == "message"
                && activity.title != "Thinking"
                && response.is_none_or(|expected| {
                    activity.detail.as_deref().map(str::trim) == Some(expected.trim())
                })
        })
        .and_then(|activity| activity.detail.clone())
}

fn claude_error_activity(native_id: &str, detail: &str) -> SessionActivity {
    SessionActivity {
        id: format!(
            "claude:{native_id}:managed-error:{}",
            crate::state::now_millis()
        ),
        kind: "error".into(),
        title: "Erro do Claude".into(),
        detail: Some(detail.chars().take(16 * 1024).collect()),
        status: "failed".into(),
        created_at: crate::state::now_millis(),
        files: Vec::new(),
        attachments: Vec::new(),
        append_detail: false,
    }
}

fn add_scoped_claude_hooks(payload: &mut TerminalPayload, executable: &Path) -> Result<(), String> {
    if let Some(settings) = crate::integrations::managed_claude_hook_settings(
        &executable.to_string_lossy(),
        &payload.working_directory,
    )? {
        merge_claude_settings(&mut payload.arguments, &settings)?;
    }
    Ok(())
}

fn merge_claude_settings(arguments: &mut Vec<String>, incoming: &str) -> Result<(), String> {
    let incoming = serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(incoming)
        .map_err(|error| format!("Claude returned invalid Lume settings: {error}"))?;
    if let Some(index) = arguments
        .iter()
        .position(|argument| argument == "--settings")
    {
        let existing = arguments
            .get(index + 1)
            .ok_or("Claude settings are missing their value")?;
        let mut merged =
            serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(existing)
                .map_err(|error| format!("Claude settings are invalid: {error}"))?;
        merged.extend(incoming);
        arguments[index + 1] = serde_json::Value::Object(merged).to_string();
    } else {
        arguments.splice(
            0..0,
            [
                "--settings".into(),
                serde_json::Value::Object(incoming).to_string(),
            ],
        );
    }
    Ok(())
}

fn claude_prompt_event(session_id: &str, native_id: &str) -> HookEvent {
    HookEvent {
        event: HookEventKind::Running,
        session_id: session_id.into(),
        agent: AgentKind::ClaudeCode,
        agent_label: Some("Claude Code".into()),
        session_name: None,
        project: None,
        source: None,
        source_app: None,
        control_origin: SessionControlOrigin::Lume,
        status_label: None,
        started_at: None,
        process_id: None,
        native_session_id: Some(native_id.into()),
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

fn apply_permission_profile(request: &LaunchRequest, arguments: &mut Vec<String>) {
    match request.agent {
        IntegrationKind::Codex => {
            if let Some(mode) = request.permission_mode.as_ref() {
                let sandbox = match mode {
                    AccessMode::ReadOnly | AccessMode::Plan => Some("read-only"),
                    AccessMode::WorkspaceWrite => Some("workspace-write"),
                    AccessMode::FullAccess => Some("danger-full-access"),
                    AccessMode::Custom => None,
                };
                if let Some(sandbox) = sandbox {
                    arguments.extend(["--sandbox".into(), sandbox.into()]);
                }
            }
            if matches!(
                request.approval_policy.as_deref(),
                Some("untrusted" | "on-request" | "never")
            ) {
                arguments.extend([
                    "--ask-for-approval".into(),
                    request.approval_policy.clone().unwrap_or_default(),
                ]);
            }
        }
        IntegrationKind::Claude => {
            let mode = match request.permission_mode.as_ref() {
                Some(AccessMode::Plan | AccessMode::ReadOnly) => Some("plan"),
                Some(AccessMode::WorkspaceWrite) => Some("acceptEdits"),
                Some(AccessMode::FullAccess) => Some("bypassPermissions"),
                Some(AccessMode::Custom) | None => None,
            };
            if let Some(mode) = mode {
                if mode == "bypassPermissions" {
                    arguments.push("--allow-dangerously-skip-permissions".into());
                }
                arguments.extend(["--permission-mode".into(), mode.into()]);
            }
        }
        IntegrationKind::Antigravity
        | IntegrationKind::OpenCode
        | IntegrationKind::Grok
        | IntegrationKind::DeepSeek
        | IntegrationKind::Gemini
        | IntegrationKind::Omp => {}
    }
}

#[cfg(target_os = "linux")]
fn launch_terminal(
    payload: TerminalPayload,
    executable: &Path,
    app_data_dir: &Path,
) -> Result<(), String> {
    let payload_path = persist_terminal_payload(&payload, app_data_dir)?;
    let id = payload_path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("session");
    let launches = app_data_dir.join("launches");
    let desktop_path = launches.join(format!("{id}.desktop"));
    let desktop = format!(
        "[Desktop Entry]\nType=Application\nName=Lume session\nExec=\"{}\" terminal-run \"{}\"\nTerminal=true\nNoDisplay=true\n",
        desktop_escape(executable),
        desktop_escape(&payload_path)
    );
    let launched = fs::write(&desktop_path, desktop)
        .map_err(|error| error.to_string())
        .and_then(|()| {
            Command::new("gio")
                .arg("launch")
                .arg(&desktop_path)
                .spawn()
                .map(|_| ())
                .map_err(|error| format!("Não foi possível abrir o terminal: {error}"))
        });
    if launched.is_err() {
        discard_launch_files(&[&payload_path, &desktop_path]);
    }
    launched
}

#[cfg(target_os = "windows")]
fn launch_terminal(
    payload: TerminalPayload,
    executable: &Path,
    app_data_dir: &Path,
) -> Result<(), String> {
    let payload_path = persist_terminal_payload(&payload, app_data_dir)?;
    let launched = if command_available("wt.exe") {
        Command::new("wt.exe")
            .args(windows_terminal_arguments(
                executable,
                &payload_path,
                &payload.working_directory,
            ))
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    } else {
        use std::os::windows::process::CommandExt;

        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        Command::new("cmd.exe")
            .args(["/D", "/K"])
            .arg(executable)
            .arg("terminal-run")
            .arg(&payload_path)
            .current_dir(&payload.working_directory)
            .creation_flags(CREATE_NEW_CONSOLE)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Não foi possível abrir o Prompt de Comando: {error}"))
    };
    if launched.is_err() {
        discard_launch_files(&[&payload_path]);
    }
    launched
}

#[cfg(any(target_os = "windows", test))]
fn windows_terminal_arguments(
    executable: &Path,
    payload_path: &Path,
    working_directory: &str,
) -> Vec<String> {
    vec![
        "-w".into(),
        "-1".into(),
        "new-tab".into(),
        "-d".into(),
        working_directory.into(),
        executable.to_string_lossy().into_owned(),
        "terminal-run".into(),
        payload_path.to_string_lossy().into_owned(),
    ]
}

#[cfg(target_os = "macos")]
fn launch_terminal(
    payload: TerminalPayload,
    executable: &Path,
    app_data_dir: &Path,
) -> Result<(), String> {
    let payload_path = persist_terminal_payload(&payload, app_data_dir)?;
    let script = terminal_app_script(executable, &payload_path, &payload.working_directory);
    let opened = Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .output()
        .map_err(|error| format!("Não foi possível abrir o Terminal.app: {error}"))
        .and_then(|output| {
            if output.status.success() {
                return Ok(());
            }
            Err(terminal_app_error(&String::from_utf8_lossy(&output.stderr)))
        });
    if opened.is_err() {
        discard_launch_files(&[&payload_path]);
    }
    opened
}

#[cfg(target_os = "macos")]
pub fn open_automation_settings() -> Result<(), String> {
    let status = Command::new("/usr/bin/open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Automation")
        .status()
        .map_err(|error| format!("Não foi possível abrir os Ajustes do Sistema: {error}"))?;
    if !status.success() {
        return Err("Não foi possível abrir os Ajustes do Sistema".into());
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn open_automation_settings() -> Result<(), String> {
    Err("Os ajustes de Automação só existem no macOS".into())
}

#[cfg(target_os = "macos")]
fn terminal_app_script(executable: &Path, payload_path: &Path, working_directory: &str) -> String {
    let shell_command = format!(
        "cd -- {} && exec {} terminal-run {}",
        shell_quote(working_directory),
        shell_quote(&executable.to_string_lossy()),
        shell_quote(&payload_path.to_string_lossy()),
    );
    format!(
        "with timeout of 30 seconds\ntell application \"Terminal\"\ndo script {}\nactivate\nend tell\nend timeout",
        applescript_string(&shell_command),
    )
}

/// Prefix the UI recognizes to offer a shortcut to the Automation settings.
#[cfg(target_os = "macos")]
const MACOS_AUTOMATION_REQUIRED: &str = "MACOS_AUTOMATION_REQUIRED:";

#[cfg(target_os = "macos")]
fn terminal_app_error(stderr: &str) -> String {
    // -1743: Automation denied. -1712: the consent prompt outlived the script timeout.
    if stderr.contains("(-1743)") {
        return format!("{MACOS_AUTOMATION_REQUIRED}Permita que o Lume controle o Terminal em Ajustes do Sistema → Privacidade e Segurança → Automação.");
    }
    if stderr.contains("(-1712)") {
        return "O macOS pediu permissão para o Lume controlar o Terminal. Responda ao pedido e tente de novo.".into();
    }
    format!("Não foi possível abrir o Terminal.app: {}", stderr.trim())
}

#[cfg(target_os = "macos")]
fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(target_os = "macos")]
fn applescript_string(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\r', "\\r")
            .replace('\n', "\\n"),
    )
}

/// A launch payload carries the first prompt and the session id, so one that nobody read must not stay.
const LAUNCH_PAYLOAD_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
/// The Linux `.desktop` entry is only needed while `gio launch` starts the terminal.
const LAUNCH_DESKTOP_MAX_AGE: Duration = Duration::from_secs(60 * 60);

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn discard_launch_files(paths: &[&Path]) {
    for path in paths {
        let _ = fs::remove_file(path);
    }
}

/// Removes launch files nobody consumed: payloads older than a day and `.desktop` entries older than an hour.
pub fn sweep_stale_launches(app_data_dir: &Path) -> usize {
    sweep_launches(app_data_dir, std::time::SystemTime::now())
}

fn sweep_launches(app_data_dir: &Path, now: std::time::SystemTime) -> usize {
    let Ok(entries) = fs::read_dir(app_data_dir.join("launches")) else { return 0 };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let max_age = match path.extension().and_then(|extension| extension.to_str()) {
            Some("json") => LAUNCH_PAYLOAD_MAX_AGE,
            Some("desktop") => LAUNCH_DESKTOP_MAX_AGE,
            _ => continue,
        };
        let Ok(metadata) = entry.metadata() else { continue };
        let Ok(modified) = metadata.modified() else { continue };
        if metadata.is_file() && now.duration_since(modified).is_ok_and(|age| age > max_age) && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn persist_terminal_payload(
    payload: &TerminalPayload,
    app_data_dir: &Path,
) -> Result<PathBuf, String> {
    let launches = app_data_dir.join("launches");
    fs::create_dir_all(&launches).map_err(|error| error.to_string())?;
    sweep_stale_launches(app_data_dir);
    let sequence = LAUNCH_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let payload_path = launches.join(format!("{}-{sequence}.json", now_millis()));
    fs::write(
        &payload_path,
        serde_json::to_vec(payload).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;
    Ok(payload_path)
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
fn launch_terminal(
    _payload: TerminalPayload,
    _executable: &Path,
    _app_data_dir: &Path,
) -> Result<(), String> {
    Err("Esta plataforma ainda não possui um lançador de terminal".into())
}

fn launch_vscode(payload: &TerminalPayload, agent: &IntegrationKind) -> Result<(), String> {
    let request = serde_json::json!({
        "agent": match agent {
            IntegrationKind::Codex => "codex",
            IntegrationKind::Claude => "claude",
            IntegrationKind::Antigravity => "antigravity",
            IntegrationKind::DeepSeek => "deepseek",
            IntegrationKind::Gemini => "gemini",
            IntegrationKind::OpenCode => "opencode",
            IntegrationKind::Omp => "omp",
            IntegrationKind::Grok => "grok",
        },
        "cwd": payload.working_directory,
        "args": payload.arguments,
    });
    let encoded = percent_encode(&request.to_string());
    crate::integrations::code_command()
        .arg("--reuse-window")
        .arg(format!("vscode://tulerws.lume/session?payload={encoded}"))
        .spawn()
        .map_err(|error| format!("Não foi possível abrir o VS Code: {error}"))?;
    Ok(())
}

fn percent_encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn desktop_escape(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$")
}

#[cfg(target_os = "windows")]
fn command_available(command: &str) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    Command::new("where.exe")
        .arg(command)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|output| output.status.success())
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn a_job_left_running_does_not_hold_the_turn_open() {
        let child = std::process::Command::new("sh")
            .args(["-c", "echo reply; sleep 30 &"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let started = std::time::Instant::now();
        let output = super::wait_for_exit_output(child).unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
        assert!(output.status.success());
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "reply");
    }

    #[test]
    fn a_compact_turn_with_no_reply_is_recognized() {
        let activity = |kind: &str, detail: &str| SessionActivity {
            id: kind.into(), kind: kind.into(), title: String::new(), detail: Some(detail.into()),
            status: "completed".into(), created_at: 0, files: Vec::new(), attachments: Vec::new(), append_detail: false,
        };
        assert!(turn_was_compaction(&[activity("prompt", "oi"), activity("prompt", "/compact")]));
        assert!(turn_was_compaction(&[activity("prompt", "/compact keep the plan")]));
        assert!(turn_was_compaction(&[activity("prompt", "x"), activity("compact", "")]));
        assert!(!turn_was_compaction(&[activity("prompt", "/compact"), activity("prompt", "fix it")]));
        assert!(!turn_was_compaction(&[]));
    }

    #[test]
    fn a_turn_whose_last_step_is_a_reply_counts_as_answered() {
        let activity = |kind: &str, title: &str, detail: &str| SessionActivity {
            id: kind.into(), kind: kind.into(), title: title.into(), detail: Some(detail.into()),
            status: "completed".into(), created_at: 0, files: Vec::new(), attachments: Vec::new(), append_detail: false,
        };
        let prompt = activity("prompt", "", "fix it");
        let reply = activity("message", "Resposta do agente", "Done.");
        let tool = activity("tool", "Bash", "cargo test");
        let thinking = activity("message", "Thinking", "hmm");
        assert!(turn_ended_with_reply(&[prompt.clone(), tool.clone(), reply.clone()]));
        assert!(turn_ended_with_reply(&[prompt.clone(), reply.clone(), thinking.clone()]));
        assert!(!turn_ended_with_reply(&[prompt.clone(), reply.clone(), tool.clone()]));
        assert!(!turn_ended_with_reply(&[reply.clone(), prompt.clone()]));
        assert!(!turn_ended_with_reply(&[prompt, activity("message", "Resposta do agente", "  ")]));
    }

    #[test]
    fn an_unexpected_exit_notice_names_the_exit_code() {
        let exit = |code, stderr: &str| crate::claude_session::Exit {
            started: true,
            was_running: true,
            by_lume: false,
            code,
            stderr: stderr.into(),
        };
        assert_eq!(
            super::claude_exit_notice(&exit(Some(3), "")),
            "Claude process ended unexpectedly (exit code 3)"
        );
        assert_eq!(
            super::claude_exit_notice(&exit(None, "boom")),
            "Claude process ended unexpectedly (no exit code): boom"
        );
    }

    use super::*;

    #[test]
    fn a_chat_running_with_nothing_behind_it_is_ended_after_a_grace() {
        use crate::domain::SessionStatus::{PermissionRequired, Running, WaitingForInput};
        let long = IDLE_TURN_GRACE_MS;
        let short = STALLED_TURN_GRACE_MS;
        // The process is gone: the turn ends once the chat has been quiet for a moment.
        assert_eq!(
            stalled_claude_turn(&Running, short, None, false, false),
            Some(ClaudeTurnStall::NoProcess)
        );
        assert_eq!(
            stalled_claude_turn(&PermissionRequired, short, None, false, false),
            Some(ClaudeTurnStall::NoProcess)
        );
        assert_eq!(stalled_claude_turn(&Running, short - 1, None, false, false), None);
        // A `claude --print` run or a stop on its way is something working on it.
        assert_eq!(stalled_claude_turn(&Running, long, None, true, false), None);
        assert_eq!(stalled_claude_turn(&Running, long, None, false, true), None);
        // A process in the middle of a turn is never judged, however quiet.
        assert_eq!(stalled_claude_turn(&Running, long * 10, Some(true), false, false), None);
        // An idle process waits much longer: Claude may be working on its own.
        assert_eq!(stalled_claude_turn(&Running, short, Some(false), false, false), None);
        assert_eq!(
            stalled_claude_turn(&Running, long, Some(false), false, false),
            Some(ClaudeTurnStall::IdleProcess)
        );
        // A permission Claude asked for on its own holds the turn.
        assert_eq!(stalled_claude_turn(&PermissionRequired, long, Some(false), false, false), None);
        assert_eq!(stalled_claude_turn(&WaitingForInput, long, None, false, false), None);
    }

    #[test]
    fn a_print_run_counts_as_a_turn_until_it_ends() {
        let session = "test-print-run-session";
        assert!(!claude_turn_alive(session));
        let first = ClaudePrintRun::begin(session);
        let second = ClaudePrintRun::begin(session);
        assert!(claude_turn_alive(session));
        drop(first);
        assert!(claude_turn_alive(session), "one run is still going");
        drop(second);
        assert!(!claude_turn_alive(session));
    }

    #[test]
    fn claude_reply_must_belong_to_current_prompt() {
        let activity = |kind: &str, detail: &str| SessionActivity {
            id: format!("{kind}:{detail}"),
            kind: kind.into(),
            title: kind.into(),
            detail: Some(detail.into()),
            status: "completed".into(),
            created_at: 1,
            files: Vec::new(),
            attachments: Vec::new(),
            append_detail: false,
        };
        let mut activities = vec![
            activity("message", "resposta antiga"),
            activity("prompt", "novo"),
        ];
        assert_eq!(current_claude_reply(&activities, None), None);
        activities.push(activity("message", "resposta nova"));
        assert_eq!(
            current_claude_reply(&activities, None).as_deref(),
            Some("resposta nova")
        );
        assert_eq!(
            current_claude_reply(&activities, Some("resposta nova")).as_deref(),
            Some("resposta nova")
        );
        assert_eq!(
            current_claude_reply(&activities, Some("resposta antiga")),
            None
        );
    }

    fn request(agent: IntegrationKind, resume: bool, resume_id: Option<&str>) -> LaunchRequest {
        LaunchRequest {
            agent,
            working_directory: "/work/project".into(),
            resume,
            resume_id: resume_id.map(str::to_string),
            target: "auto".into(),
            profile: None,
            initial_prompt: None,
            permission_mode: None,
            approval_policy: None,
            model: None,
            reasoning_effort: None,
            fast_mode: None,
        }
    }

    #[test]
    fn codex_remote_is_applied_before_resume_subcommand() {
        let payload = payload_for(
            &request(IntegrationKind::Codex, true, Some("thread-id")),
            Some("ws://127.0.0.1:43131"),
        );
        assert_eq!(payload.command, "codex");
        assert_eq!(
            payload.arguments,
            vec!["--remote", "ws://127.0.0.1:43131", "resume", "thread-id"]
        );
        assert!(payload.retry_quick_resume);
    }

    #[test]
    fn claude_resume_keeps_native_cli_shape() {
        let payload = payload_for(
            &request(IntegrationKind::Claude, true, Some("session-id")),
            None,
        );
        assert_eq!(payload.command, "claude");
        assert_eq!(payload.arguments, vec!["--resume", "session-id"]);
    }

    #[test]
    fn deepseek_launches_the_configured_tui_profile() {
        let payload = payload_for(&request(IntegrationKind::DeepSeek, false, None), None);
        assert_eq!(payload.command, "dsh");
        assert_eq!(payload.arguments, vec!["--profile", "tui"]);
        assert!(!payload.retry_quick_resume);
    }

    #[test]
    fn antigravity_prompt_uses_interactive_mode_when_resuming() {
        let mut request = request(IntegrationKind::Antigravity, true, Some("conversation-id"));
        request.initial_prompt = Some("Continue a tarefa".into());

        let payload = payload_for(&request, None);

        assert_eq!(payload.command, "agy");
        assert_eq!(
            payload.arguments,
            vec![
                "--conversation",
                "conversation-id",
                "-i",
                "Continue a tarefa"
            ]
        );
    }

    #[test]
    fn antigravity_initial_prompt_keeps_a_new_cli_interactive() {
        let mut request = request(IntegrationKind::Antigravity, false, None);
        request.initial_prompt = Some("Inspecione o projeto".into());

        let payload = payload_for(&request, None);

        assert_eq!(payload.command, "agy");
        assert_eq!(payload.arguments, vec!["-i", "Inspecione o projeto"]);
    }

    #[test]
    fn quick_resume_retries_only_fast_startup_failures() {
        assert!(should_retry_quick_resume(
            true,
            0,
            Some(1),
            Duration::from_secs(1)
        ));
        assert!(!should_retry_quick_resume(
            true,
            0,
            Some(130),
            Duration::from_secs(1)
        ));
        assert!(!should_retry_quick_resume(
            true,
            QUICK_RESUME_MAX_ATTEMPTS - 1,
            Some(1),
            Duration::from_secs(1)
        ));
        assert!(!should_retry_quick_resume(
            true,
            0,
            Some(1),
            QUICK_RESUME_EXIT_WINDOW + Duration::from_millis(1)
        ));
    }

    #[test]
    fn claude_resume_applies_the_selected_model_and_effort() {
        let mut request = request(IntegrationKind::Claude, true, Some("session-id"));
        request.model = Some("sonnet".into());
        request.reasoning_effort = Some("high".into());
        let payload = payload_for(&request, None);
        assert_eq!(
            payload.arguments,
            vec![
                "--model",
                "sonnet",
                "--effort",
                "high",
                "--resume",
                "session-id"
            ]
        );
    }

    #[test]
    fn resumed_claude_session_receives_its_prompt() {
        let mut request = request(IntegrationKind::Claude, true, Some("session-id"));
        request.initial_prompt = Some("Continue a tarefa".into());
        let payload = payload_for(&request, None);
        assert_eq!(
            payload.arguments,
            vec!["--print", "--resume", "session-id", "Continue a tarefa"]
        );
    }

    #[test]
    fn claude_messages_queue_in_order_and_a_cancel_pauses_them() {
        let session = "queue-test-session";
        assert_eq!(claude_queue_len(session), 0);
        queue_claude_prompt(session, "a1".into(), "primeira".into());
        queue_claude_prompt(session, "a2".into(), "segunda".into());
        assert_eq!(claude_queue_len(session), 2);

        let take_next = |force: bool| {
            let mut queues = claude_queues().lock().unwrap();
            let queue = queues.get_mut(session).unwrap();
            if queue.paused && !force {
                return None;
            }
            queue.paused = false;
            queue.prompts.pop_front().map(|prompt| prompt.activity_id)
        };
        assert_eq!(
            take_next(false).as_deref(),
            Some("a1"),
            "runs in the order sent"
        );
        // A cancel (or a failure) holds the rest until you ask for it.
        set_claude_queue_paused(session, true);
        assert_eq!(take_next(false), None);
        assert_eq!(claude_queue_len(session), 1, "nothing is lost while paused");
        assert_eq!(
            take_next(true).as_deref(),
            Some("a2"),
            "send now overrides the pause"
        );
        assert_eq!(claude_queue_len(session), 0);
        claude_queues().lock().unwrap().remove(session);
    }

    #[test]
    fn a_stop_from_lume_is_remembered_once() {
        let session = "interrupt-test-session";
        assert!(take_claude_interrupt(session).is_none());
        note_claude_interrupt(session, ClaudeInterrupt::Steer);
        assert!(take_claude_interrupt(session) == Some(ClaudeInterrupt::Steer));
        assert!(
            take_claude_interrupt(session).is_none(),
            "the next exit is an ordinary one"
        );
        note_claude_interrupt(session, ClaudeInterrupt::Cancel);
        forget_claude_interrupt(session);
        assert!(
            take_claude_interrupt(session).is_none(),
            "a stop that failed is forgotten"
        );
    }

    #[test]
    fn claude_prompt_runs_in_the_chosen_permission_mode() {
        let mut request = request(IntegrationKind::Claude, true, Some("session-id"));
        request.initial_prompt = Some("Continue".into());
        request.permission_mode = Some(AccessMode::FullAccess);
        let arguments = |mode: &str| {
            let mut payload = payload_for(&request, None);
            apply_claude_permission_mode(&mut payload.arguments, mode);
            payload.arguments
        };
        // The profile's own flags give way to the mode picked in Lume.
        assert_eq!(
            arguments("default"),
            [
                "--permission-mode",
                "default",
                "--print",
                "--resume",
                "session-id",
                "Continue"
            ]
        );
        assert_eq!(
            arguments("bypassPermissions"),
            [
                "--allow-dangerously-skip-permissions",
                "--permission-mode",
                "bypassPermissions",
                "--print",
                "--resume",
                "session-id",
                "Continue"
            ]
        );
        assert_eq!(arguments("auto")[..2], ["--permission-mode", "auto"]);
    }

    #[test]
    fn claude_session_without_transcript_is_created_with_its_id() {
        let mut request = request(IntegrationKind::Claude, true, Some("session-id"));
        request.initial_prompt = Some("--resume".into());
        let mut payload = payload_for(&request, None);
        start_claude_session_with_id(&mut payload.arguments, "session-id");
        assert_eq!(
            payload.arguments,
            vec!["--print", "--session-id", "session-id", "--resume"]
        );
    }

    #[test]
    fn resumed_claude_prompt_preserves_its_permission_mode() {
        let mut request = request(IntegrationKind::Claude, true, Some("session-id"));
        request.initial_prompt = Some("Continue".into());
        request.permission_mode = Some(AccessMode::WorkspaceWrite);
        request.approval_policy = Some("on-request".into());
        let payload = payload_for(&request, None);
        assert_eq!(
            payload.arguments,
            vec![
                "--print",
                "--permission-mode",
                "acceptEdits",
                "--resume",
                "session-id",
                "Continue",
            ]
        );
    }

    #[test]
    fn windows_terminal_runs_the_shared_payload_runner() {
        assert_eq!(
            windows_terminal_arguments(
                Path::new(r"C:\Program Files\Lume\lume.exe"),
                Path::new(r"C:\Users\user\AppData\Local\Lume\launches\1.json"),
                r"C:\work\project",
            ),
            vec![
                "-w",
                "-1",
                "new-tab",
                "-d",
                r"C:\work\project",
                r"C:\Program Files\Lume\lume.exe",
                "terminal-run",
                r"C:\Users\user\AppData\Local\Lume\launches\1.json",
            ]
        );
    }

    #[test]
    fn windows_terminal_does_not_expose_prompt_or_resume_arguments_to_cmd() {
        let arguments = windows_terminal_arguments(
            Path::new(r"C:\Lume\lume.exe"),
            Path::new(r"C:\Lume\launches\resume.json"),
            r"C:\work\project",
        );
        assert_eq!(arguments.len(), 8);
        assert!(!arguments.iter().any(|value| value == "cmd.exe"));
        assert!(!arguments.iter().any(|value| value == "thread-id"));
    }

    #[test]
    fn codex_project_profile_applies_sandbox_and_approval_policy() {
        let mut request = request(IntegrationKind::Codex, false, None);
        request.permission_mode = Some(AccessMode::WorkspaceWrite);
        request.approval_policy = Some("on-request".into());
        let payload = payload_for(&request, None);
        assert_eq!(
            payload.arguments,
            vec![
                "--sandbox",
                "workspace-write",
                "--ask-for-approval",
                "on-request"
            ]
        );
    }

    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    #[test]
    fn terminal_payloads_get_unique_names_and_read_back_intact() {
        let app_data_dir =
            std::env::temp_dir().join(format!("lume-launch-test-{}", std::process::id()));
        let payload = TerminalPayload {
            command: "codex".into(),
            arguments: vec![
                "resume".into(),
                "thread-1".into(),
                "Continue a tarefa".into(),
            ],
            working_directory: "/Users/me/proj it's \"a\"".into(),
            retry_quick_resume: true,
        };

        let first = persist_terminal_payload(&payload, &app_data_dir).unwrap();
        let second = persist_terminal_payload(&payload, &app_data_dir).unwrap();

        let sequence_of = |path: &Path| -> u64 {
            let stem = path.file_stem().unwrap().to_str().unwrap();
            stem.split_once('-').unwrap().1.parse().unwrap()
        };
        assert!(sequence_of(&second) > sequence_of(&first));
        for path in [&first, &second] {
            assert_eq!(path.parent().unwrap(), app_data_dir.join("launches"));
            let name = path.file_name().unwrap().to_str().unwrap();
            let (millis, sequence) = name.strip_suffix(".json").unwrap().split_once('-').unwrap();
            assert!(
                millis.parse::<u64>().is_ok() && sequence.parse::<u64>().is_ok(),
                "{name}"
            );
            let stored: TerminalPayload =
                serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
            assert_eq!(stored.command, "codex");
            assert_eq!(
                stored.arguments,
                ["resume", "thread-1", "Continue a tarefa"]
            );
            assert_eq!(stored.working_directory, "/Users/me/proj it's \"a\"");
            assert!(stored.retry_quick_resume);
        }
        let _ = fs::remove_dir_all(app_data_dir);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn terminal_app_failures_explain_automation_permission() {
        assert_eq!(
            terminal_app_error(
                "38:120: execution error: Not authorized to send Apple events to Terminal. (-1743)\n"
            ),
            "MACOS_AUTOMATION_REQUIRED:Permita que o Lume controle o Terminal em Ajustes do Sistema → Privacidade e Segurança → Automação."
        );
        assert_eq!(
            terminal_app_error(
                "38:120: execution error: Terminal got an error: AppleEvent timed out. (-1712)\n"
            ),
            "O macOS pediu permissão para o Lume controlar o Terminal. Responda ao pedido e tente de novo."
        );
        assert_eq!(
            terminal_app_error("38:120: execution error: Terminal got an error: Connection is invalid. (-609)\n"),
            "Não foi possível abrir o Terminal.app: 38:120: execution error: Terminal got an error: Connection is invalid. (-609)"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn terminal_app_script_keeps_hostile_paths_literal() {
        let script = terminal_app_script(
            Path::new("/Applications/Lume app's.app/Contents/MacOS/lume"),
            Path::new("/Users/me/Library/Application Support/com.tulerws.lume/launches/1-0.json"),
            "/Users/me/proj it's \"a\" $HOME ação \\ fim\nlinha",
        );
        assert_eq!(
            script,
            r#"with timeout of 30 seconds
tell application "Terminal"
do script "cd -- '/Users/me/proj it'\\''s \"a\" $HOME ação \\ fim\nlinha' && exec '/Applications/Lume app'\\''s.app/Contents/MacOS/lume' terminal-run '/Users/me/Library/Application Support/com.tulerws.lume/launches/1-0.json'"
activate
end tell
end timeout"#
        );
    }

    #[test]
    fn forgotten_launch_files_are_swept_by_age_and_the_rest_is_left_alone() {
        let root = std::env::temp_dir().join(format!("lume-launch-sweep-{}", std::process::id()));
        let launches = root.join("launches");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&launches).unwrap();
        let now = std::time::SystemTime::now();
        let make = |name: &str, age: Duration| {
            let path = launches.join(name);
            fs::write(&path, "x").unwrap();
            fs::File::options().write(true).open(&path).unwrap().set_modified(now - age).unwrap();
            path
        };
        let hour = Duration::from_secs(3600);
        let old_payload = make("1-0.json", hour * 25);
        let old_desktop = make("1-0.desktop", hour * 2);
        let fresh_payload = make("2-0.json", hour * 2);
        let fresh_desktop = make("2-0.desktop", Duration::from_secs(60));
        let unrelated = make("notes.txt", hour * 100);
        assert_eq!(sweep_launches(&root, now), 2);
        assert!(!old_payload.exists() && !old_desktop.exists());
        assert!(fresh_payload.exists() && fresh_desktop.exists() && unrelated.exists());
        assert_eq!(sweep_launches(&root.join("missing"), now), 0, "no launches folder is not an error");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_token_refresh_collision_is_recognized_in_either_stream() {
        let make = |stdout: &str, stderr: &str| std::process::Output { status: Default::default(), stdout: stdout.as_bytes().to_vec(), stderr: stderr.as_bytes().to_vec() };
        assert!(is_oauth_collision(&make("Failed to refresh OAuth token: another Claude Code process is refreshing it", "")));
        assert!(is_oauth_collision(&make("", "error: FAILED TO REFRESH OAUTH TOKEN")));
        assert!(!is_oauth_collision(&make("All done", "warning: slow network")));
    }

    #[test]
    fn prompts_in_flight_are_counted_until_their_guard_drops() {
        let before = CLAUDE_PROMPTS_IN_FLIGHT.load(Ordering::SeqCst);
        let guard = InFlight::begin();
        assert!(claude_prompt_in_flight());
        assert_eq!(CLAUDE_PROMPTS_IN_FLIGHT.load(Ordering::SeqCst), before + 1);
        drop(guard);
        assert_eq!(CLAUDE_PROMPTS_IN_FLIGHT.load(Ordering::SeqCst), before);
    }
}
