//! The last lines a child process wrote to stderr, kept so that when it dies in the middle of a
//! turn the chat can say why instead of only that it stopped.

use std::io::Read;
use std::process::ChildStderr;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

pub type Tail = Arc<Mutex<String>>;

const KEEP: usize = 16 * 1024;

fn push(tail: &Mutex<String>, text: &str) {
    if let Ok(mut tail) = tail.lock() {
        tail.push_str(text);
        if tail.len() > KEEP {
            let cut = tail.len() - KEEP / 2;
            let cut = (cut..tail.len()).find(|index| tail.is_char_boundary(*index)).unwrap_or(0);
            tail.drain(..cut);
        }
    }
}

/// Drains the stream in the background (a full pipe would block the process) and keeps its end.
pub fn collect(stderr: Option<ChildStderr>) -> Tail {
    let tail: Tail = Arc::new(Mutex::new(String::new()));
    if let Some(mut stderr) = stderr {
        let writer = tail.clone();
        let _ = thread::Builder::new().name("lume-agent-stderr".into()).spawn(move || {
            let mut buffer = [0u8; 4096];
            while let Ok(read) = stderr.read(&mut buffer) {
                if read == 0 {
                    break;
                }
                push(&writer, &String::from_utf8_lossy(&buffer[..read]));
            }
        });
    }
    tail
}

/// The last `count` non-empty lines, joined, or None when the process wrote nothing. Waits a
/// moment first: the process's output may close just before its last error line is read.
pub fn last_lines(tail: &Tail, count: usize) -> Option<String> {
    thread::sleep(Duration::from_millis(150));
    let text = tail.lock().ok()?.clone();
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>();
    let start = lines.len().saturating_sub(count);
    let joined = lines[start..].join(" · ");
    (!joined.is_empty()).then(|| joined.chars().take(1024).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_last_lines_and_bounds_the_buffer() {
        let tail: Tail = Arc::new(Mutex::new(String::new()));
        assert_eq!(last_lines(&tail, 3), None);
        push(&tail, &"x".repeat(KEEP + 10));
        assert!(tail.lock().unwrap().len() <= KEEP);
        push(&tail, "\nfirst\n\nsecond\nError: out of memory\n");
        assert_eq!(last_lines(&tail, 2).as_deref(), Some("second · Error: out of memory"));
    }

    #[cfg(not(windows))]
    #[test]
    fn collects_what_a_process_writes_to_stderr() {
        let mut child = std::process::Command::new("sh")
            .arg("-c")
            .arg("echo boom >&2")
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let tail = collect(child.stderr.take());
        child.wait().unwrap();
        assert_eq!(last_lines(&tail, 1).as_deref(), Some("boom"));
    }
}
