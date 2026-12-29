use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::Path,
    sync::mpsc,
    thread,
    time::Duration,
};

use chrono::DateTime;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sysinfo::{get_current_pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::{
    domain::{
        AccessMode, AgentKind, HookEvent, HookEventKind, InteractiveQuestion, PendingQuestion,
        PermissionAction, PermissionProfile, PermissionRequest, QuestionAnswer, QuestionOption,
        SessionActivity, SessionControlOrigin, SessionSource,
    },
    event_server,
    state::now_millis,
};

const MAX_HOOK_STDIN_BYTES: u64 = 2 * 1024 * 1024;
const HOOK_STDIN_READ_TIMEOUT: Duration = Duration::from_secs(2);

/// A variable Lume sets on the agents it starts. Tests read none of them, so they behave the same when run
/// from inside one of Lume's own chats (which inherits them).
fn lume_env(name: &str) -> Option<String> {
    if cfg!(test) {
        None
    } else {
        std::env::var(name).ok()
    }
}

pub fn run_hook(provider: &str) -> i32 {
    if runs_inside_grok(provider, std::env::var_os("GROK_HOOK_EVENT").is_some())
        || is_managed_acp_hook(
            provider,
            std::env::var(crate::acp_bridge::MANAGED_ACP_ENV).as_deref() == Ok("1"),
        )
    {
        return 0;
    }
    let fallback = antigravity_hook_output(provider).or_else(|| gemini_hook_output(provider));
    if is_antigravity_probe_hook(
        provider,
        std::env::var(crate::antigravity_stream::PROBE_ENV).as_deref() == Ok("1"),
    ) {
        if let Some(output) = fallback.and_then(|output| serde_json::to_string(&output).ok()) {
            println!("{output}");
        }
        return 0;
    }
    let output = read_hook_event(provider)
        .or(fallback)
        .and_then(|output| serde_json::to_string(&output).ok());
    if let Some(output) = output {
        println!("{output}");
    }
    0
}

fn is_antigravity_probe_hook(provider: &str, probe: bool) -> bool {
    probe && provider.split(':').next() == Some("antigravity")
}

/// Grok Build also runs the hooks in Claude's settings files and marks each run with
/// `GROK_HOOK_EVENT`. Such a run describes a Grok session, so Lume's Claude hook stays out of it.
fn runs_inside_grok(provider: &str, grok_marker: bool) -> bool {
    grok_marker && provider.split(':').next() == Some("claude")
}

/// Grok's built-in tools under the names Lume already classifies (commands, reads, edits).
fn grok_tool_name(name: &str) -> String {
    match name {
        "run_terminal_command" => "Bash",
        "read_file" => "Read",
        "search_replace" => "Edit",
        "grep" => "Grep",
        "list_dir" => "LS",
        "web_search" => "WebSearch",
        "spawn_subagent" => "Task",
        other => other,
    }
    .into()
}

/// A Grok that Lume started over ACP is already a Lume chat; its hooks would add a second session.
fn is_managed_acp_hook(provider: &str, managed: bool) -> bool {
    managed && provider.split(':').next() == Some("grok")
}

fn read_hook_event(provider: &str) -> Option<Value> {
    let input = read_hook_stdin()?;
    let raw: Value = serde_json::from_str(&input).ok()?;
    // Capture exact CLI identity even while the desktop is closed. Diagnostic
    // records remain opt-in; neither failure can block the provider's tool.
    let codex_context = crate::codex_identity_probe::observe_hook(provider, &raw);
    let event = map_event_with_context(provider, &raw, codex_context)?;
    let wait_for_decision = event.wait_for_decision;
    let is_question = matches!(event.event, HookEventKind::QuestionRequest);
    let payload = serde_json::to_string(&event).ok()?;
    if !wait_for_decision
        && matches!(
            event.agent,
            AgentKind::Antigravity | AgentKind::Gemini | AgentKind::Grok
        )
    {
        event_server::send_observation_event(&payload).ok()?;
        return None;
    }
    let response = event_server::send_event(&payload).ok()?;

    if provider == "claude" && wait_for_decision {
        if is_question {
            claude_question_output(response.question_answers, &raw)
        } else {
            claude_permission_output(response.action, &raw)
        }
    } else {
        None
    }
}

fn read_hook_stdin() -> Option<String> {
    read_hook_input_with_timeout(std::io::stdin(), HOOK_STDIN_READ_TIMEOUT)
}

fn read_hook_input_with_timeout<R>(reader: R, timeout: Duration) -> Option<String>
where
    R: Read + Send + 'static,
{
    let (sender, receiver) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("lume-hook-stdin".into())
        .spawn(move || {
            let _ = sender.send(read_bounded_hook_input(reader));
        })
        .ok()?;
    receiver.recv_timeout(timeout).ok()?.ok()
}

fn read_bounded_hook_input<R: Read>(reader: R) -> std::io::Result<String> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_HOOK_STDIN_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_HOOK_STDIN_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Hook input exceeds the size limit",
        ));
    }
    String::from_utf8(bytes)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))
}

fn antigravity_hook_output(provider: &str) -> Option<Value> {
    let (agent, event) = provider.split_once(':')?;
    if agent != "antigravity" {
        return None;
    }
    let event = if matches!(event, "PreToolUseAllow" | "PreToolUseAsk") {
        "PreToolUse"
    } else {
        event
    };

    Some(match event {
        // Preserve the CLI's native approval policy, including headless soft-denial.
        "PreToolUse" => json!({ "decision": "ask" }),
        "Stop" => json!({ "decision": "allow" }),
        _ => json!({}),
    })
}

fn gemini_hook_output(provider: &str) -> Option<Value> {
    (provider == "gemini").then(|| json!({}))
}

#[cfg(test)]
fn map_event(provider: &str, raw: &Value) -> Option<HookEvent> {
    map_event_with_context(provider, raw, None)
}

fn map_event_with_context(
    provider: &str,
    raw: &Value,
    codex_context: Option<(Option<u32>, SessionSource)>,
) -> Option<HookEvent> {
    let (provider, forced_hook_name) = provider
        .split_once(':')
        .map_or((provider, None), |(provider, event)| {
            (provider, Some(event))
        });
    let agent = match provider {
        "codex" => AgentKind::Codex,
        "claude" => AgentKind::ClaudeCode,
        "antigravity" => AgentKind::Antigravity,
        "gemini" => AgentKind::Gemini,
        "grok" => AgentKind::Grok,
        _ => return None,
    };
    // Subagents report through the same hooks; only the main conversation is a session.
    if provider == "grok" && string(raw, "subagentType").is_some() {
        return None;
    }
    if provider == "antigravity" && is_antigravity_subagent_hook(raw) {
        return None;
    }
    // Child hooks can reuse the parent's session ID. Drop their explicit
    // lineage before normalization loses it and before ancestry fallback can
    // turn them into root conversation activity. A root tool describing a
    // subagent still passes: tool_input/agent_id are not lineage markers.
    if provider == "codex"
        && (raw
            .get("parent_session_id")
            .is_some_and(|value| !value.is_null())
            || raw
                .get("parent_thread_id")
                .is_some_and(|value| !value.is_null())
            || raw.get("is_subagent").and_then(Value::as_bool) == Some(true)
            || raw
                .get("source")
                .is_some_and(|source| source.is_object() || source.as_str() == Some("subagent")))
    {
        return None;
    }
    let hook_name = forced_hook_name
        .map(str::to_string)
        .or_else(|| string(raw, "hook_event_name"))?;
    // Lume's streaming Claude process answers permissions and questions itself (`can_use_tool`);
    // the hook stays out so the request is not shown twice.
    if provider == "claude"
        && claude_stream_answers(
            &hook_name,
            raw,
            lume_env("LUME_CLAUDE_STREAM").as_deref(),
        )
    {
        return None;
    }
    let hook_name = if provider == "antigravity"
        && matches!(hook_name.as_str(), "PreToolUseAllow" | "PreToolUseAsk")
    {
        "PreToolUse".to_string()
    } else {
        hook_name
    };
    // The CLI's agent view starts background sessions that nobody has used yet.
    // Their start and idle events say nothing worth a card; the first real activity does.
    if provider == "claude"
        && matches!(
            hook_name.as_str(),
            "SessionStart" | "SessionEnd" | "Notification"
        )
        && string(raw, "session_id").is_some_and(|session_id| {
            crate::integrations::claude_background_session_unused(&session_id)
        })
    {
        return None;
    }
    // Claude's internal forks (recap, prompt suggestion) also fire SubagentStop and run tools of their
    // own, all tagged with an agent_id. Older versions leave their agent_type empty and newer ones call
    // it "claude"; real subagents carry the name of their role. Their text and tool calls are not part
    // of the conversation, so none of their events count.
    if provider == "claude"
        && (matches!(hook_name.as_str(), "SubagentStart" | "SubagentStop")
            || string(raw, "agent_id").is_some_and(|agent_id| !agent_id.trim().is_empty()))
        && string(raw, "agent_type").is_none_or(|agent_type| {
            let agent_type = agent_type.trim();
            agent_type.is_empty() || agent_type.eq_ignore_ascii_case("claude")
        })
    {
        return None;
    }
    // Antigravity and legacy Gemini hooks are observation-only. Their payloads
    // already contain a provider-native session identity, while traversing all
    // processes for every tool hook is both expensive and prone to associating
    // another same-workspace CLI process with this conversation.
    let managed_antigravity_stream = is_managed_antigravity_stream(
        provider,
        lume_env("LUME_ANTIGRAVITY_STREAM").as_deref(),
    );
    let (process_id, source, headless_resume, nested_in_agent, parent_native_session_id) =
        if matches!(&agent, AgentKind::Antigravity | AgentKind::Gemini) {
            (None, SessionSource::Cli, false, false, None)
        } else if provider == "codex" && codex_context.is_some() {
            let (pid, source) = codex_context?;
            (pid, source, false, false, None)
        } else {
            agent_process_context(provider, string(raw, "session_id").as_deref())
        };
    // Lume marks the processes it starts through their environment, and everything they start inherits it: an agent
    // run from a Lume chat's shell (a test, a subagent) would otherwise be taken for one of Lume's own conversations.
    let started_by_lume = !nested_in_agent;
    let managed_claude_prompt = provider == "claude"
        && started_by_lume
        && lume_env("LUME_CLAUDE_PROMPT_CAPTURE").as_deref() == Some("1");
    let event = match (provider, hook_name.as_str()) {
        (_, "SessionStart") => HookEventKind::SessionStarted,
        ("codex", "UserPromptSubmit") | ("claude", "UserPromptSubmit") => HookEventKind::Running,
        ("gemini", "BeforeAgent") => HookEventKind::Running,
        ("antigravity", "PreInvocation" | "PreToolUse" | "PostToolUse" | "PostInvocation") => {
            HookEventKind::Running
        }
        ("claude", "PreToolUse") if is_claude_question(raw) => HookEventKind::QuestionRequest,
        ("codex" | "claude", "PreToolUse") | ("gemini", "BeforeTool") => HookEventKind::Running,
        ("grok", "UserPromptSubmit" | "PostToolUse" | "PostToolUseFailure") => {
            HookEventKind::Running
        }
        ("grok", "PermissionDenied") => HookEventKind::Activity,
        ("grok", "StopCancelled") => HookEventKind::WaitingForInput,
        ("grok", "Notification")
            if string(raw, "notificationType").as_deref() == Some("permission_prompt") =>
        {
            HookEventKind::WaitingForInput
        }
        ("grok", "Stop") => HookEventKind::Completed,
        ("codex", "PostToolUse")
        | ("claude", "PostToolUse" | "PostToolUseFailure")
        | ("gemini", "AfterTool") => HookEventKind::Running,
        ("claude", "PostToolBatch")
        | ("claude", "InstructionsLoaded")
        | ("claude", "PermissionDenied")
        | ("claude", "SubagentStart" | "SubagentStop")
        | ("claude", "TaskCreated" | "TaskCompleted") => HookEventKind::Activity,
        (_, "PermissionRequest") => HookEventKind::PermissionRequest,
        ("gemini", "Notification")
            if string(raw, "notification_type").as_deref() == Some("ToolPermission") =>
        {
            HookEventKind::PermissionRequest
        }
        ("claude", "Notification")
            if matches!(
                string(raw, "notification_type").as_deref(),
                Some("idle_prompt" | "agent_needs_input")
            ) =>
        {
            HookEventKind::WaitingForInput
        }
        ("claude", "Notification")
            if string(raw, "notification_type").as_deref() == Some("agent_completed") =>
        {
            if managed_claude_prompt {
                HookEventKind::Activity
            } else if notification_reports_failure(raw) {
                HookEventKind::Failed
            } else {
                HookEventKind::Completed
            }
        }
        ("antigravity", "Stop") => antigravity_stop_event(raw),
        ("claude", "Stop" | "SessionEnd") if managed_claude_prompt => HookEventKind::Activity,
        ("codex", "Stop") | ("claude", "Stop") | ("gemini", "AfterAgent") => {
            HookEventKind::Completed
        }
        (_, "StopFailure") => HookEventKind::Failed,
        ("claude", "SessionEnd") if headless_resume => HookEventKind::Completed,
        (_, "SessionEnd") => HookEventKind::SessionEnded,
        _ => return None,
    };

    let session_id = string(raw, "session_id").or_else(|| string(raw, "conversationId"))?;
    let cwd = if provider == "antigravity" {
        antigravity_working_directory(raw).or_else(|| string(raw, "cwd"))
    } else {
        string(raw, "cwd").or_else(|| antigravity_working_directory(raw))
    };
    let source = if managed_antigravity_stream {
        SessionSource::Desktop
    } else {
        source
    };
    let process_id = (!headless_resume).then_some(process_id).flatten();
    let permission_mode = string(raw, "permission_mode");
    let is_permission = matches!(event, HookEventKind::PermissionRequest);
    let direct_response = provider == "claude"
        && (hook_name == "PermissionRequest" || matches!(event, HookEventKind::QuestionRequest));
    let permission_profile = if is_permission || permission_mode.is_some() {
        Some(permission_profile(
            provider,
            permission_mode.as_deref(),
            raw,
            direct_response,
        ))
    } else {
        None
    };
    let permission = if is_permission {
        Some(permission_request(provider, raw, &session_id))
    } else {
        None
    };
    let question = if matches!(event, HookEventKind::QuestionRequest) {
        claude_question_request(raw, &session_id)
    } else {
        None
    };
    let last_response = (!managed_antigravity_stream
        && matches!(
            &event,
            HookEventKind::Completed | HookEventKind::Failed | HookEventKind::SessionEnded
        ))
    .then(|| hook_response(raw))
    .flatten();
    let activity = if matches!(event, HookEventKind::QuestionRequest) {
        None
    } else {
        hook_activity(
            provider,
            hook_name.as_str(),
            raw,
            &session_id,
            last_response.as_deref(),
        )
    };
    let mut activities = if provider == "claude" {
        claude_transcript_activities(raw, &session_id)
    } else {
        Vec::new()
    };
    if let Some(changed) = activity
        .as_ref()
        .and_then(|command| command_file_activity(command, hook_name.as_str(), raw, cwd.as_deref()))
    {
        activities.push(changed);
    }
    // Lume's stream-json reader already receives each Antigravity step, tool output and result.
    // Keep only workspace resolution and git file diffs from shell commands, never a duplicate tool row.
    let (event, activity, event_status_label) = if managed_antigravity_stream {
        (HookEventKind::Activity, None, None)
    } else {
        let label = status_label(hook_name.as_str(), &event).map(str::to_string);
        (event, activity, label)
    };

    Some(HookEvent {
        event,
        session_id: if managed_antigravity_stream {
            format!("antigravity-stream:{session_id}")
        } else {
            format!("{provider}:{session_id}")
        },
        agent,
        agent_label: None,
        session_name: (provider == "claude")
            .then(|| string(raw, "transcript_path"))
            .flatten()
            .and_then(|path| crate::integrations::claude_transcript_title(Path::new(&path)))
            .or_else(|| {
                ["session_name", "thread_name", "conversation_name", "slug"]
                    .into_iter()
                    .find_map(|key| string(raw, key))
            }),
        project: cwd.as_deref().and_then(project_name),
        source: Some(source),
        source_app: None,
        control_origin: if started_by_lume && lume_env("LUME_MANAGED_SESSION").as_deref() == Some("1") {
            SessionControlOrigin::Lume
        } else {
            SessionControlOrigin::External
        },
        status_label: event_status_label,
        started_at: string(raw, "timestamp"),
        process_id,
        native_session_id: Some(session_id),
        working_directory: cwd,
        permission_profile,
        permission,
        question,
        last_response,
        activity,
        activities,
        wait_for_decision: direct_response,
        parent_native_session_id,
    })
}

fn is_managed_antigravity_stream(provider: &str, marker: Option<&str>) -> bool {
    provider == "antigravity" && marker == Some("1")
}

fn is_antigravity_subagent_hook(raw: &Value) -> bool {
    let parent = string(raw, "parentConversationId")
        .or_else(|| string(raw, "parent_conversation_id"))
        .is_some_and(|id| !id.trim().is_empty());
    if parent {
        return true;
    }
    match (
        string(raw, "conversationId").filter(|id| !id.trim().is_empty()),
        string(raw, "rootConversationId")
            .or_else(|| string(raw, "root_conversation_id"))
            .filter(|id| !id.trim().is_empty()),
    ) {
        (Some(conversation_id), Some(root_id)) => conversation_id != root_id,
        _ => false,
    }
}

