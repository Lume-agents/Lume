//! Scheduled and recurring prompt automations with Desktop and Mobile notifications.

use std::{
    collections::HashSet,
    path::Path,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use chrono::{Datelike, FixedOffset, NaiveDate, NaiveTime, TimeZone, Utc};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_notification::NotificationExt;

use crate::{
    browser_server::BrowserControl,
    codex_bridge::CodexBridge,
    control,
    domain::{
        AgentKind, PromptDelivery, ScheduleKind, ScheduledTask, ScheduledTaskRun,
        ScheduledTaskTarget,
    },
    integrations::IntegrationKind,
    launcher::LaunchRequest,
    protocol,
    state::{now_millis, AppState},
};

const TICK_INTERVAL: Duration = Duration::from_secs(15);
const MIN_INTERVAL_MINUTES: u32 = 5;
const MAX_INTERVAL_MINUTES: u32 = 7 * 24 * 60;

#[derive(Clone, Default)]
pub struct SchedulerRuntime {
    running: Arc<Mutex<HashSet<String>>>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ScheduledTaskNotificationPayload {
    task_id: String,
    task_name: String,
    status: String,
    summary: String,
    session_id: Option<String>,
    occurred_at: i64,
}

impl SchedulerRuntime {
    pub fn start_monitor(
        &self,
        state: AppState,
        app: AppHandle,
        bridge: CodexBridge,
        browser: BrowserControl,
    ) {
        let runtime = self.clone();
        thread::spawn(move || {
            runtime.ensure_next_runs(&state);
            loop {
                thread::sleep(TICK_INTERVAL);
                runtime.tick(&app, &state, &bridge, &browser);
            }
        });
    }

    fn ensure_next_runs(&self, state: &AppState) {
        let now = now_millis();
        let Ok(tasks) = state.list_scheduled_tasks() else {
            return;
        };
        for mut task in tasks {
            if task.enabled && task.next_run_at.is_none() {
                task.next_run_at = compute_next_run_at(&task, now);
                if task.next_run_at.is_none() && task.schedule_kind == ScheduleKind::Once {
                    task.enabled = false;
                }
                let _ = state.save_scheduled_task(&task);
            }
        }
    }

    fn tick(
        &self,
        app: &AppHandle,
        state: &AppState,
        bridge: &CodexBridge,
        browser: &BrowserControl,
    ) {
        let now = now_millis();
        let Ok(tasks) = state.list_scheduled_tasks() else {
            return;
        };
        let due_ids: Vec<String> = tasks
            .into_iter()
            .filter(|task| {
                task.enabled
                    && task
                        .next_run_at
                        .is_some_and(|next_at| next_at <= now)
            })
            .map(|task| task.id)
            .collect();

        for task_id in due_ids {
            let runtime = self.clone();
            let app = app.clone();
            let state = state.clone();
            let bridge = bridge.clone();
            let browser = browser.clone();
            thread::spawn(move || {
                let _ = runtime.execute_task(&app, &state, &bridge, &browser, &task_id, false);
            });
        }
    }

    pub fn execute_task(
        &self,
        app: &AppHandle,
        state: &AppState,
        bridge: &CodexBridge,
        browser: &BrowserControl,
        task_id: &str,
        manual: bool,
    ) -> Result<ScheduledTaskRun, String> {
        {
            let mut running = self
                .running
                .lock()
                .map_err(|_| "Could not lock scheduler state".to_string())?;
            if !running.insert(task_id.to_string()) {
                return Err("This automation is already running".into());
            }
        }
        let result = self.execute_task_inner(app, state, bridge, browser, task_id, manual);
        if let Ok(mut running) = self.running.lock() {
            running.remove(task_id);
        }
        result
    }

    fn execute_task_inner(
        &self,
        app: &AppHandle,
        state: &AppState,
        bridge: &CodexBridge,
        browser: &BrowserControl,
        task_id: &str,
        manual: bool,
    ) -> Result<ScheduledTaskRun, String> {
        let mut task = state
            .scheduled_task(task_id)?
            .ok_or_else(|| "Scheduled task not found".to_string())?;
        let started_at = now_millis();

        // Advance the schedule immediately so a crash or restart cannot fire duplicate runs.
        if !manual {
            if task.schedule_kind == ScheduleKind::Once {
                task.enabled = false;
                task.next_run_at = None;
            } else {
                task.next_run_at = compute_next_run_at(&task, started_at);
            }
            task.updated_at = started_at;
            let _ = state.save_scheduled_task(&task);
        }

        let dispatch = dispatch_task(app, state, bridge, browser, &task);
        let finished_at = now_millis();
        let (status, summary, session_id) = match dispatch {
            Ok((session_id, summary)) => ("triggered".to_string(), summary, session_id),
            Err(error) => ("failed".to_string(), error, task.session_id.clone()),
        };

        task.last_run_at = Some(started_at);
        task.last_run_status = Some(status.clone());
        task.last_run_summary = Some(summary.clone());
        if session_id.is_some() {
            task.last_session_id = session_id.clone();
        }
        task.updated_at = finished_at;
        let _ = state.save_scheduled_task(&task);

        let run = ScheduledTaskRun {
            id: format!("run-{}-{started_at}", task.id),
            task_id: task.id.clone(),
            task_name: task.name.clone(),
            status: status.clone(),
            summary: summary.clone(),
            session_id: session_id.clone(),
            started_at,
            finished_at,
        };
        let _ = state.record_scheduled_task_run(&run);
        let _ = app.emit("lume://scheduled-tasks-changed", &run);

        if task.notify_desktop {
            let _ = app.emit(
                "lume://scheduled-task-triggered",
                ScheduledTaskNotificationPayload {
                    task_id: task.id.clone(),
                    task_name: task.name.clone(),
                    status: status.clone(),
                    summary: summary.clone(),
                    session_id: session_id.clone(),
                    occurred_at: finished_at,
                },
            );
            let popup_enabled = state
                .preferences()
                .map(|prefs| prefs.popup_notifications_enabled)
                .unwrap_or(true);
            if popup_enabled {
                let title = if status == "failed" {
                    format!("Lume · Falha em {}", task.name)
                } else {
                    format!("Lume · {}", task.name)
                };
                let _ = app.notification().builder().title(title).body(&summary).show();
            }
        }

        if task.notify_mobile {
            protocol::emit_scheduled_task(
                app,
                task.id.clone(),
                task.name.clone(),
                status,
                summary,
                session_id,
            );
        }

        Ok(run)
    }
}

fn dispatch_task(
    app: &AppHandle,
    state: &AppState,
    bridge: &CodexBridge,
    browser: &BrowserControl,
    task: &ScheduledTask,
) -> Result<(Option<String>, String), String> {
    let prompt = task.prompt.trim();
    if prompt.is_empty() {
        return Err("Automation prompt is empty".into());
    }
    match task.target_kind {
        ScheduledTaskTarget::ExistingSession => {
            let session_id = task
                .session_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| "Select a target chat for this automation".to_string())?;
            control::submit_prompt(
                app,
                state,
                bridge,
                browser,
                session_id,
                prompt,
                Vec::new(),
                PromptDelivery::NewTurn,
                true,
            )?;
            let label = state
                .sessions()
                .ok()
                .and_then(|list| list.into_iter().find(|session| session.id == session_id))
                .map(|session| {
                    if !session.session_name.trim().is_empty() {
                        session.session_name
                    } else {
                        session.project
                    }
                })
                .unwrap_or_else(|| "chat".into());
            Ok((
                Some(session_id.to_string()),
                format!("Prompt enviado para {label}"),
            ))
        }
        ScheduledTaskTarget::NewSession => {
            let directory = task.working_directory.trim();
            if directory.is_empty() || !Path::new(directory).is_dir() {
                return Err("Project folder is missing or no longer exists".into());
            }
            let integration = agent_to_integration(&task.agent)
                .ok_or_else(|| "This agent cannot be launched automatically".to_string())?;
            let before_ids: HashSet<String> = state
                .sessions()
                .unwrap_or_default()
                .into_iter()
                .map(|session| session.id)
                .collect();
            let request = LaunchRequest {
                agent: integration,
                working_directory: directory.to_string(),
                resume: false,
                resume_id: None,
                target: "lume".to_string(),
                profile: None,
                initial_prompt: Some(prompt.to_string()),
                permission_mode: None,
                approval_policy: None,
                model: None,
                reasoning_effort: None,
                fast_mode: None,
            };
            crate::launch_session_impl(app, state, bridge, request)?;
            let new_session_id = state
                .sessions()
                .unwrap_or_default()
                .into_iter()
                .filter(|session| !before_ids.contains(&session.id))
                .max_by_key(|session| session.updated_at)
                .map(|session| session.id);
            let folder_name = Path::new(directory)
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or(directory);
            Ok((
                new_session_id,
                format!("Nova sessão {} iniciada em {folder_name}", agent_label(&task.agent)),
            ))
        }
    }
}

fn agent_to_integration(agent: &AgentKind) -> Option<IntegrationKind> {
    match agent {
        AgentKind::Codex => Some(IntegrationKind::Codex),
        AgentKind::Claude | AgentKind::ClaudeCode => Some(IntegrationKind::Claude),
        AgentKind::Antigravity => Some(IntegrationKind::Antigravity),
        AgentKind::OpenCode => Some(IntegrationKind::OpenCode),
        AgentKind::DeepSeek => Some(IntegrationKind::DeepSeek),
        AgentKind::Gemini => Some(IntegrationKind::Gemini),
        AgentKind::Omp => Some(IntegrationKind::Omp),
        AgentKind::Grok => Some(IntegrationKind::Grok),
        AgentKind::ChatGpt | AgentKind::Unknown => None,
    }
}

fn agent_label(agent: &AgentKind) -> &'static str {
    match agent {
        AgentKind::Codex => "Codex",
        AgentKind::Claude | AgentKind::ClaudeCode => "Claude Code",
        AgentKind::Antigravity => "Antigravity",
        AgentKind::OpenCode => "OpenCode",
        AgentKind::DeepSeek => "DeepSeek",
        AgentKind::Gemini => "Gemini",
        AgentKind::Omp => "Oh My Pi",
        AgentKind::Grok => "Grok",
        AgentKind::ChatGpt => "ChatGPT",
        AgentKind::Unknown => "Agent",
    }
}

