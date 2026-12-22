//! Sessions of other computers paired through the Relay, listed with this computer's own sessions.
//!
//! While the app runs, every few seconds each paired computer is asked (through its Node and the Relay) what its sessions
//! are doing, what was said in them and what they wait for. They become ordinary entries of the session list, with a
//! `remote` origin (the lists show the computer's name beside the chat's), and only the controls that computer allows (a prompt, a
//! stop, allowing a permission once). Prompts, approvals and stops for them go back through the Relay.

use std::{collections::{HashMap, HashSet}, path::Path, sync::{Mutex, OnceLock}, thread, time::Duration};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

use crate::{
    agent_commands::AgentSlashCommand,
    agent_mcp::{McpActionResult, McpServer},
    codex_bridge::CodexThreadModelSettings,
    domain::{
        AgentKind, AgentSession, FileChangeStat, PendingQuestion, PermissionAction,
        PermissionProfile, PermissionRequest, PromptAttachment, QuestionAnswer, RemoteOrigin,
        SessionActivity, SessionControlOrigin, SessionNote, SessionResult, SessionSource,
        SessionStatus,
    },
    node_relay, node_service,
    path_mentions::PathMention,
    protocol,
    state::AppState,
};

const PREFIX: &str = "remote:";
const REFRESH: Duration = Duration::from_secs(6);
/// While a session of another computer is working in the background, read it more often.
const BUSY_REFRESH: Duration = Duration::from_millis(2500);
/// While a remote session that the user currently has open/focused is actively streaming, poll smoothly over the open link.
const STREAMING_REFRESH: Duration = Duration::from_millis(850);
/// Keep an explicitly opened/focused remote session prioritized for on-demand conversation refresh for 10 minutes.
const FOCUS_TTL_MS: i64 = 10 * 60 * 1000;
/// A computer that does not answer keeps its sessions for this many attempts (a dropped connection, a slow Relay)
/// before they leave the list.
const KEEP_ON_FAILURE: u32 = 4;

/// Set after a prompt, an approval or a stop, so the next read happens at once instead of after the interval.
static WAKE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static AUTH_REQUIRED: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
static CONNECTION_LOSSES: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
static FOCUSED_SESSIONS: OnceLock<Mutex<HashMap<String, i64>>> = OnceLock::new();

/// Called when an authenticated transport detects a broken connection, never for an intentional close.
pub(crate) fn connection_lost(node_id: &str) {
    if let Ok(mut losses) = CONNECTION_LOSSES.get_or_init(|| Mutex::new(HashSet::new())).lock() {
        losses.insert(node_id.to_string());
    }
    wake();
}

/// Lets a newly opened window display a reconnect notice even if the event happened before it mounted.
pub fn auth_required() -> Vec<Value> {
    AUTH_REQUIRED.get_or_init(|| Mutex::new(HashMap::new())).lock().map(|required| {
        required.iter().map(|(node_id, computer)| json!({ "nodeId": node_id, "computer": computer })).collect()
    }).unwrap_or_default()
}

fn mark_auth_required(app: &AppHandle, node_id: &str, computer: &str) {
    let added = AUTH_REQUIRED.get_or_init(|| Mutex::new(HashMap::new())).lock().is_ok_and(|mut required| required.insert(node_id.into(), computer.into()).is_none());
    if added { let _ = app.emit("lume://remote-auth-required", json!({ "nodeId": node_id, "computer": computer })); }
}

fn clear_auth_required(app: &AppHandle, node_id: &str) {
    let removed = AUTH_REQUIRED.get_or_init(|| Mutex::new(HashMap::new())).lock().is_ok_and(|mut required| required.remove(node_id).is_some());
    if removed { let _ = app.emit("lume://remote-auth-resolved", json!({ "nodeId": node_id })); }
}

pub(crate) fn wake() {
    WAKE.store(true, std::sync::atomic::Ordering::Release);
}

/// Marks a remote session as actively open/viewed so its conversation loads on demand (even beyond
/// the 8 most recent sessions) and refreshes at live streaming cadence while running.
pub fn focus_session(session_id: &str) {
    if !is_remote(session_id) {
        return;
    }
    let now = crate::state::now_millis();
    if let Ok(mut focused) = FOCUSED_SESSIONS.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        focused.retain(|_, seen_at| now.saturating_sub(*seen_at) <= FOCUS_TTL_MS);
        focused.insert(session_id.to_string(), now);
    }
    wake();
}

