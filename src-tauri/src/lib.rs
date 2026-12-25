mod acp_bridge;
mod adapters;
mod agent_commands;
mod agent_extensions;
mod agent_mcp;
mod agent_plugins;
mod antigravity_acp;
mod antigravity_stream;
mod browser_server;
mod chat_mentions;
mod claude_control;
mod claude_permissions;
mod claude_session;
mod claude_survivors;
mod cli_installer;
pub mod cli_ui;
mod codex_bridge;
mod codex_cli_identity;
mod codex_daemon_observer;
mod codex_identity_probe;
mod codex_permissions;
mod codex_sessions;
mod command_file_changes;
mod context_builder;
mod control;
mod custom_fonts;
mod desktop_shortcuts;
mod discovery;
pub mod distributed_protocol;
mod domain;
mod event_server;
mod executables;
mod extension_github;
mod http_limits;
mod integrations;
mod keep_awake;
mod launcher;
mod legacy_cli_gateway_cleanup;
#[cfg(target_os = "macos")]
mod macos_process_supervisor;
mod mobile_gateway;
mod mobile_relay;
mod mobile_server;
mod mobile_updates;
mod node_audit;
mod node_auth;
pub mod node_bridge;
pub mod node_client;
mod node_http;
pub mod node_identity;
pub mod node_inventory;
pub mod node_network;
pub mod node_pairing;
pub mod node_relay;
pub mod node_service;
pub mod node_sessions;
mod node_totp;
mod node_totp_secret;
mod note_files;
mod note_previews;
pub mod omp_rpc;
mod omp_sessions;
mod overlay;
mod pair_watch;
mod path_mentions;
mod protocol;
#[allow(dead_code)]
pub mod relay_e2e;
#[allow(dead_code)]
pub mod relay_link;
mod release_notes_window;
mod remote_sessions;
mod repository;
mod scheduler;
mod session_containers;
mod session_environments;
mod session_files;
mod pinch_zoom;
mod shell_terminal;
mod stderr_tail;
mod session_filters;
mod startup_trace;
mod state;
mod store;
mod terminal_windows;
mod tour_card;
mod usage_monitor;
#[cfg(any(target_os = "windows", test))]
mod windows_launcher;
mod workflow_runtime;
mod workspace_windows;

use std::{
    collections::{HashMap, HashSet},
    io::Read,
    sync::Mutex,
};

use domain::{
    AgentKind, AgentSession, GlobalMessageHit, HistoryEntry, HookEvent, HookEventKind,
    PermissionAction, Preferences, PromptAttachmentInput, PromptDelivery, QuestionAnswer,
    ResultNote, ReviewDecision, ReviewDecisionKind, ReviewNote, ScheduledTask, ScheduledTaskRun,
    SessionActivity, SessionControlOrigin, SessionNote, SessionNoteLinks, SessionSource,
    WorkflowRole, WorkflowRoleContract,
};
use integrations::{CompanionStatus, IntegrationDiagnostic, IntegrationKind, IntegrationStatus};
use launcher::LaunchRequest;
use state::AppState;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_opener::OpenerExt;

fn reveal_main_window(app: &AppHandle) {
    if let Some(workspace) = app.get_webview_window("workspace") {
        if workspace.is_visible().unwrap_or(false)
            && app
                .try_state::<workspace_windows::WorkspaceWindows>()
                .is_some_and(|windows| windows.is_ready())
        {
            let _ = workspace.unminimize();
            let _ = workspace.set_focus();
            return;
        }
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command]
async fn open_workspace_window(app: AppHandle) -> Result<(), String> {
    let windows = app
        .state::<workspace_windows::WorkspaceWindows>()
        .inner()
        .clone();
    windows.open(app).await
}

#[tauri::command]
fn workspace_frontend_ready(
    window: tauri::WebviewWindow,
    windows: State<'_, workspace_windows::WorkspaceWindows>,
    boot_id: u64,
) -> Result<(), String> {
    if window.label() != "workspace" {
        return Err("Somente o Workspace pode confirmar seu carregamento".into());
    }
    windows.frontend_ready(boot_id)
}

#[tauri::command]
fn workspace_frontend_failed(
    window: tauri::WebviewWindow,
    windows: State<'_, workspace_windows::WorkspaceWindows>,
    boot_id: u64,
    reason: String,
) -> Result<(), String> {
    if window.label() != "workspace" {
        return Err("Somente o Workspace pode informar uma falha de carregamento".into());
    }
    windows.frontend_failed(boot_id, reason)
}

struct PendingShortcutAction(Mutex<Option<String>>);

#[derive(Default)]
struct ShortcutRegistrationStatus(Mutex<Option<String>>);

#[tauri::command]
fn get_shortcut_registration_error(
    status: State<'_, ShortcutRegistrationStatus>,
) -> Result<Option<String>, String> {
    status
        .0
        .lock()
        .map_err(|_| "Não foi possível ler o estado dos atalhos".to_string())
        .map(|error| error.clone())
}

fn shortcut_action_from_args(args: &[String]) -> Option<&str> {
    (args.get(1).map(String::as_str) == Some("shortcut"))
        .then(|| args.get(2).map(String::as_str))
        .flatten()
        .filter(|action| {
            matches!(
                *action,
                "open" | "palette" | "new-session" | "whiteboard" | "workspace"
            )
        })
}

/// "Go to the Orb" from the launcher's own menu (`lume orb`, see `linux/lume.desktop`).
fn opens_orb_from_args(args: &[String]) -> bool {
    args.get(1).map(String::as_str) == Some("orb")
}

/// Leaves the Workspace and keeps Lume running in the Orb. The window is destroyed rather than closed: a close
/// request only comes from the desktop (its "Quit", the window's keyboard shortcut), and that one quits Lume.
fn go_to_orb(app: &AppHandle) {
    if let Some(workspace) = app.get_webview_window("workspace") {
        // Its `Destroyed` handler brings the Orb back.
        let _ = workspace.destroy();
    } else if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command]
fn return_to_orb(app: AppHandle) {
    go_to_orb(&app);
}

#[tauri::command]
fn take_pending_shortcut_action(
    pending: State<'_, PendingShortcutAction>,
) -> Result<Option<String>, String> {
    pending
        .0
        .lock()
        .map_err(|_| "Não foi possível ler o atalho inicial".to_string())
        .map(|mut action| action.take())
}

fn shortcut_bindings(preferences: &Preferences) -> [(&str, &'static str, &'static str); 5] {
    [
        (&preferences.open_shortcut, "open", "Abrir o Lume"),
        (
            &preferences.global_shortcut,
            "palette",
            "Abrir a paleta de comandos",
        ),
        (
            &preferences.new_session_shortcut,
            "new-session",
            "Abrir uma nova sessão",
        ),
        (
            &preferences.whiteboard_shortcut,
            "whiteboard",
            "Abrir o whiteboard",
        ),
        (
            &preferences.workspace_shortcut,
            "workspace",
            "Abrir o Workspace",
        ),
    ]
}

fn parsed_shortcut_bindings(
    preferences: &Preferences,
) -> Result<Vec<(Shortcut, &'static str, &'static str)>, String> {
    let mut ids = HashSet::new();
    shortcut_bindings(preferences)
        .into_iter()
        .map(|(value, action, label)| {
            let shortcut = value
                .parse::<Shortcut>()
                .map_err(|_| format!("Atalho inválido para {label}: {value}"))?;
            if !ids.insert(shortcut.id()) {
                return Err(format!(
                    "O atalho {value} está atribuído a mais de uma ação"
                ));
            }
            Ok((shortcut, action, label))
        })
        .collect()
}

fn register_global_shortcuts(app: &AppHandle, preferences: &Preferences) -> Result<(), String> {
    let bindings = parsed_shortcut_bindings(preferences)?;
    app.global_shortcut()
        .unregister_all()
        .map_err(|error| error.to_string())?;
    for (shortcut, action, label) in bindings {
        if let Err(error) =
            app.global_shortcut()
                .on_shortcut(shortcut, move |app, _shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    if action == "workspace" {
                        workspace_windows::schedule_open(app);
                    } else {
                        reveal_main_window(app);
                        let _ = app.emit("lume://shortcut", action);
                    }
                })
        {
            let _ = app.global_shortcut().unregister_all();
            return Err(format!("Não foi possível registrar {label}: {error}"));
        }
    }
    Ok(())
}

fn apply_global_shortcuts(app: &AppHandle, preferences: &Preferences) -> Result<(), String> {
    let result = match desktop_shortcuts::configure(preferences) {
        Ok(true) => app
            .global_shortcut()
            .unregister_all()
            .map_err(|error| error.to_string()),
        Ok(false) => register_global_shortcuts(app, preferences),
        Err(desktop_error) => register_global_shortcuts(app, preferences)
            .map_err(|native_error| format!("{native_error}. {desktop_error}")),
    };
    if let Some(status) = app.try_state::<ShortcutRegistrationStatus>() {
        let Ok(mut error) = status.0.lock() else {
            return result;
        };
        let next = result.as_ref().err().cloned();
        if *error != next {
            *error = next.clone();
            drop(error);
            let _ = app.emit("lume://shortcut-registration-error", next);
        }
    }
    result
}

#[tauri::command]
async fn list_sessions(state: State<'_, AppState>) -> Result<Vec<AgentSession>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let sessions = state.bounded_sessions(60);
        let pids = sessions
            .as_ref()
            .map(|sessions| {
                sessions
                    .iter()
                    .filter(|session| session.agent == AgentKind::Codex)
                    .filter_map(|session| session.process_id)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        codex_identity_probe::observe_runtime(
            codex_identity_probe::RuntimeStage::Orb,
            &pids,
            sessions.is_err(),
        );
        sessions
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn list_codex_cli_conversations(
    state: State<'_, AppState>,
    session_id: String,
    query: String,
) -> Result<codex_cli_identity::ConversationChoices, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        state.codex_cli_conversation_choices(&session_id, &query)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn link_codex_cli_conversation(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    process_key: String,
    native_session_id: String,
) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        state.link_codex_cli_conversation(&session_id, &process_key, &native_session_id)
    })
    .await
    .map_err(|error| error.to_string())??;
    protocol::emit_sessions_changed(&app);
    Ok(())
}

#[tauri::command]
async fn rename_session(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    session_id: String,
    name: String,
) -> Result<String, String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    let app_for_emit = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (session, name) = state.session_rename_plan(&session_id, &name)?;
        if session.agent == AgentKind::Codex
            && session.source == SessionSource::Cli
            && session.control_origin == SessionControlOrigin::External
        {
            return Err(
                "Take control of this external CLI before renaming its conversation".into(),
            );
        }
        if session.agent == AgentKind::Codex {
            let thread_id = session.native_session_id.as_deref().ok_or_else(|| {
                "Esta sessão do Codex ainda não informou o ID da thread".to_string()
            })?;
            bridge.set_thread_name(thread_id, &name)?;
        }
        let name = state.rename_session(&session_id, &name)?;
        protocol::emit_sessions_changed(&app_for_emit);
        Ok(name)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn fork_session_from_message(
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    session_id: String,
    turn_id: Option<String>,
    prompt: String,
    response: String,
) -> Result<String, String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let session = state.connected_session(&session_id)?;
        if session.agent != AgentKind::Codex {
            return Err("This agent does not support native conversation forks in Lume yet".into());
        }
        let thread_id = session
            .native_session_id
            .as_deref()
            .ok_or_else(|| "This Codex session has not provided its thread id".to_string())?;
        bridge.fork_thread_at_response(thread_id, turn_id.as_deref(), &prompt, &response)
    })
    .await
    .map_err(|error| format!("Could not complete the conversation fork: {error}"))?
}

#[tauri::command]
async fn get_hub_snapshot(state: State<'_, AppState>) -> Result<protocol::HubSnapshot, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let sessions = state.bounded_sessions(60);
        let pids = sessions
            .as_ref()
            .map(|sessions| {
                sessions
                    .iter()
                    .filter(|session| session.agent == AgentKind::Codex)
                    .filter_map(|session| session.process_id)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        codex_identity_probe::observe_runtime(
            codex_identity_probe::RuntimeStage::Workspace,
            &pids,
            sessions.is_err(),
        );
        Ok(protocol::HubSnapshot::with_activity_limit(sessions?, 60)
            .with_internal_services(state.internal_services()?))
    })
    .await
    .map_err(|error| error.to_string())?
}

