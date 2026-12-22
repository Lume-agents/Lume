//! Cross-chat mentions (`@chat`) and lightweight ad-hoc handoffs.
//!
//! Mentioning another chat injects a secret-redacted summary of that chat's recent context into
//! the prompt. When a mention is in `auto` mode, the agent may emit `<lume-handoff target="...">`
//! at the end of its final response — strictly scoped to chats explicitly mentioned by the user —
//! and Lume turns it into a clean handoff card and dispatches (or queues for confirmation) to the
//! target chat.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::{
    browser_server::BrowserControl,
    codex_bridge::CodexBridge,
    context_builder, control,
    domain::{
        AccessMode, AgentSession, PromptDelivery, SessionControlOrigin, SessionSource,
        SessionStatus,
    },
    state::{now_millis, AppState},
};

/// Starts the hidden context block appended to a prompt when chats are mentioned.
/// Keep in sync with `lumeChatMentionsMarker` in `src/lib/chatAttachments.ts`.
pub const LUME_CHAT_MENTIONS_MARKER: &str =
    "Lume mentioned chats context (reference and optional delegation; only listed chats may be delegated to):";

const MAX_MENTIONED_CHATS: usize = 4;
const MAX_HANDOFF_DEPTH: u8 = 2;
const MAX_HANDOFF_RECORDS: usize = 120;
const WATCH_TTL_MS: i64 = 30 * 60 * 1_000;
const MAX_MENTION_RESPONSE_CHARS: usize = 1_600;
const MAX_HANDOFF_CONTEXT_CHARS: usize = 4_000;
const MAX_HANDOFF_PROMPT_BYTES: usize = 15 * 1024;
const SESSION_ACTIVITY_LIMIT: usize = 120;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatMentionMode {
    Auto,
    Context,
    Direct,
}

