# Lume Node development guide

The Phase 1 Node is an opt-in headless process embedded in the Lume executable. It exposes its signed public identity, high-entropy pairing and authenticated read-only health/inventory over pinned TLS. Inventory includes detected built-in agent processes and installed/loaded Ollama models. It also connects outbound to a Lume Relay, so a paired device can read the same information, the agent sessions and, when the owner allows it, a conversation from another network. Agent control, inference prompts, files and direct P2P remain under development.

```bash
lume node enable
# Select the actual private interface on PC1 before LAN pairing:
lume node listen 192.168.1.20
lume node run
lume node status
lume node inventory
lume node pair
lume node clients
lume node revoke DEVICE_ID
lume node discover
lume node connect 'lume://pair-node?...'
lume node remotes
lume node remote-health NODE_ID
lume node remote-inventory NODE_ID
lume node forget NODE_ID
lume node disable
```

`enable` persists consent but does not silently start a process. `run` starts the headless loop without loading Tauri or a WebView. `disable` is observed by a running Node within a few seconds and stops it. `status` prints the stable Node ID, Ed25519 identity fingerprint, signed identity attestation, lifecycle, protocol range, read-only capabilities and a machine snapshot as JSON.

The listener defaults to `127.0.0.1`, including existing configurations without `listenAddress`. `listen ADDRESS` selects one loopback/private interface and requires restarting a running Node. Wildcard and public addresses are rejected; an address not assigned to this computer fails to bind. Private LAN, IPv6 ULA and explicitly selected CGNAT/private-network interfaces are supported. Loopback does not advertise mDNS. Lume does not create firewall or router rules; selecting a private address does not override the network's existing forwarding policy.

For development and tests, `--state-dir PATH` isolates state and `run --once` validates startup without leaving a process running.

State is stored under `%LOCALAPPDATA%/Lume/node` on Windows or `$XDG_STATE_HOME/lume/node` / `~/.local/state/lume/node` on Linux. The directory and files are restricted to the current user on Unix. Logs rotate at 1 MiB, heartbeat writes happen at most every 30 seconds, and only one live process may hold the Node lock.

The Node creates a persistent Ed25519 identity and fails closed if its private or public identity becomes inconsistent. The private key is created owner-only on Unix and never appears in health output or logs. A separate persistent TLS certificate is bound to that identity by a signed attestation, so a client can verify both the QR fingerprint and the certificate it actually reached.

`pair` creates one five-minute QR payload backed by a 256-bit secret. Only its domain-separated SHA-256 hash is persisted. A client must prove possession of its own Ed25519 key, request explicit scopes and complete the offer before it expires or reaches five failed attempts. Pairing grants the device scopes (`observe`, `read_conversations`, `prompt`, `approve`, `interrupt`), while sensitive actions remain gated by the Node owner's local switches (off by default). Offers are single-use; `clients` lists paired public identities and `revoke` removes one immediately.

While `run` is active, the Node listens with TLS on the selected address and port `43132` and advertises `_lume-node._tcp.local.` on a selected non-loopback interface when mDNS is available. Discovery records are hints, not trusted identity: clients must verify the Ed25519 fingerprint and signed TLS-certificate binding. `/v1/identity` is the only public metadata endpoint; `/v1/pair` requires the active offer. `/v1/health` and `/v1/inventory` require a paired key, `observe` scope, a fresh timestamp and a unique nonce signed for that Node, method and path. The current transport is HTTPS JSON (`lan_tls_http`), not a streaming WebSocket.

Connections are limited to eight globally and two per source IP, with a ten-second I/O deadline and at most two seconds of inactivity. Paired devices can make eight health/inventory requests per ten seconds. Both snapshots are cached for five seconds; authentication and Node-side revocation are checked before every cached response. Client `lastSeenAt` writes are debounced to thirty seconds unless the address changes. These implementation bounds still need hostile-client and native-platform validation before remote prompts ship.

The inventory reuses process detection without acquiring session ownership or publishing command lines, working directories, native thread IDs or conversation history. Each observed process has a Node-scoped ID derived from its PID and start time; it is metadata, not a controllable session. Full session monitoring and managed prompt capabilities are not advertised yet. Lists are bounded to 128 agents and 128 models and report truncation.

