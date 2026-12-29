use std::{collections::HashMap, path::Path};

use rusqlite::{params, Connection};

use crate::domain::{
    AgentKind, AgentSession, GlobalMessageHit, HistoryEntry, MobileScope, PairedDevice,
    Preferences, ResultNote, ReviewDecision, ReviewDecisionKind, ReviewNote, ScheduledTask,
    ScheduledTaskRun, SessionActivity, SessionControlOrigin, SessionModelOverride, SessionNote,
    SessionResult, SessionStatus, WorkflowHistoryRecord,
};

pub struct Store {
    connection: Connection,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationPromptIndexEntry {
    pub id: String,
    pub created_at: i64,
    pub detail: String,
}

#[derive(Clone, Debug)]
pub struct QueuedPromptRecovery {
    pub session_id: String,
    pub activity_id: String,
    pub thread_id: String,
}

#[derive(Clone, Debug)]
pub struct TakeoverRecovery {
    pub session: AgentSession,
    pub phase: String,
}

/// The note columns in the order `query_notes` reads them.
const NOTE_COLUMNS: &str = "id, native_session_id, title, body, kind, pinned, created_at, updated_at, \
     agent, project, prompt_activity_id, prompt_excerpt, tags, source_activity_id";

/// Adds the columns a table lacks, so older databases gain them without losing rows; safe to run every start.
fn add_missing_columns(connection: &Connection, table: &str, columns: &[(&str, &str)]) -> Result<(), String> {
    let existing = connection
        .prepare(&format!("PRAGMA table_info({table})"))
        .and_then(|mut statement| {
            statement
                .query_map([], |row| row.get::<_, String>(1))?
                .collect::<Result<Vec<_>, _>>()
        })
        .map_err(|error| error.to_string())?;
    for (name, definition) in columns {
        if !existing.iter().any(|column| column == name) {
            connection
                .execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {name} {definition};"))
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

const EVENT_SYNC_SLACK_MS: i64 = 10 * 60 * 1000;
const EVENT_DETAIL_CHARS: usize = 160;
const EVENT_FILES: usize = 20;

impl Store {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }

        let connection = Connection::open(path).map_err(|error| error.to_string())?;
        connection
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                 PRAGMA foreign_keys = ON;
                 PRAGMA secure_delete = ON;
                 DROP TABLE IF EXISTS sessions;
                 CREATE TABLE IF NOT EXISTS history (
                    id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL,
                    agent_label TEXT NOT NULL,
                    project TEXT NOT NULL,
                    event TEXT NOT NULL,
                    summary TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_history_created_at
                    ON history(created_at DESC);
                 CREATE TABLE IF NOT EXISTS preferences (
                    id INTEGER PRIMARY KEY CHECK (id = 1),
                    payload TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS result_notes (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    body TEXT NOT NULL,
                    agent_label TEXT NOT NULL,
                    project TEXT NOT NULL,
                    files TEXT NOT NULL,
                    tests TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS review_notes (
                    id TEXT PRIMARY KEY,
                    native_session_id TEXT NOT NULL,
                    result_id TEXT NOT NULL,
                    body TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    UNIQUE(native_session_id, result_id)
                 );
                 CREATE INDEX IF NOT EXISTS idx_review_notes_session
                    ON review_notes(native_session_id, updated_at DESC);
                 CREATE TABLE IF NOT EXISTS review_decisions (
                    id TEXT PRIMARY KEY,
                    native_session_id TEXT NOT NULL,
                    result_id TEXT NOT NULL,
                    decision TEXT NOT NULL,
                    note TEXT,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL,
                    UNIQUE(native_session_id, result_id)
                 );
                 CREATE INDEX IF NOT EXISTS idx_review_decisions_session
                    ON review_decisions(native_session_id, updated_at DESC);
                 CREATE TABLE IF NOT EXISTS mobile_devices (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    token_hash TEXT NOT NULL UNIQUE,
                    created_at INTEGER NOT NULL,
                    last_seen_at INTEGER,
                    scopes TEXT NOT NULL,
                    relay_public_key TEXT
                 );
                 CREATE TABLE IF NOT EXISTS session_plans (
                    native_session_id TEXT PRIMARY KEY,
                    content TEXT NOT NULL,
                    source_activity_id TEXT,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS session_notes (
                    id TEXT PRIMARY KEY,
                    native_session_id TEXT NOT NULL,
                    title TEXT NOT NULL,
                    body TEXT NOT NULL,
                    kind TEXT NOT NULL,
                    pinned INTEGER NOT NULL DEFAULT 0,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_session_notes_session
                    ON session_notes(native_session_id, pinned DESC, updated_at DESC);
                 CREATE TABLE IF NOT EXISTS dismissed_session_notes (
                    id TEXT PRIMARY KEY,
                    dismissed_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS conversation_activities (
                    thread_key TEXT NOT NULL,
                    activity_id TEXT NOT NULL,
                    payload TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    PRIMARY KEY(thread_key, activity_id)
                 );
                 -- Threads whose past operational events were archived in full once; afterwards only new ones are written.
                 CREATE TABLE IF NOT EXISTS conversation_event_sync (
                    thread_key TEXT PRIMARY KEY
                 );
                 CREATE INDEX IF NOT EXISTS idx_conversation_activities_thread
                    ON conversation_activities(thread_key, created_at ASC);
                 CREATE TABLE IF NOT EXISTS conversation_results (
                    thread_key TEXT NOT NULL,
                    result_id TEXT NOT NULL,
                    payload TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    PRIMARY KEY(thread_key, result_id)
                 );
                 CREATE INDEX IF NOT EXISTS idx_conversation_results_thread
                    ON conversation_results(thread_key, created_at ASC);
                 -- omp JSONL is the conversation source; do not retain a second copy in Lume.
                 DELETE FROM conversation_activities WHERE thread_key LIKE 'omp:%';
                 DELETE FROM conversation_results WHERE thread_key LIKE 'omp:%';
                 -- Claude's internal helper forks (recap, prompt suggestion) were once recorded as subagents named claude.
                 DELETE FROM conversation_activities
                    WHERE activity_id LIKE 'claude:%:subagent:%'
                      AND payload LIKE '%\"kind\":\"subagent\"%'
                      AND payload LIKE '%\"title\":\"claude\"%';
                 CREATE TABLE IF NOT EXISTS managed_sessions (
                    session_id TEXT PRIMARY KEY,
                    payload TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS managed_model_settings (
                    agent TEXT NOT NULL,
                    native_session_id TEXT NOT NULL,
                    payload TEXT NOT NULL,
                    PRIMARY KEY(agent, native_session_id)
                 );
                 CREATE TABLE IF NOT EXISTS managed_permission_modes (
                    agent TEXT NOT NULL,
                    native_session_id TEXT NOT NULL,
                    mode TEXT NOT NULL,
                    PRIMARY KEY(agent, native_session_id)
                 );
                 CREATE TABLE IF NOT EXISTS codex_cli_display_links (
                    process_key TEXT PRIMARY KEY,
                    process_id INTEGER NOT NULL UNIQUE,
                    payload TEXT NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS queued_prompt_journal (
                    activity_id TEXT PRIMARY KEY,
                    session_id TEXT NOT NULL,
                    thread_id TEXT NOT NULL,
                    created_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS takeover_operations (
                    session_id TEXT PRIMARY KEY,
                    payload TEXT NOT NULL,
                    phase TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS workflow_runs (
                    workflow_id TEXT PRIMARY KEY,
                    payload TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS workflow_run_history (
                    run_id TEXT PRIMARY KEY,
                    workflow_id TEXT NOT NULL,
                    payload TEXT NOT NULL,
                    created_at INTEGER NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_workflow_run_history_updated
                    ON workflow_run_history(updated_at DESC);
                 CREATE TABLE IF NOT EXISTS scheduled_tasks (
                    id TEXT PRIMARY KEY,
                    payload TEXT NOT NULL,
                    updated_at INTEGER NOT NULL
                 );
                 CREATE TABLE IF NOT EXISTS scheduled_task_runs (
                    id TEXT PRIMARY KEY,
                    task_id TEXT NOT NULL,
                    task_name TEXT NOT NULL,
                    status TEXT NOT NULL,
                    summary TEXT NOT NULL,
                    session_id TEXT,
                    started_at INTEGER NOT NULL,
                    finished_at INTEGER NOT NULL
                 );
                 CREATE INDEX IF NOT EXISTS idx_scheduled_task_runs_task
                    ON scheduled_task_runs(task_id, started_at DESC);
                 CREATE INDEX IF NOT EXISTS idx_scheduled_task_runs_started
                    ON scheduled_task_runs(started_at DESC);",
            )
            .map_err(|error| error.to_string())?;
        add_missing_columns(
            &connection,
            "session_notes",
            &[
                ("agent", "TEXT"),
                ("project", "TEXT"),
                ("prompt_activity_id", "TEXT"),
                ("prompt_excerpt", "TEXT"),
                ("tags", "TEXT NOT NULL DEFAULT '[]'"),
                ("source_activity_id", "TEXT"),
            ],
        )?;
        add_missing_columns(
            &connection,
            "mobile_devices",
            &[("relay_public_key", "TEXT")],
        )?;
        connection
            .execute_batch(
                "CREATE INDEX IF NOT EXISTS idx_session_notes_project
                    ON session_notes(project, pinned DESC, updated_at DESC);",
            )
            .map_err(|error| error.to_string())?;

        let store = Self { connection };
        store.reclassify_peer_messages()?;
        // Unit tests never read the user's own Claude folder.
        if let Some(root) = crate::integrations::claude_config_root().filter(|_| !cfg!(test)) {
            if let Err(error) = store.reclassify_subagent_messages(&root.join("projects")) {
                eprintln!("What subagents said stays among the agent's messages for now: {error}");
            }
        }
        Ok(store)
    }

    /// What other Claude sessions and subagents sent was once kept among the person's prompts; it becomes what it is, so
    /// the prompt index and the search stop listing it as something they wrote.
    fn reclassify_peer_messages(&self) -> Result<(), String> {
        let rows = self.activities_where(
            "(payload LIKE '%<cross-session-message%' OR payload LIKE '%<agent-message from=%') AND json_extract(payload, '$.kind') = 'prompt'",
        )?;
        for (row, thread_key, activity) in rows {
            let session_id = thread_key.split_once(':').map_or("", |(_, id)| id);
            let activity = crate::adapters::as_peer_message(session_id, activity);
            if activity.kind != "prompt" {
                self.replace_activity(row, &activity)?;
            }
        }
        Ok(())
    }

    /// What Claude's subagents said was once kept as if the main agent had said it. Their own transcripts, while Claude
    /// still has them, tell which messages were theirs. Done once per database.
    fn reclassify_subagent_messages(&self, projects: &Path) -> Result<(), String> {
        const DONE: i64 = 1;
        let version = self.connection.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0)).map_err(|error| error.to_string())?;
        if version >= DONE {
            return Ok(());
        }
        let mut said_by: HashMap<String, HashMap<String, (String, String)>> = HashMap::new();
        for (_, thread_key, _) in self.activities_where("thread_key LIKE 'claude_code:%' AND json_extract(payload, '$.kind') = 'subagent'")? {
            said_by.entry(thread_key.clone()).or_insert_with(|| {
                let session_id = thread_key.split_once(':').map_or("", |(_, id)| id);
                crate::integrations::claude_subagent_entries(projects, session_id)
            });
        }
        said_by.retain(|_, entries| !entries.is_empty());
        if !said_by.is_empty() {
            let rows = self.activities_where("thread_key LIKE 'claude_code:%' AND json_extract(payload, '$.kind') IN ('message', 'subagent', 'subagent_report')")?;
            for (row, thread_key, mut activity) in rows {
                let Some(entries) = said_by.get(&thread_key) else {
                    continue;
                };
                let session_id = thread_key.split_once(':').map_or("", |(_, id)| id);
                if activity.kind == "message" {
                    let entry = activity.id.split_once(":transcript:").and_then(|(_, entry)| entry.split(':').next());
                    let Some((agent_id, name)) = entry.and_then(|entry| entries.get(entry)) else {
                        continue;
                    };
                    crate::adapters::as_subagent_message(&mut activity, session_id, agent_id, name);
                } else {
                    let agent_id = activity.id.split_once(":subagent:").and_then(|(_, id)| id.split(':').next()).unwrap_or_default();
                    let Some((_, name)) = entries.values().find(|(id, name)| id == agent_id && !name.is_empty()) else {
                        continue;
                    };
                    activity.title = name.clone();
                }
                self.replace_activity(row, &activity)?;
            }
        }
        self.connection.execute_batch(&format!("PRAGMA user_version = {DONE}")).map_err(|error| error.to_string())
    }

    fn activities_where(&self, condition: &str) -> Result<Vec<(i64, String, SessionActivity)>, String> {
        let rows = self
            .connection
            .prepare(&format!("SELECT rowid, thread_key, payload FROM conversation_activities WHERE {condition}"))
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?)))?
                    .collect::<Result<Vec<_>, _>>()
            })
            .map_err(|error| error.to_string())?;
        Ok(rows
            .into_iter()
            .filter_map(|(row, thread_key, payload)| Some((row, thread_key, serde_json::from_str(&payload).ok()?)))
            .collect())
    }

    fn replace_activity(&self, row: i64, activity: &SessionActivity) -> Result<(), String> {
        let payload = serde_json::to_string(activity).map_err(|error| error.to_string())?;
        self.connection
            .execute("UPDATE OR REPLACE conversation_activities SET activity_id = ?1, payload = ?2 WHERE rowid = ?3", params![activity.id, payload, row])
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    pub fn load_sessions(&self) -> Result<Vec<AgentSession>, String> {
        let mut statement = self
            .connection
            .prepare("SELECT payload FROM managed_sessions ORDER BY updated_at DESC")
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        let mut sessions = Vec::new();
        for payload in rows {
            let payload = payload.map_err(|error| error.to_string())?;
            if let Ok(session) = serde_json::from_str::<AgentSession>(&payload) {
                sessions.push(session);
            }
        }
        Ok(sessions)
    }

    pub fn load_managed_model_settings(&self) -> Result<Vec<(AgentKind, String, SessionModelOverride)>, String> {
        let mut query = self.connection.prepare("SELECT agent, native_session_id, payload FROM managed_model_settings").map_err(|error| error.to_string())?;
        let rows = query.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, String>(2)?))).map_err(|error| error.to_string())?;
        Ok(rows.filter_map(Result::ok).filter_map(|(agent, id, payload)| {
            Some((serde_json::from_str(&agent).ok()?, id, serde_json::from_str(&payload).ok()?))
        }).collect())
    }

    pub fn save_managed_model_settings(&self, agent: &AgentKind, native_id: &str, settings: &SessionModelOverride) -> Result<(), String> {
        let agent = serde_json::to_string(agent).map_err(|error| error.to_string())?;
        let payload = serde_json::to_string(settings).map_err(|error| error.to_string())?;
        self.connection.execute("INSERT INTO managed_model_settings(agent, native_session_id, payload) VALUES (?1, ?2, ?3)
            ON CONFLICT(agent, native_session_id) DO UPDATE SET payload = excluded.payload", params![agent, native_id, payload]).map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn load_managed_permission_modes(&self) -> Result<Vec<(AgentKind, String, String)>, String> {
        let mut query = self
            .connection
            .prepare("SELECT agent, native_session_id, mode FROM managed_permission_modes")
            .map_err(|error| error.to_string())?;
        let rows = query
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|error| error.to_string())?;
        Ok(rows
            .filter_map(Result::ok)
            .filter_map(|(agent, id, mode)| {
                let mode = mode.trim().to_string();
                (!mode.is_empty()).then_some((serde_json::from_str(&agent).ok()?, id, mode))
            })
            .collect())
    }

    pub fn save_managed_permission_mode(
        &self,
        agent: &AgentKind,
        native_id: &str,
        mode: &str,
    ) -> Result<(), String> {
        let agent = serde_json::to_string(agent).map_err(|error| error.to_string())?;
        self.connection
            .execute(
                "INSERT INTO managed_permission_modes(agent, native_session_id, mode) VALUES (?1, ?2, ?3)
                 ON CONFLICT(agent, native_session_id) DO UPDATE SET mode = excluded.mode",
                params![agent, native_id, mode],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub(crate) fn load_codex_cli_display_links(
        &self,
    ) -> Result<Vec<crate::codex_cli_identity::DisplayLink>, String> {
        let mut query = self
            .connection
            .prepare("SELECT payload FROM codex_cli_display_links LIMIT 128")
            .map_err(|error| error.to_string())?;
        let rows = query
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        Ok(rows
            .filter_map(Result::ok)
            .filter_map(|payload| serde_json::from_str(&payload).ok())
            .collect())
    }

    pub(crate) fn save_codex_cli_display_link(
        &self,
        link: &crate::codex_cli_identity::DisplayLink,
    ) -> Result<(), String> {
        let payload = serde_json::to_string(link).map_err(|error| error.to_string())?;
        self.connection.execute(
            "INSERT INTO codex_cli_display_links(process_key, process_id, payload) VALUES (?1, ?2, ?3)
             ON CONFLICT(process_id) DO UPDATE SET process_key = excluded.process_key, payload = excluded.payload",
            params![link.key(), link.process.pid, payload],
        ).map_err(|error| error.to_string())?;
        Ok(())
    }

    pub(crate) fn delete_codex_cli_display_link(&self, key: &str) -> Result<(), String> {
        self.connection
            .execute(
                "DELETE FROM codex_cli_display_links WHERE process_key = ?1",
                [key],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn save_session(&self, session: &AgentSession) -> Result<(), String> {
        self.save_managed_session(session)?;
        let Some(thread_key) = Self::conversation_key(session) else {
            return Ok(());
        };
        let durable = session
            .activities
            .iter()
            .filter(|activity| Self::is_archivable_conversation_activity(activity))
            .collect::<Vec<_>>();
        if durable.is_empty() && session.results.is_empty() {
            return Ok(());
        }
        let synced = if durable.is_empty() {
            true
        } else {
            self.connection
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM conversation_event_sync WHERE thread_key = ?1)",
                    [&thread_key],
                    |row| row.get::<_, bool>(0),
                )
                .map_err(|error| error.to_string())?
        };
        // A thread is written in full the first time (so the events that already happened are kept too),
        // then only what is recent: the last few items, or anything newer than ten minutes before the newest stored one.
        let start = if durable.is_empty() {
            0
        } else if synced {
            let newest = self
                .connection
                .query_row(
                    "SELECT COALESCE(MAX(created_at), 0) FROM conversation_activities WHERE thread_key = ?1",
                    [&thread_key],
                    |row| row.get::<_, i64>(0),
                )
                .map_err(|error| error.to_string())?;
            let cutoff = newest.saturating_sub(EVENT_SYNC_SLACK_MS);
            durable
                .iter()
                .position(|activity| activity.created_at >= cutoff)
                .unwrap_or(durable.len())
                .min(durable.len().saturating_sub(6))
        } else {
            0
        };
        let transaction = self
            .connection
            .unchecked_transaction()
            .map_err(|error| error.to_string())?;
        for activity in &durable[start..] {
            let mut archived = (*activity).clone();
            for attachment in &mut archived.attachments {
                attachment.preview_data_url.clear();
            }
            if Self::is_event_summary(&archived) {
                Self::lighten_event(&mut archived);
            }
            let payload = serde_json::to_string(&archived).map_err(|error| error.to_string())?;
            transaction
                .execute(
                    "INSERT INTO conversation_activities(thread_key, activity_id, payload, created_at)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(thread_key, activity_id) DO UPDATE SET
                        payload = excluded.payload,
                        created_at = excluded.created_at",
                    params![thread_key, archived.id, payload, archived.created_at],
                )
                .map_err(|error| error.to_string())?;
        }
        if !durable.is_empty() && !synced {
            transaction
                .execute(
                    "INSERT OR IGNORE INTO conversation_event_sync(thread_key) VALUES (?1)",
                    [&thread_key],
                )
                .map_err(|error| error.to_string())?;
        }
        for result in &session.results {
            let payload = serde_json::to_string(result).map_err(|error| error.to_string())?;
            transaction
                .execute(
                    "INSERT INTO conversation_results(thread_key, result_id, payload, created_at)
                     VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT(thread_key, result_id) DO UPDATE SET
                        payload = excluded.payload,
                        created_at = excluded.created_at",
                    params![thread_key, result.id, payload, result.created_at],
                )
                .map_err(|error| error.to_string())?;
        }
        transaction.commit().map_err(|error| error.to_string())?;
        Ok(())
    }

    /// Forgets one archived item of a conversation, for a message that was written down and never sent.
    pub fn forget_conversation_activity(&self, thread_key: &str, activity_id: &str) -> Result<(), String> {
        self.connection
            .execute(
                "DELETE FROM conversation_activities WHERE thread_key = ?1 AND activity_id = ?2",
                params![thread_key, activity_id],
            )
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    fn save_managed_session(&self, session: &AgentSession) -> Result<(), String> {
        if session.control_origin != SessionControlOrigin::Lume
            || !matches!(session.agent, AgentKind::Codex | AgentKind::ClaudeCode | AgentKind::OpenCode | AgentKind::Antigravity | AgentKind::Gemini | AgentKind::Grok | AgentKind::DeepSeek | AgentKind::Omp)
            || matches!(session.source, crate::domain::SessionSource::Web | crate::domain::SessionSource::Vscode)
            || session
                .native_session_id
                .as_deref()
                .is_none_or(|id| id.trim().is_empty())
        {
            return Ok(());
        }
        let mut durable = session.clone();
        durable.source_app = None;
        durable.process_id = None;
        let interrupted = matches!(durable.status, SessionStatus::Running | SessionStatus::PermissionRequired);
        durable.status = SessionStatus::WaitingForInput;
        durable.status_label = if interrupted { "Task may have been interrupted by Lume restart" } else { "Ready in Lume" }.into();
        durable.pending_permission = None;
        durable.pending_question = None;
        durable.last_response = None;
        durable.results.clear();
        durable.activities.clear();
        durable.rate_limits.clear();
        durable.prompt_token_usage.clear();
        let payload = serde_json::to_string(&durable).map_err(|error| error.to_string())?;
        self.connection
            .execute(
                "INSERT INTO managed_sessions(session_id, payload, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(session_id) DO UPDATE SET
                    payload = excluded.payload,
                    updated_at = excluded.updated_at",
                params![durable.id, payload, durable.updated_at],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn delete_session(&self, session_id: &str) -> Result<(), String> {
        self.connection
            .execute(
                "DELETE FROM managed_sessions WHERE session_id = ?1",
                [session_id],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn save_queued_prompt(
        &self,
        session_id: &str,
        activity_id: &str,
        thread_id: &str,
        created_at: i64,
    ) -> Result<(), String> {
        self.connection
            .execute(
                "INSERT INTO queued_prompt_journal(activity_id, session_id, thread_id, created_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(activity_id) DO NOTHING",
                params![activity_id, session_id, thread_id, created_at],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn delete_queued_prompt(&self, activity_id: &str) -> Result<(), String> {
        self.connection
            .execute(
                "DELETE FROM queued_prompt_journal WHERE activity_id = ?1",
                [activity_id],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn delete_queued_prompts_for_thread(&self, thread_id: &str) -> Result<(), String> {
        self.connection
            .execute(
                "DELETE FROM queued_prompt_journal WHERE thread_id = ?1",
                [thread_id],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn take_queued_prompt_recoveries(&self) -> Result<Vec<QueuedPromptRecovery>, String> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT session_id, activity_id, thread_id
                 FROM queued_prompt_journal ORDER BY created_at ASC",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| {
                Ok(QueuedPromptRecovery {
                    session_id: row.get(0)?,
                    activity_id: row.get(1)?,
                    thread_id: row.get(2)?,
                })
            })
            .map_err(|error| error.to_string())?;
        let recoveries = rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        Ok(recoveries)
    }

    pub fn save_takeover_operation(
        &self,
        session: &AgentSession,
        phase: &str,
        updated_at: i64,
    ) -> Result<(), String> {
        let mut durable = session.clone();
        durable.pending_permission = None;
        durable.pending_question = None;
        durable.last_response = None;
        durable.results.clear();
        durable.activities.clear();
        durable.rate_limits.clear();
        durable.prompt_token_usage.clear();
        let payload = serde_json::to_string(&durable).map_err(|error| error.to_string())?;
        self.connection
            .execute(
                "INSERT INTO takeover_operations(session_id, payload, phase, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(session_id) DO UPDATE SET
                    payload = excluded.payload,
                    phase = excluded.phase,
                    updated_at = excluded.updated_at",
                params![session.id, payload, phase, updated_at],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn delete_takeover_operation(&self, session_id: &str) -> Result<(), String> {
        self.connection
            .execute(
                "DELETE FROM takeover_operations WHERE session_id = ?1",
                [session_id],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn take_takeover_recoveries(&self) -> Result<Vec<TakeoverRecovery>, String> {
        let mut statement = self
            .connection
            .prepare("SELECT payload, phase FROM takeover_operations ORDER BY updated_at ASC")
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|error| error.to_string())?;
        let mut recoveries = Vec::new();
        for row in rows {
            let (payload, phase) = row.map_err(|error| error.to_string())?;
            if let Ok(session) = serde_json::from_str::<AgentSession>(&payload) {
                recoveries.push(TakeoverRecovery { session, phase });
            }
        }
        Ok(recoveries)
    }

    pub fn conversation_key_for_native_id(agent: &AgentKind, native_id: &str) -> Option<String> {
        // The omp session file is authoritative. Its transcript stays in memory in Lume,
        // including externally monitored and Lume-controlled sessions.
        if *agent == AgentKind::Omp {
            return None;
        }
        let native_id = native_id.trim();
        if native_id.is_empty() {
            return None;
        }
        let agent = serde_json::to_string(agent).ok()?;
        Some(format!("{}:{native_id}", agent.trim_matches('"')))
    }

    pub fn conversation_key(session: &AgentSession) -> Option<String> {
        let native_id = session.native_session_id.as_deref()?;
        Self::conversation_key_for_native_id(&session.agent, native_id)
    }

    /// Operational events (commands, edits, skills, git, subagents): only the fact that they happened is archived.
    pub fn is_event_summary(activity: &SessionActivity) -> bool {
        matches!(
            activity.kind.as_str(),
            "command" | "file" | "subagent" | "plugin"
        ) || (activity.kind == "tool"
            && !["create_goal", "get_goal", "update_goal", "todo_write"]
                .iter()
                .any(|tool| activity.title.contains(tool)))
    }

    /// Keeps what names the event (its title and the first line of its detail, which tell a command from a
    /// skill or a git operation) and drops what it produced: diffs, command output, file contents.
    fn lighten_event(activity: &mut SessionActivity) {
        // An MCP call is one line of JSON that the chat reads back, so it is shortened by part, never cut through.
        let mcp = activity
            .title
            .starts_with("mcp__")
            .then(|| activity.detail.as_deref().and_then(Self::lighten_mcp_detail))
            .flatten();
        activity.detail = mcp.or_else(|| {
            activity
                .detail
                .as_deref()
                .and_then(|detail| detail.lines().map(str::trim).find(|line| !line.is_empty()))
                .map(|line| line.chars().take(EVENT_DETAIL_CHARS).collect())
        });
        activity.files.truncate(EVENT_FILES);
        activity.attachments.clear();
        // A history entry is never "running": the live copy shows the real state while the event lasts.
        if activity.status == "running" {
            activity.status = "completed".into();
        }
    }

    /// What an MCP call keeps in the archive: its arguments and the answer's facts (a ticket's new status, the key of
    /// a created one), each as small JSON, or as cut text when it is too big to keep whole.
    fn lighten_mcp_detail(detail: &str) -> Option<String> {
        use serde_json::Value;
        const WHOLE: usize = 700;
        const CUT: usize = 300;
        fn shrink(value: Value) -> Value {
            let text = value.to_string();
            if text.chars().count() <= WHOLE {
                value
            } else {
                Value::String(text.chars().take(CUT).collect())
            }
        }
        let value: Value = serde_json::from_str(detail).ok()?;
        let object = value.as_object()?;
        let mut kept = serde_json::Map::new();
        if let Some(input) = object.get("input") {
            let fits = input.to_string().chars().count() <= WHOLE;
            kept.insert(
                "input".into(),
                match input {
                    // A big argument list keeps its short values, which name what the call was about.
                    Value::Object(map) if !fits => Value::Object(
                        map.iter()
                            .filter(|(_, value)| matches!(value, Value::String(_) | Value::Number(_) | Value::Bool(_)))
                            .map(|(key, value)| match value {
                                Value::String(text) => (key.clone(), Value::String(text.chars().take(80).collect())),
                                other => (key.clone(), other.clone()),
                            })
                            .collect(),
                    ),
                    other => shrink(other.clone()),
                },
            );
        }
        if let Some(result) = object.get("result") {
            // A list of tickets stays a list; anything else keeps its facts or becomes cut text.
            let answer = crate::adapters::mcp_list_digest(result, 40, 90).unwrap_or_else(|| crate::adapters::mcp_answer_value(result));
            let is_digest = (answer.get("issues").is_some() && answer.get("total").is_some())
                || (answer.get("items").is_some() && answer.get("total_count").is_some());
            kept.insert("result".into(), if is_digest { answer } else { shrink(answer) });
        }
        if let Some(error) = object.get("error").and_then(Value::as_str) {
            kept.insert("error".into(), Value::String(error.chars().take(CUT).collect()));
        }
        Some(Value::Object(kept).to_string())
    }

    pub fn is_archivable_conversation_activity(activity: &SessionActivity) -> bool {
        Self::is_event_summary(activity)
            || activity.kind == "prompt"
            // A message still waiting in the queue lives in the running queue, not in the history: when it
            // goes it becomes a prompt under another id, and a copy kept from before would come back as queued.
            || (activity.kind == "queued_prompt" && activity.status != "waiting")
            || (activity.kind == "message" && activity.status != "running")
            || matches!(activity.kind.as_str(), "plan" | "plan_document" | "warning" | "compact" | "connection" | "model_change" | crate::adapters::PEER_MESSAGE_KIND | crate::adapters::SUBAGENT_MESSAGE_KIND | crate::adapters::SUBAGENT_REPORT_KIND | crate::adapters::MONITOR_EVENT_KIND)
            || (activity.kind == "tool"
                && ["create_goal", "get_goal", "update_goal", "todo_write"]
                    .iter()
                    .any(|tool| activity.title.contains(tool)))
    }

    pub fn has_conversation_history(
        &self,
        agent: &AgentKind,
        native_id: &str,
    ) -> Result<bool, String> {
        let Some(thread_key) = Self::conversation_key_for_native_id(agent, native_id) else {
            return Ok(false);
        };
        self.connection
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM conversation_activities WHERE thread_key = ?1)",
                [thread_key],
                |row| row.get::<_, bool>(0),
            )
            .map_err(|error| error.to_string())
    }

    pub fn conversation_activity_ids_with_prefix(
        &self,
        agent: &AgentKind,
        native_id: &str,
        prefix: &str,
    ) -> Result<Vec<String>, String> {
        let Some(thread_key) = Self::conversation_key_for_native_id(agent, native_id) else {
            return Ok(Vec::new());
        };
        let pattern = format!("{prefix}-%");
        let mut statement = self
            .connection
            .prepare(
                "SELECT activity_id FROM conversation_activities
                 WHERE thread_key = ?1 AND activity_id LIKE ?2",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params![thread_key, pattern], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        let mut ids = Vec::new();
        for id in rows {
            ids.push(id.map_err(|error| error.to_string())?);
        }
        Ok(ids)
    }

    pub fn conversation_activities(
        &self,
        session: &AgentSession,
    ) -> Result<Vec<SessionActivity>, String> {
        let Some(thread_key) = Self::conversation_key(session) else {
            return Ok(Vec::new());
        };
        let mut statement = self
            .connection
            .prepare(
                "SELECT payload FROM conversation_activities
                 WHERE thread_key = ?1 ORDER BY created_at ASC, activity_id ASC",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([thread_key], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        let mut activities = Vec::new();
        for payload in rows {
            let payload = payload.map_err(|error| error.to_string())?;
            if let Ok(activity) = serde_json::from_str(&payload) {
                if Self::is_archivable_conversation_activity(&activity) {
                    activities.push(activity);
                }
            }
        }
        Ok(activities)
    }

    pub fn recent_conversation_activities(
        &self,
        session: &AgentSession,
        limit: usize,
    ) -> Result<Vec<SessionActivity>, String> {
        let Some(thread_key) = Self::conversation_key(session) else {
            return Ok(Vec::new());
        };
        let mut statement = self
            .connection
            .prepare(
                "SELECT payload FROM (
                    SELECT payload, created_at, activity_id
                    FROM conversation_activities
                    WHERE thread_key = ?1
                    ORDER BY created_at DESC, activity_id DESC
                    LIMIT ?2
                 ) ORDER BY created_at ASC, activity_id ASC",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params![thread_key, limit.max(1) as i64], |row| {
                row.get::<_, String>(0)
            })
            .map_err(|error| error.to_string())?;
        let mut activities = Vec::new();
        for payload in rows {
            let payload = payload.map_err(|error| error.to_string())?;
            if let Ok(activity) = serde_json::from_str(&payload) {
                if Self::is_archivable_conversation_activity(&activity) {
                    activities.push(activity);
                }
            }
        }
        Ok(activities)
    }

    pub fn conversation_results(
        &self,
        session: &AgentSession,
    ) -> Result<Vec<SessionResult>, String> {
        let Some(thread_key) = Self::conversation_key(session) else {
            return Ok(Vec::new());
        };
        let mut statement = self
            .connection
            .prepare(
                "SELECT payload FROM conversation_results
                 WHERE thread_key = ?1 ORDER BY created_at ASC, result_id ASC",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([thread_key], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        let mut results = Vec::new();
        for payload in rows {
            let payload = payload.map_err(|error| error.to_string())?;
            if let Ok(result) = serde_json::from_str::<SessionResult>(&payload) {
                results.push(result);
            }
        }
        Ok(results)
    }

    pub fn recent_conversation_results(
        &self,
        session: &AgentSession,
        limit: usize,
    ) -> Result<Vec<SessionResult>, String> {
        let Some(thread_key) = Self::conversation_key(session) else {
            return Ok(Vec::new());
        };
        let mut statement = self
            .connection
            .prepare(
                "SELECT payload FROM (
                    SELECT payload, created_at, result_id
                    FROM conversation_results
                    WHERE thread_key = ?1
                    ORDER BY created_at DESC, result_id DESC
                    LIMIT ?2
                 ) ORDER BY created_at ASC, result_id ASC",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params![thread_key, limit.max(1) as i64], |row| {
                row.get::<_, String>(0)
            })
            .map_err(|error| error.to_string())?;
        let mut results = Vec::new();
        for payload in rows {
            let payload = payload.map_err(|error| error.to_string())?;
            if let Ok(result) = serde_json::from_str::<SessionResult>(&payload) {
                results.push(result);
            }
        }
        Ok(results)
    }

    pub fn conversation_activities_before(
        &self,
        session: &AgentSession,
        before_created_at: i64,
        before_activity_id: &str,
        limit: usize,
    ) -> Result<(Vec<SessionActivity>, bool), String> {
        let Some(thread_key) = Self::conversation_key(session) else {
            return Ok((Vec::new(), false));
        };
        let limit = limit.clamp(1, 60);
        let mut statement = self
            .connection
            .prepare(
                "SELECT payload FROM conversation_activities
                 WHERE thread_key = ?1
                   AND (created_at < ?2 OR (created_at = ?2 AND activity_id < ?3))
                 ORDER BY created_at DESC, activity_id DESC LIMIT ?4",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(
                params![
                    thread_key,
                    before_created_at,
                    before_activity_id,
                    (limit + 1) as i64
                ],
                |row| row.get::<_, String>(0),
            )
            .map_err(|error| error.to_string())?;
        let mut activities = Vec::new();
        for payload in rows {
            let payload = payload.map_err(|error| error.to_string())?;
            if let Ok(activity) = serde_json::from_str::<SessionActivity>(&payload) {
                if Self::is_archivable_conversation_activity(&activity) {
                    activities.push(activity);
                }
            }
        }
        let has_more = activities.len() > limit;
        activities.truncate(limit);
        activities.reverse();
        Ok((activities, has_more))
    }

    pub fn conversation_prompts_before(
        &self,
        session: &AgentSession,
        before: Option<(i64, &str)>,
        query: Option<&str>,
        limit: usize,
    ) -> Result<(Vec<ConversationPromptIndexEntry>, bool), String> {
        let Some(thread_key) = Self::conversation_key(session) else {
            return Ok((Vec::new(), false));
        };
        let limit = limit.clamp(1, 40);
        let query = query.map(str::trim).filter(|query| !query.is_empty());
        let mut statement = self
            .connection
            .prepare(
                "SELECT activity_id, created_at,
                        substr(coalesce(json_extract(payload, '$.detail'), ''), 1, 220)
                 FROM conversation_activities
                 WHERE thread_key = ?1 AND json_extract(payload, '$.kind') = 'prompt'
                   AND (?2 IS NULL OR created_at < ?2 OR (created_at = ?2 AND activity_id < ?3))
                   AND (?4 IS NULL OR instr(lower(coalesce(json_extract(payload, '$.detail'), '')), lower(?4)) > 0)
                 ORDER BY created_at DESC, activity_id DESC LIMIT ?5",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(
                params![
                    thread_key,
                    before.map(|value| value.0),
                    before.map(|value| value.1),
                    query,
                    (limit + 1) as i64
                ],
                |row| {
                    Ok(ConversationPromptIndexEntry {
                        id: row.get(0)?,
                        created_at: row.get(1)?,
                        detail: row.get(2)?,
                    })
                },
            )
            .map_err(|error| error.to_string())?;
        let mut prompts = rows
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        let has_more = prompts.len() > limit;
        prompts.truncate(limit);
        Ok((prompts, has_more))
    }

    pub fn save_session_plan(
        &self,
        native_session_id: &str,
        content: &str,
        source_activity_id: Option<&str>,
        updated_at: i64,
    ) -> Result<(), String> {
        self.connection
            .execute(
                "INSERT INTO session_plans
                 (native_session_id, content, source_activity_id, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(native_session_id) DO UPDATE SET
                    content = excluded.content,
                    source_activity_id = excluded.source_activity_id,
                    updated_at = excluded.updated_at
                 WHERE excluded.updated_at > session_plans.updated_at
                    OR excluded.content != session_plans.content
                    OR excluded.source_activity_id IS NOT session_plans.source_activity_id",
                params![native_session_id, content, source_activity_id, updated_at],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn session_plan(
        &self,
        native_session_id: &str,
    ) -> Result<Option<(String, Option<String>, i64)>, String> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT content, source_activity_id, updated_at
                 FROM session_plans
                 WHERE native_session_id = ?1",
            )
            .map_err(|error| error.to_string())?;
        let mut rows = statement
            .query(params![native_session_id])
            .map_err(|error| error.to_string())?;
        let Some(row) = rows.next().map_err(|error| error.to_string())? else {
            return Ok(None);
        };
        Ok(Some((
            row.get(0).map_err(|error| error.to_string())?,
            row.get(1).map_err(|error| error.to_string())?,
            row.get(2).map_err(|error| error.to_string())?,
        )))
    }

    pub fn save_session_note(&self, note: &SessionNote) -> Result<(), String> {
        let tags = serde_json::to_string(&note.tags).map_err(|error| error.to_string())?;
        self.connection
            .execute(
                &format!(
                    "INSERT INTO session_notes ({NOTE_COLUMNS})
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
                 ON CONFLICT(id) DO UPDATE SET
                    title = excluded.title,
                    body = excluded.body,
                    kind = excluded.kind,
                    pinned = excluded.pinned,
                    updated_at = excluded.updated_at,
                    agent = excluded.agent,
                    project = excluded.project,
                    prompt_activity_id = excluded.prompt_activity_id,
                    prompt_excerpt = excluded.prompt_excerpt,
                    tags = excluded.tags,
                    source_activity_id = excluded.source_activity_id"
                ),
                params![
                    note.id,
                    note.native_session_id,
                    note.title,
                    note.body,
                    note.kind,
                    note.pinned,
                    note.created_at,
                    note.updated_at,
                    note.agent,
                    note.project,
                    note.prompt_activity_id,
                    note.prompt_excerpt,
                    tags,
                    note.source_activity_id,
                ],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn save_session_note_if_absent(&self, note: &SessionNote) -> Result<(), String> {
        let tags = serde_json::to_string(&note.tags).map_err(|error| error.to_string())?;
        self.connection
            .execute(
                &format!(
                    "INSERT OR IGNORE INTO session_notes ({NOTE_COLUMNS})
                 SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14
                 WHERE NOT EXISTS (
                    SELECT 1 FROM dismissed_session_notes WHERE id = ?1
                 )"
                ),
                params![
                    note.id,
                    note.native_session_id,
                    note.title,
                    note.body,
                    note.kind,
                    note.pinned,
                    note.created_at,
                    note.updated_at,
                    note.agent,
                    note.project,
                    note.prompt_activity_id,
                    note.prompt_excerpt,
                    tags,
                    note.source_activity_id,
                ],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn session_notes(&self, native_session_id: &str) -> Result<Vec<SessionNote>, String> {
        self.query_notes(
            &format!(
                "SELECT {NOTE_COLUMNS} FROM session_notes WHERE native_session_id = ?1
                 ORDER BY pinned DESC, updated_at DESC"
            ),
            [native_session_id],
        )
    }

    pub fn session_note(&self, id: &str) -> Result<Option<SessionNote>, String> {
        Ok(self
            .query_notes(&format!("SELECT {NOTE_COLUMNS} FROM session_notes WHERE id = ?1"), [id])?
            .pop())
    }

    /// Every note, newest first, narrowed to a project, a kind and a search over title, body and tags.
    pub fn list_notes(
        &self,
        project: Option<&str>,
        query: Option<&str>,
        kind: Option<&str>,
    ) -> Result<Vec<SessionNote>, String> {
        let pattern = query
            .map(str::trim)
            .filter(|query| !query.is_empty())
            .map(|query| format!("%{}%", query.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")));
        self.query_notes(
            &format!(
                "SELECT {NOTE_COLUMNS} FROM session_notes
                 WHERE (?1 IS NULL OR project = ?1)
                   AND (?2 IS NULL OR kind = ?2)
                   AND (?3 IS NULL OR title LIKE ?3 ESCAPE '\\' OR body LIKE ?3 ESCAPE '\\' OR tags LIKE ?3 ESCAPE '\\')
                 ORDER BY pinned DESC, updated_at DESC
                 LIMIT 1000"
            ),
            params![
                project.filter(|project| !project.is_empty()),
                kind.filter(|kind| !kind.is_empty()),
                pattern
            ],
        )
    }

    fn query_notes<P: rusqlite::Params>(&self, sql: &str, parameters: P) -> Result<Vec<SessionNote>, String> {
        let mut statement = self
            .connection
            .prepare(sql)
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(parameters, |row| {
                let tags: Option<String> = row.get(12)?;
                Ok(SessionNote {
                    id: row.get(0)?,
                    native_session_id: row.get(1)?,
                    title: row.get(2)?,
                    body: row.get(3)?,
                    kind: row.get(4)?,
                    pinned: row.get(5)?,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                    agent: row.get(8)?,
                    project: row.get(9)?,
                    prompt_activity_id: row.get(10)?,
                    prompt_excerpt: row.get(11)?,
                    tags: tags
                        .and_then(|tags| serde_json::from_str(&tags).ok())
                        .unwrap_or_default(),
                    source_activity_id: row.get(13)?,
                    revision: None,
                })
            })
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())
    }

    pub fn delete_session_note(&self, id: &str) -> Result<(), String> {
        let transaction = self
            .connection
            .unchecked_transaction()
            .map_err(|error| error.to_string())?;
        transaction
            .execute(
                "INSERT OR REPLACE INTO dismissed_session_notes (id, dismissed_at)
                 VALUES (?1, strftime('%s', 'now') * 1000)",
                [id],
            )
            .map_err(|error| error.to_string())?;
        transaction
            .execute("DELETE FROM session_notes WHERE id = ?1", [id])
            .map_err(|error| error.to_string())?;
        transaction.commit().map_err(|error| error.to_string())
    }

    pub fn add_history(&self, entry: &HistoryEntry) -> Result<(), String> {
        self.connection
            .execute(
                "INSERT OR REPLACE INTO history
                 (id, session_id, agent_label, project, event, summary, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    entry.id,
                    entry.session_id,
                    entry.agent_label,
                    entry.project,
                    entry.event,
                    entry.summary,
                    entry.created_at
                ],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn history(&self, limit: usize) -> Result<Vec<HistoryEntry>, String> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, session_id, agent_label, project, event, summary, created_at
                 FROM history ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([limit as i64], |row| {
                Ok(HistoryEntry {
                    id: row.get(0)?,
                    session_id: row.get(1)?,
                    agent_label: row.get(2)?,
                    project: row.get(3)?,
                    event: row.get(4)?,
                    summary: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })
            .map_err(|error| error.to_string())?;
        rows.map(|row| row.map_err(|error| error.to_string()))
            .collect()
    }

    pub fn save_result_note(&self, note: &ResultNote) -> Result<(), String> {
        let files = serde_json::to_string(&note.files).map_err(|error| error.to_string())?;
        let tests = serde_json::to_string(&note.tests).map_err(|error| error.to_string())?;
        self.connection
            .execute(
                "INSERT OR REPLACE INTO result_notes
                 (id, title, body, agent_label, project, files, tests, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    note.id,
                    note.title,
                    note.body,
                    note.agent_label,
                    note.project,
                    files,
                    tests,
                    note.created_at
                ],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn result_notes(&self, limit: usize) -> Result<Vec<ResultNote>, String> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, title, body, agent_label, project, files, tests, created_at
                 FROM result_notes ORDER BY created_at DESC LIMIT ?1",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([limit as i64], |row| {
                let files: String = row.get(5)?;
                let tests: String = row.get(6)?;
                Ok(ResultNote {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    body: row.get(2)?,
                    agent_label: row.get(3)?,
                    project: row.get(4)?,
                    files: serde_json::from_str(&files).unwrap_or_default(),
                    tests: serde_json::from_str(&tests).unwrap_or_default(),
                    created_at: row.get(7)?,
                })
            })
            .map_err(|error| error.to_string())?;
        rows.map(|row| row.map_err(|error| error.to_string()))
            .collect()
    }

    pub fn delete_result_note(&self, id: &str) -> Result<(), String> {
        self.connection
            .execute("DELETE FROM result_notes WHERE id = ?1", [id])
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn review_notes(&self, native_session_id: &str) -> Result<Vec<ReviewNote>, String> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, native_session_id, result_id, body, created_at, updated_at
                 FROM review_notes
                 WHERE native_session_id = ?1
                 ORDER BY updated_at DESC",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([native_session_id], |row| {
                Ok(ReviewNote {
                    id: row.get(0)?,
                    native_session_id: row.get(1)?,
                    result_id: row.get(2)?,
                    body: row.get(3)?,
                    created_at: row.get(4)?,
                    updated_at: row.get(5)?,
                })
            })
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())
    }

    pub fn save_review_note(&self, note: &ReviewNote) -> Result<(), String> {
        self.connection
            .execute(
                "INSERT INTO review_notes
                 (id, native_session_id, result_id, body, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(native_session_id, result_id) DO UPDATE SET
                    body = excluded.body,
                    updated_at = excluded.updated_at",
                params![
                    note.id,
                    note.native_session_id,
                    note.result_id,
                    note.body,
                    note.created_at,
                    note.updated_at,
                ],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn delete_review_note(
        &self,
        native_session_id: &str,
        result_id: &str,
    ) -> Result<(), String> {
        self.connection
            .execute(
                "DELETE FROM review_notes WHERE native_session_id = ?1 AND result_id = ?2",
                params![native_session_id, result_id],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn review_decisions(&self, native_session_id: &str) -> Result<Vec<ReviewDecision>, String> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, native_session_id, result_id, decision, note, created_at, updated_at
                 FROM review_decisions
                 WHERE native_session_id = ?1
                 ORDER BY updated_at DESC",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([native_session_id], |row| {
                let decision: String = row.get(3)?;
                let decision = match decision.as_str() {
                    "approved" => ReviewDecisionKind::Approved,
                    _ => ReviewDecisionKind::ChangesRequested,
                };
                Ok(ReviewDecision {
                    id: row.get(0)?,
                    native_session_id: row.get(1)?,
                    result_id: row.get(2)?,
                    decision,
                    note: row.get(4)?,
                    created_at: row.get(5)?,
                    updated_at: row.get(6)?,
                })
            })
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())
    }

    pub fn save_review_decision(&self, decision: &ReviewDecision) -> Result<(), String> {
        let decision_value = match &decision.decision {
            ReviewDecisionKind::Approved => "approved",
            ReviewDecisionKind::ChangesRequested => "changes_requested",
        };
        self.connection
            .execute(
                "INSERT INTO review_decisions
                 (id, native_session_id, result_id, decision, note, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(native_session_id, result_id) DO UPDATE SET
                    decision = excluded.decision,
                    note = excluded.note,
                    updated_at = excluded.updated_at",
                params![
                    decision.id,
                    decision.native_session_id,
                    decision.result_id,
                    decision_value,
                    decision.note,
                    decision.created_at,
                    decision.updated_at,
                ],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn save_workflow_run(
        &self,
        workflow_id: &str,
        payload: &str,
        updated_at: i64,
    ) -> Result<(), String> {
        self.connection
            .execute(
                "INSERT INTO workflow_runs (workflow_id, payload, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(workflow_id) DO UPDATE SET
                    payload = excluded.payload,
                    updated_at = excluded.updated_at",
                params![workflow_id, payload, updated_at],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn workflow_runs(&self) -> Result<Vec<String>, String> {
        let mut statement = self
            .connection
            .prepare("SELECT payload FROM workflow_runs ORDER BY updated_at DESC")
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        rows.map(|row| row.map_err(|error| error.to_string()))
            .collect()
    }

    pub fn save_workflow_history(&self, record: &WorkflowHistoryRecord) -> Result<(), String> {
        let payload = serde_json::to_string(record).map_err(|error| error.to_string())?;
        self.connection
            .execute(
                "INSERT INTO workflow_run_history
                 (run_id, workflow_id, payload, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(run_id) DO UPDATE SET
                    payload = excluded.payload,
                    updated_at = excluded.updated_at",
                params![
                    record.run.id,
                    record.run.workflow_id,
                    payload,
                    record.run.created_at,
                    record.run.updated_at,
                ],
            )
            .map_err(|error| error.to_string())?;
        self.connection
            .execute(
                "DELETE FROM workflow_run_history
                 WHERE run_id NOT IN (
                    SELECT run_id FROM workflow_run_history
                    ORDER BY updated_at DESC LIMIT 200
                 )",
                [],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn workflow_history(&self, limit: usize) -> Result<Vec<WorkflowHistoryRecord>, String> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT payload FROM workflow_run_history
                 ORDER BY updated_at DESC LIMIT ?1",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([limit.clamp(1, 200) as i64], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        rows.map(|row| {
            let payload = row.map_err(|error| error.to_string())?;
            serde_json::from_str(&payload).map_err(|error| error.to_string())
        })
        .collect()
    }

    pub fn save_mobile_device(
        &self,
        device: &PairedDevice,
        token_hash: &str,
    ) -> Result<(), String> {
        let scopes = serde_json::to_string(&device.scopes).map_err(|error| error.to_string())?;
        self.connection
            .execute(
                "INSERT INTO mobile_devices
                 (id, name, token_hash, created_at, last_seen_at, scopes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    device.id,
                    device.name,
                    token_hash,
                    device.created_at,
                    device.last_seen_at,
                    scopes,
                ],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn mobile_devices(&self) -> Result<Vec<PairedDevice>, String> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, name, created_at, last_seen_at, scopes
                 FROM mobile_devices ORDER BY created_at DESC",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| {
                let scopes: String = row.get(4)?;
                Ok(PairedDevice {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    created_at: row.get(2)?,
                    last_seen_at: row.get(3)?,
                    scopes: serde_json::from_str::<Vec<MobileScope>>(&scopes)
                        .unwrap_or_else(|_| vec![MobileScope::Monitor]),
                })
            })
            .map_err(|error| error.to_string())?;
        rows.map(|row| row.map_err(|error| error.to_string()))
            .collect()
    }

    pub fn mobile_device_for_token_hash(
        &self,
        token_hash: &str,
        seen_at: i64,
    ) -> Result<Option<PairedDevice>, String> {
        let result = self.connection.query_row(
            "SELECT id, name, created_at, last_seen_at, scopes
             FROM mobile_devices WHERE token_hash = ?1",
            [token_hash],
            |row| {
                let scopes: String = row.get(4)?;
                Ok(PairedDevice {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    created_at: row.get(2)?,
                    last_seen_at: row.get(3)?,
                    scopes: serde_json::from_str::<Vec<MobileScope>>(&scopes)
                        .unwrap_or_else(|_| vec![MobileScope::Monitor]),
                })
            },
        );
        match result {
            Ok(mut device) => {
                self.connection
                    .execute(
                        "UPDATE mobile_devices SET last_seen_at = ?1 WHERE id = ?2",
                        params![seen_at, device.id],
                    )
                    .map_err(|error| error.to_string())?;
                device.last_seen_at = Some(seen_at);
                Ok(Some(device))
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn mobile_device_with_token_hash(
        &self,
        id: &str,
        seen_at: i64,
    ) -> Result<Option<(PairedDevice, String)>, String> {
        let result = self.connection.query_row(
            "SELECT id, name, token_hash, created_at, last_seen_at, scopes
             FROM mobile_devices WHERE id = ?1",
            [id],
            |row| {
                let scopes: String = row.get(5)?;
                Ok((
                    PairedDevice {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        created_at: row.get(3)?,
                        last_seen_at: row.get(4)?,
                        scopes: serde_json::from_str::<Vec<MobileScope>>(&scopes)
                            .unwrap_or_else(|_| vec![MobileScope::Monitor]),
                    },
                    row.get(2)?,
                ))
            },
        );
        match result {
            Ok((mut device, token_hash)) => {
                self.connection
                    .execute(
                        "UPDATE mobile_devices SET last_seen_at = ?1 WHERE id = ?2",
                        params![seen_at, device.id],
                    )
                    .map_err(|error| error.to_string())?;
                device.last_seen_at = Some(seen_at);
                Ok(Some((device, token_hash)))
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn revoke_mobile_device(&self, id: &str) -> Result<bool, String> {
        self.connection
            .execute("DELETE FROM mobile_devices WHERE id = ?1", [id])
            .map(|changed| changed > 0)
            .map_err(|error| error.to_string())
    }

    pub fn set_mobile_device_scopes(
        &self,
        id: &str,
        scopes: &[MobileScope],
    ) -> Result<bool, String> {
        let scopes = serde_json::to_string(scopes).map_err(|error| error.to_string())?;
        self.connection
            .execute(
                "UPDATE mobile_devices SET scopes = ?1 WHERE id = ?2",
                params![scopes, id],
            )
            .map(|changed| changed > 0)
            .map_err(|error| error.to_string())
    }

    pub fn set_mobile_device_relay_key(
        &self,
        id: &str,
        relay_public_key: &str,
    ) -> Result<bool, String> {
        self.connection
            .execute(
                "UPDATE mobile_devices SET relay_public_key = ?1 WHERE id = ?2",
                params![relay_public_key, id],
            )
            .map(|changed| changed > 0)
            .map_err(|error| error.to_string())
    }

    pub fn mobile_device_relay_key(&self, id: &str) -> Result<Option<String>, String> {
        let result = self.connection.query_row(
            "SELECT relay_public_key FROM mobile_devices WHERE id = ?1",
            [id],
            |row| row.get::<_, Option<String>>(0),
        );
        match result {
            Ok(key) => Ok(key.filter(|value| !value.trim().is_empty())),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn mobile_device_relay_keys(&self) -> Result<Vec<(String, String)>, String> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT id, relay_public_key FROM mobile_devices
                 WHERE relay_public_key IS NOT NULL AND TRIM(relay_public_key) != ''",
            )
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .map_err(|error| error.to_string())?;
        rows.map(|row| row.map_err(|error| error.to_string()))
            .collect()
    }

    pub fn load_preferences(&self) -> Result<Preferences, String> {
        let result =
            self.connection
                .query_row("SELECT payload FROM preferences WHERE id = 1", [], |row| {
                    row.get::<_, String>(0)
                });
        match result {
            Ok(payload) => {
                let mut preferences = serde_json::from_str::<Preferences>(&payload)
                    .map_err(|error| error.to_string())?;
                for profile in preferences.project_profiles.values_mut() {
                    for agent in &mut profile.preferred_agents {
                        if agent == "claude" {
                            *agent = "claude_code".into();
                        }
                    }
                }
                let legacy_claude_aliases = preferences
                    .session_aliases
                    .iter()
                    .filter_map(|(key, value)| {
                        key.strip_prefix("claude:")
                            .map(|native_id| (format!("claude_code:{native_id}"), value.clone()))
                    })
                    .collect::<Vec<_>>();
                for (key, value) in legacy_claude_aliases {
                    preferences.session_aliases.entry(key).or_insert(value);
                }
                for layout in &mut preferences.whiteboard_layouts {
                    for terminal in &mut layout.terminals {
                        if terminal.agent == crate::domain::AgentKind::Claude
                            && terminal.source != crate::domain::SessionSource::Web
                        {
                            terminal.agent = crate::domain::AgentKind::ClaudeCode;
                            terminal.agent_label = "Claude Code".into();
                        }
                    }
                }
                Ok(preferences)
            }
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(Preferences::first_run()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn save_preferences(&self, preferences: &Preferences) -> Result<(), String> {
        let payload = serde_json::to_string(preferences).map_err(|error| error.to_string())?;
        self.connection
            .execute(
                "INSERT INTO preferences(id, payload) VALUES (1, ?1)
                 ON CONFLICT(id) DO UPDATE SET payload = excluded.payload",
                [payload],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn purge_history(&self, older_than: i64) -> Result<(), String> {
        let transaction = self
            .connection
            .unchecked_transaction()
            .map_err(|error| error.to_string())?;
        transaction
            .execute("DELETE FROM history WHERE created_at < ?1", [older_than])
            .map_err(|error| error.to_string())?;
        transaction
            .execute(
                "DELETE FROM conversation_activities WHERE created_at < ?1",
                [older_than],
            )
            .map_err(|error| error.to_string())?;
        transaction
            .execute(
                "DELETE FROM conversation_results WHERE created_at < ?1",
                [older_than],
            )
            .map_err(|error| error.to_string())?;
        transaction.commit().map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn scrub_deleted_content(&self) -> Result<(), String> {
        self.connection
            .execute_batch(
                "PRAGMA wal_checkpoint(TRUNCATE); VACUUM; PRAGMA wal_checkpoint(TRUNCATE);",
            )
            .map_err(|error| error.to_string())
    }

    /// Searches archived prompts and assistant responses across persisted conversations.
    pub fn search_messages(&self, query: &str, limit: usize) -> Result<Vec<GlobalMessageHit>, String> {
        let query = query.trim();
        if query.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let capped = limit.min(80);
        let pattern = format!(
            "%{}%",
            query
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let mut hits: Vec<GlobalMessageHit> = Vec::new();
        let query_lower = query.to_lowercase();

        // Search persisted conversation results (final responses).
        {
            let mut stmt = self
                .connection
                .prepare(
                    "SELECT thread_key, result_id, payload, created_at
                     FROM conversation_results
                     WHERE payload LIKE ?1 ESCAPE '\\'
                     ORDER BY created_at DESC
                     LIMIT ?2",
                )
                .map_err(|error| error.to_string())?;
            let rows = stmt
                .query_map(params![pattern, (capped * 2) as i64], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                })
                .map_err(|error| error.to_string())?;
            for row in rows.flatten() {
                let (thread_key, result_id, payload, created_at) = row;
                let Ok(result) = serde_json::from_str::<SessionResult>(&payload) else {
                    continue;
                };
                if !result.response.to_lowercase().contains(&query_lower) {
                    continue;
                }
                let (agent, native_id) = parse_thread_key(&thread_key);
                hits.push(GlobalMessageHit {
                    id: format!("result:{thread_key}:{result_id}"),
                    thread_key,
                    session_id: None,
                    native_session_id: native_id,
                    session_name: None,
                    agent,
                    project: None,
                    role: "response".into(),
                    excerpt: message_excerpt(&result.response, &query_lower, 160),
                    created_at,
                });
            }
        }

        // Search persisted user prompts and assistant message activities.
        {
            let mut stmt = self
                .connection
                .prepare(
                    "SELECT thread_key, activity_id, payload, created_at
                     FROM conversation_activities
                     WHERE payload LIKE ?1 ESCAPE '\\'
                       AND (payload LIKE '%\"kind\":\"prompt\"%' OR payload LIKE '%\"kind\":\"message\"%')
                     ORDER BY created_at DESC
                     LIMIT ?2",
                )
                .map_err(|error| error.to_string())?;
            let rows = stmt
                .query_map(params![pattern, (capped * 3) as i64], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                })
                .map_err(|error| error.to_string())?;
            for row in rows.flatten() {
                let (thread_key, activity_id, payload, created_at) = row;
                let Ok(activity) = serde_json::from_str::<SessionActivity>(&payload) else {
                    continue;
                };
                if activity.kind != "prompt" && activity.kind != "message" {
                    continue;
                }
                let text = activity
                    .detail
                    .as_deref()
                    .filter(|detail| !detail.trim().is_empty())
                    .unwrap_or(&activity.title);
                if !text.to_lowercase().contains(&query_lower) {
                    continue;
                }
                let (agent, native_id) = parse_thread_key(&thread_key);
                hits.push(GlobalMessageHit {
                    id: format!("activity:{thread_key}:{activity_id}"),
                    thread_key,
                    session_id: None,
                    native_session_id: native_id,
                    session_name: None,
                    agent,
                    project: None,
                    role: if activity.kind == "prompt" {
                        "prompt".into()
                    } else {
                        "response".into()
                    },
                    excerpt: message_excerpt(text, &query_lower, 160),
                    created_at,
                });
            }
        }

        hits.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        let mut seen = std::collections::HashSet::new();
        hits.retain(|hit| seen.insert((hit.thread_key.clone(), hit.excerpt.clone())));
        hits.truncate(capped);
        Ok(hits)
    }

    pub fn list_scheduled_tasks(&self) -> Result<Vec<ScheduledTask>, String> {
        let mut stmt = self
            .connection
            .prepare("SELECT payload FROM scheduled_tasks ORDER BY updated_at DESC")
            .map_err(|error| error.to_string())?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        let mut tasks = Vec::new();
        for payload in rows.flatten() {
            if let Ok(task) = serde_json::from_str::<ScheduledTask>(&payload) {
                tasks.push(task);
            }
        }
        Ok(tasks)
    }

    pub fn scheduled_task(&self, id: &str) -> Result<Option<ScheduledTask>, String> {
        let mut stmt = self
            .connection
            .prepare("SELECT payload FROM scheduled_tasks WHERE id = ?1")
            .map_err(|error| error.to_string())?;
        let mut rows = stmt
            .query_map([id], |row| row.get::<_, String>(0))
            .map_err(|error| error.to_string())?;
        if let Some(Ok(payload)) = rows.next() {
            return serde_json::from_str(&payload)
                .map(Some)
                .map_err(|error| error.to_string());
        }
        Ok(None)
    }

    pub fn save_scheduled_task(&self, task: &ScheduledTask) -> Result<(), String> {
        let payload = serde_json::to_string(task).map_err(|error| error.to_string())?;
        self.connection
            .execute(
                "INSERT INTO scheduled_tasks(id, payload, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET payload = excluded.payload, updated_at = excluded.updated_at",
                params![task.id, payload, task.updated_at],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn delete_scheduled_task(&self, id: &str) -> Result<(), String> {
        let tx = self
            .connection
            .unchecked_transaction()
            .map_err(|error| error.to_string())?;
        tx.execute("DELETE FROM scheduled_tasks WHERE id = ?1", [id])
            .map_err(|error| error.to_string())?;
        tx.execute("DELETE FROM scheduled_task_runs WHERE task_id = ?1", [id])
            .map_err(|error| error.to_string())?;
        tx.commit().map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn record_scheduled_task_run(&self, run: &ScheduledTaskRun) -> Result<(), String> {
        self.connection
            .execute(
                "INSERT INTO scheduled_task_runs(id, task_id, task_name, status, summary, session_id, started_at, finished_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET
                   status = excluded.status,
                   summary = excluded.summary,
                   session_id = excluded.session_id,
                   finished_at = excluded.finished_at",
                params![
                    run.id,
                    run.task_id,
                    run.task_name,
                    run.status,
                    run.summary,
                    run.session_id,
                    run.started_at,
                    run.finished_at
                ],
            )
            .map_err(|error| error.to_string())?;
        // Keep the latest 120 run records overall.
        let _ = self.connection.execute(
            "DELETE FROM scheduled_task_runs
             WHERE id NOT IN (
                SELECT id FROM scheduled_task_runs ORDER BY started_at DESC LIMIT 120
             )",
            [],
        );
        Ok(())
    }

    pub fn list_scheduled_task_runs(
        &self,
        task_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ScheduledTaskRun>, String> {
        let capped = limit.clamp(1, 100) as i64;
        let mut stmt = self
            .connection
            .prepare(
                "SELECT id, task_id, task_name, status, summary, session_id, started_at, finished_at
                 FROM scheduled_task_runs
                 WHERE (?1 IS NULL OR task_id = ?1)
                 ORDER BY started_at DESC
                 LIMIT ?2",
            )
            .map_err(|error| error.to_string())?;
        let rows = stmt
            .query_map(
                params![task_id.filter(|value| !value.is_empty()), capped],
                |row| {
                    Ok(ScheduledTaskRun {
                        id: row.get(0)?,
                        task_id: row.get(1)?,
                        task_name: row.get(2)?,
                        status: row.get(3)?,
                        summary: row.get(4)?,
                        session_id: row.get(5)?,
                        started_at: row.get(6)?,
                        finished_at: row.get(7)?,
                    })
                },
            )
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())
    }
}

fn parse_thread_key(thread_key: &str) -> (Option<AgentKind>, Option<String>) {
    let Some((prefix, native)) = thread_key.split_once(':') else {
        return (None, Some(thread_key.to_string()));
    };
    let agent = match prefix {
        "codex" => Some(AgentKind::Codex),
        "claude" => Some(AgentKind::Claude),
        "claude_code" => Some(AgentKind::ClaudeCode),
        "antigravity" => Some(AgentKind::Antigravity),
        "opencode" => Some(AgentKind::OpenCode),
        "grok" => Some(AgentKind::Grok),
        "omp" => Some(AgentKind::Omp),
        "gemini" => Some(AgentKind::Gemini),
        "chatgpt" => Some(AgentKind::ChatGpt),
        "deepseek" => Some(AgentKind::DeepSeek),
        _ => None,
    };
    (
        agent,
        (!native.trim().is_empty()).then(|| native.to_string()),
    )
}

fn message_excerpt(text: &str, query_lower: &str, max_chars: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = collapsed.chars().collect();
    if chars.len() <= max_chars {
        return collapsed;
    }
    let lowered: Vec<char> = collapsed.to_lowercase().chars().collect();
    let needle: Vec<char> = query_lower.chars().collect();
    let match_pos = if !needle.is_empty() && needle.len() <= lowered.len() {
        lowered
            .windows(needle.len())
            .position(|window| window == needle.as_slice())
            .unwrap_or(0)
    } else {
        0
    };
    let context_before = max_chars / 3;
    let start = match_pos.saturating_sub(context_before);
    let end = (start + max_chars).min(chars.len());
    let start = end.saturating_sub(max_chars);
    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    out.extend(&chars[start..end]);
    if end < chars.len() {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        AccessMode, AgentKind, PermissionAction, PermissionProfile, PermissionRequest,
        SessionSource, SessionStatus,
    };

    fn event(kind: &str, title: &str, detail: &str, status: &str) -> SessionActivity {
        SessionActivity {
            id: format!("{kind}-1"),
            kind: kind.into(),
            title: title.into(),
            detail: Some(detail.into()),
            status: status.into(),
            created_at: 1,
            files: (0..30).map(|index| format!("src/file-{index}.rs")).collect(),
            attachments: Vec::new(),
            append_detail: false,
        }
    }

    #[test]
    fn operational_events_are_archived_without_what_they_produced() {
        let command = event("command", "exec", "rg -n nav src/lib\nsrc/lib/a.svelte:1:nav\nsrc/lib/b.svelte:2:nav", "running");
        assert!(Store::is_event_summary(&command));
        assert!(Store::is_archivable_conversation_activity(&command));
        let mut light = command.clone();
        Store::lighten_event(&mut light);
        assert_eq!(light.detail.as_deref(), Some("rg -n nav src/lib"));
        assert_eq!(light.status, "completed");
        assert_eq!(light.files.len(), EVENT_FILES);

        let diff = event("file", "src/lib/a.svelte", "diff --git a/x b/x\n@@ -1 +1 @@\n-old\n+new\n", "completed");
        let mut light = diff.clone();
        Store::lighten_event(&mut light);
        assert_eq!(light.detail.as_deref(), Some("diff --git a/x b/x"));

        let long = event("tool", "Bash", &"x".repeat(500), "completed");
        let mut light = long.clone();
        Store::lighten_event(&mut light);
        assert_eq!(light.detail.as_deref().map(str::len), Some(EVENT_DETAIL_CHARS));
    }

    #[test]
    fn a_message_waiting_in_the_queue_is_not_kept_in_the_history() {
        assert!(!Store::is_archivable_conversation_activity(&event("queued_prompt", "Queued prompt", "next", "waiting")));
        assert!(Store::is_archivable_conversation_activity(&event("queued_prompt", "Queued prompt was not replayed", "next", "failed")));
        assert!(Store::is_archivable_conversation_activity(&event("prompt", "Prompt sent by Lume", "next", "completed")));
    }

    #[test]
    fn goal_tools_and_chat_messages_keep_their_own_archive_rules() {
        assert!(!Store::is_event_summary(&event("tool", "update_goal", "x", "completed")));
        assert!(Store::is_archivable_conversation_activity(&event("tool", "update_goal", "x", "completed")));
        assert!(!Store::is_event_summary(&event("message", "Codex", "hi", "completed")));
        assert!(!Store::is_event_summary(&event("permission", "Allow", "x", "completed")));
    }

    #[test]
    fn agent_sessions_are_never_persisted() {
        let store = Store::open(Path::new(":memory:")).expect("banco em memória");
        let session = AgentSession {
            id: "session".into(),
            agent: AgentKind::Codex,
            agent_label: "Codex".into(),
            session_name: "Codex · Lume".into(),
            project: "Lume".into(),
            source: SessionSource::Cli,
            source_app: None,
            control_origin: crate::domain::SessionControlOrigin::Lume,
            status: SessionStatus::PermissionRequired,
            status_label: "Aguardando permissão".into(),
            started_at: "0".into(),
            updated_at: 1,
            process_id: None,
            native_session_id: None,
            working_directory: Some("/work/segredo/projeto".into()),
            permission_profile: PermissionProfile {
                mode: AccessMode::Custom,
                label: "Sessão".into(),
                approval_policy: "on-request".into(),
                approvals_reviewer: None,
                can_respond_from_lume: true,
                available_actions: vec![PermissionAction::Deny],
            },
            pending_permission: Some(PermissionRequest {
                id: "permission".into(),
                kind: "command".into(),
                summary: "Executar".into(),
                resource: "segredo-que-nao-pode-ser-salvo".into(),
                risk: "high".into(),
                requested_at: "0".into(),
            }),
            pending_question: None,
            last_response: Some("resposta que nao pode ser salva".into()),
            results: vec![crate::domain::SessionResult {
                id: "result-1".into(),
                response: "outra resposta sensível".into(),
                created_at: 1,
                files: Vec::new(),
                tests: Vec::new(),
                duration_ms: None,
                file_changes: Vec::new(),
            }],
            activities: Vec::new(),
            rate_limits: Vec::new(),
            rate_limits_error: None,
            prompt_token_usage: Vec::new(),
            forked_from: None,
            remote: None,
            parent_session_id: None,
        };
        store.save_session(&session).expect("salva a sessão");
        let loaded = store.load_sessions().expect("carrega as sessões");
        assert!(loaded.is_empty());

        let mut threaded = session.clone();
        threaded.native_session_id = Some("thread-archive".into());
        threaded.activities.push(SessionActivity {
            id: "message-1".into(),
            kind: "message".into(),
            title: "Codex".into(),
            detail: Some("resposta preservada".into()),
            status: "completed".into(),
            created_at: 2,
            files: Vec::new(),
            attachments: vec![crate::domain::PromptAttachment {
                id: "image-1".into(),
                name: "image.png".into(),
                mime_type: "image/png".into(),
                preview_data_url: "data:image/png;base64,secret".into(),
                path: Some("/tmp/image.png".into()),
            }],
            append_detail: false,
        });
        store.save_session(&threaded).expect("arquiva conversa");
        let archived = store
            .conversation_activities(&threaded)
            .expect("carrega conversa");
        assert_eq!(archived.len(), 1);
        assert_eq!(archived[0].detail.as_deref(), Some("resposta preservada"));
        assert!(archived[0].attachments[0].preview_data_url.is_empty());
        let mut omp = threaded.clone();
        omp.agent = AgentKind::Omp;
        store
            .save_session(&omp)
            .expect("observes omp without archiving");
        let omp_rows: i64 = store
            .connection
            .query_row(
                "SELECT COUNT(*) FROM conversation_activities WHERE thread_key = 'omp:thread-archive'",
                [],
                |row| row.get(0),
            )
            .expect("count omp transcript copies");
        assert_eq!(omp_rows, 0);

        for index in 2..=4 {
            threaded.activities.push(SessionActivity {
                id: format!("message-{index}"),
                kind: "message".into(),
                title: "Codex".into(),
                detail: Some(format!("resposta {index}")),
                status: "completed".into(),
                created_at: index,
                files: Vec::new(),
                attachments: Vec::new(),
                append_detail: false,
            });
        }
        store.save_session(&threaded).expect("atualiza conversa");
        let recent = store
            .recent_conversation_activities(&threaded, 2)
            .expect("carrega somente o fim da conversa");
        assert_eq!(
            recent
                .iter()
                .map(|activity| activity.id.as_str())
                .collect::<Vec<_>>(),
            vec!["message-3", "message-4"]
        );
        let (earlier, has_more) = store
            .conversation_activities_before(&threaded, 4, "message-4", 2)
            .expect("pagina anterior");
        assert!(has_more);
        assert_eq!(
            earlier
                .iter()
                .map(|activity| activity.id.as_str())
                .collect::<Vec<_>>(),
            vec!["message-2", "message-3"]
        );
        let (first, has_more) = store
            .conversation_activities_before(&threaded, 2, "message-2", 2)
            .expect("primeira pagina");
        assert!(!has_more);
        assert_eq!(first[0].id, "message-1");

        for index in 5..=7 {
            threaded.activities.push(SessionActivity {
                id: format!("prompt-{index}"),
                kind: "prompt".into(),
                title: "You".into(),
                detail: Some(format!("prompt {index} {}", "x".repeat(300))),
                status: "completed".into(),
                created_at: index,
                files: Vec::new(),
                attachments: Vec::new(),
                append_detail: false,
            });
        }
        store.save_session(&threaded).expect("arquiva prompts");
        let (recent_prompts, has_more) = store
            .conversation_prompts_before(&threaded, None, None, 2)
            .expect("lista prompts recentes");
        assert!(has_more);
        assert_eq!(
            recent_prompts
                .iter()
                .map(|prompt| prompt.id.as_str())
                .collect::<Vec<_>>(),
            vec!["prompt-7", "prompt-6"]
        );
        assert!(recent_prompts[0].detail.chars().count() <= 220);
        let (older_prompts, has_more) = store
            .conversation_prompts_before(
                &threaded,
                Some((recent_prompts[1].created_at, &recent_prompts[1].id)),
                None,
                2,
            )
            .expect("pagina prompts antigos");
        assert!(!has_more);
        assert_eq!(older_prompts[0].id, "prompt-5");

        let (matching_prompts, has_more) = store
            .conversation_prompts_before(&threaded, None, Some("PROMPT 6"), 2)
            .expect("pesquisa prompts");
        assert!(!has_more);
        assert_eq!(matching_prompts.len(), 1);
        assert_eq!(matching_prompts[0].id, "prompt-6");
    }

    #[test]
    fn session_plan_is_persisted_by_native_session_id() {
        let store = Store::open(Path::new(":memory:")).expect("banco em memória");
        store
            .save_session_plan(
                "thread-1",
                "# Plan\n\n## Phase 1\nBuild",
                Some("message-1"),
                42,
            )
            .expect("salva plano");
        let plan = store
            .session_plan("thread-1")
            .expect("consulta plano")
            .expect("plano");
        assert_eq!(plan.0, "# Plan\n\n## Phase 1\nBuild");
        assert_eq!(plan.1.as_deref(), Some("message-1"));
        assert_eq!(plan.2, 42);
    }

    #[test]
    fn session_notes_round_trip_and_deleted_automatic_notes_stay_dismissed() {
        let store = Store::open(Path::new(":memory:")).expect("in-memory database");
        let note = SessionNote {
            id: "plan-history:thread-1:plan-1".into(),
            native_session_id: "thread-1".into(),
            title: "Saved plan".into(),
            body: "- [x] Inspect\n- [ ] Implement".into(),
            kind: "plan".into(),
            pinned: true,
            created_at: 42,
            updated_at: 42,
            ..Default::default()
        };
        store.save_session_note_if_absent(&note).expect("save note");
        let notes = store.session_notes("thread-1").expect("load notes");
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].id, note.id);
        assert_eq!(notes[0].body, note.body);
        assert!(notes[0].pinned);

        store.delete_session_note(&note.id).expect("dismiss note");
        store
            .save_session_note_if_absent(&note)
            .expect("try to restore automatic note");
        assert!(store
            .session_notes("thread-1")
            .expect("load dismissed notes")
            .is_empty());
    }

    #[test]
    fn notes_gain_links_on_an_old_database_and_list_by_project_kind_and_text() {
        let path = std::env::temp_dir().join(format!("lume-notes-{}-{}.db", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        {
            // A database from before notes had links.
            let connection = Connection::open(&path).expect("old database");
            connection
                .execute_batch(
                    "CREATE TABLE session_notes (id TEXT PRIMARY KEY, native_session_id TEXT NOT NULL, title TEXT NOT NULL,
                        body TEXT NOT NULL, kind TEXT NOT NULL, pinned INTEGER NOT NULL DEFAULT 0,
                        created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);
                     INSERT INTO session_notes VALUES ('old', 'thread-1', 'Old', 'kept body', 'note', 0, 1, 1);",
                )
                .expect("old schema");
        }
        let store = Store::open(&path).expect("migrated");
        drop(store);
        let store = Store::open(&path).expect("opening twice is safe");
        let old = store.session_note("old").expect("read").expect("old note kept");
        assert_eq!((old.body.as_str(), old.tags.len(), old.project), ("kept body", 0, None));
        let note = |id: &str, session: &str, project: &str, kind: &str, title: &str, tags: &[&str]| SessionNote {
            id: id.into(),
            native_session_id: session.into(),
            title: title.into(),
            body: format!("{title} body"),
            kind: kind.into(),
            created_at: 10,
            updated_at: 10,
            project: Some(project.into()),
            agent: Some("codex".into()),
            prompt_activity_id: Some("prompt-7".into()),
            prompt_excerpt: Some("Fix the tests".into()),
            tags: tags.iter().map(|tag| tag.to_string()).collect(),
            ..Default::default()
        };
        store.save_session_note(&note("a", "thread-1", "/work/lume", "note", "Release checklist", &["release"])).unwrap();
        store.save_session_note(&note("b", "", "/work/lume", "note", "Project idea", &["ideas"])).unwrap();
        store.save_session_note(&note("c", "thread-2", "/work/other", "plan", "Other plan", &[])).unwrap();
        let ids = |notes: Vec<SessionNote>| notes.into_iter().map(|note| note.id).collect::<Vec<_>>();
        assert_eq!(ids(store.list_notes(Some("/work/lume"), None, None).unwrap()), ["a", "b"]);
        assert_eq!(ids(store.list_notes(None, None, Some("plan")).unwrap()), ["c"]);
        assert_eq!(ids(store.list_notes(None, Some("ideas"), None).unwrap()), ["b"], "tags are searched");
        assert_eq!(ids(store.list_notes(None, Some("100%"), None).unwrap()), Vec::<String>::new(), "wildcards are literal");
        let saved = store.session_note("a").unwrap().unwrap();
        assert_eq!(saved.tags, ["release"]);
        assert_eq!(saved.prompt_activity_id.as_deref(), Some("prompt-7"));
        assert_eq!(store.session_notes("").unwrap().len(), 1, "a project note has no chat");
        drop(store);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn messages_from_other_sessions_kept_as_prompts_become_what_they_are() {
        let path = std::env::temp_dir().join(format!("lume-peer-{}-{}.db", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let row = |id: &str, detail: &str| {
            let activity = SessionActivity {
                id: id.into(),
                kind: "prompt".into(),
                title: "Prompt enviado".into(),
                detail: Some(detail.into()),
                status: "completed".into(),
                created_at: 7,
                files: Vec::new(),
                attachments: Vec::new(),
                append_detail: false,
            };
            serde_json::to_string(&activity).unwrap()
        };
        {
            let store = Store::open(&path).expect("database");
            for (id, detail) in [
                ("peer", "<cross-session-message from=\"uds:/x.sock\" from-name=\"src-f2\">\nParei aqui.\n</cross-session-message>"),
                ("typed", "O que é <cross-session-message from=\"x\">oi</cross-session-message>?"),
            ] {
                store
                    .connection
                    .execute(
                        "INSERT INTO conversation_activities(thread_key, activity_id, payload, created_at) VALUES ('claude_code:chat', ?1, ?2, 7)",
                        params![id, row(id, detail)],
                    )
                    .unwrap();
            }
        }
        let store = Store::open(&path).expect("reopened");
        let kept = store
            .connection
            .prepare("SELECT payload FROM conversation_activities ORDER BY activity_id")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .map(|payload| serde_json::from_str::<SessionActivity>(&payload.unwrap()).unwrap())
            .map(|activity| (activity.id, activity.kind, activity.title, activity.detail.unwrap()))
            .collect::<Vec<_>>();
        assert_eq!(kept[0], ("peer".to_string(), "peer_message".to_string(), "src-f2".to_string(), "Parei aqui.".to_string()));
        assert_eq!(kept[1].1, "prompt", "a prompt that only mentions one is still the person's");
        drop(store);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn what_subagents_said_is_told_apart_from_the_main_agent_in_the_history() {
        let root = std::env::temp_dir().join(format!("lume-said-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let folder = root.join("-home-me/chat-1/subagents");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("agent-a1.jsonl"), "{\"type\":\"user\",\"uuid\":\"asked\"}\n{\"type\":\"assistant\",\"uuid\":\"theirs\",\"isSidechain\":true}\n").unwrap();
        std::fs::write(folder.join("agent-a1.meta.json"), r#"{"agentType":"general-purpose","description":"Review the login"}"#).unwrap();
        let store = Store::open(Path::new(":memory:")).expect("database");
        let add = |id: &str, kind: &str, title: &str, detail: &str| {
            let activity = SessionActivity {
                id: id.into(), kind: kind.into(), title: title.into(), detail: Some(detail.into()), status: "completed".into(),
                created_at: 7, files: Vec::new(), attachments: Vec::new(), append_detail: false,
            };
            store.connection.execute(
                "INSERT INTO conversation_activities(thread_key, activity_id, payload, created_at) VALUES ('claude_code:chat-1', ?1, ?2, 7)",
                params![id, serde_json::to_string(&activity).unwrap()],
            ).unwrap();
        };
        add("claude:chat-1:subagent:a1", "subagent", "general-purpose", "");
        add("claude:chat-1:transcript:theirs:0", "message", "Claude", "I found the cause.");
        add("claude:chat-1:transcript:mine:0", "message", "Claude", "I will ask for a review.");
        add("claude:chat-1:prompt:7", "prompt", "Prompt enviado", "<agent-message from=\"a1\">\n[Subagent hand-back] It says so. The report follows:\n  It is the cookie.\n</agent-message>");
        store.reclassify_peer_messages().unwrap();
        store.reclassify_subagent_messages(&root).unwrap();
        let mut kept = store.activities_where("1 = 1").unwrap().into_iter().map(|(_, _, activity)| (activity.id, activity.kind, activity.title, activity.detail.unwrap())).collect::<Vec<_>>();
        kept.sort();
        let row = |id: &str, kind: &str, title: &str, detail: &str| (id.to_string(), kind.to_string(), title.to_string(), detail.to_string());
        assert_eq!(kept, [
            row("claude:chat-1:subagent:a1", "subagent", "Review the login", ""),
            row("claude:chat-1:subagent:a1:report:7", "subagent_report", "Review the login", "It is the cookie."),
            row("claude:chat-1:subagent:a1:say:theirs:0", "subagent_message", "Review the login", "I found the cause."),
            row("claude:chat-1:transcript:mine:0", "message", "Claude", "I will ask for a review."),
        ]);
        assert!(kept.iter().all(|(id, kind, title, _)| Store::is_archivable_conversation_activity(&SessionActivity {
            id: id.clone(), kind: kind.clone(), title: title.clone(), detail: None, status: "completed".into(), created_at: 7, files: Vec::new(), attachments: Vec::new(), append_detail: false,
        })), "all of them stay in the history");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn workflow_runs_round_trip_locally() {
        let store = Store::open(Path::new(":memory:")).expect("in-memory database");
        store
            .save_workflow_run("workflow-1", r#"{"status":"running"}"#, 42)
            .expect("save workflow run");
        assert_eq!(
            store.workflow_runs().expect("load workflow runs"),
            vec![r#"{"status":"running"}"#.to_string()]
        );

        store
            .save_workflow_run("workflow-1", r#"{"status":"completed"}"#, 43)
            .expect("update workflow run");
        assert_eq!(
            store.workflow_runs().expect("load updated workflow run"),
            vec![r#"{"status":"completed"}"#.to_string()]
        );
    }

    #[test]
    fn workflow_history_keeps_distinct_runs_and_updates_the_same_run() {
        let store = Store::open(Path::new(":memory:")).expect("in-memory database");
        let mut record: WorkflowHistoryRecord = serde_json::from_value(serde_json::json!({
            "run": {
                "id": "run-1",
                "workflowId": "workflow-1",
                "objective": "Ship the feature",
                "status": "running",
                "handoffApproved": false,
                "recovering": false,
                "transitionCount": 0,
                "steps": [],
                "createdAt": 42,
                "updatedAt": 42
            },
            "group": {
                "id": "workflow-1",
                "terminalGroupId": "terminals",
                "steps": [],
                "connections": []
            },
            "events": [],
            "steps": []
        }))
        .expect("workflow history record");
        store.save_workflow_history(&record).expect("save history");
        record.run.status = crate::domain::WorkflowRunStatus::Completed;
        record.run.updated_at = 43;
        store
            .save_workflow_history(&record)
            .expect("update same history run");
        record.run.id = "run-2".into();
        record.run.created_at = 44;
        record.run.updated_at = 44;
        store
            .save_workflow_history(&record)
            .expect("save second history run");

        let history = store.workflow_history(10).expect("load history");
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].run.id, "run-2");
        assert_eq!(
            history[1].run.status,
            crate::domain::WorkflowRunStatus::Completed
        );
    }

    #[test]
    fn only_a_new_install_starts_in_the_lume_look() {
        let store = Store::open(Path::new(":memory:")).expect("banco em memória");
        let first = serde_json::to_value(store.load_preferences().unwrap()).unwrap();
        // The windows go back to the same look when the settings are reset.
        let look: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(include_str!("../../tests/fixtures/first-look.json")).unwrap();
        for (name, value) in &look {
            assert_eq!(&first[name], value, "{name}");
        }
        let plain = serde_json::to_value(Preferences::default()).unwrap();
        for (name, value) in plain.as_object().unwrap() {
            assert!(look.contains_key(name) || &first[name] == value, "{name}");
        }

        // Settings saved by an earlier version have no live wallpaper and no panels; they stay as plain as they were.
        for saved in [r#"{"onboardingCompleted":true}"#, r##"{"accentColor":"#3366cc","backdrop":{"style":"solid","glow":20}}"##] {
            store
                .connection
                .execute("INSERT OR REPLACE INTO preferences(id, payload) VALUES (1, ?1)", [saved])
                .unwrap();
            let kept = store.load_preferences().unwrap();
            assert_eq!((kept.backdrop.style.as_str(), kept.backdrop.live.scene.as_str()), ("solid", "none"));
            assert_eq!((kept.dark_base.as_str(), kept.light_base.as_str()), ("theme", "theme"));
            assert_ne!(kept.accent_color.as_deref(), Some("#4cc38a"));
        }
    }

    #[test]
    fn old_preferences_gain_optional_overlay_position() {
        let preferences: Preferences = serde_json::from_str(
            r#"{"soundEnabled":true,"autostart":true,"monitorId":null,"showOverFullscreen":false,"historyRetentionDays":30,"launchTarget":"auto"}"#,
        )
        .expect("preferências antigas");
        assert!(preferences.overlay_x.is_none());
        assert!(preferences.overlay_y.is_none());
        assert!(preferences.dark_mode.is_none());
        assert_eq!(preferences.appearance_theme, "lume");
        assert!(preferences.accent_color.is_none());
        assert_eq!(preferences.accent_opacity, 100);
        assert!(preferences.workspace_background_color.is_none());
        assert_eq!(preferences.workspace_background_opacity, 96);
        assert!(preferences.workspace_light_background_color.is_none());
        assert_eq!(preferences.workspace_light_background_opacity, 96);
        assert!(preferences.workspace_dark_background_color.is_none());
        assert_eq!(preferences.workspace_dark_background_opacity, 96);
        assert_eq!(preferences.language, "en");
        assert_eq!(preferences.startup_mode, "ask");
        assert_eq!(preferences.sound_volume, 55);
        assert!(preferences.project_profiles.is_empty());
        assert!(preferences.session_aliases.is_empty());
        assert!(preferences.whiteboard_layouts.is_empty());
        assert!(!preferences.mobile_gateway_enabled);
        assert_eq!(preferences.global_shortcut, "Ctrl+Shift+Space");
        assert_eq!(preferences.workspace_shortcut, "Ctrl+Alt+Shift+W");
    }

    #[test]
    fn explicitly_saved_result_notes_round_trip_locally() {
        let store = Store::open(Path::new(":memory:")).expect("banco em memória");
        let note = ResultNote {
            id: "note:result-1".into(),
            title: "Codex · Lume".into(),
            body: "Resposta final".into(),
            agent_label: "Codex".into(),
            project: "Lume".into(),
            files: vec!["src/main.rs".into()],
            tests: vec!["cargo test".into()],
            created_at: 42,
        };
        store.save_result_note(&note).expect("salva nota");

        let notes = store.result_notes(10).expect("carrega notas");
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].body, "Resposta final");
        assert_eq!(notes[0].files, vec!["src/main.rs"]);

        store.delete_result_note(&note.id).expect("remove nota");
        assert!(store.result_notes(10).expect("notas vazias").is_empty());
    }

    #[test]
    fn review_notes_are_scoped_to_the_session_and_result() {
        let store = Store::open(Path::new(":memory:")).expect("in-memory store");
        let mut note = ReviewNote {
            id: "review-note:thread-1:result-1".into(),
            native_session_id: "thread-1".into(),
            result_id: "result-1".into(),
            body: "Check the error path".into(),
            created_at: 42,
            updated_at: 42,
        };
        store.save_review_note(&note).expect("save review note");

        note.body = "Error path reviewed".into();
        note.updated_at = 84;
        store.save_review_note(&note).expect("update review note");

        let notes = store.review_notes("thread-1").expect("load review notes");
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].result_id, "result-1");
        assert_eq!(notes[0].body, "Error path reviewed");
        assert!(store
            .review_notes("thread-2")
            .expect("other session")
            .is_empty());

        store
            .delete_review_note("thread-1", "result-1")
            .expect("delete review note");
        assert!(store
            .review_notes("thread-1")
            .expect("empty notes")
            .is_empty());
    }

    #[test]
    fn old_project_profiles_gain_the_new_optional_fields() {
        let profile: crate::domain::ProjectProfile = serde_json::from_str(
            r#"{"label":"Lume","soundEnabled":true,"launchTarget":"terminal"}"#,
        )
        .expect("perfil antigo");
        assert!(profile.monitor_id.is_none());
        assert!(profile.permission_mode.is_none());
        assert!(profile.whiteboard_layout_id.is_none());
        assert!(profile.preferred_agents.is_empty());
    }

    #[test]
    fn legacy_claude_cli_preferences_migrate_without_changing_claude_web() {
        let store = Store::open(Path::new(":memory:")).expect("banco em memória");
        let payload = r#"{
            "projectProfiles":{"lume":{"label":"Lume","preferredAgents":["claude"]}},
            "sessionAliases":{"claude:thread-1":"Review"},
            "whiteboardLayouts":[{
                "id":"layout","name":"Layout","terminals":[
                    {"agent":"claude","agentLabel":"Claude","project":"cli","source":"cli","x":0,"y":0,"width":400,"height":300,"groupId":null},
                    {"agent":"claude","agentLabel":"Claude","project":"web","source":"web","x":400,"y":0,"width":400,"height":300,"groupId":null}
                ]
            }]
        }"#;
        store
            .connection
            .execute(
                "INSERT INTO preferences(id, payload) VALUES (1, ?1)",
                [payload],
            )
            .expect("preferências antigas");

        let preferences = store.load_preferences().expect("preferências migradas");
        assert!(preferences.workflow_groups.is_empty());
        assert_eq!(
            preferences.project_profiles["lume"].preferred_agents,
            vec!["claude_code"]
        );
        assert_eq!(
            preferences
                .session_aliases
                .get("claude_code:thread-1")
                .map(String::as_str),
            Some("Review")
        );
        assert_eq!(
            preferences.whiteboard_layouts[0].terminals[0].agent,
            AgentKind::ClaudeCode
        );
        assert_eq!(
            preferences.whiteboard_layouts[0].terminals[1].agent,
            AgentKind::Claude
        );
    }
    #[test]
    fn helper_forks_recorded_as_subagents_named_claude_are_removed_on_open() {
        let path = std::env::temp_dir().join(format!("lume-helper-forks-{}-{}.sqlite3", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_nanos())));
        {
            let store = Store::open(&path).expect("database");
            let insert = |id: &str, payload: &str| {
                store.connection.execute(
                    "INSERT INTO conversation_activities(thread_key, activity_id, payload, created_at) VALUES ('claude:s', ?1, ?2, 1)",
                    params![id, payload],
                ).expect("insert");
            };
            insert("claude:s:subagent:helper", r#"{"id":"claude:s:subagent:helper","kind":"subagent","title":"claude","detail":"pode começar a spec 001"}"#);
            insert("claude:s:subagent:real", r#"{"id":"claude:s:subagent:real","kind":"subagent","title":"Explore","detail":"done"}"#);
            insert("claude:s:prompt:1", r#"{"id":"claude:s:prompt:1","kind":"prompt","title":"claude","detail":"hi"}"#);
        }
        let store = Store::open(&path).expect("reopened database");
        let remaining: Vec<String> = store
            .connection
            .prepare("SELECT activity_id FROM conversation_activities ORDER BY activity_id")
            .and_then(|mut statement| statement.query_map([], |row| row.get(0))?.collect())
            .expect("rows");
        assert_eq!(remaining, ["claude:s:prompt:1", "claude:s:subagent:real"]);
        drop(store);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }

    #[test]
    fn an_archived_mcp_call_keeps_the_facts_the_chat_needs() {
        let mut moved = SessionActivity {
            id: "claude:s:tool:1".into(),
            kind: "tool".into(),
            title: "mcp__atlassian__transitionJiraIssue".into(),
            detail: Some(r#"{"input":{"issueIdOrKey":"IPG-901","statusName":"REVISÃO"},"result":[{"text":"{\"data\": {\"message\": \"Issue IPG-901 transitioned successfully\", \"transitionId\": 2, \"statusName\": \"REVISÃO\"}}","type":"text"}]}"#.into()),
            status: "completed".into(),
            created_at: 1,
            files: Vec::new(),
            attachments: Vec::new(),
            append_detail: false,
        };
        Store::lighten_event(&mut moved);
        let kept: serde_json::Value = serde_json::from_str(moved.detail.as_deref().unwrap()).expect("still JSON");
        assert_eq!(kept["input"]["issueIdOrKey"], "IPG-901");
        assert_eq!(kept["result"]["data"]["statusName"], "REVISÃO", "the answer's JSON is kept as data");

        let big = serde_json::json!({ "input": { "jql": "project = IPG", "fields": "x".repeat(2_000) }, "result": [{ "type": "text", "text": "y".repeat(5_000) }] });
        let mut search = SessionActivity { title: "mcp__atlassian__searchJiraIssuesUsingJql".into(), detail: Some(big.to_string()), ..moved.clone() };
        Store::lighten_event(&mut search);
        let detail = search.detail.unwrap();
        assert!(detail.chars().count() < 1_200, "{}", detail.chars().count());
        let kept: serde_json::Value = serde_json::from_str(&detail).expect("a big call is still JSON");
        assert_eq!(kept["input"]["jql"], "project = IPG");
        assert!(kept["input"].get("fields").is_some_and(|fields| fields.as_str().is_some_and(|text| text.len() <= 80)));
        assert!(kept["result"].is_string());

        let mut plain = SessionActivity { title: "Bash".into(), kind: "command".into(), detail: Some("ls\nsecond line".into()), ..moved };
        Store::lighten_event(&mut plain);
        assert_eq!(plain.detail.as_deref(), Some("ls"), "other events keep only their first line");
    }

    #[test]
    fn an_archived_jira_search_keeps_its_tickets() {
        let issues: Vec<serde_json::Value> = (0..60).map(|n| serde_json::json!({ "key": format!("IPG-{n}"), "fields": { "summary": "s".repeat(300), "status": { "name": "REVISÃO" } } })).collect();
        let detail = serde_json::json!({ "input": { "jql": "x" }, "result": [{ "type": "text", "text": serde_json::json!({ "data": { "issues": issues } }).to_string() }] });
        let kept: serde_json::Value = serde_json::from_str(&Store::lighten_mcp_detail(&detail.to_string()).unwrap()).unwrap();
        assert_eq!(kept["result"]["issues"].as_array().unwrap().len(), 40);
        assert_eq!(kept["result"]["total"], 60);
        assert_eq!(kept["result"]["issues"][3]["key"], "IPG-3");
    }

    #[test]
    fn an_archived_github_search_keeps_its_issues() {
        let items: Vec<serde_json::Value> = (0..60).map(|n| serde_json::json!({ "number": n, "title": "t".repeat(300), "state": "open", "body": "b".repeat(500) })).collect();
        let detail = serde_json::json!({ "input": { "query": "is:open" }, "result": [{ "type": "text", "text": serde_json::json!({ "total_count": 75, "items": items }).to_string() }] });
        let kept: serde_json::Value = serde_json::from_str(&Store::lighten_mcp_detail(&detail.to_string()).unwrap()).unwrap();
        assert_eq!(kept["result"]["items"].as_array().unwrap().len(), 40);
        assert_eq!(kept["result"]["total_count"], 75);
        assert_eq!(kept["result"]["items"][3]["number"], 3);
        assert!(kept["result"]["items"][3].get("body").is_none());
    }

    #[test]
    fn conversation_results_persist_duration_and_file_changes_and_respect_purge_and_omp_exclusion() {
        use crate::domain::FileChangeStat;
        let store = Store::open(Path::new(":memory:")).expect("database");
        let mut session = AgentSession {
            id: "claude:thread-results".into(),
            agent: AgentKind::ClaudeCode,
            agent_label: "Claude Code".into(),
            session_name: "Lume".into(),
            project: "Lume".into(),
            source: SessionSource::Cli,
            source_app: None,
            control_origin: SessionControlOrigin::Lume,
            status: SessionStatus::WaitingForInput,
            status_label: "Ready".into(),
            started_at: "0".into(),
            updated_at: 50_000,
            process_id: None,
            native_session_id: Some("thread-results".into()),
            working_directory: Some("/work/lume".into()),
            permission_profile: PermissionProfile {
                mode: AccessMode::Custom,
                label: "Sessão".into(),
                approval_policy: "on-request".into(),
                approvals_reviewer: None,
                can_respond_from_lume: true,
                available_actions: vec![PermissionAction::Deny],
            },
            pending_permission: None,
            pending_question: None,
            last_response: None,
            results: vec![
                SessionResult {
                    id: "res-1".into(),
                    response: "Primeiro turno.".into(),
                    created_at: 10_000,
                    files: vec!["src/a.rs".into()],
                    tests: vec!["cargo test".into()],
                    duration_ms: Some(9_000),
                    file_changes: vec![FileChangeStat {
                        path: "src/a.rs".into(),
                        added: 12,
                        removed: 4,
                    }],
                },
                SessionResult {
                    id: "res-2".into(),
                    response: "Segundo turno.".into(),
                    created_at: 50_000,
                    files: vec!["src/b.rs".into()],
                    tests: Vec::new(),
                    duration_ms: Some(15_000),
                    file_changes: vec![FileChangeStat {
                        path: "src/b.rs".into(),
                        added: 3,
                        removed: 1,
                    }],
                },
            ],
            activities: Vec::new(),
            rate_limits: Vec::new(),
            rate_limits_error: None,
            prompt_token_usage: Vec::new(),
            forked_from: None,
            remote: None,
            parent_session_id: None,
        };
        store.save_session(&session).expect("save");

        let all = store.conversation_results(&session).expect("all results");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].duration_ms, Some(9_000));
        assert_eq!(
            all[0].file_changes,
            vec![FileChangeStat {
                path: "src/a.rs".into(),
                added: 12,
                removed: 4,
            }]
        );
        let recent = store
            .recent_conversation_results(&session, 1)
            .expect("recent results");
        assert_eq!(recent.len(), 1);
        assert_eq!(recent[0].id, "res-2");
        assert_eq!(recent[0].duration_ms, Some(15_000));

        store.purge_history(20_000).expect("purge old results");
        let after_purge = store.conversation_results(&session).expect("after purge");
        assert_eq!(after_purge.len(), 1);
        assert_eq!(after_purge[0].id, "res-2");

        // OMP conversations must never persist results.
        session.agent = AgentKind::Omp;
        session.id = "omp:thread-results".into();
        store.save_session(&session).expect("omp save");
        assert!(store
            .conversation_results(&session)
            .expect("omp results")
            .is_empty());
    }

    #[test]
    fn search_messages_finds_prompts_and_responses_with_excerpts() {
        let store = Store::open(Path::new(":memory:")).expect("in-memory db");
        let session = AgentSession {
            id: "claude:thread-search".into(),
            agent: AgentKind::ClaudeCode,
            agent_label: "Claude Code".into(),
            session_name: "Deploy pipeline".into(),
            project: "Lume".into(),
            source: SessionSource::Cli,
            source_app: None,
            control_origin: SessionControlOrigin::Lume,
            status: SessionStatus::Completed,
            status_label: "Completed".into(),
            started_at: "10:00".into(),
            updated_at: 20_000,
            process_id: None,
            native_session_id: Some("thread-search".into()),
            working_directory: Some("/work/lume".into()),
            permission_profile: PermissionProfile {
                mode: AccessMode::WorkspaceWrite,
                label: "Workspace".into(),
                approval_policy: "on-request".into(),
                approvals_reviewer: None,
                can_respond_from_lume: true,
                available_actions: vec![PermissionAction::AllowOnce],
            },
            pending_permission: None,
            pending_question: None,
            last_response: Some("Configured Kubernetes ingress and canary rollout.".into()),
            results: vec![SessionResult {
                id: "res-k8s".into(),
                response: "Configured Kubernetes ingress and canary rollout.".into(),
                created_at: 19_000,
                files: vec![],
                tests: vec![],
                duration_ms: None,
                file_changes: vec![],
            }],
            activities: vec![SessionActivity {
                id: "prompt-k8s".into(),
                kind: "prompt".into(),
                title: "Prompt".into(),
                detail: Some("Please configure Kubernetes ingress rules for staging.".into()),
                status: "completed".into(),
                created_at: 18_000,
                files: vec![],
                attachments: vec![],
                append_detail: false,
            }],
            rate_limits: Vec::new(),
            rate_limits_error: None,
            prompt_token_usage: Vec::new(),
            forked_from: None,
            remote: None,
            parent_session_id: None,
        };
        store.save_session(&session).expect("save session");

        let hits = store.search_messages("Kubernetes", 10).expect("search");
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].role, "response");
        assert!(hits[0].excerpt.contains("Kubernetes"));
        assert_eq!(hits[0].agent, Some(AgentKind::ClaudeCode));
        assert_eq!(hits[0].native_session_id.as_deref(), Some("thread-search"));
        assert_eq!(hits[1].role, "prompt");

        // Wildcards are escaped literally.
        assert!(store.search_messages("100%", 10).expect("wildcard").is_empty());
    }

    #[test]
    fn scheduled_tasks_and_runs_round_trip() {
        let store = Store::open(Path::new(":memory:")).expect("in-memory db");
        let task = ScheduledTask {
            id: "task-1".into(),
            name: "Daily PR review".into(),
            prompt: "Review open pull requests and summarize blockers.".into(),
            enabled: true,
            working_directory: "/work/lume".into(),
            created_at: 1_000,
            updated_at: 1_000,
            next_run_at: Some(2_000),
            ..Default::default()
        };
        store.save_scheduled_task(&task).expect("save task");
        let loaded = store.list_scheduled_tasks().expect("list tasks");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "Daily PR review");

        let run = ScheduledTaskRun {
            id: "run-1".into(),
            task_id: "task-1".into(),
            task_name: "Daily PR review".into(),
            status: "triggered".into(),
            summary: "Started Claude Code session".into(),
            session_id: Some("sess-1".into()),
            started_at: 2_000,
            finished_at: 2_100,
        };
        store.record_scheduled_task_run(&run).expect("save run");
        let runs = store
            .list_scheduled_task_runs(Some("task-1"), 20)
            .expect("list runs");
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, "triggered");

        store.delete_scheduled_task("task-1").expect("delete task");
        assert!(store.list_scheduled_tasks().expect("empty").is_empty());
        assert!(store
            .list_scheduled_task_runs(Some("task-1"), 20)
            .expect("cascaded runs")
            .is_empty());
    }

}
