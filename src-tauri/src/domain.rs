use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Codex,
    #[serde(rename = "chatgpt")]
    ChatGpt,
    Claude,
    ClaudeCode,
    Antigravity,
    #[serde(rename = "opencode")]
    OpenCode,
    #[serde(rename = "deepseek")]
    DeepSeek,
    Gemini,
    Omp,
    Grok,
    Unknown,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionSource {
    Cli,
    Vscode,
    Web,
    Desktop,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionControlOrigin {
    #[default]
    External,
    Lume,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    Running,
    PermissionRequired,
    WaitingForInput,
    Completed,
    Failed,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptDelivery {
    #[default]
    NewTurn,
    Steer,
    Queue,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessMode {
    FullAccess,
    WorkspaceWrite,
    ReadOnly,
    Plan,
    Custom,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionAction {
    AllowOnce,
    AllowSession,
    Deny,
    OpenSource,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MobileScope {
    Monitor,
    Prompt,
    Approve,
    Terminate,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedDevice {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub last_seen_at: Option<i64>,
    pub scopes: Vec<MobileScope>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionProfile {
    pub mode: AccessMode,
    pub label: String,
    pub approval_policy: String,
    #[serde(default)]
    pub approvals_reviewer: Option<String>,
    pub can_respond_from_lume: bool,
    pub available_actions: Vec<PermissionAction>,
}

/// How an agent asks before acting: the modes on offer and the one in effect.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionSettings {
    pub mode: String,
    pub modes: Vec<String>,
}

impl PermissionProfile {
    pub fn automatically_approves(&self) -> bool {
        if self.mode == AccessMode::FullAccess {
            return true;
        }
        self.approvals_reviewer.as_deref().is_some_and(|reviewer| {
            matches!(
                reviewer.trim().to_ascii_lowercase().as_str(),
                "auto_review" | "auto-review" | "approve_for_me" | "approve-for-me"
            )
        })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRequest {
    pub id: String,
    pub kind: String,
    pub summary: String,
    pub resource: String,
    pub risk: String,
    pub requested_at: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileChangeStat {
    pub path: String,
    pub added: u32,
    pub removed: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionResult {
    pub id: String,
    pub response: String,
    pub created_at: i64,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub tests: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub file_changes: Vec<FileChangeStat>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionModelOverride {
    pub model: Option<String>,
    pub reasoning_effort: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptAttachment {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    pub preview_data_url: String,
    #[serde(default)]
    pub path: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptAttachmentInput {
    pub name: String,
    pub mime_type: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub data_base64: Option<String>,
    #[serde(default)]
    pub preview_data_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionOption {
    pub label: String,
    pub description: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InteractiveQuestion {
    pub id: String,
    pub header: String,
    pub question: String,
    pub is_other: bool,
    pub is_secret: bool,
    pub options: Vec<QuestionOption>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingQuestion {
    pub id: String,
    pub questions: Vec<InteractiveQuestion>,
    pub requested_at: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionAnswer {
    pub question_id: String,
    pub answers: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRateLimit {
    pub id: String,
    pub label: String,
    pub used_percent: u8,
    pub resets_at: Option<i64>,
    pub window_minutes: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptTokenUsage {
    pub turn_id: String,
    pub total_tokens: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    /// What the conversation held when this prompt ended (the last response's input plus its output);
    /// 0 when the agent does not report it.
    #[serde(default)]
    pub context_tokens: u64,
    /// Effective context limit reported by the provider; never inferred from token spending.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
    pub created_at: i64,
    /// Input tokens served from the prompt cache; not part of `input_tokens`, which is what was new to the model. Absent when unreported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_read_tokens: Option<u64>,
    /// Input tokens written to the prompt cache (Claude); already part of `input_tokens`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_creation_tokens: Option<u64>,
    /// When the prompt was sent, so the turn took `created_at - prompt_at`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_at: Option<i64>,
    /// The model that answered, when the transcript names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionActivity {
    pub id: String,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub detail: Option<String>,
    pub status: String,
    pub created_at: i64,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub attachments: Vec<PromptAttachment>,
    #[serde(default, skip_serializing)]
    pub append_detail: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultNote {
    pub id: String,
    pub title: String,
    pub body: String,
    pub agent_label: String,
    pub project: String,
    pub files: Vec<String>,
    pub tests: Vec<String>,
    pub created_at: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewNote {
    pub id: String,
    pub native_session_id: String,
    pub result_id: String,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewDecisionKind {
    Approved,
    ChangesRequested,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewDecision {
    pub id: String,
    pub native_session_id: String,
    pub result_id: String,
    pub decision: ReviewDecisionKind,
    pub note: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionNote {
    pub id: String,
    /// Empty for a note that belongs to a project rather than one chat.
    pub native_session_id: String,
    pub title: String,
    pub body: String,
    pub kind: String,
    pub pinned: bool,
    pub created_at: i64,
    pub updated_at: i64,
    /// The agent of the chat the note came from (`claude_code`, `codex`, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// The project folder (or name) the note belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The prompt the note was saved from, to open the chat there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_activity_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_excerpt: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// The message or plan the note was saved from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_activity_id: Option<String>,
    /// For a note kept in a file, a hash of the file as last read: a save that sends an older one is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
}

/// Where a note points, as the composer and the Notes tab send it; every field is optional.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionNoteLinks {
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub prompt_activity_id: Option<String>,
    #[serde(default)]
    pub prompt_excerpt: Option<String>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub source_activity_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentSession {
    pub id: String,
    pub agent: AgentKind,
    pub agent_label: String,
    #[serde(default)]
    pub session_name: String,
    pub project: String,
    pub source: SessionSource,
    #[serde(default)]
    pub source_app: Option<String>,
    #[serde(default)]
    pub control_origin: SessionControlOrigin,
    pub status: SessionStatus,
    pub status_label: String,
    pub started_at: String,
    pub updated_at: i64,
    pub process_id: Option<u32>,
    pub native_session_id: Option<String>,
    pub working_directory: Option<String>,
    pub permission_profile: PermissionProfile,
    pub pending_permission: Option<PermissionRequest>,
    #[serde(default)]
    pub pending_question: Option<PendingQuestion>,
    #[serde(default)]
    pub last_response: Option<String>,
    #[serde(default)]
    pub results: Vec<SessionResult>,
    #[serde(default)]
    pub activities: Vec<SessionActivity>,
    #[serde(default)]
    pub rate_limits: Vec<AgentRateLimit>,
    /// Why the last refresh could not read the agent's account limits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_limits_error: Option<String>,
    #[serde(default)]
    pub prompt_token_usage: Vec<PromptTokenUsage>,
    /// Native id of the conversation this one was forked from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forked_from: Option<String>,
    /// Set for a session that runs on another computer paired through the Relay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteOrigin>,
    /// The Lume session whose agent started this one from its shell (a test run, a script calling an agent):
    /// it is listed under that session instead of on its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_session_id: Option<String>,
}

/// Where a session from another computer comes from, and what that computer lets this one do with it.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteOrigin {
    pub computer_id: String,
    pub computer: String,
    pub can_prompt: bool,
    pub can_interrupt: bool,
}

/// Process-owned helpers are reported separately from user-facing chats.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InternalService {
    pub id: String,
    pub agent: AgentKind,
    pub label: String,
    pub process_id: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub session_id: String,
    pub agent_label: String,
    pub project: String,
    pub event: String,
    pub summary: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProjectProfile {
    pub label: String,
    pub sound_enabled: bool,
    pub launch_target: Option<String>,
    pub monitor_id: Option<String>,
    pub overlay_x: Option<i32>,
    pub overlay_y: Option<i32>,
    pub permission_mode: Option<AccessMode>,
    pub approval_policy: Option<String>,
    pub whiteboard_layout_id: Option<String>,
    pub preferred_agents: Vec<String>,
}

impl Default for ProjectProfile {
    fn default() -> Self {
        Self {
            label: String::new(),
            sound_enabled: true,
            launch_target: None,
            monitor_id: None,
            overlay_x: None,
            overlay_y: None,
            permission_mode: None,
            approval_policy: None,
            whiteboard_layout_id: None,
            preferred_agents: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhiteboardLayoutTerminal {
    pub agent: AgentKind,
    pub agent_label: String,
    pub project: String,
    pub source: SessionSource,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub group_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhiteboardLayout {
    pub id: String,
    pub name: String,
    pub terminals: Vec<WhiteboardLayoutTerminal>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowRole {
    Planner,
    Implementer,
    Reviewer,
    Tester,
    Researcher,
    #[default]
    Custom,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowRoleContract {
    pub instruction: String,
    pub expected_input: String,
    pub produced_output: String,
    pub completion_condition: String,
}

impl WorkflowRole {
    pub fn default_contract(self) -> WorkflowRoleContract {
        let fields = match self {
            Self::Planner => (
                "You orchestrate this workflow: analyze the objective, constraints, dependencies, and risks, and produce a clear, ordered, actionable plan for the Implementer. Never implement anything yourself: do not edit files or run commands that change the project. Resolve important ambiguities before handing work off.",
                "The objective, relevant context, constraints, and any existing decisions.",
                "An ordered implementation plan with key decisions, dependencies, risks, and validation steps.",
                "The plan is actionable, covers the full requested scope, and clearly identifies any remaining blocker or decision.",
            ),
            Self::Implementer => (
                "Implement the approved objective while preserving the requested scope and the project's existing conventions. Inspect the relevant code before changing it, keep changes focused, and validate the result.",
                "An approved plan or a precise objective, plus the relevant project context and constraints.",
                "Working changes, a concise list of affected files, and the checks or tests performed.",
                "The requested behavior is implemented, relevant validation passes, and no known blocking issue remains.",
            ),
            Self::Reviewer => (
                "Review the proposed work against its objective. Look for correctness issues, regressions, security or privacy risks, missing edge cases, and maintainability problems. Prioritize concrete findings and do not modify the work unless explicitly requested.",
                "The objective, implementation result, changed files, and available validation evidence.",
                "Prioritized findings with evidence and recommended corrections, or an explicit approval when no actionable issue is found.",
                "Every relevant area has been reviewed and each actionable finding has clear evidence and severity.",
            ),
            Self::Tester => (
                "Validate the requested behavior with focused, reproducible checks. Cover the main path, relevant edge cases, and likely regressions. Report failures precisely and avoid changing product behavior unless explicitly requested.",
                "The objective, expected behavior, implementation result, and available test environment.",
                "Executed checks with pass or fail results, reproducible failure details, and remaining coverage gaps.",
                "All planned checks have run and the final status, failures, and untested risks are clearly documented.",
            ),
            Self::Researcher => (
                "Investigate the question using relevant project evidence and authoritative sources when needed. Compare viable alternatives, separate verified facts from inference, and recommend the best-supported direction.",
                "The research question, decision context, constraints, and preferred evidence sources.",
                "Concise findings, compared alternatives, supporting evidence, uncertainties, and a recommendation.",
                "The research question is answered with sufficient evidence and remaining uncertainty is explicitly stated.",
            ),
            Self::Custom => ("", "", "", ""),
        };
        WorkflowRoleContract {
            instruction: fields.0.into(),
            expected_input: fields.1.into(),
            produced_output: fields.2.into(),
            completion_condition: fields.3.into(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowStepDefinition {
    pub id: String,
    pub session_native_id: String,
    pub role: WorkflowRole,
    pub custom_role_label: String,
    pub instruction: String,
    pub expected_input: String,
    pub produced_output: String,
    pub completion_condition: String,
    pub attempt: u16,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowAdvanceMode {
    #[default]
    Manual,
    Automatic,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowContextPolicy {
    Minimal,
    #[default]
    Standard,
    Detailed,
    Custom,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowContextSelection {
    pub response: bool,
    pub files: bool,
    pub checks: bool,
    pub plan: bool,
    pub activity: bool,
    pub diffs: bool,
}

impl Default for WorkflowContextSelection {
    fn default() -> Self {
        Self {
            response: true,
            files: true,
            checks: true,
            plan: false,
            activity: false,
            diffs: false,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowConnectionDefinition {
    pub id: String,
    pub from_step_id: String,
    pub to_step_id: String,
    pub include_response: bool,
    pub include_files: bool,
    pub include_tests: bool,
    pub context_policy: WorkflowContextPolicy,
    pub context_selection: WorkflowContextSelection,
    pub additional_instruction: String,
    pub requires_approval: bool,
    pub advance_mode: WorkflowAdvanceMode,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowGroupDefinition {
    pub id: String,
    pub terminal_group_id: String,
    pub steps: Vec<WorkflowStepDefinition>,
    pub connections: Vec<WorkflowConnectionDefinition>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowSettings {
    pub max_transitions: u16,
    pub max_attempts_per_step: u16,
    pub step_timeout_minutes: u16,
    pub max_context_tokens: u32,
    pub require_approval_for_sensitive_context: bool,
    pub pause_on_rate_limit: bool,
    pub minimum_rate_limit_remaining_percent: u8,
}

impl Default for WorkflowSettings {
    fn default() -> Self {
        Self {
            max_transitions: 10,
            max_attempts_per_step: 2,
            step_timeout_minutes: 30,
            max_context_tokens: 20_000,
            require_approval_for_sensitive_context: true,
            pause_on_rate_limit: true,
            minimum_rate_limit_remaining_percent: 10,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowRunStatus {
    #[default]
    Draft,
    Ready,
    Running,
    WaitingForApproval,
    /// The orchestrator, or a step with no orchestrator above it, asked the user something.
    WaitingForUser,
    Paused,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowStepRunStatus {
    #[default]
    Pending,
    Running,
    Completed,
    Failed,
    Skipped,
    /// The step asked a question and waits for the orchestrator's (or the user's) answer.
    Waiting,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowQuestionRoute {
    /// The question goes to the orchestrator (planner) step.
    #[default]
    ToPlanner,
    /// Nobody in the workflow can answer it: the user has to.
    ToUser,
    /// The orchestrator answered: the answer goes back to the step that asked.
    ToOrigin,
}

/// A doubt raised by a step. It is answered inside the workflow when the orchestrator can, by the user otherwise.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowQuestion {
    /// The step that raised the doubt first.
    pub origin_step_id: String,
    /// The step that receives the next prompt: the orchestrator, the step that asked the user, or the origin.
    pub step_id: String,
    pub route: WorkflowQuestionRoute,
    pub text: String,
    /// The orchestrator's answer on its way back to the origin.
    pub answer: Option<String>,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowStepRun {
    pub step_id: String,
    pub status: WorkflowStepRunStatus,
    pub attempt: u16,
    pub started_at: Option<i64>,
    pub completed_at: Option<i64>,
    pub result_id: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowRun {
    pub id: String,
    pub workflow_id: String,
    pub objective: String,
    pub status: WorkflowRunStatus,
    pub current_step_id: Option<String>,
    pub pending_connection_id: Option<String>,
    pub handoff_approved: bool,
    pub recovering: bool,
    pub transition_count: u16,
    pub steps: Vec<WorkflowStepRun>,
    pub error: Option<String>,
    pub question: Option<WorkflowQuestion>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowHistoryEventKind {
    Started,
    StepStarted,
    StepCompleted,
    HandoffReady,
    HandoffApproved,
    Paused,
    Resumed,
    StepFailed,
    StepRetried,
    StepSkipped,
    SessionReplaced,
    GuardrailPaused,
    QuestionForPlanner,
    QuestionForUser,
    QuestionAnswered,
    Completed,
    Cancelled,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowHistoryEvent {
    pub id: String,
    pub kind: WorkflowHistoryEventKind,
    pub step_id: Option<String>,
    pub connection_id: Option<String>,
    pub summary: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct WorkflowStepHistory {
    pub step_id: String,
    pub session_native_id: String,
    pub role_label: String,
    pub agent_label: String,
    pub session_name: String,
    pub project: String,
    pub response: Option<String>,
    pub files: Vec<String>,
    pub tests: Vec<String>,
    pub captured_at: Option<i64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowHistoryRecord {
    pub run: WorkflowRun,
    pub group: WorkflowGroupDefinition,
    pub events: Vec<WorkflowHistoryEvent>,
    pub steps: Vec<WorkflowStepHistory>,
}

/// Surface colors a person picked for one color mode; a missing one keeps the theme's own.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct SurfacePalette {
    pub canvas: Option<String>,
    pub surface: Option<String>,
    pub sidebar: Option<String>,
}

/// A picture drawn in dots over the backdrop, in the theme's colors, that moves a little.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct LiveWallpaper {
    /// "none" or one of [`LIVE_WALLPAPER_SCENES`].
    pub scene: String,
    /// How strong the picture is, in percent.
    pub strength: u8,
    /// "dots" or "pixels".
    pub texture: String,
    pub motion: bool,
    /// The accent colors lights and flowers; without it everything takes the color of the text.
    pub themed: bool,
    /// The picture shows agents working or waiting for an answer.
    pub reactive: bool,
}

pub const LIVE_WALLPAPER_SCENES: [&str; 10] = [
    "studio", "skyline", "ridge", "coast", "camp", "orbit", "pond", "aurora", "valley", "contours",
];

impl Default for LiveWallpaper {
    fn default() -> Self {
        Self {
            scene: "none".into(),
            strength: 70,
            texture: "dots".into(),
            motion: true,
            themed: true,
            reactive: true,
        }
    }
}

impl LiveWallpaper {
    /// A scene this version does not know (saved by a newer one) turns the wallpaper off; the rest is kept in range.
    pub fn normalize(&mut self) {
        if !LIVE_WALLPAPER_SCENES.contains(&self.scene.as_str()) {
            self.scene = "none".into();
        }
        if self.texture != "pixels" {
            self.texture = "dots".into();
        }
        self.strength = self.strength.clamp(20, 100);
    }
}

/// What sits behind the Workspace chats: a plain color, a gradient, optional effects and a live wallpaper.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Backdrop {
    /// "solid", "linear", "radial" or "mesh".
    pub style: String,
    pub from: Option<String>,
    pub to: Option<String>,
    pub angle: u16,
    pub grain: u8,
    pub vignette: u8,
    pub glow: u8,
    pub live: LiveWallpaper,
}

impl Default for Backdrop {
    fn default() -> Self {
        Self {
            style: "solid".into(),
            from: None,
            to: None,
            angle: 160,
            grain: 0,
            vignette: 0,
            glow: 0,
            live: LiveWallpaper::default(),
        }
    }
}

pub const DARK_BASES: [&str; 6] = ["theme", "backdrop", "graphite", "black", "slate", "custom"];
pub const LIGHT_BASES: [&str; 6] = ["theme", "backdrop", "white", "gray", "beige", "custom"];
pub const PANEL_STYLES: [&str; 3] = ["glass", "floating", "solid"];

impl Preferences {
    /// What a new install starts with: the "Lume" look, the first of `appearanceLooks.ts`. The defaults stay plain, since
    /// they also stand in for what is missing in settings saved by an earlier version, which must not change.
    pub fn first_run() -> Self {
        Self {
            accent_color: Some("#4cc38a".into()),
            dark_base: "graphite".into(),
            light_base: "backdrop".into(),
            backdrop: Backdrop {
                style: "radial".into(),
                from: Some("#0a0d0c".into()),
                to: Some("#17241e".into()),
                angle: 180,
                live: LiveWallpaper { scene: "studio".into(), ..LiveWallpaper::default() },
                ..Backdrop::default()
            },
            ..Self::default()
        }
    }

    /// A panel style this version does not know (saved by a newer one) falls back to glass; the opacity is kept readable.
    pub fn normalize_panels(&mut self) {
        if !PANEL_STYLES.contains(&self.panel_style.as_str()) {
            self.panel_style = "glass".into();
        }
        self.panel_opacity = self.panel_opacity.clamp(40, 100);
    }
}

/// Token and percentage thresholds for context warnings and automatic compaction.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ContextCompactionSettings {
    pub warning_tokens: u32,
    pub auto_compact_enabled: bool,
    pub auto_compact_tokens: u32,
    pub codex_auto_compact_enabled: bool,
    pub codex_auto_compact_percent: u8,
}

impl Default for ContextCompactionSettings {
    fn default() -> Self {
        Self {
            warning_tokens: 150_000,
            auto_compact_enabled: false,
            auto_compact_tokens: 150_000,
            codex_auto_compact_enabled: false,
            codex_auto_compact_percent: 85,
        }
    }
}

/// Single-character composer triggers for mentioning chats, files and slash commands.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ComposerTriggers {
    pub chats: String,
    pub files: String,
    pub commands: String,
}

impl Default for ComposerTriggers {
    fn default() -> Self {
        Self {
            chats: "@".into(),
            files: "#".into(),
            commands: "/".into(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub language: String,
    pub startup_mode: String,
    /// The first-run guide has been seen once; it is not shown again.
    pub onboarding_completed: bool,
    pub dark_mode: Option<bool>,
    pub appearance_theme: String,
    pub accent_color: Option<String>,
    pub accent_opacity: u8,
    /// Surfaces for dark mode: "theme" keeps the tinted theme ones, "backdrop" takes the colors of the background.
    pub dark_base: String,
    /// Surfaces for light mode: "theme" keeps the tinted theme ones, "backdrop" takes the colors of the background.
    pub light_base: String,
    /// Interface font: "default", a bundled id, "system", or "custom:<id>".
    pub ui_font: String,
    /// Code and terminal font, with the same ids as the interface font.
    pub code_font: String,
    /// Interface size in percent (80–140); the chat keeps its own text size.
    pub interface_scale: u8,
    pub workspace_background_color: Option<String>,
    pub workspace_background_opacity: u8,
    pub workspace_light_background_color: Option<String>,
    pub workspace_light_background_opacity: u8,
    pub workspace_dark_background_color: Option<String>,
    pub workspace_dark_background_opacity: u8,
    /// Surface colors for the "custom" neutral base, one set per color mode.
    pub custom_dark_surfaces: SurfacePalette,
    pub custom_light_surfaces: SurfacePalette,
    pub backdrop: Backdrop,
    /// How the panels around the chats are drawn: one of [`PANEL_STYLES`].
    pub panel_style: String,
    /// How opaque translucent panels are, in percent (40–100).
    pub panel_opacity: u8,
    pub sound_enabled: bool,
    pub sound_volume: u8,
    pub popup_notifications_enabled: bool,
    pub autostart: bool,
    /// When Lume stops the computer from sleeping on its own: one of [`crate::keep_awake::MODES`].
    pub keep_awake: String,
    /// Also while running on battery.
    pub keep_awake_on_battery: bool,
    pub mobile_gateway_enabled: bool,
    pub mobile_relay_enabled: bool,
    pub monitor_id: Option<String>,
    pub overlay_x: Option<i32>,
    pub overlay_y: Option<i32>,
    pub show_over_fullscreen: bool,
    pub history_retention_days: u16,
    pub launch_target: String,
    pub project_profiles: HashMap<String, ProjectProfile>,
    pub omp_idle_timeout_minutes: u32,
    pub session_aliases: HashMap<String, String>,
    pub whiteboard_layouts: Vec<WhiteboardLayout>,
    pub workflow_enabled: bool,
    pub workflow_groups: Vec<WorkflowGroupDefinition>,
    pub workflow_settings: WorkflowSettings,
    pub composer_triggers: ComposerTriggers,
    pub confirm_chat_handoffs: bool,
    /// Which Lume mascot the interface draws: "classic" (the pixel dino) or "new" (the blocky one).
    pub mascot: String,
    pub context_compaction: ContextCompactionSettings,
    pub global_shortcut: String,
    pub open_shortcut: String,
    pub new_session_shortcut: String,
    pub whiteboard_shortcut: String,
    pub workspace_shortcut: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: "en".into(),
            startup_mode: "ask".into(),
            onboarding_completed: false,
            dark_mode: None,
            appearance_theme: "lume".into(),
            accent_color: None,
            accent_opacity: 100,
            dark_base: "theme".into(),
            light_base: "theme".into(),
            ui_font: "default".into(),
            code_font: "default".into(),
            interface_scale: 100,
            workspace_background_color: None,
            workspace_background_opacity: 96,
            workspace_light_background_color: None,
            workspace_light_background_opacity: 96,
            workspace_dark_background_color: None,
            workspace_dark_background_opacity: 96,
            custom_dark_surfaces: SurfacePalette::default(),
            custom_light_surfaces: SurfacePalette::default(),
            backdrop: Backdrop::default(),
            panel_style: "glass".into(),
            panel_opacity: 78,
            sound_enabled: true,
            sound_volume: 55,
            popup_notifications_enabled: true,
            autostart: true,
            keep_awake: "off".into(),
            keep_awake_on_battery: false,
            mobile_gateway_enabled: false,
            mobile_relay_enabled: false,
            monitor_id: None,
            overlay_x: None,
            overlay_y: None,
            show_over_fullscreen: false,
            history_retention_days: 30,
            launch_target: "auto".into(),
            project_profiles: HashMap::new(),
            omp_idle_timeout_minutes: 30,
            session_aliases: HashMap::new(),
            whiteboard_layouts: Vec::new(),
            workflow_enabled: false,
            workflow_groups: Vec::new(),
            workflow_settings: WorkflowSettings::default(),
            composer_triggers: ComposerTriggers::default(),
            confirm_chat_handoffs: false,
            mascot: "new".into(),
            context_compaction: ContextCompactionSettings::default(),
            global_shortcut: "Ctrl+Shift+Space".into(),
            open_shortcut: "Ctrl+Alt+Shift+L".into(),
            new_session_shortcut: "Ctrl+Alt+Shift+N".into(),
            whiteboard_shortcut: "Ctrl+Alt+Shift+B".into(),
            workspace_shortcut: "Ctrl+Alt+Shift+W".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HookEventKind {
    SessionStarted,
    Running,
    Activity,
    PermissionRequest,
    QuestionRequest,
    WaitingForInput,
    Completed,
    Failed,
    SessionEnded,
}

pub fn should_notify(event: &HookEventKind, previous: Option<&SessionStatus>) -> bool {
    match event {
        HookEventKind::PermissionRequest => previous != Some(&SessionStatus::PermissionRequired),
        HookEventKind::QuestionRequest => true,
        HookEventKind::Completed => matches!(
            previous,
            Some(SessionStatus::Running | SessionStatus::PermissionRequired)
        ),
        HookEventKind::Failed => previous.is_some() && previous != Some(&SessionStatus::Failed),
        _ => false,
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookEvent {
    pub event: HookEventKind,
    pub session_id: String,
    pub agent: AgentKind,
    pub agent_label: Option<String>,
    #[serde(default)]
    pub session_name: Option<String>,
    pub project: Option<String>,
    pub source: Option<SessionSource>,
    #[serde(default)]
    pub source_app: Option<String>,
    #[serde(default)]
    pub control_origin: SessionControlOrigin,
    pub status_label: Option<String>,
    pub started_at: Option<String>,
    pub process_id: Option<u32>,
    pub native_session_id: Option<String>,
    pub working_directory: Option<String>,
    pub permission_profile: Option<PermissionProfile>,
    pub permission: Option<PermissionRequest>,
    #[serde(default)]
    pub question: Option<PendingQuestion>,
    #[serde(default)]
    pub last_response: Option<String>,
    #[serde(default)]
    pub activity: Option<SessionActivity>,
    #[serde(default)]
    pub activities: Vec<SessionActivity>,
    #[serde(default)]
    pub wait_for_decision: bool,
    /// The conversation of the agent that started this one from its shell, when the hook could tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_native_session_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_live_wallpaper_is_off_until_chosen_and_stays_in_range() {
        let saved: Preferences =
            serde_json::from_str(r##"{"backdrop":{"style":"radial","from":"#04121c"}}"##)
                .expect("a backdrop saved before live wallpapers");
        assert_eq!(saved.backdrop.style, "radial");
        assert_eq!(saved.backdrop.live, LiveWallpaper::default());
        assert_eq!(saved.backdrop.live.scene, "none");

        let mut newer: LiveWallpaper = serde_json::from_str(
            r#"{"scene":"from-a-newer-version","strength":0,"texture":"hexagons","motion":false}"#,
        )
        .expect("a wallpaper this version does not know");
        newer.normalize();
        let expected = LiveWallpaper {
            strength: 20,
            motion: false,
            ..LiveWallpaper::default()
        };
        assert_eq!(newer, expected);

        for scene in LIVE_WALLPAPER_SCENES {
            let mut known = LiveWallpaper {
                scene: scene.into(),
                texture: "pixels".into(),
                ..LiveWallpaper::default()
            };
            let chosen = known.clone();
            known.normalize();
            assert_eq!(known, chosen);
        }
    }

    #[test]
    fn panels_let_the_background_through_unless_told_otherwise() {
        let mut saved: Preferences = serde_json::from_str(r#"{"darkBase":"backdrop"}"#)
            .expect("preferences saved before the panel styles");
        assert_eq!((saved.panel_style.as_str(), saved.panel_opacity), ("glass", 78));
        assert!(DARK_BASES.contains(&saved.dark_base.as_str()));
        assert!(LIGHT_BASES.contains(&saved.light_base.as_str()));

        saved.panel_style = "from-a-newer-version".into();
        saved.panel_opacity = 3;
        saved.normalize_panels();
        assert_eq!((saved.panel_style.as_str(), saved.panel_opacity), ("glass", 40));
        for style in PANEL_STYLES {
            saved.panel_style = style.into();
            saved.normalize_panels();
            assert_eq!(saved.panel_style, style);
        }
    }

    #[test]
    fn notifications_only_fire_on_meaningful_task_transitions() {
        assert!(should_notify(
            &HookEventKind::Completed,
            Some(&SessionStatus::Running)
        ));
        assert!(!should_notify(
            &HookEventKind::Completed,
            Some(&SessionStatus::Completed)
        ));
        assert!(should_notify(
            &HookEventKind::PermissionRequest,
            Some(&SessionStatus::Running)
        ));
        assert!(!should_notify(
            &HookEventKind::PermissionRequest,
            Some(&SessionStatus::PermissionRequired)
        ));
        assert!(!should_notify(&HookEventKind::SessionEnded, None));
    }

    #[test]
    fn full_access_and_auto_review_profiles_approve_automatically() {
        let mut profile = PermissionProfile {
            mode: AccessMode::FullAccess,
            label: "Acesso total".into(),
            approval_policy: "never".into(),
            approvals_reviewer: None,
            can_respond_from_lume: true,
            available_actions: Vec::new(),
        };
        assert!(profile.automatically_approves());

        profile.mode = AccessMode::WorkspaceWrite;
        profile.approvals_reviewer = Some("auto_review".into());
        assert!(profile.automatically_approves());

        profile.approvals_reviewer = None;
        assert!(!profile.automatically_approves());
    }

    #[test]
    fn standard_workflow_roles_have_contracts_but_custom_starts_empty() {
        for role in [
            WorkflowRole::Planner,
            WorkflowRole::Implementer,
            WorkflowRole::Reviewer,
            WorkflowRole::Tester,
            WorkflowRole::Researcher,
        ] {
            let contract = role.default_contract();
            assert!(!contract.instruction.is_empty());
            assert!(!contract.expected_input.is_empty());
            assert!(!contract.produced_output.is_empty());
            assert!(!contract.completion_condition.is_empty());
        }

        let custom = WorkflowRole::Custom.default_contract();
        assert!(custom.instruction.is_empty());
        assert!(custom.expected_input.is_empty());
        assert!(custom.produced_output.is_empty());
        assert!(custom.completion_condition.is_empty());
    }

    #[test]
    fn legacy_workflow_connections_gain_the_standard_context_policy() {
        let connection: WorkflowConnectionDefinition = serde_json::from_value(serde_json::json!({
            "id": "edge-1",
            "fromStepId": "source",
            "toStepId": "target",
            "includeResponse": true,
            "includeFiles": true,
            "includeTests": true
        }))
        .expect("legacy connection");

        assert_eq!(connection.context_policy, WorkflowContextPolicy::Standard);
        assert_eq!(
            connection.context_selection,
            WorkflowContextSelection::default()
        );
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HookResponse {
    pub ok: bool,
    pub action: Option<PermissionAction>,
    #[serde(default)]
    pub question_answers: Option<Vec<QuestionAnswer>>,
    pub message: Option<String>,
}

/// A message match returned by global search across persisted conversation logs.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalMessageHit {
    pub id: String,
    pub thread_key: String,
    pub session_id: Option<String>,
    pub native_session_id: Option<String>,
    pub session_name: Option<String>,
    pub agent: Option<AgentKind>,
    pub project: Option<String>,
    /// "prompt" or "response"
    pub role: String,
    pub excerpt: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduledTaskTarget {
    NewSession,
    ExistingSession,
}

impl Default for ScheduledTaskTarget {
    fn default() -> Self {
        Self::NewSession
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleKind {
    Interval,
    Daily,
    Weekly,
    Once,
}

impl Default for ScheduleKind {
    fn default() -> Self {
        Self::Daily
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ScheduledTask {
    pub id: String,
    pub name: String,
    pub prompt: String,
    pub enabled: bool,
    pub target_kind: ScheduledTaskTarget,
    pub agent: AgentKind,
    pub working_directory: String,
    pub session_id: Option<String>,
    pub schedule_kind: ScheduleKind,
    /// Minutes between runs when `schedule_kind == Interval` (min 5).
    pub interval_minutes: Option<u32>,
    /// Local wall-clock time `"HH:MM"` when `schedule_kind` is `Daily` or `Weekly`.
    pub time_of_day: Option<String>,
    /// ISO weekdays `1` (Mon) .. `7` (Sun) when `schedule_kind == Weekly`.
    pub weekdays: Vec<u8>,
    /// Epoch milliseconds when `schedule_kind == Once`.
    pub run_at: Option<i64>,
    /// The computer's offset from UTC in minutes when this was saved (`east = positive`). Runs follow the
    /// computer's own clock; this is only for older versions that open the same data.
    pub timezone_offset_minutes: i32,
    pub notify_mobile: bool,
    pub notify_desktop: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub last_run_at: Option<i64>,
    pub last_run_status: Option<String>,
    pub last_run_summary: Option<String>,
    pub last_session_id: Option<String>,
    pub next_run_at: Option<i64>,
}

impl Default for ScheduledTask {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            prompt: String::new(),
            enabled: true,
            target_kind: ScheduledTaskTarget::NewSession,
            agent: AgentKind::ClaudeCode,
            working_directory: String::new(),
            session_id: None,
            schedule_kind: ScheduleKind::Daily,
            interval_minutes: Some(60),
            time_of_day: Some("09:00".into()),
            weekdays: vec![1, 2, 3, 4, 5],
            run_at: None,
            timezone_offset_minutes: 0,
            notify_mobile: true,
            notify_desktop: true,
            created_at: 0,
            updated_at: 0,
            last_run_at: None,
            last_run_status: None,
            last_run_summary: None,
            last_session_id: None,
            next_run_at: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledTaskRun {
    pub id: String,
    pub task_id: String,
    pub task_name: String,
    /// "triggered" | "failed"
    pub status: String,
    pub summary: String,
    pub session_id: Option<String>,
    pub started_at: i64,
    pub finished_at: i64,
}