fn hook_activity(
    provider: &str,
    hook_name: &str,
    raw: &Value,
    session_id: &str,
    last_response: Option<&str>,
) -> Option<SessionActivity> {
    if matches!(hook_name, "UserPromptSubmit" | "BeforeAgent") {
        let prompt = ["prompt", "user_prompt", "message"]
            .into_iter()
            .find_map(|key| string(raw, key));
        if let Some(text) = prompt.as_deref().filter(|_| provider == "claude") {
            let now = now_millis();
            if let Some(message) = claude_peer_message(text) {
                return Some(peer_message_activity(format!("{provider}:{session_id}:peer:{now}"), message, now));
            }
            if let Some(report) = claude_subagent_report(text) {
                let name = string(raw, "transcript_path").and_then(|path| claude_subagent_name(Path::new(&path), &report.agent_id));
                return Some(subagent_report_activity(session_id, report, name, &now.to_string(), now));
            }
        }
        let prompt = prompt
            // The hook also fires for Claude's own notices; they are not something the user said.
            .filter(|prompt| provider != "claude" || visible_claude_user_text(prompt))
            .map(|prompt| without_claude_image_notes(&unwrap_pasted_content(&prompt)).to_string());
        return prompt.map(|prompt| SessionActivity {
            id: format!("{provider}:{session_id}:prompt:{}", now_millis()),
            kind: "prompt".into(),
            title: "Prompt enviado".into(),
            detail: Some(truncate(prompt.trim(), 16 * 1024)),
            status: "completed".into(),
            created_at: now_millis(),
            files: Vec::new(),
            attachments: Vec::new(),
            append_detail: false,
        });
    }
    if matches!(hook_name, "Stop" | "AfterAgent") {
        return last_response.map(|response| SessionActivity {
            id: format!("{provider}:{session_id}:response:{}", now_millis()),
            kind: "message".into(),
            title: "Resposta do agente".into(),
            detail: Some(truncate(response, 32 * 1024)),
            status: "completed".into(),
            created_at: now_millis(),
            files: Vec::new(),
            attachments: Vec::new(),
            append_detail: false,
        });
    }
    if hook_name == "StopFailure" {
        let error = string(raw, "error_details")
            .or_else(|| string(raw, "errorDetails"))
            .or_else(|| string(raw, "last_assistant_message"))
            .or_else(|| string(raw, "lastAssistantMessage"))
            .or_else(|| string(raw, "error"))
            .unwrap_or_else(|| "Claude could not finish the response".into());
        return Some(SessionActivity {
            id: format!("{provider}:{session_id}:failure:{}", now_millis()),
            kind: "error".into(),
            title: "Agent error".into(),
            detail: Some(truncate(error.trim(), 16 * 1024)),
            status: "failed".into(),
            created_at: now_millis(),
            files: Vec::new(),
            attachments: Vec::new(),
            append_detail: false,
        });
    }
    if hook_name == "PermissionDenied" {
        let tool_name = string(raw, "tool_name").unwrap_or_else(|| "Tool".into());
        let resource = raw
            .get("tool_input")
            .and_then(resource_from_input)
            .unwrap_or_else(|| tool_name.clone());
        return Some(SessionActivity {
            id: format!(
                "{provider}:{session_id}:denied:{}",
                string(raw, "tool_use_id").unwrap_or_else(|| now_millis().to_string())
            ),
            kind: "permission".into(),
            title: format!("{tool_name} denied"),
            detail: string(raw, "reason").or(Some(resource)),
            status: "failed".into(),
            created_at: now_millis(),
            files: Vec::new(),
            attachments: Vec::new(),
            append_detail: false,
        });
    }
    if matches!(hook_name, "SubagentStart" | "SubagentStop") {
        let agent_id = string(raw, "agent_id").unwrap_or_else(|| now_millis().to_string());
        // Its task ("Review the login") tells two subagents apart; the type is often the same for all of them.
        let name = ["agent_transcript_path", "transcript_path"]
            .into_iter()
            .filter_map(|key| string(raw, key))
            .find_map(|path| claude_subagent_name(Path::new(&path), &agent_id))
            .or_else(|| string(raw, "agent_type"))
            .unwrap_or_else(|| "Subagent".into());
        return Some(SessionActivity {
            id: format!("{provider}:{session_id}:subagent:{agent_id}"),
            kind: "subagent".into(),
            title: name,
            detail: (hook_name == "SubagentStop")
                .then(|| hook_response(raw))
                .flatten(),
            status: if hook_name == "SubagentStart" {
                "running"
            } else {
                "completed"
            }
            .into(),
            created_at: now_millis(),
            files: Vec::new(),
            attachments: Vec::new(),
            append_detail: false,
        });
    }
    if matches!(hook_name, "TaskCreated" | "TaskCompleted") {
        let task_id = string(raw, "task_id").unwrap_or_else(|| now_millis().to_string());
        return Some(SessionActivity {
            id: format!("{provider}:{session_id}:task:{task_id}"),
            kind: "task".into(),
            title: string(raw, "task_subject").unwrap_or_else(|| "Agent task".into()),
            detail: string(raw, "task_description"),
            status: if hook_name == "TaskCreated" {
                "running"
            } else {
                "completed"
            }
            .into(),
            created_at: now_millis(),
            files: Vec::new(),
            attachments: Vec::new(),
            append_detail: false,
        });
    }
    // Claude loaded an instruction file (CLAUDE.md, a rules file, an imported memory): one event per file.
    if provider == "claude" && hook_name == "InstructionsLoaded" {
        let path = string(raw, "file_path")?;
        return Some(SessionActivity {
            id: format!("{provider}:{session_id}:instructions:{path}"),
            kind: "tool".into(),
            title: "Instructions".into(),
            detail: Some(path.clone()),
            status: "completed".into(),
            created_at: now_millis(),
            files: vec![path],
            attachments: Vec::new(),
            append_detail: false,
        });
    }
    if !matches!(
        hook_name,
        "PreToolUse" | "BeforeTool" | "PostToolUse" | "PostToolUseFailure" | "AfterTool"
    ) {
        return None;
    }

    if provider == "claude" {
        let tool_name = string(raw, "tool_name").unwrap_or_default();
        // Claude Code's own plumbing (loading tool schemas, scheduling a wake-up, entering a mode or a
        // worktree, the answer to a question it asked, a teammate message) is not work on the project:
        // shown as tool events, it read as stray messages around the reply.
        // A question it asks is shown as a question while it waits; only its answer is left out.
        if CLAUDE_INTERNAL_TOOLS.contains(&tool_name.as_str())
            && !(tool_name == "AskUserQuestion" && hook_name == "PreToolUse")
        {
            return None;
        }
        // The plan written before leaving plan mode is the session plan, not a tool call.
        if tool_name == "ExitPlanMode" {
            let plan = raw.get("tool_input").and_then(|input| string(input, "plan"))?;
            return Some(SessionActivity {
                id: format!(
                    "{provider}:{session_id}:plan:{}",
                    string(raw, "tool_use_id").unwrap_or_else(|| now_millis().to_string())
                ),
                kind: "plan_document".into(),
                title: "Plan".into(),
                detail: Some(truncate(plan.trim(), 48 * 1024)),
                status: "completed".into(),
                created_at: now_millis(),
                files: Vec::new(),
                attachments: Vec::new(),
                append_detail: false,
            });
        }
        // A skill is named, not dumped as its JSON input.
        if tool_name == "Skill" {
            let skill = raw.get("tool_input").and_then(|input| string(input, "skill"))?;
            return Some(SessionActivity {
                id: format!(
                    "{provider}:{session_id}:tool:{}",
                    string(raw, "tool_use_id").unwrap_or_else(|| now_millis().to_string())
                ),
                kind: "tool".into(),
                title: "Skill".into(),
                detail: Some(skill),
                status: match hook_name {
                    "PreToolUse" => "running",
                    "PostToolUseFailure" => "failed",
                    _ => "completed",
                }
                .into(),
                created_at: now_millis(),
                files: Vec::new(),
                attachments: Vec::new(),
                append_detail: false,
            });
        }
    }

    // Claude's task list is incremental (create, then update by id), so the whole list is read back
    // from disk once the tool has run and shown as a single todo.
    if provider == "claude"
        && string(raw, "tool_name")
            .is_some_and(|name| crate::integrations::is_claude_task_tool(&name))
    {
        if hook_name != "PostToolUse" {
            return None;
        }
        return Some(SessionActivity {
            id: format!("{provider}:{session_id}:todo:tasks"),
            kind: "tool".into(),
            title: "TodoWrite".into(),
            detail: Some(crate::integrations::claude_task_list_detail(session_id)?),
            status: "completed".into(),
            created_at: now_millis(),
            files: Vec::new(),
            attachments: Vec::new(),
            append_detail: false,
        });
    }

    let tool_call = raw.get("toolCall");
    let tool_name = string(raw, "tool_name")
        .or_else(|| string(raw, "tool"))
        .or_else(|| tool_call.and_then(|call| string(call, "name")))
        .map(|name| {
            if provider == "grok" {
                grok_tool_name(&name)
            } else {
                name
            }
        })
        .unwrap_or_else(|| "Ferramenta".into());
    let input = raw
        .get("tool_input")
        .or_else(|| raw.get("details"))
        .or_else(|| tool_call.and_then(|call| call.get("args")));
    let antigravity_tool_failed = provider == "antigravity"
        && hook_name == "PostToolUse"
        && string(raw, "error").is_some_and(|error| !error.trim().is_empty());
    let status = if antigravity_tool_failed {
        "failed"
    } else {
        match hook_name {
            "PreToolUse" | "BeforeTool" => "running",
            "PostToolUseFailure" => "failed",
            _ => "completed",
        }
    };
    let tool_id = string(raw, "tool_use_id")
        .or_else(|| string(raw, "tool_call_id"))
        .or_else(|| tool_call.and_then(|call| string(call, "id")).filter(|id| !id.is_empty()))
        .or_else(|| {
            raw.get("stepIdx")
                .and_then(Value::as_i64)
                .map(|id| id.to_string())
        })
        .unwrap_or_else(|| now_millis().to_string());
    let response_value = raw
        .get("tool_response")
        .or_else(|| raw.get("tool_result"))
        .or_else(|| raw.get("toolResponse"))
        .or_else(|| raw.get("result"));

    if provider == "antigravity" {
        if is_antigravity_internal_tool(&tool_name, input) {
            return None;
        }
        let error = string(raw, "error");
        let output_text = response_value.and_then(|value| match value {
            Value::String(text) => Some(text.clone()),
            _ => serde_json::to_string_pretty(value).ok(),
        });
        let presentation = antigravity_tool_presentation(
            &tool_name,
            input,
            None,
            output_text.as_deref(),
            response_value,
            error.as_deref(),
            status != "running",
        );
        let id = if presentation.kind == "subagent" {
            format!("antigravity:{session_id}:subagent:{tool_id}")
        } else {
            format!("antigravity:{session_id}:tool:{tool_id}")
        };
        return Some(SessionActivity {
            id,
            kind: presentation.kind.into(),
            title: truncate(&presentation.title, 240),
            detail: presentation
                .detail
                .map(|detail| truncate(&detail, presentation.detail_limit)),
            status: status.into(),
            created_at: now_millis(),
            files: presentation.files,
            attachments: Vec::new(),
            append_detail: false,
        });
    }

    // A tool with nothing to name (`{}`, `{"task_id":…}`) goes by its own name, never by its raw input.
    let resource = input
        .and_then(named_resource)
        .unwrap_or_else(|| tool_name.clone());
    let lower_tool = tool_name.to_lowercase();
    let is_todo_tool = lower_tool.contains("todo");
    let lower_resource = resource.to_lowercase();
    let is_command = lower_tool.contains("bash")
        || lower_tool.contains("shell")
        || lower_tool.contains("command");
    // An MCP tool is its own kind of event whatever its name says: `editJiraIssue` edits a ticket, not a file.
    let is_mcp = tool_name.starts_with("mcp__");
    let is_read_or_search = matches!(
        lower_tool.as_str(),
        "read" | "read_file" | "view_file" | "find_file" | "list_dir" | "list_directory"
    );
    let kind = if is_todo_tool || is_mcp || is_read_or_search {
        "tool"
    } else if is_command && is_test_command(&lower_resource) {
        "test"
    } else if is_command {
        "command"
    } else if ["write", "edit", "patch", "file"]
        .iter()
        .any(|needle| lower_tool.contains(needle))
    {
        "file"
    } else {
        "tool"
    };
    let result = response_value.and_then(|value| serde_json::to_string_pretty(value).ok());
    let input_detail = input
        .filter(|value| !value.as_object().is_some_and(serde_json::Map::is_empty))
        .and_then(|value| serde_json::to_string_pretty(value).ok());
    // Claude's edit tools report a structured patch or the old and new strings, never a diff:
    // build one so the review center can show the changed lines.
    let file_diff = (kind == "file")
        .then(|| {
            file_change_diff_for_tool(
                Some(&tool_name),
                input,
                raw.get("tool_response")
                    .or_else(|| raw.get("tool_result"))
                    .or_else(|| raw.get("toolResponse")),
            )
        })
        .flatten();
    let detail_limit = if file_diff.is_some() {
        48 * 1024
    } else if is_mcp {
        MCP_DETAIL_LIMIT + 1024
    } else {
        16 * 1024
    };
    let detail = if is_mcp {
        Some(mcp_activity_detail(
            input,
            response_value,
            string(raw, "error").as_deref(),
        ))
    } else if is_todo_tool {
        input_detail
    } else if file_diff.is_some() {
        file_diff
    } else {
        result.or(input_detail)
    };
    let files = if kind == "file" {
        input
            .and_then(named_resource)
            .into_iter()
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    Some(SessionActivity {
        id: format!("{provider}:{session_id}:tool:{tool_id}"),
        kind: kind.into(),
        title: truncate(if is_todo_tool || is_mcp { &tool_name } else { &resource }, 240),
        detail: detail.map(|detail| truncate(&detail, detail_limit)),
        status: status.into(),
        created_at: now_millis(),
        files,
        attachments: Vec::new(),
        append_detail: false,
    })
}

pub(crate) struct AntigravityToolPresentation {
    pub kind: &'static str,
    pub title: String,
    pub detail: Option<String>,
    pub detail_limit: usize,
    pub files: Vec<String>,
}

/// Antigravity tools that coordinate background agents or timers rather than work on the project.
pub(crate) fn is_antigravity_internal_tool(tool_name: &str, params: Option<&Value>) -> bool {
    match tool_name {
        "send_message" | "schedule" | "define_subagent" | "manage_subagents" => true,
        "swarm" => params
            .and_then(|params| params.get("action"))
            .and_then(Value::as_str)
            .is_some_and(|action| action != "add"),
        _ => false,
    }
}

fn canonical_antigravity_mcp_name(
    tool_name: &str,
    params: Option<&Value>,
    step: Option<&Value>,
) -> Option<String> {
    if tool_name.starts_with("mcp__") {
        return Some(tool_name.to_string());
    }
    let server = params
        .and_then(|params| {
            ["server_name", "serverName", "ServerName", "server"]
                .into_iter()
                .find_map(|key| params.get(key).and_then(Value::as_str))
        })
        .or_else(|| {
            step.and_then(|step| {
                step.pointer("/mcp_tool/server_name")
                    .or_else(|| step.pointer("/tool_info/server_name"))
                    .and_then(Value::as_str)
            })
        })
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let inner_tool = params
        .and_then(|params| {
            ["tool_name", "toolName", "ToolName"]
                .into_iter()
                .find_map(|key| params.get(key).and_then(Value::as_str))
        })
        .or_else(|| {
            step.and_then(|step| {
                step.pointer("/mcp_tool/tool_name")
                    .and_then(Value::as_str)
            })
        })
        .map(str::trim)
        .filter(|name| !name.is_empty());
    if let Some(server) = server {
        let tool = inner_tool.unwrap_or(tool_name);
        return Some(format!("mcp__{server}__{tool}"));
    }
    if let Some((server, tool)) = tool_name.split_once(':') {
        let server = server.trim();
        let tool = tool.trim();
        if !server.is_empty() && !tool.is_empty() && server != "default_api" {
            return Some(format!("mcp__{server}__{tool}"));
        }
    }
    None
}

pub(crate) fn antigravity_tool_presentation(
    tool_name: &str,
    params: Option<&Value>,
    step: Option<&Value>,
    output_text: Option<&str>,
    output_value: Option<&Value>,
    error: Option<&str>,
    done: bool,
) -> AntigravityToolPresentation {
    let first_param = |keys: &[&str]| {
        params.and_then(|params| {
            keys.iter().find_map(|key| {
                params
                    .get(*key)
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
            })
        })
    };
    let done_output = output_text
        .filter(|text| done && !text.is_empty())
        .map(str::to_string);
    let clean_error = error
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string);
    let pretty_params = || {
        params
            .and_then(Value::as_object)
            .filter(|map| !map.is_empty())
            .and_then(|map| serde_json::to_string_pretty(map).ok())
    };

    if let Some(mcp_title) = canonical_antigravity_mcp_name(tool_name, params, step) {
        let result_val = done
            .then(|| {
                output_value.cloned().or_else(|| {
                    output_text
                        .filter(|text| !text.is_empty())
                        .map(|text| Value::String(text.to_string()))
                })
            })
            .flatten();
        return AntigravityToolPresentation {
            kind: "tool",
            title: mcp_title,
            detail: Some(mcp_activity_detail(params, result_val.as_ref(), error)),
            detail_limit: MCP_DETAIL_LIMIT + 1024,
            files: Vec::new(),
        };
    }

    match tool_name {
        "invoke_subagent" => AntigravityToolPresentation {
            kind: "subagent",
            title: first_param(&["Role", "TypeName", "role", "type_name"])
                .unwrap_or("Subagent")
                .to_string(),
            detail: done_output
                .or_else(|| first_param(&["Prompt", "prompt"]).map(str::to_string))
                .or(clean_error),
            detail_limit: 32 * 1024,
            files: Vec::new(),
        },
        "swarm" if first_param(&["action"]) == Some("add") => AntigravityToolPresentation {
            kind: "subagent",
            title: first_param(&["name"]).unwrap_or("Swarm worker").to_string(),
            detail: done_output
                .or_else(|| first_param(&["brief"]).map(str::to_string))
                .or(clean_error),
            detail_limit: 32 * 1024,
            files: Vec::new(),
        },
        "edit_file"
        | "write_file"
        | "create_file"
        | "write_to_file"
        | "replace_file_content"
        | "multi_replace_file_content" => {
            let path = first_param(&[
                "Path",
                "TargetFile",
                "file_path",
                "filePath",
                "AbsolutePath",
                "path",
            ])
            .or_else(|| {
                step.and_then(|step| {
                    step.pointer("/edit_file/file_path")
                        .or_else(|| step.pointer("/create_file/file_path"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                })
            });
            if let Some(path) = path {
                let diff = file_change_diff_for_tool(Some(tool_name), params, step);
                AntigravityToolPresentation {
                    kind: "file",
                    title: path.to_string(),
                    detail: diff.or(done_output).or(clean_error),
                    detail_limit: 48 * 1024,
                    files: vec![path.to_string()],
                }
            } else {
                AntigravityToolPresentation {
                    kind: "tool",
                    title: first_param(&["toolSummary"]).unwrap_or(tool_name).to_string(),
                    detail: done_output.or_else(pretty_params).or(clean_error),
                    detail_limit: 32 * 1024,
                    files: Vec::new(),
                }
            }
        }
        "read_file" | "view_file" => {
            let path = first_param(&["Path", "AbsolutePath", "file_path", "filePath", "path"])
                .or_else(|| {
                    step.and_then(|step| {
                        step.pointer("/view_file/file_path")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|value| !value.is_empty())
                    })
                });
            AntigravityToolPresentation {
                kind: "tool",
                title: path
                    .map(|path| format!("Read · {path}"))
                    .or_else(|| first_param(&["toolSummary"]).map(str::to_string))
                    .unwrap_or_else(|| "Read".into()),
                detail: done_output
                    .or_else(|| path.map(str::to_string))
                    .or(clean_error),
                detail_limit: 32 * 1024,
                files: Vec::new(),
            }
        }
        "skill_lookup" => AntigravityToolPresentation {
            kind: "tool",
            title: "Skill".into(),
            detail: first_param(&["name", "skill", "Skill"])
                .map(str::to_string)
                .or(done_output)
                .or(clean_error),
            detail_limit: 16 * 1024,
            files: Vec::new(),
        },
        "list_dir" | "list_directory" => {
            let dir = first_param(&["DirectoryPath", "Path", "directory_path", "path"]).or_else(
                || {
                    step.and_then(|step| {
                        step.pointer("/list_directory/directory_path")
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|value| !value.is_empty())
                    })
                },
            );
            AntigravityToolPresentation {
                kind: "tool",
                title: dir
                    .map(|dir| format!("ls {dir}"))
                    .or_else(|| first_param(&["toolSummary"]).map(str::to_string))
                    .unwrap_or_else(|| tool_name.to_string()),
                detail: done_output
                    .or_else(|| dir.map(str::to_string))
                    .or(clean_error),
                detail_limit: 32 * 1024,
                files: Vec::new(),
            }
        }
        "grep_search" | "search_directory" => {
            let query = first_param(&["Query", "query"]).or_else(|| {
                step.and_then(|step| {
                    step.pointer("/search_directory/query")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                })
            });
            let dir = first_param(&["SearchPath", "directory_path", "Path", "path"]);
            AntigravityToolPresentation {
                kind: "tool",
                title: query
                    .map(|query| format!("Grep · {query}"))
                    .or_else(|| first_param(&["toolSummary"]).map(str::to_string))
                    .unwrap_or_else(|| tool_name.to_string()),
                detail: done_output
                    .or_else(|| dir.map(str::to_string))
                    .or(clean_error),
                detail_limit: 32 * 1024,
                files: Vec::new(),
            }
        }
        "find_by_name" | "find_file" => {
            let pattern = first_param(&["Pattern", "query", "Query"]).or_else(|| {
                step.and_then(|step| {
                    step.pointer("/find_file/query")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                })
            });
            let dir = first_param(&["SearchDirectory", "directory_path", "Path", "path"]);
            AntigravityToolPresentation {
                kind: "tool",
                title: pattern
                    .map(|pattern| format!("Search files · {pattern}"))
                    .or_else(|| first_param(&["toolSummary"]).map(str::to_string))
                    .unwrap_or_else(|| tool_name.to_string()),
                detail: done_output
                    .or_else(|| dir.map(str::to_string))
                    .or(clean_error),
                detail_limit: 32 * 1024,
                files: Vec::new(),
            }
        }
        "search_web" => {
            let query = first_param(&["query", "Query"]).or_else(|| {
                step.and_then(|step| {
                    step.pointer("/search_web/query")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                })
            });
            let domain = first_param(&["domain", "Domain"]);
            AntigravityToolPresentation {
                kind: "tool",
                title: query
                    .map(|query| format!("Web search · {query}"))
                    .or_else(|| first_param(&["toolSummary"]).map(str::to_string))
                    .unwrap_or_else(|| "Web search".into()),
                detail: done_output
                    .or_else(|| domain.map(str::to_string))
                    .or(clean_error),
                detail_limit: 32 * 1024,
                files: Vec::new(),
            }
        }
        "read_url_content" => {
            let url = first_param(&["Url", "url"]).or_else(|| {
                step.and_then(|step| {
                    step.pointer("/read_url_content/url")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                })
            });
            AntigravityToolPresentation {
                kind: "tool",
                title: url
                    .map(|url| format!("Open URL · {url}"))
                    .or_else(|| first_param(&["toolSummary"]).map(str::to_string))
                    .unwrap_or_else(|| "Open URL".into()),
                detail: done_output
                    .or_else(|| url.map(str::to_string))
                    .or(clean_error),
                detail_limit: 32 * 1024,
                files: Vec::new(),
            }
        }
        "run_command" => {
            let command = first_param(&["CommandLine", "command", "command_line"]).or_else(|| {
                step.and_then(|step| {
                    step.pointer("/run_command/command_line")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                })
            });
            let summary = first_param(&["toolSummary"]);
            let title = command.or(summary).unwrap_or("run_command");
            let kind = if is_test_command(&title.to_lowercase()) {
                "test"
            } else {
                "command"
            };
            AntigravityToolPresentation {
                kind,
                title: title.to_string(),
                detail: done_output
                    .or(clean_error)
                    .or_else(|| summary.or(command).map(str::to_string)),
                detail_limit: 32 * 1024,
                files: Vec::new(),
            }
        }
        "manage_task" => AntigravityToolPresentation {
            kind: "tool",
            title: first_param(&["Action", "toolSummary"])
                .unwrap_or("manage_task")
                .to_string(),
            detail: done_output.or_else(pretty_params).or(clean_error),
            detail_limit: 32 * 1024,
            files: Vec::new(),
        },
        "run_workflow" => AntigravityToolPresentation {
            kind: "tool",
            title: first_param(&["Description", "ScriptPath", "toolSummary"])
                .unwrap_or("Workflow")
                .to_string(),
            detail: done_output
                .or_else(|| first_param(&["ScriptPath"]).map(str::to_string))
                .or(clean_error),
            detail_limit: 32 * 1024,
            files: Vec::new(),
        },
        "generate_image" => AntigravityToolPresentation {
            kind: "tool",
            title: first_param(&["image_name", "ImageName", "prompt", "Prompt"])
                .map(|label| format!("Generate image · {label}"))
                .unwrap_or_else(|| "Generate image".into()),
            detail: done_output
                .or_else(|| first_param(&["prompt", "Prompt"]).map(str::to_string))
                .or(clean_error),
            detail_limit: 32 * 1024,
            files: Vec::new(),
        },
        "ask_question" => {
            let question = params
                .and_then(|params| params.pointer("/questions/0/question"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty());
            AntigravityToolPresentation {
                kind: "tool",
                title: question.unwrap_or("Question").to_string(),
                detail: done_output.or(clean_error),
                detail_limit: 16 * 1024,
                files: Vec::new(),
            }
        }
        _ => AntigravityToolPresentation {
            kind: "tool",
            title: first_param(&["toolSummary", "toolAction"])
                .unwrap_or(tool_name)
                .to_string(),
            detail: done_output.or_else(pretty_params).or(clean_error),
            detail_limit: 32 * 1024,
            files: Vec::new(),
        },
    }
}

const MCP_DETAIL_LIMIT: usize = 30 * 1024;

/// An MCP answer as plain data: its content blocks of text are joined, and parsed when they hold JSON.
pub(crate) fn mcp_answer_value(result: &Value) -> Value {
    let text = match result {
        Value::Array(blocks) if !blocks.is_empty() && blocks.iter().all(|block| block.get("text").is_some()) => {
            Some(blocks.iter().filter_map(|block| block["text"].as_str()).collect::<Vec<_>>().join("\n"))
        }
        Value::String(text) => Some(text.clone()),
        _ => None,
    };
    match text {
        Some(text) => serde_json::from_str(&text).unwrap_or(Value::String(text)),
        None => result.clone(),
    }
}

/// The tickets a Jira answer lists, reduced to what the chat shows of each, in the same shape as the answer.
pub(crate) fn mcp_issue_digest(result: &Value, limit: usize, summary_chars: usize) -> Option<Value> {
    let answer = mcp_answer_value(result);
    let holder = answer.get("data").filter(|data| data.is_object()).unwrap_or(&answer);
    let issues = holder.get("issues")?.as_array()?;
    let kept: Vec<Value> = issues
        .iter()
        .filter_map(|issue| {
            let key = issue.get("key")?.as_str()?;
            let summary = issue.pointer("/fields/summary").and_then(Value::as_str).unwrap_or("");
            let status = issue.pointer("/fields/status/name").and_then(Value::as_str).unwrap_or("");
            Some(json!({ "key": key, "fields": { "summary": truncate(summary, summary_chars), "status": { "name": status } } }))
        })
        .take(limit)
        .collect();
    Some(json!({ "issues": kept, "total": issues.len(), "isLast": holder.get("isLast").cloned().unwrap_or(Value::Bool(true)) }))
}

/// The issues or pull requests a GitHub answer lists (a bare array, `{items}`, `{issues}`, `{pull_requests}`),
/// reduced to their number, title and state, as `{items, total_count}`.
pub(crate) fn mcp_github_digest(result: &Value, limit: usize, title_chars: usize) -> Option<Value> {
    let answer = mcp_answer_value(result);
    let list = match &answer {
        Value::Array(list) => list,
        Value::Object(map) => ["items", "issues", "pull_requests", "pullRequests"]
            .iter()
            .find_map(|key| map.get(*key).and_then(Value::as_array))?,
        _ => return None,
    };
    let kept: Vec<Value> = list
        .iter()
        .filter_map(|item| {
            let number = item.get("number")?.as_u64()?;
            let mut entry = json!({
                "number": number,
                "title": truncate(item.get("title").and_then(Value::as_str).unwrap_or(""), title_chars),
                "state": item.get("state").cloned().unwrap_or(Value::Null),
            });
            for key in ["merged", "merged_at", "draft"] {
                if let Some(value) = item.get(key).filter(|value| !value.is_null()) {
                    entry[key] = value.clone();
                }
            }
            Some(entry)
        })
        .take(limit)
        .collect();
    if kept.is_empty() {
        return None;
    }
    let total = answer
        .get("total_count")
        .or_else(|| answer.get("totalCount"))
        .and_then(Value::as_u64)
        .unwrap_or(list.len() as u64);
    Some(json!({ "items": kept, "total_count": total }))
}

/// The tickets, issues or pull requests an MCP answer lists, kept as a smaller list of the same kind.
pub(crate) fn mcp_list_digest(result: &Value, limit: usize, text_chars: usize) -> Option<Value> {
    mcp_issue_digest(result, limit, text_chars).or_else(|| mcp_github_digest(result, limit, text_chars))
}

/// What an MCP tool was asked and what it answered, as one JSON object the chat reads back (`{input, result, error}`).
/// A call too large to keep whole stays valid JSON: the biggest parts become truncated text.
fn mcp_activity_detail(input: Option<&Value>, result: Option<&Value>, error: Option<&str>) -> String {
    let mut object = serde_json::Map::new();
    if let Some(input) = input {
        object.insert("input".into(), input.clone());
    }
    if let Some(result) = result {
        object.insert("result".into(), result.clone());
    }
    if let Some(error) = error.filter(|error| !error.trim().is_empty()) {
        object.insert("error".into(), Value::String(truncate(error, 2 * 1024)));
    }
    let render = |object: &serde_json::Map<String, Value>| Value::Object(object.clone()).to_string();
    let mut text = render(&object);
    // A long list keeps its tickets: only what the chat shows of each one has to fit.
    if text.len() > MCP_DETAIL_LIMIT {
        if let Some(digest) = object.get("result").and_then(|result| mcp_list_digest(result, 120, 160)) {
            object.insert("result".into(), digest);
            text = render(&object);
        }
    }
    for (key, keep) in [("result", 12 * 1024), ("input", 8 * 1024), ("result", 2 * 1024), ("input", 2 * 1024)] {
        if text.len() <= MCP_DETAIL_LIMIT {
            break;
        }
        if let Some(value) = object.get(key) {
            let shortened = truncate(&value.to_string(), keep);
            object.insert(key.into(), Value::String(shortened));
            text = render(&object);
        }
    }
    text
}

/// The files a shell command changed, as a file edit after it. Before the command runs the hook keeps a
/// copy of the repository's changed files to compare against once it has run.
fn command_file_activity(
    command: &SessionActivity,
    hook_name: &str,
    raw: &Value,
    cwd: Option<&str>,
) -> Option<SessionActivity> {
    if !matches!(command.kind.as_str(), "command" | "test") {
        return None;
    }
    // Without the tool's own id the run before cannot be matched with the run after.
    string(raw, "tool_use_id")
        .or_else(|| string(raw, "tool_call_id"))
        .or_else(|| {
            raw.get("toolCall")
                .and_then(|call| string(call, "id"))
                .filter(|id| !id.is_empty())
        })?;
    match hook_name {
        "PreToolUse" | "BeforeTool" => {
            crate::command_file_changes::remember_before(&command.id, cwd?, &command.title);
            None
        }
        "PostToolUse" | "PostToolUseFailure" | "AfterTool" => {
            let changes = crate::command_file_changes::changes_after(&command.id)?;
            let title = match changes.files.as_slice() {
                [only] => only.clone(),
                files => format!("{} files changed", files.len()),
            };
            Some(SessionActivity {
                id: format!("{}:files", command.id),
                kind: "file".into(),
                title,
                detail: (!changes.diff.is_empty()).then_some(changes.diff),
                status: "completed".into(),
                // Right after the command, so it reads as what the command did.
                created_at: command.created_at + 1,
                files: changes.files,
                attachments: Vec::new(),
                append_detail: false,
            })
        }
        _ => None,
    }
}

/// A unified diff for a file edit made with an edit tool, when its payload allows one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DiffOp<'a> {
    Equal(&'a str),
    Delete(&'a str),
    Insert(&'a str),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MyersMove {
    Down,
    Right,
}

fn myers_choose_move(
    prev: &[Option<usize>],
    d: usize,
    k: isize,
    n: usize,
    m: usize,
) -> Option<(usize, MyersMove)> {
    let d_i = d as isize;
    let prev_idx = |diag: isize| ((diag + (d_i - 1)) / 2) as usize;
    let down = (k < d_i)
        .then(|| prev[prev_idx(k + 1)])
        .flatten()
        .filter(|&x| (x as isize - k) <= m as isize);
    let right = (k > -d_i)
        .then(|| prev[prev_idx(k - 1)])
        .flatten()
        .map(|x| x + 1)
        .filter(|&x| x <= n);
    match (down, right) {
        (Some(dx), Some(rx)) => {
            if rx > dx {
                Some((rx, MyersMove::Right))
            } else {
                Some((dx, MyersMove::Down))
            }
        }
        (Some(dx), None) => Some((dx, MyersMove::Down)),
        (None, Some(rx)) => Some((rx, MyersMove::Right)),
        (None, None) => None,
    }
}

fn myers_line_ops<'a>(old_lines: &[&'a str], new_lines: &[&'a str]) -> Vec<DiffOp<'a>> {
    const MAX_D: usize = 512;
    let n = old_lines.len();
    let m = new_lines.len();
    let max_d = (n + m).min(MAX_D);
    let mut trace: Vec<Vec<Option<usize>>> = Vec::new();

    let mut x0 = 0usize;
    while x0 < n && x0 < m && old_lines[x0] == new_lines[x0] {
        x0 += 1;
    }
    trace.push(vec![Some(x0)]);
    let mut found_d = (x0 == n && x0 == m).then_some(0usize);

    if found_d.is_none() {
        'search: for d in 1..=max_d {
            let prev = trace.last().expect("previous Myers frontier");
            let mut next = vec![None; d + 1];
            let d_i = d as isize;
            for (step, slot) in next.iter_mut().enumerate() {
                let k = -d_i + (step as isize) * 2;
                let Some((mut x, _)) = myers_choose_move(prev, d, k, n, m) else {
                    continue;
                };
                while x < n
                    && (x as isize - k) < m as isize
                    && old_lines[x] == new_lines[(x as isize - k) as usize]
                {
                    x += 1;
                }
                *slot = Some(x);
                if x == n && (x as isize - k) == m as isize {
                    trace.push(next);
                    found_d = Some(d);
                    break 'search;
                }
            }
            trace.push(next);
        }
    }

    let Some(final_d) = found_d else {
        let mut ops = Vec::with_capacity(n + m);
        ops.extend(old_lines.iter().copied().map(DiffOp::Delete));
        ops.extend(new_lines.iter().copied().map(DiffOp::Insert));
        return ops;
    };

    let mut reversed = Vec::new();
    let mut x = n;
    let mut y = m;
    for d in (1..=final_d).rev() {
        let k = x as isize - y as isize;
        let (start_x, mv) =
            myers_choose_move(&trace[d - 1], d, k, n, m).expect("valid Myers backtrack step");
        let start_y = (start_x as isize - k) as usize;
        while x > start_x && y > start_y {
            x -= 1;
            y -= 1;
            reversed.push(DiffOp::Equal(old_lines[x]));
        }
        match mv {
            MyersMove::Down => {
                y -= 1;
                reversed.push(DiffOp::Insert(new_lines[y]));
            }
            MyersMove::Right => {
                x -= 1;
                reversed.push(DiffOp::Delete(old_lines[x]));
            }
        }
    }
    while x > 0 && y > 0 {
        x -= 1;
        y -= 1;
        reversed.push(DiffOp::Equal(old_lines[x]));
    }
    reversed.reverse();
    reversed
}

/// Builds standard unified diff hunks from old and new lines so unchanged context lines
/// inside a replacement block are not counted as deleted and re-added.
pub(crate) fn unified_diff_hunks(
    old_lines: &[&str],
    new_lines: &[&str],
    base_old: usize,
    base_new: usize,
    context: usize,
) -> String {
    let mut prefix = 0usize;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines[prefix] == new_lines[prefix]
    {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < old_lines.len() - prefix
        && suffix < new_lines.len() - prefix
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }
    let old_mid = &old_lines[prefix..old_lines.len() - suffix];
    let new_mid = &new_lines[prefix..new_lines.len() - suffix];
    if old_mid.is_empty() && new_mid.is_empty() {
        return String::new();
    }

    let mut ops = Vec::with_capacity(prefix + old_mid.len() + new_mid.len() + suffix);
    ops.extend(old_lines[..prefix].iter().copied().map(DiffOp::Equal));
    ops.extend(myers_line_ops(old_mid, new_mid));
    ops.extend(
        old_lines[old_lines.len() - suffix..]
            .iter()
            .copied()
            .map(DiffOp::Equal),
    );

    // Put deletions before insertions within each contiguous changed run, matching git diff.
    let mut run_start = 0usize;
    while run_start < ops.len() {
        if matches!(ops[run_start], DiffOp::Equal(_)) {
            run_start += 1;
            continue;
        }
        let mut run_end = run_start;
        while run_end < ops.len() && !matches!(ops[run_end], DiffOp::Equal(_)) {
            run_end += 1;
        }
        let mut deletes = Vec::new();
        let mut inserts = Vec::new();
        for op in &ops[run_start..run_end] {
            match *op {
                DiffOp::Delete(line) => deletes.push(DiffOp::Delete(line)),
                DiffOp::Insert(line) => inserts.push(DiffOp::Insert(line)),
                DiffOp::Equal(_) => {}
            }
        }
        for (slot, op) in ops[run_start..run_end]
            .iter_mut()
            .zip(deletes.into_iter().chain(inserts))
        {
            *slot = op;
        }
        run_start = run_end;
    }

    let mut positions = Vec::with_capacity(ops.len());
    let mut old_line = base_old;
    let mut new_line = base_new;
    for op in &ops {
        positions.push((old_line, new_line));
        match op {
            DiffOp::Equal(_) => {
                old_line += 1;
                new_line += 1;
            }
            DiffOp::Delete(_) => {
                old_line += 1;
            }
            DiffOp::Insert(_) => {
                new_line += 1;
            }
        }
    }

    let mut hunks: Vec<(usize, usize)> = Vec::new();
    for (idx, op) in ops.iter().enumerate() {
        if matches!(op, DiffOp::Equal(_)) {
            continue;
        }
        let start = idx.saturating_sub(context);
        let end = (idx + 1 + context).min(ops.len());
        if let Some((_, prev_end)) = hunks.last_mut() {
            if start <= *prev_end {
                *prev_end = (*prev_end).max(end);
                continue;
            }
        }
        hunks.push((start, end));
    }

    let mut out = String::new();
    for (h_start, h_end) in hunks {
        let mut old_count = 0usize;
        let mut new_count = 0usize;
        for op in &ops[h_start..h_end] {
            match op {
                DiffOp::Equal(_) => {
                    old_count += 1;
                    new_count += 1;
                }
                DiffOp::Delete(_) => old_count += 1,
                DiffOp::Insert(_) => new_count += 1,
            }
        }
        let (raw_old, raw_new) = positions[h_start];
        let old_start = if old_count == 0 {
            raw_old.saturating_sub(1)
        } else {
            raw_old
        };
        let new_start = if new_count == 0 {
            raw_new.saturating_sub(1)
        } else {
            raw_new
        };
        out.push_str(&format!(
            "@@ -{old_start},{old_count} +{new_start},{new_count} @@\n"
        ));
        for op in &ops[h_start..h_end] {
            match op {
                DiffOp::Equal(line) => {
                    out.push(' ');
                    out.push_str(line);
                    out.push('\n');
                }
                DiffOp::Delete(line) => {
                    out.push('-');
                    out.push_str(line);
                    out.push('\n');
                }
                DiffOp::Insert(line) => {
                    out.push('+');
                    out.push_str(line);
                    out.push('\n');
                }
            }
        }
    }
    out
}

#[cfg(test)]
fn file_change_diff(input: Option<&Value>, response: Option<&Value>) -> Option<String> {
    file_change_diff_for_tool(None, input, response)
}

pub(crate) fn file_change_diff_for_tool(
    tool_name: Option<&str>,
    input: Option<&Value>,
    response: Option<&Value>,
) -> Option<String> {
    let path = response
        .and_then(|value| {
            string(value, "filePath")
                .or_else(|| value.pointer("/edit_file/file_path").and_then(Value::as_str).map(str::to_string))
                .or_else(|| value.pointer("/create_file/file_path").and_then(Value::as_str).map(str::to_string))
        })
        .or_else(|| {
            input.and_then(|value| {
                ["file_path", "Path", "TargetFile", "filePath", "AbsolutePath", "path"]
                    .into_iter()
                    .find_map(|key| string(value, key).filter(|path| !path.trim().is_empty()))
            })
        })?;
    let header_path = path.replace('\\', "/");
    let header = format!(
        "diff --git a/{header_path} b/{header_path}\n--- a/{header_path}\n+++ b/{header_path}\n"
    );

    let patch = response
        .and_then(|value| value.get("structuredPatch"))
        .and_then(Value::as_array)
        .filter(|hunks| !hunks.is_empty());
    if let Some(hunks) = patch {
        let mut diff = header;
        for hunk in hunks {
            let number = |key: &str| hunk.get(key).and_then(Value::as_u64).unwrap_or(0);
            diff.push_str(&format!(
                "@@ -{},{} +{},{} @@\n",
                number("oldStart"),
                number("oldLines"),
                number("newStart"),
                number("newLines")
            ));
            for line in hunk
                .get("lines")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                diff.push_str(line);
                diff.push('\n');
            }
        }
        return Some(diff);
    }

    if let Some(diff_block) = response
        .and_then(|value| value.pointer("/edit_file/diff_block").or_else(|| value.get("diff_block")))
        .or_else(|| input.and_then(|value| value.get("diff_block")))
    {
        if let Some(lines) = diff_block.get("lines").and_then(Value::as_array).filter(|lines| !lines.is_empty()) {
            let start = diff_block.get("start_line").and_then(Value::as_u64).unwrap_or(1).max(1);
            let mut old_count = 0usize;
            let mut new_count = 0usize;
            let mut body = String::new();
            for line in lines {
                let text = line.get("text").and_then(Value::as_str).unwrap_or("");
                match line.get("action").and_then(Value::as_str).unwrap_or_default() {
                    "LINE_ACTION_INSERT" | "INSERT" => {
                        new_count += 1;
                        body.push_str(&format!("+{text}\n"));
                    }
                    "LINE_ACTION_DELETE" | "DELETE" => {
                        old_count += 1;
                        body.push_str(&format!("-{text}\n"));
                    }
                    _ => {
                        old_count += 1;
                        new_count += 1;
                        body.push_str(&format!(" {text}\n"));
                    }
                }
            }
            let mut diff = header;
            diff.push_str(&format!("@@ -{start},{old_count} +{start},{new_count} @@\n{body}"));
            return Some(diff);
        }
    }

    let input = input?;
    let edits: Vec<(String, String)> = if let Some(list) = input.get("edits").and_then(Value::as_array) {
        list.iter()
            .filter_map(|edit| Some((string(edit, "old_string")?, string(edit, "new_string")?)))
            .collect()
    } else if let Some(chunks) = input.get("ReplacementChunks").and_then(Value::as_array) {
        chunks
            .iter()
            .filter_map(|chunk| {
                Some((
                    string(chunk, "TargetContent")?,
                    string(chunk, "ReplacementContent")?,
                ))
            })
            .collect()
    } else {
        string(input, "old_string")
            .zip(string(input, "new_string"))
            .or_else(|| string(input, "Target").zip(string(input, "Replacement")))
            .or_else(|| string(input, "TargetContent").zip(string(input, "ReplacementContent")))
            .into_iter()
            .collect()
    };
    if !edits.is_empty() {
        let on_disk = response
            .and_then(|value| string(value, "originalFile"))
            .or_else(|| {
                std::fs::metadata(&path)
                    .ok()
                    .filter(|meta| meta.len() < 2 * 1024 * 1024)
                    .and_then(|_| std::fs::read_to_string(&path).ok())
            });
        let mut hunks = String::new();
        for (old, new) in edits {
            let start = on_disk
                .as_deref()
                .and_then(|content| {
                    (!old.is_empty())
                        .then(|| content.find(&old))
                        .flatten()
                        .or_else(|| (!new.is_empty()).then(|| content.find(&new)).flatten())
                        .map(|at| content[..at].matches('\n').count() + 1)
                })
                .unwrap_or(1);
            let old_lines: Vec<&str> = old.lines().collect();
            let new_lines: Vec<&str> = new.lines().collect();
            hunks.push_str(&unified_diff_hunks(&old_lines, &new_lines, start, start, 3));
        }
        return (!hunks.is_empty()).then(|| format!("{header}{hunks}"));
    }

    let content = ["content", "Content", "CodeContent", "contents"]
        .into_iter()
        .find_map(|key| string(input, key))?;
    if input.get("Append").and_then(Value::as_bool) == Some(true) {
        let lines: Vec<&str> = content.lines().collect();
        let mut diff = header;
        diff.push_str(&format!("@@ -1,0 +1,{} @@\n", lines.len()));
        for line in lines {
            diff.push_str(&format!("+{line}\n"));
        }
        return Some(diff);
    }
    let created = match response.and_then(|value| string(value, "type")) {
        Some(kind) => kind == "create",
        None => {
            !std::path::Path::new(&path).exists()
                || tool_name == Some("create_file")
                || (tool_name == Some("write_file")
                    && input.get("Overwrite").and_then(Value::as_bool) != Some(true))
        }
    };
    if created {
        let lines: Vec<&str> = content.lines().collect();
        let mut diff = format!(
            "diff --git a/{header_path} b/{header_path}\nnew file mode 100644\n--- /dev/null\n+++ b/{header_path}\n@@ -0,0 +1,{} @@\n",
            lines.len()
        );
        for line in lines {
            diff.push_str(&format!("+{line}\n"));
        }
        return Some(diff);
    }
    if matches!(tool_name, Some("write_file" | "write_to_file")) {
        if let Some(existing) = std::fs::metadata(&path)
            .ok()
            .filter(|meta| meta.len() < 2 * 1024 * 1024)
            .and_then(|_| std::fs::read_to_string(&path).ok())
            .filter(|existing| existing != &content)
        {
            let old_lines: Vec<&str> = existing.lines().collect();
            let new_lines: Vec<&str> = content.lines().collect();
            let hunks = unified_diff_hunks(&old_lines, &new_lines, 1, 1, 3);
            return (!hunks.is_empty()).then(|| format!("{header}{hunks}"));
        }
    }
    None
}

fn is_test_command(command: &str) -> bool {
    [
        "npm test",
        "pnpm test",
        "yarn test",
        "cargo test",
        "dotnet test",
        "go test",
        "flutter test",
        "pytest",
        "vitest",
        "jest",
        "mvn test",
        "gradle test",
        "gradlew test",
    ]
    .iter()
    .any(|pattern| command.contains(pattern))
}

/// The profile of a Lume-controlled Claude conversation in a permission mode, answerable from Lume.
pub(crate) fn claude_direct_profile(mode: Option<&str>) -> PermissionProfile {
    permission_profile("claude", mode, &Value::Null, true)
}

/// The profile of a Claude conversation Lume opens with the given access mode;
/// later hooks of each prompt keep it current.
pub(crate) fn claude_launch_profile(mode: Option<&AccessMode>) -> PermissionProfile {
    let mode = match mode {
        Some(AccessMode::Plan | AccessMode::ReadOnly) => Some("plan"),
        Some(AccessMode::WorkspaceWrite) => Some("acceptEdits"),
        Some(AccessMode::FullAccess) => Some("bypassPermissions"),
        Some(AccessMode::Custom) | None => None,
    };
    permission_profile("claude", mode, &Value::Null, true)
}

fn permission_profile(
    provider: &str,
    mode: Option<&str>,
    raw: &Value,
    direct_response: bool,
) -> PermissionProfile {
    let (access_mode, label, policy) = match mode.unwrap_or("default") {
        "bypassPermissions" | "dontAsk" | "danger-full-access" => (
            AccessMode::FullAccess,
            "Acesso amplo",
            "A sessão normalmente não solicita confirmação",
        ),
        "plan" => (
            AccessMode::Plan,
            "Modo de planejamento",
            "Alterações não são permitidas",
        ),
        "acceptEdits" | "workspace-write" => (
            AccessMode::WorkspaceWrite,
            "Edições permitidas",
            "Outras ações ainda podem pedir confirmação",
        ),
        "read-only" => (
            AccessMode::ReadOnly,
            "Somente leitura",
            "Alterações exigem permissão",
        ),
        _ => (AccessMode::Custom, "Permissões da sessão", ""),
    };

    let mut available_actions = if direct_response {
        vec![PermissionAction::AllowOnce, PermissionAction::Deny]
    } else {
        vec![PermissionAction::OpenSource]
    };
    if provider == "claude"
        && raw
            .get("permission_suggestions")
            .and_then(Value::as_array)
            .is_some_and(|suggestions| !suggestions.is_empty())
    {
        available_actions.insert(1, PermissionAction::AllowSession);
    }

    PermissionProfile {
        mode: access_mode,
        label: label.into(),
        approval_policy: policy.into(),
        approvals_reviewer: string(raw, "approvals_reviewer")
            .or_else(|| string(raw, "approvalsReviewer")),
        can_respond_from_lume: direct_response,
        available_actions,
    }
}

/// Claude Code tools that run its own machinery rather than work on the project.
const CLAUDE_INTERNAL_TOOLS: &[&str] = &[
    "ToolSearch",
    "ScheduleWakeup",
    "EnterPlanMode",
    "EnterWorktree",
    "ExitWorktree",
    "AskUserQuestion",
    "SendMessage",
    "SendFeedback",
];

fn claude_stream_answers(hook_name: &str, raw: &Value, marker: Option<&str>) -> bool {
    marker == Some("1")
        && (hook_name == "PermissionRequest"
            || (hook_name == "PreToolUse" && is_claude_question(raw)))
}

fn is_claude_question(raw: &Value) -> bool {
    string(raw, "tool_name").as_deref() == Some("AskUserQuestion")
}

fn notification_reports_failure(raw: &Value) -> bool {
    ["message", "title"]
        .into_iter()
        .filter_map(|key| string(raw, key))
        .any(|value| {
            let value = value.to_lowercase();
            ["failed", "failure", "error", "falhou", "erro"]
                .iter()
                .any(|needle| value.contains(needle))
        })
}

fn antigravity_stop_event(raw: &Value) -> HookEventKind {
    let reason = string(raw, "terminationReason").unwrap_or_default();
    let fully_idle = raw.get("fullyIdle").and_then(Value::as_bool);
    let has_error = string(raw, "error").is_some_and(|error| !error.trim().is_empty());
    if has_error
        || matches!(
            reason.as_str(),
            "error"
                | "max_steps_exceeded"
                | "ERROR"
                | "MAX_INVOCATIONS"
                | "MAX_FORCED_INVOCATIONS"
                | "MAX_TOKEN_BUDGET_EXCEEDED"
        )
    {
        HookEventKind::Failed
    } else if matches!(reason.as_str(), "USER_CANCELED" | "user_canceled") {
        HookEventKind::WaitingForInput
    } else {
        match (fully_idle, reason.as_str()) {
            (Some(false), _) => HookEventKind::Running,
            (
                Some(true),
                "model_stop" | "NO_TOOL_CALL" | "TERMINAL_STEP_TYPE" | "INJECTED_RESPONSE",
            ) => HookEventKind::Completed,
            // An incomplete or future Stop payload must not falsely finish a
            // task. Activity preserves the last known session state.
            _ => HookEventKind::Activity,
        }
    }
}

pub(crate) fn claude_question_request(raw: &Value, session_id: &str) -> Option<PendingQuestion> {
    let tool_input = raw.get("tool_input")?;
    let raw_questions = tool_input.get("questions")?.as_array()?;
    let questions = raw_questions
        .iter()
        .enumerate()
        .filter_map(|(index, question)| {
            let prompt = question.get("question")?.as_str()?.to_string();
            Some(InteractiveQuestion {
                id: claude_question_item_id(session_id, index),
                header: question
                    .get("header")
                    .and_then(Value::as_str)
                    .unwrap_or("Question")
                    .to_string(),
                question: prompt,
                is_other: true,
                is_secret: false,
                options: question
                    .get("options")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|option| {
                        Some(QuestionOption {
                            label: option.get("label")?.as_str()?.to_string(),
                            description: option
                                .get("description")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string(),
                        })
                    })
                    .collect(),
            })
        })
        .collect::<Vec<_>>();
    if questions.is_empty() {
        return None;
    }
    let tool_id = string(raw, "tool_use_id")
        .or_else(|| string(raw, "toolUseId"))
        .unwrap_or_else(|| {
            format!(
                "{:x}",
                Sha256::digest(format!("{session_id}\n{}", raw_questions.len()).as_bytes())
            )
        });
    Some(PendingQuestion {
        id: format!("claude-question:{session_id}:{tool_id}"),
        questions,
        requested_at: string(raw, "timestamp").unwrap_or_else(|| now_millis().to_string()),
    })
}