pub fn normalize_task_for_save(
    mut task: ScheduledTask,
    existing: Option<&ScheduledTask>,
    now_ms: i64,
) -> Result<ScheduledTask, String> {
    task.name = task.name.trim().to_string();
    task.prompt = task.prompt.trim().to_string();
    task.working_directory = task.working_directory.trim().to_string();
    if task.name.is_empty() {
        return Err("Give the automation a name".into());
    }
    if task.prompt.is_empty() {
        return Err("Write the prompt this automation will send".into());
    }
    if task.prompt.len() > 16 * 1024 {
        return Err("The automation prompt exceeds the 16 KB limit".into());
    }
    match task.target_kind {
        ScheduledTaskTarget::NewSession => {
            if task.working_directory.is_empty() {
                return Err("Choose a project folder for the automation".into());
            }
            if agent_to_integration(&task.agent).is_none() {
                return Err("Choose an agent Lume can launch".into());
            }
            task.session_id = None;
        }
        ScheduledTaskTarget::ExistingSession => {
            let sid = task
                .session_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            if sid.is_none() {
                return Err("Choose a target chat for the automation".into());
            }
            task.session_id = sid;
        }
    }

    if task.id.trim().is_empty() {
        let mut bytes = [0u8; 6];
        let _ = getrandom::getrandom(&mut bytes);
        let suffix: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        task.id = format!("auto-{now_ms}-{suffix}");
    }

    task.timezone_offset_minutes = task.timezone_offset_minutes.clamp(-14 * 60, 14 * 60);

    match task.schedule_kind {
        ScheduleKind::Interval => {
            let mins = task
                .interval_minutes
                .unwrap_or(60)
                .clamp(MIN_INTERVAL_MINUTES, MAX_INTERVAL_MINUTES);
            task.interval_minutes = Some(mins);
        }
        ScheduleKind::Daily | ScheduleKind::Weekly => {
            let time = task
                .time_of_day
                .as_deref()
                .unwrap_or("09:00")
                .trim();
            let (hour, minute) = parse_hh_mm(time)
                .ok_or_else(|| "Enter a valid time in HH:MM format".to_string())?;
            task.time_of_day = Some(format!("{hour:02}:{minute:02}"));
            if task.schedule_kind == ScheduleKind::Weekly {
                let mut days: Vec<u8> = task
                    .weekdays
                    .into_iter()
                    .filter(|day| (1..=7).contains(day))
                    .collect();
                days.sort_unstable();
                days.dedup();
                if days.is_empty() {
                    days = vec![1, 2, 3, 4, 5];
                }
                task.weekdays = days;
            }
        }
        ScheduleKind::Once => {
            if task.run_at.is_none() {
                return Err("Choose the date and time to run this automation".into());
            }
        }
    }

    if let Some(prev) = existing {
        task.created_at = prev.created_at;
        if task.last_run_at.is_none() {
            task.last_run_at = prev.last_run_at;
            task.last_run_status = prev.last_run_status.clone();
            task.last_run_summary = prev.last_run_summary.clone();
            task.last_session_id = prev.last_session_id.clone();
        }
    } else if task.created_at == 0 {
        task.created_at = now_ms;
    }
    task.updated_at = now_ms;
    task.next_run_at = compute_next_run_at(&task, now_ms);
    Ok(task)
}

