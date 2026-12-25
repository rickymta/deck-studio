# DeckStudio protocol v2

WebSocket at `GET /ws` (default port `8787`, override with `DECKSTUDIO_PORT`). Every message is a
JSON object with a `type` field; field names are camelCase. `PROTOCOL_VERSION = 2`. A client that
sends `hello` with `protocol: 1` (the phase-1 hello has no `nonceC`) receives
`error unsupportedProtocol` and is disconnected; the protocol version is checked before `nonceC`.
In the encrypted phase the phone ignores a validly decrypted frame with an unknown `type`; during
the handshake any unexpected message is a protocol violation and the connection is closed.

The files in [`fixtures/`](fixtures/) are the shared contract: both the Rust agent and the
Android app test against them (`client.*` = phone → agent, `server.*` = agent → phone).
[`fixtures/crypto.vectors.json`](fixtures/crypto.vectors.json) holds the shared crypto test
vectors (fixed inputs, derived keys, proof, mac and encrypted frames); both implementations must
reproduce every value byte for byte.

## Encoding of byte strings

Every byte string in JSON (secret, nonce, proof, mac, token, agentId) is **base64url without
padding** (RFC 4648 §5).

Sizes:

- pairing secret: 32 random bytes (OS RNG);
- `nonce` of `pair`, `nonceC`, `nonceS`: 16 bytes each;
- token: 32 bytes;
- `agentId`: 16 random bytes, generated once and stored in `devices.json`.

## Messages

