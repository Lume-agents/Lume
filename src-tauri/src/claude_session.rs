//! One long-lived `claude --print --input-format stream-json` process per
//! conversation Lume controls. Each message goes in as a stream-json line, so
//! background tasks survive the next message, the Task tool and `/goal` /
//! `/loop` are available, and Stop uses the control protocol's `interrupt`
//! instead of killing the process. Hooks still capture the transcript events;
//! this module only tracks turns, answers permission requests and interrupts.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read, Write},
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::{json, Value};

/// A process with no turn running is closed after this long.
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// How long Stop waits for Claude to confirm the interrupt before killing the process.
pub const INTERRUPT_GRACE: Duration = Duration::from_secs(5);
/// How long to wait for a running process to answer a usage request.
const USAGE_TIMEOUT: Duration = Duration::from_secs(8);
/// How long to wait for a running process to take a new model, effort or mode.
const CHANGE_TIMEOUT: Duration = Duration::from_secs(8);
/// How long a process whose output ended may take to exit before it is killed.
const EXIT_GRACE: Duration = Duration::from_secs(2);

/// Waits for the process to exit, killing it when it outlives its output, and returns its exit
/// code. The lock is let go between checks so a kill from another thread is never blocked.
fn reap(child: &Mutex<Child>, grace: Duration) -> Option<i32> {
    let deadline = Instant::now() + grace;
    loop {
        {
            let mut child = child.lock().ok()?;
            match child.try_wait() {
                Ok(Some(status)) => return status.code(),
                Ok(None) if Instant::now() >= deadline => {
                    let _ = child.kill();
                    return child.wait().ok().and_then(|status| status.code());
                }
                Ok(None) => {}
                Err(_) => return None,
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Flags that turn a `claude --print` command line into a streaming session.
pub const STREAM_FLAGS: [&str; 7] = [
    "--input-format",
    "stream-json",
    "--output-format",
    "stream-json",
    "--verbose",
    "--permission-prompt-tool",
    "stdio",
];

/// Whether new messages use the persistent process. `LUME_CLAUDE_PRINT_MODE=1`
/// brings back one `claude --print` per message.
pub fn enabled() -> bool {
    std::env::var("LUME_CLAUDE_PRINT_MODE").as_deref() != Ok("1")
}

/// How long a background task keeps the process from being closed as idle when its end never shows.
const BACKGROUND_TASK_LIMIT: Duration = Duration::from_secs(3 * 60 * 60);

/// How long `Monitor` watches when it is not told, and how much longer its last word may take.
const MONITOR_DEFAULT_LIMIT: Duration = Duration::from_secs(5 * 60);
const MONITOR_GRACE: Duration = Duration::from_secs(60);

/// How long the task a tool call leaves in the background can last: a command with `run_in_background`, or a `Monitor`,
/// which says its own limit. `None` for any other tool.
fn background_limit(block: &Value) -> Option<Duration> {
    if block.get("type").and_then(Value::as_str) != Some("tool_use") {
        return None;
    }
    let input = |name: &str| block.pointer(&format!("/input/{name}"));
    // Claude sometimes writes the flag as a text.
    let on = |name: &str| input(name).is_some_and(|value| value.as_bool() == Some(true) || value.as_str() == Some("true"));
    if on("run_in_background") {
        return Some(BACKGROUND_TASK_LIMIT);
    }
    if block.get("name").and_then(Value::as_str) != Some("Monitor") {
        return None;
    }
    if on("persistent") {
        return Some(BACKGROUND_TASK_LIMIT);
    }
    let limit = input("timeout_ms").and_then(Value::as_u64).map_or(MONITOR_DEFAULT_LIMIT, Duration::from_millis);
    Some((limit + MONITOR_GRACE).min(BACKGROUND_TASK_LIMIT))
}

/// The background tasks a line starts, with how long each can last, and the ones it reports
/// as ended (a `<task-notification>` naming the tool use), by tool use id.
fn background_changes(line: &str) -> (Vec<(String, Duration)>, Vec<String>) {
    let mut started = Vec::new();
    let mut finished = Vec::new();
    if line.contains("run_in_background") || line.contains("\"Monitor\"") {
        if let Ok(message) = serde_json::from_str::<Value>(line.trim()) {
            for block in message.pointer("/message/content").and_then(Value::as_array).into_iter().flatten() {
                if let (Some(limit), Some(id)) = (background_limit(block), block.get("id").and_then(Value::as_str)) {
                    started.push((id.to_string(), limit));
                }
            }
        }
    }
    let mut rest = line;
    while let Some(at) = rest.find("<task-notification>") {
        rest = &rest[at + "<task-notification>".len()..];
        let block = rest.split("</task-notification>").next().unwrap_or(rest);
        let ended = ["completed", "failed", "killed", "stopped"]
            .iter()
            .any(|status| block.contains(&format!("<status>{status}</status>")));
        if let Some(id) = block
            .split("<tool-use-id>")
            .nth(1)
            .and_then(|tail| tail.split("</tool-use-id>").next())
        {
            if ended {
                finished.push(id.trim().to_string());
            }
        }
    }
    (started, finished)
}

/// One line Claude wrote to stdout.
#[derive(Debug, PartialEq)]
pub enum Incoming {
    Init,
    /// A turn ended. `queued` counts messages Claude still has to run.
    Result {
        is_error: bool,
        text: Option<String>,
        queued: u64,
    },
    /// Claude asks Lume something (`can_use_tool`, ...).
    ControlRequest {
        id: String,
        request: Value,
    },
    ControlResponse {
        id: String,
        response: Result<Value, String>,
    },
    /// The model's output or a tool's result: a turn is under way, maybe one Claude started on
    /// its own (a background task it was waiting for finished).
    Work,
    /// Any other message.
    Other,
}

pub fn parse_line(line: &str) -> Option<Incoming> {
    let message = serde_json::from_str::<Value>(line.trim()).ok()?;
    let kind = message.get("type").and_then(Value::as_str)?;
    Some(match kind {
        "system" if message.get("subtype").and_then(Value::as_str) == Some("init") => {
            Incoming::Init
        }
        "result" => Incoming::Result {
            is_error: message
                .get("is_error")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            text: message
                .get("result")
                .and_then(Value::as_str)
                .map(str::to_string),
            queued: message
                .get("queued_turn_count")
                .and_then(Value::as_u64)
                .unwrap_or(0),
        },
        "control_request" => Incoming::ControlRequest {
            id: message
                .get("request_id")
                .and_then(Value::as_str)?
                .to_string(),
            request: message.get("request").cloned().unwrap_or(Value::Null),
        },
        "control_response" => {
            let response = message.get("response")?;
            let id = response
                .get("request_id")
                .and_then(Value::as_str)?
                .to_string();
            let response = if response.get("subtype").and_then(Value::as_str) == Some("error") {
                Err(response
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("Claude rejected the request")
                    .to_string())
            } else {
                Ok(response.get("response").cloned().unwrap_or(Value::Null))
            };
            Incoming::ControlResponse { id, response }
        }
        "assistant" | "user" | "stream_event" => Incoming::Work,
        _ => Incoming::Other,
    })
}

pub fn user_message_line(prompt: &str) -> String {
    json!({
        "type": "user",
        "message": { "role": "user", "content": prompt },
        "parent_tool_use_id": null,
    })
    .to_string()
}

pub fn control_request_line(id: &str, request: Value) -> String {
    json!({ "type": "control_request", "request_id": id, "request": request }).to_string()
}

pub fn control_response_line(id: &str, response: Value) -> String {
    json!({
        "type": "control_response",
        "response": { "subtype": "success", "request_id": id, "response": response },
    })
    .to_string()
}

/// The arguments that decide whether a running process still fits a message;
/// the conversation ID moves from `--session-id` to `--resume`, so it is left out.
pub fn signature(arguments: &[String]) -> Vec<String> {
    let mut kept = Vec::new();
    let mut skip = false;
    for argument in arguments {
        if skip {
            skip = false;
        } else if matches!(argument.as_str(), "--resume" | "--session-id") {
            skip = true;
        } else {
            kept.push(argument.clone());
        }
    }
    kept
}

const ALLOW_BYPASS: &str = "--allow-dangerously-skip-permissions";

/// The flags of a signature a running process can change, and everything else.
#[derive(Default)]
struct SessionFlags<'a> {
    mode: Option<&'a str>,
    model: Option<&'a str>,
    effort: Option<&'a str>,
    settings: serde_json::Map<String, Value>,
    other: Vec<&'a str>,
}

impl<'a> SessionFlags<'a> {
    fn parse(signature: &'a [String]) -> Option<Self> {
        let mut flags = Self::default();
        let mut arguments = signature.iter().map(String::as_str);
        while let Some(argument) = arguments.next() {
            match argument {
                "--permission-mode" => flags.mode = Some(arguments.next()?),
                "--model" => flags.model = Some(arguments.next()?),
                "--effort" => flags.effort = Some(arguments.next()?),
                "--settings" => flags.settings = serde_json::from_str(arguments.next()?).ok()?,
                ALLOW_BYPASS => {}
                other => flags.other.push(other),
            }
        }
        Some(flags)
    }
}

/// The control requests that take a running process from one command line to another, or None when
/// only a new process can. `can_bypass` is whether it was started allowed to skip permissions:
/// Claude refuses that mode otherwise.
fn live_changes(current: &[String], wanted: &[String], can_bypass: bool) -> Option<Vec<Value>> {
    let (mut from, mut to) = (SessionFlags::parse(current)?, SessionFlags::parse(wanted)?);
    let fast = (from.settings.remove("fastMode"), to.settings.remove("fastMode"));
    if from.other != to.other || from.settings != to.settings {
        return None;
    }
    let mut changes = Vec::new();
    if from.model != to.model {
        let mut request = json!({ "subtype": "set_model" });
        if let Some(model) = to.model {
            request["model"] = json!(model);
        }
        changes.push(request);
    }
    let mut settings = serde_json::Map::new();
    if from.effort != to.effort {
        // Ultracode is xhigh with a switch of its own, which stays on until it is turned off.
        let ultracode = to.effort == Some("ultracode");
        settings.insert("effortLevel".into(), if ultracode { json!("xhigh") } else { json!(to.effort) });
        settings.insert("ultracode".into(), json!(ultracode));
    }
    if fast.0 != fast.1 {
        settings.insert("fastMode".into(), json!(fast.1));
    }
    if !settings.is_empty() {
        changes.push(json!({ "subtype": "apply_flag_settings", "settings": settings }));
    }
    if from.mode != to.mode {
        let mode = to.mode.unwrap_or("default");
        if mode == "bypassPermissions" && !can_bypass {
            return None;
        }
        changes.push(json!({ "subtype": "set_permission_mode", "mode": mode }));
    }
    Some(changes)
}

/// Adds the streaming flags to a `claude` command line without a prompt.
pub fn stream_arguments(arguments: &[String]) -> Vec<String> {
    let mut result = vec!["--print".to_string()];
    result.extend(
        arguments
            .iter()
            .filter(|argument| *argument != "--print")
            .cloned(),
    );
    result.extend(STREAM_FLAGS.iter().map(|flag| flag.to_string()));
    result
}

/// Requests Lume sent and is waiting on, by request ID.
#[derive(Default)]
pub struct Controls {
    next: AtomicU64,
    waiting: Mutex<HashMap<String, mpsc::Sender<Result<Value, String>>>>,
}

impl Controls {
    pub fn register(&self, prefix: &str) -> (String, mpsc::Receiver<Result<Value, String>>) {
        let id = format!("lume-{prefix}-{}", self.next.fetch_add(1, Ordering::SeqCst));
        let (sender, receiver) = mpsc::channel();
        if let Ok(mut waiting) = self.waiting.lock() {
            waiting.insert(id.clone(), sender);
        }
        (id, receiver)
    }

    /// Hands a response to whoever asked; false when nobody did.
    pub fn resolve(&self, id: &str, response: Result<Value, String>) -> bool {
        let sender = self
            .waiting
            .lock()
            .ok()
            .and_then(|mut waiting| waiting.remove(id));
        sender.is_some_and(|sender| sender.send(response).is_ok())
    }

    pub fn forget(&self, id: &str) {
        if let Ok(mut waiting) = self.waiting.lock() {
            waiting.remove(id);
        }
    }
}

/// Asks for an interrupt and waits for Claude to confirm; kills only when it does not.
/// Returns true when the process had to be killed.
pub fn interrupt_or_kill(
    send: impl FnOnce() -> Result<mpsc::Receiver<Result<Value, String>>, String>,
    grace: Duration,
    kill: impl FnOnce(),
) -> bool {
    let confirmed = send()
        .ok()
        .and_then(|receiver| receiver.recv_timeout(grace).ok())
        .is_some_and(|response| response.is_ok());
    if !confirmed {
        kill();
    }
    !confirmed
}

/// What the process tells its owner.
pub trait SessionEvents: Send + Sync + 'static {
    fn turn_finished(&self, live: &Arc<Live>, is_error: bool, text: Option<String>);
    fn control_request(&self, live: &Arc<Live>, id: String, request: Value);
    /// The process ended (reported unless Lume closed it while idle).
    fn exited(&self, live: &Arc<Live>, exit: Exit);
}

/// How a process ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Exit {
    /// False when it ended before its `init`: streaming never started.
    pub started: bool,
    pub was_running: bool,
    /// Lume closed or killed it (idle timeout, session close, interrupt fallback).
    pub by_lume: bool,
    /// None when it was killed or its status could not be read.
    pub code: Option<i32>,
    pub stderr: String,
}

impl Exit {
    /// Whether the person should be told the session stopped: Lume did not end it, and either a
    /// turn was cut short or the process did not end cleanly.
    pub fn is_unexpected(&self) -> bool {
        !self.by_lume && (self.was_running || self.code != Some(0))
    }
}

pub struct Live {
    signature: Mutex<Vec<String>>,
    /// Started allowed to skip permissions; only then can it change to that mode later.
    can_bypass: bool,
    stdin: Mutex<Option<ChildStdin>>,
    child: Mutex<Child>,
    running: AtomicBool,
    started: AtomicBool,
    alive: AtomicBool,
    closed_by_lume: AtomicBool,
    /// Set from an interrupt until the turn's result: the last output of a stopped turn must not
    /// read as a new one.
    interrupted: AtomicBool,
    last_used: Mutex<Instant>,
    /// Background tasks Claude started (`run_in_background`, `Monitor`) and has not heard the end of, by tool use id, with
    /// the time each is given: while one runs, Claude will wake up for it, so the process is not idle.
    background: Mutex<HashMap<String, Instant>>,
    pub controls: Controls,
    /// Held while a turn runs so background probes stay out of its way.
    in_flight: Mutex<Option<crate::launcher::InFlight>>,
    /// Keeps discovery from listing this process as a session of its own.
    _owned: crate::claude_control::OwnedProcess,
}

impl Live {
    /// Starts the process and the thread that reads its output.
    pub fn start(
        mut command: Command,
        signature: Vec<String>,
        events: Arc<dyn SessionEvents>,
    ) -> Result<Arc<Self>, String> {
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|error| format!("Could not start Claude: {error}"))?;
        let stdout = child.stdout.take().ok_or("Claude closed its output")?;
        let stderr = child.stderr.take();
        let stdin = child.stdin.take();
        let owned = crate::claude_control::OwnedProcess::new(child.id());
        let live = Arc::new(Self {
            can_bypass: signature.iter().any(|argument| argument == ALLOW_BYPASS),
            signature: Mutex::new(signature),
            stdin: Mutex::new(stdin),
            child: Mutex::new(child),
            running: AtomicBool::new(false),
            started: AtomicBool::new(false),
            alive: AtomicBool::new(true),
            closed_by_lume: AtomicBool::new(false),
            interrupted: AtomicBool::new(false),
            last_used: Mutex::new(Instant::now()),
            background: Mutex::new(HashMap::new()),
            controls: Controls::default(),
            in_flight: Mutex::new(None),
            _owned: owned,
        });
        let stderr_tail = Arc::new(Mutex::new(String::new()));
        if let Some(mut stderr) = stderr {
            let tail = stderr_tail.clone();
            thread::spawn(move || {
                let mut buffer = [0u8; 4096];
                while let Ok(read) = stderr.read(&mut buffer) {
                    if read == 0 {
                        break;
                    }
                    if let Ok(mut tail) = tail.lock() {
                        tail.push_str(&String::from_utf8_lossy(&buffer[..read]));
                        if tail.len() > 16 * 1024 {
                            let cut = tail.len() - 8 * 1024;
                            let cut = (cut..tail.len())
                                .find(|i| tail.is_char_boundary(*i))
                                .unwrap_or(0);
                            tail.drain(..cut);
                        }
                    }
                }
            });
        }
        let reader = live.clone();
        thread::Builder::new()
            .name("lume-claude-session".into())
            .spawn(move || {
                let mut output = BufReader::new(stdout);
                let mut bytes = Vec::new();
                // A line that is not valid UTF-8 must not end the reading: the turn would never
                // finish and the chat would read as running with nothing behind it.
                while output
                    .read_until(b'\n', &mut bytes)
                    .is_ok_and(|read| read > 0)
                {
                    let line = String::from_utf8_lossy(&bytes).into_owned();
                    bytes.clear();
                    reader.track_background(&line);
                    let incoming = parse_line(&line);
                    if incoming.is_some() {
                        // Output is use: a process that is talking is not idle.
                        reader.touch();
                    }
                    match incoming {
                        Some(Incoming::Init) => reader.started.store(true, Ordering::SeqCst),
                        Some(Incoming::Result {
                            is_error,
                            text,
                            queued,
                        }) => {
                            reader.started.store(true, Ordering::SeqCst);
                            if queued > 0 {
                                continue;
                            }
                            reader.interrupted.store(false, Ordering::SeqCst);
                            reader.set_running(false);
                            events.turn_finished(&reader, is_error, text);
                        }
                        Some(Incoming::ControlRequest { id, request }) => {
                            events.control_request(&reader, id, request)
                        }
                        Some(Incoming::ControlResponse { id, response }) => {
                            reader.controls.resolve(&id, response);
                        }
                        Some(Incoming::Work) => {
                            reader.started.store(true, Ordering::SeqCst);
                            // Claude woke up by itself after its turn ended: the turn it runs now
                            // keeps the process from being closed as idle, and its result ends it.
                            if !reader.is_running()
                                && !reader.interrupted.load(Ordering::SeqCst)
                                && !reader.closed_by_lume.load(Ordering::SeqCst)
                            {
                                reader.set_running(true);
                            }
                        }
                        Some(Incoming::Other) => reader.started.store(true, Ordering::SeqCst),
                        None => {}
                    }
                }
                drop(output);
                // Read before the process reads as gone: the reaper closes gone processes, and that
                // close must not pass for Lume having stopped a turn it never heard the end of.
                let by_lume = reader.closed_by_lume.load(Ordering::SeqCst);
                reader.alive.store(false, Ordering::SeqCst);
                let was_running = reader.running.swap(false, Ordering::SeqCst);
                if let Ok(mut in_flight) = reader.in_flight.lock() {
                    in_flight.take();
                }
                let code = reap(&reader.child, EXIT_GRACE);
                // Give the stderr reader a moment to collect the last lines.
                thread::sleep(Duration::from_millis(100));
                let stderr = stderr_tail
                    .lock()
                    .map(|tail| tail.trim().to_string())
                    .unwrap_or_default();
                let exit = Exit {
                    started: reader.started.load(Ordering::SeqCst),
                    was_running,
                    by_lume,
                    code,
                    stderr,
                };
                if exit.is_unexpected() || !exit.started {
                    events.exited(&reader, exit);
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(live)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    fn set_running(&self, running: bool) {
        self.running.store(running, Ordering::SeqCst);
        if let Ok(mut in_flight) = self.in_flight.lock() {
            *in_flight = running.then(crate::launcher::InFlight::begin);
        }
        self.touch();
    }

    fn touch(&self) {
        if let Ok(mut last_used) = self.last_used.lock() {
            *last_used = Instant::now();
        }
    }

    fn track_background(&self, line: &str) {
        let (started, finished) = background_changes(line);
        if started.is_empty() && finished.is_empty() {
            return;
        }
        if let Ok(mut background) = self.background.lock() {
            for (id, limit) in started {
                background.insert(id, Instant::now() + limit);
            }
            for id in finished {
                background.remove(&id);
            }
        }
    }

    /// Whether a background task Claude started may still be running.
    pub fn has_background_work(&self) -> bool {
        self.background.lock().is_ok_and(|mut background| {
            background.retain(|_, until| *until > Instant::now());
            !background.is_empty()
        })
    }

    pub fn idle_for(&self) -> Duration {
        self.last_used
            .lock()
            .map(|at| at.elapsed())
            .unwrap_or_default()
    }

    pub fn write_line(&self, line: &str) -> Result<(), String> {
        let mut stdin = self
            .stdin
            .lock()
            .map_err(|_| "Claude's input is unavailable".to_string())?;
        let stdin = stdin.as_mut().ok_or("Claude's input is closed")?;
        writeln!(stdin, "{line}")
            .and_then(|_| stdin.flush())
            .map_err(|error| format!("Could not write to Claude: {error}"))
    }

    pub fn send_prompt(&self, prompt: &str) -> Result<(), String> {
        self.write_line(&user_message_line(prompt))?;
        self.interrupted.store(false, Ordering::SeqCst);
        self.set_running(true);
        Ok(())
    }

    pub fn respond(&self, id: &str, response: Value) -> Result<(), String> {
        self.write_line(&control_response_line(id, response))
    }

    /// Sends a control request and waits for Claude's answer to it.
    fn ask(&self, prefix: &str, request: Value, timeout: Duration) -> Result<Value, String> {
        let (id, receiver) = self.controls.register(prefix);
        if let Err(error) = self.write_line(&control_request_line(&id, request)) {
            self.controls.forget(&id);
            return Err(error);
        }
        let response = receiver.recv_timeout(timeout);
        self.controls.forget(&id);
        response.unwrap_or_else(|_| Err(format!("Claude did not answer the {prefix} request")))
    }

    /// Asks the process for the account's usage. It answers in the middle of a turn, which a separate
    /// probe cannot do without colliding with that turn on the token refresh.
    pub fn usage(self: &Arc<Self>) -> Result<Value, String> {
        self.ask("usage", json!({ "subtype": "get_usage" }), USAGE_TIMEOUT)
    }

    pub fn matches(&self, signature: &[String]) -> bool {
        self.signature.lock().is_ok_and(|current| *current == signature)
    }

    /// The permission mode the process is in now, when its command line set one.
    pub fn permission_mode(&self) -> Option<String> {
        let signature = self.signature.lock().ok()?;
        SessionFlags::parse(&signature)?.mode.map(str::to_string)
    }

    /// Takes a new model, effort or mode without a new process, which would leave the background
    /// tasks of this one with nobody waiting for them. False when it could not take all of it.
    pub fn adopt(&self, signature: &[String]) -> bool {
        let current = self.signature.lock().map(|current| current.clone()).unwrap_or_default();
        let Some(changes) = live_changes(&current, signature, self.can_bypass) else {
            return false;
        };
        if changes.into_iter().any(|change| self.ask("change", change, CHANGE_TIMEOUT).is_err()) {
            return false;
        }
        if let Ok(mut current) = self.signature.lock() {
            *current = signature.to_vec();
        }
        true
    }

    /// Asks Claude to stop the turn; kills the process in the background if it does not confirm.
    pub fn interrupt(self: &Arc<Self>) -> Result<(), String> {
        let (id, receiver) = self.controls.register("interrupt");
        self.write_line(&control_request_line(
            &id,
            json!({ "subtype": "interrupt" }),
        ))?;
        self.interrupted.store(true, Ordering::SeqCst);
        self.set_running(false);
        let live = self.clone();
        thread::spawn(move || {
            interrupt_or_kill(|| Ok(receiver), INTERRUPT_GRACE, || live.kill());
            live.controls.forget(&id);
        });
        Ok(())
    }

    /// Closes stdin so Claude exits on its own; kills it if it lingers.
    pub fn close(self: &Arc<Self>) {
        self.closed_by_lume.store(true, Ordering::SeqCst);
        self.running.store(false, Ordering::SeqCst);
        if let Ok(mut stdin) = self.stdin.lock() {
            stdin.take();
        }
        let live = self.clone();
        thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            while live.is_alive() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(100));
            }
            if live.is_alive() {
                live.kill();
            }
        });
    }

    pub fn kill(&self) {
        self.closed_by_lume.store(true, Ordering::SeqCst);
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
        }
    }
}