/// One session as the snapshot would show it, so a change to one chat does not reserialize every session.
/// None means the caller must reload the whole snapshot.
#[tauri::command]
async fn get_hub_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Option<protocol::HubSession>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        Ok(state.bounded_session(&session_id, 60)?.map(|session| {
            protocol::HubSnapshot::with_activity_limit(vec![session], 60)
                .sessions
                .remove(0)
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn get_session_environments(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<session_environments::EnvironmentSnapshot, String> {
    let mut owners = state.environment_owners()?;
    tauri::async_runtime::spawn_blocking(move || {
        let bridges = app.state::<acp_bridge::AcpBridges>();
        let mut agy = app
            .state::<antigravity_stream::AntigravityStream>()
            .environment_roots();
        agy.extend(bridges.antigravity.environment_roots());
        let opencode = bridges.opencode.environment_roots();
        let grok = bridges.grok.environment_roots();
        for owner in &mut owners {
            if let Some(native_id) = &owner.native_id {
                if owner.agent == AgentKind::ClaudeCode {
                    owner
                        .roots
                        .extend(integrations::claude_registered_pids(native_id));
                }
                let roots = match owner.agent {
                    AgentKind::Antigravity => &agy,
                    AgentKind::OpenCode => &opencode,
                    AgentKind::Grok => &grok,
                    _ => continue,
                };
                owner.roots.extend(
                    roots
                        .iter()
                        .filter(|(id, _)| id == native_id)
                        .map(|(_, pid)| *pid),
                );
            }
        }
        app.state::<session_environments::EnvironmentMonitor>()
            .snapshot(&owners)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn stop_session_environment(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    environment_id: String,
) -> Result<(), String> {
    if !state
        .environment_owners()?
        .iter()
        .any(|owner| owner.session_id == session_id)
    {
        return Err("Esta sessão não está mais aberta no Lume.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<session_environments::EnvironmentMonitor>()
            .stop(&session_id, &environment_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(crate) fn repository_directory(state: &AppState, session_id: &str) -> Result<String, String> {
    let session = state.connected_session(session_id)?;
    let kind = match session.agent {
        AgentKind::Codex => Some(IntegrationKind::Codex),
        AgentKind::ClaudeCode => Some(IntegrationKind::Claude),
        AgentKind::Antigravity => Some(IntegrationKind::Antigravity),
        _ => None,
    };
    // A shared VS Code/CLI process may expose its own cwd until the chat emits
    // an event. Resolve this particular native chat before falling back to it.
    let native_directory = kind.as_ref().and_then(|kind| {
        session
            .native_session_id
            .as_deref()
            .and_then(|id| integrations::native_session_working_directory(kind, id))
    });
    native_directory
        .or(session.working_directory)
        .filter(|path| !path.is_empty())
        .ok_or_else(|| "no_working_directory".into())
}

#[tauri::command]
async fn search_session_paths(
    state: State<'_, AppState>,
    session_id: String,
    query: String,
) -> Result<Vec<path_mentions::PathMention>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if remote_sessions::is_remote(&session_id) {
            return remote_sessions::search_paths(&session_id, &query);
        }
        let directory = repository_directory(&state, &session_id)?;
        path_mentions::search(&directory, &query, 40)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceFileHit {
    directory: String,
    project: String,
    path: String,
    is_directory: bool,
}

#[tauri::command]
async fn search_workspace_files(
    directories: Vec<String>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<WorkspaceFileHit>, String> {
    let limit = limit.unwrap_or(24).clamp(1, 60);
    tauri::async_runtime::spawn_blocking(move || {
        let mut seen_dirs = HashSet::new();
        let mut hits = Vec::new();
        let per_dir = if directories.len() <= 1 {
            limit
        } else {
            (limit / directories.len().max(1)).max(8)
        };
        for dir in directories {
            let trimmed = dir.trim();
            if trimmed.is_empty() || !seen_dirs.insert(trimmed.to_string()) {
                continue;
            }
            let Ok(matches) = path_mentions::search(trimmed, &query, per_dir) else {
                continue;
            };
            let project = std::path::Path::new(trimmed)
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or(trimmed)
                .to_string();
            for item in matches {
                hits.push(WorkspaceFileHit {
                    directory: trimmed.to_string(),
                    project: project.clone(),
                    path: item.path,
                    is_directory: item.is_directory,
                });
            }
            if hits.len() >= limit {
                break;
            }
        }
        hits.truncate(limit);
        Ok(hits)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn open_workspace_file(
    app: AppHandle,
    directory: String,
    relative_path: String,
) -> Result<(), String> {
    let root = std::fs::canonicalize(&directory)
        .map_err(|_| "Project directory is not available".to_string())?;
    let target = std::fs::canonicalize(root.join(&relative_path))
        .map_err(|_| "File no longer exists".to_string())?;
    if !target.starts_with(&root) {
        return Err("Path is outside the project directory".into());
    }
    app.opener()
        .open_path(target.to_string_lossy().as_ref(), None::<&str>)
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn global_search_messages(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<GlobalMessageHit>, String> {
    let state = state.inner().clone();
    let limit = limit.unwrap_or(25).clamp(1, 60);
    tauri::async_runtime::spawn_blocking(move || state.search_messages(&query, limit))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn list_scheduled_tasks(state: State<'_, AppState>) -> Result<Vec<ScheduledTask>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || state.list_scheduled_tasks())
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn save_scheduled_task(
    app: AppHandle,
    state: State<'_, AppState>,
    task: ScheduledTask,
) -> Result<ScheduledTask, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || scheduler::save_task(&app, &state, task))
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn toggle_scheduled_task(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
    enabled: bool,
) -> Result<ScheduledTask, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || scheduler::toggle_task(&app, &state, &task_id, enabled))
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn delete_scheduled_task(
    app: AppHandle,
    state: State<'_, AppState>,
    task_id: String,
) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || scheduler::delete_task(&app, &state, &task_id))
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn run_scheduled_task_now(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    browser: State<'_, browser_server::BrowserControl>,
    scheduler_runtime: State<'_, scheduler::SchedulerRuntime>,
    task_id: String,
) -> Result<ScheduledTaskRun, String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    let browser = browser.inner().clone();
    let scheduler_runtime = scheduler_runtime.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        scheduler_runtime.execute_task(&app, &state, &bridge, &browser, &task_id, true)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn list_scheduled_task_runs(
    state: State<'_, AppState>,
    task_id: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<ScheduledTaskRun>, String> {
    let state = state.inner().clone();
    let limit = limit.unwrap_or(30).clamp(1, 100);
    tauri::async_runtime::spawn_blocking(move || {
        state.list_scheduled_task_runs(task_id.as_deref(), limit)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn get_session_repository(
    state: State<'_, AppState>,
    session_id: String,
    refresh: bool,
) -> Result<repository::RepositorySnapshot, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let directory = repository_directory(&state, &session_id)?;
        repository::snapshot(&directory, refresh)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn get_session_history(
    state: State<'_, AppState>,
    session_id: String,
    skip: usize,
) -> Result<Vec<repository::HistoryCommit>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        repository::history(&repository_directory(&state, &session_id)?, skip)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn get_session_commit(
    state: State<'_, AppState>,
    session_id: String,
    oid: String,
) -> Result<repository::CommitDetail, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        repository::commit_detail(&repository_directory(&state, &session_id)?, &oid)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The folder Git actions run in: this computer's own, never a remote session's.
fn git_directory(state: &AppState, session_id: &str) -> Result<String, String> {
    if state.connected_session(session_id)?.remote.is_some() {
        return Err("desktop_required".into());
    }
    repository_directory(state, session_id)
}

/// True while any agent working in this folder is answering or waiting for an approval; Git must not move files under it.
fn agents_working_in(state: &AppState, directory: &str) -> bool {
    let target = std::path::Path::new(directory).canonicalize().ok();
    state
        .connected_sessions()
        .unwrap_or_default()
        .iter()
        .any(|session| {
            matches!(
                session.status,
                domain::SessionStatus::Running | domain::SessionStatus::PermissionRequired
            ) && session.remote.is_none()
                && session.working_directory.as_deref().is_some_and(|other| {
                    std::path::Path::new(other)
                        .canonicalize()
                        .ok()
                        .is_some_and(|other| {
                            target.as_ref().is_some_and(|target| {
                                other.starts_with(target) || target.starts_with(&other)
                            })
                        })
                })
        })
}

/// A Git action that changes the working tree, run off the main thread and only while no agent is working there.
async fn git_action<T: Send + 'static>(
    state: State<'_, AppState>,
    session_id: String,
    changes_files: bool,
    action: impl FnOnce(&str) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let directory = git_directory(&state, &session_id)?;
        if changes_files && agents_working_in(&state, &directory) {
            return Err("agent_running".into());
        }
        action(&directory)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn get_session_git_tools(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<serde_json::Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let directory = git_directory(&state, &session_id)?;
        Ok(serde_json::json!({
            "stashes": repository::stashes(&directory)?,
            "branches": repository::branches(&directory)?,
            "busy": agents_working_in(&state, &directory),
        }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn git_fetch_session(
    state: State<'_, AppState>,
    session_id: String,
    prune: bool,
) -> Result<repository::RepositorySnapshot, String> {
    git_action(state, session_id, false, move |directory| {
        repository::fetch(directory, prune)
    })
    .await
}

#[tauri::command]
async fn git_rebase_session(
    state: State<'_, AppState>,
    session_id: String,
    onto: String,
) -> Result<repository::RepositorySnapshot, String> {
    git_action(state, session_id, true, move |directory| {
        repository::rebase(directory, &onto)
    })
    .await
}

#[tauri::command]
async fn get_session_author_avatars(
    state: State<'_, AppState>,
    session_id: String,
    authors: Vec<(String, String)>,
) -> Result<std::collections::HashMap<String, String>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        repository::author_avatars(&repository_directory(&state, &session_id)?, &authors)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn git_pull_session(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<repository::RepositorySnapshot, String> {
    git_action(state, session_id, true, |directory| {
        repository::pull(directory)
    })
    .await
}

#[tauri::command]
async fn git_stash_session(
    state: State<'_, AppState>,
    session_id: String,
    message: String,
) -> Result<Vec<repository::StashEntry>, String> {
    git_action(state, session_id, true, move |directory| {
        repository::stash_push(directory, &message)
    })
    .await
}

#[tauri::command]
async fn git_stash_apply_session(
    state: State<'_, AppState>,
    session_id: String,
    oid: String,
    index: usize,
) -> Result<repository::RepositorySnapshot, String> {
    git_action(state, session_id, true, move |directory| {
        repository::stash_apply(directory, &oid, index)
    })
    .await
}

#[tauri::command]
async fn git_stash_drop_session(
    state: State<'_, AppState>,
    session_id: String,
    oid: String,
    index: usize,
) -> Result<Vec<repository::StashEntry>, String> {
    git_action(state, session_id, false, move |directory| {
        repository::stash_drop(directory, &oid, index)
    })
    .await
}

#[tauri::command]
async fn git_switch_session(
    state: State<'_, AppState>,
    session_id: String,
    branch: String,
) -> Result<repository::RepositorySnapshot, String> {
    git_action(state, session_id, true, move |directory| {
        repository::switch_branch(directory, &branch)
    })
    .await
}

#[tauri::command]
async fn get_session_commit_diff(
    state: State<'_, AppState>,
    session_id: String,
    oid: String,
    path: String,
) -> Result<repository::RepositoryDiff, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        repository::commit_diff(&repository_directory(&state, &session_id)?, &oid, &path)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn get_session_repository_diff(
    state: State<'_, AppState>,
    session_id: String,
    path: String,
) -> Result<repository::RepositoryDiff, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let directory = repository_directory(&state, &session_id)?;
        repository::diff(&directory, &path)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn cli_install_plans() -> Result<Vec<cli_installer::InstallPlan>, String> {
    tauri::async_runtime::spawn_blocking(cli_installer::plans)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn check_cli_update(kind: String) -> Result<cli_installer::CliUpdateCheck, String> {
    cli_installer::check_update(&kind).await
}

#[tauri::command]
async fn start_cli_install(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: String,
    method: String,
) -> Result<String, String> {
    if method == "npm-update" {
        let agent = match kind.as_str() {
            "codex" => AgentKind::Codex,
            "claude" => AgentKind::ClaudeCode,
            "gemini" => AgentKind::Gemini,
            "opencode" => AgentKind::OpenCode,
            _ => return Err("Unsupported update method".into()),
        };
        if state.connected_sessions()?.iter().any(|session| {
            session.remote.is_none()
                && session.agent == agent
                && matches!(
                    session.status,
                    domain::SessionStatus::Running | domain::SessionStatus::PermissionRequired
                )
        }) {
            return Err(
                "Conclua ou interrompa as tarefas ativas deste agente antes de atualizar.".into(),
            );
        }
    }
    tauri::async_runtime::spawn_blocking(move || cli_installer::start(&app, &kind, &method))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
fn cancel_cli_install(id: String) -> bool {
    cli_installer::cancel(&id)
}

/// A pull request or issue mentioned in a chat: its status, checks, labels and description.
#[tauri::command]
async fn get_github_reference(
    owner: String,
    repo: String,
    number: u32,
    refresh: bool,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        repository::github_reference(&owner, &repo, number, refresh)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn commit_session_repository(
    state: State<'_, AppState>,
    session_id: String,
    paths: Vec<String>,
    message: String,
) -> Result<repository::CommitOutcome, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let directory = repository_directory(&state, &session_id)?;
        repository::commit(&directory, &paths, &message)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn get_session_github(
    state: State<'_, AppState>,
    session_id: String,
    refresh: bool,
) -> Result<serde_json::Value, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let directory = repository_directory(&state, &session_id)?;
        repository::github_repository(&directory, refresh)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn get_github_account(refresh: bool) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || repository::github_account(refresh))
        .await
        .map_err(|error| error.to_string())?
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceConversationPage {
    activities: Vec<SessionActivity>,
    has_more: bool,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkspacePromptIndexPage {
    prompts: Vec<store::ConversationPromptIndexEntry>,
    has_more: bool,
}

#[tauri::command]
async fn get_workspace_prompt_index_page(
    state: State<'_, AppState>,
    session_id: String,
    before_created_at: Option<i64>,
    before_activity_id: Option<String>,
    query: Option<String>,
) -> Result<WorkspacePromptIndexPage, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let before = before_created_at.zip(before_activity_id.as_deref());
        let (prompts, has_more) =
            state.conversation_prompts_before(&session_id, before, query.as_deref(), 30)?;
        Ok(WorkspacePromptIndexPage { prompts, has_more })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn get_subagent_timeline(
    state: State<'_, AppState>,
    session_id: String,
    activity_id: String,
) -> Result<Vec<SessionActivity>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        subagent_timeline(&state, &session_id, &activity_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// What a subagent did, read from its own thread (Codex and Oh My Pi keep one per subagent; Claude Code keeps a
/// transcript per subagent beside the conversation's own).
pub(crate) fn subagent_timeline(
    state: &AppState,
    session_id: &str,
    activity_id: &str,
) -> Result<Vec<SessionActivity>, String> {
    if session_id.starts_with("claude:") || activity_id.starts_with("claude:") {
        let native_id = state
            .connected_session(session_id)?
            .native_session_id
            .ok_or_else(|| "The Claude conversation has no session id".to_string())?;
        let agent_id = activity_id
            .rsplit_once(":subagent:")
            .map(|(_, agent)| agent.to_string())
            .ok_or_else(|| "This is not a Claude subagent".to_string())?;
        return integrations::claude_subagent_timeline(&native_id, &agent_id);
    }
    if session_id.starts_with("antigravity:")
        || session_id.starts_with("antigravity-stream:")
        || activity_id.starts_with("antigravity:")
    {
        let native_id = state
            .connected_session(session_id)?
            .native_session_id
            .ok_or_else(|| "The Antigravity conversation has no session id".to_string())?;
        return integrations::antigravity_subagent_timeline(&native_id, activity_id);
    }
    if session_id.starts_with("omp:") {
        let (parent_id, child_id) = state.omp_subagent_thread(session_id, activity_id)?;
        return omp_sessions::load_subagent_timeline(&parent_id, &child_id);
    }
    let (parent_thread_id, child_thread_id) =
        state.codex_subagent_thread(session_id, activity_id)?;
    codex_sessions::load_subagent_timeline(&parent_thread_id, &child_thread_id)
}

#[tauri::command]
async fn get_workspace_conversation_page(
    state: State<'_, AppState>,
    session_id: String,
    before_created_at: i64,
    before_activity_id: String,
) -> Result<WorkspaceConversationPage, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (activities, has_more) = state.conversation_activities_before(
            &session_id,
            before_created_at,
            &before_activity_id,
            60,
        )?;
        Ok(WorkspaceConversationPage {
            activities,
            has_more,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn get_terminal_hub_snapshot(
    state: State<'_, AppState>,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
    activity_limit: Option<usize>,
) -> Result<protocol::HubSnapshot, String> {
    let state = state.inner().clone();
    let terminals = terminals.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let terminal = terminals.state(&label)?;
        let activity_limit = activity_limit.unwrap_or(60).max(1);
        let sessions = state.terminal_sessions(activity_limit, |session| {
            session.id == terminal.session_id
                || (terminal.session_native_id.is_some()
                    && terminal.session_native_id == session.native_session_id
                    && terminal.session_agent == session.agent)
                || (terminal.session_process_id.is_some()
                    && terminal.session_process_id == session.process_id
                    && terminal.session_agent == session.agent)
                || (terminal.session_agent == session.agent
                    && terminal.session_source == session.source
                    && terminal.session_project == session.project
                    && terminal.session_working_directory == session.working_directory)
        })?;
        Ok(protocol::HubSnapshot::with_activity_limit(
            sessions,
            activity_limit,
        ))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn begin_mobile_pairing(
    gateway: State<'_, mobile_gateway::MobileGateway>,
    server: State<'_, mobile_server::MobileServer>,
) -> Result<mobile_gateway::PairingOffer, String> {
    let status = server.status();
    if !status.network_reachable && !status.relay_enabled {
        return Err("Ative o acesso pela rede local ou o Relay antes de parear um dispositivo".into());
    }
    let offer = gateway.begin_pairing()?;
    server.notify_pairing_opened();
    Ok(offer)
}

#[tauri::command]
fn get_mobile_gateway_status(
    server: State<'_, mobile_server::MobileServer>,
) -> mobile_server::MobileServerStatus {
    server.status()
}

#[tauri::command]
fn enable_mobile_gateway(
    state: State<'_, AppState>,
    server: State<'_, mobile_server::MobileServer>,
) -> Result<mobile_server::MobileServerStatus, String> {
    let status = server.enable_network()?;
    let mut preferences = state.preferences()?;
    preferences.mobile_gateway_enabled = true;
    if let Err(error) = state.save_preferences(&preferences) {
        let _ = server.disable_network();
        return Err(error);
    }
    Ok(status)
}

#[tauri::command]
fn disable_mobile_gateway(
    state: State<'_, AppState>,
    server: State<'_, mobile_server::MobileServer>,
) -> Result<mobile_server::MobileServerStatus, String> {
    let status = server.disable_network()?;
    let mut preferences = state.preferences()?;
    preferences.mobile_gateway_enabled = false;
    if let Err(error) = state.save_preferences(&preferences) {
        let _ = server.enable_network();
        return Err(error);
    }
    Ok(status)
}

#[tauri::command]
async fn enable_mobile_relay(
    state: State<'_, AppState>,
    server: State<'_, mobile_server::MobileServer>,
) -> Result<mobile_server::MobileServerStatus, String> {
    let state = state.inner().clone();
    let server = server.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let status = server.enable_relay()?;
        let mut preferences = state.preferences()?;
        preferences.mobile_relay_enabled = true;
        if let Err(error) = state.save_preferences(&preferences) {
            let _ = server.disable_relay();
            return Err(error);
        }
        Ok(status)
    })
    .await
    .map_err(|error| format!("Não foi possível ativar o Relay mobile: {error}"))?
}

#[tauri::command]
async fn disable_mobile_relay(
    state: State<'_, AppState>,
    server: State<'_, mobile_server::MobileServer>,
) -> Result<mobile_server::MobileServerStatus, String> {
    let state = state.inner().clone();
    let server = server.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let status = server.disable_relay();
        let mut preferences = state.preferences()?;
        preferences.mobile_relay_enabled = false;
        if let Err(error) = state.save_preferences(&preferences) {
            let _ = server.enable_relay();
            return Err(error);
        }
        Ok(status)
    })
    .await
    .map_err(|error| format!("Não foi possível desativar o Relay mobile: {error}"))?
}

#[tauri::command]
fn list_paired_devices(
    state: State<'_, AppState>,
    gateway: State<'_, mobile_gateway::MobileGateway>,
) -> Result<Vec<domain::PairedDevice>, String> {
    gateway.devices(state.inner())
}

#[tauri::command]
fn revoke_paired_device(
    state: State<'_, AppState>,
    gateway: State<'_, mobile_gateway::MobileGateway>,
    server: State<'_, mobile_server::MobileServer>,
    id: String,
) -> Result<bool, String> {
    let relay_key = state.mobile_device_relay_key(&id).ok().flatten();
    let revoked = gateway.revoke(state.inner(), &id)?;
    if revoked {
        server.revoke_device_relay_key(&id, relay_key);
    }
    Ok(revoked)
}

#[tauri::command]
fn set_paired_device_scopes(
    state: State<'_, AppState>,
    gateway: State<'_, mobile_gateway::MobileGateway>,
    id: String,
    scopes: Vec<domain::MobileScope>,
) -> Result<bool, String> {
    gateway.set_scopes(state.inner(), &id, scopes)
}

#[tauri::command]
async fn execute_hub_command(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    browser: State<'_, browser_server::BrowserControl>,
    workflow_runtime: State<'_, workflow_runtime::WorkflowRuntime>,
    request: protocol::HubCommandRequest,
) -> Result<protocol::HubCommandResponse, String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    let browser = browser.inner().clone();
    let workflow_runtime = workflow_runtime.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::execute_hub_command(&app, &state, &bridge, &browser, &workflow_runtime, request)
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
async fn resolve_permission(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    permission_id: String,
    action: PermissionAction,
) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let session = state.connected_session(&session_id)?;
        if session.agent == AgentKind::Omp
            && session.control_origin == domain::SessionControlOrigin::Lume
        {
            app.state::<omp_rpc::OmpRpc>()
                .answer_approval(&session_id, &permission_id, action)?;
        }
        let result = control::resolve_permission(&state, &session_id, &permission_id, action);
        // A request already answered elsewhere, expired or cleared by a new turn leaves the chat showing a card
        // for nothing; sending the sessions again is what makes that card go away.
        if result.as_ref().is_err_and(|error| control::is_stale_permission_error(error)) {
            protocol::emit_sessions_changed(&app);
        }
        result
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn resolve_question(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    question_id: String,
    answers: Vec<QuestionAnswer>,
) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let session = state.connected_session(&session_id)?;
        if session.agent == AgentKind::Omp
            && session.control_origin == domain::SessionControlOrigin::Lume
        {
            app.state::<omp_rpc::OmpRpc>()
                .answer_question(&session_id, &question_id, &answers)?;
        }
        // Antigravity reads the reply to its question from the next message.
        let antigravity_answer = (session.agent == AgentKind::Antigravity
            && session.control_origin == domain::SessionControlOrigin::Lume
            && question_id.starts_with("agy-question:"))
        .then(|| {
            session
                .pending_question
                .as_ref()
                .filter(|question| question.id == question_id)
                .map(|question| antigravity_acp::answer_prompt(question, &answers))
        })
        .flatten()
        .filter(|answer| !answer.trim().is_empty());
        control::resolve_question(&state, &session_id, &question_id, answers)?;
        if let (Some(answer), Some(native_id), Some(cwd)) = (
            antigravity_answer,
            session.native_session_id.as_deref(),
            session.working_directory.as_deref(),
        ) {
            state.record_prompt_activity(&session_id, &answer, Vec::new())?;
            app.state::<acp_bridge::AcpBridges>()
                .antigravity
                .prompt_when_idle(native_id, cwd, answer);
        }
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn open_session_source(
    state: State<'_, AppState>,
    browser: State<'_, browser_server::BrowserControl>,
    session_id: String,
) -> Result<(), String> {
    let state = state.inner().clone();
    let browser = browser.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::open_session_source(&state, &browser, &session_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn submit_prompt(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    browser: State<'_, browser_server::BrowserControl>,
    session_id: String,
    prompt: String,
    attachments: Vec<PromptAttachmentInput>,
    delivery: Option<PromptDelivery>,
) -> Result<(), String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    let browser = browser.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::submit_prompt(
            &app,
            &state,
            &bridge,
            &browser,
            &session_id,
            &prompt,
            attachments,
            delivery.unwrap_or_default(),
            true,
        )
    })
    .await
    .map_err(|error| format!("Could not complete the prompt submission task: {error}"))?
}

#[tauri::command]
async fn read_local_image_data_url(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || control::local_image_data_url(&path))
        .await
        .map_err(|error| error.to_string())?
}

/// The image an agent created or changed, for the preview in the chat.
#[tauri::command]
async fn read_changed_image_data_url(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || control::changed_image_data_url(&path))
        .await
        .map_err(|error| error.to_string())?
}

/// Opens a file the agent cited, in the default app, if it is a plain file inside the session's folder.
#[tauri::command]
async fn open_session_file(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    path: String,
) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let session = state.connected_session(&session_id)?;
        let file = session_files::openable_file(
            session.working_directory.as_deref().unwrap_or_default(),
            &path,
        )?;
        // Windows canonical paths carry a `\\?\` prefix that the shell does not always accept.
        let file = file.to_string_lossy();
        let file = file.strip_prefix(r"\\?\").unwrap_or(&file).to_string();
        // With VS Code installed, a file opens there at the line the agent named; pictures, videos and
        // sound open in the system's viewer or player.
        if !session_files::is_media(std::path::Path::new(&file)) && crate::executables::available("code") {
            let target = match session_files::position(&path) {
                Some(position) => format!("{file}:{position}"),
                None => file.clone(),
            };
            if let Ok(mut command) = crate::executables::command("code") {
                #[cfg(target_os = "windows")]
                {
                    use std::os::windows::process::CommandExt;
                    command.creation_flags(0x0800_0000);
                }
                if command.arg("--goto").arg(&target).spawn().is_ok() {
                    return Ok(());
                }
            }
        }
        app.opener()
            .open_path(&file, None::<String>)
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Saves a file from an agent's response where the person chooses in the system's save dialog. The dialog is
/// opened here, not by the page, so a page cannot pick the destination and overwrite a file by itself.
#[tauri::command]
async fn save_response_file(app: AppHandle, source_path: String) -> Result<bool, String> {
    use tauri_plugin_dialog::DialogExt;
    let source = std::fs::canonicalize(source_path)
        .map_err(|_| "The response file no longer exists".to_string())?;
    if !source.is_file() {
        return Err("The response attachment is not a file".into());
    }
    let name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let chosen = tauri::async_runtime::spawn_blocking(move || {
        app.dialog().file().set_file_name(name).blocking_save_file()
    })
    .await
    .map_err(|error| error.to_string())?;
    let Some(destination) = chosen else {
        return Ok(false);
    };
    let destination = destination
        .into_path()
        .map_err(|_| "Choose a valid destination for the file".to_string())?;
    if destination.as_os_str().is_empty() || destination.is_dir() {
        return Err("Choose a valid destination for the file".into());
    }
    std::fs::copy(source, destination)
        .map(|_| true)
        .map_err(|error| format!("Could not save the response file: {error}"))
}

#[tauri::command]
fn set_terminal_file_dialog_active(
    app: AppHandle,
    state: State<'_, AppState>,
    label: String,
    active: bool,
) -> Result<(), String> {
    if !label.starts_with("terminal-") {
        return Err("A janela informada não é um terminal do Lume".into());
    }
    app.get_webview_window(&label)
        .ok_or_else(|| "Mini terminal não encontrado".to_string())?;
    set_native_file_dialog_windows(&app, state.inner(), active)
}

#[tauri::command]
fn set_native_file_dialog_active(
    app: AppHandle,
    state: State<'_, AppState>,
    active: bool,
) -> Result<(), String> {
    set_native_file_dialog_windows(&app, state.inner(), active)
}

fn set_native_file_dialog_windows(
    app: &AppHandle,
    state: &AppState,
    active: bool,
) -> Result<(), String> {
    let show_over_fullscreen = state.preferences()?.show_over_fullscreen;
    if !overlay::set_native_dialog_active(active) {
        return Ok(());
    }
    let mut updated = 0usize;
    let mut first_error = None;
    for (window_label, window) in app.webview_windows() {
        if !overlay::is_overlay_window_label(&window_label) {
            continue;
        }
        match overlay::set_file_dialog_active(&window, active, show_over_fullscreen) {
            Ok(()) => updated += 1,
            Err(error) if first_error.is_none() => first_error = Some(error),
            Err(_) => {}
        }
    }
    if updated > 0 {
        Ok(())
    } else if active {
        // Balance the reference count when no overlay could be lowered.
        let _ = overlay::set_native_dialog_active(false);
        Err(first_error.unwrap_or_else(|| "No Lume overlay window was available".into()))
    } else {
        Err(first_error.unwrap_or_else(|| "No Lume overlay window was available".into()))
    }
}

#[tauri::command]
async fn refresh_agent_rate_limits(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    agent: AgentKind,
) -> Result<(), String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    tauri::async_runtime::spawn_blocking(move || match agent {
        AgentKind::Codex => bridge.refresh_rate_limits(&state, &app),
        AgentKind::ClaudeCode => {
            refresh_claude_rate_limits(app, state);
            Ok(())
        }
        AgentKind::Antigravity => {
            refresh_antigravity_rate_limits(app, state);
            Ok(())
        }
        _ => Ok(()),
    })
    .await
    .map_err(|error| error.to_string())?
}

fn refresh_antigravity_rate_limits(app: AppHandle, state: AppState) {
    static REFRESHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if REFRESHING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        struct Release;
        impl Drop for Release {
            fn drop(&mut self) {
                REFRESHING.store(false, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let _release = Release;
        match antigravity_stream::fetch_rate_limits() {
            Ok(limits) => {
                let _ = usage_monitor::publish(&app, &state, AgentKind::Antigravity, limits);
            }
            Err(error) => {
                eprintln!("Antigravity usage: {error}");
                let _ = usage_monitor::publish_error(&app, &state, AgentKind::Antigravity, error);
            }
        }
    });
}

fn refresh_claude_rate_limits(app: AppHandle, state: AppState) {
    // A probe is a `claude` process too; starting one while a prompt starts can collide on the token refresh.
    // The process that runs the prompt can be asked instead, so the usage still follows a running task.
    let prompt_in_flight = launcher::claude_prompt_in_flight();
    static REFRESHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if REFRESHING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        // Released even if the probe panics, so later refreshes are not skipped forever.
        struct Release;
        impl Drop for Release {
            fn drop(&mut self) {
                REFRESHING.store(false, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let _release = Release;
        // A process Lume already keeps answers faster and cheaper than a new one, and is the only
        // answer while a message is in flight.
        match claude_session::usage_from_live() {
            Some(Ok(usage)) => match claude_control::rate_limits(&usage) {
                Ok(limits) => {
                    let _ = usage_monitor::publish(&app, &state, AgentKind::ClaudeCode, limits);
                    return;
                }
                Err(error) => {
                    eprintln!("Claude Code usage (live process): {error}");
                    if prompt_in_flight {
                        return;
                    }
                }
            },
            // A failed live read keeps the last values: a banner in the middle of a task says nothing true.
            Some(Err(error)) => {
                eprintln!("Claude Code usage (live process): {error}");
                if prompt_in_flight {
                    return;
                }
            }
            None if prompt_in_flight => return,
            None => {}
        }
        let working_directory = std::env::temp_dir().to_string_lossy().into_owned();
        match claude_control::usage(&working_directory) {
            Ok(limits) => {
                let _ = usage_monitor::publish(&app, &state, AgentKind::ClaudeCode, limits);
            }
            Err(error) => {
                eprintln!("Claude Code usage: {error}");
                let _ = usage_monitor::publish_error(&app, &state, AgentKind::ClaudeCode, error);
            }
        }
    });
}

#[tauri::command]
async fn terminate_session(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    session_id: String,
) -> Result<(), String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::terminate_session(&app, &state, &bridge, &session_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn take_control_session(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    browser: State<'_, browser_server::BrowserControl>,
    session_id: String,
    prompt: Option<String>,
    attachments: Option<Vec<PromptAttachmentInput>>,
    force: Option<bool>,
) -> Result<(), String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    let browser = browser.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let controlled_session_id =
            control::take_control_session(&app, &state, &bridge, &session_id, force.unwrap_or(false))?;
        let prompt = prompt.unwrap_or_default();
        let attachments = attachments.unwrap_or_default();
        if !prompt.trim().is_empty() || !attachments.is_empty() {
            if let Err(error) = control::submit_prompt(
                &app,
                &state,
                &bridge,
                &browser,
                &controlled_session_id,
                &prompt,
                attachments,
                PromptDelivery::NewTurn,
                true,
            ) {
                protocol::emit_sessions_changed(&app);
                return Err(format!(
                    "Control was transferred to Lume, but prompt delivery could not be confirmed: {error}. Your draft was kept; check the session activity before resending."
                ));
            }
        }
        protocol::emit_sessions_changed(&app);
        Ok(())
    })
    .await
    .map_err(|error| format!("Could not complete the session takeover task: {error}"))?
}

#[tauri::command]
async fn cancel_external_writer_attempt(
    state: State<'_, AppState>,
    session_id: String,
    process_id: u32,
    native_session_id: String,
) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::cancel_external_writer_attempt(&state, &session_id, process_id, &native_session_id)
    })
    .await
    .map_err(|error| format!("Could not close the conflicting CLI: {error}"))?
}

#[tauri::command]
fn list_external_writer_conflicts(
    state: State<'_, AppState>,
) -> Result<Vec<state::ExternalWriterConflict>, String> {
    state.list_external_writer_conflicts()
}

#[tauri::command]
async fn fork_codex_thread(
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    session_id: String,
) -> Result<String, String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::fork_codex_thread(&state, &bridge, &session_id)
    })
    .await
    .map_err(|error| format!("Could not fork the Codex conversation: {error}"))?
}

#[tauri::command]
async fn interrupt_prompt(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    session_id: String,
) -> Result<(), String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::interrupt_prompt(&app, &state, &bridge, &session_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn get_session_collaboration_mode(
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    session_id: String,
) -> Result<String, String> {
    control::session_collaboration_mode(state.inner(), bridge.inner(), &session_id)
}

#[tauri::command]
fn set_session_collaboration_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    session_id: String,
    mode: String,
) -> Result<String, String> {
    control::set_session_collaboration_mode(&app, state.inner(), bridge.inner(), &session_id, &mode)
}

#[tauri::command]
fn start_shell_command(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    command: String,
    cols: u16,
    rows: u16,
) -> Result<String, String> {
    shell_terminal::start(&app, state.inner(), &session_id, &command, cols, rows)
}

#[tauri::command]
fn write_shell_command(id: String, data: String) -> Result<(), String> {
    shell_terminal::write(&id, &data)
}

#[tauri::command]
fn resize_shell_command(id: String, cols: u16, rows: u16) -> Result<(), String> {
    shell_terminal::resize(&id, cols, rows)
}

#[tauri::command]
fn stop_shell_command(id: String) -> Result<(), String> {
    shell_terminal::stop(&id)
}

#[tauri::command]
async fn list_agent_extensions(
    project: Option<String>,
) -> Result<Vec<agent_extensions::AgentExtensions>, String> {
    tauri::async_runtime::spawn_blocking(move || agent_extensions::list(project.as_deref()))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn get_extension_github_stars(
    repositories: Vec<String>,
) -> Vec<extension_github::RepositoryStars> {
    extension_github::stars(repositories).await
}

#[tauri::command]
async fn list_extension_catalog(
    agent: String,
    refresh: bool,
) -> Result<Vec<agent_extensions::CatalogPlugin>, String> {
    tauri::async_runtime::spawn_blocking(move || agent_extensions::catalog(&agent, refresh))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn manage_agent_plugin(
    agent: String,
    action: String,
    plugin: String,
    accept_command: Option<String>,
) -> Result<agent_extensions::PluginActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        agent_extensions::manage_plugin(&agent, &action, &plugin, accept_command.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn read_extension_file(path: String, project: Option<String>) -> Result<String, String> {
    agent_extensions::read_file(&path, project.as_deref())
}

#[tauri::command]
fn reveal_extension_path(
    app: AppHandle,
    path: String,
    project: Option<String>,
) -> Result<(), String> {
    // The same folders a preview may read; anything else is not Lume's to open.
    agent_extensions::read_file(&path, project.as_deref())?;
    app.opener()
        .reveal_item_in_dir(&path)
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn list_session_mcp_servers(
    state: State<'_, AppState>,
    session_id: String,
    probe: bool,
) -> Result<Vec<agent_mcp::McpServer>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if remote_sessions::is_remote(&session_id) {
            return remote_sessions::list_mcp_servers(&session_id, probe);
        }
        let session = state.connected_session(&session_id)?;
        agent_mcp::servers_for(&session.agent, session.working_directory.as_deref(), probe)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn list_agent_mcp_servers(
    agent: String,
    cwd: Option<String>,
    probe: bool,
) -> Result<Vec<agent_mcp::McpServer>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        agent_mcp::servers_for_agent_id(&agent, cwd.as_deref(), probe)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn start_mcp_login(
    app: AppHandle,
    agent: String,
    server_name: String,
    cwd: Option<String>,
    session_id: Option<String>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(id) = session_id.as_deref().filter(|id| remote_sessions::is_remote(id)) {
            return remote_sessions::start_mcp_login(id, &server_name);
        }
        agent_mcp::start_mcp_login(app, agent, server_name, cwd)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn cancel_mcp_login(login_id: String) -> bool {
    agent_mcp::cancel_mcp_login(&login_id)
}

#[tauri::command]
async fn logout_mcp_server(
    app: AppHandle,
    agent: String,
    server_name: String,
    cwd: Option<String>,
    session_id: Option<String>,
) -> Result<agent_mcp::McpActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(id) = session_id.as_deref().filter(|id| remote_sessions::is_remote(id)) {
            return remote_sessions::logout_mcp_server(id, &server_name);
        }
        agent_mcp::logout_mcp_server(&app, &agent, &server_name, cwd.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn add_mcp_server(
    app: AppHandle,
    request: agent_mcp::McpAddRequest,
) -> Result<agent_mcp::McpActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || agent_mcp::add_mcp_server(&app, &request))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn remove_mcp_server(
    app: AppHandle,
    agent: String,
    server_name: String,
    scope: Option<String>,
    cwd: Option<String>,
) -> Result<agent_mcp::McpActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        agent_mcp::remove_mcp_server(&app, &agent, &server_name, scope.as_deref(), cwd.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn toggle_mcp_server(
    app: AppHandle,
    agent: String,
    server_name: String,
    enabled: bool,
    cwd: Option<String>,
    session_id: Option<String>,
) -> Result<agent_mcp::McpActionResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(id) = session_id.as_deref().filter(|id| remote_sessions::is_remote(id)) {
            return remote_sessions::toggle_mcp_server(id, &server_name, enabled);
        }
        agent_mcp::toggle_mcp_server(&app, &agent, &server_name, enabled, cwd.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn list_session_slash_commands(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    session_id: String,
) -> Result<Vec<agent_commands::AgentSlashCommand>, String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::session_slash_commands(&app, &state, &bridge, &session_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn get_session_model_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    session_id: String,
) -> Result<codex_bridge::CodexThreadModelSettings, String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::session_model_settings(&app, &state, &bridge, &session_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn set_session_model_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    session_id: String,
    model: String,
    effort: String,
) -> Result<codex_bridge::CodexThreadModelSettings, String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::set_session_model_settings(&app, &state, &bridge, &session_id, &model, &effort)
    })
    .await
    .map_err(|error| error.to_string())?
}
#[tauri::command]
async fn compact_session(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    browser: State<'_, browser_server::BrowserControl>,
    session_id: String,
) -> Result<(), String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    let browser = browser.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::compact_session(&app, &state, &bridge, &browser, &session_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn steer_omp_subagent(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    activity_id: String,
    message: String,
) -> Result<(), String> {
    let session = state.connected_session(&session_id)?;
    if session.agent != domain::AgentKind::Omp
        || session.control_origin != domain::SessionControlOrigin::Lume
    {
        return Err("Only Lume-controlled Oh My Pi sessions can message subagents".into());
    }
    let (_, subagent_id) = state.omp_subagent_thread(&session_id, &activity_id)?;
    app.state::<omp_rpc::OmpRpc>().command(
        &session_id,
        "steer_subagent",
        serde_json::json!({"subagentId":subagent_id,"message":message}),
    )?;
    Ok(())
}

#[tauri::command]
async fn set_session_agent_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    mode: String,
) -> Result<codex_bridge::CodexThreadModelSettings, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::set_session_agent_mode(&app, &state, &session_id, &mode)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn set_session_fast_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    session_id: String,
    enabled: bool,
) -> Result<bool, String> {
    control::set_session_fast_mode(&app, state.inner(), bridge.inner(), &session_id, enabled)
}

#[tauri::command]
fn get_session_fast_mode(
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    session_id: String,
) -> Result<bool, String> {
    control::session_fast_mode(state.inner(), bridge.inner(), &session_id)
}

// Both may start a short Claude probe, so they stay off the main thread.
#[tauri::command]
async fn get_claude_session_model_settings(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<claude_control::ClaudeModelSettings, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::claude_session_model_settings(&state, &session_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn set_claude_session_model_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    model: Option<String>,
    effort: Option<String>,
) -> Result<claude_control::ClaudeModelSettings, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::set_claude_session_model_settings(
            &app,
            &state,
            &session_id,
            model.as_deref(),
            effort.as_deref(),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn get_session_permission_mode(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<domain::PermissionSettings, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::session_permission_settings(&state, &session_id)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn set_session_permission_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    mode: String,
) -> Result<domain::PermissionSettings, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        control::set_session_permission_mode(&app, &state, &session_id, &mode)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn steer_queued_prompt(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    session_id: String,
    activity_id: String,
) -> Result<(), String> {
    control::steer_queued_prompt(
        &app,
        state.inner(),
        bridge.inner(),
        &session_id,
        &activity_id,
    )
}

#[tauri::command]
fn list_history(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<HistoryEntry>, String> {
    state.history(limit.unwrap_or(50))
}

#[tauri::command]
fn list_workflow_history(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<domain::WorkflowHistoryRecord>, String> {
    state.workflow_history(limit.unwrap_or(50))
}

#[tauri::command]
fn list_result_notes(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<ResultNote>, String> {
    state.result_notes(limit.unwrap_or(100))
}

#[tauri::command]
fn save_result_note(
    state: State<'_, AppState>,
    session_id: String,
    result_id: String,
    title: String,
) -> Result<ResultNote, String> {
    state.save_result_note(&session_id, &result_id, &title)
}

#[tauri::command]
fn delete_result_note(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.delete_result_note(&id)
}

#[tauri::command]
fn list_review_notes(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<ReviewNote>, String> {
    state.review_notes(&session_id)
}

#[tauri::command]
fn save_review_note(
    state: State<'_, AppState>,
    session_id: String,
    result_id: String,
    body: String,
) -> Result<ReviewNote, String> {
    state.save_review_note(&session_id, &result_id, &body)
}

#[tauri::command]
fn delete_review_note(
    state: State<'_, AppState>,
    session_id: String,
    result_id: String,
) -> Result<(), String> {
    state.delete_review_note(&session_id, &result_id)
}

#[tauri::command]
fn list_review_decisions(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<ReviewDecision>, String> {
    state.review_decisions(&session_id)
}

#[tauri::command]
fn set_review_decision(
    state: State<'_, AppState>,
    session_id: String,
    result_id: String,
    decision: ReviewDecisionKind,
    note: Option<String>,
) -> Result<ReviewDecision, String> {
    state.set_review_decision(&session_id, &result_id, decision, note.as_deref())
}

#[tauri::command]
fn list_session_notes(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<SessionNote>, String> {
    state.session_notes(&session_id)
}

#[tauri::command]
async fn list_notes(
    state: State<'_, AppState>,
    project: Option<String>,
    query: Option<String>,
    kind: Option<String>,
    session_id: Option<String>,
) -> Result<Vec<SessionNote>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Some(id) = session_id.as_deref().filter(|id| remote_sessions::is_remote(id)) {
            return remote_sessions::list_notes(id, query.as_deref());
        }
        state.list_notes(project.as_deref(), query.as_deref(), kind.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn save_session_note(
    app: AppHandle,
    state: State<'_, AppState>,
    session_id: Option<String>,
    note_id: Option<String>,
    title: String,
    body: String,
    kind: String,
    pinned: bool,
    links: Option<SessionNoteLinks>,
    expected_revision: Option<String>,
) -> Result<SessionNote, String> {
    let saved = state.save_session_note(
        session_id.as_deref(),
        note_id.as_deref(),
        &title,
        &body,
        &kind,
        pinned,
        links.unwrap_or_default(),
        expected_revision.as_deref(),
    )?;
    protocol::emit_notes_changed(&app);
    Ok(saved)
}

/// Opens the folder of a project's note files (or of every note) in the system's file manager.
#[tauri::command]
fn open_notes_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    project: Option<String>,
) -> Result<(), String> {
    let folder = state.notes_folder(project.as_deref())?;
    app.opener()
        .open_path(folder.to_string_lossy(), None::<String>)
        .map_err(|error| error.to_string())
}

/// The redacted notes block to append to a prompt, kept within `budget` bytes.
#[tauri::command]
fn prepare_attached_notes(
    state: State<'_, AppState>,
    note_ids: Vec<String>,
    budget: usize,
) -> Result<state::AttachedNotes, String> {
    state.attached_notes_transport(&note_ids, budget)
}

#[tauri::command]
async fn prepare_chat_mentions(
    state: State<'_, AppState>,
    runtime: State<'_, chat_mentions::ChatHandoffRuntime>,
    source_session_id: String,
    mentions: Vec<chat_mentions::ChatMentionInput>,
    budget: usize,
) -> Result<chat_mentions::PreparedChatMentions, String> {
    let state = state.inner().clone();
    let runtime = runtime.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        runtime.prepare_mentions(&state, &source_session_id, &mentions, budget)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn send_chat_handoff(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    browser: State<'_, browser_server::BrowserControl>,
    runtime: State<'_, chat_mentions::ChatHandoffRuntime>,
    source_session_id: String,
    target_session_id: String,
    instruction: String,
    include_context: Option<bool>,
) -> Result<chat_mentions::ChatHandoffRecord, String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    let browser = browser.inner().clone();
    let runtime = runtime.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        runtime.send_direct(
            &app,
            &state,
            &bridge,
            &browser,
            &source_session_id,
            &target_session_id,
            &instruction,
            include_context.unwrap_or(true),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn confirm_chat_handoff(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    browser: State<'_, browser_server::BrowserControl>,
    runtime: State<'_, chat_mentions::ChatHandoffRuntime>,
    handoff_id: String,
    instruction: Option<String>,
) -> Result<chat_mentions::ChatHandoffRecord, String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    let browser = browser.inner().clone();
    let runtime = runtime.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        runtime.confirm_record(
            &app,
            &state,
            &bridge,
            &browser,
            &handoff_id,
            instruction.as_deref(),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn dismiss_chat_handoff(
    app: AppHandle,
    runtime: State<'_, chat_mentions::ChatHandoffRuntime>,
    handoff_id: String,
) -> Result<chat_mentions::ChatHandoffRecord, String> {
    runtime.dismiss_record(&app, &handoff_id)
}

#[tauri::command]
fn list_chat_handoffs(
    runtime: State<'_, chat_mentions::ChatHandoffRuntime>,
    session_id: Option<String>,
) -> Vec<chat_mentions::ChatHandoffRecord> {
    runtime.list_records(session_id.as_deref())
}

#[tauri::command]
fn delete_session_note(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.delete_session_note(&id)?;
    protocol::emit_notes_changed(&app);
    Ok(())
}

#[tauri::command]
async fn get_preferences(state: State<'_, AppState>) -> Result<Preferences, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || state.preferences())
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn discover_lume_nodes() -> Result<Vec<node_client::DiscoveredNode>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        node_client::discover(std::time::Duration::from_secs(2))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn pair_lume_node(pairing_uri: String) -> Result<node_client::RemoteNode, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let directory = node_service::default_state_directory()?;
        node_client::pair(&directory, &pairing_uri, std::time::Duration::from_secs(3))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn list_remote_lume_nodes() -> Result<Vec<node_client::RemoteNode>, String> {
    node_client::remotes(&node_service::default_state_directory()?)
}

#[tauri::command]
async fn get_remote_lume_node_health(node_id: String) -> Result<node_service::NodeHealth, String> {
    tauri::async_runtime::spawn_blocking(move || {
        node_client::remote_health(
            &node_service::default_state_directory()?,
            &node_id,
            std::time::Duration::from_secs(2),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn get_remote_lume_node_inventory(
    node_id: String,
) -> Result<node_inventory::NodeInventory, String> {
    tauri::async_runtime::spawn_blocking(move || {
        node_client::remote_inventory(
            &node_service::default_state_directory()?,
            &node_id,
            std::time::Duration::from_secs(2),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn request_lume_node_pairing(
    node: node_client::DiscoveredNode,
) -> Result<node_client::PairingRequestHandle, String> {
    tauri::async_runtime::spawn_blocking(move || {
        node_client::request_pairing(&node_service::default_state_directory()?, &node)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn check_lume_node_pairing(
    node: node_client::DiscoveredNode,
    request_id: String,
) -> Result<node_client::PairingCheck, String> {
    tauri::async_runtime::spawn_blocking(move || {
        node_client::check_pairing(
            &node_service::default_state_directory()?,
            &node,
            &request_id,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Devices on the network asking this computer's Node to pair, each with the code to compare.
#[tauri::command]
fn list_node_pair_requests() -> Result<Vec<node_pairing::PendingPairRequest>, String> {
    let directory = node_service::default_state_directory()?;
    if !directory.join("pairing.json").is_file() {
        return Ok(Vec::new());
    }
    let identity = node_identity::NodeIdentity::load_or_create(&directory)?;
    node_pairing::pending_requests(
        &directory,
        &identity.public().fingerprint,
        state::now_millis(),
    )
}

#[tauri::command]
fn decide_node_pair_request(request_id: String, approve: bool) -> Result<bool, String> {
    let directory = node_service::default_state_directory()?;
    Ok(node_pairing::decide(&directory, &request_id, approve, state::now_millis())?.is_some())
}

#[tauri::command]
async fn pair_lume_relay_node(pairing_uri: String) -> Result<node_relay::RelayRemote, String> {
    tauri::async_runtime::spawn_blocking(move || {
        node_relay::pair(&node_service::default_state_directory()?, &pairing_uri)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn list_relay_lume_nodes() -> Result<Vec<node_relay::RelayRemote>, String> {
    node_relay::remotes(&node_service::default_state_directory()?)
}

/// A Node's six-digit authenticator is verified only for the reconnection, not for later actions.
#[tauri::command]
async fn authenticate_remote_node(node_id: String, code: String) -> Result<(), String> {
    let code = zeroize::Zeroizing::new(code);
    tauri::async_runtime::spawn_blocking(move || {
        let directory = node_service::default_state_directory()?;
        let result = if node_relay::remotes(&directory)?
            .iter()
            .any(|remote| remote.node_id == node_id)
        {
            node_relay::authenticate(&directory, &node_id, &code)
        } else {
            node_client::authenticate(&directory, &node_id, &code)
        };
        if result.is_ok() {
            remote_sessions::wake();
        }
        result
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn disconnect_remote_node(node_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let directory = node_service::default_state_directory()?;
        let result = if node_relay::remotes(&directory)?
            .iter()
            .any(|remote| remote.node_id == node_id)
        {
            node_relay::disconnect(&directory, &node_id)
        } else {
            node_client::disconnect(&directory, &node_id)
        };
        remote_sessions::wake();
        result
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn remote_node_authenticated(node_id: String) -> Result<bool, String> {
    let directory = node_service::default_state_directory()?;
    let relay = node_relay::remotes(&directory)?
        .into_iter()
        .find(|remote| remote.node_id == node_id)
        .map(|remote| remote.identity.fingerprint);
    let fingerprint = match relay {
        Some(fingerprint) => fingerprint,
        None => node_client::remotes(&directory)?
            .into_iter()
            .find(|remote| remote.node_id == node_id)
            .map(|remote| remote.identity.fingerprint)
            .ok_or("that Node is not paired")?,
    };
    Ok(node_auth::client_token(&fingerprint).is_some())
}

#[tauri::command]
fn list_remote_auth_required() -> Vec<serde_json::Value> {
    remote_sessions::auth_required()
}

/// One connection through the Relay that returns the computer's health and its agent sessions.
#[tauri::command]
async fn get_relay_lume_node_overview(node_id: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let directory = node_service::default_state_directory()?;
        let mut answers =
            node_relay::query_many(&directory, &node_id, &["health", "sessions"])?.into_iter();
        let health = answers.next().ok_or("the Node did not answer")??;
        let sessions = answers.next().ok_or("the Node did not answer")?;
        Ok(match sessions {
            Ok(sessions) => serde_json::json!({ "health": health, "sessions": sessions }),
            Err(error) => serde_json::json!({ "health": health, "sessionsError": error }),
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Only the computer's health through the Relay: whether it answers, without reading its sessions.
#[tauri::command]
async fn get_relay_lume_node_health(node_id: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        node_relay::query(
            &node_service::default_state_directory()?,
            &node_id,
            "health",
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

/// One session's conversation on a computer paired through the Relay, when its owner allows it.
#[tauri::command]
async fn get_relay_lume_session(
    node_id: String,
    session_id: String,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        node_relay::query_session(
            &node_service::default_state_directory()?,
            &node_id,
            &session_id,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

/// A prompt for a session of a computer paired through the Relay, when its owner allows it.
#[tauri::command]
async fn send_relay_lume_prompt(
    node_id: String,
    session_id: String,
    request_id: String,
    prompt: String,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        node_relay::send_prompt(
            &node_service::default_state_directory()?,
            &node_id,
            &session_id,
            &request_id,
            &prompt,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

/// What a session of a computer paired through the Relay waits for the person to allow.
#[tauri::command]
async fn get_relay_lume_permission(
    node_id: String,
    session_id: String,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        node_relay::query_permission(
            &node_service::default_state_directory()?,
            &node_id,
            &session_id,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Allows once or denies a pending permission on a computer paired through the Relay, when its owner allows it.
#[tauri::command]
async fn answer_relay_lume_permission(
    node_id: String,
    session_id: String,
    permission_id: String,
    action: String,
    request_id: String,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        node_relay::answer_permission(
            &node_service::default_state_directory()?,
            &node_id,
            &session_id,
            &permission_id,
            &action,
            &request_id,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Stops the turn a session of a computer paired through the Relay is running, when its owner allows prompts.
#[tauri::command]
async fn interrupt_relay_lume_session(
    node_id: String,
    session_id: String,
    request_id: String,
) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        node_relay::interrupt_session(
            &node_service::default_state_directory()?,
            &node_id,
            &session_id,
            &request_id,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

/// This computer's Node as the Settings show it: on or off, the Relay, the paired devices and the owner's switches.
fn this_node(directory: &std::path::Path) -> Result<serde_json::Value, String> {
    let health = node_service::health(directory)?;
    let config = node_service::load_or_create_config(directory)?;
    let otp_enabled = node_auth::enabled(directory)?;
    let devices = node_pairing::clients(directory)?
        .into_iter()
        .map(|client| serde_json::json!({ "deviceId": client.device_id, "name": client.display_name, "pairedAt": client.paired_at, "lastSeenAt": client.last_seen_at, "platform": client.platform }))
        .collect::<Vec<_>>();
    Ok(serde_json::json!({
        "lifecycle": health.lifecycle,
        "name": health.display_name,
        "relayUrl": health.relay_url,
        "relayConnected": health.relay_connected,
        "otpEnabled": otp_enabled,
        "otpRuntimeSupported": !otp_enabled || node_service::otp_runtime_supported(directory),
        "devices": devices,
        "shareConversations": config.share_conversations,
        "shareActivityDetails": config.share_activity_details,
        "allowPrompts": config.allow_prompts,
        "allowApprovals": config.allow_approvals,
    }))
}

#[tauri::command]
async fn get_this_node() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(|| this_node(&node_service::default_state_directory()?))
        .await
        .map_err(|error| error.to_string())?
}

/// Turns this computer's Node on (in the background, with the hosted Relay unless another was chosen) or off.
#[tauri::command]
async fn set_this_node_on(on: bool) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let directory = node_service::default_state_directory()?;
        if on {
            node_service::turn_on(&directory)?;
        } else {
            node_service::turn_off(&directory)?;
        }
        this_node(&directory)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// A single-use link (and its QR code payload) another device uses to pair with this computer, valid for five minutes.
#[tauri::command]
async fn create_this_node_pairing() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let directory = node_service::default_state_directory()?;
        let config = node_service::load_or_create_config(&directory)?;
        if !config.enabled {
            return Err("Turn on access from other computers first".to_string());
        }
        let identity = node_identity::NodeIdentity::load_or_create(&directory)?;
        let offer = node_pairing::begin_pairing(&directory, &config.node_id, &identity)?;
        let relay = match &config.relay_url {
            Some(url) => Some(node_relay::publish_offer(&directory, url, &offer)?),
            None => None,
        };
        Ok(serde_json::json!({ "link": relay.clone().unwrap_or_else(|| offer.qr_payload.clone()), "expiresAt": offer.expires_at }))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn begin_node_otp_enrollment() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let directory = node_service::default_state_directory()?;
        if !node_service::otp_runtime_supported(&directory) { return Err("Restart this computer's Lume Node with the updated app before enabling the authenticator".into()); }
        node_auth::begin_enrollment(&directory)
    })
        .await.map_err(|error| error.to_string())?
}

#[tauri::command]
fn cancel_node_otp_enrollment() -> Result<(), String> {
    node_auth::cancel_enrollment(&node_service::default_state_directory()?);
    Ok(())
}

#[tauri::command]
async fn finish_node_otp_enrollment(code: String) -> Result<serde_json::Value, String> {
    let code = zeroize::Zeroizing::new(code);
    tauri::async_runtime::spawn_blocking(move || {
        let directory = node_service::default_state_directory()?;
        if !node_service::otp_runtime_supported(&directory) { return Err("Restart this computer's Lume Node with the updated app before enabling the authenticator".into()); }
        node_auth::finish_enrollment(&directory, &code)?;
        this_node(&directory)
    }).await.map_err(|error| error.to_string())?
}

#[tauri::command]
async fn disable_node_otp() -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let directory = node_service::default_state_directory()?;
        node_auth::disable(&directory)?;
        this_node(&directory)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Removes a device's access to this computer; through the Relay it loses it within a few seconds.
#[tauri::command]
async fn revoke_this_node_device(device_id: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let directory = node_service::default_state_directory()?;
        node_pairing::revoke(&directory, &device_id)?;
        this_node(&directory)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn get_node_allow_approvals() -> Result<bool, String> {
    Ok(
        node_service::load_or_create_config(&node_service::default_state_directory()?)?
            .allow_approvals,
    )
}

/// The owner's third switch: whether devices paired with this computer may allow once or deny what its sessions wait for.
#[tauri::command]
fn set_node_allow_approvals(enabled: bool) -> Result<bool, String> {
    let directory = node_service::default_state_directory()?;
    let mut config = node_service::load_or_create_config(&directory)?;
    config.allow_approvals = enabled;
    node_service::save_config(&directory, &config)?;
    Ok(config.allow_approvals)
}

#[tauri::command]
fn get_node_allow_prompts() -> Result<bool, String> {
    Ok(
        node_service::load_or_create_config(&node_service::default_state_directory()?)?
            .allow_prompts,
    )
}

/// The owner's second switch: whether devices paired with this computer may send prompts to its sessions.
#[tauri::command]
fn set_node_allow_prompts(enabled: bool) -> Result<bool, String> {
    let directory = node_service::default_state_directory()?;
    let mut config = node_service::load_or_create_config(&directory)?;
    config.allow_prompts = enabled;
    node_service::save_config(&directory, &config)?;
    Ok(config.allow_prompts)
}

#[tauri::command]
fn get_node_share_conversations() -> Result<bool, String> {
    Ok(
        node_service::load_or_create_config(&node_service::default_state_directory()?)?
            .share_conversations,
    )
}

/// The owner's switch: whether devices paired with this computer may read what was said in its sessions.
#[tauri::command]
fn set_node_share_conversations(enabled: bool) -> Result<bool, String> {
    let directory = node_service::default_state_directory()?;
    let mut config = node_service::load_or_create_config(&directory)?;
    config.share_conversations = enabled;
    node_service::save_config(&directory, &config)?;
    Ok(config.share_conversations)
}

#[tauri::command]
fn set_node_share_activity_details(enabled: bool) -> Result<bool, String> {
    let directory = node_service::default_state_directory()?;
    let mut config = node_service::load_or_create_config(&directory)?;
    config.share_activity_details = enabled;
    node_service::save_config(&directory, &config)?;
    Ok(config.share_activity_details)
}

#[tauri::command]
fn focus_remote_session(session_id: String) {
    remote_sessions::focus_session(&session_id);
}

#[tauri::command]
async fn get_remote_node_launch_options(node_id: String) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || remote_sessions::launch_options(&node_id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn launch_remote_node_session(
    node_id: String,
    agent: String,
    project_id: String,
    initial_prompt: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        remote_sessions::launch_session(&node_id, &agent, &project_id, initial_prompt.as_deref())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn forget_relay_lume_node(node_id: String) -> Result<bool, String> {
    node_relay::forget(&node_service::default_state_directory()?, &node_id)
}

#[tauri::command]
fn forget_remote_lume_node(node_id: String) -> Result<bool, String> {
    node_client::forget(&node_service::default_state_directory()?, &node_id)
}

#[tauri::command]
fn get_workflow_role_contract(role: WorkflowRole) -> WorkflowRoleContract {
    role.default_contract()
}

#[tauri::command]
fn preview_workflow_context(
    state: State<'_, AppState>,
    group: domain::WorkflowGroupDefinition,
    connection_id: String,
    objective: String,
    source_result_id: Option<String>,
) -> Result<context_builder::WorkflowContextPackage, String> {
    let sessions = state.bounded_sessions(200)?;
    let settings = state.preferences()?.workflow_settings;
    context_builder::build_context_package_with_limit(
        &group,
        &connection_id,
        &objective,
        source_result_id.as_deref(),
        &sessions,
        settings.max_context_tokens as usize,
    )
}

#[tauri::command]
fn get_workflow_run(
    state: State<'_, AppState>,
    runtime: State<'_, workflow_runtime::WorkflowRuntime>,
    workflow_id: String,
) -> Result<Option<domain::WorkflowRun>, String> {
    runtime.get(state.inner(), &workflow_id)
}

#[tauri::command]
fn start_workflow_run(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    browser: State<'_, browser_server::BrowserControl>,
    runtime: State<'_, workflow_runtime::WorkflowRuntime>,
    group: domain::WorkflowGroupDefinition,
    objective: String,
) -> Result<domain::WorkflowRun, String> {
    runtime.start(
        &app,
        state.inner(),
        bridge.inner(),
        browser.inner(),
        group,
        &objective,
    )
}

#[tauri::command]
fn approve_workflow_handoff(
    app: AppHandle,
    state: State<'_, AppState>,
    runtime: State<'_, workflow_runtime::WorkflowRuntime>,
    workflow_id: String,
) -> Result<domain::WorkflowRun, String> {
    runtime.approve(&app, state.inner(), &workflow_id)
}

#[tauri::command]
fn answer_workflow_question(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    browser: State<'_, browser_server::BrowserControl>,
    runtime: State<'_, workflow_runtime::WorkflowRuntime>,
    workflow_id: String,
    answer: String,
) -> Result<domain::WorkflowRun, String> {
    runtime.answer_question(
        &app,
        state.inner(),
        bridge.inner(),
        browser.inner(),
        &workflow_id,
        &answer,
    )
}

#[tauri::command]
fn advance_workflow_run(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    browser: State<'_, browser_server::BrowserControl>,
    runtime: State<'_, workflow_runtime::WorkflowRuntime>,
    workflow_id: String,
) -> Result<domain::WorkflowRun, String> {
    runtime.advance(
        &app,
        state.inner(),
        bridge.inner(),
        browser.inner(),
        &workflow_id,
    )
}

#[tauri::command]
fn pause_workflow_run(
    app: AppHandle,
    state: State<'_, AppState>,
    runtime: State<'_, workflow_runtime::WorkflowRuntime>,
    workflow_id: String,
) -> Result<domain::WorkflowRun, String> {
    runtime.pause(&app, state.inner(), &workflow_id)
}

#[tauri::command]
fn resume_workflow_run(
    app: AppHandle,
    state: State<'_, AppState>,
    runtime: State<'_, workflow_runtime::WorkflowRuntime>,
    workflow_id: String,
) -> Result<domain::WorkflowRun, String> {
    runtime.resume(&app, state.inner(), &workflow_id)
}

#[tauri::command]
fn retry_workflow_step(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    browser: State<'_, browser_server::BrowserControl>,
    runtime: State<'_, workflow_runtime::WorkflowRuntime>,
    workflow_id: String,
) -> Result<domain::WorkflowRun, String> {
    runtime.retry(
        &app,
        state.inner(),
        bridge.inner(),
        browser.inner(),
        &workflow_id,
    )
}

#[tauri::command]
fn skip_workflow_step(
    app: AppHandle,
    state: State<'_, AppState>,
    runtime: State<'_, workflow_runtime::WorkflowRuntime>,
    workflow_id: String,
) -> Result<domain::WorkflowRun, String> {
    runtime.skip(&app, state.inner(), &workflow_id)
}

#[tauri::command]
fn cancel_workflow_run(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    runtime: State<'_, workflow_runtime::WorkflowRuntime>,
    workflow_id: String,
) -> Result<domain::WorkflowRun, String> {
    let current_session = runtime
        .current_session_id(state.inner(), &workflow_id)
        .ok()
        .flatten();
    let run = runtime.cancel(&app, state.inner(), &workflow_id)?;
    if let Some(session_id) = current_session {
        let _ = control::interrupt_prompt(&app, state.inner(), bridge.inner(), &session_id);
    }
    Ok(run)
}

#[tauri::command]
fn rebind_workflow_session(
    app: AppHandle,
    state: State<'_, AppState>,
    runtime: State<'_, workflow_runtime::WorkflowRuntime>,
    workflow_id: String,
    step_id: String,
    session_native_id: String,
) -> Result<Option<domain::WorkflowRun>, String> {
    runtime.rebind_session(
        &app,
        state.inner(),
        &workflow_id,
        &step_id,
        &session_native_id,
    )
}

#[tauri::command]
fn display_backend() -> &'static str {
    #[cfg(target_os = "linux")]
    {
        match std::env::var("LUME_LINUX_BACKEND").ok().as_deref() {
            Some("xwayland-fallback") => return "xwayland-fallback",
            Some("native-gnome") => return "native-gnome",
            Some("gnome-wayland-limited") => return "gnome-wayland-limited",
            _ => {}
        }
        if overlay::is_layer_window_label("main") {
            return "wayland-layer-shell";
        }
    }
    "native"
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct OverlayPosition {
    x: i32,
    y: i32,
}

#[tauri::command]
fn get_overlay_position(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<OverlayPosition, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Janela do Lume não encontrada".to_string())?;
    if let Some((x, y)) = overlay::position(&window) {
        return Ok(OverlayPosition { x, y });
    }
    let preferences = state.preferences()?;
    let (x, y) = match (preferences.overlay_x, preferences.overlay_y) {
        (Some(x), Some(y)) => (x, y),
        _ => overlay::default_position(&window, preferences.monitor_id.as_deref())?,
    };
    Ok(OverlayPosition { x, y })
}

fn workflow_has_cycle(group: &domain::WorkflowGroupDefinition) -> bool {
    fn visit<'a>(
        step: &'a str,
        edges: &HashMap<&'a str, Vec<&'a str>>,
        visiting: &mut HashSet<&'a str>,
        visited: &mut HashSet<&'a str>,
    ) -> bool {
        if visiting.contains(step) {
            return true;
        }
        if !visited.insert(step) {
            return false;
        }
        visiting.insert(step);
        let cyclic = edges
            .get(step)
            .into_iter()
            .flatten()
            .any(|next| visit(next, edges, visiting, visited));
        visiting.remove(step);
        cyclic
    }

    let mut edges: HashMap<&str, Vec<&str>> = HashMap::new();
    for connection in &group.connections {
        edges
            .entry(connection.from_step_id.as_str())
            .or_default()
            .push(connection.to_step_id.as_str());
    }
    let mut visiting = HashSet::new();
    let mut visited = HashSet::new();
    group
        .steps
        .iter()
        .any(|step| visit(&step.id, &edges, &mut visiting, &mut visited))
}

fn is_valid_composer_trigger(value: &str) -> bool {
    let mut chars = value.chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None) => ch.is_ascii_graphic() && !ch.is_ascii_alphanumeric(),
        _ => false,
    }
}

pub(crate) fn normalize_context_compaction(settings: &mut domain::ContextCompactionSettings) {
    settings.warning_tokens = settings.warning_tokens.clamp(20_000, 1_000_000);
    settings.auto_compact_tokens = settings.auto_compact_tokens.clamp(20_000, 1_000_000);
    settings.codex_auto_compact_percent = settings.codex_auto_compact_percent.clamp(50, 95);
}

pub(crate) fn validate_composer_triggers(triggers: &domain::ComposerTriggers) -> Result<(), String> {
    let values = [
        triggers.chats.as_str(),
        triggers.files.as_str(),
        triggers.commands.as_str(),
    ];
    let mut seen = HashSet::new();
    for value in values {
        if !is_valid_composer_trigger(value) {
            return Err("Composer triggers must be a single symbol such as @, #, or /".into());
        }
        if !seen.insert(value) {
            return Err("Each composer trigger must use a different symbol".into());
        }
    }
    Ok(())
}

pub(crate) fn validate_workflow_groups(preferences: &Preferences) -> Result<(), String> {
    let settings = &preferences.workflow_settings;
    if !(1..=100).contains(&settings.max_transitions) {
        return Err("Workflow transitions must be between 1 and 100".into());
    }
    if !(1..=10).contains(&settings.max_attempts_per_step) {
        return Err("Workflow attempts per step must be between 1 and 10".into());
    }
    if settings.step_timeout_minutes > 1_440 {
        return Err("Workflow step timeout cannot exceed 1440 minutes".into());
    }
    if !(1_000..=100_000).contains(&settings.max_context_tokens) {
        return Err("Workflow context limit must be between 1000 and 100000 tokens".into());
    }
    if settings.minimum_rate_limit_remaining_percent > 100 {
        return Err("Workflow rate limit reserve cannot exceed 100 percent".into());
    }
    let mut group_ids = HashSet::new();
    for group in &preferences.workflow_groups {
        if group.id.trim().is_empty() || group.terminal_group_id.trim().is_empty() {
            return Err("Workflow groups must have stable identifiers".into());
        }
        if !group_ids.insert(group.id.as_str()) {
            return Err("Workflow group identifiers must be unique".into());
        }
        let mut step_ids = HashSet::new();
        let mut sessions = HashSet::new();
        for step in &group.steps {
            if step.id.trim().is_empty() || step.session_native_id.trim().is_empty() {
                return Err("Workflow steps must identify their terminal session".into());
            }
            if !step_ids.insert(step.id.as_str())
                || !sessions.insert(step.session_native_id.as_str())
            {
                return Err("A terminal can appear only once in a workflow group".into());
            }
            if [
                &step.custom_role_label,
                &step.instruction,
                &step.expected_input,
                &step.produced_output,
                &step.completion_condition,
            ]
            .iter()
            .any(|value| value.len() > 4_000)
            {
                return Err("Workflow step fields cannot exceed 4000 characters".into());
            }
        }
        let known_steps = group
            .steps
            .iter()
            .map(|step| step.id.as_str())
            .collect::<HashSet<_>>();
        let mut connection_ids = HashSet::new();
        let mut connection_pairs = HashSet::new();
        for connection in &group.connections {
            if connection.id.trim().is_empty()
                || !known_steps.contains(connection.from_step_id.as_str())
                || !known_steps.contains(connection.to_step_id.as_str())
            {
                return Err("Workflow connections must reference existing steps".into());
            }
            if connection.from_step_id == connection.to_step_id {
                return Err("A workflow step cannot connect to itself".into());
            }
            if !connection_ids.insert(connection.id.as_str())
                || !connection_pairs.insert((
                    connection.from_step_id.as_str(),
                    connection.to_step_id.as_str(),
                ))
            {
                return Err("Workflow connections must be unique".into());
            }
            if connection.additional_instruction.len() > 4_000 {
                return Err(
                    "Workflow connection instructions cannot exceed 4000 characters".into(),
                );
            }
            let context = context_builder::effective_selection(connection);
            if !context.response
                && !context.files
                && !context.checks
                && !context.plan
                && !context.activity
                && connection.additional_instruction.trim().is_empty()
            {
                return Err("Workflow connections must transfer some context".into());
            }
            if context.diffs && !context.files {
                return Err("Workflow diffs require changed files to be included".into());
            }
        }
        if workflow_has_cycle(group) {
            return Err("Circular workflow connections are disabled by default".into());
        }
    }
    Ok(())
}

#[tauri::command]
async fn set_preferences(
    app: AppHandle,
    state: State<'_, AppState>,
    preferences: Preferences,
) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || set_preferences_sync(app, state, preferences))
        .await
        .map_err(|error| error.to_string())?
}

fn set_preferences_sync(
    app: AppHandle,
    state: AppState,
    mut preferences: Preferences,
) -> Result<(), String> {
    const APPEARANCE_THEMES: [&str; 5] = ["lume", "forest", "ocean", "violet", "ember"];
    if !APPEARANCE_THEMES.contains(&preferences.appearance_theme.as_str()) {
        return Err("Unknown appearance theme".into());
    }
    for font in [&preferences.ui_font, &preferences.code_font] {
        let valid = !font.is_empty()
            && font.len() <= 56
            && font.chars().all(|character| {
                character.is_ascii_lowercase()
                    || character.is_ascii_digit()
                    || character == '-'
                    || character == ':'
            });
        if !valid {
            return Err("Unknown font".into());
        }
    }
    if !domain::DARK_BASES.contains(&preferences.dark_base.as_str()) {
        return Err("Unknown dark base".into());
    }
    if !domain::LIGHT_BASES.contains(&preferences.light_base.as_str()) {
        return Err("Unknown light base".into());
    }
    if !keep_awake::MODES.contains(&preferences.keep_awake.as_str()) {
        return Err("Unknown keep awake mode".into());
    }
    if !matches!(
        preferences.startup_mode.as_str(),
        "ask" | "orb" | "workspace"
    ) {
        return Err("Unknown startup mode".into());
    }
    preferences.accent_color = preferences.accent_color.and_then(|color| {
        let valid = color.len() == 7
            && color.starts_with('#')
            && color[1..].chars().all(|value| value.is_ascii_hexdigit());
        valid.then(|| color.to_ascii_lowercase())
    });
    preferences.workspace_background_color =
        preferences.workspace_background_color.and_then(|color| {
            let valid = color.len() == 7
                && color.starts_with('#')
                && color[1..].chars().all(|value| value.is_ascii_hexdigit());
            valid.then(|| color.to_ascii_lowercase())
        });
    for color in [
        &mut preferences.workspace_light_background_color,
        &mut preferences.workspace_dark_background_color,
    ] {
        *color = color.take().and_then(|color| {
            let valid = color.len() == 7
                && color.starts_with('#')
                && color[1..].chars().all(|value| value.is_ascii_hexdigit());
            valid.then(|| color.to_ascii_lowercase())
        });
    }
    let hex = |color: Option<String>| {
        color.and_then(|color| {
            let valid = color.len() == 7
                && color.starts_with('#')
                && color[1..].chars().all(|value| value.is_ascii_hexdigit());
            valid.then(|| color.to_ascii_lowercase())
        })
    };
    for palette in [
        &mut preferences.custom_dark_surfaces,
        &mut preferences.custom_light_surfaces,
    ] {
        palette.canvas = hex(palette.canvas.take());
        palette.surface = hex(palette.surface.take());
        palette.sidebar = hex(palette.sidebar.take());
    }
    if !matches!(
        preferences.backdrop.style.as_str(),
        "solid" | "linear" | "radial" | "mesh"
    ) {
        return Err("Unknown backdrop style".into());
    }
    preferences.backdrop.from = hex(preferences.backdrop.from.take());
    preferences.backdrop.to = hex(preferences.backdrop.to.take());
    preferences.backdrop.angle = preferences.backdrop.angle.min(360);
    preferences.backdrop.grain = preferences.backdrop.grain.min(100);
    preferences.backdrop.vignette = preferences.backdrop.vignette.min(100);
    preferences.backdrop.glow = preferences.backdrop.glow.min(100);
    preferences.backdrop.live.normalize();
    preferences.normalize_panels();
    preferences.accent_opacity = preferences.accent_opacity.clamp(20, 100);
    preferences.workspace_background_opacity =
        preferences.workspace_background_opacity.clamp(35, 100);
    preferences.interface_scale = preferences.interface_scale.clamp(80, 140);
    preferences.workspace_light_background_opacity = preferences
        .workspace_light_background_opacity
        .clamp(35, 100);
    preferences.workspace_dark_background_opacity =
        preferences.workspace_dark_background_opacity.clamp(35, 100);
    normalize_context_compaction(&mut preferences.context_compaction);
    validate_composer_triggers(&preferences.composer_triggers)?;
    validate_workflow_groups(&preferences)?;
    let previous = state.preferences()?;
    let overlay_configuration_changed = previous.monitor_id != preferences.monitor_id
        || previous.show_over_fullscreen != preferences.show_over_fullscreen;
    let shortcuts_changed = shortcut_bindings(&previous)
        .iter()
        .map(|binding| binding.0)
        .ne(shortcut_bindings(&preferences)
            .iter()
            .map(|binding| binding.0));
    if shortcuts_changed {
        if let Err(error) = apply_global_shortcuts(&app, &preferences) {
            let _ = apply_global_shortcuts(&app, &previous);
            return Err(error);
        }
    }
    if preferences.autostart {
        app.autolaunch()
            .enable()
            .map_err(|error| error.to_string())?;
    } else if app.autolaunch().is_enabled().unwrap_or(false) {
        // Disabling an entry that was never registered fails with "os error 2" on Windows,
        // which would block every unrelated preference change.
        app.autolaunch()
            .disable()
            .map_err(|error| error.to_string())?;
    }
    if let Err(error) = state.save_preferences(&preferences) {
        if shortcuts_changed {
            let _ = apply_global_shortcuts(&app, &previous);
        }
        return Err(error);
    }
    if overlay_configuration_changed {
        overlay::apply_spaces_behavior_to_all(&app, preferences.show_over_fullscreen);
        let Some(window) = app.get_webview_window("main") else {
            return Ok(());
        };
        let show_over_fullscreen = preferences.show_over_fullscreen;
        let monitor_id = preferences.monitor_id.clone();
        let window_for_layer = window.clone();
        let _ = window.run_on_main_thread(move || {
            let _ = overlay::configure(
                &window_for_layer,
                show_over_fullscreen,
                monitor_id.as_deref(),
                preferences.overlay_x,
                preferences.overlay_y,
            );
        });
    }
    Ok(())
}

#[tauri::command]
fn move_overlay(
    app: AppHandle,
    state: State<'_, AppState>,
    x: i32,
    y: i32,
    persist: bool,
    monitor_id: Option<String>,
) -> Result<(), String> {
    let monitor_id = if persist {
        let mut preferences = state.preferences()?;
        preferences.overlay_x = Some(x);
        preferences.overlay_y = Some(y);
        state.save_preferences(&preferences)?;
        preferences.monitor_id
    } else {
        monitor_id
    };
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Janela do Lume não encontrada".to_string())?;
    let window_for_move = window.clone();
    window
        .run_on_main_thread(move || {
            let _ = overlay::move_to(&window_for_move, x, y, monitor_id.as_deref());
        })
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn begin_overlay_layer_drag(
    app: AppHandle,
    config: overlay::LayerDragConfig,
) -> Result<bool, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Janela do Lume não encontrada".to_string())?;
    let window_for_drag = window.clone();
    let (completed, completion) = std::sync::mpsc::sync_channel(1);
    window
        .run_on_main_thread(move || {
            let _ = completed.send(overlay::begin_layer_drag(&window_for_drag, config));
        })
        .map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        completion.recv_timeout(std::time::Duration::from_secs(2))
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|_| "A janela do Lume não confirmou o início do arraste".to_string())
}

/// Gives the Orb the keyboard when a text box opens. In the XWayland fallback the window
/// manager decides who has the keyboard, so it is asked the way a user action asks.
#[tauri::command]
async fn activate_overlay_window(app: AppHandle) -> Result<bool, String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Janela do Lume não encontrada".to_string())?;
    let window_for_focus = window.clone();
    let (completed, completion) = std::sync::mpsc::sync_channel(1);
    window
        .run_on_main_thread(move || {
            let _ = completed.send(overlay::activate_window(&window_for_focus));
        })
        .map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        completion.recv_timeout(std::time::Duration::from_secs(2))
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|_| "O gerenciador de janelas não respondeu ao pedido de foco".to_string())
}

/// With `LUME_ORB_DEBUG=1`, notes when the window had to be resized again to match the panel.
#[tauri::command]
fn report_overlay_geometry(report: String) {
    if std::env::var_os("LUME_ORB_DEBUG").is_some() {
        eprintln!("Lume orb: {}", report.chars().take(300).collect::<String>());
    }
}

#[tauri::command]
async fn resize_overlay_surface(app: AppHandle, width: i32, height: i32) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Janela do Lume não encontrada".to_string())?;
    let window_for_resize = window.clone();
    let (completed, completion) = std::sync::mpsc::sync_channel(1);
    window
        .run_on_main_thread(move || {
            let _ = completed.send(overlay::resize_surface(&window_for_resize, width, height));
        })
        .map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        completion.recv_timeout(std::time::Duration::from_secs(3))
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|_| "A janela do Lume não confirmou o redimensionamento".to_string())?
}

fn open_terminal_window_impl(
    app: AppHandle,
    state: State<'_, AppState>,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    session_id: String,
) -> Result<String, String> {
    let session = state.connected_session(&session_id)?;
    let preferences = state.preferences()?;
    terminals.open(
        &app,
        &session,
        preferences.monitor_id.as_deref(),
        preferences.overlay_x.unwrap_or(40),
        preferences.overlay_y.unwrap_or(44),
        preferences.show_over_fullscreen,
        preferences.workflow_enabled,
    )
}

#[cfg(target_os = "linux")]
#[tauri::command]
// GTK window creation must stay on the command's main-thread path on Linux.
fn open_terminal_window(
    app: AppHandle,
    state: State<'_, AppState>,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    session_id: String,
) -> Result<String, String> {
    open_terminal_window_impl(app, state, terminals, session_id)
}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
async fn open_terminal_window(
    app: AppHandle,
    state: State<'_, AppState>,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    session_id: String,
) -> Result<String, String> {
    // Keeping the command asynchronous prevents WebView2 creation from blocking
    // the overlay command dispatcher on Windows.
    open_terminal_window_impl(app, state, terminals, session_id)
}

#[tauri::command]
fn terminal_frontend_ready(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<(), String> {
    terminals.frontend_ready(&app, &label)
}

#[tauri::command]
fn toggle_terminal_group_fullscreen(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<Option<bool>, String> {
    terminals.toggle_group_fullscreen(&app, &label)
}

#[tauri::command]
fn terminal_group_fullscreen_active(
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> bool {
    terminals.group_fullscreen_active(&label)
}

#[tauri::command]
fn list_terminal_windows(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
) -> Result<Vec<terminal_windows::TerminalWindowState>, String> {
    terminals.list(&app)
}

#[tauri::command]
fn set_terminal_windows_visible(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    visible: bool,
) -> Result<(), String> {
    terminals.set_visible(&app, visible)
}

#[tauri::command]
fn get_terminal_window_state(
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<terminal_windows::TerminalWindowState, String> {
    terminals.state(&label)
}

#[tauri::command]
fn close_terminal_window(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<(), String> {
    terminals.close(&app, &label)?;
    let _ = app.emit("lume://terminal-windows-changed", ());
    Ok(())
}

#[tauri::command]
fn minimize_terminal_window(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<(), String> {
    terminals.hide(&app, &label)
}

#[tauri::command]
fn move_terminal_window(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
    x: i32,
    y: i32,
    finalize: bool,
) -> Result<terminal_windows::TerminalWindowState, String> {
    terminals.move_window(&app, &label, x, y, finalize)
}

#[tauri::command]
fn cancel_terminal_window_move(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<terminal_windows::TerminalWindowState, String> {
    terminals.cancel_move(&app, &label)
}

#[tauri::command]
fn sync_terminal_window_position(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
    x: i32,
    y: i32,
    finalize: bool,
) -> Result<terminal_windows::TerminalWindowState, String> {
    terminals.sync_native_position(&app, &label, x, y, finalize)
}

#[tauri::command]
fn terminal_drag_snapshot(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<terminal_windows::TerminalDragSnapshot, String> {
    terminals.drag_snapshot(&app, &label)
}

#[tauri::command]
async fn begin_terminal_carry(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<bool, String> {
    let terminals = terminals.inner().clone();
    let (completed, completion) = std::sync::mpsc::sync_channel(1);
    let handle = app.clone();
    app.run_on_main_thread(move || {
        let _ = completed.send(terminals.begin_carry(&handle, &label));
    })
    .map_err(|error| error.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        completion.recv_timeout(std::time::Duration::from_secs(2))
    })
    .await
    .map_err(|error| error.to_string())?
    .map_err(|_| "O mini terminal não confirmou o início do arraste".to_string())?
}

#[tauri::command]
fn begin_terminal_native_drag(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<(), String> {
    terminals.begin_native_drag(&app, &label)
}

#[tauri::command]
fn resize_terminal_window(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    from_left: bool,
    from_top: bool,
) -> Result<terminal_windows::TerminalWindowState, String> {
    terminals.resize_window(&app, &label, x, y, width, height, from_left, from_top)
}

#[tauri::command]
fn begin_layered_terminal_resize(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<terminal_windows::TerminalWindowState, String> {
    terminals.begin_layered_resize(&app, &label)
}

#[tauri::command]
fn finish_layered_terminal_resize(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<terminal_windows::TerminalWindowState, String> {
    terminals.finish_layered_resize(&app, &label)
}

#[cfg(target_os = "linux")]
#[tauri::command]
fn open_workflow_bridge_window(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
    side: terminal_windows::DockSide,
) -> Result<String, String> {
    terminals.open_workflow_bridge(&app, &label, side)
}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
async fn open_workflow_bridge_window(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
    side: terminal_windows::DockSide,
) -> Result<String, String> {
    terminals.open_workflow_bridge(&app, &label, side)
}

#[tauri::command]
fn set_workflow_connection_hover(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
    side: terminal_windows::DockSide,
    hovered: bool,
) -> Result<(), String> {
    terminals.set_workflow_connection_hover(&app, &label, side, hovered)
}

#[cfg(target_os = "linux")]
#[tauri::command]
fn prepare_workflow_bridge_window(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
    side: terminal_windows::DockSide,
) -> Result<String, String> {
    terminals.prepare_workflow_bridge(&app, &label, side)
}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
async fn prepare_workflow_bridge_window(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
    side: terminal_windows::DockSide,
) -> Result<String, String> {
    terminals.prepare_workflow_bridge(&app, &label, side)
}

#[tauri::command]
fn discard_prepared_workflow_bridge_window(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<(), String> {
    terminals.discard_prepared_workflow_bridge(&app, &label)
}

#[tauri::command]
fn get_workflow_bridge_context(
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<terminal_windows::WorkflowBridgeContext, String> {
    terminals.workflow_bridge_context(&label)
}

#[tauri::command]
fn set_workflow_bridge_expanded(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
    expanded: bool,
    content_height: Option<i32>,
) -> Result<(), String> {
    terminals.set_workflow_bridge_expanded(&app, &label, expanded, content_height)
}

#[tauri::command]
fn undock_terminal_window(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    label: String,
) -> Result<terminal_windows::TerminalWindowState, String> {
    terminals.undock(&app, &label)
}

#[tauri::command]
fn set_terminal_workflow_enabled(
    app: AppHandle,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    enabled: bool,
) -> Result<Vec<terminal_windows::TerminalWindowState>, String> {
    terminals.set_workflow_enabled(&app, enabled)
}

#[tauri::command]
fn restore_terminal_layout(
    app: AppHandle,
    state: State<'_, AppState>,
    terminals: State<'_, terminal_windows::TerminalWindows>,
    entries: Vec<terminal_windows::RestoredTerminalPlacement>,
) -> Result<Vec<terminal_windows::TerminalWindowState>, String> {
    let preferences = state.preferences()?;
    terminals.restore_layout(
        &app,
        entries,
        preferences.monitor_id.as_deref(),
        preferences.workflow_enabled,
    )
}

#[tauri::command]
async fn integration_statuses() -> Result<Vec<IntegrationStatus>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let executable = integrations::lume_executable()?;
        Ok(integrations::statuses(&executable.to_string_lossy()))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn list_resumable_sessions(
    app: AppHandle,
    kind: IntegrationKind,
    state: State<'_, AppState>,
) -> Result<Vec<integrations::ResumableSession>, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let open_sessions = state
            .connected_sessions()?
            .into_iter()
            .filter_map(|session| session.native_session_id)
            .collect::<HashSet<_>>();
        let sessions = if kind == IntegrationKind::OpenCode {
            app.state::<acp_bridge::AcpBridges>()
                .opencode
                .resumable_sessions()?
        } else if kind == IntegrationKind::Antigravity {
            // ACP lists every conversation with its title; the CLI's cache keeps one per folder.
            let acp = &app.state::<acp_bridge::AcpBridges>().inner().antigravity;
            match acp.available().then(|| acp.resumable_sessions()) {
                Some(Ok(sessions)) => sessions,
                _ => integrations::resumable_sessions(&kind)?,
            }
        } else {
            integrations::resumable_sessions(&kind)?
        };
        Ok(sessions
            .into_iter()
            .filter(|session| !open_sessions.contains(&session.id))
            .collect())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn diagnose_integration(
    kind: IntegrationKind,
    state: State<'_, AppState>,
) -> Result<IntegrationDiagnostic, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let executable = integrations::lume_executable()?;
        let last_event_at = state
            .connected_sessions()?
            .into_iter()
            .filter(|session| {
                matches!(
                    (&kind, &session.agent),
                    (IntegrationKind::Codex, domain::AgentKind::Codex)
                        | (IntegrationKind::Claude, domain::AgentKind::ClaudeCode)
                        | (IntegrationKind::Antigravity, domain::AgentKind::Antigravity)
                        | (IntegrationKind::OpenCode, domain::AgentKind::OpenCode)
                        | (IntegrationKind::Grok, domain::AgentKind::Grok)
                        | (IntegrationKind::DeepSeek, domain::AgentKind::DeepSeek)
                        | (IntegrationKind::Gemini, domain::AgentKind::Gemini)
                        | (IntegrationKind::Omp, domain::AgentKind::Omp)
                )
            })
            .map(|session| session.updated_at)
            .max();
        integrations::diagnose(&kind, &executable.to_string_lossy(), last_event_at)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn configure_integration(kind: IntegrationKind, enabled: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let executable = integrations::lume_executable()?;
        integrations::configure(&kind, &executable.to_string_lossy(), enabled)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn vscode_status() -> Result<CompanionStatus, String> {
    tauri::async_runtime::spawn_blocking(integrations::vscode_status)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
async fn configure_vscode(app: AppHandle, enabled: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bundled = app
            .path()
            .resolve("lume-vscode.vsix", tauri::path::BaseDirectory::Resource)
            .map_err(|error| error.to_string())?;
        let development =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/lume-vscode.vsix");
        let vsix = if bundled.exists() {
            bundled
        } else {
            development
        };
        integrations::configure_vscode(enabled, &vsix)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn reveal_browser_companion(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let bundled = app
            .path()
            .resolve("chromium", tauri::path::BaseDirectory::Resource)
            .map_err(|error| error.to_string())?;
        let development =
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../extensions/chromium");
        let directory = if bundled.exists() {
            bundled
        } else {
            development
        };
        app.opener()
            .open_path(directory.to_string_lossy(), None::<String>)
            .map_err(|error| error.to_string())?;
        Ok(directory.to_string_lossy().to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn list_external_plugins(
    app: AppHandle,
) -> Result<Vec<agent_plugins::ExternalAgentPlugin>, String> {
    tauri::async_runtime::spawn_blocking(move || Ok(agent_plugins::external_catalog(&app)))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn install_external_plugin(
    app: AppHandle,
    path: String,
) -> Result<agent_plugins::ExternalAgentPlugin, String> {
    tauri::async_runtime::spawn_blocking(move || {
        agent_plugins::install_external(&app, std::path::Path::new(&path))
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn remove_external_plugin(app: AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || agent_plugins::remove_external(&app, &id))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn reveal_plugin_directory(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let directory = agent_plugins::plugin_directory(&app)?;
        std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
        let template = directory.join("plugin-template.json.example");
        if !template.exists() {
            std::fs::write(
                &template,
                include_str!("../../docs/external-plugin.example.json"),
            )
            .map_err(|error| error.to_string())?;
        }
        app.opener()
            .open_path(directory.to_string_lossy(), None::<String>)
            .map_err(|error| error.to_string())?;
        Ok(directory.to_string_lossy().to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
fn open_automation_settings() -> Result<(), String> {
    launcher::open_automation_settings()
}

#[tauri::command]
async fn launch_session(
    app: AppHandle,
    state: State<'_, AppState>,
    bridge: State<'_, codex_bridge::CodexBridge>,
    request: LaunchRequest,
) -> Result<(), String> {
    let state = state.inner().clone();
    let bridge = bridge.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        launch_session_impl(&app, &state, &bridge, request)
    })
    .await
    .map_err(|error| format!("Could not complete the session launch task: {error}"))?
}

pub(crate) fn launch_session_impl(
    app: &AppHandle,
    state: &AppState,
    bridge: &codex_bridge::CodexBridge,
    mut request: LaunchRequest,
) -> Result<(), String> {
    if let Some(prompt) = &mut request.initial_prompt {
        if prompt.trim().is_empty() {
            request.initial_prompt = None;
        }
    }
    if request.resume && request.permission_mode.is_none() {
        if let Some(native_id) = request.resume_id.as_deref() {
            if request.agent == IntegrationKind::Codex {
                if let Some(scope) = state
                    .permission_mode_override_for_native_id(domain::AgentKind::Codex, native_id)
                    .ok()
                    .flatten()
                    .and_then(|mode| codex_permissions::scope(&mode))
                {
                    request.permission_mode = Some(scope.mode);
                    request.approval_policy = Some(scope.approval_policy);
                }
            }
        }
    }
    if request.agent == IntegrationKind::Claude {
        integrations::ensure_claude_connected()?;
    }
    if request.agent == IntegrationKind::Omp && request.target != "terminal" {
        let managed = app.state::<omp_rpc::OmpRpc>();
        static NEXT_OMP_LAUNCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let placeholder = format!(
            "omp-rpc:pending-{}-{}",
            state::now_millis(),
            NEXT_OMP_LAUNCH.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let resume_id = request
            .resume
            .then_some(request.resume_id.as_deref())
            .flatten();
        let stored_access_mode = resume_id
            .and_then(|id| {
                state
                    .permission_mode_override_for_native_id(domain::AgentKind::Omp, id)
                    .ok()
                    .flatten()
            })
            .and_then(|mode| match mode.as_str() {
                "full_access" => Some(domain::AccessMode::FullAccess),
                "workspace_write" => Some(domain::AccessMode::WorkspaceWrite),
                "custom" => Some(domain::AccessMode::Custom),
                _ => None,
            });
        let effective_permission_mode = request
            .permission_mode
            .clone()
            .or(stored_access_mode);
        let (mode, warning) = effective_permission_mode
            .as_ref()
            .map(omp_rpc::approval_mode)
            .map_or((None, false), |(mode, warning)| (Some(mode), warning));
        let started = managed.start(
            &placeholder,
            &request.working_directory,
            resume_id,
            request.profile.as_deref(),
            mode,
        );
        let (session_id, native_id, failure) = match started {
            Ok(native_id) => {
                let session_id = format!("omp-rpc:{native_id}");
                managed.rekey(&placeholder, &session_id)?;
                (session_id, Some(native_id), None)
            }
            Err(error) => (
                placeholder.replacen("pending-", "failed-", 1),
                None,
                Some(error),
            ),
        };
        let failed = failure.is_some();
        let permission_profile = control::omp_permission_profile(
            effective_permission_mode
                .unwrap_or_else(|| omp_rpc::configured_access_mode(&request.working_directory)),
        );
        let warning_activity = warning.then(|| SessionActivity {
            id: format!("{session_id}:readonly-warning"),
            kind: "warning".into(),
            title: "O omp não tem modo somente leitura".into(),
            detail: Some(
                "Esta sessão pergunta antes de alterar; comandos aprovados ainda têm acesso total."
                    .into(),
            ),
            status: "completed".into(),
            created_at: state::now_millis(),
            files: vec![],
            attachments: vec![],
            append_detail: false,
        });
        let event = HookEvent {
            event: if failed {
                HookEventKind::Failed
            } else {
                HookEventKind::SessionStarted
            },
            session_id: session_id.clone(),
            agent: AgentKind::Omp,
            agent_label: Some(
                request
                    .profile
                    .as_deref()
                    .filter(|profile| !profile.is_empty())
                    .map_or_else(
                        || "Oh My Pi".into(),
                        |profile| format!("Oh My Pi · {profile}"),
                    ),
            ),
            session_name: None,
            project: std::path::Path::new(&request.working_directory)
                .file_name()
                .and_then(|name| name.to_str())
                .map(str::to_string),
            source: Some(SessionSource::Desktop),
            source_app: None,
            control_origin: SessionControlOrigin::Lume,
            status_label: Some(failure.unwrap_or_else(|| "Ready in Lume".into())),
            started_at: Some(
                chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now()).to_rfc3339(),
            ),
            process_id: None,
            native_session_id: native_id,
            working_directory: Some(request.working_directory.clone()),
            permission_profile: Some(permission_profile),
            permission: None,
            question: None,
            last_response: None,
            activity: warning_activity,
            activities: vec![],
            wait_for_decision: false,
            parent_native_session_id: None,
        };
        crate::event_server::publish_event(state, app, event)?;
        if failed {
            return Ok(());
        }
        if let Some(prompt) = request
            .initial_prompt
            .as_deref()
            .filter(|text| !text.trim().is_empty())
        {
            managed.prompt(&session_id, prompt, "new_turn")?;
            state.record_prompt_activity(&session_id, prompt, Vec::new())?;
        }
        return Ok(());
    }
    if let Some(bridge) = app
        .state::<acp_bridge::AcpBridges>()
        .inner()
        .for_integration(&request.agent)
    {
        if request.resume {
            ensure_native_session_not_external(
                state,
                &(bridge.agent().agent)(),
                request.resume_id.as_deref(),
            )?;
        }
        let id = bridge.launch(
            &request.working_directory,
            request
                .resume
                .then_some(request.resume_id.as_deref())
                .flatten(),
        )?;
        let session_id = bridge.agent().session_id(&id);
        if let Some(model) = request
            .model
            .as_deref()
            .filter(|model| !model.trim().is_empty())
        {
            if let Ok(settings) = bridge.set_model_settings(
                &id,
                &request.working_directory,
                model,
                request.reasoning_effort.as_deref().unwrap_or_default(),
            ) {
                state.set_session_model_override(
                    &session_id,
                    domain::SessionModelOverride {
                        model: Some(settings.model),
                        reasoning_effort: settings.reasoning_effort,
                    },
                )?;
            }
        }
        if let Some(prompt) = request
            .initial_prompt
            .as_deref()
            .filter(|prompt| !prompt.trim().is_empty())
        {
            bridge.prompt(
                &id,
                &request.working_directory,
                prompt.to_string(),
                Vec::new(),
            )?;
            state.record_prompt_activity(&session_id, prompt, Vec::new())?;
        }
        return Ok(());
    }
    if request.agent == IntegrationKind::Antigravity && request.target == "auto" {
        if request.resume {
            ensure_native_session_not_external(
                state,
                &domain::AgentKind::Antigravity,
                request.resume_id.as_deref(),
            )?;
        }
        let resume_id = request
            .resume
            .then_some(request.resume_id.as_deref())
            .flatten();
        let acp = &app.state::<acp_bridge::AcpBridges>().inner().antigravity;
        if acp.available() {
            if let Some(resume_id) = resume_id {
                let _ = app
                    .state::<antigravity_stream::AntigravityStream>()
                    .stop(resume_id);
            }
            let id = acp.launch(&request.working_directory, resume_id)?;
            let session_id = acp.agent().session_id(&id);
            if let Some(model) = request
                .model
                .as_deref()
                .filter(|model| !model.trim().is_empty())
            {
                if let Ok(settings) = acp.set_model_settings(
                    &id,
                    &request.working_directory,
                    model,
                    request.reasoning_effort.as_deref().unwrap_or_default(),
                ) {
                    state.set_session_model_override(
                        &session_id,
                        domain::SessionModelOverride {
                            model: Some(settings.model),
                            reasoning_effort: settings.reasoning_effort,
                        },
                    )?;
                }
            }
            if let Some(prompt) = request
                .initial_prompt
                .as_deref()
                .filter(|prompt| !prompt.trim().is_empty())
            {
                acp.prompt(
                    &id,
                    &request.working_directory,
                    prompt.to_string(),
                    Vec::new(),
                )?;
                state.record_prompt_activity(&session_id, prompt, Vec::new())?;
            }
            return Ok(());
        }
        let bridge = app.state::<antigravity_stream::AntigravityStream>();
        let stored_permission = resume_id
            .and_then(|id| {
                state
                    .permission_mode_override_for_native_id(domain::AgentKind::Antigravity, id)
                    .ok()
                    .flatten()
            })
            .filter(|mode| antigravity_stream::is_permission_mode(mode));
        let id = bridge.launch(
            &request.working_directory,
            resume_id,
            request.model.as_deref(),
            request.reasoning_effort.as_deref(),
            stored_permission
                .as_deref()
                .unwrap_or(antigravity_stream::PERMISSION_DEFAULT),
        )?;
        if let Some(prompt) = request
            .initial_prompt
            .as_deref()
            .filter(|prompt| !prompt.trim().is_empty())
        {
            bridge.prompt(&id, &request.working_directory, prompt)?;
            state.record_prompt_activity(
                &format!("antigravity-stream:{id}"),
                prompt,
                Vec::new(),
            )?;
        }
        return Ok(());
    }
    if request.agent == IntegrationKind::Claude && request.target == "auto" {
        return launch_lume_claude_session(app, state, request);
    }
    if request.target == "vscode" && !integrations::vscode_status().configured {
        return Err("Conecte o Lume Companion ao VS Code nos Ajustes".into());
    }
    let headless_codex = uses_headless_codex(&request);
    let resume_preview = request
        .resume
        .then(|| request.resume_id.as_deref())
        .flatten()
        .and_then(|session_id| integrations::resume_preview(&request.agent, session_id));
    let prepared_event = if request.agent == IntegrationKind::Codex {
        let resume_id = request.resume_id.as_deref().filter(|_| request.resume);
        let prepared = if let Some(thread_id) = resume_id {
            let thread_name = integrations::indexed_session_names(&IntegrationKind::Codex)
                .ok()
                .and_then(|names| names.get(thread_id).cloned());
            bridge.prepare_existing_thread_launch(
                thread_id,
                thread_name,
                request.permission_mode.as_ref(),
                request.approval_policy.as_deref(),
            )
        } else {
            bridge.prepare_thread(
                &request.working_directory,
                None,
                request.permission_mode.as_ref(),
                request.approval_policy.as_deref(),
            )
        }
        .map_err(codex_resume_error)?;
        request.resume = true;
        request.resume_id = Some(prepared.thread_id.clone());
        Some(prepared_codex_session_event(
            &request,
            prepared,
            resume_preview.as_ref(),
        ))
    } else {
        resume_preview
            .as_ref()
            .and_then(|preview| prepared_resume_preview_event(&request, preview))
    };
    let codex_thread_id = (request.agent == IntegrationKind::Codex)
        .then(|| request.resume_id.clone())
        .flatten();
    if !headless_codex {
        let executable = integrations::lume_executable()?;
        let app_data_dir = app
            .path()
            .app_data_dir()
            .map_err(|error| error.to_string())?;
        let codex_remote = if request.agent == IntegrationKind::Codex {
            Some(bridge.proxy_url().to_string())
        } else {
            None
        };
        launcher::launch(request, &executable, &app_data_dir, codex_remote.as_deref())?;
        if let Some(thread_id) = codex_thread_id.as_deref() {
            bridge.wait_for_proxy_thread(thread_id, std::time::Duration::from_secs(12))?;
        }
    }
    if let Some(event) = prepared_event {
        event_server::publish_event(&state, &app, event)?;
    }
    Ok(())
}

/// Opens a Claude conversation that Lume owns: no terminal holds it, so the
/// chat is its only writer and every message runs `claude --print` on it.
fn launch_lume_claude_session(
    app: &AppHandle,
    state: &AppState,
    mut request: LaunchRequest,
) -> Result<(), String> {
    let native_id = match request.resume_id.clone().filter(|_| request.resume) {
        Some(id) => {
            ensure_native_session_not_external(state, &domain::AgentKind::ClaudeCode, Some(&id))?;
            if integrations::claude_session_open_interactively(&id) {
                return Err("Esta conversa do Claude está aberta no terminal. Feche o terminal para continuá-la pelo Lume.".into());
            }
            id
        }
        None => new_claude_session_id()?,
    };
    request.resume_id = Some(native_id.clone());
    let preview = integrations::resume_preview(&request.agent, &native_id);
    let event = lume_claude_session_event(&request, &native_id, preview.as_ref());
    let session_id = event.session_id.clone();
    event_server::publish_event(state, app, event)?;
    if let Some(prompt) = request
        .initial_prompt
        .clone()
        .filter(|prompt| !prompt.trim().is_empty())
    {
        state.record_prompt_activity(&session_id, &prompt, Vec::new())?;
        let permission_mode = state
            .permission_mode_override_for_native_id(domain::AgentKind::ClaudeCode, &native_id)?;
        // The project profile's own flags apply until a mode is picked in the chat.
        launcher::launch_claude_prompt(
            request,
            app.clone(),
            state.clone(),
            session_id.clone(),
            permission_mode,
        )?;
    }
    Ok(())
}

fn new_claude_session_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).map_err(|error| error.to_string())?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

fn lume_claude_session_event(
    request: &LaunchRequest,
    native_id: &str,
    preview: Option<&integrations::ResumePreview>,
) -> HookEvent {
    let project = std::path::Path::new(&request.working_directory)
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string);
    HookEvent {
        event: HookEventKind::SessionStarted,
        // Matches the id the Claude hooks of each prompt report.
        session_id: format!("claude:{native_id}"),
        agent: AgentKind::ClaudeCode,
        agent_label: Some("Claude Code".into()),
        session_name: None,
        project,
        source: Some(SessionSource::Desktop),
        source_app: None,
        control_origin: SessionControlOrigin::Lume,
        status_label: Some("Esperando ação".into()),
        started_at: None,
        process_id: None,
        native_session_id: Some(native_id.into()),
        working_directory: Some(request.working_directory.clone()),
        permission_profile: Some(adapters::claude_launch_profile(
            request.permission_mode.as_ref(),
        )),
        permission: None,
        question: None,
        last_response: preview.map(|preview| preview.response.clone()),
        activity: None,
        activities: preview
            .map(|preview| vec![resume_preview_activity(native_id, preview)])
            .unwrap_or_default(),
        wait_for_decision: false,
        parent_native_session_id: None,
    }
}

fn ensure_native_session_not_external(
    state: &AppState,
    agent: &domain::AgentKind,
    native_id: Option<&str>,
) -> Result<(), String> {
    let native_id = native_id.ok_or("Sessão sem identificador para retomar")?;
    if state.connected_sessions()?.into_iter().any(|session| {
        &session.agent == agent
            && session.native_session_id.as_deref() == Some(native_id)
            && session.control_origin == domain::SessionControlOrigin::External
    }) {
        return Err(
            "Esta conversa ainda está aberta numa CLI externa. Feche-a antes de retomá-la pelo Lume."
                .into(),
        );
    }
    Ok(())
}

fn uses_headless_codex(request: &LaunchRequest) -> bool {
    request.agent == IntegrationKind::Codex && request.target == "auto"
}

fn codex_resume_error(error: String) -> String {
    if error.to_ascii_lowercase().contains("active writer") {
        "This thread is still open in another Codex CLI or client. Close that origin and wait a moment, or transfer the detected session to Lume from its terminal.".into()
    } else {
        error
    }
}

fn prepared_codex_session_event(
    request: &LaunchRequest,
    prepared: codex_bridge::PreparedThread,
    preview: Option<&integrations::ResumePreview>,
) -> HookEvent {
    let project = std::path::Path::new(&request.working_directory)
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string);
    HookEvent {
        event: HookEventKind::SessionStarted,
        session_id: format!("codex-app-server:{}", prepared.thread_id),
        agent: AgentKind::Codex,
        agent_label: Some("Codex".into()),
        session_name: prepared.thread_name.clone(),
        project,
        source: Some(if request.target == "vscode" {
            SessionSource::Vscode
        } else if uses_headless_codex(request) {
            SessionSource::Desktop
        } else {
            SessionSource::Cli
        }),
        source_app: None,
        control_origin: SessionControlOrigin::Lume,
        status_label: Some("Esperando ação".into()),
        started_at: None,
        process_id: None,
        native_session_id: Some(prepared.thread_id.clone()),
        working_directory: Some(request.working_directory.clone()),
        permission_profile: Some(prepared.permission_profile),
        permission: None,
        question: None,
        last_response: preview.map(|preview| preview.response.clone()),
        activity: None,
        activities: preview
            .map(|preview| vec![resume_preview_activity(&prepared.thread_id, preview)])
            .unwrap_or_default(),
        wait_for_decision: false,
        parent_native_session_id: None,
    }
}

fn prepared_resume_preview_event(
    request: &LaunchRequest,
    preview: &integrations::ResumePreview,
) -> Option<HookEvent> {
    let (agent, agent_label, prefix) = match request.agent {
        IntegrationKind::Claude => (AgentKind::ClaudeCode, "Claude Code", "claude"),
        IntegrationKind::Codex => (AgentKind::Codex, "Codex", "codex"),
        IntegrationKind::Antigravity => return None,
        IntegrationKind::OpenCode => return None,
        IntegrationKind::DeepSeek => return None,
        IntegrationKind::Gemini => return None,
        IntegrationKind::Omp => return None,
        IntegrationKind::Grok => return None,
    };
    let native_session_id = request.resume_id.clone()?;
    let project = std::path::Path::new(&request.working_directory)
        .file_name()
        .and_then(|name| name.to_str())
        .map(str::to_string);
    Some(HookEvent {
        event: HookEventKind::Activity,
        session_id: format!("{prefix}-resume:{native_session_id}"),
        agent,
        agent_label: Some(agent_label.into()),
        session_name: None,
        project,
        source: Some(if request.target == "vscode" {
            SessionSource::Vscode
        } else {
            SessionSource::Cli
        }),
        source_app: None,
        control_origin: SessionControlOrigin::Lume,
        status_label: Some("Esperando ação".into()),
        started_at: None,
        process_id: None,
        native_session_id: Some(native_session_id.clone()),
        working_directory: Some(request.working_directory.clone()),
        permission_profile: None,
        permission: None,
        question: None,
        last_response: Some(preview.response.clone()),
        activity: None,
        activities: vec![resume_preview_activity(&native_session_id, preview)],
        wait_for_decision: false,
        parent_native_session_id: None,
    })
}

fn resume_preview_activity(
    native_session_id: &str,
    preview: &integrations::ResumePreview,
) -> SessionActivity {
    SessionActivity {
        id: format!("resume-preview:{native_session_id}"),
        kind: "message".into(),
        title: "Resposta anterior".into(),
        detail: Some(preview.response.clone()),
        status: "completed".into(),
        created_at: preview.updated_at,
        files: Vec::new(),
        attachments: Vec::new(),
        append_detail: false,
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let startup_args = std::env::args().collect::<Vec<_>>();
    let startup_shortcut_action = shortcut_action_from_args(&startup_args).map(str::to_string);
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if opens_orb_from_args(&args) {
                return go_to_orb(app);
            }
            let action = shortcut_action_from_args(&args).unwrap_or("open");
            if action == "workspace" {
                workspace_windows::schedule_open(app);
            } else {
                reveal_main_window(app);
                let _ = app.emit("lume://shortcut", action);
            }
        }))
        .plugin(pinch_zoom::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                match window.label() {
                    "main" => {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                    // Lume's own "Return to Orb" destroys the Workspace, so a close request comes from the desktop:
                    // the dock's "Quit" on Linux quits Lume, Orb included.
                    #[cfg(target_os = "linux")]
                    "workspace" => {
                        api.prevent_close();
                        window.app_handle().exit(0);
                    }
                    _ => {}
                }
            }
        })
        .setup(move |app| {
            let mut trace = startup_trace::StartupTrace::new();
            let database_path = app
                .path()
                .app_data_dir()
                .map_err(|error| error.to_string())?
                .join("lume.sqlite3");
            // File housekeeping that nothing in the first frame depends on runs beside the launch.
            let housekeeping_data_dir = database_path.parent().map(std::path::Path::to_path_buf);
            let _ = std::thread::Builder::new()
                .name("lume-startup-housekeeping".into())
                .spawn(move || {
                    if let Ok(executable) = integrations::lume_executable() {
                        integrations::refresh_connected(&executable.to_string_lossy());
                        #[cfg(target_os = "windows")]
                        windows_launcher::refresh(&executable);
                    }
                    if let Some(directory) = housekeeping_data_dir {
                        if let Err(error) = legacy_cli_gateway_cleanup::cleanup(&directory) {
                            eprintln!("Could not finish the legacy CLI Gateway cleanup: {error}");
                        }
                        launcher::sweep_stale_launches(&directory);
                    }
                });
            trace.mark("housekeeping started");
            let state = AppState::new(&database_path)?;
            trace.mark("state opened");
            app.manage(PendingShortcutAction(Mutex::new(
                startup_shortcut_action.clone(),
            )));
            app.manage(ShortcutRegistrationStatus::default());
            app.manage(workspace_windows::WorkspaceWindows::default());
            {
                let shortcut_app = app.handle().clone();
                let shortcut_preferences = state.preferences()?;
                // On GNOME, desktop_shortcuts invokes `gsettings` 17 times; run
                // initial shortcut sync off the startup main thread so the Orb
                // appears and responds immediately.
                let _ = std::thread::Builder::new()
                    .name("lume-shortcuts-init".into())
                    .spawn(move || {
                        if let Err(error) =
                            apply_global_shortcuts(&shortcut_app, &shortcut_preferences)
                        {
                            eprintln!("Could not register global shortcuts: {error}");
                        }
                    });
            }
            trace.mark("global shortcuts");
            app.manage(state.clone());
            app.manage(omp_rpc::OmpRpc::new(state.clone(), app.handle().clone()));
            app.manage(session_environments::EnvironmentMonitor::default());
            app.manage(acp_bridge::AcpBridges::new(
                state.clone(),
                app.handle().clone(),
            ));
            app.manage(antigravity_stream::AntigravityStream::new(
                state.clone(),
                app.handle().clone(),
            ));
            let codex_bridge =
                codex_bridge::CodexBridge::start(state.clone(), app.handle().clone())?;
            let workflow_codex_bridge = codex_bridge.clone();
            app.manage(codex_bridge);
            trace.mark("codex bridge");
            codex_sessions::start(state.clone(), app.handle().clone())?;
            trace.mark("codex sessions");
            omp_sessions::start(state.clone(), app.handle().clone())?;
            trace.mark("omp sessions");
            event_server::start(state.clone(), app.handle().clone())?;
            trace.mark("hook server");
            let notes_app = app.handle().clone();
            if let Err(error) = state.watch_note_files(move || {
                let _ = notes_app.emit("lume://notes-changed", ());
                protocol::emit_notes_changed(&notes_app);
            }) {
                eprintln!("Lume will not see note files edited outside it: {error}");
            }
            let browser_control = browser_server::BrowserControl::default();
            browser_server::start(state.clone(), app.handle().clone(), browser_control.clone())?;
            app.manage(browser_control.clone());
            trace.mark("browser server");
            let mobile_gateway = mobile_gateway::MobileGateway::default();
            let mobile_server = mobile_server::MobileServer::start_loopback(
                state.clone(),
                mobile_gateway.clone(),
                app.handle().clone(),
                database_path.parent().unwrap_or(&database_path),
            )
            .unwrap_or_else(|error| {
                eprintln!("{error}");
                mobile_server::MobileServer::default()
            });
            let mobile_prefs = state.preferences()?;
            if mobile_prefs.mobile_gateway_enabled {
                if let Err(error) = mobile_server.enable_network() {
                    eprintln!("Could not restore mobile network access: {error}");
                }
            }
            if mobile_prefs.mobile_relay_enabled {
                if let Err(error) = mobile_server.enable_relay() {
                    eprintln!("Could not restore mobile relay access: {error}");
                }
            }
            trace.mark("mobile server");
            app.manage(mobile_gateway);
            app.manage(mobile_server);
            // Prompts that another computer sends through the Node reach the app here.
            match node_service::default_state_directory() {
                Ok(directory) => {
                    // A Node the person turned on comes back with the app (after a restart, for example).
                    let resume = directory.clone();
                    std::thread::spawn(move || {
                        if node_service::load_or_create_config(&resume)
                            .is_ok_and(|config| config.enabled)
                        {
                            let _ = node_service::start_in_background(&resume);
                        }
                    });
                    if let Err(error) =
                        node_bridge::start(app.handle().clone(), state.clone(), &directory)
                    {
                        eprintln!("Could not open the Node bridge: {error}");
                    }
                }
                Err(error) => eprintln!("Could not find the Node folder: {error}"),
            }
            app.manage(terminal_windows::TerminalWindows::default());
            let workflow_runtime = workflow_runtime::WorkflowRuntime::default();
            if let Err(error) = workflow_runtime.restore(&state) {
                eprintln!("Could not restore workflow runs: {error}");
            }
            let chat_handoff_codex_bridge = workflow_codex_bridge.clone();
            let chat_handoff_browser_control = browser_control.clone();
            let scheduler_codex_bridge = workflow_codex_bridge.clone();
            let scheduler_browser_control = browser_control.clone();
            workflow_runtime.start_monitor(
                state.clone(),
                app.handle().clone(),
                workflow_codex_bridge,
                browser_control,
            );
            app.manage(workflow_runtime);
            let chat_handoff_runtime = chat_mentions::ChatHandoffRuntime::default();
            chat_handoff_runtime.start_monitor(
                state.clone(),
                app.handle().clone(),
                chat_handoff_codex_bridge,
                chat_handoff_browser_control,
            );
            app.manage(chat_handoff_runtime);
            let scheduler_runtime = scheduler::SchedulerRuntime::default();
            scheduler_runtime.start_monitor(
                state.clone(),
                app.handle().clone(),
                scheduler_codex_bridge,
                scheduler_browser_control,
            );
            app.manage(scheduler_runtime);
            trace.mark("workflow runtime");
            discovery::start(state.clone(), app.handle().clone())?;
            codex_daemon_observer::start(state.clone(), app.handle().clone())?;
            overlay::start_fullscreen_guard(state.clone(), app.handle().clone())?;
            usage_monitor::start(state.clone(), app.handle().clone());
            pair_watch::start(state.clone(), app.handle().clone());
            remote_sessions::start(state.clone(), app.handle().clone());
            trace.mark("watchers started");

            if let Some(window) = app.get_webview_window("main") {
                overlay::neutralize_text_scaling(&window);
                let preferences = state.preferences()?;
                let configured = overlay::configure(
                    &window,
                    preferences.show_over_fullscreen,
                    preferences.monitor_id.as_deref(),
                    preferences.overlay_x,
                    preferences.overlay_y,
                );
                overlay::apply_spaces_behavior(&window, preferences.show_over_fullscreen);
                if !configured {
                    if let Ok((default_x, default_y)) =
                        overlay::default_position(&window, preferences.monitor_id.as_deref())
                    {
                        let _ = overlay::move_to(
                            &window,
                            preferences.overlay_x.unwrap_or(default_x),
                            preferences.overlay_y.unwrap_or(default_y),
                            preferences.monitor_id.as_deref(),
                        );
                    }
                }
                window.show()?;
            }
            trace.mark("orb window shown");

            let show = MenuItem::with_id(app, "show", "Mostrar Lume", true, None::<&str>)?;
            let workspace =
                MenuItem::with_id(app, "workspace", "Abrir Workspace", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &workspace, &quit])?;

            TrayIconBuilder::new()
                .icon(
                    app.default_window_icon()
                        .expect("ícone padrão ausente")
                        .clone(),
                )
                .tooltip("Lume — monitor de agentes")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        reveal_main_window(tray.app_handle());
                    }
                })
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => reveal_main_window(app),
                    "workspace" => {
                        workspace_windows::schedule_open(app);
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            keep_awake::start(state.clone());
            if state.preferences()?.autostart {
                let _ = app.autolaunch().enable();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            start_shell_command,
            write_shell_command,
            resize_shell_command,
            stop_shell_command,
            tour_card::place_tour_card,
            tour_card::fit_tour_card,
            tour_card::close_tour_card,
            release_notes_window::open_release_notes_window,
            release_notes_window::close_release_notes_window,
            list_agent_extensions,
            list_extension_catalog,
            get_extension_github_stars,
            manage_agent_plugin,
            read_extension_file,
            reveal_extension_path,
            custom_fonts::list_custom_fonts,
            custom_fonts::import_custom_font,
            custom_fonts::read_custom_font,
            custom_fonts::remove_custom_font,
            list_sessions,
            list_codex_cli_conversations,
            link_codex_cli_conversation,
            rename_session,
            fork_session_from_message,
            get_hub_snapshot,
            get_hub_session,
            get_session_environments,
            stop_session_environment,
            get_session_repository,
            get_session_repository_diff,
            get_session_history,
            get_session_commit,
            get_session_commit_diff,
            get_session_git_tools,
            git_fetch_session,
            git_rebase_session,
            get_session_author_avatars,
            git_pull_session,
            git_stash_session,
            git_stash_apply_session,
            git_stash_drop_session,
            git_switch_session,
            get_github_reference,
            commit_session_repository,
            cli_install_plans,
            check_cli_update,
            start_cli_install,
            cancel_cli_install,
            search_session_paths,
            search_workspace_files,
            open_workspace_file,
            global_search_messages,
            list_scheduled_tasks,
            save_scheduled_task,
            toggle_scheduled_task,
            delete_scheduled_task,
            run_scheduled_task_now,
            list_scheduled_task_runs,
            get_session_github,
            get_github_account,
            get_workspace_conversation_page,
            get_workspace_prompt_index_page,
            get_subagent_timeline,
            get_terminal_hub_snapshot,
            execute_hub_command,
            begin_mobile_pairing,
            get_mobile_gateway_status,
            enable_mobile_gateway,
            disable_mobile_gateway,
            enable_mobile_relay,
            disable_mobile_relay,
            list_paired_devices,
            revoke_paired_device,
            set_paired_device_scopes,
            resolve_permission,
            resolve_question,
            open_session_source,
            submit_prompt,
            read_local_image_data_url,
            read_changed_image_data_url,
            open_session_file,
            save_response_file,
            set_terminal_file_dialog_active,
            set_native_file_dialog_active,
            refresh_agent_rate_limits,
            interrupt_prompt,
            get_session_collaboration_mode,
            set_session_collaboration_mode,
            list_session_slash_commands,
            list_session_mcp_servers,
            list_agent_mcp_servers,
            start_mcp_login,
            cancel_mcp_login,
            logout_mcp_server,
            add_mcp_server,
            remove_mcp_server,
            toggle_mcp_server,
            get_session_model_settings,
            set_session_model_settings,
            compact_session,
            steer_omp_subagent,
            set_session_agent_mode,
            get_session_fast_mode,
            set_session_fast_mode,
            get_claude_session_model_settings,
            set_claude_session_model_settings,
            get_session_permission_mode,
            set_session_permission_mode,
            steer_queued_prompt,
            terminate_session,
            take_control_session,
            list_external_writer_conflicts,
            cancel_external_writer_attempt,
            fork_codex_thread,
            list_history,
            list_workflow_history,
            list_result_notes,
            save_result_note,
            delete_result_note,
            list_review_notes,
            save_review_note,
            delete_review_note,
            list_review_decisions,
            set_review_decision,
            list_session_notes,
            list_notes,
            open_notes_folder,
            prepare_attached_notes,
            prepare_chat_mentions,
            send_chat_handoff,
            confirm_chat_handoff,
            dismiss_chat_handoff,
            list_chat_handoffs,
            save_session_note,
            delete_session_note,
            get_preferences,
            discover_lume_nodes,
            pair_lume_node,
            list_remote_lume_nodes,
            request_lume_node_pairing,
            check_lume_node_pairing,
            list_node_pair_requests,
            decide_node_pair_request,
            pair_lume_relay_node,
            list_relay_lume_nodes,
            authenticate_remote_node,
            disconnect_remote_node,
            remote_node_authenticated,
            list_remote_auth_required,
            get_relay_lume_node_overview,
            get_relay_lume_node_health,
            forget_relay_lume_node,
            get_relay_lume_session,
            send_relay_lume_prompt,
            get_relay_lume_permission,
            get_this_node,
            set_this_node_on,
            create_this_node_pairing,
            begin_node_otp_enrollment,
            cancel_node_otp_enrollment,
            finish_node_otp_enrollment,
            disable_node_otp,
            revoke_this_node_device,
            interrupt_relay_lume_session,
            answer_relay_lume_permission,
            get_node_allow_approvals,
            set_node_allow_approvals,
            get_node_allow_prompts,
            set_node_allow_prompts,
            get_node_share_conversations,
            set_node_share_conversations,
            set_node_share_activity_details,
            focus_remote_session,
            get_remote_node_launch_options,
            launch_remote_node_session,
            get_remote_lume_node_health,
            get_remote_lume_node_inventory,
            forget_remote_lume_node,
            get_workflow_role_contract,
            preview_workflow_context,
            get_workflow_run,
            start_workflow_run,
            approve_workflow_handoff,
            answer_workflow_question,
            advance_workflow_run,
            pause_workflow_run,
            resume_workflow_run,
            retry_workflow_step,
            skip_workflow_step,
            cancel_workflow_run,
            rebind_workflow_session,
            take_pending_shortcut_action,
            get_shortcut_registration_error,
            display_backend,
            get_overlay_position,
            set_preferences,
            move_overlay,
            begin_overlay_layer_drag,
            resize_overlay_surface,
            activate_overlay_window,
            report_overlay_geometry,
            open_workspace_window,
            return_to_orb,
            workspace_frontend_ready,
            workspace_frontend_failed,
            open_terminal_window,
            terminal_frontend_ready,
            toggle_terminal_group_fullscreen,
            terminal_group_fullscreen_active,
            list_terminal_windows,
            set_terminal_windows_visible,
            get_terminal_window_state,
            minimize_terminal_window,
            close_terminal_window,
            move_terminal_window,
            cancel_terminal_window_move,
            sync_terminal_window_position,
            terminal_drag_snapshot,
            begin_terminal_carry,
            begin_terminal_native_drag,
            resize_terminal_window,
            begin_layered_terminal_resize,
            finish_layered_terminal_resize,
            open_workflow_bridge_window,
            set_workflow_connection_hover,
            prepare_workflow_bridge_window,
            discard_prepared_workflow_bridge_window,
            get_workflow_bridge_context,
            set_workflow_bridge_expanded,
            undock_terminal_window,
            set_terminal_workflow_enabled,
            restore_terminal_layout,
            integration_statuses,
            list_resumable_sessions,
            diagnose_integration,
            configure_integration,
            vscode_status,
            configure_vscode,
            reveal_browser_companion,
            list_external_plugins,
            install_external_plugin,
            remove_external_plugin,
            reveal_plugin_directory,
            launch_session,
            open_automation_settings
        ])
        .build(tauri::generate_context!())
        .expect("erro ao criar o Lume")
        .run(|app_handle, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                app_handle.state::<omp_rpc::OmpRpc>().terminate_all();
                claude_session::close_all();
                shell_terminal::stop_all();
            }
        });
}

pub fn run_ingest_client() -> i32 {
    let mut payload = String::new();
    if let Err(error) = std::io::stdin().read_to_string(&mut payload) {
        eprintln!("Não foi possível ler o evento: {error}");
        return 2;
    }
    match event_server::send_event(&payload) {
        Ok(response) => match serde_json::to_string(&response) {
            Ok(json) => {
                println!("{json}");
                if response.ok {
                    0
                } else {
                    1
                }
            }
            Err(error) => {
                eprintln!("Não foi possível responder ao hook: {error}");
                2
            }
        },
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

pub fn run_node_cli(arguments: &[String]) -> i32 {
    node_service::run_cli(arguments)
}

pub fn run_identity_probe_cli(arguments: &[String]) -> i32 {
    codex_identity_probe::run_cli(arguments)
}

#[cfg(target_os = "macos")]
pub fn run_codex_process_supervisor_cli(arguments: &[String]) -> i32 {
    macos_process_supervisor::run_cli(arguments)
}

pub fn run_hook_client(provider: &str) -> i32 {
    adapters::run_hook(provider)
}

pub fn run_terminal_payload(path: &str) -> i32 {
    launcher::run_terminal_payload(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_global_shortcuts_are_valid_and_unique() {
        let bindings = parsed_shortcut_bindings(&Preferences::default()).expect("atalhos padrão");

        assert_eq!(bindings.len(), 5);
        assert_eq!(
            bindings
                .iter()
                .map(|(_, action, _)| *action)
                .collect::<Vec<_>>(),
            vec!["open", "palette", "new-session", "whiteboard", "workspace"]
        );
    }

    #[test]
    fn repeated_global_shortcuts_are_rejected() {
        let mut preferences = Preferences::default();
        preferences.open_shortcut = preferences.global_shortcut.clone();

        assert!(parsed_shortcut_bindings(&preferences).is_err());
    }

    #[test]
    fn context_compaction_thresholds_are_clamped_to_safe_bounds() {
        let mut low = domain::ContextCompactionSettings {
            warning_tokens: 0,
            auto_compact_enabled: true,
            auto_compact_tokens: 5_000,
            codex_auto_compact_enabled: true,
            codex_auto_compact_percent: 10,
        };
        normalize_context_compaction(&mut low);
        assert_eq!(low.warning_tokens, 20_000);
        assert_eq!(low.auto_compact_tokens, 20_000);
        assert_eq!(low.codex_auto_compact_percent, 50);

        let mut high = domain::ContextCompactionSettings {
            warning_tokens: 5_000_000,
            auto_compact_enabled: false,
            auto_compact_tokens: 2_500_000,
            codex_auto_compact_enabled: false,
            codex_auto_compact_percent: 100,
        };
        normalize_context_compaction(&mut high);
        assert_eq!(high.warning_tokens, 1_000_000);
        assert_eq!(high.auto_compact_tokens, 1_000_000);
        assert_eq!(high.codex_auto_compact_percent, 95);
    }

    #[test]
    fn composer_triggers_require_distinct_single_symbols() {
        assert!(validate_composer_triggers(&domain::ComposerTriggers::default()).is_ok());
        assert!(validate_composer_triggers(&domain::ComposerTriggers {
            chats: "#".into(),
            files: "@".into(),
            commands: "!".into(),
        })
        .is_ok());
        assert!(validate_composer_triggers(&domain::ComposerTriggers {
            chats: "@".into(),
            files: "@".into(),
            commands: "/".into(),
        })
        .is_err());
        assert!(validate_composer_triggers(&domain::ComposerTriggers {
            chats: "a".into(),
            files: "#".into(),
            commands: "/".into(),
        })
        .is_err());
    }

    #[test]
    fn workflow_roles_and_contracts_are_validated_as_a_group() {
        let mut preferences = Preferences::default();
        preferences.workflow_groups = vec![domain::WorkflowGroupDefinition {
            id: "workflow-group-1".into(),
            terminal_group_id: "terminal-group-1".into(),
            steps: vec![domain::WorkflowStepDefinition {
                id: "step-1".into(),
                session_native_id: "thread-1".into(),
                role: domain::WorkflowRole::Planner,
                instruction: "Create the implementation plan".into(),
                expected_input: "Objective".into(),
                produced_output: "Approved plan".into(),
                completion_condition: "Plan is complete".into(),
                ..Default::default()
            }],
            ..Default::default()
        }];

        assert!(validate_workflow_groups(&preferences).is_ok());
    }

    #[test]
    fn workflow_rejects_the_same_terminal_twice() {
        let mut preferences = Preferences::default();
        let step = domain::WorkflowStepDefinition {
            id: "step-1".into(),
            session_native_id: "thread-1".into(),
            role: domain::WorkflowRole::Implementer,
            ..Default::default()
        };
        preferences.workflow_groups = vec![domain::WorkflowGroupDefinition {
            id: "workflow-group-1".into(),
            terminal_group_id: "terminal-group-1".into(),
            steps: vec![
                step.clone(),
                domain::WorkflowStepDefinition {
                    id: "step-2".into(),
                    ..step
                },
            ],
            ..Default::default()
        }];

        assert!(validate_workflow_groups(&preferences).is_err());
    }

    #[test]
    fn workflow_connections_reference_unique_existing_steps() {
        let mut preferences = Preferences::default();
        let steps = ["planner", "implementer"]
            .into_iter()
            .map(|id| domain::WorkflowStepDefinition {
                id: id.into(),
                session_native_id: format!("thread-{id}"),
                ..Default::default()
            })
            .collect();
        preferences.workflow_groups = vec![domain::WorkflowGroupDefinition {
            id: "workflow-group-1".into(),
            terminal_group_id: "terminal-group-1".into(),
            steps,
            connections: vec![domain::WorkflowConnectionDefinition {
                id: "connection-1".into(),
                from_step_id: "planner".into(),
                to_step_id: "implementer".into(),
                include_response: true,
                ..Default::default()
            }],
        }];

        assert!(validate_workflow_groups(&preferences).is_ok());
        preferences.workflow_groups[0].connections[0].to_step_id = "missing".into();
        assert!(validate_workflow_groups(&preferences).is_err());
    }

    #[test]
    fn workflow_connections_reject_cycles_by_default() {
        let mut preferences = Preferences::default();
        preferences.workflow_groups = vec![domain::WorkflowGroupDefinition {
            id: "workflow-group-1".into(),
            terminal_group_id: "terminal-group-1".into(),
            steps: ["one", "two"]
                .into_iter()
                .map(|id| domain::WorkflowStepDefinition {
                    id: id.into(),
                    session_native_id: format!("thread-{id}"),
                    ..Default::default()
                })
                .collect(),
            connections: vec![
                domain::WorkflowConnectionDefinition {
                    id: "forward".into(),
                    from_step_id: "one".into(),
                    to_step_id: "two".into(),
                    include_response: true,
                    ..Default::default()
                },
                domain::WorkflowConnectionDefinition {
                    id: "back".into(),
                    from_step_id: "two".into(),
                    to_step_id: "one".into(),
                    include_response: true,
                    ..Default::default()
                },
            ],
        }];

        assert!(validate_workflow_groups(&preferences).is_err());
    }

    #[test]
    fn reads_the_launcher_menu_orb_action() {
        let args = |action: &str| vec!["lume".to_string(), action.to_string()];
        assert!(opens_orb_from_args(&args("orb")));
        assert!(!opens_orb_from_args(&args("shortcut")));
        assert!(!opens_orb_from_args(&["lume".to_string()]));
    }

    #[test]
    fn reads_shortcut_action_from_secondary_instance_arguments() {
        let args = vec!["lume".into(), "shortcut".into(), "palette".into()];

        assert_eq!(shortcut_action_from_args(&args), Some("palette"));

        let workspace_args = vec!["lume".into(), "shortcut".into(), "workspace".into()];
        assert_eq!(
            shortcut_action_from_args(&workspace_args),
            Some("workspace")
        );
    }

    #[test]
    fn prepared_codex_launch_is_visible_before_its_first_prompt() {
        let request = LaunchRequest {
            agent: IntegrationKind::Codex,
            working_directory: "/work/lume".into(),
            resume: true,
            resume_id: Some("thread-1".into()),
            target: "terminal".into(),
            profile: None,
            initial_prompt: None,
            permission_mode: None,
            approval_policy: None,
            model: None,
            reasoning_effort: None,
            fast_mode: None,
        };
        let event = prepared_codex_session_event(
            &request,
            codex_bridge::PreparedThread {
                thread_id: "thread-1".into(),
                thread_name: Some("Lume principal".into()),
                permission_profile: domain::PermissionProfile {
                    mode: domain::AccessMode::WorkspaceWrite,
                    label: "Acesso ao projeto".into(),
                    approval_policy: "on-request".into(),
                    approvals_reviewer: None,
                    can_respond_from_lume: true,
                    available_actions: vec![PermissionAction::AllowOnce],
                },
                model: None,
                reasoning_effort: None,
                service_tier: None,
            },
            None,
        );

        assert_eq!(event.native_session_id.as_deref(), Some("thread-1"));
        assert_eq!(event.session_name.as_deref(), Some("Lume principal"));
        assert_eq!(event.working_directory.as_deref(), Some("/work/lume"));
        assert_eq!(event.source, Some(SessionSource::Cli));
        assert!(event
            .permission_profile
            .is_some_and(|profile| profile.can_respond_from_lume));
    }

    #[test]
    fn automatic_codex_launch_is_managed_without_a_native_client() {
        let mut request = LaunchRequest {
            agent: IntegrationKind::Codex,
            working_directory: "/work/lume".into(),
            resume: false,
            resume_id: None,
            target: "auto".into(),
            profile: None,
            initial_prompt: None,
            permission_mode: None,
            approval_policy: None,
            model: None,
            reasoning_effort: None,
            fast_mode: None,
        };

        assert!(uses_headless_codex(&request));
        request.target = "terminal".into();
        assert!(!uses_headless_codex(&request));
        request.target = "vscode".into();
        assert!(!uses_headless_codex(&request));
    }

    #[test]
    fn headless_codex_session_is_identified_as_lume_desktop() {
        let request = LaunchRequest {
            agent: IntegrationKind::Codex,
            working_directory: "/work/lume".into(),
            resume: true,
            resume_id: Some("thread-headless".into()),
            target: "auto".into(),
            profile: None,
            initial_prompt: None,
            permission_mode: None,
            approval_policy: None,
            model: None,
            reasoning_effort: None,
            fast_mode: None,
        };
        let event = prepared_codex_session_event(
            &request,
            codex_bridge::PreparedThread {
                thread_id: "thread-headless".into(),
                thread_name: Some("Managed by Lume".into()),
                permission_profile: domain::PermissionProfile {
                    mode: domain::AccessMode::WorkspaceWrite,
                    label: "Acesso ao projeto".into(),
                    approval_policy: "on-request".into(),
                    approvals_reviewer: None,
                    can_respond_from_lume: true,
                    available_actions: vec![PermissionAction::AllowOnce],
                },
                model: None,
                reasoning_effort: None,
                service_tier: None,
            },
            None,
        );

        assert_eq!(event.source, Some(SessionSource::Desktop));
        assert_eq!(event.control_origin, domain::SessionControlOrigin::Lume);
        assert_eq!(event.process_id, None);
    }

    #[test]
    fn lume_owned_claude_session_stays_a_desktop_chat_across_prompt_hooks() {
        let native_id = new_claude_session_id().expect("id");
        assert_eq!(native_id.len(), 36);
        assert_eq!(native_id.as_bytes()[14], b'4');
        assert_ne!(native_id, new_claude_session_id().expect("id"));
        let request = LaunchRequest {
            agent: IntegrationKind::Claude,
            working_directory: "/work/lume".into(),
            resume: true,
            resume_id: Some(native_id.clone()),
            target: "auto".into(),
            profile: None,
            initial_prompt: None,
            permission_mode: Some(domain::AccessMode::WorkspaceWrite),
            approval_policy: None,
            model: None,
            reasoning_effort: None,
            fast_mode: None,
        };
        let state = AppState::new(std::path::Path::new(":memory:")).expect("estado");
        state
            .ingest(lume_claude_session_event(&request, &native_id, None))
            .expect("sessão");
        // The hooks of each `claude --print` prompt report the CLI as source.
        let mut hook = lume_claude_session_event(&request, &native_id, None);
        hook.event = HookEventKind::Running;
        hook.source = Some(SessionSource::Cli);
        state.ingest(hook).expect("hook");

        let sessions = state.sessions().expect("sessões");
        assert_eq!(sessions.len(), 1);
        let session = &sessions[0];
        assert_eq!(session.id, format!("claude:{native_id}"));
        assert_eq!(session.source, SessionSource::Desktop);
        assert_eq!(session.control_origin, domain::SessionControlOrigin::Lume);
        assert_eq!(
            session.permission_profile.mode,
            domain::AccessMode::WorkspaceWrite
        );
        assert!(session.permission_profile.can_respond_from_lume);
    }

    #[test]
    fn active_codex_writer_has_an_actionable_resume_error() {
        let message =
            codex_resume_error("thread thread-1 already has an active writer (code -32600)".into());

        assert!(message.contains("still open in another Codex CLI or client"));
        assert!(!message.contains("-32600"));
    }

    #[test]
    fn resumed_session_starts_with_its_previous_agent_response() {
        let request = LaunchRequest {
            agent: IntegrationKind::Claude,
            working_directory: "/work/lume".into(),
            resume: true,
            resume_id: Some("claude-thread-1".into()),
            target: "terminal".into(),
            profile: None,
            initial_prompt: None,
            permission_mode: None,
            approval_policy: None,
            model: None,
            reasoning_effort: None,
            fast_mode: None,
        };
        let event = prepared_resume_preview_event(
            &request,
            &integrations::ResumePreview {
                response: "Resposta anterior.".into(),
                updated_at: 42,
            },
        )
        .expect("prévia retomada");

        assert!(matches!(event.event, HookEventKind::Activity));
        assert_eq!(event.last_response.as_deref(), Some("Resposta anterior."));
        assert_eq!(event.activities.len(), 1);
        assert_eq!(event.activities[0].created_at, 42);
        assert_eq!(
            event.activities[0].detail.as_deref(),
            Some("Resposta anterior.")
        );
    }

    #[test]
    fn git_actions_wait_only_for_a_local_agent_working_in_the_same_folder() {
        let root = std::env::temp_dir().join(format!("lume-git-busy-{}", std::process::id()));
        let project = root.join("project");
        let nested = project.join("src");
        let other = root.join("other");
        for folder in [&nested, &other] {
            std::fs::create_dir_all(folder).expect("pasta");
        }
        let event = |id: &str, kind: &str, folder: &std::path::Path| -> HookEvent {
            serde_json::from_value(serde_json::json!({
                "event": kind,
                "sessionId": id,
                "agent": "claude",
                "workingDirectory": folder.to_string_lossy(),
            }))
            .expect("evento")
        };
        let state = AppState::new(std::path::Path::new(":memory:")).expect("estado");
        let project_path = project.to_string_lossy().to_string();

        state.ingest(event("claude:idle", "waiting_for_input", &project)).expect("hook");
        state.ingest(event("claude:elsewhere", "running", &other)).expect("hook");
        assert!(!agents_working_in(&state, &project_path), "an idle agent or one in another folder does not block Git");

        // An agent running in a subfolder works inside the repository too.
        state.ingest(event("claude:nested", "running", &nested)).expect("hook");
        assert!(agents_working_in(&state, &project_path));
        assert!(agents_working_in(&state, &nested.to_string_lossy()), "nor can Git run from a subfolder of a busy repository");

        state.ingest(event("claude:nested", "completed", &nested)).expect("hook");
        assert!(!agents_working_in(&state, &project_path), "Git is free again once the agent finishes");

        let _ = std::fs::remove_dir_all(&root);
    }
}
