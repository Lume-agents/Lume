use std::{
    fs,
    io::Read,
    path::Path,
    sync::{mpsc, Arc, Mutex},
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    browser_server::BrowserControl,
    claude_control::{self, ClaudeModelCatalog, ClaudeModelSettings, ClaudeModelSources},
    codex_bridge::{CodexBridge, CodexThreadModelSettings},
    codex_permissions, discovery,
    domain::{
        AgentKind, AgentSession, PendingQuestion, PermissionAction, PermissionSettings,
        PromptAttachment, PromptAttachmentInput, PromptDelivery, QuestionAnswer,
        SessionControlOrigin, SessionModelOverride, SessionNoteLinks, SessionSource, SessionStatus,
    },
    integrations::{self, IntegrationKind},
    launcher::{self, LaunchRequest},
    note_previews, protocol, scheduler,
    state::AppState,
};

const MAX_PROMPT_ATTACHMENTS: usize = 4;
/// Below the 20 seconds a phone waits for a command's answer.
const RUN_ANSWER_LIMIT: std::time::Duration = std::time::Duration::from_secs(12);
const MAX_IMAGE_ATTACHMENT_BYTES: usize = 5 * 1024 * 1024;
const MAX_CHANGED_IMAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_FILE_ATTACHMENT_BYTES: usize = 25 * 1024 * 1024;
const MAX_PREVIEW_LENGTH: usize = 384 * 1024;

struct PreparedPromptAttachment {
    path: String,
    is_image: bool,
    display: PromptAttachment,
}

pub fn local_image_data_url(path: &str) -> Result<String, String> {
    image_data_url_within(path, MAX_IMAGE_ATTACHMENT_BYTES)
}

/// An image an agent created or changed, for the preview in the chat. Generated images are often larger than a photo
/// attached to a prompt, so the limit is higher.
pub fn changed_image_data_url(path: &str) -> Result<String, String> {
    image_data_url_within(path, MAX_CHANGED_IMAGE_BYTES)
}

fn image_data_url_within(path: &str, limit: usize) -> Result<String, String> {
    let path = fs::canonicalize(path).map_err(|_| "A imagem selecionada não existe".to_string())?;
    let error = format!("A imagem excede o limite de {} MB", limit / (1024 * 1024));
    let bytes = read_regular_file_bounded(&path, limit, &error)?;
    let mime = detected_image_mime(&bytes)
        .ok_or_else(|| "O arquivo selecionado não é uma imagem compatível".to_string())?;
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

fn read_bounded(reader: impl Read, limit: usize, too_large: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() > limit {
        return Err(too_large.to_string());
    }
    Ok(bytes)
}

fn read_regular_file_bounded(
    path: &Path,
    limit: usize,
    too_large: &str,
) -> Result<Vec<u8>, String> {
    let metadata = fs::metadata(path).map_err(|error| error.to_string())?;
    if !metadata.is_file() {
        return Err("Only regular files can be read".into());
    }
    if metadata.len() > limit as u64 {
        return Err(too_large.to_string());
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        // A file replaced by a FIFO between metadata and open must not hang the app.
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK);
    }
    let file = options.open(path).map_err(|error| error.to_string())?;
    if !file
        .metadata()
        .map_err(|error| error.to_string())?
        .is_file()
    {
        return Err("Only regular files can be read".into());
    }
    read_bounded(file, limit, too_large)
}

pub fn response_file_payload(
    state: &AppState,
    session_id: &str,
    attachment_id: &str,
) -> Result<serde_json::Value, String> {
    let session = state
        .sessions()?
        .into_iter()
        .find(|session| session.id == session_id)
        .ok_or_else(|| "Session not found".to_string())?;
    // From a prompt only the images, which the phone shows whole; what else was attached stays on the computer.
    let (from_prompt, attachment) = session
        .activities
        .iter()
        .filter(|activity| matches!(activity.kind.as_str(), "message" | "prompt"))
        .flat_map(|activity| activity.attachments.iter().map(|attachment| (activity.kind == "prompt", attachment)))
        .find(|(from_prompt, attachment)| attachment.id == attachment_id && (!from_prompt || attachment.mime_type.starts_with("image/")))
        .ok_or_else(|| "The response file is no longer available".to_string())?;
    let path = attachment
        .path
        .as_deref()
        .ok_or_else(|| "The response file has no local path".to_string())?;
    let path =
        fs::canonicalize(path).map_err(|_| "The response file no longer exists".to_string())?;
    if !path.is_file() {
        return Err("The response attachment is not a file".into());
    }
    let bytes = read_regular_file_bounded(
        &path,
        MAX_FILE_ATTACHMENT_BYTES,
        "The response file exceeds the 25 MB download limit",
    )?;
    if from_prompt && detected_image_mime(&bytes).is_none() {
        return Err("The attached file is not an image".into());
    }
    Ok(serde_json::json!({
        "attachmentId": attachment.id,
        "name": attachment.name,
        "mimeType": attachment.mime_type,
        "dataBase64": STANDARD.encode(bytes),
    }))
}

pub fn resolve_permission(
    state: &AppState,
    session_id: &str,
    permission_id: &str,
    action: PermissionAction,
) -> Result<(), String> {
    if crate::remote_sessions::is_remote(session_id) {
        return crate::remote_sessions::resolve_permission(session_id, permission_id, action);
    }
    ensure_monitor_control_available(&state.connected_session(session_id)?)?;
    state.resolve_permission(session_id, permission_id, action)
}

/// The errors that mean the permission is no longer pending, so whoever showed it is out of date.
pub fn is_stale_permission_error(error: &str) -> bool {
    error == "A sessão não possui uma permissão pendente" || error == "A permissão não corresponde à sessão"
}

pub fn resolve_question(
    state: &AppState,
    session_id: &str,
    question_id: &str,
    answers: Vec<QuestionAnswer>,
) -> Result<(), String> {
    if crate::remote_sessions::is_remote(session_id) {
        return crate::remote_sessions::resolve_question(session_id, question_id, answers);
    }
    ensure_monitor_control_available(&state.connected_session(session_id)?)?;
    state.resolve_question(session_id, question_id, answers)
}

fn ensure_monitor_control_available(session: &AgentSession) -> Result<(), String> {
    if protocol::is_unbound_codex_cli_monitor(session) {
        return Err("Esta conversa é somente monitorada; a CLI ainda não foi identificada".into());
    }
    Ok(())
}

pub fn open_session_source(
    state: &AppState,
    browser: &BrowserControl,
    session_id: &str,
) -> Result<(), String> {
    let session = state
        .sessions()?
        .into_iter()
        .find(|session| session.id == session_id)
        .ok_or_else(|| "Sessão não encontrada".to_string())?;
    match session.source {
        SessionSource::Web => browser.request_focus(session.id),
        SessionSource::Vscode => {
            let directory = session
                .working_directory
                .ok_or_else(|| "A sessão não informou a pasta do projeto".to_string())?;
            integrations::code_command()
                .args(["--reuse-window", &directory])
                .spawn()
                .map_err(|error| format!("Não foi possível abrir o VS Code: {error}"))?;
            Ok(())
        }
        _ => Err("O sistema não permite focar com segurança esta janela de terminal".into()),
    }
}

/// How long the checks before a Claude prompt may take. Each has its own shorter limit; this one is for what none foresaw.
const SEND_CHECKS_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(PartialEq)]
enum SendStage {
    Checking(&'static str),
    /// From here on the prompt goes to the agent, so giving up could send it twice.
    Committed,
    GivenUp,
}

/// One prompt on its way to an agent. Until it is committed, the sender can give up knowing it will not go out later.
struct SendAttempt(Mutex<SendStage>);

impl SendAttempt {
    fn new() -> Self {
        Self(Mutex::new(SendStage::Checking("looking for a running Claude")))
    }

    fn stage(&self) -> std::sync::MutexGuard<'_, SendStage> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Names the check that is running, for the log.
    fn step(&self, name: &'static str) {
        let mut stage = self.stage();
        if matches!(*stage, SendStage::Checking(_)) {
            *stage = SendStage::Checking(name);
        }
    }

    fn commit(&self) -> Result<(), String> {
        let mut stage = self.stage();
        if *stage == SendStage::GivenUp {
            return Err("The sender gave up on this prompt".into());
        }
        *stage = SendStage::Committed;
        Ok(())
    }

    /// The check it was stuck at, or None when the prompt is already going out.
    fn give_up(&self) -> Option<&'static str> {
        let mut stage = self.stage();
        let SendStage::Checking(name) = *stage else { return None };
        *stage = SendStage::GivenUp;
        Some(name)
    }
}

/// Runs a send apart from its caller, which gets an answer even if a check before the prompt never ends.
fn send_within(
    limit: Duration,
    send: impl FnOnce(&SendAttempt) -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    let attempt = Arc::new(SendAttempt::new());
    let (sender, receiver) = mpsc::channel();
    let running = attempt.clone();
    std::thread::Builder::new()
        .name("lume-send-prompt".into())
        .spawn(move || {
            let _ = sender.send(send(&running));
        })
        .map_err(|error| error.to_string())?;
    let ended = |_| "O envio do prompt terminou de forma inesperada".to_string();
    match receiver.recv_timeout(limit) {
        Ok(result) => result,
        Err(mpsc::RecvTimeoutError::Disconnected) => Err(ended(mpsc::RecvError)),
        Err(mpsc::RecvTimeoutError::Timeout) => match attempt.give_up() {
            Some(step) => {
                eprintln!("Prompt not sent: stuck for {limit:?} at: {step}");
                Err("O Claude Code não respondeu a tempo e a mensagem não foi enviada. Tente de novo.".into())
            }
            None => receiver.recv().map_err(ended)?,
        },
    }
}

#[allow(clippy::too_many_arguments)]
pub fn submit_prompt(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    browser: &BrowserControl,
    session_id: &str,
    prompt: &str,
    attachments: Vec<PromptAttachmentInput>,
    delivery: PromptDelivery,
    allow_local_paths: bool,
) -> Result<(), String> {
    let (app, state, bridge, browser) = (app.clone(), state.clone(), bridge.clone(), browser.clone());
    let (session_id, prompt) = (session_id.to_string(), prompt.to_string());
    send_within(SEND_CHECKS_TIMEOUT, move |attempt| {
        submit_prompt_attempt(
            attempt, &app, &state, &bridge, &browser, &session_id, &prompt, attachments, delivery, allow_local_paths,
        )
    })
}

#[allow(clippy::too_many_arguments)]
fn submit_prompt_attempt(
    attempt: &SendAttempt,
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    browser: &BrowserControl,
    session_id: &str,
    prompt: &str,
    attachments: Vec<PromptAttachmentInput>,
    delivery: PromptDelivery,
    allow_local_paths: bool,
) -> Result<(), String> {
    let prompt = prompt.trim();
    if prompt.is_empty() && attachments.is_empty() {
        return Err("Digite um prompt ou anexe um arquivo antes de enviar".into());
    }
    if prompt.len() > 16 * 1024 {
        return Err("O prompt excede o limite local de 16 KB".into());
    }
    // A session of another computer: the prompt goes back through the Relay, text only.
    if crate::remote_sessions::is_remote(session_id) {
        attempt.commit()?;
        if !attachments.is_empty() {
            return Err("Images cannot be sent to a session on another computer yet".into());
        }
        crate::remote_sessions::prompt(session_id, prompt)?;
        crate::protocol::emit_session_changed(app, session_id, None);
        return Ok(());
    }
    let session = state.connected_session(session_id)?;
    // Only a Claude prompt has checks before it that can be given up on.
    if session.agent != AgentKind::ClaudeCode || session.pending_question.is_some() {
        attempt.commit()?;
    }
    ensure_monitor_control_available(&session)?;
    if is_legacy_gemini_monitoring_only(&session.agent, &session.source) {
        return Err("A CLI legada do Gemini é somente monitorada pelo Lume".into());
    }
    if let Some(question) = session.pending_question.as_ref() {
        if !attachments.is_empty() {
            return Err("Responda à pergunta antes de anexar um arquivo".into());
        }
        let answers = question_answers_from_prompt(question, prompt)?;
        state.resolve_question(session_id, &question.id, answers)?;
        protocol::emit_sessions_changed(app);
        return Ok(());
    }
    if session.control_origin == SessionControlOrigin::External
        && session.source != SessionSource::Web
        && matches!(
            session.agent,
            AgentKind::Codex
                | AgentKind::ClaudeCode
                | AgentKind::OpenCode
                | AgentKind::Grok
                | AgentKind::Omp
        )
    {
        return Err(
            "This session is controlled by an external CLI. Transfer it to Lume before sending a prompt."
                .into(),
        );
    }
    if session.agent == AgentKind::Omp && session.control_origin == SessionControlOrigin::Lume {
        if !attachments.is_empty() {
            return Err("Oh My Pi prompt attachments are not supported yet".into());
        }
        let bridge = app.state::<crate::omp_rpc::OmpRpc>();
        let delivery = match delivery {
            PromptDelivery::Steer => "steer",
            PromptDelivery::Queue => "queue",
            PromptDelivery::NewTurn => "new_turn",
        };
        bridge.prompt(session_id, prompt, delivery)?;
        if delivery == "new_turn" {
            state.record_prompt_activity(session_id, prompt, Vec::new())?;
        }
        protocol::emit_sessions_changed(app);
        return Ok(());
    }
    // The Claude of a Lume that ended abruptly may still be working on this conversation. The message waits for it: a
    // second one would write to the same conversation at the same time.
    let session = match session.native_session_id.as_deref() {
        Some(native_id)
            if session.agent == AgentKind::ClaudeCode
                && session.control_origin == SessionControlOrigin::Lume
                && crate::claude_survivors::follow(app, state, &session.id, native_id) =>
        {
            state.connected_session(session_id)?
        }
        _ => session,
    };
    // A Claude chat whose turn ended without Lume hearing it: that turn is closed with a notice and
    // this message starts the next one instead of queueing behind nothing.
    let session = match session.native_session_id.as_deref() {
        Some(native_id) if launcher::claude_turn_stalled(&session) => {
            launcher::end_stalled_claude_turn(app, state, &session.id, native_id);
            state.connected_session(session_id)?
        }
        _ => session,
    };
    let is_running = matches!(
        session.status,
        SessionStatus::Running | SessionStatus::PermissionRequired
    );
    let attachment_inputs = attachments.clone();
    attempt.step("attachments");
    let attachments = prepare_prompt_attachments(app, attachments, allow_local_paths)?;
    let image_paths = attachments
        .iter()
        .filter(|attachment| attachment.is_image)
        .map(|attachment| attachment.path.clone())
        .collect::<Vec<_>>();
    let file_paths = attachments
        .iter()
        .filter(|attachment| !attachment.is_image)
        .map(|attachment| attachment.path.clone())
        .collect::<Vec<_>>();
    let codex_prompt = prompt_with_attachment_paths(prompt, &file_paths);
    let display_attachments = attachments
        .iter()
        .map(|attachment| attachment.display.clone())
        .collect::<Vec<_>>();
    let queued_for_later = is_running && delivery == PromptDelivery::Queue;
    let result = if is_running {
        attempt.commit()?;
        if session.agent == AgentKind::ClaudeCode
            && session.control_origin == SessionControlOrigin::Lume
        {
            // Each message is its own `claude --print`, so it waits for the running one.
            let all_paths = attachments
                .iter()
                .map(|attachment| attachment.path.clone())
                .collect::<Vec<_>>();
            let full_prompt = prompt_with_attachment_paths(prompt, &all_paths);
            let activity_id = format!("local:{}:queued:{}", session.id, crate::state::now_millis());
            state.record_queued_prompt_activity(
                &session.id,
                &activity_id,
                prompt,
                display_attachments,
            )?;
            if delivery == PromptDelivery::Steer {
                // Steer: a live process takes the message into the running turn and it shows as sent;
                // without one, the running message stops so this one goes now.
                let delivered = crate::claude_session::get(&session.id)
                    .is_some_and(|live| live.send_prompt(&full_prompt).is_ok());
                if delivered {
                    state.promote_queued_prompt_activity(&session.id, &activity_id)?;
                    protocol::emit_sessions_changed(app);
                    return Ok(());
                }
                launcher::queue_claude_prompt_first(&session.id, activity_id, full_prompt);
                return send_queued_claude_prompt_now(app, state, &session);
            }
            // Queue: the message waits for the running one to end.
            launcher::queue_claude_prompt(&session.id, activity_id, full_prompt);
            if !launcher::claude_turn_alive(&session.id) {
                // Nothing is really running (the status was stale): it goes now.
                launcher::run_next_queued_claude_prompt(app, state, &session.id, true)?;
            }
            protocol::emit_sessions_changed(app);
            return Ok(());
        }
        if let Some(acp) = acp_for(app, &session) {
            return queue_acp_prompt(app, state, acp, &session, prompt, &attachments, delivery);
        }
        if session.agent != AgentKind::Codex {
            return Err(
                "This running agent cannot receive queued or side prompts through Lume yet".into(),
            );
        }
        let thread_id = session
            .native_session_id
            .clone()
            .ok_or_else(|| "The Codex session did not provide its thread id".to_string())?;
        match delivery {
            PromptDelivery::Steer => {
                match bridge.steer_prompt(&thread_id, &codex_prompt, &image_paths, state, app) {
                    // The turn ended without Lume hearing it: the message starts a new one.
                    Err(error) if is_no_active_prompt(&error) => {
                        state.mark_prompt_interrupted(session_id)?;
                        return submit_prompt_attempt(
                            attempt,
                            app,
                            state,
                            bridge,
                            browser,
                            session_id,
                            prompt,
                            attachment_inputs,
                            PromptDelivery::NewTurn,
                            allow_local_paths,
                        );
                    }
                    other => other,
                }
            }
            PromptDelivery::Queue => {
                let mut profile = session.permission_profile.clone();
                profile.can_respond_from_lume = true;
                let activity_id =
                    format!("local:{}:queued:{}", session.id, crate::state::now_millis());
                state.record_queued_prompt_activity(
                    &session.id,
                    &activity_id,
                    prompt,
                    display_attachments.clone(),
                )?;
                state.persist_queued_prompt(&session.id, &activity_id, &thread_id)?;
                if let Err(error) = bridge.queue_prompt(
                    &session.id,
                    &activity_id,
                    &thread_id,
                    &codex_prompt,
                    &image_paths,
                    profile,
                ) {
                    let _ = state.clear_queued_prompt(&activity_id);
                    let _ = state.mark_queued_prompt_needs_attention(&session.id, &activity_id);
                    return Err(error);
                }
                Ok(())
            }
            PromptDelivery::NewTurn => {
                return Err("Choose Steer now or Queue next while Codex is running".into());
            }
        }
    } else if session.source == SessionSource::Web {
        if !attachments.is_empty() {
            return Err("Esta origem web ainda não aceita arquivos pelo Lume".into());
        }
        browser.request_prompt(session.id.clone(), prompt.to_string())?;
        browser.request_focus(session.id.clone())
    } else if let Some(acp) = acp_for(app, &session) {
        if session.control_origin != SessionControlOrigin::Lume {
            return Err("Esta sessão externa não está sob controle do Lume".into());
        }
        // The last turn may still be closing: the message waits for it instead of failing.
        if session
            .native_session_id
            .as_deref()
            .is_some_and(|native_id| acp.is_busy(native_id))
        {
            return queue_acp_prompt(
                app,
                state,
                acp,
                &session,
                prompt,
                &attachments,
                PromptDelivery::Queue,
            );
        }
        let native_id = session
            .native_session_id
            .as_deref()
            .ok_or("Sessão sem ID nativo")?;
        let cwd = session
            .working_directory
            .as_deref()
            .ok_or("Sessão sem pasta de projeto")?;
        acp.prompt(
            native_id,
            cwd,
            prompt.to_string(),
            acp_prompt_files(&session, native_id, cwd, &attachments),
        )
    } else if session.agent == AgentKind::Antigravity && session.source == SessionSource::Desktop {
        let native_id = session
            .native_session_id
            .as_deref()
            .ok_or("Conversa do Antigravity sem ID")?;
        let cwd = session
            .working_directory
            .as_deref()
            .ok_or("Conversa do Antigravity sem pasta")?;
        let attachment_paths = crate::antigravity_stream::stage_prompt_attachments(
            native_id,
            cwd,
            &attachments
                .iter()
                .map(|attachment| attachment.path.clone())
                .collect::<Vec<_>>(),
        );
        let full_prompt = prompt_with_attachment_paths(prompt, &attachment_paths);
        app.state::<crate::antigravity_stream::AntigravityStream>()
            .prompt(native_id, cwd, &full_prompt)
    } else if session.agent == AgentKind::Codex {
        let mut profile = session.permission_profile.clone();
        profile.can_respond_from_lume = true;
        profile.available_actions = vec![
            PermissionAction::AllowOnce,
            PermissionAction::AllowSession,
            PermissionAction::Deny,
        ];
        let thread_id = session
            .native_session_id
            .clone()
            .ok_or_else(|| "A sessão do Codex não informou a thread".to_string())?;
        let first_attempt = retry_while_writer_is_active(|| {
            bridge.submit_prompt(
                &thread_id,
                &codex_prompt,
                &image_paths,
                profile.clone(),
                state.clone(),
                app.clone(),
            )
        });
        if let Err(error) = first_attempt {
            if !is_missing_codex_rollout(&error) {
                return Err(error);
            }
            let working_directory = session.working_directory.as_deref().ok_or_else(|| {
                "The Codex session has no project directory to reconnect".to_string()
            })?;
            let model_settings = state.session_model_override(&session.id)?;
            bridge.recover_thread_and_submit_prompt(
                &session.id,
                working_directory,
                &codex_prompt,
                &image_paths,
                profile,
                model_settings,
                state.clone(),
                app.clone(),
            )
        } else {
            Ok(())
        }
    } else {
        let agent = match session.agent {
            AgentKind::ClaudeCode => IntegrationKind::Claude,
            AgentKind::Antigravity => IntegrationKind::Antigravity,
            AgentKind::OpenCode => IntegrationKind::OpenCode,
            AgentKind::Grok => IntegrationKind::Grok,
            AgentKind::DeepSeek => IntegrationKind::DeepSeek,
            AgentKind::Gemini => IntegrationKind::Gemini,
            AgentKind::Omp => return Err("Oh My Pi sessions are monitored only".into()),
            AgentKind::Codex => unreachable!(),
            AgentKind::ChatGpt | AgentKind::Claude | AgentKind::Unknown => {
                return Err("Este agente não oferece retomada direta pelo Lume".into());
            }
        };
        let resume_id = session
            .native_session_id
            .clone()
            .ok_or_else(|| "A sessão não informou um identificador para retomada".to_string())?;
        let working_directory = session
            .working_directory
            .clone()
            .ok_or_else(|| "A sessão não informou a pasta do projeto".to_string())?;
        let preferences = state.preferences()?;
        let target = if session.source == SessionSource::Vscode {
            "vscode".to_string()
        } else {
            preferences.launch_target
        };
        let executable = integrations::lume_executable()?;
        let app_data_dir = app
            .path()
            .app_data_dir()
            .map_err(|error| error.to_string())?;
        let attachment_paths = attachments
            .iter()
            .map(|attachment| attachment.path.clone())
            .collect::<Vec<_>>();
        let prompt = prompt_with_attachment_paths(prompt, &attachment_paths);
        if agent == IntegrationKind::Claude {
            attempt.step("model and login check");
            let (request, permission_mode) = claude_launch_request(state, &session, &prompt)?;
            attempt.commit()?;
            // Messages a cancel left queued stay paused until you send them.
            let recorded = if session.source != SessionSource::Web {
                Some(state.record_prompt_activity_reversible(
                    &session.id,
                    &prompt,
                    display_attachments.clone(),
                )?)
            } else {
                None
            };
            let launched = launcher::launch_claude_prompt(
                request,
                app.clone(),
                state.clone(),
                session.id.clone(),
                permission_mode,
            );
            // A message that was refused was never sent: it leaves the chat, and the session is not
            // left "running" with nothing running.
            if let (Err(_), Some(recorded)) = (&launched, &recorded) {
                let _ = state.undo_prompt_activity(&session.id, recorded);
                protocol::emit_sessions_changed(app);
            }
            launched
        } else {
            let request = LaunchRequest {
                agent,
                working_directory,
                resume: true,
                resume_id: Some(resume_id),
                target,
                profile: None,
                initial_prompt: Some(prompt.clone()),
                permission_mode: None,
                approval_policy: None,
                model: None,
                reasoning_effort: None,
                fast_mode: None,
            };
            launcher::launch(request, &executable, &app_data_dir, None)
        }
    };
    result?;
    if !queued_for_later
        && session.source != SessionSource::Web
        && session.agent != AgentKind::ClaudeCode
    {
        state.record_prompt_activity(&session.id, prompt, display_attachments)?;
    }
    protocol::emit_sessions_changed(app);
    Ok(())
}