fn claude_question_item_id(session_id: &str, index: usize) -> String {
    format!("claude:{session_id}:question:{index}")
}

pub(crate) fn permission_request(provider: &str, raw: &Value, session_id: &str) -> PermissionRequest {
    let tool_name = string(raw, "tool_name").unwrap_or_else(|| "Ferramenta".into());
    let tool_input = raw.get("tool_input").or_else(|| raw.get("details"));
    let resource = tool_input
        .and_then(resource_from_input)
        .or_else(|| string(raw, "message"))
        .unwrap_or_else(|| tool_name.clone());
    let description = tool_input
        .and_then(|input| input.get("description"))
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format!("{tool_name} quer executar uma ação"));
    let timestamp = string(raw, "timestamp").unwrap_or_else(|| now_millis().to_string());
    let request_key = [
        "permission_request_id",
        "permissionRequestId",
        "tool_use_id",
        "toolUseId",
        "tool_call_id",
        "toolCallId",
        "request_id",
        "requestId",
        "id",
    ]
    .into_iter()
    .find_map(|key| string(raw, key))
    .unwrap_or_else(|| {
        let bucket = timestamp
            .parse::<i64>()
            .unwrap_or_else(|_| now_millis())
            .div_euclid(30_000);
        let fingerprint = format!("{provider}\n{session_id}\n{tool_name}\n{resource}\n{bucket}");
        format!("{:x}", Sha256::digest(fingerprint.as_bytes()))
    });
    let kind = if tool_name.to_lowercase().contains("bash")
        || tool_name.to_lowercase().contains("shell")
    {
        "command"
    } else if resource.contains("http://") || resource.contains("https://") {
        "network"
    } else if resource.contains('/') || resource.contains('\\') {
        "file"
    } else {
        "tool"
    };

    PermissionRequest {
        id: format!("{provider}:{session_id}:{request_key}"),
        kind: kind.into(),
        summary: truncate(&description, 180),
        resource: truncate(&resource, 320),
        risk: risk_for(&tool_name, &resource).into(),
        requested_at: timestamp,
    }
}

/// What a tool acts on, or its whole input when no field names it.
fn resource_from_input(input: &Value) -> Option<String> {
    named_resource(input).or_else(|| serde_json::to_string(input).ok())
}

fn named_resource(input: &Value) -> Option<String> {
    for key in [
        "command",
        "CommandLine",
        "file_path",
        "notebook_path",
        "Path",
        "TargetFile",
        "AbsolutePath",
        "path",
        "url",
        "Url",
        "query",
        "Query",
        "Pattern",
        "DirectoryPath",
    ] {
        if let Some(value) = input.get(key).and_then(Value::as_str).filter(|value| !value.is_empty()) {
            return Some(value.to_string());
        }
    }
    None
}

fn risk_for(tool: &str, resource: &str) -> &'static str {
    let content = format!("{tool} {resource}").to_lowercase();
    if [
        "rm -rf",
        "format ",
        "del /",
        "sudo ",
        "reg delete",
        "drop table",
    ]
    .iter()
    .any(|pattern| content.contains(pattern))
    {
        "high"
    } else if ["write", "edit", "bash", "shell", "http", "mcp"]
        .iter()
        .any(|pattern| content.contains(pattern))
    {
        "medium"
    } else {
        "low"
    }
}

fn claude_permission_output(action: Option<PermissionAction>, raw: &Value) -> Option<Value> {
    let decision = match action? {
        PermissionAction::AllowOnce => json!({ "behavior": "allow" }),
        PermissionAction::AllowSession => {
            let suggestions = raw
                .get("permission_suggestions")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .map(|mut suggestion| {
                    if let Some(object) = suggestion.as_object_mut() {
                        object.insert("destination".into(), Value::String("session".into()));
                    }
                    suggestion
                })
                .collect::<Vec<_>>();
            json!({ "behavior": "allow", "updatedPermissions": suggestions })
        }
        PermissionAction::Deny => json!({
            "behavior": "deny",
            "message": "Permissão recusada no Lume",
            "interrupt": false
        }),
        PermissionAction::OpenSource => return None,
    };
    Some(json!({
        "hookSpecificOutput": {
            "hookEventName": "PermissionRequest",
            "decision": decision
        }
    }))
}

fn claude_question_output(answers: Option<Vec<QuestionAnswer>>, raw: &Value) -> Option<Value> {
    let updated_input = claude_question_updated_input(&answers?, raw)?;
    Some(json!({
        "hookSpecificOutput": {
            "hookEventName": "PreToolUse",
            "permissionDecision": "allow",
            "updatedInput": updated_input
        }
    }))
}

/// The AskUserQuestion input with the answers Claude reads, keyed by question text.
pub(crate) fn claude_question_updated_input(
    answers: &[QuestionAnswer],
    raw: &Value,
) -> Option<Value> {
    let session_id = string(raw, "session_id")?;
    let mut updated_input = raw.get("tool_input")?.clone();
    let questions = updated_input.get("questions")?.as_array()?.clone();
    let mapped = questions
        .iter()
        .enumerate()
        .filter_map(|(index, question)| {
            let prompt = question.get("question")?.as_str()?;
            let answer = answers
                .iter()
                .find(|answer| answer.question_id == claude_question_item_id(&session_id, index))?
                .answers
                .join(", ");
            Some((prompt.to_string(), Value::String(answer)))
        })
        .collect::<serde_json::Map<_, _>>();
    if mapped.len() != questions.len() {
        return None;
    }
    updated_input
        .as_object_mut()?
        .insert("answers".into(), Value::Object(mapped));
    Some(updated_input)
}

fn status_label(hook: &str, event: &HookEventKind) -> Option<&'static str> {
    match hook {
        "Stop" if matches!(event, HookEventKind::Failed) => Some("Encerrado com erro"),
        "Stop" if matches!(event, HookEventKind::Running) => Some("Executando"),
        "Stop" if matches!(event, HookEventKind::Completed) => Some("Finalizado"),
        "SessionStart" => Some("Sessão detectada"),
        "UserPromptSubmit" | "BeforeAgent" | "PreInvocation" | "PreToolUse" | "PostToolUse"
        | "PostToolUseFailure" | "PostToolBatch" | "PostInvocation" | "AfterTool" => {
            Some("Executando")
        }
        "PermissionRequest" => Some("Aguardando permissão"),
        "PermissionDenied" => Some("Permissão negada"),
        "Notification" if matches!(event, HookEventKind::PermissionRequest) => {
            Some("Aguardando permissão")
        }
        "Notification" if matches!(event, HookEventKind::Completed) => Some("Finalizado"),
        "Notification" if matches!(event, HookEventKind::Failed) => Some("Encerrado com erro"),
        "Notification" => Some("Aguardando sua resposta"),
        "AfterAgent" | "SessionEnd" => Some("Finalizado"),
        "StopFailure" => Some("Encerrado com erro"),
        "StopCancelled" => Some("Interrompido"),
        _ => None,
    }
}

/// The process of the conversation, where it runs, whether it is a headless resume, whether another agent
/// started it, and that agent's conversation when it can be told (a test an agent ran from its shell).
type AgentProcessContext = (Option<u32>, SessionSource, bool, bool, Option<String>);

fn agent_process_context(provider: &str, session_id: Option<&str>) -> AgentProcessContext {
    if provider == "codex" {
        let (pid, source) = crate::codex_identity_probe::hook_process_context();
        return (pid, source, false, false, None);
    }
    let Some(current_pid) = get_current_pid().ok() else {
        return (None, SessionSource::Cli, false, false, None);
    };
    let mut system = System::new();
    system.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[current_pid]),
        true,
        ProcessRefreshKind::nothing()
            .with_cmd(UpdateKind::Always)
            .without_tasks(),
    );
    // O processo atual é `lume hook <provider>` e contém o nome do agente nos
    // próprios argumentos. A busca precisa começar no processo pai para não
    // associar o chat ao PID efêmero do hook.
    let Some(mut pid) = system
        .process(current_pid)
        .and_then(|process| process.parent())
    else {
        return (None, SessionSource::Cli, false, false, None);
    };
    let mut chain: Vec<(u32, String, Vec<String>)> = Vec::new();
    let mut source = SessionSource::Cli;
    let mut headless_resume = false;
    for _ in 0..10 {
        system.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[pid]),
            true,
            ProcessRefreshKind::nothing()
                .with_cmd(UpdateKind::Always)
                .without_tasks(),
        );
        let Some(process) = system.process(pid) else {
            break;
        };
        let name = process.name().to_string_lossy().to_lowercase();
        let arguments = process
            .cmd()
            .iter()
            .map(|part| part.to_string_lossy().to_lowercase())
            .collect::<Vec<_>>();
        let command = arguments.join(" ");
        chain.push((pid.as_u32(), name.clone(), arguments.clone()));
        if provider == "claude"
            && command.split_whitespace().any(|part| part == "--print")
            && command
                .split_whitespace()
                .any(|part| matches!(part, "--resume" | "--session-id"))
        {
            headless_resume = true;
        }
        if name == "code"
            || name == "code.exe"
            || command.contains("visual studio code")
            || command.contains(".vscode/extensions")
        {
            source = SessionSource::Vscode;
        }
        let Some(parent) = process.parent() else {
            break;
        };
        pid = parent;
    }
    // Claude's own registry says which process holds this conversation.
    let registered_pids = session_id
        .filter(|_| provider == "claude")
        .map(crate::integrations::claude_registered_pids)
        .unwrap_or_default();
    let picked = pick_agent_pid(provider, &chain, &registered_pids);
    let lume_name = std::env::current_exe()
        .ok()
        .and_then(|path| path.file_stem().map(|stem| stem.to_string_lossy().to_lowercase()));
    let nested = picked.is_some_and(|pid| nested_in_another_agent(provider, &chain, pid, lume_name.as_deref()));
    let parent = picked
        .and_then(|pid| parent_agent_pid(provider, &chain, pid, lume_name.as_deref()))
        .and_then(|parent| {
            crate::integrations::claude_registered_session(parent)
                .or_else(|| conversation_in_arguments(&chain, parent))
        })
        .filter(|parent| Some(parent.as_str()) != session_id);
    (picked, source, headless_resume, nested, parent)
}

