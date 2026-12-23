//! Claude processes an earlier Lume left working on a conversation.
//!
//! When Lume ends abruptly (a crash, a forced restart), the Claude it was running goes on: only the pipes to it
//! close. Its hooks still report each step, but the new Lume knew of no process behind the chat, ended its turn with
//! an error and started a second Claude on the same conversation with the next message, both writing at once. Such a
//! process is followed until it ends instead: the chat reads as working, Stop reaches it and a new message waits.

use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};

use tauri::AppHandle;

use crate::{discovery, domain::AgentKind, launcher, state::AppState};

const CHECK_EVERY: Duration = Duration::from_secs(1);
/// How long a process asked to stop has to end by itself.
const STOP_GRACE: Duration = Duration::from_secs(5);

/// The process followed for each chat, by the chat's id.
fn followed() -> &'static Mutex<HashMap<String, u32>> {
    static FOLLOWED: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();
    FOLLOWED.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Whether a process of an earlier Lume is working on this chat.
pub fn is_followed(session_id: &str) -> bool {
    followed().lock().is_ok_and(|followed| followed.contains_key(session_id))
}

/// Whether this chat was never looked at since Lume opened. Only what was running before can have been left behind,
/// so a quiet chat needs one look.
pub fn first_look(session_id: &str) -> bool {
    static SEEN: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SEEN.get_or_init(|| Mutex::new(HashSet::new()))
        .lock()
        .is_ok_and(|mut seen| seen.insert(session_id.to_string()))
}

/// Follows the process that still works on this chat's conversation, when there is one. True while it works.
pub fn follow(app: &AppHandle, state: &AppState, session_id: &str, native_id: &str) -> bool {
    if is_followed(session_id) {
        return true;
    }
    if crate::claude_session::get(session_id).is_some() {
        return false;
    }
    let Some(pid) = left_working(native_id) else {
        return false;
    };
    match followed().lock() {
        Ok(mut followed) => {
            if followed.insert(session_id.to_string(), pid).is_some() {
                return true;
            }
        }
        Err(_) => return false,
    }
    launcher::report_claude_working(app, state, session_id, native_id);
    // Discovery must not list the process as a session of its own, nor a usage probe run beside it.
    let held = (crate::claude_control::OwnedProcess::new(pid), launcher::InFlight::begin());
    let (app, state) = (app.clone(), state.clone());
    let (chat, native_id) = (session_id.to_string(), native_id.to_string());
    let watching = thread::Builder::new().name("lume-claude-survivor".into()).spawn(move || {
        wait_for_end(
            || discovery::is_resumed_prompt_process(pid, &native_id, &AgentKind::ClaudeCode),
            || launcher::claude_interrupt_pending(&chat),
            || discovery::end_resumed_prompt_process(pid, &native_id, &AgentKind::ClaudeCode),
            CHECK_EVERY,
            STOP_GRACE,
        );
        drop(held);
        forget(&chat);
        launcher::finish_left_behind_claude(&app, &state, &chat, &native_id);
    });
    if watching.is_err() {
        forget(session_id);
        return false;
    }
    true
}

fn forget(session_id: &str) {
    if let Ok(mut followed) = followed().lock() {
        followed.remove(session_id);
    }
}

/// The Claude working on this conversation that this Lume did not start.
fn left_working(native_id: &str) -> Option<u32> {
    crate::integrations::claude_busy_headless_pids(native_id)
        .into_iter()
        .filter(|pid| !crate::claude_control::is_probe_process(*pid))
        .find(|pid| discovery::is_resumed_prompt_process(*pid, native_id, &AgentKind::ClaudeCode))
}

/// Returns when the process is gone. One that was asked to stop gets a moment to end by itself, then is ended.
fn wait_for_end(
    alive: impl Fn() -> bool,
    asked_to_stop: impl Fn() -> bool,
    end: impl Fn(),
    every: Duration,
    grace: Duration,
) {
    let mut stopping: Option<Instant> = None;
    while alive() {
        if asked_to_stop() {
            if stopping.get_or_insert_with(Instant::now).elapsed() >= grace {
                end();
            }
        } else {
            stopping = None;
        }
        thread::sleep(every);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn a_process_left_behind_is_followed_to_its_end_and_ended_only_after_a_stop() {
        let step = Duration::from_millis(1);
        let checks = Cell::new(0);
        let ended = Cell::new(false);
        wait_for_end(
            || {
                checks.set(checks.get() + 1);
                checks.get() < 6
            },
            || false,
            || ended.set(true),
            step,
            Duration::ZERO,
        );
        assert_eq!(checks.get(), 6, "it is followed until it is gone");
        assert!(!ended.get(), "one nobody stopped is left to finish");

        let ended = Cell::new(false);
        wait_for_end(|| !ended.get(), || true, || ended.set(true), step, Duration::from_millis(5));
        assert!(ended.get(), "one that ignores Stop is ended");
    }

    #[test]
    fn a_quiet_chat_is_looked_at_once() {
        assert!(first_look("test-survivor-chat"));
        assert!(!first_look("test-survivor-chat"));
        assert!(!is_followed("test-survivor-chat"));
    }
}