fn is_legacy_gemini_monitoring_only(agent: &AgentKind, source: &SessionSource) -> bool {
    *agent == AgentKind::Gemini && *source != SessionSource::Web
}

fn is_missing_codex_rollout(error: &str) -> bool {
    let normalized = error.to_ascii_lowercase();
    normalized.contains("rollout not found")
        || (normalized.contains("no rollout") && normalized.contains("thread"))
}

fn is_active_codex_writer(error: &str) -> bool {
    error.to_ascii_lowercase().contains("active writer")
}

const ACTIVE_WRITER_MESSAGE: &str = "Esta conversa ainda está aberta em outra CLI do Codex, ou o Codex ainda não a liberou depois que ela fechou. Feche a CLI externa, aguarde alguns segundos e tente de novo.";

/// Codex keeps a thread attached to its last writer for a while after a CLI closes, so a request that
/// meets "active writer" is retried for a few seconds before it is reported as a conflict.
fn retry_while_writer_is_active<T>(
    mut operation: impl FnMut() -> Result<T, String>,
) -> Result<T, String> {
    const ATTEMPTS: u32 = 40;
    let mut attempt = 0;
    loop {
        match operation() {
            Err(error) if is_active_codex_writer(&error) => {
                attempt += 1;
                if attempt >= ATTEMPTS {
                    return Err(ACTIVE_WRITER_MESSAGE.into());
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            other => return other,
        }
    }
}

pub fn interrupt_prompt(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    session_id: &str,
) -> Result<(), String> {
    if crate::remote_sessions::is_remote(session_id) {
        return crate::remote_sessions::interrupt(session_id);
    }
    let session = state.connected_session(session_id)?;
    if session.control_origin != SessionControlOrigin::Lume {
        return Err("Only Lume-controlled sessions can be interrupted safely".into());
    }
    if !matches!(
        session.status,
        SessionStatus::Running | SessionStatus::PermissionRequired
    ) {
        return Err("This agent does not have a prompt running right now".into());
    }
    if !supports_safe_prompt_interrupt(&session.agent, &session.source) {
        return Err("This agent does not expose safe prompt interruption through Lume yet".into());
    }
    if session.agent == AgentKind::Codex {
        let thread_id = session
            .native_session_id
            .as_deref()
            .ok_or_else(|| "The Codex session did not provide its thread id".to_string())?;
        if let Err(error) = bridge.interrupt_prompt(thread_id, state, app) {
            if !is_no_active_prompt(&error) {
                return Err(error);
            }
        }
    } else if session.agent == AgentKind::Omp {
        if let Err(error) = app.state::<crate::omp_rpc::OmpRpc>().command(
            session_id,
            "abort",
            serde_json::json!({}),
        ) {
            if !is_no_active_prompt(&error) {
                return Err(error);
            }
        }
    } else if let Some(acp) = acp_for(app, &session) {
        let native_id = session
            .native_session_id
            .as_deref()
            .ok_or("ACP session ID missing")?;
        if let Err(error) = acp.cancel(native_id) {
            if !is_no_active_prompt(&error) {
                return Err(error);
            }
        }
    } else if session.agent == AgentKind::Antigravity && session.source == SessionSource::Desktop {
        let native_id = session
            .native_session_id
            .as_deref()
            .ok_or("Antigravity conversation ID missing")?;
        app.state::<crate::antigravity_stream::AntigravityStream>()
            .stop(native_id)?;
    } else if session.agent == AgentKind::ClaudeCode {
        let native_session_id = session
            .native_session_id
            .as_deref()
            .ok_or_else(|| "The Claude session did not provide its session id".to_string())?;
        if let Err(error) = interrupt_claude_prompt(
            session_id,
            native_session_id,
            &session.agent,
            launcher::ClaudeInterrupt::Cancel,
        ) {
            // Nothing of Lume's is working on it: the turn already ended without Lume hearing it,
            // so the stop only has to bring the chat back.
            if launcher::claude_turn_alive(session_id) {
                return Err(error);
            }
            launcher::pause_claude_queue(session_id);
        }
    }
    state.mark_prompt_interrupted(session_id)?;
    protocol::emit_sessions_changed(app);
    Ok(())
}

/// Stops a Lume-controlled Claude prompt: the live process gets the control protocol's interrupt, so its
/// background tasks survive; a `claude --print` run is ended as before.
fn interrupt_claude_prompt(
    session_id: &str,
    native_id: &str,
    agent: &AgentKind,
    kind: launcher::ClaudeInterrupt,
) -> Result<(), String> {
    launcher::note_claude_interrupt(session_id, kind);
    let result = crate::claude_session::interrupt(session_id)
        .unwrap_or_else(|| discovery::interrupt_resumed_prompt_process(native_id, agent));
    if result.is_err() {
        launcher::forget_claude_interrupt(session_id);
    }
    result
}

fn supports_safe_prompt_interrupt(agent: &AgentKind, source: &SessionSource) -> bool {
    match agent {
        AgentKind::Codex => source != &SessionSource::Web,
        // A Lume-owned conversation (Desktop) runs each prompt as the same
        // `claude --print` process a CLI session does.
        AgentKind::ClaudeCode => matches!(source, SessionSource::Cli | SessionSource::Desktop),
        AgentKind::OpenCode | AgentKind::Grok => source == &SessionSource::Desktop,
        AgentKind::Antigravity => source == &SessionSource::Desktop,
        AgentKind::Omp => source == &SessionSource::Desktop,
        _ => false,
    }
}

fn is_no_active_prompt(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    error.contains("does not have a prompt running")
        || error.contains("no active turn")
        || error.contains("turn is not active")
        || error.contains("acp agent is not running")
        || error.contains("rpc session is not running")
}

pub fn session_collaboration_mode(
    state: &AppState,
    bridge: &CodexBridge,
    session_id: &str,
) -> Result<String, String> {
    let session = state.connected_session(session_id)?;
    if session.agent != AgentKind::Codex {
        return Err("Collaboration modes are only available for Codex sessions".into());
    }
    if session.control_origin != SessionControlOrigin::Lume {
        return Err("Take control of this external CLI before changing its mode".into());
    }
    let thread_id = session
        .native_session_id
        .as_deref()
        .ok_or_else(|| "The Codex session did not provide its thread id".to_string())?;
    bridge.collaboration_mode(thread_id)
}

pub fn set_session_collaboration_mode(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    session_id: &str,
    mode: &str,
) -> Result<String, String> {
    let session = state.connected_session(session_id)?;
    if session.agent != AgentKind::Codex {
        return Err("Collaboration modes are only available for Codex sessions".into());
    }
    if session.control_origin != SessionControlOrigin::Lume {
        return Err("Take control of this external CLI before changing its mode".into());
    }
    let thread_id = session
        .native_session_id
        .as_deref()
        .ok_or_else(|| "The Codex session did not provide its thread id".to_string())?;
    let mode = bridge.set_collaboration_mode(thread_id, mode, state, app)?;
    protocol::emit_sessions_changed(app);
    Ok(mode)
}

pub fn session_slash_commands(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    session_id: &str,
) -> Result<Vec<crate::agent_commands::AgentSlashCommand>, String> {
    if crate::remote_sessions::is_remote(session_id) {
        return crate::remote_sessions::slash_commands(session_id);
    }
    let session = state.connected_session(session_id)?;
    let Some(cwd) = session.working_directory.as_deref() else {
        return Ok(Vec::new());
    };
    match session.agent {
        AgentKind::ClaudeCode => crate::agent_commands::claude_commands(cwd),
        AgentKind::Codex => crate::agent_commands::codex_commands(cwd, || bridge.list_skills(cwd)),
        AgentKind::OpenCode => {
            let mut commands = match session.native_session_id.as_deref() {
                Some(native_id) => acp_bridge(app, &session.agent)?
                    .slash_commands(native_id, cwd)
                    .unwrap_or_default(),
                None => Vec::new(),
            };
            for command in crate::agent_commands::opencode_commands(cwd)? {
                if !commands.iter().any(|known| known.name == command.name) {
                    commands.push(command);
                }
            }
            Ok(commands)
        }
        AgentKind::Grok => match session.native_session_id.as_deref() {
            Some(native_id) => acp_bridge(app, &session.agent)?.slash_commands(native_id, cwd),
            None => Ok(Vec::new()),
        },
        AgentKind::Antigravity => {
            let mut commands = match (acp_for(app, &session), session.native_session_id.as_deref())
            {
                (Some(acp), Some(native_id)) => {
                    acp.slash_commands(native_id, cwd).unwrap_or_default()
                }
                _ => Vec::new(),
            };
            // The agent announces its own commands; skills and workflows in the project add to them.
            for command in crate::agent_commands::antigravity_commands(cwd)? {
                if !commands.iter().any(|known| known.name == command.name) {
                    commands.push(command);
                }
            }
            Ok(commands)
        }
        _ => Ok(Vec::new()),
    }
}

pub fn session_model_settings(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    session_id: &str,
) -> Result<CodexThreadModelSettings, String> {
    if crate::remote_sessions::is_remote(session_id) {
        return crate::remote_sessions::model_settings(session_id);
    }
    let session = state.connected_session(session_id)?;
    // The desktop asks for Claude's settings on their own; the phone and other computers ask here for any agent.
    if session.agent == AgentKind::ClaudeCode {
        return claude_session_model_settings(state, session_id).map(Into::into);
    }
    if session.agent == AgentKind::Omp {
        if session.control_origin != SessionControlOrigin::Lume {
            return Err("Take control of this external CLI before changing its model".into());
        }
        let managed = app.state::<crate::omp_rpc::OmpRpc>();
        let state_data = managed.command(session_id, "get_state", serde_json::json!({}))?;
        let catalog = managed.command(session_id, "get_available_models", serde_json::json!({}))?;
        let levels = managed.command(
            session_id,
            "get_available_thinking_levels",
            serde_json::json!({}),
        )?;
        return omp_model_settings(&state_data, &catalog, &levels);
    }
    if let Some(acp) = acp_for(app, &session) {
        if session.control_origin != SessionControlOrigin::Lume {
            return Err("Retome esta sessão pelo Lume antes de alterar o modelo".into());
        }
        return acp.model_settings(
            session
                .native_session_id
                .as_deref()
                .ok_or("Sessão sem ID nativo")?,
            session
                .working_directory
                .as_deref()
                .ok_or("Sessão sem pasta de projeto")?,
        );
    }
    if session.agent == AgentKind::Antigravity {
        if session.control_origin != SessionControlOrigin::Lume
            || session.source != SessionSource::Desktop
        {
            return Err(
                "Retome esta sessão do Antigravity pelo Lume antes de alterar o modelo".into(),
            );
        }
        let native_id = session
            .native_session_id
            .as_deref()
            .ok_or("Sessão Antigravity sem ID nativo")?;
        let mut settings = app
            .state::<crate::antigravity_stream::AntigravityStream>()
            .model_settings(native_id)?;
        let selected = state.session_model_override(session_id)?;
        crate::antigravity_stream::apply_model_override(&mut settings, &selected);
        return Ok(settings);
    }
    if session.agent != AgentKind::Codex {
        return Err("Model settings are unavailable for this session".into());
    }
    if session.control_origin != SessionControlOrigin::Lume {
        return Err("Take control of this external CLI before changing its model".into());
    }
    let thread_id = session
        .native_session_id
        .as_deref()
        .ok_or_else(|| "The Codex session did not provide its thread id".to_string())?;
    let mut settings = bridge.thread_model_settings(thread_id)?;
    apply_pending_model_override(state, session_id, &mut settings)?;
    Ok(settings)
}
fn omp_model_settings(
    state: &serde_json::Value,
    catalog: &serde_json::Value,
    levels: &serde_json::Value,
) -> Result<CodexThreadModelSettings, String> {
    let current = state["model"].clone();
    let selected_model = format!(
        "{}/{}",
        current["provider"].as_str().unwrap_or_default(),
        current["id"].as_str().unwrap_or_default()
    );
    let supported = levels["levels"].as_array().cloned().unwrap_or_default();
    let supported = supported
        .iter()
        .filter_map(Value::as_str)
        .map(|value| crate::codex_bridge::CodexReasoningEffortOption {
            value: value.to_string(),
            description: value.to_string(),
        })
        .collect::<Vec<_>>();
    let models = catalog["models"]
        .as_array()
        .or_else(|| catalog.as_array())
        .into_iter()
        .flatten()
        .map(|model| {
            let name = model["name"]
                .as_str()
                .or(model["id"].as_str())
                .unwrap_or("Model");
            crate::codex_bridge::CodexModelOption {
                model: format!(
                    "{}/{}",
                    model["provider"].as_str().unwrap_or_default(),
                    model["id"].as_str().unwrap_or_default()
                ),
                display_name: name.to_string(),
                description: model["description"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string(),
                is_default: format!(
                    "{}/{}",
                    model["provider"].as_str().unwrap_or_default(),
                    model["id"].as_str().unwrap_or_default()
                ) == selected_model,
                default_reasoning_effort: model["reasoning"]
                    .as_str()
                    .unwrap_or("medium")
                    .to_string(),
                supported_reasoning_efforts: supported.clone(),
            }
        })
        .collect();
    Ok(CodexThreadModelSettings {
        model: selected_model,
        reasoning_effort: state["thinkingLevel"].as_str().map(str::to_string),
        service_tier: None,
        models,
        session_modes: None,
    })
}

pub fn set_session_model_settings(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    session_id: &str,
    model: &str,
    effort: &str,
) -> Result<CodexThreadModelSettings, String> {
    if crate::remote_sessions::is_remote(session_id) {
        return crate::remote_sessions::set_model_settings(session_id, model, effort);
    }
    let session = state.connected_session(session_id)?;
    if session.agent == AgentKind::ClaudeCode {
        return set_claude_session_model_settings(app, state, session_id, Some(model), Some(effort))
            .map(Into::into);
    }
    if session.agent == AgentKind::Omp {
        if session.control_origin != SessionControlOrigin::Lume {
            return Err("Take control of this external CLI before changing its model".into());
        }
        let (provider, model_id) = model
            .split_once('/')
            .ok_or("Choose an available provider/model pair")?;
        if provider.trim().is_empty() || model_id.trim().is_empty() {
            return Err("Choose an available provider/model pair".into());
        }
        let managed = app.state::<crate::omp_rpc::OmpRpc>();
        let catalog = managed.command(session_id, "get_available_models", serde_json::json!({}))?;
        let available = catalog["models"]
            .as_array()
            .or_else(|| catalog.as_array())
            .is_some_and(|models| {
                models.iter().any(|item| {
                    item["provider"].as_str() == Some(provider)
                        && item["id"].as_str() == Some(model_id)
                })
            });
        if !available {
            return Err(format!("Model not found: {provider}/{model_id}"));
        }
        managed.command(
            session_id,
            "set_model",
            serde_json::json!({"provider":provider,"modelId":model_id}),
        )?;
        let effort = effort.trim();
        let selected_effort = if effort.is_empty() { "inherit" } else { effort };
        let levels = [
            "inherit", "off", "minimal", "low", "medium", "high", "xhigh", "max",
        ];
        if !levels.contains(&selected_effort) {
            return Err("Unsupported omp thinking level".into());
        }
        managed.command(
            session_id,
            "set_thinking_level",
            serde_json::json!({"level":selected_effort}),
        )?;
        state.set_session_model_override(
            session_id,
            SessionModelOverride {
                model: Some(model.to_string()),
                reasoning_effort: Some(selected_effort.to_string()),
            },
        )?;
        protocol::emit_sessions_changed(app);
        return session_model_settings(app, state, bridge, session_id);
    }
    if let Some(acp) = acp_for(app, &session) {
        if session.control_origin != SessionControlOrigin::Lume {
            return Err("Retome esta sessão pelo Lume antes de alterar o modelo".into());
        }
        let settings = acp.set_model_settings(
            session
                .native_session_id
                .as_deref()
                .ok_or("Sessão sem ID nativo")?,
            session
                .working_directory
                .as_deref()
                .ok_or("Sessão sem pasta de projeto")?,
            model,
            effort,
        )?;
        // Kept so a restarted agent resumes the conversation with the same choice.
        state.set_session_model_override(
            session_id,
            SessionModelOverride {
                model: Some(settings.model.clone()),
                reasoning_effort: settings.reasoning_effort.clone(),
            },
        )?;
        protocol::emit_sessions_changed(app);
        return Ok(settings);
    }
    if session.agent == AgentKind::Antigravity {
        if session.control_origin != SessionControlOrigin::Lume
            || session.source != SessionSource::Desktop
        {
            return Err(
                "Retome esta sessão do Antigravity pelo Lume antes de alterar o modelo".into(),
            );
        }
        let native_id = session
            .native_session_id
            .as_deref()
            .ok_or("Sessão Antigravity sem ID nativo")?;
        let mut settings = app
            .state::<crate::antigravity_stream::AntigravityStream>()
            .model_settings(native_id)?;
        let selected =
            crate::antigravity_stream::validate_model_selection(&mut settings, model, effort)?;
        state.set_session_model_override(session_id, selected)?;
        protocol::emit_sessions_changed(app);
        return Ok(settings);
    }
    if session.agent != AgentKind::Codex {
        return Err("Model settings are unavailable for this session".into());
    }
    if session.control_origin != SessionControlOrigin::Lume {
        return Err("Take control of this external CLI before changing its model".into());
    }
    let thread_id = session
        .native_session_id
        .as_deref()
        .ok_or_else(|| "The Codex session did not provide its thread id".to_string())?;
    let running = matches!(
        session.status,
        SessionStatus::Running | SessionStatus::PermissionRequired
    );
    // Validate the explicit selection against the catalog, not a resumed copy
    // of the current thread. Resuming here would repeat the writer/replay work
    // performed by the update below and subscribe a throwaway connection.
    let mut settings = bridge.default_model_settings()?;
    validate_model_selection(&mut settings, model, effort)?;
    if !running {
        match retry_while_writer_is_active(|| {
            bridge.set_thread_model_settings(
                thread_id,
                &settings.model,
                settings.reasoning_effort.as_deref().unwrap_or_default(),
                &settings.models,
            )
        }) {
            Ok(updated) => settings = updated,
            Err(error) if is_missing_codex_rollout(&error) => {}
            Err(error) => return Err(error),
        }
    }
    state.set_session_model_override(
        session_id,
        SessionModelOverride {
            model: Some(settings.model.clone()),
            reasoning_effort: settings.reasoning_effort.clone(),
        },
    )?;
    protocol::emit_sessions_changed(app);
    Ok(settings)
}

fn is_acp_agent(agent: &AgentKind) -> bool {
    matches!(agent, AgentKind::OpenCode | AgentKind::Grok)
}

/// The ACP bridge that drives `session`: OpenCode and Grok always, and a Lume-driven Antigravity
/// conversation when its CLI speaks ACP. An older Antigravity CLI keeps the stream.
fn acp_for<'a>(
    app: &'a AppHandle,
    session: &AgentSession,
) -> Option<&'a crate::acp_bridge::AcpBridge> {
    let bridges = app.state::<crate::acp_bridge::AcpBridges>().inner();
    if is_acp_agent(&session.agent) {
        return bridges.for_agent(&session.agent);
    }
    if session.agent != AgentKind::Antigravity
        || session.source != SessionSource::Desktop
        || !bridges.antigravity.available()
    {
        return None;
    }
    // A conversation the stream still runs moves to ACP: the two must not drive it at once.
    if let Some(native_id) = session.native_session_id.as_deref() {
        let _ = app
            .state::<crate::antigravity_stream::AntigravityStream>()
            .stop(native_id);
    }
    Some(&bridges.antigravity)
}

fn acp_bridge<'a>(
    app: &'a AppHandle,
    agent: &AgentKind,
) -> Result<&'a crate::acp_bridge::AcpBridge, String> {
    app.state::<crate::acp_bridge::AcpBridges>()
        .inner()
        .for_agent(agent)
        .ok_or_else(|| "Este agente não é controlado pelo ACP".into())
}