| Direction | `type` | Fields | Purpose |
|---|---|---|---|
| phone → agent | `pair` | `deviceId`, `deviceName`, `nonce`, `proof` | First pairing: prove knowledge of the QR secret |
| phone → agent | `hello` | `protocol`, `deviceId`, `appVersion`, `screen {width,height}`, `nonceC` | Start (or continue after `paired`) an authenticated session |
| phone → agent | `auth` | `mac` | Answer to `challenge` |
| phone → agent | `press` | `buttonId`, `pageId?` | Finger down on a button |
| phone → agent | `release` | `buttonId`, `pageId?` | Finger up on the same button that was pressed |
| phone → agent | `cancel` | `buttonId`, `pageId?` | The finger on that button turned out to be a swipe: drop that press (encrypted phase only) |
| phone → agent | `deckPage` | `pageId?` | The visible slide has a button grid that starts on this page of the deck (its `page` option); absent or unknown means the home page. Answered with a `layout` with the same `root`; everything held is released first. Sent only when the page differs from the last one asked for: a session starts on the home page (encrypted phase only) |
| phone → agent | `subscribe` | `stats` (bool), `procs` (bool, absent means `false`) | Start/stop `stats` and `procs` pushes for this session; every `subscribe` sets both (encrypted phase only) |
| phone → agent | `mediaCmd` | `cmd` = `"playPause"` \| `"next"` \| `"prev"` | Press that media key on the computer, whether or not something is playing. No answer on success; a computer without media keys (macOS) → `error badMessage`, connection stays (encrypted phase only) |
| phone → agent | `todoSet` | `id`, `done` | Mark a to-do done/undone (encrypted phase only) |
| phone → agent | `battery` | `pct` (0–100), `charging` | After `welcome`; whenever `pct` or `charging` changes; `pct > 100` → `error badMessage`, connection stays (encrypted phase only) |
| phone → agent | `ping` | `t` | Latency probe |
| agent → phone | `paired` | `agentId` | `pair` accepted; the phone now derives the token |
| agent → phone | `challenge` | `nonceS` | Reply to `hello` |
| agent → phone | `welcome` | `agentName`, `agentVersion`, `agentId` | `auth` accepted; first encrypted frame |
| agent → phone | `layout` | `root?`, `pageId`, `rows`, `cols`, `buttons[]` (`id`, `slot`, `label`, `face`, `bg`, `fg`, `mode` = `"tap"` \| `"hold"` \| `"slider"`, `on`, `unavailable`, `level?`) | Grid to render. `root` is the page last asked for with `deckPage` (absent for the home page), also while a folder below it is shown: only button grids that start on that page show this layout |
| agent → phone | `state` | `buttons[]` of `{id, on, unavailable, level?, face?, bg?, label?}` | Live state of the buttons on the session's current page: only the buttons that changed, at most one `state` per 50 ms per session. A present field is set, an absent one is kept. `face`/`bg`/`label` (the "on" look) appear while `on`, and again with the base look when the button turns off |
| phone → agent | `setLevel` | `buttonId`, `pageId?`, `value` (0–100) | Slider position while dragging and on release. `101`–`255` is clamped to 100; a `value` outside `u8` → `error badMessage`; a stale `pageId` is ignored; a button that is not a slider → `badMessage`, an unknown one → `unknownButton`. The phone sends at most 20 per second plus the final value on release; the agent coalesces queued `setLevel` for the same button (encrypted phase only) |
| phone → agent | `iconGet` | `hash` | Ask for the PNG of a face `hash` (encrypted phase only; at most 4 in flight) |
| agent → phone | `icon` | `hash`, `png` (base64url) | Answer to `iconGet`; an unknown hash gets `error badMessage` and the connection stays open |
| agent → phone | `slides` | `order[]` of `details`, `deck`, `agenda` (enabled slides only, in order; a phone ignores ids it does not know, e.g. the retired `overview`) | After `layout`; whenever the user changes it. Legacy: still sent, ignored by apps that understand `panel` |
| agent → phone | `panel` | `pages[]` of `{id, name, widgets[]}` (enabled pages only, in order; widget shape below) | Right after `slides`; whenever the user saves the pages. Older phones ignore the unknown type |
| agent → phone | `stats` | a `StatsSnapshot` (fields flattened next to `type`) | Every 1 s, only to sessions with `subscribe stats=true` |
| agent → phone | `statsHistory` | `intervalMs`, `points[]` (≤ 720 `StatsPoint`) | Once, when a session switches to `subscribe stats=true` |
| agent → phone | `procs` | `byCpu[]` and `byMem[]` (≤ 10 each) of `{name, cpuPct, memMB}`, highest CPU / memory first | Every 2 s, only to sessions with `subscribe procs=true` |
| agent → phone | `media` | `app`, `title`, `artist`, `album`, `playing`, `positionMs`, `durationMs`, `at` (ms, agent clock when `positionMs` was read), `art` (hash or `null`) — or only `none: true` when nothing is playing | After `panel` if known; whenever it changes. Older phones ignore the unknown type |
| agent → phone | `weather` | `place {name,country}`, `current {tempC,code,windKmh,isDay}`, `daily[5] {date,code,maxC,minC}`, `updatedAt` (ms) | After `layout` if data exists; on every successful refresh |
| agent → phone | `weatherClear` | — | The weather place was cleared or changed; forget the cached weather (a new `weather` follows if there is one). Older phones ignore the unknown type |
| agent → phone | `agenda` | `todos[]` (each `id`, `title`, `note`, `due`, optional `dueTime` `"HH:MM"` — only with `due`, `done`, `order`) | After `layout`; whenever the list changes |
| agent → phone | `alerts` | `todoReminders`, `leadMinutes`, `dayTime` (`"HH:MM"`), `batteryAlerts`, `batteryFirst`, `batterySecond` | After `agenda`; whenever the settings change. Older phones ignore the unknown type |
| agent → phone | `speaker` | `sampleRate`, `channels`, `frameMs` | `/audio` only, after `welcome`: the format of the sound frames that follow |
| agent → phone | `speakerStart` | — | `/ws`: the user clicked "Play on phone"; open `/audio` unless it is open. Older phones ignore the unknown type |
| agent → phone | `speakerStop` | — | `/audio` only: disconnected on the computer; do not reconnect |
| agent → phone | `plugins` | `ids[]` | `/ws`, after `welcome` and on every change: the plugins that run on the computer. Phones without it show everything |
| agent → phone | `pluginMessage` | `plugin`, `data` | `/ws`: a plugin has something for this phone; `data` is any JSON. An unknown plugin is ignored |
| agent → phone | `pong` | `t` | Reply to `ping` |
| agent → phone | `error` | `code`, `message` | Request rejected (see error table) |

Each entry of `layout.buttons` has `id`, `slot`, `label`, `bg`, `fg` (colors as `#RRGGBB`) and `mode` (`"tap"` | `"hold"` | `"slider"`).

