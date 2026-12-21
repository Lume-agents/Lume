# Development

Everything needed to run, build and release Lume from source.

## Run in development

Requirements: Node.js 22+, stable Rust, and the Tauri system dependencies.

On Pop!_OS or Ubuntu:

```bash
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libgtk-layer-shell0 build-essential curl wget file libssl-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev pkg-config
```

Then run:

```bash
npm install
npm run check
npm run tauri dev
```

Lume opens on the primary monitor and adds an icon to the system tray. Use **Settings** to connect installed agents, configure VS Code, install the browser Companion, and customize shortcuts.

The marketing website is maintained separately in the private `Lume-agents/lume-website` repository. This public repository contains the desktop app, mobile clients, Node, and shared agent integrations.

## Linux display support

On compatible Wayland compositors, Lume uses Layer Shell for monitor-aware placement. The `.deb` package installs `libgtk-layer-shell0`; AppImage users should install that package separately when native Layer Shell behavior is desired.

Fedora Workstation with GNOME Wayland automatically uses the XWayland fallback because GNOME does not expose Layer Shell. This keeps dragging and saved overlay positions functional. Set `LUME_FORCE_NATIVE_WAYLAND=1` to test the native backend explicitly.

Global shortcuts are registered directly on Windows and integrated with the desktop shortcut systems used by COSMIC and GNOME.

## Build installers

```bash
npm run tauri build
```

Linux bundles are written to `src-tauri/target/release/bundle`. The **Installers** GitHub Actions workflow builds `.deb`, `.rpm`, AppImage, and Windows NSIS packages, creates the GitHub Release, signs updater artifacts, and publishes the `latest.json` manifest.

Before publishing a release, configure `TAURI_SIGNING_PRIVATE_KEY` in **Settings → Secrets and variables → Actions**. The public key belongs in the application configuration; the private key must never be committed. Update the version in `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, and `src-tauri/tauri.conf.json`, add curated patch notes in `docs/releases/vX.Y.Z.md`, then push a `v*` tag. The **Installers** workflow applies `docs/releases/vX.Y.Z.md` automatically before publishing the GitHub Release.

Whenever companion repositories (such as [`Lume-agents/lume-relay`](https://github.com/Lume-agents/lume-relay)) receive changes since the previous Lume release, include those changes in `docs/releases/vX.Y.Z.md` as well so users see the full picture of what shipped across the Lume ecosystem.

Android releases also require `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, and `ANDROID_KEY_PASSWORD` as GitHub Actions secrets. Keep a secure backup of that keystore: Android only accepts automatic updates signed by the same certificate as the installed application.

## External detectors

Use **Settings → External detectors** to install a JSON manifest for another CLI. See [`external-plugin.example.json`](external-plugin.example.json) for the format.

Manifests only declare process names and matching tokens. They do not load libraries or execute commands inside Lume. Detector changes take effect on the next scan without restarting the application.

## Startup

The Orb's window is 78×44 and transparent, so `src/app.html` paints the same capsule (a sleeping Lume with a loading badge) before any script runs. The Orb removes it once it is positioned and wakes the mascot once (`src/lib/launchSplash.ts`). Only the desktop Orb window shows it; the last theme is remembered in `localStorage` (`lume:launch-theme`).

On the Rust side `setup` must stay short, because the webview does not load until it returns. Work that nothing in the first frame depends on (agent hook refresh, legacy cleanup, the search for a Codex App Server left behind by a crash) runs in background threads; the Codex server waits for that search before it starts.

To see where the time goes, run with `LUME_STARTUP_TRACE=1`: one line per phase of `setup` is printed to stderr.