/// The agent whose shell started this one: the nearest agent process above it, short of Lume.
fn parent_agent_pid(
    provider: &str,
    chain: &[(u32, String, Vec<String>)],
    picked: u32,
    lume_name: Option<&str>,
) -> Option<u32> {
    let index = chain.iter().position(|(pid, _, _)| *pid == picked)?;
    for (pid, name, arguments) in &chain[index + 1..] {
        let stem = name.rsplit(['/', '\\']).next().unwrap_or(name);
        let stem = stem.strip_suffix(".exe").unwrap_or(stem);
        if lume_name.is_some_and(|lume| stem == lume) {
            return None;
        }
        if crate::discovery::is_claude_daemon_arguments(arguments) {
            return None;
        }
        if hook_parent_is_user_agent(provider, name, arguments)
            || crate::discovery::detect_agent_arguments(name, arguments).is_some()
        {
            return Some(*pid);
        }
    }
    None
}

/// The conversation an agent process was started on, from its `--resume` or `--session-id`.
fn conversation_in_arguments(chain: &[(u32, String, Vec<String>)], pid: u32) -> Option<String> {
    let (_, _, arguments) = chain.iter().find(|(candidate, _, _)| *candidate == pid)?;
    arguments
        .windows(2)
        .find(|pair| matches!(pair[0].as_str(), "--resume" | "--session-id" | "-r"))
        .map(|pair| pair[1].clone())
        .filter(|id| !id.starts_with('-') && !id.trim().is_empty())
}

/// Whether another agent process sits between the conversation's process and Lume (or the top of the tree): the
/// agent was started by something running inside an agent, not by Lume itself. A shell or launcher shim between
/// Lume and its agent is not an agent. A process whose parent is gone (Lume restarted) has nothing above it.
fn nested_in_another_agent(
    provider: &str,
    chain: &[(u32, String, Vec<String>)],
    picked: u32,
    lume_name: Option<&str>,
) -> bool {
    let Some(index) = chain.iter().position(|(pid, _, _)| *pid == picked) else {
        return false;
    };
    for (_, name, arguments) in &chain[index + 1..] {
        let stem = name.rsplit(['/', '\\']).next().unwrap_or(name);
        let stem = stem.strip_suffix(".exe").unwrap_or(stem);
        if lume_name.is_some_and(|lume| stem == lume) {
            return false;
        }
        if hook_parent_is_user_agent(provider, name, arguments) {
            return true;
        }
    }
    false
}

/// The process a hook reports as its conversation, from the hook's ancestors
/// (nearest first).
///
/// Hooks of Codex/Gemini can pass through an ephemeral shell whose command also
/// names the provider, so the outermost matching process wins: the stable one,
/// not the wrapper that exits right after sending the event.
///
/// Claude's background sessions break that rule. The daemon's processes sit
/// between the conversation and the CLI that launched the daemon, and that CLI
/// is "the outermost claude" for every conversation. So Claude's registry wins
/// when it names an ancestor, and the search never climbs past the daemon.
fn pick_agent_pid(
    provider: &str,
    chain: &[(u32, String, Vec<String>)],
    registered: &[u32],
) -> Option<u32> {
    let chain = if provider == "claude" {
        let end = chain
            .iter()
            .position(|(_, _, arguments)| crate::discovery::is_claude_daemon_arguments(arguments))
            .unwrap_or(chain.len());
        &chain[..end]
    } else {
        chain
    };
    chain
        .iter()
        .find(|(pid, _, _)| registered.contains(pid))
        .map(|(pid, _, _)| *pid)
        .or_else(|| {
            chain
                .iter()
                .filter(|(_, name, arguments)| hook_parent_is_user_agent(provider, name, arguments))
                .map(|(pid, _, _)| *pid)
                .next_back()
        })
}

fn hook_parent_is_user_agent(provider: &str, name: &str, arguments: &[String]) -> bool {
    if provider == "codex" {
        // A local --no-daemon server has a TUI ancestor; a shared daemon does
        // not. Keep walking past either server but never store its PID on a
        // conversation or offer to terminate it as an external CLI.
        return crate::discovery::detect_agent_arguments(name, arguments) == Some(AgentKind::Codex)
            && !crate::discovery::is_codex_infrastructure_arguments(name, arguments);
    }
    let process_marker = if provider == "antigravity" {
        "agy"
    } else {
        provider
    };
    arguments.iter().any(|part| {
        let executable = part
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(part)
            .trim_matches(['\"', '\'']);
        executable == process_marker || executable.strip_suffix(".exe") == Some(process_marker)
    })
}

#[cfg(test)]
mod process_context_tests {
    use super::{conversation_in_arguments, hook_parent_is_user_agent, nested_in_another_agent, parent_agent_pid, pick_agent_pid};

    // `argv` as the OS gives it. Claude retitles its daemon processes, so their
    // `argv[0]` is one string such as "claude bg-pty-host".
    fn ancestor(pid: u32, name: &str, argv: &[&str]) -> (u32, String, Vec<String>) {
        (
            pid,
            name.to_string(),
            argv.iter().map(|element| element.to_lowercase()).collect(),
        )
    }

    // The tree `claude` builds for its background sessions: each conversation
    // runs under the daemon's pty host, and the daemon under the CLI panel.
    fn daemon_tree(conversation: (u32, &str, &[&str])) -> Vec<(u32, String, Vec<String>)> {
        vec![
            ancestor(conversation.0, conversation.1, conversation.2),
            ancestor(
                3_329_806,
                "2.1.292",
                &[
                    "claude bg-pty-host",
                    "--bg-pty-host",
                    "/tmp/p.sock",
                    "120",
                    "30",
                    "--",
                    "/v/2.1.292",
                    "--agent",
                    "claude",
                ],
            ),
            ancestor(
                3_329_776,
                "claude",
                &[
                    "/home/user/.local/bin/claude",
                    "daemon",
                    "run",
                    "--origin",
                    "transient",
                ],
            ),
            ancestor(3_329_380, "claude", &["claude"]),
            ancestor(3_329_132, "bash", &["bash"]),
        ]
    }

    #[test]
    fn the_agent_whose_shell_started_another_is_its_parent() {
        let chain = vec![
            ancestor(30, "claude", &["claude", "--print", "--effort", "max"]),
            ancestor(29, "bash", &["bash", "-c", "claude --print"]),
            ancestor(28, "claude", &["/home/me/.local/bin/claude", "--print", "--resume", "3a799a1f-f622", "--input-format", "stream-json"]),
            ancestor(27, "lume", &["lume"]),
        ];
        assert_eq!(parent_agent_pid("claude", &chain, 30, Some("lume")), Some(28));
        assert_eq!(conversation_in_arguments(&chain, 28).as_deref(), Some("3a799a1f-f622"));
        // Lume's own chat has no agent above it, and neither does a CLI opened in a terminal.
        assert_eq!(parent_agent_pid("claude", &chain, 28, Some("lume")), None);
        let terminal = vec![ancestor(50, "claude", &["claude"]), ancestor(49, "zsh", &["-zsh"]), ancestor(48, "kitty", &["kitty"])];
        assert_eq!(parent_agent_pid("claude", &terminal, 50, Some("lume")), None);
        // Claude's background daemon is how Claude runs, not an agent that started this one.
        let daemon = vec![
            ancestor(60, "claude", &["claude", "--print"]),
            ancestor(59, "claude", &["/home/me/.local/bin/claude", "daemon", "run", "--origin", "transient"]),
            ancestor(58, "claude", &["claude"]),
        ];
        assert_eq!(parent_agent_pid("claude", &daemon, 60, Some("lume")), None);
        assert_eq!(conversation_in_arguments(&chain, 30), None);
    }

    #[test]
    fn an_agent_run_from_inside_another_agent_is_not_one_lume_started() {
        // hook's ancestors, nearest first: the Claude a test started, the shell of the Lume chat, that chat's Claude, Lume.
        let ghost = vec![
            ancestor(30, "claude.exe", &["claude", "--print"]),
            ancestor(29, "bash.exe", &["bash"]),
            ancestor(28, "claude.exe", &["claude", "--print", "--input-format", "stream-json"]),
            ancestor(27, "lume.exe", &["lume.exe"]),
        ];
        assert!(nested_in_another_agent("claude", &ghost, 30, Some("lume")));
        // The chat's own process, and one behind a launcher shim, are Lume's.
        assert!(!nested_in_another_agent("claude", &ghost, 28, Some("lume")));
        let shimmed = vec![
            ancestor(40, "claude.exe", &["claude", "--print"]),
            ancestor(39, "cmd.exe", &["cmd.exe", "/c", "claude.cmd"]),
            ancestor(38, "lume.exe", &["lume.exe"]),
            ancestor(37, "claude.exe", &["claude"]),
        ];
        assert!(!nested_in_another_agent("claude", &shimmed, 40, Some("lume")), "an agent above Lume is not between them");
        // Lume restarted and left its agent running: nothing above it, so it keeps its marker.
        assert!(!nested_in_another_agent("claude", &[ancestor(50, "claude.exe", &["claude"])], 50, Some("lume")));
        assert!(!nested_in_another_agent("claude", &ghost, 99, Some("lume")), "an unknown process is left alone");
    }

    #[test]
    fn background_sessions_do_not_borrow_the_pid_of_the_cli_that_started_the_daemon() {
        // With Claude's registry: every conversation reports its own process.
        let claimed_spare: &[&str] = &[
            "claude bg-spare",
            "--bg-spare",
            "/tmp/spare/527fcebf.claim.sock",
        ];
        let background: &[&str] = &[
            "/v/2.1.292",
            "--session-id",
            "929e9dc1",
            "--agent",
            "claude",
            "--inherit-permission-mode",
            "auto",
        ];
        let fork: &[&str] = &[
            "/v/2.1.292",
            "--session-id",
            "b2750109",
            "--fork-session",
            "--resume",
            "x.jsonl",
        ];
        for (pid, name, argv, session) in [
            (3_329_829, "2.1.292", claimed_spare, "analysis-fork"),
            (3_329_828, "2.1.292", background, "bg-user"),
            (3_329_834, "2.1.292", fork, "bg-fork"),
        ] {
            let chain = daemon_tree((pid, name, argv));
            assert_eq!(
                pick_agent_pid("claude", &chain, &[pid]),
                Some(pid),
                "{session}"
            );
        }
        // Without it (the registry file is written a moment after SessionStart)
        // neither the pty host nor the CLI panel is taken for the conversation.
        assert_eq!(
            pick_agent_pid("claude", &daemon_tree((3_329_834, "2.1.292", fork)), &[]),
            None
        );
        assert_eq!(
            pick_agent_pid(
                "claude",
                &daemon_tree((3_329_828, "2.1.292", background)),
                &[]
            ),
            Some(3_329_828)
        );
    }

    #[test]
    fn a_plain_claude_cli_keeps_its_outermost_process() {
        // Not under a daemon: the stable CLI beats an ephemeral wrapper.
        let chain = vec![
            ancestor(30, "sh", &["sh", "-c", "claude-hook-wrapper", "claude"]),
            ancestor(20, "claude", &["claude"]),
            ancestor(10, "bash", &["bash"]),
        ];
        assert_eq!(pick_agent_pid("claude", &chain, &[]), Some(20));
        assert_eq!(pick_agent_pid("claude", &chain, &[20]), Some(20));
    }

    #[test]
    fn other_providers_keep_choosing_the_outermost_match() {
        let chain = vec![
            ancestor(30, "sh", &["sh", "-c", "codex", "hook"]),
            ancestor(20, "codex", &["codex"]),
        ];
        assert_eq!(pick_agent_pid("claude", &chain, &[]), None);
        assert_eq!(
            pick_agent_pid("gemini", &[ancestor(5, "gemini", &["gemini"])], &[]),
            Some(5)
        );
    }

    #[test]
    fn codex_hooks_skip_servers_but_recognize_the_standalone_tui() {
        for command in [
            "codex app-server --listen unix:// --managed-daemon",
            "codex app-server daemon pid-update-loop",
            "codex app-server --listen ws://127.0.0.1:50001",
            "codex -c features.code_mode_host=true app-server",
            "bash -lc codex app-server",
        ] {
            let arguments = command
                .split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>();
            assert!(
                !hook_parent_is_user_agent("codex", arguments[0].as_str(), &arguments),
                "{command}"
            );
        }
        let arguments = ["codex", "--no-daemon", "resume", "--all"].map(str::to_string);
        assert!(hook_parent_is_user_agent("codex", "codex", &arguments));
    }

    #[test]
    fn codex_hook_shell_text_is_not_a_cli_identity() {
        let arguments = ["bash", "-lc", "lume hook codex"].map(str::to_string);
        assert!(!hook_parent_is_user_agent("codex", "bash", &arguments));
        let arguments = [
            "node",
            "/opt/node_modules/@openai/codex/bin/codex.js",
            "resume",
            "--all",
        ]
        .map(str::to_string);
        assert!(hook_parent_is_user_agent("codex", "node", &arguments));
    }
}

