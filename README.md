# DeckStudio

Turn an old Android phone into a Stream Deck–style macro pad for your Windows (and later macOS)
computer. The phone is only a touch surface; a Rust/Tauri agent on the computer holds the layout and
runs the actions.

Status: phase 0–2, the swipeable dashboard slides and the button editor (wave A) implemented (Android app → agent pipeline with tap/hold, QR pairing, encrypted
session, auto-reconnect, tray agent); on-device hardware checks are still pending. See [docs/roadmap.md](docs/roadmap.md) and the
[design](docs/superpowers/specs/2026-12-20-deckstudio-design.md).

## Development

Requirements: Rust (stable), Node 22 with pnpm 9, JDK 21, Android SDK (platform 36). On Linux, the
Tauri system libraries plus `libxdo-dev` are also needed.

```sh
# Desktop agent (Tauri) with hot reload
pnpm install
pnpm tauri dev

# Android app (from android/), installs on a connected device or emulator
./gradlew installDebug
```

Checks (also run by the CI workflow): `pnpm lint`, `pnpm test`, `pnpm build`, `cargo fmt --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; on Android
`./gradlew test lint assembleDebug`.

Keep the npm `@tauri-apps/api` minor version equal to the `tauri` crate's minor version (`pnpm tauri build` fails on a
mismatch); `package.json` pins it with `~`.

Notes on the agent:

- The agent listens on port `8787` by default; set `DECKSTUDIO_PORT` to change it.
- Idle timeout is 6 s: clients must send an app-level ping regularly or the connection is dropped.
- macOS needs the Accessibility permission to simulate input. Without it the status window shows the
  error and the server does not start.
- On Windows, the first run triggers a Windows Firewall prompt: allow **Private** networks.
- The agent only accepts connections from LAN/loopback addresses (private, link-local, CGNAT, ULA).

## Pairing and security (phase 2)

- In the desktop window choose **Add device** to show a pairing QR. On the phone tap **Scan QR to pair**,
  or paste the `deckstudio://pair?…` link into **Paste pairing link** (useful on emulators without a camera).
- The pairing secret is valid for 120 s and works once; starting a new pairing cancels the previous one.
- After pairing, every message is encrypted (AES-256-GCM) and replay-protected; the phone reconnects by
  itself and finds the agent again through mDNS if its IP changes.