fn registry() -> &'static Mutex<HashMap<String, Arc<Live>>> {
    static LIVE: OnceLock<Mutex<HashMap<String, Arc<Live>>>> = OnceLock::new();
    LIVE.get_or_init(|| {
        thread::Builder::new()
            .name("lume-claude-session-reaper".into())
            .spawn(|| loop {
                thread::sleep(Duration::from_secs(60));
                close_idle(IDLE_TIMEOUT);
            })
            .ok();
        Mutex::new(HashMap::new())
    })
}

/// The account's usage, asked of a process Lume already keeps (the one in the middle of a turn first,
/// since that is the usage being spent). None when no process is alive.
pub fn usage_from_live() -> Option<Result<Value, String>> {
    let live = {
        let registry = registry().lock().ok()?;
        registry
            .values()
            .filter(|live| live.is_alive())
            .max_by_key(|live| live.is_running())
            .cloned()?
    };
    Some(live.usage())
}

pub fn get(session_id: &str) -> Option<Arc<Live>> {
    registry()
        .lock()
        .ok()
        .and_then(|live| live.get(session_id).cloned())
        .filter(|live| live.is_alive())
}

pub fn insert(session_id: &str, live: Arc<Live>) {
    if let Ok(mut registry) = registry().lock() {
        if let Some(previous) = registry.insert(session_id.to_string(), live) {
            previous.close();
        }
    }
}