pub fn set_session_agent_mode(
    app: &AppHandle,
    state: &AppState,
    session_id: &str,
    mode: &str,
) -> Result<CodexThreadModelSettings, String> {
    let session = state
        .sessions()?
        .into_iter()
        .find(|session| session.id == session_id)
        .ok_or("Sessão não encontrada")?;
    let acp = acp_for(app, &session)
        .filter(|_| session.control_origin == SessionControlOrigin::Lume)
        .ok_or("Este seletor de modo requer uma sessão ACP controlada pelo Lume")?;
    acp.set_mode(
        session
            .native_session_id
            .as_deref()
            .ok_or("Sessão sem ID nativo")?,
        session
            .working_directory
            .as_deref()
            .ok_or("Sessão sem pasta de projeto")?,
        mode,
    )
}

fn apply_pending_model_override(
    state: &AppState,
    session_id: &str,
    settings: &mut CodexThreadModelSettings,
) -> Result<(), String> {
    let selected = state.session_model_override(session_id)?;
    if let Some(model) = selected.model {
        let effort = selected.reasoning_effort.unwrap_or_default();
        validate_model_selection(settings, &model, &effort)?;
    }
    Ok(())
}

fn validate_model_selection(
    settings: &mut CodexThreadModelSettings,
    model: &str,
    effort: &str,
) -> Result<(), String> {
    let selected = settings
        .models
        .iter()
        .find(|option| option.model == model)
        .ok_or_else(|| "The selected Codex model is not available for this account".to_string())?;
    let effort = if effort.trim().is_empty() {
        selected.default_reasoning_effort.as_str()
    } else {
        effort
    };
    if !selected
        .supported_reasoning_efforts
        .iter()
        .any(|option| option.value == effort)
    {
        return Err("The selected reasoning effort is not supported by this model".into());
    }
    settings.model = model.to_string();
    settings.reasoning_effort = Some(effort.to_string());
    Ok(())
}

/// The effort a chat keeps when Fast mode moves it to a model that has it: the one picked for the chat,
/// otherwise the one the chat runs with now, as long as the new model offers it. Only when it does not is
/// the new model's own default used, so turning Fast on does not raise (or lower) the effort by itself.
fn effort_for_fast_model(
    picked: Option<&str>,
    current: Option<&str>,
    model: &claude_control::ClaudeModelOption,
) -> Option<String> {
    picked
        .into_iter()
        .chain(current)
        .find(|effort| {
            model
                .supported_reasoning_efforts
                .iter()
                .any(|option| option.value == *effort)
        })
        .map(str::to_string)
        .or_else(|| Some(model.default_reasoning_effort.clone()))
}

pub fn set_session_fast_mode(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    session_id: &str,
    enabled: bool,
) -> Result<bool, String> {
    let session = state.connected_session(session_id)?;
    if matches!(
        session.status,
        SessionStatus::Running | SessionStatus::PermissionRequired
    ) {
        return Err("Wait for the current task to finish before changing Fast mode".into());
    }
    match session.agent {
        AgentKind::Codex => {
            if session.control_origin != SessionControlOrigin::Lume {
                return Err("Fast mode requires a Codex session controlled by Lume".into());
            }
            let thread_id = session
                .native_session_id
                .as_deref()
                .ok_or_else(|| "The Codex session did not provide its thread id".to_string())?;
            bridge.set_thread_fast_mode(thread_id, enabled)
        }
        AgentKind::ClaudeCode => {
            if session.control_origin != SessionControlOrigin::Lume {
                return Err(
                    "Take control of this Claude Code session before changing Fast mode".into(),
                );
            }
            if enabled {
                let mut selected = state.session_model_override(session_id)?;
                let settings = effective_claude_model_settings(state, &session)?;
                let current_model_supports_fast = settings
                    .models
                    .iter()
                    .any(|option| option.model == settings.model && option.supports_fast_mode);
                if !current_model_supports_fast {
                    let model = settings
                        .models
                        .iter()
                        .find(|option| option.supports_fast_mode)
                        .ok_or_else(|| {
                            "Fast mode needs Claude Opus 5.5, Opus 5, or Opus 4.8 in the Claude Code model list".to_string()
                        })?;
                    let effort = effort_for_fast_model(
                        selected.reasoning_effort.as_deref(),
                        settings.reasoning_effort.as_deref(),
                        model,
                    );
                    selected.model = Some(model.model.clone());
                    selected.reasoning_effort = effort;
                    state.set_session_model_override(session_id, selected)?;
                }
            }
            state.set_session_fast_mode_override(session_id, enabled)?;
            protocol::emit_sessions_changed(app);
            Ok(enabled)
        }
        _ => Err("Fast mode is unavailable for this agent".into()),
    }
}

pub fn session_fast_mode(
    state: &AppState,
    bridge: &CodexBridge,
    session_id: &str,
) -> Result<bool, String> {
    let session = state.connected_session(session_id)?;
    match session.agent {
        AgentKind::Codex => {
            let thread_id = session
                .native_session_id
                .as_deref()
                .ok_or_else(|| "The Codex session did not provide its thread id".to_string())?;
            let settings = bridge.thread_model_settings(thread_id)?;
            Ok(matches!(
                settings.service_tier.as_deref(),
                Some("fast" | "priority")
            ))
        }
        AgentKind::ClaudeCode => {
            if let Some(enabled) = state.session_fast_mode_override(session_id)? {
                return Ok(enabled);
            }
            Ok(
                integrations::claude_settings(session.working_directory.as_deref())
                    .get("fastMode")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            )
        }
        _ => Err("Fast mode is unavailable for this agent".into()),
    }
}

pub fn claude_session_model_settings(
    state: &AppState,
    session_id: &str,
) -> Result<ClaudeModelSettings, String> {
    let session = state.connected_session(session_id)?;
    if session.agent != AgentKind::ClaudeCode {
        return Err("These model settings are only available for Claude Code sessions".into());
    }
    // Reading is safe for any session, so the picker can show the model in use; only
    // changing it needs Lume to own the conversation.
    effective_claude_model_settings(state, &session)
}

fn claude_model_catalog(session: &AgentSession) -> Result<ClaudeModelCatalog, String> {
    let working_directory = session
        .working_directory
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().to_string_lossy().into_owned());
    Ok(claude_control::model_catalog(&claude_control::initialize(
        &working_directory,
    )?))
}

fn effective_claude_model_settings(
    state: &AppState,
    session: &AgentSession,
) -> Result<ClaudeModelSettings, String> {
    let catalog = claude_model_catalog(session)?;
    let session_override = state.session_model_override(&session.id)?;
    let native_id = session.native_session_id.as_deref();
    let current_model = native_id.and_then(integrations::claude_session_model);
    let last_session_model = current_model
        .is_none()
        .then(|| integrations::claude_latest_session_model(native_id))
        .flatten();
    let settings = integrations::claude_settings(session.working_directory.as_deref());
    Ok(claude_control::effective_settings(
        &catalog,
        ClaudeModelSources {
            session_override: Some(&session_override),
            current_model,
            last_session_model,
            settings: Some(&settings),
        },
    ))
}

/// The mode a Lume prompt runs in: the one picked in Lume for this conversation,
/// otherwise the one the CLI recorded. With neither, the CLI keeps its own default.
fn effective_claude_permission_mode(
    state: &AppState,
    session: &AgentSession,
) -> Result<Option<String>, String> {
    if let Some(mode) = state.permission_mode_override(&session.id)? {
        return Ok(Some(mode));
    }
    Ok(session
        .native_session_id
        .as_deref()
        .and_then(integrations::claude_session_permission_mode))
}