- Paired devices are stored in `devices.json` under the user config folder
  (`~/Library/Application Support/DeckStudio/` on macOS, `%APPDATA%\DeckStudio\` on Windows,
  `~/.config/DeckStudio/` on Linux). It holds the device tokens: keep it private. If the file is
  corrupt the agent reports an error and does not start (it never overwrites the file). Revoke a device
  from the device list in the desktop window; delete the file to forget every device.
- Tray: closing the window keeps the agent running in the system tray (tooltip shows the connection
  count; menu: Open DeckStudio, Add device…, Quit). Use **Quit** to stop it. An option starts it with the system.
- Protocol v2 is not compatible with phase 1: after upgrading, the phone app must be **paired again**
  (a real v1 hello, which has no `nonceC`, gets `unsupportedProtocol`; covered by
  `literal_phase1_hello_gets_unsupported_protocol_and_close`).

## Button editor (wave A)

The **Buttons** tab of the desktop window edits the deck the phone shows: several pages, folders (a folder page gets an
automatic Back button in slot 0), a 1–8 × 1–8 grid per page, drag-and-drop placement, and a face for every button — your own
image, up to four characters of text, or one of ~40 built-in DeckStudio icons. Actions: `hotkey` (tap or hold), `text`,
`launch`, `url` (http/https only), `media` (play/pause, next, prev, mute, volume; not supported on macOS), `sound` (press to
play, press again to stop; WAV/MP3/OGG ≤ 10 MB and ≤ 60 s) and `page` (go to a page, open a folder, back). The preset library
has Office and Stream templates; OBS templates are not in wave A. Saving pushes the new layout to every connected phone.

- Files live in the user config folder next to `devices.json`: `deck.json` (the deck; written atomically, and if it is
  corrupt the UI reports the error and the file is never overwritten), `icons/<hash>.png` (images are cropped to a square and
  scaled to 128×128 PNG) and `sounds/<hash>.<ext>`. Files no button uses are deleted on save.
- Every phone session has its own current page (it starts at the home page and is not saved). A `press` for a page the phone
  is no longer on is ignored, and held keys are released before a new layout is sent.
- A corrupt `deck.json` keeps the agent from starting (phones cannot connect and the dashboard stops) until the file is fixed
  or removed.
- Button ids are readable, deterministic and unique within the deck (`copy`, `copy-2`, …) rather than random as spec §5.1 says.
- Dragging image files from Explorer/Finder onto a cell is not supported (the window keeps `dragDropEnabled: false`, which
  in-app drag-and-drop needs on Windows); use **Choose image…** instead.
- `launch` on Windows: a bare `name.exe` with no arguments that CreateProcess cannot find (programs registered only under App
  Paths, e.g. `outlook.exe`) is opened through the shell; a bare name with arguments gets an error asking for the full path.
- Images only travel inside the encrypted session (`iconGet` → `icon`); the agent opens no HTTP route.
- Verification: [docs/verification/2026-12-21-button-editor.md](docs/verification/2026-12-21-button-editor.md).

## OBS, system volume and microphone (wave B)

Buttons can control OBS and the computer's sound, and they light up (or dim) with the real state, also when you change
something on the computer.

- **OBS** (obs-websocket v5, built into OBS 28+): in OBS open **Tools → WebSocket Server Settings**, enable the WebSocket
  server and set a password. In the DeckStudio window, **Buttons** tab → **OBS…** panel: turn OBS on, enter host/port
  (default `127.0.0.1:4455`) and the password, and press Test. Actions: switch scene, toggle record, toggle stream, mute an
  input, show/hide a source in a scene. While OBS is not connected (it reconnects by itself after 2 s, 4 s, … up to 30 s)
  OBS buttons are dimmed and do nothing; other buttons that only show OBS state are dimmed but still run their own
  action.
- **System sound**: `volume` (a slider button: touch it and a bar covers the whole row, drag to set 0–100 %), speaker `mute`
  and microphone mute. A button without a sound device is dimmed. Windows is the main target (Core Audio); macOS works;
  on Linux system sound reports "not supported".
- **Two-state buttons**: a button's `state` sets how it looks while on (face, colour, label). The state comes from the action
  (record → recording, scene → current scene, mute → muted, …); a source can also be set explicitly (`obs.recording`,
  `obs.streaming`, `obs.sourceMuted:<input>`, `obs.scene:<scene>`), e.g. a hotkey button that lights while OBS records.
- **Files and secrets**: the host/port/enabled flag live in `obs.json` next to `deck.json`. The OBS **password is never
  written there** (nor to `deck.json`, logs, the phone or the UI): it is kept in the OS secret store (macOS Keychain, Windows
  Credential Manager). Without a usable secret store it falls back to a private file `obs.secret` (0600 on macOS/Linux; on Windows it inherits the config folder's permissions) and the OBS panel
  shows a warning.
- Verification: [docs/verification/2026-12-21-wave-b.md](docs/verification/2026-12-21-wave-b.md).

## More actions: command, power, monitor, timer, brightness

The **Buttons** tab also offers these actions, a bigger icon set (80 built-in icons) and four preset groups
(**System**, **Meeting**, **Window**, **Dev**) that add ready-made buttons in one click.

- **`monitor`** shows a live number on the button: `CPU 37%`, `RAM 62%`, `GPU 12%` (`GPU —` without a GPU or NVML) or
  `↓2.1 ↑0.3 Mbps`. The label is refreshed at most once every 2 s.
- **`timer`** is a Pomodoro of 1–180 min. Press to start, press again to stop and reset. The label counts down as `mm:ss`
  (the clock lives on the computer, so every phone sees the same time); when it runs out the computer shows a
  "Pomodoro finished" notification and the button blinks 5 times.
- **`brightness`** (Windows only) raises or lowers the screen brightness by 10 through WMI. On other systems, or when WMI is
  not available (checked once, when DeckStudio starts), the button is dimmed.
- **`power`** (sleep, restart, shut down) uses the button mode **`confirm`**: the button only runs after being **held for
  1.5 s** on the phone (a ring fills while you hold). The computer measures the hold itself, so a lost or late `release`,
  or sliding the finger off the button, never runs it. `power` needs `confirm` and `confirm` needs `power`.
- **`command`** runs a program with separate arguments. **There is no shell**: `program` and every item of `args` reach the
  process as they are (spaces, quotes, `&`, `|` and Unicode are not interpreted), and the phone never sends a program name
  or an argument. **Warning:** a command runs with your user's rights, so only add commands you trust. The first time (and
  after every change to the program, the arguments or the working folder) the desktop app asks you to confirm the exact
  command; the stored `confirmed` hash must match or the button does nothing (the phone sees a generic error and the
  computer logs the reason). Only the desktop app can confirm. A run is limited to 10 min; the last 20 output lines and the
  exit code are kept, and the button shows that it is running.
- The first slide (**Details**) of the phone app also shows the **phone's own battery** (percentage and charging bolt, green from
  20 %, amber from 10 %, red below 10 %).
- Verification: [docs/verification/2026-12-22-actions-pack.md](docs/verification/2026-12-22-actions-pack.md).

## Dashboard (slides)

The phone shows up to three slides you swipe between (page dots at the bottom): **Details**
(CPU, GPU, RAM, disks, temperatures, and a last-hour network chart), the button **deck**, and **Agenda** (clock,
weather, month calendar, to-do list). A swipe has to travel at least 48 dp sideways; a button under the finger is
cancelled, and while a `hold` button is held the slide never changes.

- In the desktop window open the **Dashboard** tab to pick the city, manage the to-do list, and turn slides on/off or
  reorder them (at least one slide always stays on). Changes reach every connected phone at once, and ticking an item on a
  phone updates the desktop and the other phones.
- Settings, the to-do list and the slide order live in `dashboard.json` next to `devices.json` (same config folder). It is
  written atomically; if it is corrupt the UI reports the error and the file is never overwritten.
- Live numbers are sent once a second, only to phones that are on the Details slide; the agent keeps a
  60 min history (720 points × 5 s) that is sent when a phone opens that slide. Sensors that cannot be read
  (no NVIDIA GPU, no CPU temperature, no disk) show "—".
- Weather comes from [Open-Meteo](https://open-meteo.com) (no API key). The agent sends HTTPS requests to Open-Meteo containing the saved city's coordinates and timezone for the forecast, and the
  name you type (plus the UI language) when you search for a city. It refreshes every 15 min and when the city changes, keeps the last data when a refresh fails, and retries after 1 min
  (doubling up to 15 min). Units are °C and km/h; the forecast is the 5 days starting tomorrow.
- Verification: [docs/verification/2026-12-21-slides.md](docs/verification/2026-12-21-slides.md).

## Notifications (due dates and low battery)

DeckStudio shows system notifications on the computer and on the phone for two things:

- **Due to-dos.** A to-do with a due time (`HH:MM`) reminds you a lead time before it falls due (5, 15, 30, 60 or
  120 min). A date-only to-do reminds you the day before and on the due day at a fixed time (default 09:00). Done
  to-dos never remind; editing the date or time re-arms the reminder. A reminder that was missed is shown once when the
  app or phone wakes up, unless its deadline has passed (15 min after the due time, or the end of the due day).
- **Low phone battery.** When the phone is not charging and drops to the first level (default 20 %) and then the second
  (default 10 %), the phone and the computer each notify once per discharge; plugging in re-arms both.

Settings are in the desktop window, tab **Dashboard → Notifications** (reminders on/off, lead time, day time, battery
on/off and levels). They are stored in `dashboard.json` and sent to every phone. The agent must be running to notify on
the computer; the first run on macOS asks for notification permission.

On Android 13+ the app asks for the notification permission once, the first time a switch is on; if you decline,
everything else keeps working. Reminders do not need the agent or a connection: the phone keeps the last to-do list and
settings and schedules one alarm (inexact, so it can be a few minutes late; there is no exact-alarm permission). The
battery alert needs the app open (it watches while the app is alive). Verification:
[docs/verification/2026-12-21-due-alerts.md](docs/verification/2026-12-21-due-alerts.md).

## Releases

Tagged releases (`vX.Y.Z`) are built and published by GitHub Actions: desktop installers for macOS, Windows
and Linux plus the Android APK, with `SHA256SUMS.txt`. Builds are unsigned unless signing secrets are set.
Cutting a release (`pnpm release patch`), the workflow, secrets and install notes:
[docs/release.md](docs/release.md). Changes per version: [CHANGELOG.md](CHANGELOG.md).