/// Forgets this exact process (a newer one for the session stays).
pub fn remove(session_id: &str, live: &Arc<Live>) {
    if let Ok(mut registry) = registry().lock() {
        if registry
            .get(session_id)
            .is_some_and(|current| Arc::ptr_eq(current, live))
        {
            registry.remove(session_id);
        }
    }
}

/// Interrupts the running turn of a session's process; None when it has none.
pub fn interrupt(session_id: &str) -> Option<Result<(), String>> {
    get(session_id).map(|live| live.interrupt())
}

pub fn close(session_id: &str) {
    let live = registry()
        .lock()
        .ok()
        .and_then(|mut registry| registry.remove(session_id));
    if let Some(live) = live {
        live.close();
    }
}

pub fn close_all() {
    let all = registry()
        .lock()
        .map(|mut registry| registry.drain().map(|(_, live)| live).collect::<Vec<_>>())
        .unwrap_or_default();
    for live in all {
        live.close();
        live.kill();
    }
}

fn close_idle(timeout: Duration) {
    let idle = registry()
        .lock()
        .map(|mut registry| {
            let ids = registry
                .iter()
                .filter(|(_, live)| {
                    !live.is_alive()
                        || (!live.is_running()
                            && !live.has_background_work()
                            && live.idle_for() >= timeout)
                })
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>();
            ids.into_iter()
                .filter_map(|id| registry.remove(&id))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    for live in idle {
        live.close();
    }
}

/// The answer to a `can_use_tool` request that nobody can answer.
pub fn deny(message: &str) -> Value {
    json!({ "behavior": "deny", "message": message })
}

#[cfg(test)]
mod tests {
    #[test]
    fn background_tasks_are_tracked_from_start_to_notification() {
        let start = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"npm run dev","run_in_background":true}},{"type":"tool_use","id":"toolu_2","name":"Bash","input":{"command":"ls"}}]}}"#;
        assert_eq!(super::background_changes(start), (vec![("toolu_1".to_string(), super::BACKGROUND_TASK_LIMIT)], vec![]));
        // A monitor says how long it watches; an idle process would take it down.
        let watch = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"m1","name":"Monitor","input":{"command":"x","timeout_ms":1800000}},{"type":"tool_use","id":"m2","name":"Monitor","input":{"command":"x","persistent":"false"}},{"type":"tool_use","id":"m3","name":"Monitor","input":{"command":"x","persistent":true}}]}}"#;
        assert_eq!(super::background_changes(watch).0, vec![
            ("m1".to_string(), Duration::from_secs(31 * 60)),
            ("m2".to_string(), Duration::from_secs(6 * 60)),
            ("m3".to_string(), super::BACKGROUND_TASK_LIMIT),
        ]);
        let end = r#"{"type":"user","message":{"content":"<task-notification>