- `face` is `{"kind":"none"}`, `{"kind":"image","hash":"<16 hex>"}` (fetch the PNG with `iconGet`; built-in icons are sent as `image` too) or `{"kind":"glyph","text":"<1–4 graphemes>"}`. A phone that doesn't know the face yet shows the glyph or the label meanwhile.
- `on` (default `false`) is the live state of a two-state button (it shows the "on" look); `unavailable` (default `false`) means the backend behind the button is offline (OBS not connected, no audio device) and the phone draws it dimmed. A dimmed non-slider button still sends `press`/`release`: the agent decides what happens. An unavailable slider never opens.
- `level` (0–100) is only present on `slider` buttons (the position of the bar).
- Images are 128×128 PNG, at most 64 KB, and only ever travel inside the encrypted channel. The cover behind `media.art` is also fetched with `iconGet`, but is a square PNG of at most 160 px that the agent keeps in memory for a short time only: an old hash may get `error badMessage`.
- `pageId` on `press`/`release`/`cancel` is optional. If it differs from the page the session is on, the agent ignores the message (no action, no error). Absent means "current page".
- On a folder page, slot 0 holds the agent-added Back button (id `__back`). `cancel` is ignored for a button that isn't pressed.

Each entry of `panel.pages[].widgets` is `{"id","type","x","y","w","h","options"}`:

- Pages are a grid of 12 columns × 6 rows. `x`, `y` (0-based, from the top left), `w` and `h` are in grid cells; widgets never overlap or leave the grid.
- Page and widget `id`s match `[a-z0-9-]{1,32}` and are unique across the panel. There are 1–16 pages with at most 24 widgets each, and at most one `deck` widget per page.
- `options` is always an object holding every option of the type:

| `type` | `options` |
|---|---|
| `clock` | `seconds`, `date`, `status`, `hour12` (bools) |
| `worldClock` | `zones[]` of `{label, tz}` (at most 4; `tz` is an IANA name) |
| `countdown` | `title`, `target` (`"YYYY-MM-DDTHH:MM"`, or empty when not set) |
| `calendar` | `weekStart` (`"mon"` \| `"sun"`) |
| `weather` | `forecast` (bool) |
| `todo` | `showDone` (bool) |
| `note` | `title`, `text` |
| `metric` | `source` (`"cpu"` \| `"gpu"` \| `"ram"` \| `"net"` \| `"cpuTemp"` \| `"gpuTemp"`), `chart` (bool) |
| `chart` | `source` (`"cpu"` \| `"gpu"` \| `"net"`) |
| `processes` | `sort` (`"cpu"` \| `"memory"`) |
| `deck` | `page` (id of the deck page the grid starts on, at most 64 characters; absent or empty: the home page) |
| `battery`, `memory`, `media` | none (`{}`) |

## Pairing QR

```
deckstudio://pair?host=<ip>&port=<port>&secret=<b64>&fp=<agentId>
```

- The secret expires **120 s** after the QR is created and is single use: a successful `pair`
  consumes it.
- A wrong `proof` does **not** consume the secret.
- Starting a new pairing destroys the previous secret.
- Re-pairing a phone replaces its earlier entry (one agent per phone).

## Cryptography

Constants (both sides must match byte for byte; `‖` is concatenation):

```
proof  = HMAC-SHA256(key = secret, msg = utf8(deviceId) ‖ pairNonce)
token  = HKDF-SHA256(ikm = secret, salt = empty, info = utf8("deckstudio/v2/token/" + deviceId), L = 32)
mac    = HMAC-SHA256(key = token, msg = nonceC ‖ nonceS)
c2sKey = HKDF-SHA256(ikm = token, salt = nonceC ‖ nonceS, info = utf8("deckstudio/v2/c2s"), L = 32)
s2cKey = HKDF-SHA256(ikm = token, salt = nonceC ‖ nonceS, info = utf8("deckstudio/v2/s2c"), L = 32)
```

Encrypted frame: AES-256-GCM, 16-byte tag, `nonce(12) = 4 bytes 0x00 ‖ counter u64 big-endian`,
`AAD = utf8("deckstudio/v2")`. The wire data is `ciphertext ‖ tag`; the nonce is not sent.
Phone → agent frames use `c2sKey`, agent → phone frames use `s2cKey`. Each direction has its own
counter, starting at 0 and incremented by 1 after every frame.

## Flow

Two phases on the wire:

- **Handshake phase**: `pair`, `paired`, `hello`, `challenge`, `auth` and handshake `error`
  messages are **plain JSON text frames**.
- **Encrypted phase**: from `welcome` onward, every message is a **binary WebSocket frame**
  holding the encrypted JSON message. `welcome` is s2c frame number 0.

First pairing (phone has just scanned the QR and knows `secret`):