/// Computes the next UTC epoch millisecond timestamp strictly after `now_ms`.
pub fn compute_next_run_at(task: &ScheduledTask, now_ms: i64) -> Option<i64> {
    if !task.enabled {
        return None;
    }
    match task.schedule_kind {
        ScheduleKind::Interval => {
            let mins = task
                .interval_minutes
                .unwrap_or(60)
                .clamp(MIN_INTERVAL_MINUTES, MAX_INTERVAL_MINUTES) as i64;
            Some(now_ms.saturating_add(mins * 60_000))
        }
        ScheduleKind::Once => task.run_at.filter(|&target| target > now_ms),
        ScheduleKind::Daily => {
            let (hour, minute) = parse_hh_mm(task.time_of_day.as_deref().unwrap_or("09:00"))?;
            next_wall_clock_occurrence(
                now_ms,
                task.timezone_offset_minutes,
                hour,
                minute,
                &[1, 2, 3, 4, 5, 6, 7],
            )
        }
        ScheduleKind::Weekly => {
            let (hour, minute) = parse_hh_mm(task.time_of_day.as_deref().unwrap_or("09:00"))?;
            let days = if task.weekdays.is_empty() {
                vec![1, 2, 3, 4, 5]
            } else {
                task.weekdays.clone()
            };
            next_wall_clock_occurrence(now_ms, task.timezone_offset_minutes, hour, minute, &days)
        }
    }
}