/// The permission modes on offer for a session and the one in effect.
pub fn session_permission_settings(
    state: &AppState,
    session_id: &str,
) -> Result<PermissionSettings, String> {
    let session = state.connected_session(session_id)?;
    match session.agent {
        AgentKind::ClaudeCode => claude_permission_settings(state, &session),
        AgentKind::Omp if session.control_origin == SessionControlOrigin::Lume => {
            let mode = state
                .permission_mode_override(session_id)?
                .unwrap_or_else(|| match session.permission_profile.mode {
                    crate::domain::AccessMode::FullAccess => "full_access".into(),
                    crate::domain::AccessMode::WorkspaceWrite => "workspace_write".into(),
                    _ => "custom".into(),
                });
            Ok(PermissionSettings {
                mode,
                modes: vec![
                    "full_access".into(),
                    "workspace_write".into(),
                    "custom".into(),
                ],
            })
        }
        AgentKind::Codex => Ok(codex_permissions::settings(
            &state
                .permission_mode_override(session_id)?
                .unwrap_or_else(|| codex_permissions::mode_of(&session.permission_profile).into()),
        )),
        AgentKind::Antigravity
            if session.control_origin == SessionControlOrigin::Lume
                && session.source == SessionSource::Desktop =>
        {
            let mode = state
                .permission_mode_override(session_id)?
                .unwrap_or_else(
                    || match session.permission_profile.approval_policy.as_str() {
                        crate::antigravity_stream::PERMISSION_ACCEPT_EDITS
                        | crate::antigravity_stream::PERMISSION_AUTO
                        | crate::antigravity_stream::PERMISSION_PLAN
                        | crate::antigravity_stream::PERMISSION_ALLOW_ALL => {
                            session.permission_profile.approval_policy.clone()
                        }
                        _ => crate::antigravity_stream::PERMISSION_DEFAULT.into(),
                    },
                );
            Ok(PermissionSettings {
                mode,
                modes: vec![
                    crate::antigravity_stream::PERMISSION_DEFAULT.into(),
                    crate::antigravity_stream::PERMISSION_ACCEPT_EDITS.into(),
                    crate::antigravity_stream::PERMISSION_AUTO.into(),
                    crate::antigravity_stream::PERMISSION_PLAN.into(),
                    crate::antigravity_stream::PERMISSION_ALLOW_ALL.into(),
                ],
            })
        }
        _ => Err("Permissions are unavailable for this session".into()),
    }
}

fn claude_permission_settings(
    state: &AppState,
    session: &AgentSession,
) -> Result<PermissionSettings, String> {
    let mode = effective_claude_permission_mode(state, session)?
        .or_else(|| {
            integrations::claude_settings(session.working_directory.as_deref())
                .pointer("/permissions/defaultMode")
                .and_then(|mode| mode.as_str().map(str::to_string))
        })
        .unwrap_or_else(|| "default".into());
    // Auto mode depends on the model; failing to read it only hides that option.
    let supports_auto_mode = effective_claude_model_settings(state, session)
        .ok()
        .and_then(|settings| {
            settings
                .models
                .iter()
                .find(|option| option.model == settings.model)
                .map(|option| option.supports_auto_mode)
        })
        .unwrap_or(false);
    Ok(claude_control::permission_settings(
        &mode,
        supports_auto_mode,
    ))
}

/// Picks how the agent asks before acting. It applies from the next prompt Lume sends.
pub fn set_session_permission_mode(
    app: &AppHandle,
    state: &AppState,
    session_id: &str,
    mode: &str,
) -> Result<PermissionSettings, String> {
    let session = state.connected_session(session_id)?;
    let (offered, scope) = match session.agent {
        AgentKind::ClaudeCode => (
            claude_control::is_permission_mode(mode),
            Some(crate::adapters::claude_direct_profile(Some(mode))),
        ),
        AgentKind::Codex => (
            codex_permissions::is_mode(mode),
            codex_permissions::scope(mode),
        ),
        AgentKind::Antigravity => (
            session.source == SessionSource::Desktop
                && crate::antigravity_stream::is_permission_mode(mode),
            None,
        ),
        AgentKind::Omp => (
            ["full_access", "workspace_write", "custom"].contains(&mode),
            None,
        ),
        _ => return Err("Permissions are unavailable for this session".into()),
    };
    if session.control_origin != SessionControlOrigin::Lume {
        return Err("Take control of this external CLI before changing its permissions".into());
    }
    if !offered {
        return Err(format!(
            "{} does not offer the permission mode {mode}",
            session.agent_label
        ));
    }
    if session.agent == AgentKind::Omp {
        let access_mode = match mode {
            "full_access" => crate::domain::AccessMode::FullAccess,
            "workspace_write" => crate::domain::AccessMode::WorkspaceWrite,
            "custom" => crate::domain::AccessMode::Custom,
            _ => unreachable!(),
        };
        let (approval_mode, _) = crate::omp_rpc::approval_mode(&access_mode);
        let managed = app.state::<crate::omp_rpc::OmpRpc>();
        managed.command(session_id, "get_state", serde_json::json!({}))?;
        managed.restart_approval_mode(session_id, approval_mode)?;
        state.set_permission_mode_override(session_id, mode)?;
        state.set_permission_scope(session_id, omp_permission_profile(access_mode))?;
        protocol::emit_sessions_changed(app);
        return session_permission_settings(state, session_id);
    }
    state.set_permission_mode_override(session_id, mode)?;
    if let Some(scope) = scope {
        state.set_permission_scope(session_id, scope)?;
    }
    if session.agent == AgentKind::Antigravity {
        match acp_for(app, &session) {
            Some(acp) => {
                state.set_permission_scope(
                    session_id,
                    crate::antigravity_acp::permission_profile(mode),
                )?;
                if let (Some(native_id), Some(cwd)) = (
                    session.native_session_id.as_deref(),
                    session.working_directory.as_deref(),
                ) {
                    acp.set_mode(
                        native_id,
                        cwd,
                        crate::antigravity_acp::acp_mode_for_permission(mode),
                    )?;
                }
            }
            None => state.set_permission_scope(
                session_id,
                crate::antigravity_stream::permission_profile_for_mode(mode),
            )?,
        }
    }
    protocol::emit_sessions_changed(app);
    session_permission_settings(state, session_id)
}
/// What a Lume-controlled omp session really runs with. omp has no read-only tier, so those
/// modes run (and are shown) as always-ask.
pub(crate) fn omp_permission_profile(
    mode: crate::domain::AccessMode,
) -> crate::domain::PermissionProfile {
    use crate::domain::{AccessMode, PermissionAction, PermissionProfile};
    let (mode, label, approval_policy) = match mode {
        AccessMode::FullAccess => (AccessMode::FullAccess, "Full access", "yolo"),
        AccessMode::WorkspaceWrite => (AccessMode::WorkspaceWrite, "Asks before running", "write"),
        AccessMode::Custom | AccessMode::ReadOnly | AccessMode::Plan => {
            (AccessMode::Custom, "Asks before changing", "always-ask")
        }
    };
    PermissionProfile {
        mode,
        label: label.into(),
        approval_policy: approval_policy.into(),
        approvals_reviewer: None,
        can_respond_from_lume: true,
        available_actions: vec![PermissionAction::AllowOnce, PermissionAction::Deny],
    }
}

/// Everything a Lume-sent Claude prompt runs with. It is built when the prompt starts,
/// not when it is queued: by then the conversation may have a transcript to resume.
pub(crate) fn claude_launch_request(
    state: &AppState,
    session: &AgentSession,
    prompt: &str,
) -> Result<(LaunchRequest, Option<String>), String> {
    let resume_id = session
        .native_session_id
        .clone()
        .ok_or_else(|| "A sessão não informou um identificador para retomada".to_string())?;
    let working_directory = session
        .working_directory
        .clone()
        .ok_or_else(|| "A sessão não informou a pasta do projeto".to_string())?;
    let target = if session.source == SessionSource::Vscode {
        "vscode".to_string()
    } else {
        state.preferences()?.launch_target
    };
    let model_settings = claude_prompt_model_settings(state, session);
    integrations::ensure_claude_connected()?;
    let can_resume = integrations::claude_transcript_can_resume(&resume_id);
    let has_prior_response = session
        .last_response
        .as_deref()
        .is_some_and(|response| !response.trim().is_empty())
        || session
            .activities
            .iter()
            .any(|activity| activity.kind == "message" && activity.status == "completed");
    if !can_resume && has_prior_response {
        return Err("O histórico do Claude não está disponível no disco. O Lume preservou a conversa para evitar continuar sem o contexto anterior.".into());
    }
    let request = LaunchRequest {
        agent: IntegrationKind::Claude,
        working_directory,
        resume: can_resume,
        resume_id: Some(resume_id),
        target,
        profile: None,
        initial_prompt: Some(prompt.to_string()),
        permission_mode: Some(session.permission_profile.mode.clone()),
        approval_policy: Some(session.permission_profile.approval_policy.clone()),
        model: model_settings.model,
        reasoning_effort: model_settings.reasoning_effort,
        fast_mode: Some(claude_session_fast_mode(state, session)?),
    };
    Ok((request, effective_claude_permission_mode(state, session)?))
}

/// What a Lume prompt runs with, so the picker always shows the model in use.
fn claude_prompt_model_settings(state: &AppState, session: &AgentSession) -> SessionModelOverride {
    effective_claude_model_settings(state, session)
        .ok()
        .filter(|settings| !settings.model.is_empty())
        .map(|settings| SessionModelOverride {
            model: Some(settings.model),
            reasoning_effort: settings.reasoning_effort,
        })
        .or_else(|| state.session_model_override(&session.id).ok())
        .unwrap_or_default()
}

fn claude_session_fast_mode(state: &AppState, session: &AgentSession) -> Result<bool, String> {
    if let Some(enabled) = state.session_fast_mode_override(&session.id)? {
        return Ok(enabled);
    }
    Ok(
        integrations::claude_settings(session.working_directory.as_deref())
            .get("fastMode")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    )
}

pub fn set_claude_session_model_settings(
    app: &AppHandle,
    state: &AppState,
    session_id: &str,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<ClaudeModelSettings, String> {
    let session = state.connected_session(session_id)?;
    if session.agent != AgentKind::ClaudeCode {
        return Err("These model settings are only available for Claude Code sessions".into());
    }
    if session.control_origin != SessionControlOrigin::Lume {
        return Err("Take control of this external CLI before changing its model".into());
    }
    if matches!(
        session.status,
        SessionStatus::Running | SessionStatus::PermissionRequired
    ) {
        return Err("Wait for the current task to finish before changing the model".into());
    }
    let model = model
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    if model.as_ref().is_some_and(|value| value.len() > 128) {
        return Err("The Claude model name is too long".into());
    }
    let effort = effort
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase);
    let catalog = claude_model_catalog(&session)?;
    let option = match model.as_deref() {
        Some(model) => Some(
            catalog
                .option(model)
                .ok_or_else(|| format!("Claude Code does not offer the model {model}"))?,
        ),
        None => None,
    };
    if let (Some(option), Some(effort)) = (option, effort.as_deref()) {
        if !option
            .supported_reasoning_efforts
            .iter()
            .any(|supported| supported.value == effort)
        {
            return Err(format!(
                "{} does not support the {effort} reasoning effort",
                option.display_name
            ));
        }
    }
    let current_fast_mode = state
        .session_fast_mode_override(session_id)?
        .unwrap_or_else(|| {
            integrations::claude_settings(session.working_directory.as_deref())
                .get("fastMode")
                .and_then(Value::as_bool)
                .unwrap_or(false)
        });
    state.set_session_model_override(
        session_id,
        SessionModelOverride {
            model: option.map(|option| option.model.clone()).or(model),
            reasoning_effort: effort,
        },
    )?;
    let effective = effective_claude_model_settings(state, &session)?;
    let effective_model_supports_fast = effective
        .models
        .iter()
        .any(|option| option.model == effective.model && option.supports_fast_mode);
    if current_fast_mode && !effective_model_supports_fast {
        state.set_session_fast_mode_override(session_id, false)?;
    }
    protocol::emit_sessions_changed(app);
    Ok(effective)
}

pub fn steer_queued_prompt(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    session_id: &str,
    activity_id: &str,
) -> Result<(), String> {
    let session = state
        .sessions()?
        .into_iter()
        .find(|session| session.id == session_id)
        .ok_or_else(|| "Session not found".to_string())?;
    if session.agent == AgentKind::ClaudeCode
        && session.control_origin == SessionControlOrigin::Lume
    {
        return send_queued_claude_prompt_now(app, state, &session);
    }
    if let Some(acp) = acp_for(app, &session) {
        let native_id = session
            .native_session_id
            .as_deref()
            .ok_or("Sessão sem ID nativo")?;
        acp.send_queued_now(native_id)?;
        protocol::emit_sessions_changed(app);
        return Ok(());
    }
    if session.status != SessionStatus::Running || session.agent != AgentKind::Codex {
        return Err("This session cannot steer a queued prompt right now".into());
    }
    let thread_id = session
        .native_session_id
        .as_deref()
        .ok_or_else(|| "The Codex session did not provide its thread id".to_string())?;
    if let Err(error) = bridge.steer_queued_prompt(session_id, activity_id, thread_id, state, app)
    {
        if !is_no_active_prompt(&error) {
            return Err(error);
        }
        // The turn ended without Lume hearing it: once the chat is free the queue sends the
        // message, which went back to the front.
        state.mark_prompt_interrupted(session_id)?;
    }
    protocol::emit_sessions_changed(app);
    Ok(())
}

/// Stages external attachments into `brain/<id>/scratch/lume-attachments` for Antigravity ACP
/// turns so `resource_link` URIs fall inside Antigravity's sandboxed roots.
fn acp_prompt_files(
    session: &AgentSession,
    native_id: &str,
    cwd: &str,
    attachments: &[PreparedPromptAttachment],
) -> Vec<crate::acp_bridge::PromptFile> {
    let raw_paths = attachments
        .iter()
        .map(|file| file.path.clone())
        .collect::<Vec<_>>();
    let staged_paths = if session.agent == AgentKind::Antigravity {
        crate::antigravity_stream::stage_prompt_attachments(native_id, cwd, &raw_paths)
    } else {
        raw_paths
    };
    attachments
        .iter()
        .zip(staged_paths)
        .map(|(file, path)| crate::acp_bridge::PromptFile {
            path,
            mime_type: file.display.mime_type.clone(),
            is_image: file.is_image,
        })
        .collect()
}

/// A message to a busy ACP agent waits for the running turn; "steer" stops that turn
/// so the message runs now.
fn queue_acp_prompt(
    app: &AppHandle,
    state: &AppState,
    acp: &crate::acp_bridge::AcpBridge,
    session: &AgentSession,
    prompt: &str,
    attachments: &[PreparedPromptAttachment],
    delivery: PromptDelivery,
) -> Result<(), String> {
    if session.control_origin != SessionControlOrigin::Lume {
        return Err("Esta sessão externa não está sob controle do Lume".into());
    }
    let native_id = session
        .native_session_id
        .as_deref()
        .ok_or("Sessão sem ID nativo")?;
    let cwd = session
        .working_directory
        .as_deref()
        .ok_or("Sessão sem pasta de projeto")?;
    let activity_id = format!("local:{}:queued:{}", session.id, crate::state::now_millis());
    state.record_queued_prompt_activity(
        &session.id,
        &activity_id,
        prompt,
        attachments
            .iter()
            .map(|attachment| attachment.display.clone())
            .collect(),
    )?;
    acp.queue_prompt(
        native_id,
        cwd,
        activity_id,
        prompt.to_string(),
        acp_prompt_files(session, native_id, cwd, attachments),
    )?;
    // Nothing to wait for (the turn just ended, or it ran outside ACP): it goes now.
    if delivery == PromptDelivery::Steer || !acp.is_busy(native_id) {
        acp.send_queued_now(native_id)?;
    }
    protocol::emit_sessions_changed(app);
    Ok(())
}

/// Runs the next queued message now: right away when nothing is running, otherwise by
/// stopping the running prompt first so the queued one takes its place.
fn send_queued_claude_prompt_now(
    app: &AppHandle,
    state: &AppState,
    session: &AgentSession,
) -> Result<(), String> {
    if launcher::claude_queue_len(&session.id) == 0 {
        return Err("There is no queued message to send".into());
    }
    let reads_as_running = matches!(
        session.status,
        SessionStatus::Running | SessionStatus::PermissionRequired
    );
    if reads_as_running && launcher::claude_turn_alive(&session.id) {
        let native_id = session
            .native_session_id
            .as_deref()
            .ok_or_else(|| "The Claude session did not provide its session id".to_string())?;
        if let Err(error) = interrupt_claude_prompt(
            &session.id,
            native_id,
            &session.agent,
            launcher::ClaudeInterrupt::Steer,
        ) {
            if launcher::claude_turn_alive(&session.id) {
                return Err(error);
            }
            // The turn ended while being stopped: the message goes now.
            state.mark_prompt_interrupted(&session.id)?;
            launcher::run_next_queued_claude_prompt(app, state, &session.id, true)?;
            protocol::emit_sessions_changed(app);
            return Ok(());
        }
        state.mark_prompt_interrupted(&session.id)?;
    } else {
        // A chat that reads as running with nothing working on it: its turn ended without Lume
        // hearing it, so it is closed and the message goes now instead of waiting forever.
        if reads_as_running {
            state.mark_prompt_interrupted(&session.id)?;
        }
        launcher::run_next_queued_claude_prompt(app, state, &session.id, true)?;
    }
    protocol::emit_sessions_changed(app);
    Ok(())
}