```
phone                                   agent
  | -- pair {deviceId,deviceName,        |
  |         nonce,proof} --------------> |   verify proof; consume secret; store device
  | <------------------ paired {agentId} |   both sides derive token
  | -- hello {protocol:2,...,nonceC} --> |
  | <------------- challenge {nonceS} -- |
  | -- auth {mac} -------------------->  |   verify mac
  | <== welcome (binary, s2c #0) ======= |   from here on: AES-256-GCM binary frames
  | <== layout ========================= |
  | == press / release / ping =========> |
  | <==================== pong ========= |
```

Normal connection (phone already has `token`):

```
phone                                   agent
  | -- hello {protocol:2,...,nonceC} --> |
  | <------------- challenge {nonceS} -- |
  | -- auth {mac} -------------------->  |
  | <== welcome, layout, ... ==========  |   encrypted from here
```

## Rules

- `slot` is 0-based and counted row by row: `slot = row * cols + col`, and `slot < rows * cols`.
- `ping` is sent by the phone. `t` is the sender's clock in milliseconds and is returned
  unchanged in `pong`, so the phone computes round-trip time against its own clock.
- `release` goes to the button that was pressed, never to whatever is under the finger on lift.
- Dropping the connection releases every key the agent is holding for that device.
- In the encrypted phase, a text frame, a frame that fails to decrypt, or a wrong/repeated
  counter makes the agent **close the connection immediately, without sending `error`**, and
  release every held key. The phone treats the same conditions the same way: close and report.
- Revoking a device closes its live session at once (keys released); its next connection gets
  `unknownDevice`.

## Dashboard messages

All of these exist only in the encrypted phase (after `welcome`); a phone ignores unknown `type`s there.

- `StatsSnapshot`: `t` (ms), `cpu {name, loadPct, clockMHz, tempC, powerW, voltageV, coreLoadPct[]}`,
  `gpu {name, loadPct, tempC, hotspotC, powerW, vramUsedMB, vramTotalMB, clockMHz}` or `null`,
  `ram {usedMB, totalMB}`, `disks[] {name, usedGB, totalGB}` (at most 4 fixed disks), `net {downBps, upBps}`.
  Numeric sensor fields may be `null` (not readable); the phone shows "—".
- `StatsPoint`: `t`, `cpuLoadPct`, `gpuLoadPct`, `cpuTempC`, `gpuTempC`, `ramPct`, `downBps`, `upBps` (all but `t` nullable).
- History: the agent always keeps a ring of 720 points at 5 s. The 1 s `stats` tick runs only while
  at least one session has `subscribe stats=true`, and goes only to those sessions. `statsHistory` is sent once
  when a session switches to `stats=true`.
- `cancel`: sent instead of `release` when a press turns into a swipe. A `tap` button does not run its
  action; a `hold` button releases the key it holds. `cancel` for a button that is not pressed is ignored (no error).
- To-dos: `title` ≤ 200 chars and non-empty after trimming, `note` ≤ 1000 chars (may be empty),
  `due` is `"YYYY-MM-DD"` or `null`, `id` is a random string made by the agent, `order` is the sort position.
  `todoSet` with an unknown `id` → `error badMessage` (the connection stays open); on success the agent
  broadcasts `agenda` to every session.

## Errors

`error.code` is one of `pairingFailed`, `unknownDevice`, `authFailed`, `unsupportedProtocol`,
`helloRequired`, `badMessage`, `unknownButton`, `unavailable`.

| Code | When | Closes connection |
|---|---|---|
| `pairingFailed` | `pair` with wrong/expired/used secret, bad proof, malformed `nonce`/`proof`, or the agent could not store the device | yes |
| `unknownDevice` | `hello` from a device that is not paired (or was revoked) | yes |
| `authFailed` | handshake step where `auth` is expected: wrong `mac`, **or any other input** (any other message, a second `hello`, malformed JSON, a binary frame) | yes |
| `unsupportedProtocol` | `hello` with a `protocol` other than 2 | yes |
| `helloRequired` | handshake step where `pair`/`hello` (first message) or `hello` (after `paired`) is expected and anything else arrives: another message type, malformed JSON, or a binary frame | yes |
| `badMessage` | `hello` whose `nonceC` is not 16 bytes (closes); in the encrypted phase: malformed JSON or an unexpected message type inside a validly decrypted frame (keeps the session) | see text |
| `unavailable` | `/audio`: this computer cannot send its sound. `/plugin/<id>`: that plugin does not run | yes |
| `unknownButton` | `press`/`release` for a button not in the layout | no |

Handshake errors are always sent as plain text frames and followed by a close. A phone that sends
nothing within a handshake step's 5 s deadline, or closes the socket, is dropped without an
`error`. Handshake input is never ignored: it either advances the state machine or ends it.

