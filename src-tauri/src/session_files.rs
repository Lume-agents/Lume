//! Opening a file an agent mentioned, without letting the agent's text run anything.
//!
//! The frontend cannot be trusted with `opener:allow-open-path`: the path comes from the agent's
//! own words, and opening a `.command`, `.app` or `.bat` from there would execute code. The path is
//! checked here instead: it must resolve, symlinks included, to a regular file that the system
//! would not run when opened and that is not a key or credentials file. Agents cite files outside
//! their folder too (a screenshot in `/tmp`, a file elsewhere in the repository), so the folder only
//! decides where relative paths start.

use std::path::{Path, PathBuf};

/// Extensions that run code, install something or open a bundle when the system "opens" them.
const NEVER_OPEN: &[&str] = &[
    "app", "command", "tool", "terminal", "workflow", "action", "scpt", "scptd", "applescript", "sh", "bash", "zsh", "fish", "csh", "ksh",
    "exe", "com", "bat", "cmd", "msi", "msix", "msc", "scr", "pif", "cpl", "dll", "ps1", "psm1", "psd1", "vbs", "vbe", "wsf", "wsh", "hta", "reg", "inf",
    "lnk", "url", "desktop", "jar", "appimage", "run", "bin", "pkg", "dmg", "deb", "rpm", "application", "gadget", "settingcontent-ms",
    "appref-ms", "library-ms", "search-ms", "searchconnector-ms", "chm", "scf", "ws", "wsc", "xbap", "xll", "fileloc", "webloc", "inetloc",
    "prefpane", "kext", "mobileconfig", "plugin", "osax", "service", "flatpakref", "snap",
];

/// Scripts that only run on Windows, where a double click hands them to the script host.
#[cfg(windows)]
const NEVER_OPEN_ON_WINDOWS: &[&str] = &["js", "jse", "py", "pyw", "pl", "rb"];
#[cfg(not(windows))]
const NEVER_OPEN_ON_WINDOWS: &[&str] = &[];

/// `file.ts:12:3` is how agents cite a line; the position is not part of the path.
fn without_position(path: &str) -> &str {
    let mut end = path.len();
    for _ in 0..2 {
        match path[..end].rsplit_once(':') {
            Some((head, tail)) if !tail.is_empty() && tail.bytes().all(|byte| byte.is_ascii_digit()) && !head.is_empty() => end = head.len(),
            _ => break,
        }
    }
    &path[..end]
}

/// The `:line[:column]` an agent wrote after a path, as VS Code's `--goto` takes it (`:12` or `:12:4`).
pub fn position(path: &str) -> Option<String> {
    let path = path.trim();
    let rest = &path[without_position(path).len()..];
    rest.strip_prefix(':').filter(|rest| !rest.is_empty()).map(str::to_string)
}

/// Pictures, videos and sound: shown by the system's viewer or player, not an editor.
pub fn is_media(path: &Path) -> bool {
    const MEDIA: [&str; 22] = [
        "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "heic", "avif", "ico", "mp4",
        "mov", "webm", "mkv", "avi", "m4v", "mp3", "wav", "ogg", "m4a", "flac",
    ];
    path.extension()
        .map(|extension| extension.to_string_lossy().to_lowercase())
        .is_some_and(|extension| MEDIA.contains(&extension.as_str()))
}

fn is_executable_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).map(|metadata| metadata.permissions().mode() & 0o111 != 0).unwrap_or(true)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// Keys and credentials: never handed to another program from an agent's text, wherever they are.
fn is_secret_file(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('\\', "/").to_lowercase();
    if text.split('/').any(|part| matches!(part, ".ssh" | ".gnupg" | ".aws" | ".kube" | ".docker")) {
        return true;
    }
    let name = path.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default();
    name == ".env"
        || name.starts_with(".env.")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || name.starts_with("id_ecdsa")
        || matches!(name.as_str(), ".netrc" | ".npmrc" | ".pypirc" | ".git-credentials" | "credentials" | "credentials.json")
        || matches!(extension.as_str(), "pem" | "key" | "p12" | "pfx" | "keychain" | "kdbx")
}