impl Default for ChatMentionMode {
    fn default() -> Self {
        Self::Auto
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMentionInput {
    pub session_id: String,
    #[serde(default)]
    pub mode: ChatMentionMode,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreparedChatMentions {
    pub transport: String,
    pub delegatable_count: usize,
    pub redactions: usize,
    pub skipped: usize,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatHandoffStatus {
    PendingConfirmation,
    Sent,
    Failed,
    Dismissed,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatHandoffRecord {
    pub id: String,
    pub source_session_id: String,
    pub source_name: String,
    pub source_seed: String,
    pub target_session_id: String,
    pub target_name: String,
    pub target_seed: String,
    pub instruction: String,
    pub status: ChatHandoffStatus,
    pub direct: bool,
    pub chain_depth: u8,
    pub source_result_id: Option<String>,
    pub error: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug)]
struct AllowedTarget {
    session_id: String,
    name: String,
    seed: String,
}

#[derive(Clone, Debug)]
struct PendingMentionWatch {
    source_session_id: String,
    source_name: String,
    source_seed: String,
    allowed_targets: HashMap<String, AllowedTarget>,
    baseline_result_ids: HashSet<String>,
    baseline_message_ids: HashSet<String>,
    chain_depth: u8,
    created_at: i64,
}

#[derive(Clone, Default)]
pub struct ChatHandoffRuntime {
    watches: Arc<Mutex<HashMap<String, PendingMentionWatch>>>,
    records: Arc<Mutex<Vec<ChatHandoffRecord>>>,
    depths: Arc<Mutex<HashMap<String, (u8, i64)>>>,
}

impl ChatHandoffRuntime {
    pub fn start_monitor(
        &self,
        state: AppState,
        app: AppHandle,
        bridge: CodexBridge,
        browser: BrowserControl,
    ) {
        let runtime = self.clone();
        std::thread::spawn(move || loop {
            let has_watches = runtime.has_active_watches();
            if has_watches {
                runtime.poll_watches(&app, &state, &bridge, &browser);
            }
            std::thread::sleep(if has_watches {
                Duration::from_millis(450)
            } else {
                Duration::from_millis(1_200)
            });
        });
    }

    pub fn prepare_mentions(
        &self,
        state: &AppState,
        source_session_id: &str,
        mentions: &[ChatMentionInput],
        budget: usize,
    ) -> Result<PreparedChatMentions, String> {
        let sessions = state.bounded_sessions(SESSION_ACTIVITY_LIMIT)?;
        let source = sessions
            .iter()
            .find(|session| session.id == source_session_id)
            .ok_or_else(|| "Source session not found".to_string())?;
        let current_depth = self.active_depth_for(source_session_id);
        let (prepared, allowed_targets) =
            build_mentions_transport(source, mentions, &sessions, budget, current_depth);

        if !allowed_targets.is_empty() {
            let baseline_result_ids = source
                .results
                .iter()
                .map(|result| result.id.clone())
                .collect();
            let baseline_message_ids = completed_message_ids(source);
            let watch = PendingMentionWatch {
                source_session_id: source.id.clone(),
                source_name: session_display_name(source),
                source_seed: session_avatar_seed(source),
                allowed_targets,
                baseline_result_ids,
                baseline_message_ids,
                chain_depth: current_depth,
                created_at: now_millis(),
            };
            if let Ok(mut watches) = self.watches.lock() {
                watches.insert(source.id.clone(), watch);
            }
        } else if let Ok(mut watches) = self.watches.lock() {
            watches.remove(source_session_id);
        }

        Ok(prepared)
    }

    pub fn list_records(&self, session_id: Option<&str>) -> Vec<ChatHandoffRecord> {
        let Ok(records) = self.records.lock() else {
            return Vec::new();
        };
        records
            .iter()
            .filter(|record| match session_id {
                Some(id) => record.source_session_id == id || record.target_session_id == id,
                None => true,
            })
            .cloned()
            .collect()
    }

    pub fn send_direct(
        &self,
        app: &AppHandle,
        state: &AppState,
        bridge: &CodexBridge,
        browser: &BrowserControl,
        source_session_id: &str,
        target_session_id: &str,
        instruction: &str,
        include_context: bool,
    ) -> Result<ChatHandoffRecord, String> {
        let instruction = instruction.trim();
        if instruction.is_empty() {
            return Err("Add an instruction before sending a handoff".into());
        }
        if source_session_id == target_session_id {
            return Err("A chat cannot send a handoff to itself".into());
        }
        let sessions = state.bounded_sessions(SESSION_ACTIVITY_LIMIT)?;
        let source = sessions
            .iter()
            .find(|session| session.id == source_session_id)
            .ok_or_else(|| "Source chat not found".to_string())?;
        let target = sessions
            .iter()
            .find(|session| session.id == target_session_id)
            .ok_or_else(|| "Target chat not found".to_string())?;
        let next_depth = self.active_depth_for(source_session_id).saturating_add(1);
        let prompt = build_handoff_prompt(source, target, instruction, include_context, next_depth);
        let delivery = delivery_for_target(target);
        control::submit_prompt(
            app,
            state,
            bridge,
            browser,
            &target.id,
            &prompt,
            Vec::new(),
            delivery,
            false,
        )?;
        self.record_depth(&target.id, next_depth);
        let now = now_millis();
        let record = ChatHandoffRecord {
            id: format!("handoff:{now}:{}", target.id),
            source_session_id: source.id.clone(),
            source_name: session_display_name(source),
            source_seed: session_avatar_seed(source),
            target_session_id: target.id.clone(),
            target_name: session_display_name(target),
            target_seed: session_avatar_seed(target),
            instruction: instruction.to_string(),
            status: ChatHandoffStatus::Sent,
            direct: true,
            chain_depth: next_depth,
            source_result_id: source.results.last().map(|result| result.id.clone()),
            error: None,
            created_at: now,
            updated_at: now,
        };
        self.push_record(record.clone());
        emit_changed(app, &record);
        Ok(record)
    }

    pub fn confirm_record(
        &self,
        app: &AppHandle,
        state: &AppState,
        bridge: &CodexBridge,
        browser: &BrowserControl,
        handoff_id: &str,
        edited_instruction: Option<&str>,
    ) -> Result<ChatHandoffRecord, String> {
        let existing = {
            let records = self
                .records
                .lock()
                .map_err(|_| "Could not access chat handoffs".to_string())?;
            records
                .iter()
                .find(|record| record.id == handoff_id)
                .cloned()
                .ok_or_else(|| "Chat handoff not found".to_string())?
        };
        let instruction = edited_instruction
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(existing.instruction.as_str())
            .to_string();
        let sessions = state.bounded_sessions(SESSION_ACTIVITY_LIMIT)?;
        let source = sessions
            .iter()
            .find(|session| session.id == existing.source_session_id)
            .ok_or_else(|| "Source chat is no longer available".to_string())?;
        let target = sessions
            .iter()
            .find(|session| session.id == existing.target_session_id)
            .ok_or_else(|| "Target chat is no longer available".to_string())?;
        let prompt = build_handoff_prompt(source, target, &instruction, true, existing.chain_depth);
        let delivery = delivery_for_target(target);
        let outcome = control::submit_prompt(
            app,
            state,
            bridge,
            browser,
            &target.id,
            &prompt,
            Vec::new(),
            delivery,
            false,
        );
        let now = now_millis();
        let updated = match outcome {
            Ok(()) => {
                self.record_depth(&target.id, existing.chain_depth);
                ChatHandoffRecord {
                    instruction,
                    status: ChatHandoffStatus::Sent,
                    error: None,
                    updated_at: now,
                    ..existing
                }
            }
            Err(error) => ChatHandoffRecord {
                instruction,
                status: ChatHandoffStatus::Failed,
                error: Some(error),
                updated_at: now,
                ..existing
            },
        };
        self.replace_record(updated.clone());
        emit_changed(app, &updated);
        if let Some(error) = updated.error.as_ref() {
            return Err(error.clone());
        }
        Ok(updated)
    }

    pub fn dismiss_record(&self, app: &AppHandle, handoff_id: &str) -> Result<ChatHandoffRecord, String> {
        let mut records = self
            .records
            .lock()
            .map_err(|_| "Could not access chat handoffs".to_string())?;
        let record = records
            .iter_mut()
            .find(|record| record.id == handoff_id)
            .ok_or_else(|| "Chat handoff not found".to_string())?;
        record.status = ChatHandoffStatus::Dismissed;
        record.updated_at = now_millis();
        let updated = record.clone();
        drop(records);
        emit_changed(app, &updated);
        Ok(updated)
    }

    fn has_active_watches(&self) -> bool {
        self.watches
            .lock()
            .map(|watches| !watches.is_empty())
            .unwrap_or(false)
    }

    fn active_depth_for(&self, session_id: &str) -> u8 {
        let cutoff = now_millis() - WATCH_TTL_MS;
        let Ok(mut depths) = self.depths.lock() else {
            return 0;
        };
        depths.retain(|_, (_, updated_at)| *updated_at >= cutoff);
        depths.get(session_id).map(|(depth, _)| *depth).unwrap_or(0)
    }

    fn record_depth(&self, session_id: &str, depth: u8) {
        if let Ok(mut depths) = self.depths.lock() {
            depths.insert(session_id.to_string(), (depth, now_millis()));
        }
    }

    fn push_record(&self, record: ChatHandoffRecord) {
        if let Ok(mut records) = self.records.lock() {
            records.push(record);
            if records.len() > MAX_HANDOFF_RECORDS {
                let overflow = records.len() - MAX_HANDOFF_RECORDS;
                records.drain(0..overflow);
            }
        }
    }

    fn replace_record(&self, updated: ChatHandoffRecord) {
        if let Ok(mut records) = self.records.lock() {
            if let Some(slot) = records.iter_mut().find(|item| item.id == updated.id) {
                *slot = updated;
            } else {
                records.push(updated);
            }
        }
    }

    fn poll_watches(
        &self,
        app: &AppHandle,
        state: &AppState,
        bridge: &CodexBridge,
        browser: &BrowserControl,
    ) {
        let now = now_millis();
        let snapshot: Vec<PendingMentionWatch> = {
            let Ok(mut watches) = self.watches.lock() else {
                return;
            };
            watches.retain(|_, watch| now - watch.created_at <= WATCH_TTL_MS);
            watches.values().cloned().collect()
        };
        if snapshot.is_empty() {
            return;
        }
        let Ok(sessions) = state.bounded_sessions(SESSION_ACTIVITY_LIMIT) else {
            return;
        };
        let confirm_always = state
            .preferences()
            .map(|prefs| prefs.confirm_chat_handoffs)
            .unwrap_or(false);

        for watch in snapshot {
            let Some(source) = sessions
                .iter()
                .find(|session| session.id == watch.source_session_id)
            else {
                continue;
            };
            let Some((response_text, result_id)) = completed_response_for_watch(source, &watch)
            else {
                continue;
            };
            // Remove the watch once this turn has completed (whether or not it delegated).
            if let Ok(mut watches) = self.watches.lock() {
                if watches
                    .get(&watch.source_session_id)
                    .is_some_and(|current| current.created_at == watch.created_at)
                {
                    watches.remove(&watch.source_session_id);
                }
            }

            let parsed = parse_lume_handoffs(&response_text);
            if parsed.is_empty() || watch.chain_depth >= MAX_HANDOFF_DEPTH {
                continue;
            }

            let mut handled_targets = HashSet::new();
            for (target_id, instruction) in parsed {
                let Some(allowed) = watch.allowed_targets.get(&target_id) else {
                    continue;
                };
                if target_id == watch.source_session_id || !handled_targets.insert(target_id.clone())
                {
                    continue;
                }
                let next_depth = watch.chain_depth.saturating_add(1);
                let target_session = sessions.iter().find(|session| session.id == target_id);
                let record_id = format!(
                    "handoff:{}:{}:{}",
                    now_millis(),
                    watch.source_session_id,
                    target_id
                );

                let record = match target_session {
                    Some(target) if can_auto_dispatch(target, confirm_always) => {
                        let prompt = build_handoff_prompt(
                            source,
                            target,
                            &instruction,
                            true,
                            next_depth,
                        );
                        let delivery = delivery_for_target(target);
                        match control::submit_prompt(
                            app,
                            state,
                            bridge,
                            browser,
                            &target.id,
                            &prompt,
                            Vec::new(),
                            delivery,
                            false,
                        ) {
                            Ok(()) => {
                                self.record_depth(&target.id, next_depth);
                                ChatHandoffRecord {
                                    id: record_id,
                                    source_session_id: watch.source_session_id.clone(),
                                    source_name: watch.source_name.clone(),
                                    source_seed: watch.source_seed.clone(),
                                    target_session_id: allowed.session_id.clone(),
                                    target_name: allowed.name.clone(),
                                    target_seed: allowed.seed.clone(),
                                    instruction,
                                    status: ChatHandoffStatus::Sent,
                                    direct: false,
                                    chain_depth: next_depth,
                                    source_result_id: result_id.clone(),
                                    error: None,
                                    created_at: now_millis(),
                                    updated_at: now_millis(),
                                }
                            }
                            Err(error) => ChatHandoffRecord {
                                id: record_id,
                                source_session_id: watch.source_session_id.clone(),
                                source_name: watch.source_name.clone(),
                                source_seed: watch.source_seed.clone(),
                                target_session_id: allowed.session_id.clone(),
                                target_name: allowed.name.clone(),
                                target_seed: allowed.seed.clone(),
                                instruction,
                                status: ChatHandoffStatus::Failed,
                                direct: false,
                                chain_depth: next_depth,
                                source_result_id: result_id.clone(),
                                error: Some(error),
                                created_at: now_millis(),
                                updated_at: now_millis(),
                            },
                        }
                    }
                    _ => ChatHandoffRecord {
                        id: record_id,
                        source_session_id: watch.source_session_id.clone(),
                        source_name: watch.source_name.clone(),
                        source_seed: watch.source_seed.clone(),
                        target_session_id: allowed.session_id.clone(),
                        target_name: allowed.name.clone(),
                        target_seed: allowed.seed.clone(),
                        instruction,
                        status: ChatHandoffStatus::PendingConfirmation,
                        direct: false,
                        chain_depth: next_depth,
                        source_result_id: result_id.clone(),
                        error: None,
                        created_at: now_millis(),
                        updated_at: now_millis(),
                    },
                };
                self.push_record(record.clone());
                emit_changed(app, &record);
            }
        }
    }
}

fn emit_changed(app: &AppHandle, record: &ChatHandoffRecord) {
    let _ = app.emit("lume://chat-handoffs-changed", record);
}

fn session_display_name(session: &AgentSession) -> String {
    let name = session.session_name.trim();
    if !name.is_empty() {
        return name.to_string();
    }
    let project = session.project.trim();
    if !project.is_empty() {
        return project.to_string();
    }
    session.agent_label.clone()
}

fn session_avatar_seed(session: &AgentSession) -> String {
    session
        .native_session_id
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            let name = session.session_name.trim();
            (!name.is_empty()).then_some(name)
        })
        .unwrap_or(&session.id)
        .to_string()
}

fn completed_message_ids(session: &AgentSession) -> HashSet<String> {
    session
        .activities
        .iter()
        .filter(|activity| activity.kind == "message" && activity.status != "running")
        .map(|activity| activity.id.clone())
        .collect()
}

fn completed_response_for_watch(
    session: &AgentSession,
    watch: &PendingMentionWatch,
) -> Option<(String, Option<String>)> {
    if matches!(
        session.status,
        SessionStatus::Running | SessionStatus::PermissionRequired
    ) {
        return None;
    }
    if let Some(result) = session
        .results
        .iter()
        .rev()
        .find(|result| !watch.baseline_result_ids.contains(&result.id))
    {
        if !result.response.trim().is_empty() {
            return Some((result.response.clone(), Some(result.id.clone())));
        }
    }
    if let Some(activity) = session.activities.iter().rev().find(|activity| {
        activity.kind == "message"
            && activity.status != "running"
            && !watch.baseline_message_ids.contains(&activity.id)
            && activity
                .detail
                .as_deref()
                .is_some_and(|detail| !detail.trim().is_empty())
    }) {
        return Some((
            activity.detail.clone().unwrap_or_default(),
            Some(activity.id.clone()),
        ));
    }
    None
}

fn delivery_for_target(target: &AgentSession) -> PromptDelivery {
    if matches!(
        target.status,
        SessionStatus::Running | SessionStatus::PermissionRequired
    ) {
        PromptDelivery::Queue
    } else {
        PromptDelivery::NewTurn
    }
}

pub(crate) fn can_auto_dispatch(target: &AgentSession, confirm_always: bool) -> bool {
    if confirm_always {
        return false;
    }
    if let Some(remote) = target.remote.as_ref() {
        return remote.can_prompt;
    }
    if target.control_origin != SessionControlOrigin::Lume && target.source != SessionSource::Web {
        return false;
    }
    !matches!(
        target.permission_profile.mode,
        AccessMode::ReadOnly | AccessMode::Plan
    )
}

fn summarize_session_context(
    session: &AgentSession,
    max_response_chars: usize,
) -> (String, usize) {
    let mut redactions = 0usize;
    let mut lines = Vec::new();
    let name = session_display_name(session);
    lines.push(format!("- Chat: {name} (`{}`)", session.id));
    lines.push(format!("- Agent: {}", session.agent_label));
    if !session.project.trim().is_empty() {
        let (project, count) = context_builder::redact_for_prompt(session.project.trim(), 200);
        redactions += count;
        lines.push(format!("- Project: {project}"));
    }
    lines.push(format!("- Status: {}", session.status_label));

    if let Some(result) = session.results.last() {
        let (response, files, tests) = context_builder::sanitize_workflow_history_result(
            result,
            session.working_directory.as_deref(),
        );
        let cleaned = strip_lume_handoffs(&response);
        let (trimmed, count) = context_builder::redact_for_prompt(&cleaned, max_response_chars);
        redactions += count;
        if !trimmed.trim().is_empty() {
            lines.push(format!("- Latest response:\n{}", indent_block(&trimmed)));
        }
        if !files.is_empty() {
            let list = files.iter().take(12).cloned().collect::<Vec<_>>().join(", ");
            lines.push(format!("- Recent changed files: {list}"));
        }
        if !tests.is_empty() {
            let list = tests.iter().take(6).cloned().collect::<Vec<_>>().join("; ");
            lines.push(format!("- Recent checks: {list}"));
        }
    } else if let Some(response) = session
        .last_response
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        let cleaned = strip_lume_handoffs(response);
        let (trimmed, count) = context_builder::redact_for_prompt(&cleaned, max_response_chars);
        redactions += count;
        if !trimmed.trim().is_empty() {
            lines.push(format!("- Latest response:\n{}", indent_block(&trimmed)));
        }
    }

    (lines.join("\n"), redactions)
}

fn indent_block(value: &str) -> String {
    value
        .lines()
        .map(|line| format!("  {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn build_mentions_transport(
    source: &AgentSession,
    mentions: &[ChatMentionInput],
    sessions: &[AgentSession],
    budget: usize,
    current_depth: u8,
) -> (PreparedChatMentions, HashMap<String, AllowedTarget>) {
    let mut allowed_targets = HashMap::new();
    let mut sections = Vec::new();
    let mut redactions = 0usize;
    let mut skipped = 0usize;
    let mut seen = HashSet::new();

    let delegatable_allowed = current_depth < MAX_HANDOFF_DEPTH;

    let mut used_bytes = LUME_CHAT_MENTIONS_MARKER.len() + 360;
    for mention in mentions.iter().take(MAX_MENTIONED_CHATS) {
        if mention.mode == ChatMentionMode::Direct
            || mention.session_id == source.id
            || !seen.insert(mention.session_id.clone())
        {
            continue;
        }
        let Some(target) = sessions.iter().find(|session| session.id == mention.session_id) else {
            skipped += 1;
            continue;
        };
        let can_delegate = mention.mode == ChatMentionMode::Auto && delegatable_allowed;
        let mode_label = if can_delegate {
            "delegation: allowed"
        } else {
            "delegation: read-only"
        };
        let (summary, count) = summarize_session_context(target, MAX_MENTION_RESPONSE_CHARS);
        redactions += count;
        let block = format!("### Mentioned chat ({mode_label})\n{summary}");
        if budget > 0 && used_bytes + block.len() + 4 > budget {
            skipped += 1;
            continue;
        }
        used_bytes += block.len() + 4;
        sections.push(block);
        if can_delegate {
            allowed_targets.insert(
                target.id.clone(),
                AllowedTarget {
                    session_id: target.id.clone(),
                    name: session_display_name(target),
                    seed: session_avatar_seed(target),
                },
            );
        }
    }

    if sections.is_empty() {
        return (
            PreparedChatMentions {
                transport: String::new(),
                delegatable_count: 0,
                redactions,
                skipped,
            },
            allowed_targets,
        );
    }

    let mut transport = format!("\n\n{LUME_CHAT_MENTIONS_MARKER}\n\n{}", sections.join("\n\n"));
    if !allowed_targets.is_empty() {
        transport.push_str(
            "\n\nDelegation protocol:\n\
             Only if the user explicitly asked to assign, hand off, or have a chat marked `delegation: allowed` do work, \
             finish your own work first and append one `<lume-handoff target=\"<session-id>\">...</lume-handoff>` block \
             at the very end of your final response containing a clear, self-contained instruction for that chat. \
             If the user only referenced a chat for context, do NOT emit `<lume-handoff>`.",
        );
    }

    let delegatable_count = allowed_targets.len();
    (
        PreparedChatMentions {
            transport,
            delegatable_count,
            redactions,
            skipped,
        },
        allowed_targets,
    )
}

pub(crate) fn build_handoff_prompt(
    source: &AgentSession,
    target: &AgentSession,
    instruction: &str,
    include_context: bool,
    chain_depth: u8,
) -> String {
    let source_name = session_display_name(source);
    let target_name = session_display_name(target);
    let (clean_instruction, _) = context_builder::redact_for_prompt(instruction.trim(), 4_000);
    let mut prompt = format!(
        "# Lume chat handoff\n\n\
         From: **{source_name}** (`{}`)\n\
         To: **{target_name}**\n\
         Depth: {chain_depth}\n\n\
         ## Instruction\n\n\
         {clean_instruction}",
        source.id
    );
    if include_context {
        let remaining = MAX_HANDOFF_PROMPT_BYTES.saturating_sub(prompt.len() + 80);
        if remaining > 240 {
            let max_chars = remaining.min(MAX_HANDOFF_CONTEXT_CHARS);
            let (summary, _) = summarize_session_context(source, max_chars);
            let block = format!("\n\n## Context from {source_name}\n\n{summary}");
            if prompt.len() + block.len() <= MAX_HANDOFF_PROMPT_BYTES {
                prompt.push_str(&block);
            }
        }
    }
    prompt
}

/// Parses `<lume-handoff target="...">instruction</lume-handoff>` blocks from a response.
pub fn parse_lume_handoffs(text: &str) -> Vec<(String, String)> {
    let mut results = Vec::new();
    let lower = text.to_ascii_lowercase();
    let open_needle = "<lume-handoff";
    let close_needle = "</lume-handoff>";
    let mut cursor = 0usize;

    while let Some(rel_start) = lower[cursor..].find(open_needle) {
        let start = cursor + rel_start;
        let after_open = start + open_needle.len();
        let Some(rel_tag_end) = text[after_open..].find('>') else {
            break;
        };
        let attrs = &text[after_open..after_open + rel_tag_end];
        let body_start = after_open + rel_tag_end + 1;
        let Some(rel_close) = lower[body_start..].find(close_needle) else {
            break;
        };
        let body_end = body_start + rel_close;
        cursor = body_end + close_needle.len();

        if let Some(target) = extract_target_attr(attrs) {
            let body = text[body_start..body_end].trim();
            if !target.is_empty() && !body.is_empty() {
                results.push((target, body.to_string()));
            }
        }
    }
    results
}

/// Strips `<lume-handoff ...>...</lume-handoff>` blocks from display text.
pub fn strip_lume_handoffs(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let open_needle = "<lume-handoff";
    let close_needle = "</lume-handoff>";
    let mut output = String::with_capacity(text.len());
    let mut cursor = 0usize;

    while let Some(rel_start) = lower[cursor..].find(open_needle) {
        let start = cursor + rel_start;
        output.push_str(&text[cursor..start]);
        let after_open = start + open_needle.len();
        let Some(rel_tag_end) = text[after_open..].find('>') else {
            output.push_str(&text[start..]);
            return output.trim().to_string();
        };
        let body_start = after_open + rel_tag_end + 1;
        let Some(rel_close) = lower[body_start..].find(close_needle) else {
            output.push_str(&text[start..]);
            return output.trim().to_string();
        };
        cursor = body_start + rel_close + close_needle.len();
    }
    output.push_str(&text[cursor..]);
    output.trim().to_string()
}

fn extract_target_attr(attrs: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let pos = lower.find("target=")?;
    let rest = attrs[pos + 7..].trim_start();
    let quote = rest.chars().next()?;
    if quote == '"' || quote == '\'' {
        let inner = &rest[1..];
        let end = inner.find(quote)?;
        return Some(inner[..end].trim().to_string());
    }
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    Some(rest[..end].trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{AgentKind, PermissionProfile, SessionResult};

    fn sample_session(id: &str, name: &str, mode: AccessMode) -> AgentSession {
        AgentSession {
            id: id.into(),
            agent: AgentKind::Codex,
            agent_label: "Codex".into(),
            session_name: name.into(),
            project: "Lume".into(),
            source: SessionSource::Desktop,
            source_app: None,
            control_origin: SessionControlOrigin::Lume,
            status: SessionStatus::Completed,
            status_label: "Completed".into(),
            started_at: "2026-12-11T10:00:00Z".into(),
            updated_at: 1000,
            process_id: None,
            native_session_id: Some(format!("native-{id}")),
            working_directory: Some("/work/lume".into()),
            permission_profile: PermissionProfile {
                mode,
                label: "Workspace write".into(),
                approval_policy: "on-request".into(),
                approvals_reviewer: None,
                can_respond_from_lume: true,
                available_actions: Vec::new(),
            },
            pending_permission: None,
            pending_question: None,
            last_response: Some("Updated API endpoint with durationMs.".into()),
            results: vec![SessionResult {
                id: format!("res-{id}"),
                response: "Updated API endpoint with durationMs.".into(),
                created_at: 1000,
                files: vec!["src/api.ts".into()],
                tests: vec!["npm test passed".into()],
                duration_ms: Some(1200),
                file_changes: Vec::new(),
            }],
            activities: Vec::new(),
            rate_limits: Vec::new(),
            rate_limits_error: None,
            prompt_token_usage: Vec::new(),
            forked_from: None,
            remote: None,
            parent_session_id: None,
        }
    }

    #[test]
    fn parses_and_strips_lume_handoff_tags() {
        let text = "Done with the backend fix.\n\n<lume-handoff target=\"mobile-1\">\nUpdate the mobile client to read durationMs.\n</lume-handoff>\n<lume-handoff target='qa-2'>Run smoke tests.</lume-handoff>";
        let parsed = parse_lume_handoffs(text);
        assert_eq!(parsed.len(), 2);
        assert_eq!(
            parsed[0],
            (
                "mobile-1".into(),
                "Update the mobile client to read durationMs.".into()
            )
        );
        assert_eq!(parsed[1], ("qa-2".into(), "Run smoke tests.".into()));
        assert_eq!(strip_lume_handoffs(text), "Done with the backend fix.");
    }

    #[test]
    fn transport_scopes_delegation_to_auto_mentions_and_excludes_self() {
        let source = sample_session("backend", "Backend", AccessMode::WorkspaceWrite);
        let mobile = sample_session("mobile", "Mobile", AccessMode::WorkspaceWrite);
        let docs = sample_session("docs", "Docs", AccessMode::WorkspaceWrite);
        let sessions = vec![source.clone(), mobile, docs];
        let mentions = vec![
            ChatMentionInput {
                session_id: "backend".into(),
                mode: ChatMentionMode::Auto,
            },
            ChatMentionInput {
                session_id: "mobile".into(),
                mode: ChatMentionMode::Auto,
            },
            ChatMentionInput {
                session_id: "docs".into(),
                mode: ChatMentionMode::Context,
            },
        ];
        let (prepared, allowed) = build_mentions_transport(&source, &mentions, &sessions, 10_000, 0);
        assert_eq!(prepared.delegatable_count, 1);
        assert!(allowed.contains_key("mobile"));
        assert!(!allowed.contains_key("docs"));
        assert!(!allowed.contains_key("backend"));
        assert!(prepared.transport.contains(LUME_CHAT_MENTIONS_MARKER));
        assert!(prepared.transport.contains("delegation: allowed"));
        assert!(prepared.transport.contains("delegation: read-only"));
    }

    #[test]
    fn auto_dispatch_respects_confirmation_and_permission_modes() {
        let writable = sample_session("mobile", "Mobile", AccessMode::WorkspaceWrite);
        let read_only = sample_session("review", "Review", AccessMode::ReadOnly);
        let plan_only = sample_session("plan", "Plan", AccessMode::Plan);
        assert!(can_auto_dispatch(&writable, false));
        assert!(!can_auto_dispatch(&writable, true));
        assert!(!can_auto_dispatch(&read_only, false));
        assert!(!can_auto_dispatch(&plan_only, false));
    }

    #[test]
    fn builds_structured_handoff_prompt_with_source_context() {
        let source = sample_session("backend", "Backend", AccessMode::WorkspaceWrite);
        let target = sample_session("mobile", "Mobile", AccessMode::WorkspaceWrite);
        let prompt = build_handoff_prompt(&source, &target, "Adjust client payload", true, 1);
        assert!(prompt.starts_with("# Lume chat handoff"));
        assert!(prompt.contains("From: **Backend** (`backend`)"));
        assert!(prompt.contains("To: **Mobile**"));
        assert!(prompt.contains("Adjust client payload"));
        assert!(prompt.contains("Updated API endpoint with durationMs."));
    }
}