fn focused_remote_ids_for(node_id: &str) -> Vec<String> {
    let now = crate::state::now_millis();
    let Ok(mut focused) = FOCUSED_SESSIONS.get_or_init(|| Mutex::new(HashMap::new())).lock() else {
        return Vec::new();
    };
    focused.retain(|_, seen_at| now.saturating_sub(*seen_at) <= FOCUS_TTL_MS);
    let mut matching: Vec<(String, i64)> = focused
        .iter()
        .filter_map(|(full_id, seen_at)| {
            let (node, remote_session_id) = parse(full_id)?;
            (node == node_id).then(|| (remote_session_id.to_string(), *seen_at))
        })
        .collect();
    matching.sort_by_key(|(_, seen_at)| std::cmp::Reverse(*seen_at));
    matching.into_iter().map(|(id, _)| id).collect()
}

fn is_any_focused_running(sessions: &[AgentSession]) -> bool {
    let now = crate::state::now_millis();
    let Ok(focused) = FOCUSED_SESSIONS.get_or_init(|| Mutex::new(HashMap::new())).lock() else {
        return false;
    };
    sessions.iter().any(|session| {
        session.status == SessionStatus::Running
            && focused
                .get(&session.id)
                .is_some_and(|seen_at| now.saturating_sub(*seen_at) <= FOCUS_TTL_MS)
    })
}

/// The conversations read per computer and refresh: the most recently active sessions (plus any focused session on demand).
const CONVERSATIONS: usize = 8;

/// `remote:<node>:<session>` → the computer and its own session id.
pub fn parse(session_id: &str) -> Option<(&str, &str)> {
    session_id.strip_prefix(PREFIX)?.split_once(':')
}

pub fn is_remote(session_id: &str) -> bool {
    session_id.starts_with(PREFIX)
}

fn request_id() -> String {
    format!("{:x}{:x}", crate::state::now_millis(), std::process::id()) + &format!("{:08x}", rand_part())
}

fn rand_part() -> u32 {
    let mut bytes = [0u8; 4];
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes);
    u32::from_le_bytes(bytes)
}

fn directory() -> Result<std::path::PathBuf, String> {
    node_service::default_state_directory()
}

// Each action gets one request id; `node_relay` retries a transport failure once with that same id, so a lost
// answer never makes the other computer run the prompt, approval or stop twice.

/// Sends a prompt to a session of another computer.
pub fn prompt(session_id: &str, prompt: &str) -> Result<(), String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let directory = directory()?;
    let request_id = request_id();
    let result = match node_relay::send_prompt(&directory, node, session, &request_id, prompt) {
        Ok(value) => Ok(value),
        Err(relay_error) => {
            if crate::node_client::remotes(&directory)
                .is_ok_and(|remotes| remotes.iter().any(|remote| remote.node_id == node))
            {
                crate::node_client::send_prompt(&directory, node, session, &request_id, prompt)
            } else {
                Err(relay_error)
            }
        }
    };
    result.map(|_| wake())
}

/// Allows once or denies what a session of another computer waits for.
pub fn resolve_permission(session_id: &str, permission_id: &str, action: PermissionAction) -> Result<(), String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let action = match action {
        PermissionAction::AllowOnce => "allow_once",
        PermissionAction::Deny => "deny",
        _ => return Err("Only allowing once or denying can be done from another computer".into()),
    };
    let directory = directory()?;
    let request_id = request_id();
    let result = match node_relay::answer_permission(&directory, node, session, permission_id, action, &request_id) {
        Ok(value) => Ok(value),
        Err(relay_error) => {
            if crate::node_client::remotes(&directory)
                .is_ok_and(|remotes| remotes.iter().any(|remote| remote.node_id == node))
            {
                crate::node_client::answer_permission(&directory, node, session, permission_id, action, &request_id)
            } else {
                Err(relay_error)
            }
        }
    };
    result.map(|_| wake())
}

/// Stops the turn a session of another computer is running.
pub fn interrupt(session_id: &str, ) -> Result<(), String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let directory = directory()?;
    let request_id = request_id();
    let result = match node_relay::interrupt_session(&directory, node, session, &request_id) {
        Ok(value) => Ok(value),
        Err(relay_error) => {
            if crate::node_client::remotes(&directory)
                .is_ok_and(|remotes| remotes.iter().any(|remote| remote.node_id == node))
            {
                crate::node_client::interrupt_session(&directory, node, session, &request_id)
            } else {
                Err(relay_error)
            }
        }
    };
    result.map(|_| wake())
}

fn run_acting(node: &str, command: Value) -> Result<Value, String> {
    let directory = directory()?;
    match node_relay::run_acting_command(&directory, node, command.clone()) {
        Ok(value) => Ok(value),
        Err(relay_error) => {
            if crate::node_client::remotes(&directory)
                .is_ok_and(|remotes| remotes.iter().any(|remote| remote.node_id == node))
            {
                crate::node_client::run_acting_command(&directory, node, command)
            } else {
                Err(relay_error)
            }
        }
    }
}