fn question_answers_from_prompt(
    request: &PendingQuestion,
    prompt: &str,
) -> Result<Vec<QuestionAnswer>, String> {
    let inputs = if request.questions.len() == 1 {
        vec![prompt.trim()]
    } else {
        prompt.split(',').map(str::trim).collect::<Vec<_>>()
    };
    if inputs.len() != request.questions.len() {
        return Err("Responda cada pergunta separando as opções por vírgula".into());
    }
    request
        .questions
        .iter()
        .zip(inputs)
        .map(|(question, input)| {
            let value = input
                .parse::<usize>()
                .ok()
                .and_then(|index| index.checked_sub(1))
                .and_then(|index| question.options.get(index))
                .map(|option| option.label.clone())
                .or_else(|| {
                    question
                        .options
                        .iter()
                        .find(|option| option.label.eq_ignore_ascii_case(input))
                        .map(|option| option.label.clone())
                })
                .or_else(|| {
                    (question.options.is_empty() || question.is_other).then(|| input.to_string())
                })
                .filter(|value| !value.trim().is_empty())
                .ok_or_else(|| {
                    format!(
                        "Digite um número de 1 a {} para responder \"{}\"",
                        question.options.len(),
                        question.header
                    )
                })?;
            Ok(QuestionAnswer {
                question_id: question.id.clone(),
                answers: vec![value],
            })
        })
        .collect()
}

fn prepare_prompt_attachments(
    app: &AppHandle,
    attachments: Vec<PromptAttachmentInput>,
    allow_local_paths: bool,
) -> Result<Vec<PreparedPromptAttachment>, String> {
    if attachments.len() > MAX_PROMPT_ATTACHMENTS {
        return Err(format!(
            "Envie no máximo {MAX_PROMPT_ATTACHMENTS} arquivos por prompt"
        ));
    }
    let mut prepared = Vec::with_capacity(attachments.len());
    for (index, attachment) in attachments.into_iter().enumerate() {
        let preview = attachment.preview_data_url.unwrap_or_default();
        if preview.len() > MAX_PREVIEW_LENGTH
            || (!preview.is_empty() && !preview.starts_with("data:image/"))
        {
            return Err("A prévia da imagem é inválida ou muito grande".into());
        }
        let (path, detected_mime, is_image) = if let Some(path) = attachment.path {
            if !allow_local_paths {
                return Err("O celular não pode indicar caminhos locais do computador".into());
            }
            let path = fs::canonicalize(path)
                .map_err(|_| "O arquivo selecionado não existe".to_string())?;
            let bytes = read_regular_file_bounded(
                &path,
                MAX_FILE_ATTACHMENT_BYTES,
                "O arquivo excede o limite de 25 MB",
            )?;
            let image_mime = detected_image_mime(&bytes);
            if image_mime.is_some() && bytes.len() > MAX_IMAGE_ATTACHMENT_BYTES {
                return Err("A imagem excede o limite de 5 MB".into());
            }
            (
                path.to_string_lossy().to_string(),
                image_mime
                    .or_else(|| {
                        (!attachment.mime_type.is_empty()).then_some(attachment.mime_type.as_str())
                    })
                    .unwrap_or("application/octet-stream")
                    .to_string(),
                image_mime.is_some(),
            )
        } else if let Some(data) = attachment.data_base64 {
            if data.len() > MAX_FILE_ATTACHMENT_BYTES.div_ceil(3) * 4 {
                return Err("O arquivo excede o limite de 25 MB".into());
            }
            let bytes = STANDARD
                .decode(data)
                .map_err(|_| "Não foi possível decodificar o arquivo".to_string())?;
            if bytes.len() > MAX_FILE_ATTACHMENT_BYTES {
                return Err("O arquivo excede o limite de 25 MB".into());
            }
            let image_mime = detected_image_mime(&bytes);
            if image_mime.is_some() && bytes.len() > MAX_IMAGE_ATTACHMENT_BYTES {
                return Err("A imagem excede o limite de 5 MB".into());
            }
            let mime = image_mime
                .or_else(|| {
                    (!attachment.mime_type.is_empty()).then_some(attachment.mime_type.as_str())
                })
                .unwrap_or("application/octet-stream")
                .to_string();
            let directory = app
                .path()
                .app_cache_dir()
                .map_err(|error| error.to_string())?
                .join("prompt-attachments");
            fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
            let name = safe_attachment_name(&attachment.name, index, &mime);
            let path = directory.join(format!(
                "{}-{index}-{}",
                crate::state::now_millis(),
                cache_attachment_name(&name)
            ));
            fs::write(&path, bytes).map_err(|error| error.to_string())?;
            (
                path.to_string_lossy().to_string(),
                mime,
                image_mime.is_some(),
            )
        } else {
            return Err("O anexo não contém um arquivo".into());
        };
        if is_image && !attachment.mime_type.is_empty() && attachment.mime_type != detected_mime {
            return Err("O tipo informado não corresponde ao conteúdo da imagem".into());
        }
        let name = safe_attachment_name(&attachment.name, index, &detected_mime);
        prepared.push(PreparedPromptAttachment {
            path: path.clone(),
            is_image,
            display: PromptAttachment {
                id: format!("attachment:{}:{index}", crate::state::now_millis()),
                name,
                mime_type: detected_mime,
                preview_data_url: if is_image { preview } else { String::new() },
                path: Some(path),
            },
        });
    }
    Ok(prepared)
}

fn prompt_with_attachment_paths(prompt: &str, paths: &[String]) -> String {
    if paths.is_empty() {
        return prompt.to_string();
    }
    let mut value = prompt.to_string();
    if !value.is_empty() {
        value.push_str("\n\n");
    }
    value.push_str("Files attached through Lume. Inspect these local paths:\n");
    for path in paths {
        value.push_str(&format!("- {path:?}\n"));
    }
    value
}

fn detected_image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

fn extension_for_mime(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => "jpg",
    }
}

fn safe_attachment_name(name: &str, index: usize, mime: &str) -> String {
    let name = Path::new(name.trim())
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .map(str::to_string);
    name.unwrap_or_else(|| {
        if mime.starts_with("image/") {
            format!("image-{}.{}", index + 1, extension_for_mime(mime))
        } else {
            format!("file-{}", index + 1)
        }
    })
}

pub(crate) fn cache_attachment_name(name: &str) -> String {
    let value = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    if value.is_empty() {
        "attachment".into()
    } else {
        value
    }
}

fn is_managed_native_session(session: &AgentSession) -> bool {
    session.control_origin == SessionControlOrigin::Lume
        && (session.source == SessionSource::Desktop
            || (session.source == SessionSource::Cli && session.process_id.is_none()))
        && matches!(
            session.agent,
            AgentKind::Codex | AgentKind::OpenCode | AgentKind::Grok | AgentKind::Antigravity
        )
}

/// A Claude conversation Lume runs without a terminal: a process exists only while a prompt runs.
fn is_headless_claude_session(session: &AgentSession) -> bool {
    session.agent == AgentKind::ClaudeCode
        && session.control_origin == SessionControlOrigin::Lume
        && matches!(session.source, SessionSource::Cli | SessionSource::Desktop)
        && session.process_id.is_none()
        && session
            .native_session_id
            .as_deref()
            .is_some_and(|id| !id.trim().is_empty())
}

pub fn terminate_session(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    session_id: &str,
) -> Result<(), String> {
    if let Ok(session) = state.connected_session(session_id) {
        ensure_monitor_control_available(&session)?;
    }
    let session = state
        .sessions()?
        .into_iter()
        .find(|session| session.id == session_id)
        .ok_or_else(|| "Sessão não encontrada".to_string())?;
    ensure_monitor_control_available(&session)?;
    if is_legacy_gemini_monitoring_only(&session.agent, &session.source) {
        return Err("A CLI legada do Gemini é somente monitorada pelo Lume".into());
    }
    if session.agent == AgentKind::Codex && is_managed_native_session(&session) {
        let thread_id = session
            .native_session_id
            .as_deref()
            .ok_or_else(|| "The Codex session did not provide its thread id".to_string())?;
        // Clear the queue first: completion of the interrupted turn must not
        // start another queued prompt while the user is closing the session.
        bridge.discard_queued_prompts(thread_id)?;
        state.clear_queued_prompts_for_thread(thread_id)?;
        if state.codex_active_turn(thread_id)?.is_some()
            || matches!(
                session.status,
                SessionStatus::Running | SessionStatus::PermissionRequired
            )
        {
            if let Err(error) = bridge.interrupt_prompt(thread_id, state, app) {
                if !is_no_active_prompt(&error) {
                    return Err(error);
                }
            }
        }
        state.mark_session_terminated(session_id)?;
        protocol::emit_sessions_changed(app);
        return Ok(());
    }
    if session.agent == AgentKind::Omp && session.control_origin == SessionControlOrigin::Lume {
        app.state::<crate::omp_rpc::OmpRpc>().close(session_id);
        state.mark_session_terminated(session_id)?;
        protocol::emit_sessions_changed(app);
        return Ok(());
    }
    if let Some(acp) = acp_for(app, &session).filter(|_| is_managed_native_session(&session)) {
        let native_id = session
            .native_session_id
            .as_deref()
            .ok_or("ACP session ID missing")?;
        acp.close(native_id)?;
        state.mark_session_terminated(session_id)?;
        protocol::emit_sessions_changed(app);
        return Ok(());
    }
    if session.agent == AgentKind::Antigravity && is_managed_native_session(&session) {
        let native_id = session
            .native_session_id
            .as_deref()
            .ok_or("Antigravity conversation ID missing")?;
        app.state::<crate::antigravity_stream::AntigravityStream>()
            .stop(native_id)?;
        state.mark_session_terminated(session_id)?;
        protocol::emit_sessions_changed(app);
        return Ok(());
    }
    if is_headless_claude_session(&session) {
        let native_session_id = session
            .native_session_id
            .as_deref()
            .ok_or_else(|| "The Claude session did not provide its session id".to_string())?;
        // Drop the waiting messages first so ending the run cannot start the next one.
        launcher::clear_claude_queue(session_id);
        if matches!(
            session.status,
            SessionStatus::Running | SessionStatus::PermissionRequired
        ) {
            if let Err(error) = interrupt_claude_prompt(
                session_id,
                native_session_id,
                &session.agent,
                launcher::ClaudeInterrupt::Cancel,
            ) {
                if !is_no_active_prompt(&error) {
                    return Err(error);
                }
            }
        }
        crate::claude_session::close(session_id);
        state.mark_session_terminated(session_id)?;
        protocol::emit_sessions_changed(app);
        return Ok(());
    }
    if session.source != SessionSource::Cli {
        return Err(
            "Esta integração não possui um processo isolado; o Lume não fechará o editor ou navegador inteiro"
                .into(),
        );
    }
    let process_ids = state
        .sessions()?
        .into_iter()
        .filter(|candidate| {
            candidate.source == SessionSource::Cli
                && candidate.agent == session.agent
                && match session.native_session_id.as_deref() {
                    Some(native_id) => candidate.native_session_id.as_deref() == Some(native_id),
                    None => candidate.id == session.id,
                }
        })
        .filter_map(|candidate| candidate.process_id)
        .collect::<std::collections::BTreeSet<_>>();
    if process_ids.is_empty() {
        return Err("A sessão não possui um processo associado".into());
    }
    let mut terminated = 0usize;
    let mut errors = Vec::new();
    for process_id in process_ids {
        match discovery::terminate_agent_process(
            process_id,
            &session.agent,
            session.native_session_id.as_deref(),
        ) {
            Ok(()) => {
                state.mark_process_terminated(process_id)?;
                terminated += 1;
            }
            Err(error) => errors.push(error),
        }
    }
    if terminated == 0 {
        return Err(errors
            .into_iter()
            .next()
            .unwrap_or_else(|| "O sistema recusou o encerramento do agente".into()));
    }
    protocol::emit_sessions_changed(app);
    Ok(())
}

pub fn cancel_external_writer_attempt(
    state: &AppState,
    session_id: &str,
    process_id: u32,
    native_session_id: &str,
) -> Result<(), String> {
    state.validate_external_writer_conflict(session_id, process_id, native_session_id)?;
    match discovery::terminate_external_writer_attempt(process_id, native_session_id) {
        Ok(()) => state.clear_external_writer_conflict(session_id, process_id, native_session_id),
        Err(error) if error == "The agent process is no longer open" => {
            state.clear_external_writer_conflict(session_id, process_id, native_session_id)
        }
        Err(error) => Err(error),
    }
}

pub fn fork_codex_thread(
    state: &AppState,
    bridge: &CodexBridge,
    session_id: &str,
) -> Result<String, String> {
    let session = state
        .sessions()?
        .into_iter()
        .find(|session| session.id == session_id)
        .ok_or_else(|| "Sessão não encontrada".to_string())?;
    if session.agent != AgentKind::Codex || session.control_origin != SessionControlOrigin::Lume {
        return Err("Only a Lume-controlled Codex conversation can be forked here".into());
    }
    let thread_id = session
        .native_session_id
        .as_deref()
        .filter(|thread_id| !thread_id.trim().is_empty())
        .ok_or_else(|| "The Codex session did not provide its thread id".to_string())?;
    bridge.fork_thread_at_latest_turn(thread_id)
}

pub(crate) fn omp_profile_from_label(agent_label: &str) -> Option<&str> {
    agent_label.strip_prefix("Oh My Pi · ")
}

pub fn take_control_session(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    session_id: &str,
    force: bool,
) -> Result<String, String> {
    let session = state.connected_session(session_id)?;
    if session.control_origin == SessionControlOrigin::Lume {
        return Ok(session.id);
    }
    if session.source == SessionSource::Vscode {
        return Err(
            "Native VS Code sessions remain controlled by the extension. Open or resume the session through Lume to send prompts from Lume."
                .into(),
        );
    }
    if session.source != SessionSource::Cli {
        return Err("Only external CLI sessions can transfer control to Lume".into());
    }
    if session.agent == AgentKind::Omp {
        let native_id = session
            .native_session_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .ok_or_else(|| {
                "This external omp CLI did not provide a resumable session id".to_string()
            })?;
        let cwd = session.working_directory.as_deref().filter(|directory| !directory.trim().is_empty())
            .ok_or_else(|| "Lume cannot transfer this omp session safely because its project directory is unknown".to_string())?;
        let cwd = std::fs::canonicalize(cwd).map_err(|error| error.to_string())?;
        let profile = omp_profile_from_label(&session.agent_label);
        let controlled_id = format!("omp-rpc:{native_id}");
        if state
            .sessions()
            .map_err(|e| e.to_string())?
            .iter()
            .any(|s| {
                s.agent == AgentKind::Omp
                    && (s.control_origin == SessionControlOrigin::Lume || s.id == controlled_id)
                    && s.native_session_id.as_deref() == Some(native_id)
            })
        {
            return Err("A Lume-controlled session with this native id already exists".into());
        }
        discovery::check_omp_takeover_safety(native_id, &cwd.to_string_lossy(), profile, force)
            .map_err(str::to_string)?;
        let (approval_mode, _) = crate::omp_rpc::approval_mode(&session.permission_profile.mode);
        let managed = app.state::<crate::omp_rpc::OmpRpc>();
        managed.start(
            session_id,
            &cwd.to_string_lossy(),
            Some(native_id),
            profile,
            Some(approval_mode),
        )?;
        let rebound_id = match state.rebind_omp_session(session_id, native_id, true) {
            Ok(id) => id,
            Err(error) => {
                managed.close(session_id);
                return Err(error);
            }
        };
        if let Err(error) = managed.rekey(session_id, &rebound_id) {
            managed.close(session_id);
            managed.close(&rebound_id);
            return Err(format!(
                "Could not update Oh My Pi RPC session key: {error}"
            ));
        }
        protocol::emit_sessions_changed(app);
        return Ok(rebound_id);
    }
    if session.agent == AgentKind::Antigravity {
        return take_control_antigravity(app, state, &session);
    }
    if session.agent != AgentKind::Codex {
        return Err(
            "Claude Code Take Control is temporarily unavailable until its managed execution can guarantee a single writer and preserve permissions."
                .into(),
        );
    }
    session
        .native_session_id
        .as_deref()
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| "This external CLI did not provide a resumable session id".to_string())?;
    let process_id = session
        .process_id
        .ok_or_else(|| "The external CLI process is no longer available".to_string())?;
    let working_directory = session
        .working_directory
        .as_deref()
        .filter(|directory| !directory.trim().is_empty())
        .ok_or_else(|| {
            "Lume cannot transfer this session safely because its project directory is unknown"
                .to_string()
        })?;

    bridge.ensure_server()?;

    let model_settings = state.session_model_override(session_id)?;
    let replacement_request = takeover_launch_request(&session, model_settings)?;
    let executable = integrations::lume_executable()?;
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?;

    state.set_session_takeover_active(session_id, true)?;
    if let Err(error) = state.persist_takeover_phase(&session, "reserved") {
        let _ = state.set_session_takeover_active(session_id, false);
        return Err(error);
    }
    let mut source_released = false;
    let takeover_result = (|| -> Result<String, String> {
        discovery::release_agent_process_for_takeover(
            process_id,
            &session.agent,
            session.native_session_id.as_deref(),
        )?;
        source_released = true;
        state.persist_takeover_phase(&session, "source_released")?;
        let mut provider_thread_name = None;
        let thread_id = session.native_session_id.as_deref().ok_or_else(|| {
            "This external CLI did not provide a resumable session id".to_string()
        })?;
        let mut last_writer_error = None;
        for attempt in 0..25 {
            match bridge.prepare_thread(
                working_directory,
                Some(thread_id),
                Some(&session.permission_profile.mode),
                Some(&session.permission_profile.approval_policy),
            ) {
                Ok(prepared) if prepared.thread_id == thread_id => {
                    provider_thread_name = prepared.thread_name;
                    last_writer_error = None;
                    break;
                }
                Ok(prepared) => {
                    return Err(format!(
                        "Codex resumed a different thread ({}) instead of {thread_id}",
                        prepared.thread_id
                    ));
                }
                Err(error) if is_active_codex_writer(&error) => {
                    last_writer_error = Some(error);
                    if attempt < 24 {
                        std::thread::sleep(std::time::Duration::from_millis(200));
                    }
                }
                Err(error) => return Err(error),
            }
        }
        if last_writer_error.is_some() {
            return Err("The external CLI closed, but Codex has not released this thread yet. Wait a moment and try transferring it again.".into());
        }
        // The verified resume acknowledgment already confirms ownership in
        // the same App Server used by the next prompt. A new RPC connection
        // reuses that loaded thread; it does not need a fixed writer delay.
        let controlled_source = SessionSource::Desktop;
        let controlled_session_id = state
            .connected_session_id_for_native_id(&session.agent, thread_id, None)?
            .unwrap_or_else(|| session_id.to_string());
        state.mark_session_lume_controlled(
            &controlled_session_id,
            controlled_source,
            provider_thread_name.as_deref(),
        )?;
        let promptable_session_id = state
            .connected_session_id_for_native_id(
                &session.agent,
                thread_id,
                Some(SessionControlOrigin::Lume),
            )?
            .unwrap_or(controlled_session_id);
        state.clear_takeover_operation(session_id)?;
        Ok(promptable_session_id)
    })();
    if let Err(release_error) = state.set_session_takeover_active(session_id, false) {
        if source_released {
            return match launcher::launch(replacement_request, &executable, &app_data_dir, None) {
                Ok(()) => {
                    let _ = state.clear_takeover_operation(session_id);
                    Err(format!(
                        "{release_error} The original session was reopened in a terminal so you can keep using it."
                    ))
                }
                Err(recovery_error) => Err(format!(
                    "{release_error} Lume also could not reopen the original session: {recovery_error}"
                )),
            };
        }
        return Err(release_error);
    }
    match takeover_result {
        Ok(session_id) => Ok(session_id),
        Err(error) if source_released => {
            match launcher::launch(replacement_request, &executable, &app_data_dir, None) {
                Ok(()) => {
                    let _ = state.clear_takeover_operation(session_id);
                    Err(format!(
                        "{error} The original session was reopened in a terminal so you can keep using it."
                    ))
                }
                Err(recovery_error) => Err(format!(
                    "{error} Lume also could not reopen the original session: {recovery_error}"
                )),
            }
        }
        Err(error) => {
            let _ = state.clear_takeover_operation(session_id);
            Err(error)
        }
    }
}