<task-id>b1</task-id>
<tool-use-id>toolu_1</tool-use-id>
<status>completed</status>
</task-notification>"}}"#;
        assert_eq!(super::background_changes(end), (vec![], vec!["toolu_1".to_string()]));
        assert_eq!(super::background_changes(r#"{"type":"user"}"#), (vec![], vec![]));
    }

    use super::*;

    #[test]
    fn parses_result_control_and_other_lines() {
        assert_eq!(
            parse_line(r#"{"type":"system","subtype":"init","tools":["Task"]}"#),
            Some(Incoming::Init)
        );
        assert_eq!(
            parse_line(r#"{"is_error":false,"result":"OK","type":"result","queued_turn_count":1}"#),
            Some(Incoming::Result {
                is_error: false,
                text: Some("OK".into()),
                queued: 1
            })
        );
        assert_eq!(
            parse_line(
                r#"{"type":"control_request","request_id":"r1","request":{"subtype":"can_use_tool","tool_name":"Bash"}}"#
            ),
            Some(Incoming::ControlRequest {
                id: "r1".into(),
                request: json!({ "subtype": "can_use_tool", "tool_name": "Bash" }),
            })
        );
        assert_eq!(
            parse_line(
                r#"{"type":"control_response","response":{"subtype":"error","request_id":"x","error":"no"}}"#
            ),
            Some(Incoming::ControlResponse {
                id: "x".into(),
                response: Err("no".into())
            })
        );
        assert_eq!(
            parse_line(r#"{"type":"assistant","message":{}}"#),
            Some(Incoming::Work)
        );
        assert_eq!(
            parse_line(r#"{"type":"system","subtype":"status"}"#),
            Some(Incoming::Other)
        );
        assert_eq!(parse_line("not json"), None);
    }

    #[test]
    fn builds_protocol_lines() {
        let user: Value = serde_json::from_str(&user_message_line("hi")).unwrap();
        assert_eq!(user["type"], "user");
        assert_eq!(user["message"]["content"], "hi");
        let response: Value =
            serde_json::from_str(&control_response_line("r1", json!({ "behavior": "allow" })))
                .unwrap();
        assert_eq!(response["response"]["request_id"], "r1");
        assert_eq!(response["response"]["response"]["behavior"], "allow");
    }

    #[test]
    fn control_responses_reach_only_their_request() {
        let controls = Controls::default();
        let (first, first_rx) = controls.register("interrupt");
        let (second, second_rx) = controls.register("interrupt");
        assert_ne!(first, second);
        assert!(controls.resolve(&second, Ok(json!(2))));
        assert!(!controls.resolve(&second, Ok(json!(3))));
        assert!(!controls.resolve("unknown", Ok(json!(0))));
        assert_eq!(second_rx.try_recv().unwrap(), Ok(json!(2)));
        assert!(first_rx.try_recv().is_err());
    }

    #[test]
    fn interrupt_kills_only_without_confirmation() {
        let killed = std::cell::Cell::new(false);
        let (sender, receiver) = mpsc::channel();
        sender.send(Ok(json!({ "still_queued": [] }))).unwrap();
        assert!(!interrupt_or_kill(
            || Ok(receiver),
            Duration::from_millis(50),
            || killed.set(true)
        ));
        assert!(!killed.get());

        let (_sender, silent) = mpsc::channel();
        assert!(interrupt_or_kill(
            || Ok(silent),
            Duration::from_millis(50),
            || killed.set(true)
        ));
        assert!(killed.get());

        let killed = std::cell::Cell::new(false);
        assert!(interrupt_or_kill(
            || Err("closed".into()),
            Duration::from_millis(50),
            || killed.set(true)
        ));
        assert!(killed.get());
    }

    #[test]
    fn signature_ignores_the_conversation_id_and_stream_flags_are_added_once() {
        let first = vec![
            "--session-id".into(),
            "abc".into(),
            "--model".into(),
            "haiku".into(),
        ];
        let later = vec![
            "--model".into(),
            "haiku".into(),
            "--resume".into(),
            "abc".into(),
        ];
        assert_eq!(signature(&first), signature(&later));
        let arguments = stream_arguments(&["--print".into(), "--model".into(), "haiku".into()]);
        assert_eq!(arguments.iter().filter(|a| *a == "--print").count(), 1);
        assert!(arguments
            .windows(2)
            .any(|w| w[0] == "--input-format" && w[1] == "stream-json"));
        assert!(arguments
            .windows(2)
            .any(|w| w[0] == "--permission-prompt-tool" && w[1] == "stdio"));
    }

    struct Recorder {
        exits: Mutex<Vec<bool>>,
        results: Mutex<Vec<(bool, Option<String>)>>,
    }

    impl SessionEvents for Recorder {
        fn turn_finished(&self, _: &Arc<Live>, is_error: bool, text: Option<String>) {
            self.results.lock().unwrap().push((is_error, text));
        }
        fn control_request(&self, _: &Arc<Live>, _: String, _: Value) {}
        fn exited(&self, _: &Arc<Live>, exit: Exit) {
            self.exits.lock().unwrap().push(exit.started);
        }
    }

    /// A stub "Claude" that prints an init and a result, then exits.
    #[cfg(windows)]
    fn stub_command(lines: &[&str]) -> Command {
        use std::os::windows::process::CommandExt;
        let mut script = lines
            .iter()
            .map(|line| format!("echo {line}"))
            .collect::<Vec<_>>();
        script.push("exit 0".into());
        let mut command = Command::new("cmd");
        // Raw, so cmd sees the JSON quotes as they are.
        command.arg("/C").raw_arg(script.join("&"));
        command
    }

    #[cfg(not(windows))]
    fn stub_command(lines: &[&str]) -> Command {
        let mut script = lines
            .iter()
            .map(|line| format!("echo '{line}'"))
            .collect::<Vec<_>>();
        script.push("exit 0".into());
        let mut command = Command::new("sh");
        command.arg("-c").arg(script.join(";"));
        command
    }

    #[cfg(not(windows))]
    #[test]
    fn usage_is_asked_of_the_running_process_and_answered_by_request_id() {
        let recorder = Arc::new(Recorder {
            exits: Mutex::new(Vec::new()),
            results: Mutex::new(Vec::new()),
        });
        // Reads the request first, then answers: someone else's response goes by before the one that is ours.
        let mut command = Command::new("sh");
        command.arg("-c").arg(
            r#"read request; echo '{"type":"control_response","response":{"subtype":"success","request_id":"someone-else","response":{"subscription_type":"free"}}}'; echo '{"type":"control_response","response":{"subtype":"success","request_id":"lume-usage-0","response":{"subscription_type":"max","rate_limits_available":true}}}'; sleep 5"#,
        );
        let live = Live::start(command, vec![], recorder).unwrap();
        let usage = live.usage().unwrap();
        assert_eq!(usage["subscription_type"], "max");
        live.kill();
    }

    #[cfg(not(windows))]
    #[test]
    fn a_usage_request_fails_at_once_when_the_process_is_gone() {
        let recorder = Arc::new(Recorder {
            exits: Mutex::new(Vec::new()),
            results: Mutex::new(Vec::new()),
        });
        let live = Live::start(stub_command(&[]), vec![], recorder).unwrap();
        wait_until(|| !live.is_alive());
        let started = Instant::now();
        assert!(live.usage().is_err());
        assert!(started.elapsed() < Duration::from_secs(2), "it does not wait for an answer that cannot come");
    }

    fn wait_until(condition: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !condition() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn only_exits_lume_did_not_cause_are_unexpected() {
        let exit = |was_running, by_lume, code| Exit {
            started: true,
            was_running,
            by_lume,
            code,
            stderr: String::new(),
        };
        assert!(exit(true, false, Some(0)).is_unexpected());
        assert!(exit(false, false, Some(1)).is_unexpected());
        assert!(exit(false, false, None).is_unexpected());
        assert!(!exit(false, false, Some(0)).is_unexpected());
        assert!(!exit(true, true, None).is_unexpected());
    }

    #[test]
    fn exit_is_noticed_and_a_new_process_replaces_it() {
        let recorder = Arc::new(Recorder {
            exits: Mutex::new(Vec::new()),
            results: Mutex::new(Vec::new()),
        });
        // Exits before its init: reported as a failed start so the caller can fall back.
        let first = Live::start(stub_command(&[]), vec![], recorder.clone()).unwrap();
        wait_until(|| !first.is_alive());
        assert!(!first.is_alive());
        wait_until(|| !recorder.exits.lock().unwrap().is_empty());
        assert_eq!(*recorder.exits.lock().unwrap(), vec![false]);

        insert("test-session", first.clone());
        assert!(
            get("test-session").is_none(),
            "a dead process is not reused"
        );
        let result = r#"{"type":"result","is_error":false,"result":"OK"}"#;
        let second = Live::start(
            stub_command(&[r#"{"type":"system","subtype":"init"}"#, result]),
            vec![],
            recorder.clone(),
        )
        .unwrap();
        wait_until(|| !second.is_alive());
        assert_eq!(
            *recorder.results.lock().unwrap(),
            vec![(false, Some("OK".into()))]
        );
        // It started and was idle when it ended: nothing to report.
        assert_eq!(recorder.exits.lock().unwrap().len(), 1);
        remove("test-session", &first);
    }

    #[cfg(not(windows))]
    #[test]
    fn a_line_that_is_not_utf8_does_not_stop_the_reading() {
        let recorder = Arc::new(Recorder {
            exits: Mutex::new(Vec::new()),
            results: Mutex::new(Vec::new()),
        });
        let mut command = Command::new("sh");
        command.arg("-c").arg(
            r#"echo '{"type":"system","subtype":"init"}'; printf '{"type":"assistant","text":"\377\376"}\n'; echo '{"type":"result","is_error":false,"result":"OK"}'"#,
        );
        let live = Live::start(command, vec![], recorder.clone()).unwrap();
        wait_until(|| !live.is_alive());
        assert_eq!(
            *recorder.results.lock().unwrap(),
            vec![(false, Some("OK".into()))]
        );
    }

    #[cfg(not(windows))]
    #[test]
    fn a_turn_claude_starts_on_its_own_reads_as_running_until_its_result() {
        let recorder = Arc::new(Recorder {
            exits: Mutex::new(Vec::new()),
            results: Mutex::new(Vec::new()),
        });
        // The turn Lume sent ends; a while later a background task wakes Claude up and it answers again.
        let mut command = Command::new("sh");
        command.arg("-c").arg(
            r#"echo '{"type":"system","subtype":"init"}'; echo '{"type":"result","is_error":false,"result":"first"}'; sleep 0.4; echo '{"type":"assistant","message":{}}'; sleep 0.6; echo '{"type":"result","is_error":false,"result":"second"}'; sleep 30"#,
        );
        let live = Live::start(command, vec![], recorder.clone()).unwrap();
        wait_until(|| recorder.results.lock().unwrap().len() == 1);
        wait_until(|| live.is_running());
        assert!(live.is_running(), "Claude working on its own is a running turn, not an idle process");
        assert!(live.idle_for() < Duration::from_millis(500));
        wait_until(|| recorder.results.lock().unwrap().len() == 2);
        assert!(!live.is_running());
        live.kill();
    }

    #[cfg(not(windows))]
    #[test]
    fn the_last_output_of_an_interrupted_turn_does_not_start_another() {
        let recorder = Arc::new(Recorder {
            exits: Mutex::new(Vec::new()),
            results: Mutex::new(Vec::new()),
        });
        let mut command = Command::new("sh");
        command.arg("-c").arg(
            r#"read message; read interrupt; echo '{"type":"assistant","message":{}}'; sleep 30"#,
        );
        let live = Live::start(command, vec![], recorder).unwrap();
        live.send_prompt("hi").unwrap();
        live.interrupt().unwrap();
        thread::sleep(Duration::from_millis(300));
        assert!(!live.is_running());
        live.kill();
    }

    #[cfg(not(windows))]
    #[test]
    fn a_turn_cut_short_is_reported_even_when_the_process_outlives_its_output() {
        let recorder = Arc::new(Recorder {
            exits: Mutex::new(Vec::new()),
            results: Mutex::new(Vec::new()),
        });
        // Closes its output in the middle of a turn and lingers: it is killed and the turn reported.
        let mut command = Command::new("sh");
        command.arg("-c").arg(
            r#"echo '{"type":"system","subtype":"init"}'; exec 1>&-; sleep 30"#,
        );
        let live = Live::start(command, vec![], recorder.clone()).unwrap();
        live.set_running(true);
        wait_until(|| !recorder.exits.lock().unwrap().is_empty());
        assert_eq!(*recorder.exits.lock().unwrap(), vec![true]);
        assert!(!live.is_running());
    }

    fn flags(arguments: &[&str]) -> Vec<String> {
        arguments.iter().map(|argument| argument.to_string()).collect()
    }

    #[test]
    fn a_new_model_effort_or_mode_is_asked_of_the_running_process() {
        let current = flags(&["--print", "--permission-mode", "default", "--settings", r#"{"fastMode":false,"hooks":{}}"#, "--model", "opus", "--effort", "ultracode"]);
        let wanted = flags(&["--print", ALLOW_BYPASS, "--permission-mode", "bypassPermissions", "--settings", r#"{"fastMode":true,"hooks":{}}"#, "--model", "sonnet", "--effort", "high"]);
        assert_eq!(
            live_changes(&current, &wanted, true).unwrap(),
            vec![
                json!({ "subtype": "set_model", "model": "sonnet" }),
                json!({ "subtype": "apply_flag_settings", "settings": { "effortLevel": "high", "ultracode": false, "fastMode": true } }),
                json!({ "subtype": "set_permission_mode", "mode": "bypassPermissions" }),
            ]
        );
        assert!(live_changes(&current, &wanted, false).is_none(), "Claude refuses to skip permissions when it was not started for it");
        assert_eq!(
            live_changes(&wanted, &current, true).unwrap()[1],
            json!({ "subtype": "apply_flag_settings", "settings": { "effortLevel": "xhigh", "ultracode": true, "fastMode": false } })
        );
        assert_eq!(live_changes(&current, &current, false), Some(vec![]));
        let other_hooks = flags(&["--print", "--permission-mode", "default", "--settings", r#"{"hooks":{"Stop":[]}}"#, "--model", "opus", "--effort", "ultracode"]);
        assert!(live_changes(&current, &other_hooks, true).is_none());
        assert!(live_changes(&current, &flags(&["--print", "--add-dir", "/x"]), true).is_none());
    }

    #[cfg(not(windows))]
    #[test]
    fn a_process_with_background_work_keeps_running_with_the_new_settings() {
        let recorder = Arc::new(Recorder { exits: Mutex::new(Vec::new()), results: Mutex::new(Vec::new()) });
        // Accepts the model, refuses the mode.
        let script = r#"echo '{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"x","run_in_background":true}}]}}'
while read request; do id=$(echo "$request" | sed 's/.*"request_id":"\([^"]*\)".*/\1/'); case "$request" in
*set_permission_mode*) echo '{"type":"control_response","response":{"subtype":"error","request_id":"'$id'","error":"no"}}';;
*) echo '{"type":"control_response","response":{"subtype":"success","request_id":"'$id'"}}';; esac; done"#;
        let mut command = Command::new("sh");
        command.arg("-c").arg(script);
        let live = Live::start(command, flags(&["--permission-mode", "default", "--model", "opus"]), recorder).unwrap();
        wait_until(|| live.has_background_work());
        let sonnet = flags(&["--permission-mode", "default", "--model", "sonnet"]);
        assert!(!live.matches(&sonnet));
        assert!(live.adopt(&sonnet));
        assert!(live.matches(&sonnet) && live.is_alive());
        assert_eq!(live.permission_mode().as_deref(), Some("default"));
        assert!(!live.adopt(&flags(&["--permission-mode", "plan", "--model", "sonnet"])), "a refused change needs a new process");
        assert!(live.matches(&sonnet));
        live.kill();
    }
}
