# Lume Mobile

Lume Mobile uses the same application in three forms:

- an installable browser PWA published as static files on GitHub Pages, which is also the app for iPhone and iPad;
- an Android Capacitor shell;
- an iOS Capacitor shell, not distributed.

The phone reaches the computer over the local network or, with **Access outside local network (Relay)** on, through the
Lume Relay. The Relay only passes along messages that the phone and the computer encrypt for each other.

## Pairing

1. In desktop Lume, open **Settings → Mobile access**.
2. Enable the local network gateway.
3. Scan the one-time QR code.
4. Allow local-network access when the browser requests it.
5. Continue in the PWA, or install/open `Lume-Mobile.apk` from the same page.
6. Grant optional Prompt, Approvals, or Stop agents scopes from the desktop.

The QR secret is kept in the URL fragment, so it is never sent to the static PWA host. Pairing and API payloads use AES-256-GCM over the local connection; raw access tokens are returned once to the phone and only their SHA-256 hashes are stored on the computer. Pairing codes expire after five minutes and are single-use.

## iPhone and iPad

The web app runs from the Home Screen, with no App Store and no Apple Developer account. It needs the Relay: Safari does
not let a secure page talk to an `http://` address on the Wi-Fi.

1. On the computer, open **Settings → Mobile access** and turn on **Access outside local network (Relay)**.
2. On the iPhone, open <https://lume-agents.github.io/Lume/> in Safari, tap **Share** and choose **Add to Home Screen**.
3. Open Lume from its new icon, tap **Scan QR code** and point at the code on the computer.

Pair in the Home Screen app, not in Safari: each keeps its own storage, so a pairing does not go from one to the other.
Notifications only arrive while the app is open.

## Sync native projects

```bash
npm run mobile:sync
```

## Android

Open the generated project with:

```bash
npm run mobile:android
```

Build and signing require Android Studio, the Android SDK, and a release keystore. The local HTTP connection is only the transport carrier: pairing, tokens, commands, and responses remain authenticated and encrypted by the Lume protocol, so no user-installed certificate is required.

The app checks the signed `mobile-latest.json` manifest every six hours. Downloads are accepted only from the official Lume GitHub release path, verified with SHA-256, checked for the same package and signing certificate, and then handed to the Android system installer for confirmation.

## iOS shell

Open the generated project on macOS with:

```bash
npm run mobile:ios
```

Building and signing require macOS, Xcode, and an Apple Developer identity. The project includes the local-network privacy description required to reach the desktop gateway.