fn next_wall_clock_occurrence(
    now_ms: i64,
    offset_minutes: i32,
    hour: u32,
    minute: u32,
    allowed_weekdays: &[u8],
) -> Option<i64> {
    let offset_secs = offset_minutes.clamp(-14 * 60, 14 * 60) * 60;
    let tz = FixedOffset::east_opt(offset_secs)?;
    let now_utc = Utc.timestamp_millis_opt(now_ms).single()?;
    let now_local = now_utc.with_timezone(&tz);
    let base_date = now_local.date_naive();
    let target_time = NaiveTime::from_hms_opt(hour, minute, 0)?;

    for day_offset in 0..=7 {
        let candidate_date: NaiveDate = base_date + chrono::Duration::days(day_offset);
        let iso_weekday = candidate_date.weekday().number_from_monday() as u8;
        if !allowed_weekdays.contains(&iso_weekday) {
            continue;
        }
        let naive = candidate_date.and_time(target_time);
        let local_dt = tz.from_local_datetime(&naive).single()?;
        let candidate_ms = local_dt.timestamp_millis();
        if candidate_ms > now_ms {
            return Some(candidate_ms);
        }
    }
    None
}

fn parse_hh_mm(input: &str) -> Option<(u32, u32)> {
    let (h, m) = input.trim().split_once(':')?;
    let hour: u32 = h.parse().ok()?;
    let minute: u32 = m.parse().ok()?;
    if hour < 24 && minute < 60 {
        Some((hour, minute))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc_ms(iso: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(iso)
            .expect("valid timestamp")
            .timestamp_millis()
    }

    #[test]
    fn interval_schedule_clamps_and_advances() {
        let now = utc_ms("2026-12-17T12:00:00Z");
        let task = ScheduledTask {
            enabled: true,
            schedule_kind: ScheduleKind::Interval,
            interval_minutes: Some(2), // below minimum -> clamped to 5
            ..Default::default()
        };
        assert_eq!(compute_next_run_at(&task, now), Some(now + 5 * 60_000));

        let disabled = ScheduledTask {
            enabled: false,
            ..task
        };
        assert_eq!(compute_next_run_at(&disabled, now), None);
    }

    #[test]
    fn daily_schedule_respects_local_timezone_offset() {
        // 2026-12-17 11:30 UTC == 08:30 UTC-3 (BRT)
        let morning_brt = utc_ms("2026-12-17T11:30:00Z");
        let task = ScheduledTask {
            enabled: true,
            schedule_kind: ScheduleKind::Daily,
            time_of_day: Some("09:00".into()),
            timezone_offset_minutes: -180,
            ..Default::default()
        };
        // Next run is same day 09:00 BRT == 12:00 UTC
        assert_eq!(
            compute_next_run_at(&task, morning_brt),
            Some(utc_ms("2026-12-17T12:00:00Z"))
        );

        // At 12:00 UTC (exact 09:00 BRT), next run moves to tomorrow 09:00 BRT
        let exact_time = utc_ms("2026-12-17T12:00:00Z");
        assert_eq!(
            compute_next_run_at(&task, exact_time),
            Some(utc_ms("2026-12-18T12:00:00Z"))
        );
    }

    #[test]
    fn weekly_schedule_picks_next_allowed_weekday() {
        // 2026-12-18 is Friday (ISO weekday 5), 10:00 UTC
        let friday = utc_ms("2026-12-18T10:00:00Z");
        let task = ScheduledTask {
            enabled: true,
            schedule_kind: ScheduleKind::Weekly,
            time_of_day: Some("09:00".into()),
            weekdays: vec![1, 3, 5], // Mon, Wed, Fri
            timezone_offset_minutes: 0,
            ..Default::default()
        };
        // Friday 09:00 already passed -> next is Monday 2026-12-21 09:00 UTC
        assert_eq!(
            compute_next_run_at(&task, friday),
            Some(utc_ms("2026-12-21T09:00:00Z"))
        );
    }

    #[test]
    fn once_schedule_only_returns_future_timestamps() {
        let now = utc_ms("2026-12-17T12:00:00Z");
        let future = utc_ms("2026-12-17T15:00:00Z");
        let past = utc_ms("2026-12-17T11:00:00Z");
        let task = ScheduledTask {
            enabled: true,
            schedule_kind: ScheduleKind::Once,
            run_at: Some(future),
            ..Default::default()
        };
        assert_eq!(compute_next_run_at(&task, now), Some(future));

        let past_task = ScheduledTask {
            run_at: Some(past),
            ..task
        };
        assert_eq!(compute_next_run_at(&past_task, now), None);
    }
}