In the encrypted phase `badMessage` and `unknownButton` are sent as encrypted frames.

## Connection lifetime

- **Handshake timeout:** every wait for a phone message during the handshake (the first message,
  `hello` after `paired`, `auth` after `challenge`) is limited to **5 s**; on expiry the agent
  closes the connection.
- **Idle timeout:** in the encrypted phase the agent closes the session after **6 s** without any
  application-level message and releases every key it holds. Clients must therefore send an
  encrypted `ping` more often than that (the Android app sends one every 2 s).
- WebSocket control ping/pong frames do **not** count as activity; only application messages do.

## Network access

Incoming WebSocket messages larger than 16 KiB are refused (the connection is dropped).

The agent binds `0.0.0.0` but answers HTTP 403 to peers whose source IP is outside:
IPv4 loopback, `10/8`, `172.16/12`, `192.168/16`, link-local `169.254/16`, CGNAT `100.64/10`;
IPv6 `::1`, ULA `fc00::/7`, link-local `fe80::/10`.

## Phone app download

`GET /app` answers the Android app (`application/vnd.android.package-archive`, as an attachment), or 404 when the agent has
none. It needs no pairing: the file is public and holds no secret. The LAN rule above applies.

## Sound (`/audio`)

`GET /audio` is a second WebSocket that turns a paired phone into a speaker. It lives apart from `/ws`
(the phone keeps it in a foreground service, also with the screen off) and takes the same handshake.
An agent older than this answers 404.

1. `welcome`, then `speaker {sampleRate, channels, frameMs}` (now always 48000, 2, 10), or
   `error unavailable` and a close when this computer cannot capture its sound.
2. Sound frames: binary frames of the same cipher whose **plaintext starts with `0x01`**, followed by
   interleaved 16-bit little-endian PCM. Every other plaintext is JSON and starts with `{`.
   Nothing is sent while the computer plays nothing.
3. The phone sends only `ping` (every 2 s); the idle timeout of `/ws` applies. Anything else →
   `error badMessage`, connection stays.
4. `speakerStop` and a close: the user disconnected this speaker on the computer; the phone must not
   reconnect by itself. A close without it (revoked, paired again, agent quit, replaced by a newer
   speaker session of the same phone) may be retried; the handshake then tells. A phone that missed
   the message and comes back within 20 s gets it right after `welcome`, without a `speaker`.

A slow phone loses old frames; it never slows others down. Speaker sessions do not count as connected.

### Listening in a browser

Off by default; while off every address below answers 404. `GET /listen` is the page. The link is
`http://<ip>:<port>/listen#k=<secret>`: 16 random bytes, base64url, behind the `#` so it is never part
of a request. The page opens `/listen/ws` and sends `{"k":"<secret>"}` within 5 s. It gets
`{"sampleRate","channels"}` as text, then binary frames of plain PCM. This path is **not encrypted**.

Close codes: `4401` wrong or replaced secret, `4429` more than 8 browsers, `4000` disconnected by the user.

### Sending one browser tab

`http://127.0.0.1:<port>/tab#k=<secret>` is a page for a browser **on the computer itself** (404 for any
other peer); the secret is new every time the agent starts. The user picks a tab there. The page opens
`/tab/ws`, sends `{"k":"<secret>"}`, waits for the first text message, then sends binary PCM in the format above. The text is
`{"listening":<bool>}`, sent again when it changes: whether anyone hears the tab.
While it does, every listener hears that tab and not the rest of the computer.

Close codes: `4401` wrong secret, `4409` another page took over, `4000` stopped by the user.

## Plugins (`/plugin/<id>`)

`GET /plugin/<id>` connects a paired phone with a plugin on the computer (`PLUGINS.md`). The handshake is
the one of `/ws` (`hello` / `challenge` / `auth`; no pairing). In the encrypted phase:

1. The agent sends `welcome`, or `welcome` and then `error unavailable` and a close when the plugin does
   not run.
2. Every decrypted frame is either a JSON message (it starts with `{`) or `0x01` and plugin data, in both
   directions. The agent passes plugin data on unread.
3. The only JSON message of the phone is `ping`, answered by `pong`; the idle limit of `/ws` applies.
4. A close without `error` may be retried, unless the plugin's own data said otherwise.

## Discovery

mDNS service type `_deckstudio._tcp.local.`, TXT records `id=<agentId>`, `v=2`.