Ollama probes use only `127.0.0.1:11434` on PC1, with a combined two-second deadline and bounded response sizes. They query [installed models](https://docs.ollama.com/api/tags) and [loaded models](https://docs.ollama.com/api/ps); they never load a model or run inference. If the loaded-model query fails, `loaded` is unknown rather than incorrectly false. In `node.json`, `ollamaInventoryEnabled` can disable probing and `ollamaPort` can select another loopback port. There is no arbitrary URL, proxy, redirect or public inference exposure.

On PC2, `discover` lists compatible LAN Nodes and `connect` consumes the QR payload emitted by `pair`. The client pins the advertised TLS certificate, verifies the signed Node identity and certificate binding against the QR fingerprint, and only then sends the pairing secret. No bearer token or private key is transferred. The client stores its own Ed25519 key and the remote public identity locally; `remote-health` and `remote-inventory` authenticate every request with a fresh signed nonce. If the Node address changes, the client may update it only from an mDNS record matching both the paired identity and pinned certificate. Phase 1 grants read-only `observe` access only.

Orb and Workspace share **Settings → Remote computers** for discovery, pairing and manual health/inventory checks. A snapshot displays its query time; a failed check clears previously reachable state. **Forget** removes the local record. To remove authorization, use `clients` and `revoke DEVICE_ID` on PC1; client-side revocation is still pending. Update both Node and client for this development slice; older health-only Nodes do not expose `/v1/inventory`.

## Access through the Lume Relay

For access from another network, a Node can connect **outbound** to a [Lume Relay](https://github.com/Lume-agents/lume-relay) (production-hardened v1 at `relay.lumeagents.dev` or self-hosted),
which only forwards end-to-end encrypted frames:

```bash
lume node relay https://relay.example.com   # or `off`; the address is saved in the Node config
lume node run                                # connects to the Relay and reconnects with backoff
lume node pair                               # also prints `relayPairingUri` (lume://pair-relay?...)
# on the other device:
lume node relay-pair 'lume://pair-relay?...'
lume node relay-remotes
lume node relay-health NODE_ID
lume node relay-inventory NODE_ID
lume node relay-sessions NODE_ID            # the agent sessions of the other computer (read-only)
lume node sessions                           # the same list for this computer
```

The pairing secret travels only in the URI/QR code. The Relay learns a one-way derivative of it, and the pairing request
is encrypted with a key derived separately, so the Relay can neither read nor forge it. After pairing, every message runs
inside an Ed25519-authenticated X25519 session (ChaCha20-Poly1305, per-direction keys, increasing counters). With the `observe`
scope, a paired device can run the read-only `health`, `inventory` and `sessions` commands; conversations, prompts, permission
approvals and interrupts require their respective scopes and the Node owner's switches (described below). `sessions` lists the agent sessions
of the Lume app on the Node (agent, project folder name, status, whether it waits for a permission or an answer). It asks the
running app (through the bridge described under *Sending a prompt*), because the app's database only keeps a scrubbed copy
of a session: no status, no pending permission, no transcript. With the app closed the Node falls back to that copy,
read-only, and marks the answer `live: false`. It never includes the conversation, the working directory or the permission details. `lume node revoke` removes a device from the Node; the
Relay drops its access the next time the Node connects.

### Pairing without a link (same network)

On the same network a device can pair without any link: **Settings → Remote computers → Scan → Pair** (or
`lume node requests` / `approve` / `deny` on the Node). The device asks the Node, both screens show the same six-digit
code, and the person at the Node approves only when the codes match. The code is derived on each side from the two
identities, a nonce and the request id, so a machine in the middle, which makes the sides see different identities,
produces different codes. The device first sends only a commitment to its nonce and reveals it once the Node gave the
request an id, so neither side, nor anyone between them, can try values until two codes match. A request grants nothing until
approved, expires in two minutes, at most three can wait at once, a Node takes at most ten in two minutes, and a refused
device cannot ask again for two minutes. Both computers need a Lume with this exchange; with an older one, pair with a link. When the Node has a Relay
configured, the approval also hands the device the Relay address, so the same computer can be reached away from home.
Devices approved or revoked while the Node runs reach (or lose) the Relay within a few seconds.

### Reading a conversation

`lume node relay-session NODE_ID SESSION_ID` (or clicking a session in Settings → Remote computers) shows what was said in
one session of the other computer: the person's prompts and the agent's messages, newest 80, each up to 6,000 characters
and about 120 KB in total so it always fits a Relay frame. Commands, file diffs, tool output and attachments are never sent.
It is read-only, and it needs two things: the device holds the `read_conversations` scope (devices paired before this existed
must be paired again) and the owner turned the switch on (`lume node conversations on|off`, or the toggle in Settings →
Remote computers). It is **off by default** and turning it off takes effect on the next request.

### Sending a prompt

A prompt is sent from the conversation view in Settings → Remote computers (there is no command-line form yet). It
reaches a session of the other computer that Lume controls, and it needs four things: the device holds the `prompt` scope
(devices paired before this existed must be paired again), the owner turned the switch on (`lume node prompts on|off`, or
the toggle in Settings → Remote computers; **off by default**, effective at once), the Lume app is open there, and the
request is fresh. The Node refuses a request more than a minute away from its own clock, because the Relay replays frames it
kept for an offline Node and a prompt that waited must not start work nobody is watching. Each request carries an id: the
Node runs an id once and answers a repeat with `repeated: true`, so retrying after a lost answer is safe. Text only, up to
32,000 characters. Inside the computer the Node hands the prompt to the app through a loopback port, authenticated with an
HMAC over the request, using a secret the app writes to `node-bridge.json` in the Node's folder (readable only by the user).

### Stopping an agent

While a session of the other computer is running, the conversation view has a *Stop* button that ends the current turn
(the session stays open). Stopping goes with sending prompts: it needs the `interrupt` scope and the prompts switch, and
carries a request id and a time like the other requests.

### Answering a permission request

When a session of the other computer waits for a permission, the conversation view shows what the agent asks for (the
summary and the risk) with *Allow once* and *Deny*. Allowing a whole session stays on the computer itself. It needs the
`approve` scope (devices paired before this existed must be paired again) and the owner's own switch (`lume node approvals
on|off`, or the toggle in Settings → Remote computers), **off by default** and separate from the prompts switch. Reading
what is asked needs the same scope and switch, because the session list never includes it. Answers carry a request id
and a time, like prompts: a repeat does not act twice, and an answer more than a minute old is refused.

### In the app

Settings → Remote computers accepts both `lume://pair-node?…` (same network) and `lume://pair-relay?…` (through the Relay) links.
A computer paired through the Relay shows its agent sessions (status dot, agent, project, "needs permission" / "needs an answer") and
refreshes them every few seconds while the window is visible. The card offers *Forget*, and an open conversation has a box to send a prompt and, when the agent waits for a permission, a card to answer it, each when its owner allows it. Each refresh
reuses its encrypted session and asks `health` and `sessions` together.

### Authenticator for reconnection

On the Node, use **Settings → Remote computers → Reconnection authenticator** and scan the QR code with a TOTP app.
Confirm the code on the Node. After pairing, the remote Lume asks for a fresh code to open an authenticated connection;
the same code cannot be reused, so wait for the next code if it was just used to finish setup. An authenticated connection
allows normal actions without another code, subject to each device's scopes and the Node owner's switches. When the connection
is lost or the client restarts, a fresh code is required; a task already running on the Node is not stopped.

The secret stays in the Node's system credential store (libsecret on Linux, DPAPI for the current Windows user, or Keychain
on macOS); if it is unavailable, setup fails instead of storing the secret in plaintext. The Node and client clocks must be
reasonably synchronized. If the authenticator is lost, the Node owner can disable it locally and configure a new one. Keep the
QR code private: anyone who copies it can generate the same codes. TOTP is an additional factor, not phishing-resistant and
not a replacement for the paired-device identity or an independent security review.

Update both ends and restart any already-running Node before enabling this option. Older clients, including the current separate
`lume node remote-health`, `relay-health`, `relay-inventory` and session-query CLI commands, cannot authenticate while the
option is enabled; use the Lume app for those actions. Do not run or downgrade to an older Node binary after enabling OTP:
older Nodes cannot enforce this policy. The updated app warns if it detects an older running Node, but cannot make an old binary
enforce the policy.
LAN and Relay reconnection (including TOTP single-use enforcement, drop/recovery, replay rejection and live revocation) are validated end-to-end against both the loopback TLS listener and the hardened `relay.lumeagents.dev` deployment.

## Friendlier terminal

Run `lume node` with no command in a terminal to open an interactive menu (arrow keys): status, turn the Node on, connect to a
Relay, start the Node, pair devices and check paired computers. Commands also print a readable summary instead of JSON when the output
is a terminal; pipe the output or add `--json` for the raw JSON. `lume node pair --qr` also prints the pairing QR code. The
language follows `LUME_LANG`, `LC_ALL` or `LANG` (and the Windows UI language).

## Windows installer

The installer is branded (header and sidebar drawn by `scripts/installer-art.mjs`), offers English and Portuguese, and installs a
`lume` launcher into `%LOCALAPPDATA%\Microsoft\WindowsApps`, which Windows already keeps on the PATH, so `lume node …` works from any
terminal. The launcher is removed on uninstall.