/// A terminal `agy` hands its conversation to Lume: the CLI closes, the session takes the id Lume
/// drives it under, and `agy acp` resumes the conversation without replaying it. If Lume cannot
/// open it, the conversation is reopened in a terminal.
fn take_control_antigravity(
    app: &AppHandle,
    state: &AppState,
    session: &AgentSession,
) -> Result<String, String> {
    let native_id = session
        .native_session_id
        .as_deref()
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| "This Antigravity CLI did not report its conversation id".to_string())?;
    let process_id = session
        .process_id
        .ok_or_else(|| "The Antigravity CLI is no longer open".to_string())?;
    let cwd = session
        .working_directory
        .as_deref()
        .filter(|directory| !directory.trim().is_empty())
        .ok_or_else(|| {
            "Lume cannot transfer this conversation safely because its project directory is unknown"
                .to_string()
        })?;
    let acp = &app
        .state::<crate::acp_bridge::AcpBridges>()
        .inner()
        .antigravity;
    if acp.is_busy(native_id) {
        return Err("Lume is already running this conversation".into());
    }
    let reopen = takeover_launch_request(session, state.session_model_override(&session.id)?)?;
    let executable = integrations::lume_executable()?;
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| error.to_string())?;
    let reopen_in_terminal = |error: String| -> String {
        match launcher::launch(reopen.clone(), &executable, &app_data_dir, None) {
            Ok(()) => format!(
                "{error} The conversation was reopened in a terminal so you can keep using it."
            ),
            Err(recovery) => {
                format!("{error} Lume also could not reopen the conversation: {recovery}")
            }
        }
    };
    discovery::release_agent_process_for_takeover(
        process_id,
        &AgentKind::Antigravity,
        Some(native_id),
    )?;
    let controlled_id = state
        .rebind_antigravity_session(&session.id, native_id, true)
        .map_err(|error| reopen_in_terminal(error))?;
    // Without `agy acp`, the next message runs the conversation through the stream instead.
    if acp.available() {
        if let Err(error) = acp.launch(cwd, Some(native_id)) {
            let _ = state.rebind_antigravity_session(&controlled_id, native_id, false);
            protocol::emit_sessions_changed(app);
            return Err(reopen_in_terminal(error));
        }
    }
    protocol::emit_sessions_changed(app);
    Ok(controlled_id)
}

fn takeover_launch_request(
    session: &crate::domain::AgentSession,
    model_settings: SessionModelOverride,
) -> Result<LaunchRequest, String> {
    let resume_id = session
        .native_session_id
        .clone()
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| "This external CLI did not provide a resumable session id".to_string())?;
    Ok(LaunchRequest {
        agent: match session.agent {
            AgentKind::Codex => IntegrationKind::Codex,
            AgentKind::Antigravity => IntegrationKind::Antigravity,
            _ => return Err("This agent cannot be resumed in a terminal".into()),
        },
        working_directory: session
            .working_directory
            .clone()
            .filter(|directory| !directory.trim().is_empty())
            .ok_or_else(|| "This session did not provide its project directory".to_string())?,
        resume: true,
        resume_id: Some(resume_id),
        target: if session.source == SessionSource::Vscode {
            "vscode".into()
        } else {
            "terminal".into()
        },
        profile: None,
        initial_prompt: None,
        permission_mode: Some(session.permission_profile.mode.clone()),
        approval_policy: Some(session.permission_profile.approval_policy.clone()),
        model: model_settings.model,
        reasoning_effort: model_settings.reasoning_effort,
        fast_mode: None,
    })
}

/// Adds, replaces or removes a workflow group from another device (the phone's board), the same way the
/// desktop's board saves it: through the preferences, which every open window then reloads.
fn save_workflow_group(
    app: &AppHandle,
    state: &AppState,
    group: Option<crate::domain::WorkflowGroupDefinition>,
    remove: Option<&str>,
) -> Result<(), String> {
    let mut preferences = state.preferences()?;
    if let Some(id) = remove {
        preferences.workflow_groups.retain(|item| item.id != id);
    }
    if let Some(group) = group {
        match preferences
            .workflow_groups
            .iter_mut()
            .find(|item| item.id == group.id)
        {
            Some(existing) => *existing = group,
            None => preferences.workflow_groups.push(group),
        }
    }
    crate::validate_workflow_groups(&preferences)?;
    state.save_preferences(&preferences)?;
    let _ = app.emit("lume://preferences-changed", &preferences);
    protocol::emit_workflows_changed(app);
    Ok(())
}

pub fn execute_hub_command(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    browser: &BrowserControl,
    workflow_runtime: &crate::workflow_runtime::WorkflowRuntime,
    request: protocol::HubCommandRequest,
) -> protocol::HubCommandResponse {
    let request_id = request.request_id.clone();
    if let Ok(Some(response)) = state.cached_hub_command_response(&request_id) {
        return response;
    }
    if let Err(error) = request.validate() {
        let response = protocol::HubCommandResponse::failure(request_id, error);
        let _ = state.cache_hub_command_response(response.clone());
        return response;
    }
    let result: Result<Option<serde_json::Value>, String> = match request.command {
        protocol::HubCommand::SubmitPrompt {
            session_id,
            prompt,
            attachments,
            delivery,
        } => submit_prompt(
            app,
            state,
            bridge,
            browser,
            &session_id,
            &prompt,
            attachments,
            delivery,
            false,
        )
        .map(|_| {
            // A prompt another computer sent through the Relay comes with an id tied to that computer.
            if request_id.starts_with("relay:") {
                state.mark_remote_prompt(&session_id);
                protocol::emit_session_changed(app, &session_id, None);
            }
            None
        }),
        protocol::HubCommand::TakeControlSession {
            session_id,
            prompt,
            attachments,
        } => take_control_session(app, state, bridge, &session_id, false).and_then(|controlled_session_id| {
                if !prompt.trim().is_empty() || !attachments.is_empty() {
                    if let Err(error) = submit_prompt(
                        app,
                        state,
                        bridge,
                        browser,
                        &controlled_session_id,
                        &prompt,
                        attachments,
                        PromptDelivery::NewTurn,
                        false,
                    ) {
                        protocol::emit_sessions_changed(app);
                        return Err(format!(
                            "Control was transferred to Lume, but prompt delivery could not be confirmed: {error}. Check the session activity before resending."
                        ));
                    }
                }
                protocol::emit_sessions_changed(app);
                Ok(Some(serde_json::json!({
                    "sessionId": controlled_session_id,
                    "ownershipTransferred": true,
                    "promptAccepted": !prompt.trim().is_empty(),
                })))
            }),
        protocol::HubCommand::ResolvePermission {
            session_id,
            permission_id,
            action,
        } => resolve_permission(state, &session_id, &permission_id, action).map(|_| None),
        protocol::HubCommand::ResolveQuestion {
            session_id,
            question_id,
            answers,
        } => resolve_question(state, &session_id, &question_id, answers).map(|_| None),
        protocol::HubCommand::TerminateSession { session_id } => {
            terminate_session(app, state, bridge, &session_id).map(|_| None)
        }
        protocol::HubCommand::InterruptPrompt { session_id } => {
            interrupt_prompt(app, state, bridge, &session_id).map(|_| None)
        }
        protocol::HubCommand::DownloadResponseFile {
            session_id,
            attachment_id,
        } => response_file_payload(state, &session_id, &attachment_id).map(Some),
        protocol::HubCommand::OpenSessionSource { session_id } => {
            open_session_source(state, browser, &session_id).map(|_| None)
        }
        protocol::HubCommand::RefreshRateLimits { agent } => {
            if agent == AgentKind::Codex {
                bridge.refresh_rate_limits(state, app).map(|_| None)
            } else {
                Ok(None)
            }
        }
        protocol::HubCommand::StartWorkflow {
            workflow_id,
            objective,
        } => state
            .preferences()
            .and_then(|preferences| {
                preferences
                    .workflow_groups
                    .into_iter()
                    .find(|group| group.id == workflow_id)
                    .ok_or_else(|| "Workflow group not found".to_string())
            })
            .and_then(|group| {
                workflow_runtime.start(app, state, bridge, browser, group, &objective)
            })
            .and_then(|run| serde_json::to_value(run).map_err(|error| error.to_string()))
            .map(Some),
        protocol::HubCommand::ApproveWorkflowHandoff { workflow_id } => workflow_runtime
            .approve(app, state, &workflow_id)
            .and_then(|run| serde_json::to_value(run).map_err(|error| error.to_string()))
            .map(Some),
        protocol::HubCommand::AnswerWorkflowQuestion {
            workflow_id,
            answer,
        } => workflow_runtime
            .answer_question(app, state, bridge, browser, &workflow_id, &answer)
            .and_then(|run| serde_json::to_value(run).map_err(|error| error.to_string()))
            .map(Some),
        protocol::HubCommand::AdvanceWorkflow { workflow_id } => workflow_runtime
            .advance(app, state, bridge, browser, &workflow_id)
            .and_then(|run| serde_json::to_value(run).map_err(|error| error.to_string()))
            .map(Some),
        protocol::HubCommand::PauseWorkflow { workflow_id } => workflow_runtime
            .pause(app, state, &workflow_id)
            .and_then(|run| serde_json::to_value(run).map_err(|error| error.to_string()))
            .map(Some),
        protocol::HubCommand::ResumeWorkflow { workflow_id } => workflow_runtime
            .resume(app, state, &workflow_id)
            .and_then(|run| serde_json::to_value(run).map_err(|error| error.to_string()))
            .map(Some),
        protocol::HubCommand::RetryWorkflowStep { workflow_id } => workflow_runtime
            .retry(app, state, bridge, browser, &workflow_id)
            .and_then(|run| serde_json::to_value(run).map_err(|error| error.to_string()))
            .map(Some),
        protocol::HubCommand::SkipWorkflowStep { workflow_id } => workflow_runtime
            .skip(app, state, &workflow_id)
            .and_then(|run| serde_json::to_value(run).map_err(|error| error.to_string()))
            .map(Some),
        protocol::HubCommand::CancelWorkflow { workflow_id } => {
            let session_id = workflow_runtime
                .current_session_id(state, &workflow_id)
                .ok()
                .flatten();
            workflow_runtime
                .cancel(app, state, &workflow_id)
                .and_then(|run| {
                    if let Some(session_id) = session_id {
                        let _ = interrupt_prompt(app, state, bridge, &session_id);
                    }
                    serde_json::to_value(run).map_err(|error| error.to_string())
                })
                .map(Some)
        }
        protocol::HubCommand::ListSlashCommands { session_id } => {
            session_slash_commands(app, state, bridge, &session_id).and_then(|value| serde_json::to_value(value).map_err(|error| error.to_string())).map(Some)
        }
        protocol::HubCommand::SearchPaths { session_id, query } => {
            crate::repository_directory(state, &session_id)
                .and_then(|directory| crate::path_mentions::search(&directory, &query, 40)).and_then(|value| serde_json::to_value(value).map_err(|error| error.to_string())).map(Some)
        }
        protocol::HubCommand::GetModelSettings { session_id } => {
            session_model_settings(app, state, bridge, &session_id).and_then(|value| serde_json::to_value(value).map_err(|error| error.to_string())).map(Some)
        }
        protocol::HubCommand::SetModelSettings { session_id, model, effort } => {
            set_session_model_settings(app, state, bridge, &session_id, &model, &effort).and_then(|value| serde_json::to_value(value).map_err(|error| error.to_string())).map(Some)
        }
        protocol::HubCommand::GetSubagentTimeline { session_id, activity_id } => {
            crate::subagent_timeline(state, &session_id, &activity_id).and_then(|value| serde_json::to_value(value).map_err(|error| error.to_string())).map(Some)
        }
        protocol::HubCommand::GetWorkflowRoleContract { role } => {
            serde_json::to_value(role.default_contract()).map_err(|error| error.to_string()).map(Some)
        }
        protocol::HubCommand::PreviewWorkflowContext { group, connection_id, objective } => state
            .bounded_sessions(200)
            .and_then(|sessions| {
                let limit = state.preferences()?.workflow_settings.max_context_tokens as usize;
                crate::context_builder::build_context_package_with_limit(&group.0, &connection_id, &objective, None, &sessions, limit)
            }).and_then(|value| serde_json::to_value(value).map_err(|error| error.to_string())).map(Some),
        protocol::HubCommand::SaveWorkflowGroup { group } => save_workflow_group(app, state, Some(group.0), None).map(|_| None),
        protocol::HubCommand::DeleteWorkflowGroup { workflow_id } => {
            save_workflow_group(app, state, None, Some(&workflow_id)).map(|_| None)
        }
        protocol::HubCommand::GetDesktopAppearance {} => state.preferences().map(|preferences| {
            Some(serde_json::json!({
                "appearanceTheme": preferences.appearance_theme,
                "accentColor": preferences.accent_color,
                "accentOpacity": preferences.accent_opacity,
                "darkBase": preferences.dark_base,
                "lightBase": preferences.light_base,
                "customDarkSurfaces": preferences.custom_dark_surfaces,
                "customLightSurfaces": preferences.custom_light_surfaces,
                "backdrop": preferences.backdrop,
                "uiFont": preferences.ui_font,
                "codeFont": preferences.code_font,
                "darkMode": preferences.dark_mode,
                "mascot": preferences.mascot,
            }))
        }),
        protocol::HubCommand::GetDesktopComposerSettings {} => state.preferences().map(|preferences| {
            Some(serde_json::json!({
                "composerTriggers": preferences.composer_triggers,
                "contextCompaction": preferences.context_compaction,
            }))
        }),
        protocol::HubCommand::UpdateContextCompaction { mut settings } => {
            crate::normalize_context_compaction(&mut settings);
            state.preferences().and_then(|mut preferences| {
                preferences.context_compaction = settings.clone();
                state.save_preferences(&preferences)?;
                let _ = app.emit("lume://preferences-changed", &preferences);
                serde_json::to_value(&settings)
                    .map(Some)
                    .map_err(|error| error.to_string())
            })
        }
        protocol::HubCommand::CompactSession { session_id } => {
            compact_session(app, state, bridge, browser, &session_id).map(|_| None)
        }
        protocol::HubCommand::ListMcpServers { session_id, probe } => {
            session_mcp_context(state, &session_id).and_then(|(agent, cwd)| {
                crate::agent_mcp::servers_for_agent_id(&agent, cwd.as_deref(), probe)
                    .and_then(|servers| {
                        serde_json::to_value(servers)
                            .map(Some)
                            .map_err(|error| error.to_string())
                    })
            })
        }
        protocol::HubCommand::StartMcpLogin {
            session_id,
            server_name,
        } => session_mcp_context(state, &session_id).and_then(|(agent, cwd)| {
            crate::agent_mcp::start_mcp_login(app.clone(), agent, server_name, cwd)
                .map(|login_id| Some(serde_json::json!({ "loginId": login_id })))
        }),
        protocol::HubCommand::CancelMcpLogin { login_id } => {
            let cancelled = crate::agent_mcp::cancel_mcp_login(&login_id);
            Ok(Some(serde_json::json!({ "cancelled": cancelled })))
        }
        protocol::HubCommand::LogoutMcpServer {
            session_id,
            server_name,
        } => session_mcp_context(state, &session_id).and_then(|(agent, cwd)| {
            crate::agent_mcp::logout_mcp_server(app, &agent, &server_name, cwd.as_deref())
                .and_then(|res| {
                    serde_json::to_value(res)
                        .map(Some)
                        .map_err(|error| error.to_string())
                })
        }),
        protocol::HubCommand::ToggleMcpServer {
            session_id,
            server_name,
            enabled,
        } => session_mcp_context(state, &session_id).and_then(|(agent, cwd)| {
            crate::agent_mcp::toggle_mcp_server(app, &agent, &server_name, enabled, cwd.as_deref())
                .and_then(|res| {
                    serde_json::to_value(res)
                        .map(Some)
                        .map_err(|error| error.to_string())
                })
        }),
        protocol::HubCommand::RemoveMcpServer {
            session_id,
            server_name,
            scope,
        } => session_mcp_context(state, &session_id).and_then(|(agent, cwd)| {
            crate::agent_mcp::remove_mcp_server(
                app,
                &agent,
                &server_name,
                scope.as_deref(),
                cwd.as_deref(),
            )
            .and_then(|res| {
                serde_json::to_value(res)
                    .map(Some)
                    .map_err(|error| error.to_string())
            })
        }),
        protocol::HubCommand::AddMcpServer {
            session_id,
            name,
            transport,
            url,
            command,
            args,
            scope,
            headers,
            env,
        } => session_mcp_context(state, &session_id).and_then(|(agent, cwd)| {
            let add_request = crate::agent_mcp::McpAddRequest {
                agent,
                name,
                transport,
                url,
                command,
                args,
                scope,
                headers,
                env,
                cwd,
            };
            crate::agent_mcp::add_mcp_server(app, &add_request).and_then(|res| {
                serde_json::to_value(res)
                    .map(Some)
                    .map_err(|error| error.to_string())
            })
        }),
        protocol::HubCommand::PrepareChatMentions {
            source_session_id,
            mentions,
            budget,
        } => app
            .state::<crate::chat_mentions::ChatHandoffRuntime>()
            .prepare_mentions(state, &source_session_id, &mentions, budget.min(16 * 1024))
            .and_then(|prepared| {
                serde_json::to_value(prepared)
                    .map(Some)
                    .map_err(|error| error.to_string())
            }),
        protocol::HubCommand::SendChatHandoff {
            source_session_id,
            target_session_id,
            instruction,
            include_context,
        } => app
            .state::<crate::chat_mentions::ChatHandoffRuntime>()
            .send_direct(
                app,
                state,
                bridge,
                browser,
                &source_session_id,
                &target_session_id,
                &instruction,
                include_context,
            )
            .and_then(|record| {
                serde_json::to_value(record)
                    .map(Some)
                    .map_err(|error| error.to_string())
            }),
        protocol::HubCommand::ListNotes { session_id, query } => {
            list_notes_for_session(state, session_id.as_deref(), &query).and_then(|notes| {
                serde_json::to_value(notes)
                    .map(Some)
                    .map_err(|error| error.to_string())
            })
        }
        protocol::HubCommand::PrepareAttachedNotes { note_ids, budget } => state
            .attached_notes_transport(&note_ids, budget.min(16 * 1024))
            .and_then(|prepared| {
                serde_json::to_value(prepared)
                    .map(Some)
                    .map_err(|error| error.to_string())
            }),
        protocol::HubCommand::ListAutomations {} => list_automations(state).map(Some),
        protocol::HubCommand::SaveAutomation { task } => scheduler::task_from_phone(task)
            .and_then(|task| scheduler::save_task(app, state, task))
            .and_then(to_data),
        protocol::HubCommand::ToggleAutomation { task_id, enabled } => {
            scheduler::toggle_task(app, state, &task_id, enabled).and_then(to_data)
        }
        protocol::HubCommand::DeleteAutomation { task_id } => {
            scheduler::delete_task(app, state, &task_id).map(|_| None)
        }
        protocol::HubCommand::RunAutomation { task_id } => {
            run_automation(app, state, bridge, browser, task_id).map(Some)
        }
        protocol::HubCommand::BrowseNotes { project, kind, query } => {
            note_previews::browse(state, project.as_deref(), kind.as_deref(), query.trim()).and_then(to_data)
        }
        protocol::HubCommand::GetNote { note_id } => state.note(&note_id).and_then(to_data),
        protocol::HubCommand::SaveNote { note_id, title, body, kind, pinned, project, tags, expected_revision } => {
            let links = SessionNoteLinks { project, tags: Some(tags), ..SessionNoteLinks::default() };
            state
                .save_session_note(None, note_id.as_deref(), &title, &body, &kind, pinned, links, expected_revision.as_deref())
                .and_then(|note| {
                    notes_changed(app);
                    to_data(note)
                })
        }
        protocol::HubCommand::DeleteNote { note_id } => state.delete_session_note(&note_id).map(|_| {
            notes_changed(app);
            None
        }),
        protocol::HubCommand::ReportMobileVersion { version } => {
            if protocol::is_version_newer(&version, env!("CARGO_PKG_VERSION")) {
                crate::reveal_main_window(app);
                app.emit(
                    "lume://companion-update-check",
                    serde_json::json!({ "mobileVersion": version }),
                )
                .map(|_| None)
                .map_err(|error| error.to_string())
            } else {
                Ok(None)
            }
        }
    };
    let response = match result {
        Ok(Some(data)) => protocol::HubCommandResponse::success_with_data(request_id, data),
        Ok(None) => protocol::HubCommandResponse::success(request_id),
        Err(message) => protocol::HubCommandResponse::failure(
            request_id,
            protocol::ProtocolError::from_control(message),
        ),
    };
    let _ = state.cache_hub_command_response(response.clone());
    response
}

