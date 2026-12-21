//! `!command` in a chat: runs in a real terminal in the session's folder, so commands that ask
//! things (`gh auth login`, `npm login`, a `[y/N]`) can be answered from the chat.

use std::{
    collections::HashMap,
    io::{Read, Write},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, OnceLock,
    },
    thread,
};

use base64::Engine;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::state::AppState;

/// The output a finished command leaves in the chat, from its end.
const RECORDED_OUTPUT_LIMIT: usize = 12 * 1024;
/// What Lume keeps of a running command's output to record when it ends.
const KEPT_OUTPUT_LIMIT: usize = 64 * 1024;

pub const OUTPUT_EVENT: &str = "shell-terminal-output";
pub const EXIT_EVENT: &str = "shell-terminal-exit";

struct Terminal {
    writer: Mutex<Box<dyn Write + Send>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
}

fn terminals() -> &'static Mutex<HashMap<String, Arc<Terminal>>> {
    static TERMINALS: OnceLock<Mutex<HashMap<String, Arc<Terminal>>>> = OnceLock::new();
    TERMINALS.get_or_init(Default::default)
}

fn terminal(id: &str) -> Result<Arc<Terminal>, String> {
    terminals()
        .lock()
        .ok()
        .and_then(|terminals| terminals.get(id).cloned())
        .ok_or_else(|| "Esse comando já terminou".to_string())
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OutputPayload<'a> {
    id: &'a str,
    /// Raw terminal bytes, base64: escape sequences split across reads must reach the terminal whole.
    data: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExitPayload<'a> {
    id: &'a str,
    session_id: &'a str,
    exit_code: Option<u32>,
}

/// Starts `command` in the session's folder and returns the terminal's id. Output arrives as
/// `shell-terminal-output` events and the end as `shell-terminal-exit`; the command and the end of its
/// output are written into the chat.
pub fn start(
    app: &AppHandle,
    state: &AppState,
    session_id: &str,
    command: &str,
    cols: u16,
    rows: u16,
) -> Result<String, String> {
    let command = command.trim();
    if command.is_empty() {
        return Err("Escreva um comando depois do !".into());
    }
    if crate::remote_sessions::is_remote(session_id) {
        return Err("Comandos com ! rodam só em chats deste computador".into());
    }
    let session = state.connected_session(session_id)?;
    let folder = session
        .working_directory
        .clone()
        .filter(|folder| std::path::Path::new(folder).is_dir())
        .ok_or("Este chat não tem uma pasta de projeto para rodar o comando")?;

    let pair = native_pty_system()
        .openpty(PtySize {
            rows: rows.max(4),
            cols: cols.max(20),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|error| format!("Não foi possível abrir um terminal: {error}"))?;
    let mut builder = shell_command(command);
    builder.cwd(&folder);
    builder.env("TERM", "xterm-256color");
    builder.env("COLORTERM", "truecolor");
    let mut child = pair
        .slave
        .spawn_command(builder)
        .map_err(|error| format!("Não foi possível iniciar o comando: {error}"))?;
    drop(pair.slave);
    let mut reader = pair
        .master
        .try_clone_reader()
        .map_err(|error| error.to_string())?;
    let writer = pair.master.take_writer().map_err(|error| error.to_string())?;

    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = format!("shell-{}-{}", crate::state::now_millis(), NEXT.fetch_add(1, Ordering::Relaxed));
    let terminal = Arc::new(Terminal {
        writer: Mutex::new(writer),
        master: Mutex::new(pair.master),
        killer: Mutex::new(child.clone_killer()),
    });
    if let Ok(mut terminals) = terminals().lock() {
        terminals.insert(id.clone(), terminal);
    }

    let kept = Arc::new(Mutex::new(Vec::<u8>::new()));
    let reading = {
        let (app, id, kept) = (app.clone(), id.clone(), kept.clone());
        thread::Builder::new()
            .name("lume-shell-output".into())
            .spawn(move || {
                let mut buffer = [0u8; 8192];
                while let Ok(read) = reader.read(&mut buffer) {
                    if read == 0 {
                        break;
                    }
                    let chunk = &buffer[..read];
                    if let Ok(mut kept) = kept.lock() {
                        kept.extend_from_slice(chunk);
                        if kept.len() > KEPT_OUTPUT_LIMIT {
                            let cut = kept.len() - KEPT_OUTPUT_LIMIT;
                            kept.drain(..cut);
                        }
                    }
                    let data = base64::engine::general_purpose::STANDARD.encode(chunk);
                    let _ = app.emit(OUTPUT_EVENT, OutputPayload { id: &id, data });
                }
            })
            .map_err(|error| error.to_string())?
    };

    let (app, state, id_for_exit) = (app.clone(), state.clone(), id.clone());
    let (session_id, command) = (session_id.to_string(), command.to_string());
    thread::Builder::new()
        .name("lume-shell-wait".into())
        .spawn(move || {
            let exit_code = child.wait().ok().map(|status| status.exit_code());
            // The terminal closes once the command is gone; a job it left running must not hold the record.
            let removed = terminals()
                .lock()
                .ok()
                .and_then(|mut terminals| terminals.remove(&id_for_exit));
            drop(removed);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while !reading.is_finished() && std::time::Instant::now() < deadline {
                thread::sleep(std::time::Duration::from_millis(20));
            }
            let output = kept
                .lock()
                .map(|kept| String::from_utf8_lossy(&kept).into_owned())
                .unwrap_or_default();
            let _ = state.record_shell_command(
                &session_id,
                &command,
                &recorded_output(&output),
                exit_code,
            );
            crate::protocol::emit_session_changed(&app, &session_id, None);
            let _ = app.emit(
                EXIT_EVENT,
                ExitPayload { id: &id_for_exit, session_id: &session_id, exit_code },
            );
        })
        .map_err(|error| error.to_string())?;
    Ok(id)
}

/// What you type in the terminal.
pub fn write(id: &str, data: &str) -> Result<(), String> {
    let terminal = terminal(id)?;
    let mut writer = terminal.writer.lock().map_err(|_| "Terminal indisponível")?;
    writer
        .write_all(data.as_bytes())
        .and_then(|()| writer.flush())
        .map_err(|error| error.to_string())
}

pub fn resize(id: &str, cols: u16, rows: u16) -> Result<(), String> {
    let terminal = terminal(id)?;
    let master = terminal.master.lock().map_err(|_| "Terminal indisponível")?;
    master
        .resize(PtySize { rows: rows.max(4), cols: cols.max(20), pixel_width: 0, pixel_height: 0 })
        .map_err(|error| error.to_string())
}

pub fn stop(id: &str) -> Result<(), String> {
    let terminal = terminal(id)?;
    let mut killer = terminal.killer.lock().map_err(|_| "Terminal indisponível")?;
    killer.kill().map_err(|error| error.to_string())
}

/// Ends every command still running, when Lume quits.
pub fn stop_all() {
    let running = terminals()
        .lock()
        .map(|mut terminals| terminals.drain().map(|(_, terminal)| terminal).collect::<Vec<_>>())
        .unwrap_or_default();
    for terminal in running {
        if let Ok(mut killer) = terminal.killer.lock() {
            let _ = killer.kill();
        }
    }
}

#[cfg(not(windows))]
fn shell_command(command: &str) -> CommandBuilder {
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|shell| std::path::Path::new(shell).is_file())
        .unwrap_or_else(|| "/bin/sh".into());
    let mut builder = CommandBuilder::new(shell);
    // A login shell reads the profile, so PATH and tools match the person's own terminal.
    builder.args(["-lc", command]);
    builder
}