/// A relative path an agent wrote from the repository root while the session runs in a subfolder
/// (`src/lib/App.svelte` cited from `repo/src-tauri`): look for it from each parent up to the
/// repository root.
fn from_parent_folders(root: &Path, relative: &Path) -> Option<PathBuf> {
    for folder in root.ancestors().skip(1) {
        let candidate = folder.join(relative);
        if candidate.exists() {
            return Some(candidate);
        }
        if folder.join(".git").exists() {
            break;
        }
    }
    None
}

/// The file to open, or the reason it must not be opened.
pub fn openable_file(working_directory: &str, requested: &str) -> Result<PathBuf, String> {
    if working_directory.trim().is_empty() {
        return Err("This session has no project folder, so its files cannot be opened from here".into());
    }
    let root = std::fs::canonicalize(working_directory).map_err(|_| "The session's project folder no longer exists".to_string())?;
    let requested = without_position(requested.trim().trim_start_matches("file://"));
    if requested.is_empty() {
        return Err("No file was given".into());
    }
    let candidate = Path::new(requested);
    let candidate = if candidate.is_absolute() { candidate.to_path_buf() } else { root.join(candidate) };
    // The chat joins relative paths to the session folder before asking, so a repository-relative
    // path arrives as `<folder>/<path>`; the part after the folder is what the agent wrote.
    let candidate = if candidate.exists() {
        candidate
    } else {
        candidate
            .strip_prefix(&root)
            .ok()
            .or_else(|| candidate.strip_prefix(working_directory).ok())
            .and_then(|relative| from_parent_folders(&root, relative))
            .unwrap_or(candidate)
    };
    let resolved = std::fs::canonicalize(&candidate).map_err(|_| "That file does not exist".to_string())?;
    if is_secret_file(&resolved) || is_secret_file(&candidate) {
        return Err("Lume does not open keys or credentials from an agent's text".into());
    }
    if !resolved.is_file() {
        return Err("Only files can be opened".into());
    }
    let extension = resolved.extension().map(|extension| extension.to_string_lossy().to_lowercase()).unwrap_or_default();
    if NEVER_OPEN.contains(&extension.as_str()) || NEVER_OPEN_ON_WINDOWS.contains(&extension.as_str()) {
        return Err(format!("Lume does not open .{extension} files from an agent's text because opening them could run code"));
    }
    if is_executable_file(&resolved) {
        return Err("Lume does not open executable files from an agent's text".into());
    }
    Ok(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("lume-session-files-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(root.join("project/src")).unwrap();
            fs::create_dir_all(root.join("outside")).unwrap();
            Self(root)
        }
        fn project(&self) -> String {
            self.0.join("project").to_string_lossy().into_owned()
        }
        fn write(&self, relative: &str, contents: &str) -> PathBuf {
            let path = self.0.join(relative);
            fs::write(&path, contents).unwrap();
            path
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn opens_project_files_by_absolute_or_relative_path_and_ignores_the_cited_position() {
        let fixture = Fixture::new("open");
        let file = fixture.write("project/src/main.rs", "fn main() {}");
        let expected = fs::canonicalize(&file).unwrap();
        assert_eq!(openable_file(&fixture.project(), "src/main.rs").unwrap(), expected);
        assert_eq!(openable_file(&fixture.project(), "./src/main.rs:12:3").unwrap(), expected);
        assert_eq!(openable_file(&fixture.project(), file.to_str().unwrap()).unwrap(), expected);
        assert_eq!(openable_file(&fixture.project(), &format!("file://{}", file.display())).unwrap(), expected);
    }

    #[test]
    fn opens_files_the_agent_cites_outside_the_project_folder() {
        let fixture = Fixture::new("outside");
        let file = fixture.write("outside/shot.png", "x");
        let expected = fs::canonicalize(&file).unwrap();
        assert_eq!(openable_file(&fixture.project(), file.to_str().unwrap()).unwrap(), expected);
        assert_eq!(openable_file(&fixture.project(), "../outside/shot.png").unwrap(), expected);
    }

    #[test]
    fn finds_repository_relative_paths_cited_from_a_subfolder() {
        let fixture = Fixture::new("subfolder");
        fs::create_dir_all(fixture.0.join("project/.git")).unwrap();
        fs::create_dir_all(fixture.0.join("project/app/src")).unwrap();
        fs::create_dir_all(fixture.0.join("project/web/lib")).unwrap();
        let file = fixture.write("project/web/lib/App.svelte", "<p></p>");
        let expected = fs::canonicalize(&file).unwrap();
        let session = fixture.0.join("project/app/src");
        let session = session.to_str().unwrap();
        assert_eq!(openable_file(session, "web/lib/App.svelte:4").unwrap(), expected);
        // The chat sends it already joined to the session folder.
        assert_eq!(openable_file(session, &format!("{session}/web/lib/App.svelte")).unwrap(), expected);
        // The search stops at the repository root.
        fixture.write("outside/above.txt", "x");
        assert!(openable_file(session, "outside/above.txt").unwrap_err().contains("does not exist"));
    }

    #[test]
    fn refuses_keys_and_credentials_anywhere_including_through_symlinks() {
        let fixture = Fixture::new("secrets");
        fs::create_dir_all(fixture.0.join("outside/.ssh")).unwrap();
        for name in ["outside/.ssh/config", "project/.env", "project/.env.local", "project/server.pem", "project/id_ed25519", "project/.npmrc"] {
            fixture.write(name, "secret");
            let error = openable_file(&fixture.project(), fixture.0.join(name).to_str().unwrap()).unwrap_err();
            assert!(error.contains("credentials"), "{name}: {error}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(fixture.0.join("project/.env"), fixture.0.join("project/settings.txt")).unwrap();
            assert!(openable_file(&fixture.project(), "settings.txt").unwrap_err().contains("credentials"), "a symlink must not hide a secret");
        }
    }

    #[test]
    fn refuses_what_the_system_would_run() {
        let fixture = Fixture::new("exec");
        for name in ["run.command", "setup.sh", "Tool.APP", "go.bat", "x.ps1", "evil.desktop", "a.lnk", "t.terminal", "w.workflow", "site.webloc", "help.chm"] {
            fixture.write(&format!("project/{name}"), "echo hi");
            let error = openable_file(&fixture.project(), name).unwrap_err();
            assert!(error.contains("could run code"), "{name}: {error}");
        }
        fixture.write("project/notes.md", "# notes");
        assert!(openable_file(&fixture.project(), "notes.md").is_ok());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = fixture.write("project/build", "#!/bin/sh");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            assert!(openable_file(&fixture.project(), "build").unwrap_err().contains("executable"));
        }
    }

    #[test]
    fn refuses_missing_files_directories_and_sessions_without_a_folder() {
        let fixture = Fixture::new("missing");
        assert!(openable_file(&fixture.project(), "nope.txt").unwrap_err().contains("does not exist"));
        assert!(openable_file(&fixture.project(), "src").unwrap_err().contains("Only files"));
        assert!(openable_file("", "a.txt").is_err());
        assert!(openable_file(&fixture.project(), "").is_err());
    }

    #[test]
    fn positions_are_stripped_only_when_they_are_numbers() {
        assert_eq!(without_position("a.ts:12:3"), "a.ts");
        assert_eq!(without_position("a.ts:12"), "a.ts");
        assert_eq!(without_position("a.ts"), "a.ts");
        assert_eq!(without_position("C:\\work\\a.ts:7"), "C:\\work\\a.ts");
        assert_eq!(without_position("C:\\work"), "C:\\work");
    }

    #[test]
    fn the_position_after_a_path_is_kept_for_the_editor() {
        assert_eq!(super::position("src/main.rs:12"), Some("12".into()));
        assert_eq!(super::position("src/main.rs:12:4"), Some("12:4".into()));
        assert_eq!(super::position("src/main.rs"), None);
        assert_eq!(super::position(r"C:\\repo\\main.rs:7"), Some("7".into()));
    }

    #[test]
    fn pictures_and_videos_are_media() {
        use std::path::Path;
        assert!(super::is_media(Path::new("/repo/shot.PNG")));
        assert!(super::is_media(Path::new("/repo/film.mp4")));
        assert!(!super::is_media(Path::new("/repo/main.rs")));
        assert!(!super::is_media(Path::new("/repo/logo.svg")));
    }
}