fn mcp_agent_id(agent: &AgentKind) -> Option<&'static str> {
    match agent {
        AgentKind::ClaudeCode => Some("claude"),
        AgentKind::Codex => Some("codex"),
        AgentKind::Antigravity => Some("antigravity"),
        AgentKind::OpenCode => Some("opencode"),
        AgentKind::Gemini => Some("gemini"),
        _ => None,
    }
}

fn session_mcp_context(state: &AppState, session_id: &str) -> Result<(String, Option<String>), String> {
    let session = state.connected_session(session_id)?;
    if session.source == SessionSource::Web {
        return Err("Esta sessão web não possui servidores MCP gerenciáveis".into());
    }
    let agent = mcp_agent_id(&session.agent)
        .ok_or_else(|| "Este agente não possui servidores MCP compatíveis".to_string())?;
    Ok((agent.to_string(), session.working_directory))
}

fn to_data(value: impl serde::Serialize) -> Result<Option<Value>, String> {
    serde_json::to_value(value).map(Some).map_err(|error| error.to_string())
}

/// Tells the desktop's Notes tab and the phones that a phone changed a note.
fn notes_changed(app: &AppHandle) {
    let _ = app.emit("lume://notes-changed", ());
    protocol::emit_notes_changed(app);
}

fn list_automations(state: &AppState) -> Result<Value, String> {
    let agents = integrations::lume_executable()
        .map(|executable| integrations::statuses(&executable.to_string_lossy()))
        .unwrap_or_default()
        .into_iter()
        .filter(|status| status.installed && status.can_launch)
        .map(|status| {
            // The scheduler names Claude Code by its agent, not by its integration.
            let kind = match status.kind {
                IntegrationKind::Claude => serde_json::json!(AgentKind::ClaudeCode),
                kind => serde_json::json!(kind),
            };
            serde_json::json!({ "kind": kind, "label": status.label })
        })
        .collect::<Vec<_>>();
    Ok(serde_json::json!({
        "tasks": state.list_scheduled_tasks()?,
        "runs": state.list_scheduled_task_runs(None, 60)?,
        "agents": agents,
        "timezoneOffsetMinutes": scheduler::local_offset_minutes(),
    }))
}

/// Runs an automation for a phone. Starting an agent can take longer than the phone waits for an answer, and a phone
/// that gave up would run it twice, so past `RUN_ANSWER_LIMIT` it is told that the run goes on.
fn run_automation(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    browser: &BrowserControl,
    task_id: String,
) -> Result<Value, String> {
    let runtime = app.state::<scheduler::SchedulerRuntime>().inner().clone();
    let (app, state, bridge, browser) = (app.clone(), state.clone(), bridge.clone(), browser.clone());
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = sender.send(runtime.execute_task(&app, &state, &bridge, &browser, &task_id, true));
    });
    match receiver.recv_timeout(RUN_ANSWER_LIMIT) {
        Ok(result) => serde_json::to_value(result?).map_err(|error| error.to_string()),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Ok(serde_json::json!({ "status": "running" })),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err("The automation stopped while starting".into()),
    }
}

fn list_notes_for_session(
    state: &AppState,
    session_id: Option<&str>,
    query: &str,
) -> Result<Vec<crate::domain::SessionNote>, String> {
    let trimmed = query.trim();
    let needle = (!trimmed.is_empty()).then_some(trimmed);
    let project = session_id
        .filter(|id| !id.trim().is_empty())
        .and_then(|id| state.connected_session(id).ok())
        .and_then(|session| session.working_directory);
    let mut combined = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if let Some(project_dir) = project.as_deref() {
        for note in state.list_notes(Some(project_dir), needle, None)? {
            if seen.insert(note.id.clone()) {
                combined.push(note);
            }
        }
    }
    for note in state.list_notes(None, needle, None)? {
        if seen.insert(note.id.clone()) {
            combined.push(note);
        }
        if combined.len() >= 40 {
            break;
        }
    }
    combined.truncate(40);
    Ok(combined)
}