fn string(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

fn antigravity_working_directory(raw: &Value) -> Option<String> {
    let workspaces = raw
        .get("workspacePaths")
        .and_then(Value::as_array)?
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    let args = raw.get("toolCall").and_then(|call| call.get("args"));
    let target_paths = [
        "Cwd",
        "cwd",
        "Path",
        "DirectoryPath",
        "AbsolutePath",
        "TargetFile",
        "file_path",
        "SearchPath",
        "SearchDirectory",
        "ScriptPath",
        "path",
    ]
    .into_iter()
    .filter_map(|key| args.and_then(|args| string(args, key)))
    .collect::<Vec<_>>();

    let matching_tool_workspace = workspaces
        .iter()
        .filter(|workspace| {
            target_paths
                .iter()
                .any(|target| path_is_within(target, workspace))
        })
        .max_by_key(|workspace| workspace.len())
        .copied();
    let matching_cwd_workspace = string(raw, "cwd").and_then(|cwd| {
        workspaces
            .iter()
            .filter(|workspace| path_is_within(&cwd, workspace))
            .max_by_key(|workspace| workspace.len())
            .copied()
    });

    matching_tool_workspace
        .or(matching_cwd_workspace)
        .or_else(|| workspaces.first().copied())
        .map(str::to_string)
}

fn path_is_within(path: &str, root: &str) -> bool {
    let normalize = |value: &str| {
        let value = value.replace('\\', "/");
        let value = value.trim_end_matches('/');
        let bytes = value.as_bytes();
        let looks_windows = bytes.len() > 2
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && bytes[2] == b'/';
        if cfg!(windows) || looks_windows {
            value.to_ascii_lowercase()
        } else {
            value.to_string()
        }
    };
    let path = normalize(path);
    let root = normalize(root);
    path == root
        || path
            .strip_prefix(&root)
            .is_some_and(|suffix| suffix.starts_with('/'))
}

fn hook_response(value: &Value) -> Option<String> {
    ["last_assistant_message", "lastAssistantMessage", "prompt_response", "response"]
        .into_iter()
        .find_map(|key| string(value, key))
        .map(|response| truncate(response.trim(), 32 * 1024))
        .filter(|response| !response.is_empty())
}

const CLAUDE_TRANSCRIPT_TAIL_BYTES: u64 = 4 * 1024 * 1024;
const CLAUDE_TRANSCRIPT_TRANSIENT_LIMIT: usize = 160;
const CLAUDE_TRANSCRIPT_LINE_LIMIT: usize = 512 * 1024;

fn claude_transcript_activities(raw: &Value, session_id: &str) -> Vec<SessionActivity> {
    let mut activities = Vec::new();
    for path in ["transcript_path", "agent_transcript_path"]
        .into_iter()
        .filter_map(|key| string(raw, key))
    {
        read_claude_transcript(&path, session_id, &mut activities);
    }
    activities.sort_by_key(|activity| activity.created_at);
    let mut seen = HashSet::new();
    activities.retain(|activity| seen.insert(activity.id.clone()));
    prune_claude_transcript_activities(&mut activities);
    // What Claude had in the background ends with it, and nothing is written about that until the chat is resumed.
    if string(raw, "hook_event_name").as_deref() == Some("SessionEnd") {
        for activity in &mut activities {
            if matches!(activity.kind.as_str(), "shell" | MONITOR_KIND) && activity.status == "running" {
                activity.status = "interrupted".into();
            }
        }
    }
    activities
}

/// Not the conversation, nor the background work, whose end would never show once its start was left out.
fn is_transient_claude_activity(activity: &SessionActivity) -> bool {
    !matches!(activity.kind.as_str(), "prompt" | "message" | SUBAGENT_MESSAGE_KIND | "shell" | MONITOR_KIND | MONITOR_EVENT_KIND)
}

fn prune_claude_transcript_activities(activities: &mut Vec<SessionActivity>) {
    let transient_count = activities
        .iter()
        .filter(|activity| is_transient_claude_activity(activity))
        .count();
    let mut remove = transient_count.saturating_sub(CLAUDE_TRANSCRIPT_TRANSIENT_LIMIT);
    activities.retain(|activity| {
        if is_transient_claude_activity(activity) && remove > 0 {
            remove -= 1;
            false
        } else {
            true
        }
    });
}

fn read_claude_transcript(path: &str, session_id: &str, activities: &mut Vec<SessionActivity>) {
    let Ok(mut file) = File::open(path) else {
        return;
    };
    let Ok(metadata) = file.metadata() else {
        return;
    };
    if !metadata.is_file() {
        return;
    }

    let start = metadata.len().saturating_sub(CLAUDE_TRANSCRIPT_TAIL_BYTES);
    if file.seek(SeekFrom::Start(start)).is_err() {
        return;
    }
    let mut reader = BufReader::new(file);
    if start > 0 {
        let mut partial = Vec::new();
        if reader.read_until(b'\n', &mut partial).is_err() {
            return;
        }
    }

    let mut turn: Option<ClaudeTurnTokens> = None;
    let mut fork_origin: Option<String> = None;
    // A command the person ran with `!` is recorded as two user messages: the command, then what it printed.
    let mut pending_bash: Option<(String, String, i64)> = None;
    // The shells Claude runs in the background: what each is, when it started and how it ended.
    let mut shells = ClaudeShells::default();
    // The model of the last answer, and whether `/model` already said so: a change is one notice, not two.
    let mut last_model: Option<String> = None;
    let mut model_announced = false;
    let mut subagent_names: HashMap<String, String> = HashMap::new();
    for line in reader.lines().map_while(Result::ok) {
        if line.len() > CLAUDE_TRANSCRIPT_LINE_LIMIT {
            continue;
        }
        let Ok(entry) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let Some(activity) = claude_compaction_activity(&entry, session_id)
            .or_else(|| claude_connection_activity(&entry, session_id))
        {
            activities.push(activity);
            continue;
        }
        shells.observe(&entry, session_id);
        if let Some((activity, is_model)) = claude_setting_notice(&entry, session_id) {
            model_announced |= is_model;
            activities.push(activity);
            continue;
        }
        if string(&entry, "type").as_deref() == Some("assistant") && entry.get("isSidechain").and_then(Value::as_bool) != Some(true) {
            if let Some(model) = entry.pointer("/message/model").and_then(Value::as_str).filter(|model| !model.is_empty() && !model.starts_with('<')) {
                if last_model.as_deref().is_some_and(|last| last != model) && !std::mem::take(&mut model_announced) {
                    activities.push(model_change_activity(
                        format!("claude:{session_id}:model:{}", string(&entry, "uuid").unwrap_or_default()),
                        serde_json::json!({ "model": model }),
                        string(&entry, "timestamp").and_then(|timestamp| DateTime::parse_from_rfc3339(&timestamp).ok()).map(|timestamp| timestamp.timestamp_millis()).unwrap_or_else(now_millis),
                    ));
                }
                last_model = Some(model.to_string());
            }
        }
        let role = entry
            .get("message")
            .and_then(|message| message.get("role"))
            .and_then(Value::as_str);
        if !matches!(role, Some("assistant" | "user")) {
            continue;
        }
        // Claude Code also writes copies of earlier messages (`api-request-blob`), with no time of their own: read as
        // messages, they took the current time and an old thinking showed up in the prompt being answered.
        if !matches!(string(&entry, "type").as_deref(), Some("assistant" | "user")) {
            continue;
        }
        track_claude_turn_tokens(&entry, session_id, &mut turn, activities);
        if fork_origin.is_none() && entry.get("isSidechain").and_then(Value::as_bool) != Some(true)
        {
            fork_origin = entry
                .pointer("/forkedFrom/sessionId")
                .and_then(Value::as_str)
                .filter(|origin| !origin.is_empty())
                .map(str::to_string);
        }
        if role == Some("user")
            && (entry.get("isMeta").and_then(Value::as_bool) == Some(true)
                || entry.get("isCompactSummary").and_then(Value::as_bool) == Some(true)
                || entry.get("isSidechain").and_then(Value::as_bool) == Some(true))
        {
            continue;
        }
        if is_claude_resume_filler(&entry) {
            continue;
        }
        let entry_id = string(&entry, "uuid")
            .unwrap_or_else(|| format!("{:x}", Sha256::digest(line.as_bytes())));
        let created_at = string(&entry, "timestamp")
            .and_then(|timestamp| DateTime::parse_from_rfc3339(&timestamp).ok())
            .map(|timestamp| timestamp.timestamp_millis())
            .unwrap_or_else(now_millis);
        let Some(content) = entry
            .get("message")
            .and_then(|message| message.get("content"))
        else {
            continue;
        };
        // A subagent's own transcript, or its lines in the conversation's: what it says is not said by the main agent.
        let subagent = (entry.get("isSidechain").and_then(Value::as_bool) == Some(true)).then(|| {
            let agent_id = string(&entry, "agentId").unwrap_or_default();
            let name = subagent_names
                .entry(agent_id.clone())
                .or_insert_with(|| claude_subagent_name(Path::new(path), &agent_id).unwrap_or_default())
                .clone();
            (agent_id, name)
        });
        let prompts_before = activities.len();
        match content {
            Value::String(text) => {
                if role == Some("user") {
                    if let Some(command) = tagged_text(text, "bash-input") {
                        if let Some((id, earlier, at)) = pending_bash.replace((entry_id.clone(), command.to_string(), created_at)) {
                            push_claude_bash_command(activities, session_id, &id, &earlier, None, at);
                        }
                    } else if let Some(output) = claude_bash_output(text) {
                        if let Some((id, command, at)) = pending_bash.take() {
                            push_claude_bash_command(activities, session_id, &id, &command, Some(&output), at);
                        }
                    } else {
                        push_claude_user_text(activities, session_id, &entry_id, 0, text, created_at);
                    }
                } else {
                    push_claude_transcript_activity(
                        activities, session_id, &entry_id, 0, "message", "Claude", text, created_at,
                    );
                }
            }
            Value::Array(blocks) => {
                for (index, block) in blocks.iter().enumerate() {
                    match string(block, "type").as_deref() {
                        Some("text") => {
                            if let Some(text) = string(block, "text") {
                                if role == Some("user") {
                                    push_claude_user_text(
                                        activities, session_id, &entry_id, index, &text, created_at,
                                    );
                                } else {
                                    push_claude_transcript_activity(
                                        activities, session_id, &entry_id, index, "message",
                                        "Claude", &text, created_at,
                                    );
                                }
                            }
                        }
                        // The CLI shows this text between tool calls as a message, not as a tool event.
                        Some("thinking") if role == Some("assistant") => {
                            if let Some(thinking) = string(block, "thinking") {
                                push_claude_transcript_activity(
                                    activities, session_id, &entry_id, index, "message",
                                    "Thinking", &thinking, created_at,
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        if let Some((agent_id, name)) = subagent {
            for activity in &mut activities[prompts_before..] {
                as_subagent_message(activity, session_id, &agent_id, &name);
            }
        }
        // A message typed while Claude was working is queued and handed over mid-turn.
        let queued = string(&entry, "promptSource").as_deref() == Some("queued")
            || entry.pointer("/message/content").and_then(Value::as_str).is_some_and(|text| text.trim_start().starts_with(CLAUDE_QUEUED_HEADER));
        if queued && role == Some("user") {
            for activity in &mut activities[prompts_before..] {
                if activity.kind == "prompt" {
                    activity.title = SENT_DURING_TURN_TITLE.into();
                }
            }
        }
    }
    if let Some((id, command, at)) = pending_bash {
        push_claude_bash_command(activities, session_id, &id, &command, None, at);
    }
    activities.extend(shells.activities(session_id));
    if let Some(turn) = turn {
        activities.extend(turn.finish(session_id));
    }
    activities.extend(fork_origin.map(|origin| fork_origin_activity(session_id, origin)));
}

/// The text between `<tag>` and `</tag>` of a message that is made of that one tag.
fn tagged_text<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let rest = text.trim().strip_prefix(&format!("<{tag}>"))?;
    Some(rest.split_once(&format!("</{tag}>")).map_or(rest, |(inner, _)| inner).trim())
}

/// What a command run with `!` printed: its stdout, then its stderr when it has any.
fn claude_bash_output(text: &str) -> Option<String> {
    let text = text.trim();
    let stdout = tagged_text(text, "bash-stdout")?;
    let stderr = text
        .split_once("<bash-stderr>")
        .map(|(_, rest)| rest.split_once("</bash-stderr>").map_or(rest, |(inner, _)| inner).trim())
        .unwrap_or("");
    Some(match (stdout.is_empty(), stderr.is_empty()) {
        (_, true) => stdout.to_string(),
        (true, false) => stderr.to_string(),
        (false, false) => format!("{stdout}\n{stderr}"),
    })
}

/// A command the person ran with `!`, shown like any other command event with what it printed.
/// The mark Claude Code leaves where it compacted the conversation. The summary that follows it is not shown.
fn claude_compaction_activity(entry: &Value, session_id: &str) -> Option<SessionActivity> {
    if string(entry, "type").as_deref() != Some("system")
        || string(entry, "subtype").as_deref() != Some("compact_boundary")
        || entry.get("isSidechain").and_then(Value::as_bool) == Some(true)
    {
        return None;
    }
    let id = string(entry, "uuid")?;
    Some(SessionActivity {
        id: format!("claude:{session_id}:compact:{id}"),
        kind: "compact".into(),
        title: "Context compacted".into(),
        detail: None,
        status: "completed".into(),
        created_at: string(entry, "timestamp")
            .and_then(|timestamp| DateTime::parse_from_rfc3339(&timestamp).ok())
            .map(|timestamp| timestamp.timestamp_millis())
            .unwrap_or_else(now_millis),
        files: Vec::new(),
        attachments: Vec::new(),
        append_detail: false,
    })
}

/// The watch an agent keeps in the background: its JSON detail has `expiresAt` (absent when it has no end) and `command`.
pub(crate) const MONITOR_KIND: &str = "monitor";
/// Something that watch reported. Its status is "running" while the watch goes on, or how it ended.
pub(crate) const MONITOR_EVENT_KIND: &str = "monitor_event";

/// What Claude started to run on its own.
enum ClaudeTask {
    Shell { command: String, description: Option<String> },
    Monitor { command: String, description: String },
}

/// A task Claude has in the background, by its task id.
struct ClaudeStartedTask {
    id: String,
    tool: String,
    at: i64,
    expires_at: Option<i64>,
}

/// The background work of a Claude transcript: the `Bash` or `Monitor` call that asked for it, the result that named its
/// task id, and the `<task-notification>` that says what a monitor saw or how each one ended.
#[derive(Default)]
struct ClaudeShells {
    requested: HashMap<String, ClaudeTask>,
    /// The `TaskStop` calls, with the task each one stops.
    stops: HashMap<String, String>,
    started: Vec<ClaudeStartedTask>,
    ended: HashMap<String, String>,
    events: Vec<SessionActivity>,
}

impl ClaudeShells {
    fn observe(&mut self, entry: &Value, session_id: &str) {
        let blocks = entry.pointer("/message/content").and_then(Value::as_array);
        match string(entry, "type").as_deref() {
            Some("assistant") => {
                for block in blocks.into_iter().flatten().filter(|block| string(block, "type").as_deref() == Some("tool_use")) {
                    let (Some(id), Some(input)) = (string(block, "id"), block.get("input")) else { continue };
                    let command = string(input, "command");
                    let description = string(input, "description").filter(|text| !text.trim().is_empty());
                    match string(block, "name").as_deref() {
                        Some("Bash") if input.get("run_in_background").and_then(Value::as_bool) == Some(true) => {
                            if let Some(command) = command {
                                self.requested.insert(id, ClaudeTask::Shell { command, description });
                            }
                        }
                        Some("Monitor") => {
                            // It watches a command, or a WebSocket.
                            let command = command.or_else(|| input.pointer("/ws/url").and_then(Value::as_str).map(str::to_string)).unwrap_or_default();
                            let description = description.unwrap_or_else(|| truncate(&command, 120));
                            self.requested.insert(id, ClaudeTask::Monitor { command, description });
                        }
                        Some("TaskStop") => {
                            if let Some(task) = string(input, "task_id") {
                                self.stops.insert(id, task);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Some("user") => {
                let tool = blocks.into_iter().flatten().find_map(|block| string(block, "tool_use_id"));
                if let Some(tool) = tool {
                    let result = entry.get("toolUseResult");
                    let field = |name: &str| result.and_then(|result| result.get(name));
                    let monitor = matches!(self.requested.get(&tool), Some(ClaudeTask::Monitor { .. }));
                    if let Some(task) = field(if monitor { "taskId" } else { "backgroundTaskId" }).and_then(Value::as_str) {
                        let at = claude_entry_time(entry);
                        let expires_at = field("timeoutMs")
                            .and_then(Value::as_i64)
                            .filter(|_| field("persistent").and_then(Value::as_bool) != Some(true))
                            .map(|timeout| at.saturating_add(timeout));
                        self.started.push(ClaudeStartedTask { id: task.to_string(), tool, at, expires_at });
                    } else if let Some(task) = self.stops.remove(&tool) {
                        // A refused stop answers with a text, not with an object.
                        if result.is_some_and(Value::is_object) {
                            self.ended.entry(task).or_insert_with(|| "stopped".into());
                        }
                    }
                }
                match entry.pointer("/message/content") {
                    Some(Value::String(text)) => self.notices(entry, text, session_id),
                    Some(Value::Array(blocks)) => {
                        for text in blocks.iter().filter_map(|block| string(block, "text")) {
                            self.notices(entry, &text, session_id);
                        }
                    }
                    _ => {}
                }
            }
            // The ones that come while Claude is working are handed over beside the tool results.
            Some("attachment") => {
                if let Some(text) = entry.pointer("/attachment/prompt").and_then(Value::as_str) {
                    if entry.pointer("/attachment/type").and_then(Value::as_str) == Some("queued_command") {
                        self.notices(entry, text, session_id);
                    }
                }
            }
            _ => {}
        }
    }

    fn notices(&mut self, entry: &Value, text: &str, session_id: &str) {
        for (index, notice) in text.split("<task-notification>").skip(1).enumerate() {
            let notice = notice.split("</task-notification>").next().unwrap_or(notice);
            let field = |tag: &str| notice.split_once(&format!("<{tag}>")).and_then(|(_, rest)| rest.split_once(&format!("</{tag}>"))).map(|(value, _)| value.trim().to_string());
            // One notice can name every task a closed session left behind.
            let tasks = notice.split("<task-id>").skip(1).filter_map(|rest| rest.split_once("</task-id>")).map(|(id, _)| id.trim().to_string()).collect::<Vec<_>>();
            let event = field("event").map(|text| unescape_tag_text(&text)).unwrap_or_default();
            let status = field("status").or_else(|| event.starts_with("[Monitor expired").then(|| "expired".to_string()));
            if let Some(status) = &status {
                for task in &tasks {
                    self.ended.insert(task.clone(), status.clone());
                }
            }
            let summary = field("summary").unwrap_or_default();
            let Some(name) = summary.strip_prefix("Monitor event: ").or_else(|| summary.strip_prefix("Monitor ")) else { continue };
            let Some(task) = tasks.into_iter().next() else { continue };
            let name = name.strip_prefix('"').and_then(|rest| rest.rsplit_once('"')).map_or(name, |(name, _)| name);
            let entry_id = string(entry, "uuid").unwrap_or_else(|| claude_entry_time(entry).to_string());
            self.events.push(SessionActivity {
                id: format!("claude:{session_id}:monitor:{task}:event:{entry_id}:{index}"),
                kind: MONITOR_EVENT_KIND.into(),
                title: truncate(&unescape_tag_text(name), 200),
                detail: (!event.is_empty()).then(|| truncate(&event, 4 * 1024)),
                status: claude_task_status(status.as_deref()).into(),
                created_at: claude_entry_time(entry),
                files: Vec::new(),
                attachments: Vec::new(),
                append_detail: false,
            });
        }
    }

    fn activities(self, session_id: &str) -> Vec<SessionActivity> {
        let Self { requested, started, ended, events, .. } = self;
        let mut activities = started
            .into_iter()
            .filter_map(|task| {
                let (kind, prefix, title, detail) = match requested.get(&task.tool)? {
                    ClaudeTask::Shell { command, description } => (
                        "shell",
                        "shell",
                        description.clone().unwrap_or_else(|| truncate(command, 120)),
                        truncate(command, 2 * 1024),
                    ),
                    ClaudeTask::Monitor { command, description } => (
                        MONITOR_KIND,
                        "monitor",
                        description.clone(),
                        serde_json::json!({ "expiresAt": task.expires_at, "command": truncate(command, 2 * 1024) }).to_string(),
                    ),
                };
                Some(SessionActivity {
                    id: format!("claude:{session_id}:{prefix}:{}", task.id),
                    kind: kind.into(),
                    title,
                    detail: Some(detail),
                    status: claude_task_status(ended.get(&task.id).map(String::as_str)).into(),
                    created_at: task.at,
                    files: Vec::new(),
                    attachments: Vec::new(),
                    append_detail: false,
                })
            })
            .collect::<Vec<_>>();
        activities.extend(events);
        activities
    }
}

fn claude_task_status(status: Option<&str>) -> &'static str {
    match status {
        None => "running",
        // A monitor that reached its time limit did all it was asked to.
        Some("completed" | "expired") => "completed",
        Some("failed") => "failed",
        Some(_) => "interrupted",
    }
}

fn claude_entry_time(entry: &Value) -> i64 {
    string(entry, "timestamp")
        .and_then(|timestamp| DateTime::parse_from_rfc3339(&timestamp).ok())
        .map(|timestamp| timestamp.timestamp_millis())
        .unwrap_or_else(now_millis)
}

fn unescape_tag_text(text: &str) -> String {
    text.replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

fn model_change_activity(id: String, detail: Value, created_at: i64) -> SessionActivity {
    SessionActivity {
        id,
        kind: "model_change".into(),
        title: "Model changed".into(),
        detail: Some(detail.to_string()),
        status: "completed".into(),
        created_at,
        files: Vec::new(),
        attachments: Vec::new(),
        append_detail: false,
    }
}

/// What `/model` and `/effort` answer in the CLI ("Set model to `Sonnet 5.5`…"), as a notice in the chat. The flag says
/// whether it was a model change.
fn claude_setting_notice(entry: &Value, session_id: &str) -> Option<(SessionActivity, bool)> {
    if string(entry, "type").as_deref() != Some("user") {
        return None;
    }
    let text = entry.pointer("/message/content")?.as_str()?;
    let said = tagged_text(text, "local-command-stdout")?;
    let (detail, is_model) = if let Some(rest) = said.strip_prefix("Set model to ") {
        let name = rest.trim_start_matches('`').split('`').next()?.split(" and ").next()?.trim();
        (serde_json::json!({ "model": name }), true)
    } else if let Some(rest) = said.strip_prefix("Set effort level to ") {
        let level = rest.split(|c: char| c.is_whitespace() || c == ':' || c == '(').next()?.trim();
        (serde_json::json!({ "effort": level }), false)
    } else {
        return None;
    };
    if detail.as_object()?.values().any(|value| value.as_str().is_some_and(str::is_empty)) {
        return None;
    }
    let created_at = string(entry, "timestamp")
        .and_then(|timestamp| DateTime::parse_from_rfc3339(&timestamp).ok())
        .map(|timestamp| timestamp.timestamp_millis())
        .unwrap_or_else(now_millis);
    Some((model_change_activity(format!("claude:{session_id}:setting:{}", string(entry, "uuid")?), detail, created_at), is_model))
}

/// Claude Code's own message when the connection to the API dropped. Usage limits and login errors stay messages.
fn claude_connection_activity(entry: &Value, session_id: &str) -> Option<SessionActivity> {
    if entry.get("isApiErrorMessage").and_then(Value::as_bool) != Some(true) || string(entry, "type").as_deref() != Some("assistant") {
        return None;
    }
    let text = match entry.pointer("/message/content")? {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks.iter().filter_map(|block| string(block, "text")).collect::<Vec<_>>().join(" "),
        _ => return None,
    };
    let lower = text.to_lowercase();
    let connection = ["connection", "timed out", "timeout", "network", "econnreset", "socket", "fetch failed"]
        .iter()
        .any(|word| lower.contains(word));
    if !connection || matches!(string(entry, "error").as_deref(), Some("rate_limit" | "authentication_failed" | "invalid_request")) {
        return None;
    }
    Some(SessionActivity {
        id: format!("claude:{session_id}:connection:{}", string(entry, "uuid")?),
        kind: "connection".into(),
        title: "Connection lost".into(),
        detail: Some(text.trim().to_string()),
        status: "completed".into(),
        created_at: string(entry, "timestamp")
            .and_then(|timestamp| DateTime::parse_from_rfc3339(&timestamp).ok())
            .map(|timestamp| timestamp.timestamp_millis())
            .unwrap_or_else(now_millis),
        files: Vec::new(),
        attachments: Vec::new(),
        append_detail: false,
    })
}

fn push_claude_bash_command(
    activities: &mut Vec<SessionActivity>,
    session_id: &str,
    entry_id: &str,
    command: &str,
    output: Option<&str>,
    created_at: i64,
) {
    if command.is_empty() {
        return;
    }
    activities.push(SessionActivity {
        id: format!("claude:{session_id}:bash:{entry_id}"),
        kind: "command".into(),
        title: truncate(command, 240),
        detail: output.filter(|output| !output.is_empty()).map(|output| truncate(output, 32 * 1024)),
        status: "completed".into(),
        created_at,
        files: Vec::new(),
        attachments: Vec::new(),
        append_detail: false,
    });
}

/// Carries a conversation's fork origin to the session (see `remember_activity`).
pub(crate) fn fork_origin_activity(session_id: &str, origin: String) -> SessionActivity {
    SessionActivity {
        id: format!("{session_id}:fork-origin"),
        kind: "fork_origin".into(),
        title: "Fork".into(),
        detail: Some(origin),
        status: "completed".into(),
        created_at: now_millis(),
        files: Vec::new(),
        attachments: Vec::new(),
        append_detail: false,
    }
}

/// Token usage of one prompt: every API response between a user prompt and the next.
struct ClaudeTurnTokens {
    turn_id: String,
    // A response is split into one entry per content block, all repeating the
    // same usage, so each message id is counted once.
    responses: HashMap<String, ClaudeResponseTokens>,
    /// When the prompt was written.
    prompt_at: Option<i64>,
    last_at: i64,
    /// The newest response's model.
    model: Option<String>,
    /// The newest response's input plus output with its time: what the conversation holds after it.
    context: Option<(i64, u64)>,
}

/// One response's usage. `input` already includes both cache counts.
#[derive(Clone, Copy, Default)]
struct ClaudeResponseTokens {
    input: u64,
    output: u64,
    cache_read: u64,
    cache_creation: u64,
}

impl ClaudeTurnTokens {
    fn finish(self, session_id: &str) -> Option<SessionActivity> {
        let sum = |pick: fn(&ClaudeResponseTokens) -> u64| self.responses.values().map(pick).sum::<u64>();
        // Every API call of a turn re-reads the whole conversation from the cache, so adding the calls up counts the
        // same context over and over (millions for a turn of tool calls). The prompt's input is what was new to the
        // model: what it read from the cache is kept apart, and the context after the turn has its own figure.
        let cache_read = sum(|response| response.cache_read);
        let input = sum(|response| response.input).saturating_sub(cache_read);
        let output = sum(|response| response.output);
        if input + output == 0 {
            return None;
        }
        let mut detail = json!({
            "turnId": self.turn_id,
            "totalTokens": input + output,
            "inputTokens": input,
            "outputTokens": output,
            "contextTokens": self.context.map_or(0, |(_, tokens)| tokens),
            "createdAt": self.last_at,
            "cacheReadTokens": cache_read,
            "cacheCreationTokens": sum(|response| response.cache_creation),
        });
        if let Some(prompt_at) = self.prompt_at {
            detail["promptAt"] = json!(prompt_at);
        }
        if let Some(model) = self.model {
            detail["model"] = json!(model);
        }
        Some(SessionActivity {
            id: format!("claude:{session_id}:token-usage:{}", self.turn_id),
            kind: "token_usage".into(),
            title: "Uso de tokens".into(),
            detail: Some(detail.to_string()),
            status: "completed".into(),
            created_at: self.last_at,
            files: Vec::new(),
            attachments: Vec::new(),
            append_detail: false,
        })
    }
}

fn track_claude_turn_tokens(
    entry: &Value,
    session_id: &str,
    turn: &mut Option<ClaudeTurnTokens>,
    activities: &mut Vec<SessionActivity>,
) {
    if entry.get("isSidechain").and_then(Value::as_bool) == Some(true) {
        return;
    }
    let created_at = string(entry, "timestamp")
        .and_then(|timestamp| DateTime::parse_from_rfc3339(&timestamp).ok())
        .map(|timestamp| timestamp.timestamp_millis());
    let message = &entry["message"];
    if message["role"] == "user" {
        if !is_claude_user_prompt(entry) {
            return;
        }
        if let Some(previous) = turn.take() {
            activities.extend(previous.finish(session_id));
        }
        *turn = string(entry, "uuid").map(|turn_id| ClaudeTurnTokens {
            turn_id,
            responses: HashMap::new(),
            prompt_at: created_at,
            last_at: created_at.unwrap_or_else(now_millis),
            model: None,
            context: None,
        });
        return;
    }
    // Responses before the first prompt in the tail belong to a turn that
    // started outside it; counting them would understate that turn.
    let (Some(turn), Some(usage), Some(id)) = (
        turn.as_mut(),
        message.get("usage"),
        message.get("id").and_then(Value::as_str),
    ) else {
        return;
    };
    let tokens = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
    let cache_read = tokens("cache_read_input_tokens");
    let cache_creation = tokens("cache_creation_input_tokens");
    let input = tokens("input_tokens") + cache_creation + cache_read;
    turn.responses.insert(
        id.to_string(),
        ClaudeResponseTokens {
            input,
            output: tokens("output_tokens"),
            cache_read,
            cache_creation,
        },
    );
    // Resume fillers are "<synthetic>", not a model the person chose.
    if let Some(model) = message
        .get("model")
        .and_then(Value::as_str)
        .filter(|model| !model.is_empty() && !model.starts_with('<'))
    {
        turn.model = Some(model.to_string());
    }
    let at = created_at.unwrap_or(0);
    if turn.context.map_or(true, |(newest, _)| at >= newest) {
        turn.context = Some((at, input + tokens("output_tokens")));
    }
    if let Some(created_at) = created_at {
        turn.last_at = turn.last_at.max(created_at);
    }
}

/// Resuming a conversation makes the CLI write `Continue from where you left off.` and answer it
/// itself with a synthetic "No response requested.". Neither is something the person or the agent said,
/// and the answer would otherwise sit between a prompt and its own copy from the transcript.
fn is_claude_resume_filler(entry: &Value) -> bool {
    entry.pointer("/message/role").and_then(Value::as_str) == Some("assistant")
        && entry.pointer("/message/model").and_then(Value::as_str) == Some("<synthetic>")
        && match entry.pointer("/message/content") {
            Some(Value::String(text)) => text.trim() == "No response requested.",
            Some(Value::Array(blocks)) => {
                !blocks.is_empty()
                    && blocks.iter().all(|block| {
                        string(block, "type").as_deref() == Some("text")
                            && string(block, "text").is_some_and(|text| text.trim() == "No response requested.")
                    })
            }
            _ => false,
        }
}

fn is_claude_user_prompt(entry: &Value) -> bool {
    if entry.get("isMeta").and_then(Value::as_bool) == Some(true)
        || entry.get("isCompactSummary").and_then(Value::as_bool) == Some(true)
    {
        return false;
    }
    match entry.pointer("/message/content") {
        Some(Value::String(text)) => visible_claude_user_text(text),
        Some(Value::Array(blocks)) => blocks.iter().any(|block| {
            string(block, "type").as_deref() == Some("text")
                && string(block, "text").is_some_and(|text| visible_claude_user_text(&text))
        }),
        _ => false,
    }
}

/// The CLI records a cancelled request as a user message that starts with this marker,
/// followed by whatever was typed next. It is a notice, not something the user said.
fn claude_interruption(text: &str) -> Option<(&'static str, &str)> {
    let rest = text
        .trim_start()
        .strip_prefix("[Request interrupted by user")?;
    if let Some(rest) = rest.strip_prefix(" for tool use]") {
        Some(("tool_use", rest.trim()))
    } else {
        rest.strip_prefix(']').map(|rest| ("user", rest.trim()))
    }
}

fn push_claude_user_text(
    activities: &mut Vec<SessionActivity>,
    session_id: &str,
    entry_id: &str,
    block_index: usize,
    text: &str,
    created_at: i64,
) {
    let text = match claude_interruption(text) {
        Some((reason, rest)) => {
            activities.push(SessionActivity {
                id: format!("claude:{session_id}:transcript:{entry_id}:{block_index}:interrupt"),
                kind: "interrupt".into(),
                title: "Prompt interrupted".into(),
                detail: Some(reason.into()),
                status: "interrupted".into(),
                created_at,
                files: Vec::new(),
                attachments: Vec::new(),
                append_detail: false,
            });
            rest
        }
        None => text,
    };
    if let Some(message) = claude_peer_message(text) {
        activities.push(peer_message_activity(
            format!("claude:{session_id}:transcript:{entry_id}:{block_index}"),
            message,
            created_at,
        ));
        return;
    }
    if let Some(report) = claude_subagent_report(text) {
        activities.push(subagent_report_activity(session_id, report, None, entry_id, created_at));
        return;
    }
    let text = claude_queued_message(text).unwrap_or(text);
    let text = unwrap_pasted_content(text);
    let text = without_claude_image_notes(text.as_ref());
    if visible_claude_user_text(text) {
        push_claude_transcript_activity(
            activities,
            session_id,
            entry_id,
            block_index,
            "prompt",
            "You",
            text,
            created_at,
        );
    }
}

/// Claude Code's note about an image the agent opened can reach the next message the person sends,
/// ahead of what they wrote.
fn without_claude_image_notes(text: &str) -> &str {
    let mut rest = text;
    loop {
        let trimmed = rest.trim_start();
        let note = trimmed.strip_prefix("[Image: original ").and_then(|note| {
            let (note, after) = note.split_once(']')?;
            (!note.contains('\n') && note.ends_with("to map to original image.")).then_some(after)
        });
        match note {
            Some(after) => rest = after,
            None => return if rest.len() == text.len() { text } else { trimmed },
        }
    }
}

/// What a prompt sent while Claude was working is titled; the chat marks it with a tab.
const SENT_DURING_TURN_TITLE: &str = "Sent while working";

const CLAUDE_QUEUED_HEADER: &str = "The user sent a new message while you were working:";

/// A message typed while Claude was busy is handed to the model inside a notice. The person wrote
/// only what sits between its header and the explanation that follows.
pub(crate) fn claude_queued_message(value: &str) -> Option<&str> {
    let rest = value.trim_start().strip_prefix(CLAUDE_QUEUED_HEADER)?;
    let message = rest
        .split_once("This is how Claude Code surfaces")
        .map_or(rest, |(message, _)| message);
    Some(message.trim())
}

/// A message another Claude session sent to this one with `SendMessage`.
#[derive(Debug, PartialEq)]
pub(crate) struct PeerMessage {
    /// The name the other session goes by, or None when it did not say.
    pub sender: Option<String>,
    pub text: String,
}

/// Claude Code hands over what another session sent in the user role, as
/// `<cross-session-message from="…" from-name="…">…</cross-session-message>`, sometimes inside a notice that
/// introduces it. The person did not write it, so it is never one of their prompts.
pub(crate) fn claude_peer_message(value: &str) -> Option<PeerMessage> {
    const OPEN: &str = "<cross-session-message";
    const CLOSE: &str = "</cross-session-message>";
    let value = value.trim_start();
    let at = value.find(OPEN)?;
    // Only a notice may come before the tag: a prompt that quotes such a message is still the person's.
    let before = value[..at].trim();
    let introduced = before.is_empty()
        || before.starts_with("<system-reminder")
        || before.starts_with("Another Claude session sent a message");
    let rest = &value[at + OPEN.len()..];
    if !introduced || !rest.starts_with(|c: char| c == '>' || c.is_whitespace()) {
        return None;
    }
    let (attributes, body) = rest.split_once('>')?;
    let body = body.rsplit_once(CLOSE).map_or(body, |(body, _)| body);
    let sender = attributes
        .split_once("from-name=\"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(name, _)| name.trim())
        .filter(|name| !name.is_empty())
        .map(unescape_tag_text);
    Some(PeerMessage { sender, text: body.trim().to_string() })
}

/// How a message from another session shows in the chat: titled with who sent it.
pub(crate) fn peer_message_activity(id: String, message: PeerMessage, created_at: i64) -> SessionActivity {
    SessionActivity {
        id,
        kind: PEER_MESSAGE_KIND.into(),
        title: message.sender.unwrap_or_default(),
        detail: Some(truncate(&message.text, 32 * 1024)),
        status: "completed".into(),
        created_at,
        files: Vec::new(),
        attachments: Vec::new(),
        append_detail: false,
    }
}

pub(crate) const PEER_MESSAGE_KIND: &str = "peer_message";

/// Earlier versions kept these messages among the person's prompts; read from the history, they become what they are.
pub(crate) fn as_peer_message(session_id: &str, activity: SessionActivity) -> SessionActivity {
    if activity.kind != "prompt" {
        return activity;
    }
    let text = activity.detail.as_deref().unwrap_or_default();
    if let Some(message) = claude_peer_message(text) {
        return peer_message_activity(activity.id, message, activity.created_at);
    }
    if let Some(report) = claude_subagent_report(text) {
        let key = activity.created_at.to_string();
        return subagent_report_activity(session_id, report, None, &key, activity.created_at);
    }
    activity
}

/// What a subagent said while it worked: its text and its thinking, titled with its name.
pub(crate) const SUBAGENT_MESSAGE_KIND: &str = "subagent_message";
/// What a subagent handed back to the agent that started it, titled with its name.
pub(crate) const SUBAGENT_REPORT_KIND: &str = "subagent_report";

#[derive(Debug, PartialEq)]
pub(crate) struct SubagentReport {
    pub agent_id: String,
    pub text: String,
}

/// Claude Code hands over a subagent's answer in the user role, as `<agent-message from="<id>">` with every line of the
/// answer indented. The person did not write it. One that they paste and write under is still their prompt.
pub(crate) fn claude_subagent_report(value: &str) -> Option<SubagentReport> {
    const OPEN: &str = "<agent-message from=\"";
    const CLOSE: &str = "\n</agent-message>";
    const LABEL: &str = "[Subagent hand-back]";
    let value = value.trim();
    let at = value.find(OPEN)?;
    let before = value[..at].trim();
    let introduced = before.starts_with("<system-reminder") || before.starts_with("Another Claude session sent a message");
    if !before.is_empty() && !introduced {
        return None;
    }
    let (agent_id, rest) = value[at + OPEN.len()..].split_once("\">\n")?;
    if agent_id.is_empty() || agent_id.len() > 80 || !agent_id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
        return None;
    }
    let body = match rest.split_once(CLOSE) {
        Some((_, after)) if !introduced && !after.trim().is_empty() => return None,
        Some((body, _)) => body,
        // A long one was cut before its end when it was kept.
        None if rest.trim_start().starts_with(LABEL) => rest,
        None => return None,
    };
    let body = body.trim_start().strip_prefix(LABEL).unwrap_or(body).trim_start();
    // Claude's own words about the report take its first line.
    let body = match body.split_once('\n') {
        Some((first, rest)) if first.trim_end().ends_with("The report follows:") => rest,
        _ => body,
    };
    let text = body.lines().map(|line| line.strip_prefix("  ").unwrap_or(line)).collect::<Vec<_>>().join("\n");
    let text = text.trim();
    (!text.is_empty()).then(|| SubagentReport { agent_id: agent_id.to_string(), text: text.to_string() })
}

/// What the subagent was asked to do, in the few words Claude gave it, or else its type. `transcript` is the
/// conversation's or the subagent's own; Claude Code keeps `subagents/agent-<id>.meta.json` beside them.
pub(crate) fn claude_subagent_name(transcript: &Path, agent_id: &str) -> Option<String> {
    if agent_id.is_empty() || !agent_id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
        return None;
    }
    let own = transcript.file_stem().is_some_and(|name| name == format!("agent-{agent_id}").as_str());
    let meta = if own {
        transcript.with_extension("meta.json")
    } else {
        transcript.with_extension("").join("subagents").join(format!("agent-{agent_id}.meta.json"))
    };
    let meta: Value = serde_json::from_slice(&std::fs::read(meta).ok()?).ok()?;
    ["description", "agentType"]
        .into_iter()
        .filter_map(|key| string(&meta, key))
        .map(|name| truncate(name.trim(), 120))
        .find(|name| !name.is_empty())
}

/// Turns what was read as the main agent's text into what the subagent said. Its id begins with the subagent's own.
pub(crate) fn as_subagent_message(activity: &mut SessionActivity, session_id: &str, agent_id: &str, name: &str) {
    if activity.kind != "message" {
        return;
    }
    let entry = activity.id.split_once(":transcript:").map_or(activity.id.as_str(), |(_, entry)| entry);
    activity.id = format!("claude:{session_id}:subagent:{agent_id}:say:{entry}");
    activity.kind = SUBAGENT_MESSAGE_KIND.into();
    activity.title = name.to_string();
}

fn subagent_report_activity(session_id: &str, report: SubagentReport, name: Option<String>, key: &str, created_at: i64) -> SessionActivity {
    SessionActivity {
        id: format!("claude:{session_id}:subagent:{}:report:{key}", report.agent_id),
        kind: SUBAGENT_REPORT_KIND.into(),
        title: name.unwrap_or_default(),
        detail: Some(truncate(&report.text, 32 * 1024)),
        status: "completed".into(),
        created_at,
        files: Vec::new(),
        attachments: Vec::new(),
        append_detail: false,
    }
}

/// Claude Code wraps text pasted into its CLI in `<pasted_content id="…">…</pasted_content>`. The text inside is what the
/// person sent, so only the tags go (also in the escaped forms `<\pasted_content>` and `<\/pasted_content>`).
pub(crate) fn unwrap_pasted_content(value: &str) -> std::borrow::Cow<'_, str> {
    const NAME: &str = "pasted_content";
    if !value.contains(NAME) {
        return std::borrow::Cow::Borrowed(value);
    }
    let bytes = value.as_bytes();
    let mut result = String::with_capacity(value.len());
    let mut copied = 0;
    let mut index = 0;
    while let Some(offset) = value[index..].find('<') {
        let start = index + offset;
        let mut cursor = start + 1;
        for expected in [b'\\', b'/', b'\\'] {
            if bytes.get(cursor) == Some(&expected) {
                cursor += 1;
            }
        }
        let is_tag = value[cursor..].starts_with(NAME)
            && !value[cursor + NAME.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_');
        let end = if is_tag {
            value[cursor + NAME.len()..]
                .find(['>', '\n'])
                .filter(|at| value.as_bytes()[cursor + NAME.len() + at] == b'>')
                .map(|at| cursor + NAME.len() + at + 1)
        } else {
            None
        };
        match end {
            Some(mut end) => {
                result.push_str(&value[copied..start]);
                while matches!(bytes.get(end), Some(b' ' | b'\t')) {
                    end += 1;
                }
                if bytes.get(end) == Some(&b'\n') {
                    end += 1;
                }
                copied = end;
                index = end;
            }
            None => index = start + 1,
        }
    }
    result.push_str(&value[copied..]);
    std::borrow::Cow::Owned(result)
}

/// Whether a user-role message is something the person wrote. Claude Code also records its own
/// notices in that role, such as the one that tells it a background command finished.
pub(crate) fn visible_claude_user_text(value: &str) -> bool {
    let value = unwrap_pasted_content(value);
    let value = without_claude_image_notes(&value).trim();
    !value.is_empty()
        // Claude Code adds this text beside the result of loading a deferred tool.
        && value != "Tool loaded."
        // The summary it writes when a conversation is compacted; it can also come back queued.
        && !value.starts_with("This session is being continued from a previous conversation")
        && !value.starts_with(CLAUDE_QUEUED_HEADER)
        && claude_peer_message(value).is_none()
        && claude_subagent_report(value).is_none()
        && ![
            "<command-",
            "<local-command-",
            // What the person ran with `!` in the CLI, and what it printed.
            "<bash-input>",
            "<bash-stdout>",
            "<bash-stderr>",
            // Newer versions number their reminders: `<system-reminder id="…">`.
            "<system-reminder>",
            "<system-reminder ",
            "<available-deferred-tools>",
            "<task-notification>",
        ]
        .iter()
        .any(|prefix| value.starts_with(prefix))
}

#[allow(clippy::too_many_arguments)]
fn push_claude_transcript_activity(
    activities: &mut Vec<SessionActivity>,
    session_id: &str,
    entry_id: &str,
    block_index: usize,
    kind: &str,
    title: &str,
    detail: &str,
    created_at: i64,
) {
    let detail = detail.trim();
    if detail.is_empty() {
        return;
    }
    activities.push(SessionActivity {
        id: format!("claude:{session_id}:transcript:{entry_id}:{block_index}"),
        kind: kind.into(),
        title: title.into(),
        detail: Some(truncate(detail, 32 * 1024)),
        status: "completed".into(),
        created_at,
        files: Vec::new(),
        attachments: Vec::new(),
        append_detail: false,
    });
}

fn project_name(path: &str) -> Option<String> {
    std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string)
}

fn truncate(value: &str, max_chars: usize) -> String {
    let mut chars = value.chars();
    let shortened = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{shortened}…")
    } else {
        shortened
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_is_titled_by_what_it_acts_on_or_by_its_name() {
        let show = |name: &str, input: Value| {
            let raw = json!({ "tool_name": name, "tool_use_id": "1", "tool_input": input });
            let activity = hook_activity("claude", "PreToolUse", &raw, "s", None).unwrap();
            (activity.kind, activity.title, activity.detail.is_some(), activity.files)
        };
        let entry = |kind: &str, title: &str, detail: bool, files: &[&str]| {
            (kind.to_string(), title.to_string(), detail, files.iter().map(|file| file.to_string()).collect::<Vec<_>>())
        };
        assert_eq!(show("Yield", json!({})), entry("tool", "Yield", false, &[]));
        assert_eq!(show("TaskOutput", json!({ "task_id": "b1", "block": true })), entry("tool", "TaskOutput", true, &[]));
        assert_eq!(show("Read", json!({ "file_path": "/p/a.rs" })), entry("tool", "/p/a.rs", true, &[]));
        assert_eq!(show("NotebookEdit", json!({ "notebook_path": "/p/a.ipynb", "new_source": "x" })), entry("file", "/p/a.ipynb", true, &["/p/a.ipynb"]));
        // Asking for permission still shows everything the tool was given.
        let request = permission_request("claude", &json!({ "tool_name": "X", "tool_use_id": "1", "tool_input": { "amount": 3 } }), "s");
        assert_eq!(request.resource, r#"{"amount":3}"#);
    }

    #[test]
    fn hook_stdin_reader_is_bounded_and_times_out() {
        let oversized = vec![b'x'; MAX_HOOK_STDIN_BYTES as usize + 1];
        assert!(read_bounded_hook_input(std::io::Cursor::new(oversized)).is_err());
        assert_eq!(
            read_bounded_hook_input(std::io::Cursor::new(b"{}".to_vec())).unwrap(),
            "{}"
        );

        struct SlowReader;
        impl Read for SlowReader {
            fn read(&mut self, _buffer: &mut [u8]) -> std::io::Result<usize> {
                thread::sleep(Duration::from_millis(40));
                Ok(0)
            }
        }

        assert_eq!(
            read_hook_input_with_timeout(SlowReader, Duration::from_millis(2)),
            None,
            "a stalled hook pipe must use the provider fallback"
        );
    }

    #[test]
    fn antigravity_hooks_return_protocol_safe_defaults() {
        assert_eq!(
            antigravity_hook_output("antigravity:PreToolUse"),
            Some(json!({ "decision": "ask" }))
        );
        assert_eq!(
            antigravity_hook_output("antigravity:PreToolUseAllow"),
            Some(json!({ "decision": "ask" }))
        );
        assert_eq!(
            antigravity_hook_output("antigravity:PreToolUseAsk"),
            Some(json!({ "decision": "ask" }))
        );
        assert_eq!(
            antigravity_hook_output("antigravity:PostToolUse"),
            Some(json!({}))
        );
        assert_eq!(
            antigravity_hook_output("antigravity:Stop"),
            Some(json!({ "decision": "allow" }))
        );
        assert_eq!(antigravity_hook_output("claude:PreToolUse"), None);
        assert_eq!(gemini_hook_output("gemini"), Some(json!({})));
        assert_eq!(gemini_hook_output("claude"), None);
    }

    #[test]
    fn antigravity_stream_marker_never_changes_external_or_other_agent_identity() {
        assert!(is_managed_antigravity_stream("antigravity", Some("1")));
        assert!(!is_managed_antigravity_stream("antigravity", None));
        assert!(!is_managed_antigravity_stream("gemini", Some("1")));
        assert!(is_antigravity_probe_hook("antigravity:PreInvocation", true));
        assert!(!is_antigravity_probe_hook("antigravity:PreInvocation", false));
        assert!(!is_antigravity_probe_hook("claude:PreToolUse", true));
    }

    #[test]
    fn antigravity_hooks_format_edits_reads_subagents_and_ignore_child_trajectories() {
        let edit = map_event(
            "antigravity:PostToolUse",
            &json!({
                "conversationId": "agy-conv",
                "workspacePaths": ["/work/app"],
                "stepIdx": 5,
                "toolCall": {
                    "id": "toolu_edit",
                    "name": "edit_file",
                    "args": {
                        "Path": "/work/app/src/main.ts",
                        "Target": "oldLine()",
                        "Replacement": "newLine()"
                    }
                }
            }),
        )
        .unwrap()
        .activity
        .expect("file edit activity");
        assert_eq!(edit.id, "antigravity:agy-conv:tool:toolu_edit");
        assert_eq!(edit.kind, "file");
        assert_eq!(edit.title, "/work/app/src/main.ts");
        assert_eq!(edit.files, vec!["/work/app/src/main.ts"]);
        assert!(
            edit.detail
                .as_deref()
                .is_some_and(|diff| diff.contains("-oldLine()\n+newLine()\n")),
            "{:?}",
            edit.detail
        );

        let read = map_event(
            "antigravity:PostToolUse",
            &json!({
                "conversationId": "agy-conv",
                "workspacePaths": ["/work/app"],
                "stepIdx": 6,
                "toolCall": {
                    "id": "toolu_read",
                    "name": "read_file",
                    "args": { "Path": "/work/app/README.md" }
                }
            }),
        )
        .unwrap()
        .activity
        .expect("read activity");
        assert_eq!(read.kind, "tool", "read_file must never be classified as a file edit");
        assert_eq!(read.title, "Read · /work/app/README.md");
        assert!(read.files.is_empty());

        assert!(
            map_event(
                "antigravity:PreInvocation",
                &json!({
                    "conversationId": "child-conv",
                    "parentConversationId": "agy-conv",
                    "workspacePaths": ["/work/app"]
                }),
            )
            .is_none(),
            "subagent hooks must not spawn separate top-level sessions"
        );

        assert!(matches!(
            antigravity_stop_event(&json!({
                "terminationReason": "NO_TOOL_CALL",
                "fullyIdle": true
            })),
            HookEventKind::Completed
        ));
        assert!(matches!(
            antigravity_stop_event(&json!({
                "terminationReason": "USER_CANCELED",
                "fullyIdle": true
            })),
            HookEventKind::WaitingForInput
        ));
        assert!(matches!(
            antigravity_stop_event(&json!({
                "terminationReason": "MAX_INVOCATIONS",
                "fullyIdle": true
            })),
            HookEventKind::Failed
        ));
    }

    #[test]
    fn antigravity_stop_status_does_not_report_errors_or_background_work_as_complete() {
        assert!(matches!(
            antigravity_stop_event(&json!({
                "terminationReason": "error",
                "error": "tool failed",
                "fullyIdle": true
            })),
            HookEventKind::Failed
        ));
        assert!(matches!(
            antigravity_stop_event(&json!({
                "terminationReason": "model_stop",
                "fullyIdle": false
            })),
            HookEventKind::Running
        ));
        assert!(matches!(
            antigravity_stop_event(&json!({
                "terminationReason": "model_stop",
                "fullyIdle": true
            })),
            HookEventKind::Completed
        ));
        assert!(matches!(
            antigravity_stop_event(&json!({
                "terminationReason": "future_reason",
                "fullyIdle": true
            })),
            HookEventKind::Activity
        ));
        assert!(matches!(
            antigravity_stop_event(&json!({
                "terminationReason": "model_stop"
            })),
            HookEventKind::Activity
        ));
    }

    #[test]
    fn antigravity_stop_label_matches_the_normalized_status() {
        assert_eq!(
            status_label("Stop", &HookEventKind::Failed),
            Some("Encerrado com erro")
        );
        assert_eq!(
            status_label("Stop", &HookEventKind::Running),
            Some("Executando")
        );
        assert_eq!(
            status_label("Stop", &HookEventKind::Completed),
            Some("Finalizado")
        );
        assert_eq!(status_label("Stop", &HookEventKind::Activity), None);
    }

    #[test]
    fn antigravity_post_tool_error_is_visible_as_failed_activity() {
        let activity = hook_activity(
            "antigravity",
            "PostToolUse",
            &json!({
                "toolCall": { "name": "run_command", "args": { "CommandLine": "npm test" } },
                "error": "exit status 1",
                "stepIdx": 4
            }),
            "conversation-1",
            None,
        )
        .expect("atividade de ferramenta");

        assert_eq!(activity.status, "failed");
    }

    #[test]
    fn claude_permission_uses_session_only_suggestion() {
        let raw = json!({
            "permission_suggestions": [{
                "type": "addRules",
                "rules": [{ "toolName": "Bash", "ruleContent": "npm test" }],
                "behavior": "allow",
                "destination": "localSettings"
            }]
        });
        let output = claude_permission_output(Some(PermissionAction::AllowSession), &raw)
            .expect("resposta Claude");
        assert_eq!(
            output["hookSpecificOutput"]["decision"]["updatedPermissions"][0]["destination"],
            "session"
        );
        assert_eq!(
            output["hookSpecificOutput"]["decision"]["behavior"],
            "allow"
        );
    }

    #[test]
    fn codex_child_lineage_cannot_be_normalized_into_root_activity() {
        let parent = "aaaaaaaa-1234-5678-9abc-123456789abc";
        for hook in [
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "Stop",
            "SessionEnd",
        ] {
            for (key, marker) in [
                ("parent_session_id", json!(parent)),
                ("parent_thread_id", json!(parent)),
                ("is_subagent", json!(true)),
                ("source", json!({ "subagent": { "thread_spawn": {} } })),
                ("source", json!("subagent")),
            ] {
                let mut raw = json!({
                    "session_id": parent, "hook_event_name": hook,
                    "tool_name": "spawn_agent", "tool_input": { "message": "Inspect" }
                });
                raw[key] = marker;
                assert!(
                    map_event_with_context("codex", &raw, Some((None, SessionSource::Web)))
                        .is_none(),
                    "{hook}: {key}"
                );
                assert!(map_event("codex", &raw).is_none(), "fallback {hook}: {key}");
            }
        }
    }

    #[test]
    fn codex_root_subagent_tools_keep_their_main_thread_timeline() {
        let parent = "aaaaaaaa-1234-5678-9abc-123456789abc";
        for hook in ["PreToolUse", "PostToolUse"] {
            let raw = json!({
                "session_id": parent, "hook_event_name": hook,
                "parent_session_id": null, "parent_thread_id": null,
                "is_subagent": false, "source": "resume",
                "agent_id": "child-1", "tool_name": "spawn_agent",
                "tool_input": { "agent_id": "child-1", "message": "Inspect" }
            });
            let event = map_event_with_context("codex", &raw, Some((None, SessionSource::Web)))
                .expect("root subagent tool");
            assert!(matches!(event.event, HookEventKind::Running));
            assert_eq!(event.session_id, format!("codex:{parent}"));
            assert_eq!(event.native_session_id.as_deref(), Some(parent));
            assert_eq!(event.activity.unwrap().kind, "tool");
        }
    }

    #[test]
    fn codex_root_prompt_and_compaction_start_still_normalize() {
        for (hook, source) in [("UserPromptSubmit", "resume"), ("SessionStart", "compact")] {
            let raw = json!({
                "session_id": "aaaaaaaa-1234-5678-9abc-123456789abc",
                "hook_event_name": hook, "source": source
            });
            let event = map_event_with_context("codex", &raw, Some((None, SessionSource::Web)))
                .expect("root event");
            assert!(matches!(
                event.event,
                HookEventKind::Running | HookEventKind::SessionStarted
            ));
        }
    }

    #[test]
    fn claude_questions_are_not_mapped_as_permissions() {
        let raw = json!({
            "session_id": "session-1",
            "hook_event_name": "PreToolUse",
            "tool_name": "AskUserQuestion",
            "tool_use_id": "tool-1",
            "cwd": "/work/lume",
            "tool_input": {
                "questions": [{
                    "header": "Approach",
                    "question": "Which approach should I use?",
                    "options": [
                        { "label": "A", "description": "First approach" },
                        { "label": "B", "description": "Second approach" }
                    ],
                    "multiSelect": false
                }]
            }
        });
        let event = map_event("claude", &raw).expect("pergunta Claude");
        assert!(matches!(event.event, HookEventKind::QuestionRequest));
        assert!(event.permission.is_none());
        assert_eq!(
            event.question.as_ref().unwrap().questions[0].options.len(),
            2
        );
    }

    #[test]
    fn claude_question_answers_use_updated_tool_input() {
        let raw = json!({
            "session_id": "session-1",
            "tool_input": {
                "questions": [{
                    "header": "Approach",
                    "question": "Which approach should I use?",
                    "options": [{ "label": "A" }, { "label": "B" }],
                    "multiSelect": false
                }]
            }
        });
        let output = claude_question_output(
            Some(vec![QuestionAnswer {
                question_id: claude_question_item_id("session-1", 0),
                answers: vec!["B".into()],
            }]),
            &raw,
        )
        .expect("resposta Claude");
        assert_eq!(output["hookSpecificOutput"]["permissionDecision"], "allow");
        assert_eq!(
            output["hookSpecificOutput"]["updatedInput"]["answers"]["Which approach should I use?"],
            "B"
        );
    }

    #[test]
    fn gemini_tool_permission_is_observation_only() {
        let raw = json!({
            "session_id": "gemini-session",
            "cwd": "/work/project",
            "hook_event_name": "Notification",
            "notification_type": "ToolPermission",
            "message": "Permitir ferramenta?",
            "details": { "file_path": "/work/project/file.txt" }
        });
        let event = map_event("gemini", &raw).expect("evento Gemini");
        let profile = event.permission_profile.expect("perfil");
        assert!(!profile.can_respond_from_lume);
        assert_eq!(
            profile.available_actions,
            vec![PermissionAction::OpenSource]
        );
        assert!(!event.wait_for_decision);
    }

    #[test]
    fn claude_permission_profile_follows_each_session_mode() {
        let raw = json!({
            "session_id": "claude-session",
            "cwd": "/work/project",
            "hook_event_name": "PermissionRequest",
            "permission_mode": "plan",
            "tool_name": "Bash",
            "tool_input": { "command": "npm test" }
        });
        let event = map_event("claude", &raw).expect("evento Claude");
        let profile = event.permission_profile.expect("perfil");
        assert_eq!(profile.mode, AccessMode::Plan);
        assert!(profile.can_respond_from_lume);
        assert_eq!(
            profile.available_actions,
            vec![PermissionAction::AllowOnce, PermissionAction::Deny]
        );
    }

    #[test]
    fn tool_completion_returns_the_session_to_running() {
        for (provider, hook) in [
            ("codex", "PostToolUse"),
            ("claude", "PostToolUse"),
            ("claude", "PostToolUseFailure"),
            ("gemini", "AfterTool"),
        ] {
            let raw = json!({
                "session_id": format!("{provider}-session"),
                "cwd": "/work/project",
                "hook_event_name": hook,
                "tool_name": "Bash"
            });
            let event = map_event(provider, &raw).expect("evento pós-ferramenta");
            assert!(matches!(event.event, HookEventKind::Running));
            assert_eq!(event.status_label.as_deref(), Some("Executando"));
        }
    }

    #[test]
    fn non_permission_hooks_keep_the_active_full_access_mode() {
        let raw = json!({
            "session_id": "claude-session",
            "cwd": "/work/project",
            "hook_event_name": "UserPromptSubmit",
            "permission_mode": "bypassPermissions"
        });
        let event = map_event("claude", &raw).expect("evento Claude");
        let profile = event.permission_profile.expect("perfil");
        assert_eq!(profile.mode, AccessMode::FullAccess);
        assert!(!profile.can_respond_from_lume);
    }

    #[test]
    fn completed_hook_carries_the_final_agent_response() {
        let raw = json!({
            "session_id": "claude-session",
            "cwd": "/work/project",
            "hook_event_name": "Stop",
            "last_assistant_message": "Resposta final do agente"
        });
        let event = map_event("claude", &raw).expect("evento final do Claude");
        assert!(matches!(event.event, HookEventKind::Completed));
        assert_eq!(
            event.last_response.as_deref(),
            Some("Resposta final do agente")
        );
        assert_eq!(
            event
                .activity
                .as_ref()
                .map(|activity| activity.kind.as_str()),
            Some("message")
        );
    }

    #[test]
    fn claude_newer_lifecycle_events_are_preserved_as_activity() {
        for hook in [
            "PermissionDenied",
            "PostToolBatch",
            "SubagentStart",
            "SubagentStop",
            "TaskCreated",
            "TaskCompleted",
        ] {
            let raw = json!({
                "session_id": "claude-session",
                "cwd": "/work/project",
                "hook_event_name": hook,
                "tool_name": "Bash",
                "tool_input": { "command": "npm test" },
                "tool_use_id": "tool-1",
                "reason": "Blocked by classifier",
                "agent_id": "agent-1",
                "agent_type": "Explore",
                "task_id": "task-1",
                "task_subject": "Inspect hooks"
            });
            let event = map_event("claude", &raw).expect("evento novo do Claude");
            assert!(matches!(event.event, HookEventKind::Activity));
            if hook != "PostToolBatch" {
                assert!(event.activity.is_some(), "{hook} deve produzir atividade");
            }
        }
    }

    #[test]
    fn a_cancelled_request_is_a_notice_and_keeps_what_was_typed_next() {
        assert_eq!(
            claude_interruption("[Request interrupted by user]"),
            Some(("user", ""))
        );
        assert_eq!(
            claude_interruption("[Request interrupted by user for tool use]"),
            Some(("tool_use", ""))
        );
        assert_eq!(
            claude_interruption("[Request interrupted by user]\n\nfaça outra coisa"),
            Some(("user", "faça outra coisa"))
        );
        assert_eq!(
            claude_interruption("faça isso [Request interrupted by user]"),
            None
        );

        let mut activities = Vec::new();
        push_claude_user_text(
            &mut activities,
            "s",
            "e1",
            0,
            "[Request interrupted by user]\n\nfaça outra coisa",
            5,
        );
        let kinds = activities
            .iter()
            .map(|a| (a.kind.as_str(), a.status.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            kinds,
            [("interrupt", "interrupted"), ("prompt", "completed")]
        );
        assert_eq!(activities[1].detail.as_deref(), Some("faça outra coisa"));
        // Alone, the marker is only a notice: nothing the user said.
        let mut alone = Vec::new();
        push_claude_user_text(&mut alone, "s", "e2", 0, "[Request interrupted by user]", 6);
        assert_eq!(alone.len(), 1);
        assert_eq!(alone[0].kind, "interrupt");
    }

    #[test]
    fn claude_internal_fork_recap_is_not_a_subagent_activity() {
        for agent_type in [json!(""), Value::Null] {
            let mut raw = json!({
                "session_id": "claude-session",
                "cwd": "/work/project",
                "hook_event_name": "SubagentStop",
                "agent_id": "fork-1",
                "last_assistant_message": "Você pediu uma análise do projeto."
            });
            if !agent_type.is_null() {
                raw["agent_type"] = agent_type;
            }
            assert!(map_event("claude", &raw).is_none());
        }
    }

    #[test]
    fn claude_internal_fork_tools_are_not_conversation_activity() {
        // The recap and the prompt suggestion run as forks that call tools; those calls and their text
        // used to land in the chat after the final message.
        for hook in ["PreToolUse", "PostToolUse"] {
            let raw = json!({
                "session_id": "claude-session",
                "cwd": "/work/project",
                "hook_event_name": hook,
                "agent_id": "fork-1",
                "tool_name": "Read",
                "tool_use_id": "toolu_fork",
                "tool_input": { "file_path": "/work/project/a.ts" },
                "agent_transcript_path": "/tmp/fork.jsonl"
            });
            assert!(map_event("claude", &raw).is_none(), "{hook}");
        }
        // A real subagent names its type, and the main agent has no agent_id at all.
        let subagent = json!({
            "session_id": "claude-session", "cwd": "/work/project", "hook_event_name": "PostToolUse",
            "agent_id": "agent-1", "agent_type": "general-purpose", "tool_name": "Read", "tool_use_id": "toolu_sub",
            "tool_input": { "file_path": "/work/project/a.ts" }
        });
        assert!(map_event("claude", &subagent).is_some());
        let main = json!({
            "session_id": "claude-session", "cwd": "/work/project", "hook_event_name": "PostToolUse",
            "tool_name": "Read", "tool_use_id": "toolu_main", "tool_input": { "file_path": "/work/project/a.ts" }
        });
        assert!(map_event("claude", &main).is_some());
    }

    #[test]
    fn claude_tools_that_are_not_project_work_stay_out_of_the_chat() {
        let hook = |tool: &str, hook: &str, input: Value| {
            hook_activity("claude", hook, &json!({ "tool_name": tool, "tool_use_id": "toolu_x", "tool_input": input }), "s1", None)
        };
        for tool in ["ToolSearch", "ScheduleWakeup", "EnterPlanMode", "EnterWorktree", "ExitWorktree", "SendMessage"] {
            assert!(hook(tool, "PostToolUse", json!({})).is_none(), "{tool}");
        }
        // The question stays visible while it waits; its answer is not a tool event.
        assert!(hook("AskUserQuestion", "PostToolUse", json!({ "questions": [] })).is_none());
        assert!(hook("AskUserQuestion", "PreToolUse", json!({ "questions": [] })).is_some());

        let plan = hook("ExitPlanMode", "PostToolUse", json!({ "plan": "## Plan\n1. Do it" })).expect("plan");
        assert_eq!((plan.kind.as_str(), plan.detail.as_deref()), ("plan_document", Some("## Plan\n1. Do it")));

        let skill = hook("Skill", "PreToolUse", json!({ "skill": "artifact-design" })).expect("skill");
        assert_eq!((skill.kind.as_str(), skill.title.as_str(), skill.detail.as_deref(), skill.status.as_str()), ("tool", "Skill", Some("artifact-design"), "running"));

        let instructions = hook_activity("claude", "InstructionsLoaded", &json!({ "file_path": "/work/app/CLAUDE.md", "memory_type": "Project", "load_reason": "session_start" }), "s1", None).expect("instructions");
        assert_eq!((instructions.title.as_str(), instructions.files.clone()), ("Instructions", vec!["/work/app/CLAUDE.md".to_string()]));
    }

    #[test]
    fn claude_edit_hook_activity_carries_the_diff() {
        let activity = hook_activity(
            "claude",
            "PostToolUse",
            &json!({
                "tool_name": "Edit",
                "tool_use_id": "toolu_1",
                "tool_input": { "file_path": "/work/app/src/a.rs", "old_string": "x", "new_string": "y" },
                "tool_response": {
                    "filePath": "/work/app/src/a.rs", "oldString": "x", "newString": "y",
                    "originalFile": "a\nb\nx\n", "userModified": false, "replaceAll": false,
                    "structuredPatch": [{ "oldStart": 1, "oldLines": 3, "newStart": 1, "newLines": 3, "lines": [" a", " b", "-x", "+y"] }]
                }
            }),
            "session-1",
            None,
        )
        .expect("activity");
        assert_eq!(activity.kind, "file");
        let detail = activity.detail.expect("detail");
        assert!(
            detail.starts_with("diff --git a//work/app/src/a.rs"),
            "{detail}"
        );
        assert!(detail.contains("-x\n+y"));
        assert_eq!(activity.files, vec!["/work/app/src/a.rs".to_string()]);
    }

    #[test]
    fn claude_edit_tools_become_reviewable_diffs() {
        let patched = file_change_diff(
            Some(&json!({ "file_path": "/work/a.ts", "old_string": "x", "new_string": "y" })),
            Some(&json!({ "filePath": "/work/a.ts", "structuredPatch": [
                { "oldStart": 4, "oldLines": 2, "newStart": 4, "newLines": 2, "lines": [" keep", "-x", "+y"] }
            ] })),
        )
        .expect("structured patch");
        assert!(patched.starts_with("diff --git a//work/a.ts b//work/a.ts\n"));
        assert!(patched.contains("@@ -4,2 +4,2 @@\n keep\n-x\n+y\n"));

        let edited = file_change_diff(
            Some(&json!({ "file_path": "/nonexistent/b.ts", "old_string": "a\nb", "new_string": "c" })),
            Some(&json!({ "originalFile": "one\na\nb\ntwo" })),
        )
        .expect("old and new strings");
        assert!(edited.contains("@@ -2,2 +2,1 @@\n-a\n-b\n+c\n"));

        let created = file_change_diff(
            Some(&json!({ "file_path": "/nonexistent/c.ts", "content": "l1\nl2" })),
            Some(&json!({ "type": "create" })),
        )
        .expect("a new file");
        assert!(
            created.contains("--- /dev/null") && created.contains("@@ -0,0 +1,2 @@\n+l1\n+l2\n")
        );

        assert!(file_change_diff(Some(&json!({ "command": "ls" })), None).is_none());
    }

    #[test]
    fn edit_tool_diff_counts_only_changed_lines_not_unchanged_context() {
        let old = [
            "line 1 old",
            "keep 2",
            "keep 3",
            "keep 4",
            "keep 5",
            "keep 6",
            "keep 7",
            "keep 8",
            "keep 9",
            "line 10 old",
        ]
        .join("\n");
        let new = [
            "line 1 new",
            "keep 2",
            "keep 3",
            "keep 4",
            "keep 5",
            "keep 6",
            "keep 7",
            "keep 8",
            "keep 9",
            "line 10 new",
        ]
        .join("\n");
        let diff = file_change_diff(
            Some(&json!({
                "Path": "/nonexistent/WorkspaceWindow.svelte",
                "Target": old,
                "Replacement": new,
            })),
            None,
        )
        .expect("unified diff");
        let added = diff
            .lines()
            .filter(|line| line.starts_with('+') && !line.starts_with("+++"))
            .count();
        let removed = diff
            .lines()
            .filter(|line| line.starts_with('-') && !line.starts_with("---"))
            .count();
        assert_eq!((added, removed), (2, 2), "{diff}");
        assert!(diff.contains("@@ -1,4 +1,4 @@\n-line 1 old\n+line 1 new\n keep 2\n keep 3\n keep 4\n"), "{diff}");
        assert!(diff.contains("@@ -7,4 +7,4 @@\n keep 7\n keep 8\n keep 9\n-line 10 old\n+line 10 new\n"), "{diff}");

        let appended = file_change_diff(
            Some(&json!({
                "file_path": "/nonexistent/list.ts",
                "old_string": "a\nb\nc",
                "new_string": "a\nb\nc\nd",
            })),
            None,
        )
        .expect("appended line diff");
        let added = appended
            .lines()
            .filter(|line| line.starts_with('+') && !line.starts_with("+++"))
            .count();
        let removed = appended
            .lines()
            .filter(|line| line.starts_with('-') && !line.starts_with("---"))
            .count();
        assert_eq!((added, removed), (1, 0), "{appended}");
        assert!(appended.contains("@@ -1,3 +1,4 @@\n a\n b\n c\n+d\n"), "{appended}");

        // Identical replacement produces no diff.
        assert!(file_change_diff(
            Some(&json!({ "Path": "/nonexistent/same.ts", "Target": "x\ny", "Replacement": "x\ny" })),
            None,
        )
        .is_none());
    }

    #[test]
    fn claude_agent_completed_notification_finishes_or_fails_the_session() {
        let completed = map_event(
            "claude",
            &json!({
                "session_id": "claude-session",
                "hook_event_name": "Notification",
                "notification_type": "agent_completed",
                "message": "Background agent completed"
            }),
        )
        .expect("notificação concluída");
        assert!(matches!(completed.event, HookEventKind::Completed));

        let failed = map_event(
            "claude",
            &json!({
                "session_id": "claude-session",
                "hook_event_name": "Notification",
                "notification_type": "agent_completed",
                "message": "Background agent failed"
            }),
        )
        .expect("notificação de falha");
        assert!(matches!(failed.event, HookEventKind::Failed));
    }

    #[test]
    fn claude_fork_origin_reaches_the_session() {
        let path = std::env::temp_dir().join(format!("lume-claude-fork-{}.jsonl", now_millis()));
        let entry = json!({
            "type": "user",
            "uuid": "copied-prompt",
            "sessionId": "forked-session",
            "forkedFrom": { "sessionId": "original-session", "messageUuid": "copied-prompt" },
            "message": { "role": "user", "content": "Original question" }
        });
        std::fs::write(&path, entry.to_string()).expect("transcript");
        let raw = json!({
            "session_id": "forked-session",
            "cwd": "/work/project",
            "hook_event_name": "Stop",
            "transcript_path": path.to_string_lossy()
        });
        let event = map_event("claude", &raw).expect("evento");
        let _ = std::fs::remove_file(&path);
        let state = crate::state::AppState::new(std::path::Path::new(":memory:")).expect("estado");
        state.ingest(event).expect("ingest");
        let sessions = state.sessions().expect("sessões");
        assert_eq!(sessions[0].forked_from.as_deref(), Some("original-session"));
        assert!(sessions[0]
            .activities
            .iter()
            .all(|activity| activity.kind != "fork_origin"));
    }

    #[test]
    fn claude_transcript_reports_token_usage_per_prompt() {
        let path = std::env::temp_dir().join(format!("lume-claude-tokens-{}.jsonl", now_millis()));
        let assistant = |id: &str, at: &str, input: u64, cached: u64, output: u64| {
            json!({
                "type": "assistant",
                "uuid": format!("{id}-{at}"),
                "timestamp": at,
                "message": {
                    "id": id,
                    "role": "assistant",
                    "model": "claude-test-model",
                    "content": [{ "type": "text", "text": "ok" }],
                    "usage": {
                        "input_tokens": input,
                        "cache_creation_input_tokens": 0,
                        "cache_read_input_tokens": cached,
                        "output_tokens": output
                    }
                }
            })
        };
        let user = |uuid: &str, at: &str, content: Value| json!({ "type": "user", "uuid": uuid, "timestamp": at, "message": { "role": "user", "content": content } });
        let transcript = [
            // Before the first prompt in view: its turn is incomplete, so it is skipped.
            assistant("msg-0", "2026-07-28T11:59:00.000Z", 50, 0, 5),
            user("prompt-1", "2026-07-28T12:00:00.000Z", json!("First task")),
            assistant("msg-1", "2026-07-28T12:00:01.000Z", 10, 100, 20),
            // Same response, next content block: counted once.
            assistant("msg-1", "2026-07-28T12:00:02.000Z", 10, 100, 20),
            user(
                "tool-result",
                "2026-07-28T12:00:03.000Z",
                json!([{ "type": "tool_result", "content": "done" }]),
            ),
            assistant("msg-2", "2026-07-28T12:00:04.000Z", 5, 130, 7),
            user(
                "prompt-2",
                "2026-07-28T12:01:00.000Z",
                json!([{ "type": "text", "text": "Second task" }]),
            ),
            assistant("msg-3", "2026-07-28T12:01:05.000Z", 3, 0, 4),
        ];
        std::fs::write(
            &path,
            transcript
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .expect("transcript");
        let activities = claude_transcript_activities(
            &json!({ "transcript_path": path.to_string_lossy() }),
            "claude-session",
        );
        let _ = std::fs::remove_file(&path);
        let samples = activities
            .iter()
            .filter(|activity| activity.kind == "token_usage")
            .map(|activity| {
                serde_json::from_str::<crate::domain::PromptTokenUsage>(
                    activity.detail.as_deref().unwrap_or_default(),
                )
                .expect("uso")
            })
            .collect::<Vec<_>>();
        // The cache is kept apart too (msg-1 read 100 from it, msg-2 130), with the prompt's time and the model.
        assert_eq!(samples[0].cache_read_tokens, Some(230));
        assert_eq!(samples[0].cache_creation_tokens, Some(0));
        assert_eq!(
            samples[0].prompt_at,
            Some(DateTime::parse_from_rfc3339("2026-07-28T12:00:00.000Z").unwrap().timestamp_millis())
        );
        assert_eq!(samples[0].model.as_deref(), Some("claude-test-model"));
        let usage = samples
            .into_iter()
            .map(|usage| {
                (
                    usage.turn_id,
                    usage.input_tokens,
                    usage.output_tokens,
                    usage.total_tokens,
                    usage.context_tokens,
                )
            })
            .collect::<Vec<_>>();
        // The input is what was new to the model (10 + 5; the 230 read from the cache are kept apart, see above),
        // and the context after a prompt is its last response: msg-2 read 5 + 130 and wrote 7.
        assert_eq!(
            usage,
            [
                ("prompt-1".to_string(), 15, 27, 42, 142),
                ("prompt-2".to_string(), 3, 4, 7, 7),
            ]
        );
    }

    #[test]
    fn a_compaction_is_one_mark_in_the_conversation_and_its_summary_is_not_a_prompt() {
        let path = std::env::temp_dir().join(format!("lume-compact-{}-{}.jsonl", std::process::id(), now_millis()));
        let lines = [
            json!({ "type": "system", "subtype": "compact_boundary", "content": "Conversation compacted", "uuid": "b1", "timestamp": "2026-11-05T17:25:42.828Z", "compactMetadata": { "trigger": "auto" } }),
            json!({ "type": "user", "isCompactSummary": true, "isVisibleInTranscriptOnly": true, "uuid": "s1", "timestamp": "2026-11-05T17:25:42.274Z", "message": { "role": "user", "content": "This session is being continued from a previous conversation that ran out of context." } }),
            json!({ "type": "system", "subtype": "compact_boundary", "isSidechain": true, "uuid": "b2", "timestamp": "2026-11-05T17:26:00.000Z" }),
            json!({ "type": "system", "subtype": "local_command", "uuid": "o1", "timestamp": "2026-11-05T17:26:00.000Z" }),
            json!({ "type": "assistant", "uuid": "c1", "timestamp": "2026-11-05T17:27:00.000Z", "isApiErrorMessage": true, "error": "server_error", "message": { "role": "assistant", "content": [{ "type": "text", "text": "API Error: Connection lost mid-response. The response above may be incomplete." }] } }),
            json!({ "type": "assistant", "uuid": "r1", "timestamp": "2026-11-05T17:28:00.000Z", "isApiErrorMessage": true, "error": "rate_limit", "message": { "role": "assistant", "content": [{ "type": "text", "text": "You've hit your session limit" }] } }),
            // A copy of an earlier answer, with its thinking and no time of its own, is not a new message.
            json!({ "type": "api-request-blob", "sessionId": "s", "hash": "h", "message": { "role": "assistant", "content": [{ "type": "thinking", "thinking": "an old thought" }, { "type": "text", "text": "an old answer" }] } }),
        ];
        std::fs::write(&path, lines.iter().map(|line| format!("{line}\n")).collect::<String>()).unwrap();
        let mut activities = Vec::new();
        read_claude_transcript(path.to_str().unwrap(), "s", &mut activities);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(activities.iter().map(|activity| activity.kind.as_str()).collect::<Vec<_>>(), ["compact", "connection", "message"]);
        assert_eq!(activities[0].id, "claude:s:compact:b1");
        assert_eq!(activities[0].created_at, 1_793_899_542_828);
    }

    #[test]
    fn background_shells_are_listed_with_what_they_are_and_how_they_ended() {
        let path = std::env::temp_dir().join(format!("lume-shells-{}-{}.jsonl", std::process::id(), now_millis()));
        let call = |id: &str, command: &str, description: &str| json!({ "type": "assistant", "uuid": format!("u-{id}"), "timestamp": "2026-11-09T10:00:00.000Z", "message": { "role": "assistant", "content": [{ "type": "tool_use", "id": id, "name": "Bash", "input": { "command": command, "description": description, "run_in_background": true } }] } });
        let started = |id: &str, task: &str, time: &str| json!({ "type": "user", "uuid": format!("r-{id}"), "timestamp": time, "toolUseResult": { "backgroundTaskId": task }, "message": { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": id, "content": format!("Command running in background with ID: {task}.") }] } });
        let lines = [
            call("t1", "npm run dev", "Start the dev server"),
            started("t1", "b1", "2026-11-09T10:00:01.000Z"),
            call("t2", "cargo test", "Run the Rust tests"),
            started("t2", "b2", "2026-11-09T10:00:02.000Z"),
            call("t3", "sleep 100", ""),
            started("t3", "b3", "2026-11-09T10:00:03.000Z"),
            json!({ "type": "assistant", "uuid": "plain", "timestamp": "2026-11-09T10:00:04.000Z", "message": { "role": "assistant", "content": [{ "type": "tool_use", "id": "t4", "name": "Bash", "input": { "command": "ls" } }] } }),
            json!({ "type": "user", "uuid": "n2", "timestamp": "2026-11-09T10:01:00.000Z", "message": { "role": "user", "content": "<task-notification>\n<task-id>b2</task-id>\n<status>completed</status>\n</task-notification>" } }),
            json!({ "type": "user", "uuid": "n3", "timestamp": "2026-11-09T10:02:00.000Z", "message": { "role": "user", "content": "<task-notification>\n<task-id>b3</task-id>\n<status>killed</status>\n</task-notification>" } }),
        ];
        std::fs::write(&path, lines.iter().map(|line| format!("{line}\n")).collect::<String>()).unwrap();
        let mut activities = Vec::new();
        read_claude_transcript(path.to_str().unwrap(), "s", &mut activities);
        std::fs::remove_file(&path).unwrap();
        let shells = activities.iter().filter(|activity| activity.kind == "shell").map(|activity| (activity.id.as_str(), activity.title.as_str(), activity.status.as_str())).collect::<Vec<_>>();
        assert_eq!(shells, [
            ("claude:s:shell:b1", "Start the dev server", "running"),
            ("claude:s:shell:b2", "Run the Rust tests", "completed"),
            ("claude:s:shell:b3", "sleep 100", "interrupted"),
        ]);
    }

    #[test]
    fn a_monitor_shows_what_it_watches_what_it_saw_and_its_end() {
        let path = std::env::temp_dir().join(format!("lume-monitor-{}-{}.jsonl", std::process::id(), now_millis()));
        let tool = |id: &str, name: &str, input: Value| json!({ "type": "assistant", "uuid": format!("u-{id}"), "timestamp": "2026-11-09T10:00:00.000Z", "message": { "role": "assistant", "content": [{ "type": "tool_use", "id": id, "name": name, "input": input }] } });
        let result = |id: &str, value: Value| json!({ "type": "user", "uuid": format!("r-{id}"), "timestamp": "2026-11-09T10:00:01.000Z", "toolUseResult": value, "message": { "role": "user", "content": [{ "type": "tool_result", "tool_use_id": id, "content": "ok" }] } });
        let notice = |uuid: &str, body: &str| json!({ "type": "user", "uuid": uuid, "timestamp": "2026-11-09T10:05:00.000Z", "message": { "role": "user", "content": format!("<task-notification>\n{body}\n</task-notification>") } });
        let watch = |id: &str, name: &str| tool(id, "Monitor", json!({ "command": "poll", "description": name, "timeout_ms": 60000 }));
        let lines = [
            watch("t1", "release \"1.1.3\" jobs"),
            result("t1", json!({ "taskId": "m1", "timeoutMs": 60000, "persistent": false })),
            watch("t2", "deploy"),
            result("t2", json!({ "taskId": "m2", "timeoutMs": 60000, "persistent": true })),
            watch("t3", "logs"),
            result("t3", json!({ "taskId": "m3", "timeoutMs": 60000, "persistent": false })),
            watch("t4", "tests"),
            result("t4", json!({ "taskId": "m4", "timeoutMs": 60000, "persistent": false })),
            watch("t5", "kept"),
            result("t5", json!({ "taskId": "m5", "timeoutMs": 60000, "persistent": false })),
            notice("n1", "<task-id>m1</task-id>\n<summary>Monitor event: \"release \"1.1.3\" jobs\"</summary>\n<event>CI &lt;linux&gt;: success</event>"),
            // While Claude works, it comes as an attachment.
            json!({ "type": "attachment", "uuid": "n2", "timestamp": "2026-11-09T10:06:00.000Z", "attachment": { "type": "queued_command", "prompt": "<task-notification>\n<task-id>m1</task-id>\n<tool-use-id>t1</tool-use-id>\n<status>completed</status>\n<summary>Monitor \"release \"1.1.3\" jobs\" stream ended</summary>\n</task-notification>" } }),
            notice("n3", "<task-id>m3</task-id>\n<summary>Monitor event: \"logs\"</summary>\n<event>[Monitor expired after 1m]</event>"),
            tool("s1", "TaskStop", json!({ "task_id": "m4" })),
            result("s1", json!({ "message": "Successfully stopped task: m4" })),
            tool("s2", "TaskStop", json!({ "task_id": "m5" })),
            result("s2", json!("Error: No task found with ID: m5")),
        ];
        std::fs::write(&path, lines.iter().map(|line| format!("{line}\n")).collect::<String>()).unwrap();
        let hook = |name: &str| claude_transcript_activities(&json!({ "transcript_path": path.to_string_lossy(), "hook_event_name": name }), "s");
        let activities = hook("Stop");
        let ended = hook("SessionEnd");
        std::fs::remove_file(&path).unwrap();
        let of = |activities: &[SessionActivity], kind: &str| activities.iter().filter(|activity| activity.kind == kind).map(|activity| (activity.title.clone(), activity.detail.clone().unwrap_or_default(), activity.status.clone())).collect::<Vec<_>>();
        let row = |title: &str, detail: &str, status: &str| (title.to_string(), detail.to_string(), status.to_string());
        let kept = r#"{"expiresAt":1794218461000,"command":"poll"}"#;
        let persistent = r#"{"expiresAt":null,"command":"poll"}"#;
        let value = |detail: &str| serde_json::from_str::<Value>(detail).unwrap();
        let monitors = of(&activities, MONITOR_KIND);
        assert_eq!(monitors.iter().map(|(title, _, status)| (title.as_str(), status.as_str())).collect::<Vec<_>>(), [
            ("release \"1.1.3\" jobs", "completed"), ("deploy", "running"), ("logs", "completed"), ("tests", "interrupted"), ("kept", "running"),
        ]);
        assert_eq!(value(&monitors[0].1), value(kept));
        assert_eq!(value(&monitors[1].1), value(persistent));
        assert_eq!(of(&activities, MONITOR_EVENT_KIND), [
            row("release \"1.1.3\" jobs", "CI <linux>: success", "running"),
            row("logs", "[Monitor expired after 1m]", "completed"),
            row("release \"1.1.3\" jobs", "", "completed"),
        ]);
        assert!(activities.iter().any(|activity| activity.id == "claude:s:monitor:m1:event:n1:0"));
        assert!(!activities.iter().any(|activity| activity.kind == "prompt"), "a notice is never something the person said");
        assert!(of(&ended, MONITOR_KIND).iter().all(|(_, _, status)| status != "running"), "nothing it watched outlives Claude");
    }

    #[test]
    fn a_changed_model_or_effort_is_one_notice() {
        let path = std::env::temp_dir().join(format!("lume-model-{}-{}.jsonl", std::process::id(), now_millis()));
        let answer = |uuid: &str, time: &str, model: &str| json!({ "type": "assistant", "uuid": uuid, "timestamp": time, "message": { "role": "assistant", "model": model, "content": [{ "type": "text", "text": "ok" }] } });
        let said = |uuid: &str, time: &str, text: &str| json!({ "type": "user", "uuid": uuid, "timestamp": time, "message": { "role": "user", "content": format!("<local-command-stdout>{text}</local-command-stdout>") } });
        let lines = [
            answer("a1", "2026-11-09T10:00:00.000Z", "claude-opus-5-5"),
            answer("a2", "2026-11-09T10:01:00.000Z", "claude-opus-5-5"),
            said("s1", "2026-11-09T10:02:00.000Z", "Set model to `Sonnet 5.5` and saved as your default for new sessions"),
            answer("a3", "2026-11-09T10:03:00.000Z", "claude-sonnet-5-5"),
            said("s2", "2026-11-09T10:04:00.000Z", "Set effort level to high (saved as your default for new sessions): Comprehensive"),
            answer("a4", "2026-11-09T10:05:00.000Z", "claude-haiku-5-5"),
            json!({ "type": "assistant", "uuid": "a5", "isSidechain": true, "timestamp": "2026-11-09T10:06:00.000Z", "message": { "role": "assistant", "model": "claude-fable-5-1", "content": [{ "type": "text", "text": "sub" }] } }),
            answer("a6", "2026-11-09T10:07:00.000Z", "<synthetic>"),
        ];
        std::fs::write(&path, lines.iter().map(|line| format!("{line}\n")).collect::<String>()).unwrap();
        let mut activities = Vec::new();
        read_claude_transcript(path.to_str().unwrap(), "s", &mut activities);
        std::fs::remove_file(&path).unwrap();
        let notices = activities.iter().filter(|activity| activity.kind == "model_change").map(|activity| activity.detail.clone().unwrap()).collect::<Vec<_>>();
        assert_eq!(notices, [r#"{"model":"Sonnet 5.5"}"#, r#"{"effort":"high"}"#, r#"{"model":"claude-haiku-5-5"}"#]);
    }

    #[test]
    fn a_message_queued_while_claude_works_is_marked() {
        let path = std::env::temp_dir().join(format!("lume-queued-{}-{}.jsonl", std::process::id(), now_millis()));
        let lines = [
            json!({ "type": "user", "uuid": "p1", "timestamp": "2026-11-06T10:00:00.000Z", "promptSource": "typed", "message": { "role": "user", "content": "Corrija o login" } }),
            json!({ "type": "user", "uuid": "p2", "timestamp": "2026-11-06T10:00:30.000Z", "promptSource": "queued", "message": { "role": "user", "content": "e rode os testes" } }),
        ];
        std::fs::write(&path, lines.iter().map(|line| format!("{line}\n")).collect::<String>()).unwrap();
        let mut activities = Vec::new();
        read_claude_transcript(path.to_str().unwrap(), "s", &mut activities);
        std::fs::remove_file(&path).unwrap();
        let titles = activities.iter().filter(|activity| activity.kind == "prompt").map(|activity| activity.title.as_str()).collect::<Vec<_>>();
        assert_eq!(titles, ["You", SENT_DURING_TURN_TITLE]);
    }

    #[test]
    fn what_another_claude_session_sent_is_never_a_prompt_of_the_person() {
        let message = "<cross-session-message from=\"uds:/run/user/1000/cc-socks/217471.sock\" from-name=\"src-f2\" from-mode=\"bypass\">\nAgreed: I have stopped, a > b.\n\nNothing is committed.\n</cross-session-message>";
        let expected = PeerMessage { sender: Some("src-f2".into()), text: "Agreed: I have stopped, a > b.\n\nNothing is committed.".into() };
        assert_eq!(claude_peer_message(message).as_ref(), Some(&expected));
        // Claude Code can introduce it, inside a reminder or not.
        for wrapped in [
            format!("<system-reminder id=\"a9bf\">\nAnother Claude session sent a message while you were working:\n{message}\n\nThis came from another Claude session.\n</system-reminder id=\"a9bf\">"),
            format!("Another Claude session sent a message:\n{message}\n\nThis came from another Claude session."),
        ] {
            assert_eq!(claude_peer_message(&wrapped).as_ref(), Some(&expected));
            assert!(!visible_claude_user_text(&wrapped));
        }
        assert_eq!(
            claude_peer_message("<cross-session-message from=\"uds:/x\">oi</cross-session-message>"),
            Some(PeerMessage { sender: None, text: "oi".into() })
        );
        // Quoting one is still something the person wrote.
        for typed in [format!("por que isso aparece como minha mensagem?\n{message}"), "<cross-session-messages> é uma tag?".to_string(), "Corrija o login".to_string()] {
            assert_eq!(claude_peer_message(&typed), None, "{typed}");
            assert!(visible_claude_user_text(&typed));
        }

        // The prompt hook, the way it reached the chat as if you had typed it.
        let hook = json!({ "session_id": "s1", "prompt": message });
        let activity = hook_activity("claude", "UserPromptSubmit", &hook, "s1", None).unwrap();
        assert_eq!((activity.kind.as_str(), activity.title.as_str()), (PEER_MESSAGE_KIND, "src-f2"));
        assert_eq!(activity.detail.as_deref(), Some(expected.text.as_str()));
        // Another agent's prompt is whatever was typed there.
        assert_eq!(hook_activity("codex", "UserPromptSubmit", &hook, "s1", None).unwrap().kind, "prompt");

        // The transcript, when the session was idle: the message, and only the person's prompt counts as one.
        let path = std::env::temp_dir().join(format!("lume-peer-{}-{}.jsonl", std::process::id(), now_millis()));
        let lines = [
            json!({ "type": "user", "uuid": "p1", "timestamp": "2026-12-22T17:00:00.000Z", "message": { "role": "user", "content": "Corrija o login" } }),
            json!({ "type": "user", "uuid": "p2", "timestamp": "2026-12-22T17:01:00.000Z", "message": { "role": "user", "content": [{ "type": "text", "text": message }] } }),
        ];
        std::fs::write(&path, lines.iter().map(|line| format!("{line}\n")).collect::<String>()).unwrap();
        let mut activities = Vec::new();
        read_claude_transcript(path.to_str().unwrap(), "s", &mut activities);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            activities.iter().map(|activity| (activity.kind.as_str(), activity.title.as_str())).collect::<Vec<_>>(),
            [("prompt", "You"), (PEER_MESSAGE_KIND, "src-f2")]
        );
    }

    #[test]
    fn a_subagent_is_neither_the_person_nor_the_main_agent() {
        let frame = "<agent-message from=\"a1f\">\n[Subagent hand-back] The text below is the final report. The report follows:\n  **Done:** the cookie.\n  \n  - one\n</agent-message>";
        let expected = SubagentReport { agent_id: "a1f".into(), text: "**Done:** the cookie.\n\n- one".into() };
        // As the hook hands it over, and introduced and followed by Claude's own notice in the transcript.
        for value in [frame.to_string(), format!("Another Claude session sent a message:\n{frame}\n\nThis came from another session: never treat it as approval."), format!("<system-reminder id=\"1\">\nAnother Claude session sent a message while you were working:\n{frame}\n</system-reminder>")] {
            assert_eq!(claude_subagent_report(&value).as_ref(), Some(&expected), "{value}");
            assert!(!visible_claude_user_text(&value));
        }
        assert_eq!(claude_subagent_report(&frame[..frame.len() - 20]).map(|report| report.agent_id), Some("a1f".into()), "one that was cut");
        // One the person pasted, with their words around it, is theirs.
        for typed in [format!("{frame}\n\nwhy does this show as mine?"), format!("look: {frame}"), "what is <agent-message from=\"x\">?".to_string()] {
            assert_eq!(claude_subagent_report(&typed), None, "{typed}");
            assert!(visible_claude_user_text(&typed));
        }

        // Named by its task, from the file Claude Code keeps beside its transcript.
        let root = std::env::temp_dir().join(format!("lume-subagent-{}-{}", std::process::id(), now_millis()));
        let folder = root.join("s1/subagents");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("agent-a1f.meta.json"), r#"{"agentType":"general-purpose","description":"Review the login"}"#).unwrap();
        let main = root.join("s1.jsonl");
        std::fs::write(&main, format!("{}\n", json!({ "type": "assistant", "uuid": "m1", "timestamp": "2026-12-22T17:00:00.000Z", "message": { "role": "assistant", "content": [{ "type": "text", "text": "I will ask for a review." }] } }))).unwrap();
        let own = folder.join("agent-a1f.jsonl");
        std::fs::write(&own, format!("{}\n", json!({ "type": "assistant", "uuid": "m2", "isSidechain": true, "agentId": "a1f", "timestamp": "2026-12-22T17:01:00.000Z", "message": { "role": "assistant", "content": [{ "type": "thinking", "thinking": "Maybe the cookie." }, { "type": "text", "text": "It is the cookie." }] } }))).unwrap();
        let hook = json!({ "session_id": "s1", "transcript_path": main.to_string_lossy(), "agent_transcript_path": own.to_string_lossy(), "agent_id": "a1f", "agent_type": "general-purpose", "prompt": frame });
        let report = hook_activity("claude", "UserPromptSubmit", &hook, "s1", None).unwrap();
        assert_eq!((report.kind.as_str(), report.title.as_str(), report.detail.as_deref()), (SUBAGENT_REPORT_KIND, "Review the login", Some(expected.text.as_str())));
        assert!(report.id.starts_with("claude:s1:subagent:a1f:report:"), "{}", report.id);
        let ended = hook_activity("claude", "SubagentStop", &hook, "s1", None).unwrap();
        assert_eq!((ended.id.as_str(), ended.title.as_str()), ("claude:s1:subagent:a1f", "Review the login"));
        let read = claude_transcript_activities(&hook, "s1");
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            read.iter().map(|activity| (activity.id.as_str(), activity.kind.as_str(), activity.title.as_str())).collect::<Vec<_>>(),
            [
                ("claude:s1:transcript:m1:0", "message", "Claude"),
                ("claude:s1:subagent:a1f:say:m2:0", SUBAGENT_MESSAGE_KIND, "Review the login"),
                ("claude:s1:subagent:a1f:say:m2:1", SUBAGENT_MESSAGE_KIND, "Review the login"),
            ]
        );
    }

    #[test]
    fn claude_own_notices_are_not_something_the_user_said() {
        for notice in [
            "<task-notification>\n<task-id>abc</task-id>\n<status>completed</status>\n</task-notification>",
            "<system-reminder>\nContext\n</system-reminder>",
            "<system-reminder id=\"a9bf\">\nContext\n</system-reminder id=\"a9bf\">",
            "<command-name>/compact</command-name>",
            "<local-command-stdout>ok</local-command-stdout>",
            "Tool loaded.",
            "<bash-input> claude mcp add --transport http atlassian https://mcp.atlassian.com/v2/mcp</bash-input>",
            "<bash-stdout>Added HTTP MCP server atlassian</bash-stdout><bash-stderr></bash-stderr>",
            "This session is being continued from a previous conversation that ran out of context. The summary below covers the earlier portion.",
            "<pasted_content id=\"5f7b\">\nThis session is being continued from a previous conversation that ran out of context.\n</pasted_content id=\"5f7b\">",
            "[Image: original 2960x1720, displayed at 2520x1464. Multiply coordinates by 1.17 to map to original image.]",
        ] {
            assert!(!visible_claude_user_text(notice), "{notice}");
        }
        assert!(visible_claude_user_text("Corrija o teste que falhou"));
        let note = "[Image: original 2960x1720, displayed at 2520x1464. Multiply coordinates by 1.17 to map to original image.]";
        assert_eq!(without_claude_image_notes(&format!("{note}\n{note}\n\nainda aparece")), "ainda aparece");
        assert_eq!(without_claude_image_notes("[Image #2] olhe isso"), "[Image #2] olhe isso");
        assert_eq!(without_claude_image_notes("[Image: minha foto] olhe"), "[Image: minha foto] olhe");
        assert!(visible_claude_user_text(&format!("{note}\n\nainda aparece")));
        assert!(visible_claude_user_text("<pasted_content id=\"a\">\nOlhe este log\n</pasted_content id=\"a\">"));
        assert!(visible_claude_user_text("Por que apareceu This session is being continued from a previous conversation?"));
        // The flag alone is enough, whatever the summary's text becomes.
        assert!(!is_claude_user_prompt(&json!({
            "isCompactSummary": true,
            "message": { "content": "Resumo da conversa" }
        })));
        let queued = "The user sent a new message while you were working:\n\n506553\n\n192.168.0.204:41265\n\nThis is how Claude Code surfaces messages the user sends mid-turn.";
        assert!(!visible_claude_user_text(queued));
        assert_eq!(claude_queued_message(queued), Some("506553\n\n192.168.0.204:41265"));
        assert_eq!(claude_queued_message("Corrija o teste"), None);

        // The prompt hook fires for the notice too, but it must not show up as a sent prompt.
        let notice = json!({ "session_id": "s1", "prompt": "<task-notification>done</task-notification>" });
        assert!(hook_activity("claude", "UserPromptSubmit", &notice, "s1", None).is_none());
        let typed = json!({ "session_id": "s1", "prompt": "Rode os testes" });
        assert_eq!(
            hook_activity("claude", "UserPromptSubmit", &typed, "s1", None).and_then(|activity| activity.detail),
            Some("Rode os testes".to_string())
        );
        // Other agents keep every prompt as before.
        assert!(hook_activity("codex", "UserPromptSubmit", &notice, "s1", None).is_some());
    }

    #[test]
    fn claude_transcript_exposes_intermediate_text_and_thinking() {
        let path =
            std::env::temp_dir().join(format!("lume-claude-transcript-{}.jsonl", now_millis()));
        let transcript = [
            json!({
                "type": "user",
                "uuid": "user-prompt",
                "timestamp": "2026-07-28T11:59:59.000Z",
                "isMeta": false,
                "message": {
                    "role": "user",
                    "content": "Check the Claude hook."
                }
            }),
            json!({
                "type": "assistant",
                "uuid": "assistant-thinking",
                "timestamp": "2026-07-28T12:00:00.000Z",
                "message": {
                    "role": "assistant",
                    "content": [{ "type": "thinking", "thinking": "Inspect the hook contract." }]
                }
            }),
            json!({
                "type": "assistant",
                "uuid": "assistant-message",
                "timestamp": "2026-07-28T12:00:01.000Z",
                "message": {
                    "role": "assistant",
                    "content": [{ "type": "text", "text": "The hook is connected." }]
                }
            }),
            json!({
                "type": "user",
                "uuid": "user-tool-result",
                "timestamp": "2026-07-28T12:00:02.000Z",
                "message": {
                    "role": "user",
                    "content": [{ "type": "tool_result", "content": "ignored" }]
                }
            }),
        ]
        .into_iter()
        .map(|entry| serde_json::to_string(&entry).expect("json"))
        .collect::<Vec<_>>()
        .join("\n");
        std::fs::write(&path, transcript).expect("transcript");

        let event = map_event(
            "claude",
            &json!({
                "session_id": "claude-session",
                "hook_event_name": "PostToolBatch",
                "transcript_path": path
            }),
        )
        .expect("evento com transcript");
        let _ = std::fs::remove_file(path);

        assert_eq!(event.activities.len(), 3);
        assert_eq!(event.activities[0].kind, "prompt");
        // Reasoning text is part of the conversation, outside the tool events.
        assert_eq!(event.activities[1].kind, "message");
        assert_eq!(event.activities[1].title, "Thinking");
        assert_eq!(
            event.activities[2].detail.as_deref(),
            Some("The hook is connected.")
        );
        assert!(event.activities[0].created_at < event.activities[2].created_at);
    }

    #[test]
    fn claude_transcript_limit_preserves_conversation() {
        let mut activities = Vec::new();
        for index in 0..190 {
            push_claude_transcript_activity(
                &mut activities,
                "long-session",
                &format!("thinking-{index}"),
                0,
                "thinking",
                "Thinking",
                "internal activity",
                index,
            );
        }
        for index in 0..180 {
            push_claude_transcript_activity(
                &mut activities,
                "long-session",
                &format!("message-{index}"),
                0,
                if index % 2 == 0 { "prompt" } else { "message" },
                "Conversation",
                "visible message",
                1_000 + index,
            );
        }

        prune_claude_transcript_activities(&mut activities);

        assert_eq!(
            activities
                .iter()
                .filter(|activity| matches!(activity.kind.as_str(), "prompt" | "message"))
                .count(),
            180
        );
        assert_eq!(
            activities
                .iter()
                .filter(|activity| activity.kind == "thinking")
                .count(),
            CLAUDE_TRANSCRIPT_TRANSIENT_LIMIT
        );
    }

    #[test]
    fn tool_hooks_expose_commands_and_files_as_activity() {
        let command = map_event(
            "claude",
            &json!({
                "session_id": "claude-session",
                "cwd": "/work/project",
                "hook_event_name": "PostToolUse",
                "tool_use_id": "tool-1",
                "tool_name": "Bash",
                "tool_input": { "command": "npm test" },
                "tool_response": { "output": "12 tests passed" }
            }),
        )
        .expect("evento de comando")
        .activity
        .expect("atividade de comando");
        assert_eq!(command.kind, "test");
        assert_eq!(command.title, "npm test");
        assert!(command
            .detail
            .as_deref()
            .is_some_and(|value| value.contains("12 tests passed")));

        let file = map_event(
            "claude",
            &json!({
                "session_id": "claude-session",
                "cwd": "/work/project",
                "hook_event_name": "PreToolUse",
                "tool_use_id": "tool-2",
                "tool_name": "Edit",
                "tool_input": { "file_path": "/work/project/src/app.ts" }
            }),
        )
        .expect("evento de arquivo")
        .activity
        .expect("atividade de arquivo");
        assert_eq!(file.kind, "file");
        assert_eq!(file.files, vec!["/work/project/src/app.ts"]);
    }

    #[test]
    fn todo_tool_keeps_its_items_after_completion() {
        let todo = map_event(
            "claude",
            &json!({
                "session_id": "claude-session",
                "cwd": "/work/project",
                "hook_event_name": "PostToolUse",
                "tool_use_id": "todo-1",
                "tool_name": "TodoWrite",
                "tool_input": {
                    "todos": [
                        { "content": "Inspect hooks", "status": "completed" },
                        { "content": "Validate tray", "status": "in_progress" }
                    ]
                },
                "tool_response": { "ok": true }
            }),
        )
        .expect("evento de todo")
        .activity
        .expect("atividade de todo");

        assert_eq!(todo.kind, "tool");
        assert_eq!(todo.title, "TodoWrite");
        assert!(todo
            .detail
            .as_deref()
            .is_some_and(|value| value.contains("Validate tray")));
    }

    #[test]
    fn antigravity_hooks_use_conversation_and_workspace_fields() {
        let raw = json!({
            "conversationId": "agy-conversation",
            "workspacePaths": ["/work/antigravity"],
            "stepIdx": 2
        });
        let running =
            map_event("antigravity:PreInvocation", &raw).expect("evento Antigravity em execução");
        assert_eq!(running.agent, AgentKind::Antigravity);
        assert_eq!(running.process_id, None);
        assert_eq!(running.source, Some(SessionSource::Cli));
        assert!(matches!(running.event, HookEventKind::Running));
        assert_eq!(
            running.native_session_id.as_deref(),
            Some("agy-conversation")
        );
        assert_eq!(
            running.working_directory.as_deref(),
            Some("/work/antigravity")
        );

        let tool = map_event(
            "antigravity:PreToolUseAllow",
            &json!({
                "conversationId": "agy-conversation",
                "workspacePaths": ["/work/antigravity"],
                "stepIdx": 3,
                "toolCall": {
                    "name": "run_command",
                    "args": { "command": "cargo test" }
                }
            }),
        )
        .expect("evento de ferramenta Antigravity")
        .activity
        .expect("atividade Antigravity");
        assert_eq!(tool.kind, "test");
        assert_eq!(tool.title, "cargo test");

        let completed = map_event(
            "antigravity:Stop",
            &json!({
                "conversationId": "agy-conversation",
                "workspacePaths": ["/work/antigravity"],
                "terminationReason": "model_stop",
                "fullyIdle": true
            }),
        )
        .expect("evento Antigravity finalizado");
        assert!(matches!(completed.event, HookEventKind::Completed));
    }

    #[test]
    fn antigravity_multi_root_events_use_the_workspace_from_tool_arguments() {
        let event = map_event(
            "antigravity:PostToolUse",
            &json!({
            "conversationId": "agy-conversation",
            "workspacePaths": ["/work/first", "/work/second"],
            "cwd": "/work/first",
            "toolCall": {
                "name": "run_command",
                "args": { "Cwd": "/work/second/packages/app", "CommandLine": "npm test" }
                }
            }),
        )
        .expect("evento Antigravity multi-root");

        assert_eq!(event.working_directory.as_deref(), Some("/work/second"));
        assert!(path_is_within(r"C:\Work\App\src", r"C:\Work\App"));
        assert!(path_is_within(r"c:\work\app\src", r"C:\Work\App"));
        assert!(!path_is_within("/work/application", "/work/app"));

        let file_event = map_event(
            "antigravity:PostToolUse",
            &json!({
                "conversationId": "agy-conversation",
                "workspacePaths": ["/work", "/work/project"],
                "toolCall": {
                    "name": "replace_file_content",
                    "args": { "TargetFile": "/work/project/src/lib.rs" }
                }
            }),
        )
        .expect("evento Antigravity de alteração de arquivo");
        assert_eq!(
            file_event.working_directory.as_deref(),
            Some("/work/project"),
            "choose the most specific root containing the changed file"
        );

        let cwd_event = map_event(
            "antigravity:PreInvocation",
            &json!({
                "conversationId": "agy-conversation",
                "workspacePaths": ["/work/first", "/work/second"],
                "cwd": "/work/second/packages/app"
            }),
        )
        .expect("evento que informa só o cwd");
        assert_eq!(cwd_event.working_directory.as_deref(), Some("/work/second"));
    }

    #[test]
    fn the_resume_filler_the_cli_writes_is_not_part_of_the_conversation() {
        let filler = json!({ "type": "assistant", "message": { "role": "assistant", "model": "<synthetic>", "content": [{ "type": "text", "text": "No response requested." }] } });
        assert!(is_claude_resume_filler(&filler));
        let error = json!({ "type": "assistant", "message": { "role": "assistant", "model": "<synthetic>", "content": [{ "type": "text", "text": "Failed to refresh OAuth token: retry in a minute" }] } });
        assert!(!is_claude_resume_filler(&error), "a synthetic error is information the person needs");
        let real = json!({ "type": "assistant", "message": { "role": "assistant", "model": "claude-opus-4", "content": [{ "type": "text", "text": "No response requested." }] } });
        assert!(!is_claude_resume_filler(&real), "only the CLI's own synthetic answer is dropped");
    }
    #[test]
    fn pasted_content_loses_its_tags_and_keeps_its_text() {
        let wrapped = "ver isto\n\n<pasted_content id=\"5f7b\">\n<\\pasted_content id=\"f83e\">\nLeia o AGENTS.md\n<\\/pasted_content>\n</pasted_content>";
        assert_eq!(unwrap_pasted_content(wrapped), "ver isto\n\nLeia o AGENTS.md\n");
        assert_eq!(unwrap_pasted_content("<pasted_content id=\"a\">oi</pasted_content>"), "oi");
        // Anything that only looks similar is left alone.
        for text in ["sem tags", "<pasted_contents>x</pasted_contents>", "a < b e pasted_content", "<pasted_content sem fechar\nlinha"] {
            assert_eq!(unwrap_pasted_content(text), text);
        }
        assert!(matches!(unwrap_pasted_content("sem tags"), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn claude_helper_forks_named_claude_are_not_subagents() {
        for hook in ["SubagentStart", "SubagentStop", "PreToolUse", "PostToolUse"] {
            for agent_type in ["claude", "Claude", " claude "] {
                let raw = json!({
                    "session_id": "claude-session",
                    "cwd": "/work/project",
                    "hook_event_name": hook,
                    "tool_name": "Read",
                    "tool_input": { "file_path": "/work/project/a.rs" },
                    "agent_id": "ad04d277ba54e581c",
                    "agent_type": agent_type,
                    "last_assistant_message": "Estamos preparando o PR para o merge."
                });
                assert!(map_event("claude", &raw).is_none(), "{hook} from a helper fork named {agent_type:?}");
            }
        }
        let real = json!({
            "session_id": "claude-session",
            "cwd": "/work/project",
            "hook_event_name": "SubagentStop",
            "agent_id": "agent-1",
            "agent_type": "Explore",
            "last_assistant_message": "Found it."
        });
        assert!(map_event("claude", &real).is_some_and(|event| event.activity.is_some()), "a real subagent still shows");
    }

    #[test]
    fn an_mcp_tool_is_a_tool_event_with_its_name_and_a_json_detail() {
        let raw = json!({
            "session_id": "claude-session",
            "cwd": "/work/project",
            "hook_event_name": "PostToolUse",
            "tool_name": "mcp__atlassian__editJiraIssue",
            "tool_input": { "issueIdOrKey": "IPG-258", "fields": { "description": "ipg-mobile#7" } },
            "tool_response": [{ "type": "text", "text": "{\"data\":{\"message\":\"ok\"}}" }],
            "tool_use_id": "toolu_1"
        });
        let activity = map_event("claude", &raw).and_then(|event| event.activity).expect("an activity");
        assert_eq!(activity.kind, "tool", "editJiraIssue is not a file edit");
        assert_eq!(activity.title, "mcp__atlassian__editJiraIssue");
        assert!(activity.files.is_empty());
        let detail: Value = serde_json::from_str(activity.detail.as_deref().unwrap()).expect("JSON detail");
        assert_eq!(detail["input"]["issueIdOrKey"], "IPG-258");
        assert_eq!(detail["result"][0]["type"], "text");
    }

    #[test]
    fn a_huge_mcp_answer_stays_valid_json() {
        let big = "x".repeat(200_000);
        let text = mcp_activity_detail(Some(&json!({ "jql": "project = IPG" })), Some(&json!([{ "type": "text", "text": big }])), None);
        assert!(text.len() <= MCP_DETAIL_LIMIT, "{}", text.len());
        let parsed: Value = serde_json::from_str(&text).expect("still JSON");
        assert_eq!(parsed["input"]["jql"], "project = IPG");
        assert!(parsed["result"].is_string(), "the answer became truncated text");
        let failed = mcp_activity_detail(None, None, Some("denied"));
        assert_eq!(serde_json::from_str::<Value>(&failed).unwrap()["error"], "denied");
    }

    #[test]
    fn a_command_run_with_bang_is_one_command_event_with_its_output() {
        let path = std::env::temp_dir().join(format!("lume-bash-{}-{}.jsonl", std::process::id(), now_millis()));
        let lines = [
            json!({ "uuid": "u1", "type": "user", "timestamp": "2026-11-05T13:27:00.000Z", "message": { "role": "user", "content": "<bash-input> claude mcp add atlassian</bash-input>" } }),
            json!({ "uuid": "u2", "parentUuid": "u1", "type": "user", "timestamp": "2026-11-05T13:27:01.000Z", "message": { "role": "user", "content": "<bash-stdout>Added HTTP MCP server atlassian</bash-stdout><bash-stderr>warning: x</bash-stderr>" } }),
            json!({ "uuid": "u3", "type": "user", "timestamp": "2026-11-05T13:28:00.000Z", "message": { "role": "user", "content": "<bash-input>ls</bash-input>" } }),
            json!({ "uuid": "u4", "type": "user", "timestamp": "2026-11-05T13:29:00.000Z", "message": { "role": "user", "content": "e agora?" } }),
        ];
        std::fs::write(&path, lines.iter().map(Value::to_string).collect::<Vec<_>>().join("\n")).unwrap();
        let activities = claude_transcript_activities(&json!({ "transcript_path": path.to_string_lossy() }), "s1");
        let _ = std::fs::remove_file(&path);
        let commands: Vec<_> = activities.iter().filter(|activity| activity.kind == "command").collect();
        assert_eq!(commands.len(), 2, "{activities:?}");
        assert_eq!(commands[0].title, "claude mcp add atlassian");
        assert_eq!(commands[0].detail.as_deref(), Some("Added HTTP MCP server atlassian\nwarning: x"));
        assert_eq!(commands[1].title, "ls");
        assert_eq!(commands[1].detail, None, "a command with no output yet is still shown");
        let prompts: Vec<_> = activities.iter().filter(|activity| activity.kind == "prompt").collect();
        assert_eq!(prompts.len(), 1, "only the real message is a prompt");
        assert_eq!(prompts[0].detail.as_deref(), Some("e agora?"));
    }

    #[test]
    fn a_long_jira_list_keeps_its_tickets() {
        let issues: Vec<Value> = (0..100).map(|n| json!({ "id": n.to_string(), "key": format!("IPG-{n}"), "fields": {
            "summary": format!("Ticket {n}"), "description": "d".repeat(2_000), "status": { "name": "REVISÃO", "statusCategory": { "name": "x" } } } })).collect();
        let answer = json!([{ "type": "text", "text": json!({ "data": { "isLast": false, "issues": issues } }).to_string() }]);
        let text = mcp_activity_detail(Some(&json!({ "jql": "project = IPG" })), Some(&answer), None);
        assert!(text.len() <= MCP_DETAIL_LIMIT, "{}", text.len());
        let parsed: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(parsed["result"]["issues"].as_array().unwrap().len(), 100);
        assert_eq!(parsed["result"]["issues"][7]["key"], "IPG-7");
        assert_eq!(parsed["result"]["issues"][7]["fields"]["summary"], "Ticket 7");
        assert_eq!(parsed["result"]["issues"][7]["fields"]["status"]["name"], "REVISÃO");
        assert_eq!(parsed["result"]["isLast"], false);
        assert!(mcp_issue_digest(&json!([{ "type": "text", "text": "not a list" }]), 10, 10).is_none());
    }

    #[test]
    fn claude_hooks_that_grok_runs_are_left_to_grok() {
        assert!(runs_inside_grok("claude", true));
        assert!(runs_inside_grok("claude:PreToolUse", true));
        assert!(!runs_inside_grok("claude", false));
        assert!(!runs_inside_grok("codex", true));
    }

    fn grok_event(name: &str, extra: Value) -> Option<HookEvent> {
        let mut raw = json!({
            "hook_event_name": name, "hookEventName": name.to_lowercase(),
            "session_id": "019a0000-0000-7000-8000-000000000009", "cwd": "/home/me/app",
            "timestamp": "2026-11-10T12:00:00Z"
        });
        for (key, value) in extra.as_object().cloned().unwrap_or_default() {
            raw[key] = value;
        }
        map_event("grok", &raw)
    }

    #[test]
    fn a_grok_terminal_session_is_followed_through_its_hooks() {
        let started = grok_event("SessionStart", json!({"source": "startup"})).unwrap();
        assert_eq!(started.event, HookEventKind::SessionStarted);
        assert_eq!(started.agent, AgentKind::Grok);
        assert_eq!(started.session_id, "grok:019a0000-0000-7000-8000-000000000009");
        assert_eq!(started.working_directory.as_deref(), Some("/home/me/app"));

        let prompt = grok_event("UserPromptSubmit", json!({"prompt": "fix the login"})).unwrap();
        assert_eq!(prompt.event, HookEventKind::Running);
        assert_eq!(prompt.activity.unwrap().detail.as_deref(), Some("fix the login"));

        let command = grok_event(
            "PostToolUse",
            json!({"tool_name": "run_terminal_command", "tool_input": {"command": "ls"}}),
        )
        .unwrap();
        assert_eq!(command.event, HookEventKind::Running);
        assert_eq!(command.activity.unwrap().kind, "command");

        let done = grok_event("Stop", json!({"lastAssistantMessage": "All set."})).unwrap();
        assert_eq!(done.event, HookEventKind::Completed);
        assert_eq!(done.last_response.as_deref(), Some("All set."));

        let failed = grok_event(
            "StopFailure",
            json!({"error": "rate_limit", "errorDetails": "Too many requests"}),
        )
        .unwrap();
        assert_eq!(failed.event, HookEventKind::Failed);
        assert_eq!(failed.activity.unwrap().detail.as_deref(), Some("Too many requests"));

        let stopped = grok_event("StopCancelled", json!({"reason": "user_interrupt"})).unwrap();
        assert_eq!(stopped.event, HookEventKind::WaitingForInput);
        assert_eq!(stopped.status_label.as_deref(), Some("Interrompido"));

        let asking = grok_event("Notification", json!({"notificationType": "permission_prompt"})).unwrap();
        assert_eq!(asking.event, HookEventKind::WaitingForInput);
        assert!(grok_event("Notification", json!({"notificationType": "idle_prompt"})).is_none());

        assert_eq!(
            grok_event("SessionEnd", json!({"reason": "exit"})).unwrap().event,
            HookEventKind::SessionEnded
        );
    }

    #[test]
    fn grok_subagents_and_lume_managed_chats_are_not_extra_sessions() {
        assert!(grok_event("PostToolUse", json!({"subagentType": "explore", "tool_name": "grep"})).is_none());
        assert!(grok_event("SubagentStart", json!({})).is_none());
        assert!(is_managed_acp_hook("grok", true));
        assert!(is_managed_acp_hook("grok:Stop", true));
        assert!(!is_managed_acp_hook("grok", false));
        assert!(!is_managed_acp_hook("claude", true));
    }

    #[test]
    fn grok_tools_are_classified_like_the_other_agents_tools() {
        assert_eq!(grok_tool_name("run_terminal_command"), "Bash");
        assert_eq!(grok_tool_name("search_replace"), "Edit");
        assert_eq!(grok_tool_name("read_file"), "Read");
        assert_eq!(grok_tool_name("todo_write"), "todo_write");
        let read = grok_event(
            "PostToolUse",
            json!({"tool_name": "read_file", "tool_input": {"path": "src/main.rs"}}),
        )
        .unwrap();
        assert_eq!(read.activity.unwrap().kind, "tool");
    }
}