#[cfg(windows)]
fn shell_command(command: &str) -> CommandBuilder {
    let mut builder = CommandBuilder::new("powershell.exe");
    builder.args(["-NoLogo", "-NoProfile", "-Command", command]);
    builder
}

/// The output as text for the chat: escape sequences and carriage-return redraws removed, the end kept.
fn recorded_output(raw: &str) -> String {
    let text = strip_terminal_codes(raw);
    let lines = text
        .split('\n')
        .map(|line| line.rsplit('\r').find(|part| !part.is_empty()).unwrap_or("").trim_end())
        .collect::<Vec<_>>()
        .join("\n");
    let trimmed = lines.trim_matches('\n');
    if trimmed.len() <= RECORDED_OUTPUT_LIMIT {
        return trimmed.to_string();
    }
    let mut start = trimmed.len() - RECORDED_OUTPUT_LIMIT;
    while !trimmed.is_char_boundary(start) {
        start += 1;
    }
    format!("…\n{}", &trimmed[start..])
}

fn strip_terminal_codes(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                // CSI: parameters, then one final byte in @..~
                Some('[') => {
                    for next in chars.by_ref() {
                        if ('@'..='~').contains(&next) {
                            break;
                        }
                    }
                }
                // OSC: up to BEL or ESC \
                Some(']') => {
                    while let Some(next) = chars.next() {
                        if next == '\u{7}' {
                            break;
                        }
                        if next == '\u{1b}' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\u{7}' | '\u{8}' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_output_drops_colors_and_redraws() {
        let raw = "\u{1b}[32m✓ Logged in\u{1b}[0m as you\r\n\u{1b}]0;title\u{7}50%\r100%\r\ndone";
        assert_eq!(recorded_output(raw), "✓ Logged in as you\n100%\ndone");
    }

    #[test]
    fn recorded_output_keeps_the_end_of_long_output() {
        let raw = "x\n".repeat(RECORDED_OUTPUT_LIMIT);
        let recorded = recorded_output(&raw);
        assert!(recorded.starts_with("…\n"));
        assert!(recorded.len() <= RECORDED_OUTPUT_LIMIT + 4);
    }

    #[cfg(unix)]
    #[test]
    fn a_command_runs_in_a_real_terminal_and_reads_what_is_typed() {
        let pair = native_pty_system()
            .openpty(PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 })
            .unwrap();
        let mut builder = CommandBuilder::new("/bin/sh");
        builder.args(["-c", "[ -t 0 ] && echo tty; read answer; echo got:$answer"]);
        let mut child = pair.slave.spawn_command(builder).unwrap();
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        // macOS never ends a read on the master once the command exits, so the output is read
        // alongside, as the app does, and not up to an end of file.
        let (chunks, received) = std::sync::mpsc::channel::<Vec<u8>>();
        thread::spawn(move || {
            let mut buffer = [0u8; 1024];
            while let Ok(read) = reader.read(&mut buffer) {
                if read == 0 || chunks.send(buffer[..read].to_vec()).is_err() {
                    break;
                }
            }
        });
        let mut writer = pair.master.take_writer().unwrap();
        writer.write_all(b"yes\r").unwrap();
        writer.flush().unwrap();
        let status = child.wait().unwrap();
        let mut raw = Vec::new();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !String::from_utf8_lossy(&raw).contains("got:yes") {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match received.recv_timeout(left) {
                Ok(chunk) => raw.extend(chunk),
                Err(_) => break,
            }
        }
        assert!(status.success());
        let output = recorded_output(&String::from_utf8_lossy(&raw));
        assert!(output.contains("tty"), "{output}");
        assert!(output.contains("got:yes"), "{output}");
    }
}