pub fn compact_session(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    browser: &BrowserControl,
    session_id: &str,
) -> Result<(), String> {
    if crate::remote_sessions::is_remote(session_id) {
        return crate::remote_sessions::compact(session_id);
    }
    let session = state.connected_session(session_id)?;
    if session.control_origin != SessionControlOrigin::Lume
        || matches!(
            session.status,
            SessionStatus::Running | SessionStatus::PermissionRequired
        )
        || session.activities.iter().any(|activity| {
            matches!(
                activity.kind.as_str(),
                "queued_prompt" | "codex_queued_prompt"
            ) && activity.status == "waiting"
        })
    {
        return Err("This session is not ready to compact".into());
    }
    if session.agent == AgentKind::Omp && session.status == SessionStatus::Completed {
        app.state::<crate::omp_rpc::OmpRpc>()
            .command(session_id, "compact", serde_json::json!({}))?;
        protocol::emit_sessions_changed(app);
        return Ok(());
    }
    if (session.agent == AgentKind::Antigravity && session.source == SessionSource::Desktop)
        || (session.agent == AgentKind::ClaudeCode && session.source != SessionSource::Web)
    {
        return submit_prompt(
            app,
            state,
            bridge,
            browser,
            session_id,
            "/compact",
            Vec::new(),
            PromptDelivery::NewTurn,
            false,
        );
    }
    if session.agent != AgentKind::Codex || session.source == SessionSource::Web {
        return Err("This session is not ready to compact".into());
    }
    let thread_id = session
        .native_session_id
        .ok_or("Codex session has no thread ID")?;
    bridge.compact_thread(&thread_id, session.permission_profile, state, app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_send_stuck_in_its_checks_gives_up_and_never_goes_out_later() {
        let (release, held) = mpsc::channel::<()>();
        let (told, outcome) = mpsc::channel();
        let result = send_within(Duration::from_millis(50), move |attempt| {
            let _ = held.recv();
            let committed = attempt.commit();
            told.send(committed.is_ok()).unwrap();
            committed
        });
        assert!(result.unwrap_err().contains("não foi enviada"));
        release.send(()).unwrap();
        assert!(!outcome.recv().unwrap(), "a prompt given up on must not reach the agent");
    }

    #[test]
    fn a_send_already_going_out_is_waited_for() {
        let result = send_within(Duration::from_millis(20), |attempt| {
            attempt.commit()?;
            std::thread::sleep(Duration::from_millis(120));
            Err("refused by the agent".into())
        });
        assert_eq!(result, Err("refused by the agent".to_string()));
        assert_eq!(send_within(Duration::from_secs(5), |attempt| attempt.commit()), Ok(()));
    }

    #[test]
    fn bounded_file_reads_stop_at_the_limit_and_reject_non_files() {
        assert_eq!(
            read_bounded(std::io::Cursor::new(b"abc"), 3, "large").unwrap(),
            b"abc"
        );
        assert_eq!(
            read_bounded(std::io::repeat(0), 3, "large").unwrap_err(),
            "large"
        );
        assert!(read_regular_file_bounded(&std::env::temp_dir(), 3, "large")
            .unwrap_err()
            .contains("regular"));
        let path = std::env::temp_dir().join(format!("lume-bounded-read-{}", std::process::id()));
        let file = fs::File::create(&path).unwrap();
        file.set_len(1024 * 1024 * 1024).unwrap();
        drop(file);
        assert_eq!(
            read_regular_file_bounded(&path, 3, "large").unwrap_err(),
            "large"
        );
        fs::remove_file(path).unwrap();
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            use std::os::unix::ffi::OsStrExt;
            let fifo =
                std::env::temp_dir().join(format!("lume-bounded-fifo-{}", std::process::id()));
            let name = std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
            assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
            assert!(read_regular_file_bounded(&fifo, 3, "large").is_err());
            fs::remove_file(fifo).unwrap();
        }
    }

    #[test]
    fn native_termination_routes_only_lume_owned_sessions_without_a_cli() {
        let state = AppState::new(Path::new(":memory:")).expect("state");
        state
            .ingest(crate::domain::HookEvent {
                event: crate::domain::HookEventKind::SessionStarted,
                session_id: "codex-app-server:thread-test".into(),
                agent: AgentKind::Codex,
                agent_label: None,
                session_name: Some("Managed session".into()),
                project: Some("project".into()),
                source: Some(SessionSource::Cli),
                source_app: None,
                control_origin: SessionControlOrigin::Lume,
                status_label: None,
                started_at: None,
                process_id: None,
                native_session_id: Some("thread-test".into()),
                working_directory: Some("/work/project".into()),
                permission_profile: None,
                permission: None,
                question: None,
                last_response: None,
                activity: None,
                activities: Vec::new(),
                wait_for_decision: false,
                parent_native_session_id: None,
            })
            .expect("managed session");
        let mut session = state.sessions().expect("sessions").remove(0);
        for agent in [
            AgentKind::Codex,
            AgentKind::OpenCode,
            AgentKind::Grok,
            AgentKind::Antigravity,
        ] {
            session.agent = agent;
            for source in [SessionSource::Cli, SessionSource::Desktop] {
                session.source = source;
                assert!(is_managed_native_session(&session));
                session.control_origin = SessionControlOrigin::External;
                assert!(!is_managed_native_session(&session));
                session.control_origin = SessionControlOrigin::Lume;
            }
        }
        session.source = SessionSource::Cli;
        session.process_id = Some(4242);
        assert!(!is_managed_native_session(&session));
        session.process_id = None;
        session.source = SessionSource::Vscode;
        assert!(!is_managed_native_session(&session));
        session.source = SessionSource::Web;
        assert!(!is_managed_native_session(&session));
        session.source = SessionSource::Desktop;
        session.agent = AgentKind::ClaudeCode;
        assert!(!is_managed_native_session(&session));
    }

    #[test]
    fn unbound_codex_cli_monitor_cannot_dispatch_pending_responses() {
        let state = AppState::new(Path::new(":memory:")).expect("state");
        state
            .ingest(crate::domain::HookEvent {
                event: crate::domain::HookEventKind::SessionStarted,
                session_id: "codex:thread-monitor".into(),
                agent: AgentKind::Codex,
                agent_label: None,
                session_name: Some("Observed conversation".into()),
                project: Some("project".into()),
                source: Some(SessionSource::Cli),
                source_app: None,
                control_origin: SessionControlOrigin::External,
                status_label: None,
                started_at: None,
                process_id: None,
                native_session_id: Some("thread-monitor".into()),
                working_directory: Some("/work/project".into()),
                permission_profile: None,
                permission: None,
                question: None,
                last_response: None,
                activity: None,
                activities: Vec::new(),
                wait_for_decision: false,
                parent_native_session_id: None,
            })
            .expect("observed session");

        let permission_error = resolve_permission(
            &state,
            "codex:thread-monitor",
            "approval",
            PermissionAction::AllowOnce,
        )
        .expect_err("permission must not dispatch by thread id");
        let question_error =
            resolve_question(&state, "codex:thread-monitor", "question", Vec::new())
                .expect_err("question must not dispatch by thread id");
        assert!(permission_error.contains("somente monitorada"));
        assert!(question_error.contains("somente monitorada"));
    }

    #[test]
    fn local_image_preview_is_returned_as_a_valid_data_url() {
        let path = std::env::temp_dir().join(format!(
            "lume-preview-{}-{}.png",
            std::process::id(),
            crate::state::now_millis()
        ));
        fs::write(&path, b"\x89PNG\r\n\x1a\npreview").expect("imagem temporária");

        let preview = local_image_data_url(path.to_str().expect("caminho")).expect("prévia");

        assert!(preview.starts_with("data:image/png;base64,"));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn generic_attachments_are_added_as_quoted_local_paths() {
        let prompt = prompt_with_attachment_paths(
            "Inspect this workbook",
            &["/tmp/report \"final\".xlsx".into()],
        );

        assert!(prompt.starts_with("Inspect this workbook\n\nFiles attached through Lume."));
        assert!(prompt.contains(r#""/tmp/report \"final\".xlsx""#));
    }

    #[test]
    fn missing_codex_rollout_errors_are_recoverable() {
        assert!(is_missing_codex_rollout(
            "no rollout found for thread id thread-1"
        ));
        assert!(is_missing_codex_rollout("Rollout not found"));
        assert!(is_missing_codex_rollout(
            "no rollout thread id found for this session"
        ));
        assert!(!is_missing_codex_rollout("The Codex server is offline"));
    }

    #[test]
    fn active_codex_writer_errors_are_detected() {
        assert!(is_active_codex_writer(
            "thread thread-1 already has an active writer"
        ));
        assert!(!is_active_codex_writer("Rollout not found"));
    }

    #[test]
    fn prompt_interruption_is_limited_to_agents_with_a_safe_protocol() {
        assert!(supports_safe_prompt_interrupt(
            &AgentKind::Codex,
            &SessionSource::Cli
        ));
        assert!(supports_safe_prompt_interrupt(
            &AgentKind::ClaudeCode,
            &SessionSource::Cli
        ));
        assert!(supports_safe_prompt_interrupt(
            &AgentKind::ClaudeCode,
            &SessionSource::Desktop
        ));
        assert!(!supports_safe_prompt_interrupt(
            &AgentKind::ClaudeCode,
            &SessionSource::Vscode
        ));
        assert!(supports_safe_prompt_interrupt(
            &AgentKind::Antigravity,
            &SessionSource::Desktop
        ));
        assert!(!supports_safe_prompt_interrupt(
            &AgentKind::Antigravity,
            &SessionSource::Cli
        ));
        assert!(!supports_safe_prompt_interrupt(
            &AgentKind::Gemini,
            &SessionSource::Cli
        ));
    }

    #[test]
    fn legacy_gemini_cli_is_monitoring_only_but_gemini_web_is_separate() {
        assert!(is_legacy_gemini_monitoring_only(
            &AgentKind::Gemini,
            &SessionSource::Cli
        ));
        assert!(!is_legacy_gemini_monitoring_only(
            &AgentKind::Gemini,
            &SessionSource::Web
        ));
        assert!(!is_legacy_gemini_monitoring_only(
            &AgentKind::Antigravity,
            &SessionSource::Cli
        ));
    }

    #[test]
    fn claude_takeover_is_disabled_until_single_writer_is_guaranteed() {
        let state = AppState::new(Path::new(":memory:")).expect("estado");
        state
            .ingest(crate::domain::HookEvent {
                event: crate::domain::HookEventKind::SessionStarted,
                session_id: "claude:external".into(),
                agent: AgentKind::ClaudeCode,
                agent_label: Some("Claude Code".into()),
                session_name: Some("External thread".into()),
                project: Some("lume".into()),
                source: Some(SessionSource::Cli),
                source_app: None,
                control_origin: SessionControlOrigin::External,
                status_label: None,
                started_at: None,
                process_id: Some(4242),
                native_session_id: Some("thread-external".into()),
                working_directory: Some("/work/lume".into()),
                permission_profile: Some(crate::domain::PermissionProfile {
                    mode: crate::domain::AccessMode::WorkspaceWrite,
                    label: "Workspace".into(),
                    approval_policy: "on-request".into(),
                    approvals_reviewer: None,
                    can_respond_from_lume: false,
                    available_actions: Vec::new(),
                }),
                permission: None,
                question: None,
                last_response: None,
                activity: None,
                activities: Vec::new(),
                wait_for_decision: false,
                parent_native_session_id: None,
            })
            .expect("sessão externa");
        let session = state.sessions().expect("sessões").remove(0);

        let error = takeover_launch_request(&session, SessionModelOverride::default())
            .expect_err("Claude Take Control must remain disabled");
        assert!(error.contains("cannot be resumed"));
    }

    #[test]
    fn cached_attachment_names_cannot_create_nested_paths() {
        assert_eq!(
            cache_attachment_name("../monthly report.xlsx"),
            ".._monthly_report.xlsx"
        );
    }

    #[test]
    fn paired_mobile_can_download_only_a_reported_response_file() {
        let path = std::env::temp_dir().join(format!(
            "lume-response-download-{}-{}.pdf",
            std::process::id(),
            crate::state::now_millis()
        ));
        fs::write(&path, b"response file").expect("arquivo temporário");
        let canonical = fs::canonicalize(&path)
            .expect("caminho")
            .to_string_lossy()
            .to_string();
        let state = AppState::new(Path::new(":memory:")).expect("estado");
        state
            .ingest(crate::domain::HookEvent {
                event: crate::domain::HookEventKind::Activity,
                session_id: "codex:response-download".into(),
                agent: AgentKind::Codex,
                agent_label: Some("Codex".into()),
                session_name: None,
                project: Some("lume".into()),
                source: Some(SessionSource::Cli),
                source_app: None,
                control_origin: SessionControlOrigin::External,
                status_label: None,
                started_at: None,
                process_id: Some(4242),
                native_session_id: Some("response-download".into()),
                working_directory: path
                    .parent()
                    .map(|value| value.to_string_lossy().to_string()),
                permission_profile: None,
                permission: None,
                question: None,
                last_response: None,
                activity: Some(crate::domain::SessionActivity {
                    id: "response-message".into(),
                    kind: "message".into(),
                    title: "Agent response".into(),
                    detail: Some(format!("[Download]({canonical})")),
                    status: "completed".into(),
                    created_at: crate::state::now_millis(),
                    files: Vec::new(),
                    attachments: Vec::new(),
                    append_detail: false,
                }),
                activities: Vec::new(),
                wait_for_decision: false,
                parent_native_session_id: None,
            })
            .expect("resposta");
        let session = state.sessions().expect("sessões").remove(0);
        let attachment_id = session.activities[0].attachments[0].id.clone();

        let payload = response_file_payload(&state, &session.id, &attachment_id)
            .expect("arquivo da resposta");
        assert_eq!(
            payload["name"],
            path.file_name().unwrap().to_string_lossy().as_ref()
        );
        assert_eq!(
            STANDARD
                .decode(payload["dataBase64"].as_str().expect("base64"))
                .expect("conteúdo"),
            b"response file"
        );

        let _ = fs::remove_file(path);
    }

    #[test]
    fn paired_mobile_can_download_only_the_images_of_a_prompt() {
        let folder = std::env::temp_dir().join(format!("lume-prompt-image-{}-{}", std::process::id(), crate::state::now_millis()));
        fs::create_dir_all(&folder).expect("pasta temporária");
        let png = [&b"\x89PNG\r\n\x1a\n"[..], b"pixels"].concat();
        let attachment = |name: &str, mime: &str, bytes: &[u8]| {
            let path = folder.join(name);
            fs::write(&path, bytes).expect("arquivo temporário");
            PromptAttachment { id: name.into(), name: name.into(), mime_type: mime.into(), preview_data_url: String::new(), path: Some(path.to_string_lossy().to_string()) }
        };
        let attachments = vec![
            attachment("photo.png", "image/png", &png),
            attachment("secret.png", "image/png", b"TOKEN=1"),
            attachment("report.pdf", "application/pdf", b"%PDF"),
        ];
        let state = AppState::new(Path::new(":memory:")).expect("estado");
        state
            .ingest(crate::domain::HookEvent {
                event: crate::domain::HookEventKind::Activity,
                session_id: "codex:prompt-image".into(),
                agent: AgentKind::Codex,
                agent_label: Some("Codex".into()),
                session_name: None,
                project: Some("lume".into()),
                source: Some(SessionSource::Cli),
                source_app: None,
                control_origin: SessionControlOrigin::External,
                status_label: None,
                started_at: None,
                process_id: Some(4242),
                native_session_id: Some("prompt-image".into()),
                working_directory: Some(folder.to_string_lossy().to_string()),
                permission_profile: None,
                permission: None,
                question: None,
                last_response: None,
                activity: Some(crate::domain::SessionActivity {
                    id: "prompt".into(),
                    kind: "prompt".into(),
                    title: "Prompt".into(),
                    detail: Some("Look at this".into()),
                    status: "completed".into(),
                    created_at: crate::state::now_millis(),
                    files: Vec::new(),
                    attachments,
                    append_detail: false,
                }),
                activities: Vec::new(),
                wait_for_decision: false,
                parent_native_session_id: None,
            })
            .expect("prompt");
        let session = state.sessions().expect("sessões").remove(0);

        let photo = response_file_payload(&state, &session.id, "photo.png").expect("imagem do prompt");
        assert_eq!(STANDARD.decode(photo["dataBase64"].as_str().expect("base64")).expect("conteúdo"), png);
        assert!(response_file_payload(&state, &session.id, "secret.png").is_err(), "only what really is an image");
        assert!(response_file_payload(&state, &session.id, "report.pdf").is_err());

        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn option_number_becomes_the_agent_answer() {
        let request = PendingQuestion {
            id: "request".into(),
            questions: vec![crate::domain::InteractiveQuestion {
                id: "approach".into(),
                header: "Approach".into(),
                question: "Which approach?".into(),
                is_other: true,
                is_secret: false,
                options: vec![
                    crate::domain::QuestionOption {
                        label: "First".into(),
                        description: String::new(),
                    },
                    crate::domain::QuestionOption {
                        label: "Second".into(),
                        description: String::new(),
                    },
                ],
            }],
            requested_at: "0".into(),
        };
        let answers = question_answers_from_prompt(&request, "2").expect("resposta");
        assert_eq!(answers[0].answers, vec!["Second"]);
    }

    #[test]
    fn omp_profile_from_label_extracts_custom_profiles() {
        assert_eq!(omp_profile_from_label("Oh My Pi · dev"), Some("dev"));
        assert_eq!(
            omp_profile_from_label("Oh My Pi · my-team"),
            Some("my-team")
        );
        assert_eq!(omp_profile_from_label("Oh My Pi"), None);
        assert_eq!(omp_profile_from_label("Codex"), None);
        assert_eq!(omp_profile_from_label(""), None);
    }

    #[test]
    fn a_writer_that_releases_in_time_is_not_reported() {
        let mut attempts = 0;
        let result = retry_while_writer_is_active(|| {
            attempts += 1;
            if attempts < 3 {
                Err("thread t already has an active writer".to_string())
            } else {
                Ok(attempts)
            }
        });
        assert_eq!(result, Ok(3));
        let other: Result<u32, String> =
            retry_while_writer_is_active(|| Err("Rollout not found".into()));
        assert_eq!(other, Err("Rollout not found".into()));
    }

    #[test]
    fn missing_active_turn_is_an_idempotent_interruption() {
        assert!(is_no_active_prompt(
            "This agent does not have a prompt running right now"
        ));
        assert!(is_no_active_prompt("No active turn for this thread"));
        assert!(is_no_active_prompt("ACP agent is not running"));
        assert!(is_no_active_prompt("omp RPC session is not running"));
        assert!(!is_no_active_prompt("App Server connection failed"));
    }

    #[test]
    fn fast_mode_keeps_the_effort_the_chat_already_runs_with() {
        let option = |value: &str| claude_control::ClaudeEffortOption {
            value: value.into(),
            description: String::new(),
        };
        let opus = claude_control::ClaudeModelOption {
            model: "claude-opus-5-5".into(),
            display_name: "Opus 5.5".into(),
            description: String::new(),
            is_default: false,
            default_reasoning_effort: "high".into(),
            supported_reasoning_efforts: vec![option("low"), option("medium"), option("high")],
            supports_auto_mode: true,
            supports_fast_mode: true,
        };
        // The effort the chat runs with now is kept, not the new model's default.
        assert_eq!(
            effort_for_fast_model(None, Some("low"), &opus).as_deref(),
            Some("low")
        );
        // An effort picked for the chat comes first.
        assert_eq!(
            effort_for_fast_model(Some("medium"), Some("low"), &opus).as_deref(),
            Some("medium")
        );
        // One the new model does not offer falls to the next, then to its default.
        assert_eq!(
            effort_for_fast_model(Some("max"), Some("low"), &opus).as_deref(),
            Some("low")
        );
        assert_eq!(
            effort_for_fast_model(Some("max"), Some("xhigh"), &opus).as_deref(),
            Some("high")
        );
        assert_eq!(
            effort_for_fast_model(None, None, &opus).as_deref(),
            Some("high")
        );
    }

    #[test]
    fn persisted_permission_modes_survive_restart_and_rollout_reingestion() {
        let db_path = std::env::temp_dir().join(format!(
            "lume-permission-persistence-{}-{}.sqlite3",
            std::process::id(),
            crate::state::now_millis()
        ));
        let make_event = |session_id: &str, agent: AgentKind, native_id: &str| {
            crate::domain::HookEvent {
                event: crate::domain::HookEventKind::SessionStarted,
                session_id: session_id.into(),
                agent,
                agent_label: Some("Agent".into()),
                session_name: None,
                project: Some("lume".into()),
                source: Some(SessionSource::Desktop),
                source_app: None,
                control_origin: SessionControlOrigin::Lume,
                status_label: None,
                started_at: None,
                process_id: None,
                native_session_id: Some(native_id.into()),
                working_directory: Some("/work/lume".into()),
                permission_profile: Some(codex_permissions::scope("default").unwrap()),
                permission: None,
                question: None,
                last_response: None,
                activity: None,
                activities: Vec::new(),
                wait_for_decision: false,
                parent_native_session_id: None,
            }
        };

        {
            let state = AppState::new(&db_path).expect("estado inicial");
            state
                .ingest(make_event(
                    "claude:thread-claude",
                    AgentKind::ClaudeCode,
                    "thread-claude",
                ))
                .expect("claude");
            state
                .ingest(make_event(
                    "codex-app-server:thread-codex",
                    AgentKind::Codex,
                    "thread-codex",
                ))
                .expect("codex");
            state
                .ingest(make_event(
                    "antigravity-acp:thread-agy",
                    AgentKind::Antigravity,
                    "thread-agy",
                ))
                .expect("antigravity");
            state
                .ingest(make_event("omp-rpc:thread-omp", AgentKind::Omp, "thread-omp"))
                .expect("omp");

            state
                .set_permission_mode_override("claude:thread-claude", "acceptEdits")
                .expect("modo claude");
            state
                .set_permission_scope(
                    "claude:thread-claude",
                    crate::adapters::claude_direct_profile(Some("acceptEdits")),
                )
                .expect("escopo claude");

            state
                .set_permission_mode_override("codex-app-server:thread-codex", "full_access")
                .expect("modo codex");
            state
                .set_permission_scope(
                    "codex-app-server:thread-codex",
                    codex_permissions::scope("full_access").unwrap(),
                )
                .expect("escopo codex");

            state
                .set_permission_mode_override("antigravity-acp:thread-agy", "allow_all")
                .expect("modo antigravity");
            state
                .set_permission_scope(
                    "antigravity-acp:thread-agy",
                    crate::antigravity_acp::permission_profile("allow_all"),
                )
                .expect("escopo antigravity");

            state
                .set_permission_mode_override("omp-rpc:thread-omp", "full_access")
                .expect("modo omp");
            state
                .set_permission_scope(
                    "omp-rpc:thread-omp",
                    omp_permission_profile(crate::domain::AccessMode::FullAccess),
                )
                .expect("escopo omp");
        }

        let reloaded = AppState::new(&db_path).expect("estado recarregado");
        assert_eq!(
            session_permission_settings(&reloaded, "claude:thread-claude")
                .expect("permissões claude")
                .mode,
            "acceptEdits"
        );
        assert_eq!(
            session_permission_settings(&reloaded, "codex-app-server:thread-codex")
                .expect("permissões codex")
                .mode,
            "full_access"
        );
        assert_eq!(
            session_permission_settings(&reloaded, "antigravity-acp:thread-agy")
                .expect("permissões antigravity")
                .mode,
            "allow_all"
        );
        assert_eq!(
            session_permission_settings(&reloaded, "omp-rpc:thread-omp")
                .expect("permissões omp")
                .mode,
            "full_access"
        );

        // Simulate startup rollout bootstrap reporting an older workspace-write turn_context.
        reloaded
            .ingest(make_event(
                "codex-app-server:thread-codex",
                AgentKind::Codex,
                "thread-codex",
            ))
            .expect("reingestão do rollout");
        let codex_session = reloaded
            .connected_session("codex-app-server:thread-codex")
            .expect("sessão codex");
        assert_eq!(
            codex_session.permission_profile.mode,
            crate::domain::AccessMode::FullAccess
        );
        assert_eq!(
            session_permission_settings(&reloaded, "codex-app-server:thread-codex")
                .expect("permissões codex após rollout")
                .mode,
            "full_access"
        );

        let _ = fs::remove_file(db_path);
    }

    #[test]
    fn answering_a_permission_that_is_gone_is_recognised_as_stale() {
        let db_path = std::env::temp_dir().join(format!(
            "lume-stale-permission-{}-{}.sqlite3",
            std::process::id(),
            crate::state::now_millis()
        ));
        let state = AppState::new(&db_path).expect("estado inicial");
        state
            .ingest(crate::domain::HookEvent {
                event: crate::domain::HookEventKind::SessionStarted,
                session_id: "claude:thread-stale".into(),
                agent: AgentKind::ClaudeCode,
                agent_label: Some("Claude Code".into()),
                session_name: None,
                project: Some("lume".into()),
                source: Some(SessionSource::Desktop),
                source_app: None,
                control_origin: SessionControlOrigin::Lume,
                status_label: None,
                started_at: None,
                process_id: None,
                native_session_id: Some("thread-stale".into()),
                working_directory: Some("/work/lume".into()),
                permission_profile: Some(codex_permissions::scope("default").unwrap()),
                permission: None,
                question: None,
                last_response: None,
                activity: None,
                activities: Vec::new(),
                wait_for_decision: false,
                parent_native_session_id: None,
            })
            .expect("sessão");

        // The chat still shows a card for a request the session no longer has.
        let error = state
            .resolve_permission("claude:thread-stale", "gone", crate::domain::PermissionAction::AllowOnce)
            .expect_err("nothing is pending");
        assert!(is_stale_permission_error(&error), "{error}");
        assert!(!is_stale_permission_error("Sessão não encontrada"));

        let _ = fs::remove_file(db_path);
    }
}