fn run_read(node: &str, command: Value) -> Result<Value, String> {
    let directory = directory()?;
    match node_relay::run_read_command(&directory, node, command.clone()) {
        Ok(value) => Ok(value),
        Err(relay_error) => {
            if crate::node_client::remotes(&directory)
                .is_ok_and(|remotes| remotes.iter().any(|remote| remote.node_id == node))
            {
                crate::node_client::run_read_command(&directory, node, command)
            } else {
                Err(relay_error)
            }
        }
    }
}

/// Answers a pending interactive question on a session of another computer.
pub fn resolve_question(
    session_id: &str,
    question_id: &str,
    answers: Vec<QuestionAnswer>,
) -> Result<(), String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let command = json!({
        "cmd": "answer_question",
        "id": session,
        "questionId": question_id,
        "answers": answers,
        "requestId": request_id(),
        "sentAt": crate::state::now_millis(),
    });
    run_acting(node, command).map(|_| wake())
}

/// Compacts context for a session on another computer.
pub fn compact(session_id: &str) -> Result<(), String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let command = json!({
        "cmd": "compact",
        "id": session,
        "requestId": request_id(),
        "sentAt": crate::state::now_millis(),
    });
    run_acting(node, command).map(|_| wake())
}

pub fn model_settings(session_id: &str) -> Result<CodexThreadModelSettings, String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let value = run_read(node, json!({ "cmd": "model_settings", "id": session }))?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub fn set_model_settings(
    session_id: &str,
    model: &str,
    effort: &str,
) -> Result<CodexThreadModelSettings, String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let command = json!({
        "cmd": "set_model_settings",
        "id": session,
        "model": model,
        "effort": effort,
        "requestId": request_id(),
        "sentAt": crate::state::now_millis(),
    });
    let value = run_acting(node, command)?;
    wake();
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub fn list_mcp_servers(session_id: &str, probe: bool) -> Result<Vec<McpServer>, String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let value = run_read(node, json!({ "cmd": "mcp_servers", "id": session, "probe": probe }))?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub fn toggle_mcp_server(
    session_id: &str,
    server_name: &str,
    enabled: bool,
) -> Result<McpActionResult, String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let command = json!({
        "cmd": "mcp_toggle",
        "id": session,
        "serverName": server_name,
        "enabled": enabled,
        "requestId": request_id(),
        "sentAt": crate::state::now_millis(),
    });
    let value = run_acting(node, command)?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub fn start_mcp_login(session_id: &str, server_name: &str) -> Result<String, String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let command = json!({
        "cmd": "mcp_login",
        "id": session,
        "serverName": server_name,
        "requestId": request_id(),
        "sentAt": crate::state::now_millis(),
    });
    let value = run_acting(node, command)?;
    Ok(value["loginId"].as_str().unwrap_or("remote-login").to_string())
}

pub fn logout_mcp_server(session_id: &str, server_name: &str) -> Result<McpActionResult, String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let command = json!({
        "cmd": "mcp_logout",
        "id": session,
        "serverName": server_name,
        "requestId": request_id(),
        "sentAt": crate::state::now_millis(),
    });
    let value = run_acting(node, command)?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub fn slash_commands(session_id: &str) -> Result<Vec<AgentSlashCommand>, String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let value = run_read(node, json!({ "cmd": "slash_commands", "id": session }))?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub fn search_paths(session_id: &str, query: &str) -> Result<Vec<PathMention>, String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let value = run_read(node, json!({ "cmd": "search_paths", "id": session, "query": query }))?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub fn list_notes(session_id: &str, query: Option<&str>) -> Result<Vec<SessionNote>, String> {
    let (node, session) = parse(session_id).ok_or("Not a session of another computer")?;
    let value = run_read(
        node,
        json!({ "cmd": "list_notes", "id": session, "query": query.unwrap_or_default() }),
    )?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub fn launch_options(node_id: &str) -> Result<Value, String> {
    run_read(node_id, json!({ "cmd": "launch_options" }))
}

pub fn launch_session(
    node_id: &str,
    agent: &str,
    project_id: &str,
    initial_prompt: Option<&str>,
) -> Result<(), String> {
    let command = json!({
        "cmd": "launch_session",
        "agent": agent,
        "projectId": project_id,
        "initialPrompt": initial_prompt,
        "requestId": request_id(),
        "sentAt": crate::state::now_millis(),
    });
    run_acting(node_id, command).map(|_| wake())
}

fn attachment_names_of(value: &Value) -> Vec<PromptAttachment> {
    value["attachmentNames"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .filter_map(|(index, item)| {
            let name = item.as_str()?.trim();
            if name.is_empty() {
                return None;
            }
            Some(PromptAttachment {
                id: format!("remote-att-{index}"),
                name: name.to_string(),
                mime_type: "application/octet-stream".into(),
                path: None,
                preview_data_url: String::new(),
            })
        })
        .collect()
}

fn conversation_activities(conversation: &Value) -> Vec<SessionActivity> {
    // The marks between the messages (a compaction, an interruption, a lost connection, a change of model).
    let events = conversation["events"].as_array().into_iter().flatten().filter_map(|event| {
        let kind = event["kind"].as_str().filter(|kind| matches!(*kind, "compact" | "interrupt" | "connection" | "model_change"))?;
        Some(SessionActivity {
            id: format!("remote-{}", event["id"].as_str()?),
            kind: kind.into(),
            title: String::new(),
            detail: event["detail"].as_str().map(str::to_string),
            status: "completed".into(),
            created_at: event["createdAt"].as_i64().unwrap_or_default(),
            files: Vec::new(),
            attachments: Vec::new(),
            append_detail: false,
        })
    });
    // Optional tool calls, commands, file diffs and subagent steps when the remote owner opted into activity details.
    let details = conversation["activities"].as_array().into_iter().flatten().filter_map(|item| {
        let id = item["id"].as_str()?;
        let kind = item["kind"].as_str()?;
        if matches!(kind, "prompt" | "message") {
            return None;
        }
        Some(SessionActivity {
            id: format!("remote-{id}"),
            kind: kind.into(),
            title: item["title"].as_str().unwrap_or_default().to_string(),
            detail: item["detail"].as_str().map(str::to_string),
            status: item["status"].as_str().unwrap_or("completed").to_string(),
            created_at: item["createdAt"].as_i64().unwrap_or_default(),
            files: item["files"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
            attachments: attachment_names_of(item),
            append_detail: false,
        })
    });
    conversation["messages"].as_array().into_iter().flatten().filter_map(|message| {
        let user = message["role"] == "user";
        Some(SessionActivity {
            id: format!("remote-{}", message["id"].as_str()?),
            kind: if user { "prompt" } else { "message" }.into(),
            title: String::new(),
            detail: message["text"].as_str().map(str::to_string),
            status: message["status"].as_str().unwrap_or("completed").to_string(),
            created_at: message["createdAt"].as_i64().unwrap_or_default(),
            files: Vec::new(),
            attachments: attachment_names_of(message),
            append_detail: false,
        })
    }).chain(events).chain(details).collect()
}

fn conversation_results(conversation: &Value) -> Vec<SessionResult> {
    conversation["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|result| {
            let id = result["id"].as_str()?;
            let file_changes = result["fileChanges"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|change| serde_json::from_value::<FileChangeStat>(change.clone()).ok())
                .collect();
            Some(SessionResult {
                id: format!("remote-{id}"),
                response: result["response"].as_str().unwrap_or_default().to_string(),
                created_at: result["createdAt"].as_i64().unwrap_or_default(),
                files: result["files"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect(),
                tests: Vec::new(),
                duration_ms: result["durationMs"].as_i64(),
                file_changes,
            })
        })
        .collect()
}

fn remote_profile() -> PermissionProfile {
    PermissionProfile {
        mode: crate::domain::AccessMode::Custom,
        label: "Remote".into(),
        approval_policy: "on-request".into(),
        approvals_reviewer: None,
        can_respond_from_lume: true,
        available_actions: vec![PermissionAction::AllowOnce, PermissionAction::Deny],
    }
}

/// One entry of the session list for a session of another computer.
fn session_of(
    node_id: &str,
    computer: &str,
    summary: &Value,
    conversation: Option<&Value>,
    permission: Option<&Value>,
    question: Option<&Value>,
) -> Option<AgentSession> {
    let id = summary["id"].as_str()?;
    let agent: AgentKind = serde_json::from_value(summary["agent"].clone()).unwrap_or(AgentKind::Unknown);
    let status: SessionStatus = serde_json::from_value(summary["status"].clone()).unwrap_or(SessionStatus::WaitingForInput);
    let project = summary["project"].as_str().unwrap_or_default();
    let pending_permission = permission.and_then(|value| {
        Some(PermissionRequest {
            id: value["id"].as_str()?.to_string(),
            kind: value["kind"].as_str().unwrap_or("command").to_string(),
            summary: value["summary"].as_str().unwrap_or_default().to_string(),
            resource: String::new(),
            risk: value["risk"].as_str().unwrap_or("medium").to_string(),
            requested_at: value["requestedAt"].as_str().unwrap_or_default().to_string(),
        })
    });
    let pending_question = question.and_then(|value| serde_json::from_value::<PendingQuestion>(value.clone()).ok());
    let mut activities = conversation.map(conversation_activities).unwrap_or_default();
    activities.sort_by_key(|activity| activity.created_at);
    let results = conversation.map(conversation_results).unwrap_or_default();
    Some(AgentSession {
        id: format!("{PREFIX}{node_id}:{id}"),
        agent,
        agent_label: summary["agentLabel"].as_str().unwrap_or("Agent").to_string(),
        session_name: summary["name"].as_str().unwrap_or_default().to_string(),
        project: if project.is_empty() { computer.to_string() } else { project.to_string() },
        source: SessionSource::Desktop,
        source_app: None,
        control_origin: SessionControlOrigin::Lume,
        status,
        status_label: summary["statusLabel"].as_str().unwrap_or_default().to_string(),
        started_at: summary["startedAt"].as_str().unwrap_or_default().to_string(),
        updated_at: summary["updatedAt"].as_i64().unwrap_or_default(),
        process_id: None,
        native_session_id: None,
        working_directory: None,
        permission_profile: remote_profile(),
        pending_permission,
        pending_question,
        last_response: None,
        results,
        activities,
        rate_limits: Vec::new(),
        rate_limits_error: None,
        prompt_token_usage: Vec::new(),
        forked_from: None,
        remote: Some(RemoteOrigin {
            computer_id: node_id.to_string(),
            computer: computer.to_string(),
            can_prompt: summary["canPrompt"].as_bool().unwrap_or(false),
            can_interrupt: summary["canInterrupt"].as_bool().unwrap_or(false),
        }),
        parent_session_id: None,
    })
}

/// Everything one computer shows: its sessions, the conversations of the most recent ones and what they wait for.
/// Errors from a computer that is offline or forbids a part are left out, never shown as sessions.
fn computer_sessions(directory: &Path, node_id: &str, previous: &[AgentSession]) -> Result<Vec<AgentSession>, String> {
    computer_sessions_with(
        node_id,
        previous,
        |commands| node_relay::query_many(directory, node_id, commands),
        |commands| node_relay::query_commands(directory, node_id, commands),
    )
}

fn lan_computer_sessions(directory: &Path, node_id: &str, previous: &[AgentSession]) -> Result<Vec<AgentSession>, String> {
    computer_sessions_with(
        node_id,
        previous,
        |commands| crate::node_client::query_many(directory, node_id, commands),
        |commands| crate::node_client::query_commands(directory, node_id, commands),
    )
}

fn computer_sessions_with(
    node_id: &str,
    previous: &[AgentSession],
    query_many: impl FnOnce(&[&str]) -> Result<Vec<Result<Value, String>>, String>,
    query_commands: impl FnOnce(&[Value]) -> Result<Vec<Result<Value, String>>, String>,
) -> Result<Vec<AgentSession>, String> {
    let mut answers = query_many(&["health", "sessions"])?.into_iter();
    let health = answers.next().ok_or("the Node did not answer")??;
    let snapshot = answers.next().ok_or("the Node did not answer")??;
    let computer = health["displayName"].as_str().unwrap_or(node_id).to_string();
    let mut summaries = snapshot["sessions"].as_array().cloned().unwrap_or_default();
    summaries.sort_by_key(|summary| std::cmp::Reverse(summary["updatedAt"].as_i64().unwrap_or_default()));
    // Read the most recent sessions plus any older session currently focused/open on demand.
    let focused_ids = focused_remote_ids_for(node_id);
    let mut selected_ids: Vec<String> = Vec::new();
    let mut selected_set: HashSet<String> = HashSet::new();
    for id in focused_ids {
        if summaries.iter().any(|summary| summary["id"].as_str() == Some(id.as_str()))
            && selected_set.insert(id.clone())
        {
            selected_ids.push(id);
        }
    }
    for summary in &summaries {
        if selected_ids.len() >= CONVERSATIONS + 4 {
            break;
        }
        let Some(id) = summary["id"].as_str() else { continue };
        if selected_ids.len() >= CONVERSATIONS && !selected_set.contains(id) {
            break;
        }
        if selected_set.insert(id.to_string()) {
            selected_ids.push(id.to_string());
        }
    }

    let mut commands = Vec::new();
    let mut wanted: Vec<(String, &'static str)> = Vec::new();
    for id in &selected_ids {
        let Some(summary) = summaries.iter().find(|item| item["id"].as_str() == Some(id.as_str())) else {
            continue;
        };
        if commands.len() >= 22 {
            break;
        }
        commands.push(json!({ "cmd": "session", "id": id }));
        wanted.push((id.clone(), "session"));
        if summary["needsPermission"] == true && commands.len() < 24 {
            commands.push(json!({ "cmd": "permission", "id": id }));
            wanted.push((id.clone(), "permission"));
        }
        if summary["needsAnswer"] == true && commands.len() < 24 {
            commands.push(json!({ "cmd": "question", "id": id }));
            wanted.push((id.clone(), "question"));
        }
    }
    let mut conversations: HashMap<String, Value> = HashMap::new();
    let mut permissions: HashMap<String, Value> = HashMap::new();
    let mut questions: HashMap<String, Value> = HashMap::new();
    let mut refusals: HashMap<String, String> = HashMap::new();
    if !commands.is_empty() {
        if let Ok(results) = query_commands(&commands) {
            for ((id, kind), result) in wanted.into_iter().zip(results) {
                match result {
                    Ok(value) if kind == "session" => { conversations.insert(id, value); }
                    Ok(value) if kind == "permission" && !value["permission"].is_null() => { permissions.insert(id, value["permission"].clone()); }
                    Ok(value) if kind == "question" && !value["question"].is_null() => { questions.insert(id, value["question"].clone()); }
                    Err(error) if kind == "session" => { refusals.insert(id, error); }
                    _ => {}
                }
            }
        }
    }
    Ok(summaries
        .iter()
        .filter_map(|summary| {
            let id = summary["id"].as_str()?;
            let mut session = session_of(node_id, &computer, summary, conversations.get(id), permissions.get(id), questions.get(id))?;
            if conversations.get(id).is_none() {
                // What was already read stays in view when one read fails; a refusal from the owner says so in the chat.
                if let Some(known) = previous.iter().find(|item| item.id == session.id) {
                    session.activities = known.activities.clone();
                    session.results = known.results.clone();
                }
                if let Some(error) = refusals.get(id).filter(|error| error.contains("not allowed")) {
                    session.activities.retain(|activity| activity.kind != "warning");
                    session.activities.push(SessionActivity {
                        id: format!("remote-refusal-{id}"),
                        kind: "warning".into(),
                        title: "Lume".into(),
                        detail: Some(if error.contains("conversations") {
                            "The owner of that computer has not allowed reading its conversations. / O dono daquele computador não liberou a leitura das conversas.".into()
                        } else {
                            error.clone()
                        }),
                        status: "completed".into(),
                        created_at: session.updated_at,
                        files: Vec::new(),
                        attachments: Vec::new(),
                        append_detail: false,
                    });
                }
            }
            Some(session)
        })
        .collect())
}

/// Keeps the remote sessions current while the app runs. A computer that misses a few reads keeps its sessions, so a
/// slow answer does not make them blink out of the list.
pub fn start(state: AppState, app: AppHandle) {
    let _ = thread::Builder::new().name("lume-remote-sessions".into()).spawn(move || {
        let mut known: HashMap<String, (Vec<AgentSession>, u32)> = HashMap::new();
        loop {
            if let Ok(directory) = directory() {
                let remotes = node_relay::remotes(&directory).unwrap_or_default();
                let lan_remotes = crate::node_client::remotes(&directory).unwrap_or_default();
                known.retain(|node_id, _| {
                    remotes.iter().any(|remote| &remote.node_id == node_id)
                        || lan_remotes.iter().any(|remote| &remote.node_id == node_id)
                });
                if let Ok(mut required) = AUTH_REQUIRED.get_or_init(|| Mutex::new(HashMap::new())).lock() {
                    required.retain(|node_id, _| remotes.iter().any(|remote| &remote.node_id == node_id) || lan_remotes.iter().any(|remote| &remote.node_id == node_id));
                }
                let losses = CONNECTION_LOSSES.get_or_init(|| Mutex::new(HashSet::new())).lock()
                    .map(|mut pending| std::mem::take(&mut *pending)).unwrap_or_default();
                for node_id in losses {
                    let relay = remotes.iter().find(|remote| remote.node_id == node_id);
                    let lan = lan_remotes.iter().find(|remote| remote.node_id == node_id);
                    let fingerprint = relay.map(|remote| remote.identity.fingerprint.as_str())
                        .or_else(|| lan.map(|remote| remote.identity.fingerprint.as_str()));
                    if fingerprint.is_some_and(|fingerprint| crate::node_auth::client_token(fingerprint).is_none()) {
                        let computer = known.get(&node_id).and_then(|entry| entry.0.first()).and_then(|session| session.remote.as_ref()).map(|origin| origin.computer.as_str()).unwrap_or(&node_id);
                        mark_auth_required(&app, &node_id, computer);
                    }
                }
                for remote in &remotes {
                    let has_lan = lan_remotes.iter().any(|lan| lan.node_id == remote.node_id);
                    let entry = known.entry(remote.node_id.clone()).or_insert_with(|| (Vec::new(), 0));
                    let outcome = computer_sessions(&directory, &remote.node_id, &entry.0).or_else(|relay_error| {
                        if has_lan && !relay_error.contains(crate::node_auth::OTP_REQUIRED) {
                            lan_computer_sessions(&directory, &remote.node_id, &entry.0)
                        } else {
                            Err(relay_error)
                        }
                    });
                    match outcome {
                        Ok(sessions) => { *entry = (sessions, 0); clear_auth_required(&app, &remote.node_id); }
                        Err(error) if error.contains(crate::node_auth::OTP_REQUIRED) => {
                            let computer = entry.0.first().and_then(|session| session.remote.as_ref()).map(|origin| origin.computer.clone()).unwrap_or_else(|| remote.node_id.clone());
                            entry.0.clear();
                            entry.1 = 0;
                            mark_auth_required(&app, &remote.node_id, &computer);
                        }
                        Err(_) => {
                            entry.1 += 1;
                            if entry.1 >= KEEP_ON_FAILURE {
                                entry.0.clear();
                            }
                        }
                    }
                }
                for remote in lan_remotes {
                    if remotes.iter().any(|relay| relay.node_id == remote.node_id) { continue; }
                    let entry = known.entry(remote.node_id.clone()).or_insert_with(|| (Vec::new(), 0));
                    match lan_computer_sessions(&directory, &remote.node_id, &entry.0) {
                        Ok(sessions) => { *entry = (sessions, 0); clear_auth_required(&app, &remote.node_id); }
                        Err(error) if error.contains(crate::node_auth::OTP_REQUIRED) => {
                            let computer = entry.0.first().and_then(|session| session.remote.as_ref()).map(|origin| origin.computer.clone()).unwrap_or_else(|| remote.node_id.clone());
                            entry.0.clear();
                            entry.1 = 0;
                            mark_auth_required(&app, &remote.node_id, &computer);
                        }
                        Err(_) => {
                            entry.1 += 1;
                            if entry.1 >= KEEP_ON_FAILURE {
                                entry.0.clear();
                            }
                            if crate::node_auth::client_token(&remote.identity.fingerprint).is_some()
                                && crate::node_client::remote_health(&directory, &remote.node_id, Duration::from_secs(2)).is_ok()
                            {
                                clear_auth_required(&app, &remote.node_id);
                            }
                        }
                    }
                }
            }
            let sessions = known.values().flat_map(|(sessions, _)| sessions.iter().cloned()).collect::<Vec<_>>();
            let streaming = is_any_focused_running(&sessions);
            let busy = sessions.iter().any(|session| matches!(session.status, SessionStatus::Running | SessionStatus::PermissionRequired));
            if state.replace_remote_sessions(sessions).unwrap_or(false) {
                protocol::emit_sessions_changed(&app);
            }
            // Sleep in short steps, so a prompt or focused session wakes up immediately.
            let interval = if streaming { STREAMING_REFRESH } else if busy { BUSY_REFRESH } else { REFRESH };
            let until = std::time::Instant::now() + interval;
            while std::time::Instant::now() < until && !WAKE.swap(false, std::sync::atomic::Ordering::AcqRel) {
                thread::sleep(Duration::from_millis(120));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remote_session_carries_its_computer_and_only_the_allowed_controls() {
        let summary = json!({ "id": "s1", "agent": "codex", "agentLabel": "Codex", "name": "Cart", "project": "shop", "status": "permission_required",
            "statusLabel": "Needs permission", "startedAt": "1", "updatedAt": 5, "needsPermission": true, "needsAnswer": false, "canPrompt": true, "canInterrupt": true });
        let conversation = json!({ "messages": [{ "id": "m2", "role": "assistant", "text": "Done.", "createdAt": 2 }, { "id": "m1", "role": "user", "text": "Fix it", "createdAt": 1 }], "events": [{ "id": "e1", "kind": "compact", "createdAt": 3 }, { "id": "e2", "kind": "command", "detail": "rm -rf /", "createdAt": 4 }] });
        let permission = json!({ "id": "perm", "kind": "command", "summary": "npm test", "risk": "low", "requestedAt": "now" });
        let session = session_of("node-1", "Home PC", &summary, Some(&conversation), Some(&permission), None).unwrap();
        assert_eq!(session.id, "remote:node-1:s1");
        assert_eq!(parse(&session.id), Some(("node-1", "s1")));
        assert_eq!((session.project.as_str(), session.remote.as_ref().unwrap().computer.as_str()), ("shop", "Home PC"));
        assert_eq!(session.activities.iter().map(|activity| activity.kind.as_str()).collect::<Vec<_>>(), ["prompt", "message", "compact"], "the marks come along, anything else is dropped");
        let capabilities = protocol::SessionCapabilities::for_session(&session);
        assert!(capabilities.can_prompt && capabilities.can_interrupt && capabilities.can_approve);
        assert!(!capabilities.can_terminate && !capabilities.can_attach_images && !capabilities.can_take_control);
        let blocked = session_of("node-1", "Home PC", &json!({ "id": "s2", "agent": "claude_code", "status": "running" }), None, None, None).unwrap();
        let capabilities = protocol::SessionCapabilities::for_session(&blocked);
        assert!(!capabilities.can_prompt && !capabilities.can_interrupt && !capabilities.can_approve, "an older Node says nothing, so nothing is offered");
    }

    #[test]
    fn remote_session_hydrates_pending_question_opt_in_details_and_focused_beyond_eight() {
        let summary = json!({
            "id": "s-old", "agent": "claude_code", "agentLabel": "Claude Code", "name": "Older chat",
            "project": "app", "status": "running", "statusLabel": "Working", "startedAt": "1",
            "updatedAt": 1, "needsPermission": false, "needsAnswer": true, "canPrompt": true, "canInterrupt": true
        });
        let conversation = json!({
            "messages": [
                { "id": "p1", "role": "user", "text": "Inspect", "createdAt": 1, "attachmentNames": ["spec.md"] },
                { "id": "m1", "role": "assistant", "text": "Working...", "createdAt": 3, "status": "running" }
            ],
            "events": [],
            "activities": [
                { "id": "f1", "kind": "file", "title": "src/main.rs", "detail": "+4 -1", "status": "completed", "createdAt": 2, "files": ["src/main.rs"] }
            ],
            "results": [
                { "id": "r1", "response": "Done", "createdAt": 4, "durationMs": 3200, "files": ["src/main.rs"], "fileChanges": [{ "path": "src/main.rs", "added": 4, "removed": 1 }] }
            ]
        });
        let question = json!({
            "id": "q-1",
            "requestedAt": "2026-12-16T12:00:00Z",
            "questions": [{ "id": "q1", "header": "Deploy", "question": "Proceed?", "isOther": false, "isSecret": false, "options": [{ "label": "Yes", "description": "Ship" }] }]
        });
        let session = session_of("node-1", "Work PC", &summary, Some(&conversation), None, Some(&question)).unwrap();
        assert_eq!(session.pending_question.as_ref().map(|q| q.id.as_str()), Some("q-1"));
        assert!(session.activities.iter().any(|item| item.kind == "file" && item.files == ["src/main.rs"]));
        assert!(session.activities.iter().any(|item| item.kind == "message" && item.status == "running"));
        assert!(session.activities.iter().any(|item| item.kind == "prompt" && item.attachments.len() == 1));
        assert_eq!(session.results.len(), 1);
        assert_eq!(session.results[0].duration_ms, Some(3200));

        // Focusing the 12th session fetches its conversation + question on demand even beyond CONVERSATIONS = 8.
        focus_session("remote:node-focus-test:s-12");
        let summaries: Vec<Value> = (1..=12)
            .map(|idx| json!({
                "id": format!("s-{idx}"), "agent": "codex", "agentLabel": "Codex", "name": format!("Chat {idx}"),
                "project": "app", "status": "waiting_for_input", "statusLabel": "Waiting", "startedAt": "1",
                "updatedAt": 100 - idx, "needsPermission": false, "needsAnswer": idx == 12, "canPrompt": true, "canInterrupt": true
            }))
            .collect();
        let mut requested_cmds = Vec::new();
        let fetched = computer_sessions_with(
            "node-focus-test",
            &[],
            |_| Ok(vec![Ok(json!({ "displayName": "Work PC" })), Ok(json!({ "sessions": summaries }))]),
            |commands| {
                requested_cmds = commands.to_vec();
                Ok(commands
                    .iter()
                    .map(|cmd| {
                        if cmd["cmd"] == "question" {
                            Ok(json!({ "question": question }))
                        } else {
                            Ok(json!({ "messages": [{ "id": "m1", "role": "assistant", "text": "Loaded on demand", "createdAt": 10 }], "events": [] }))
                        }
                    })
                    .collect())
            },
        ).unwrap();
        assert!(requested_cmds.iter().any(|cmd| cmd["cmd"] == "session" && cmd["id"] == "s-12"));
        assert!(requested_cmds.iter().any(|cmd| cmd["cmd"] == "question" && cmd["id"] == "s-12"));
        let twelfth = fetched.iter().find(|item| item.id == "remote:node-focus-test:s-12").unwrap();
        assert_eq!(twelfth.activities.len(), 1);
        assert_eq!(twelfth.pending_question.as_ref().map(|q| q.id.as_str()), Some("q-1"));
    }
}
