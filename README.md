# DeckStudio

Turn an old Android phone into a Stream Deck–style macro pad for your Windows (and later macOS)
computer. The phone is only a touch surface; a Rust/Tauri agent on the computer holds the layout and
runs the actions.

Status: phase 0–2, the button editor (wave A) and widget pages (wave 1) are implemented (Android app → agent pipeline with
tap/hold, QR pairing, encrypted session, auto-reconnect, tray agent, user-arranged pages of widgets on the phone).
On-device hardware checks are still pending: the widget pages have not been run on a phone or an emulator. See
[docs/roadmap.md](docs/roadmap.md) and the [design](docs/superpowers/specs/2026-12-20-deckstudio-design.md).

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

`pnpm dev` alone serves the desktop UI at <http://localhost:1460> in an ordinary browser, without Tauri or an agent
(demo mode): every section runs on made-up data kept in memory, the top bar shows a **Demo data** pill, and actions that
need the real system (pairing, importing files, testing OBS, searching for a city, …) return a sample result or an error.

Checks (also run by the CI workflow): `pnpm lint`, `pnpm test`, `pnpm build`, `cargo fmt --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; on Android
`./gradlew test lint assembleDebug`.

Keep the npm `@tauri-apps/api` minor version equal to the `tauri` crate's minor version (`pnpm tauri build` fails on a
mismatch); `package.json` pins it with `~`.

Notes on the agent:

- The agent listens on port `8787` by default; set `DECKSTUDIO_PORT` to change it.
- Set `DECKSTUDIO_CONFIG_DIR` to a folder to keep every file of the agent (devices, dashboard, deck, pages, OBS
  settings, icons, sounds) there instead of in `DeckStudio` under the user config folder, e.g. to try a development
  build next to the installed one (give it its own `DECKSTUDIO_PORT` too). The General section shows the folder in use.
  An OBS password in the OS secret store (macOS, Windows) is not a file: both agents share it.
- Idle timeout is 6 s: clients must send an app-level ping regularly or the connection is dropped.
- **Plugins** in the desktop window lists the parts of the app that can be turned off (phone audio, OBS, hardware monitor,
  now playing, weather, planner) and the ones to download. A release downloads a plugin from its own GitHub release and
  checks its SHA-256; a development build takes the release file from the folder in `DECKSTUDIO_PLUGINS_DIR` instead (see
  "Plugin" in [docs/release.md](docs/release.md)). What is off is kept in `plugins.json`, downloaded plugins in
  `plugins/`, both in the config folder. How plugins talk to the app: [protocol/PLUGINS.md](protocol/PLUGINS.md).
- macOS needs the Accessibility permission to simulate input. Without it the status window shows the
  error and the server does not start.
- On Windows, the first run triggers a Windows Firewall prompt: allow **Private** networks.
- The agent only accepts connections from LAN/loopback addresses (private, link-local, CGNAT, ULA).

## Pairing and security (phase 2)

- **Devices → Get the phone app** shows a link and a QR code (`http://<this computer>:<port>/app`) to download the Android
  app straight from the agent, with the address and port really in use. Installers built by the release workflow carry the
  APK; a development build offers the one last built with `./gradlew assembleDebug`.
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

## Desktop window

A top bar (version, number of connected phones) and a sidebar with five sections; a dot marks a section with unsaved
changes, which are kept while you look at another one.

- **Pages** — the widget pages the phone shows (see [Pages and widgets](#pages-and-widgets)).
- **Buttons** — the button deck and OBS.
- **Planner** — the weather city, the to-do list and the notification settings.
- **Devices** — pairing QR, paired devices, addresses to type on the phone.
- **Phone audio** — who hears this computer, and how (see [Phone as a speaker](#phone-as-a-speaker)).
- **General** — start with the system, port, version, configuration folder.

## Button editor (wave A)

The **Buttons** section of the desktop window edits the deck shown by the **Button grid** widget: several button pages, folders (a folder page gets an
automatic Back button in slot 0), a 1–8 × 1–8 grid per page, drag-and-drop placement, and a face for every button — your own
image, up to four characters of text, or one of ~40 built-in DeckStudio icons. Actions: `hotkey` (tap or hold), `text`,
`launch`, `url` (http/https only), `media` (play/pause, next, prev, mute, volume; not supported on macOS), `sound` (press to
play, press again to stop; WAV/MP3/OGG ≤ 10 MB and ≤ 60 s) and `page` (go to a page, open a folder, back). The preset library
has Office and Stream templates; OBS templates are not in wave A. Saving pushes the new layout to every connected phone.

- Files live in the user config folder next to `devices.json`: `deck.json` (the deck; written atomically, and if it is
  corrupt the UI reports the error and the file is never overwritten), `icons/<hash>.png` (images are cropped to a square and
  scaled to 128×128 PNG) and `sounds/<hash>.<ext>`. Files no button uses are deleted on save.
- Every phone session has its own current button page (it starts at the home page and is not saved). A `press` for a page the phone
  is no longer on is ignored, and held keys are released before a new layout is sent.
- A corrupt `deck.json` keeps the agent from starting (phones cannot connect and no widget data is sent) until the file is fixed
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
  server and set a password. In the DeckStudio window, **Buttons** section → **OBS…** panel: turn OBS on, enter host/port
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

The **Buttons** section also offers these actions, a bigger icon set (80 built-in icons) and four preset groups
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
- The phone app shows the **phone's own battery** in the **Phone battery** widget (percentage and charging bolt, red at 20 % or
  less while not charging) and, with the status line on, large beside the time in the **Clock** widget, so on the first page.
  Where a clock is too small for that, the percentage is in its status line.
- Verification: [docs/verification/2026-12-22-actions-pack.md](docs/verification/2026-12-22-actions-pack.md).

## Pages and widgets

The phone shows pages of widgets on a grid of 12 columns × 6 rows, held in landscape. Swipe sideways between pages
(at least 48 dp; page dots at the bottom). A button under the finger is cancelled by a swipe, and while a `hold` button is
held the page never changes. The phone reopens on the page it showed last, or on the first page if that one is gone.

In the **Pages** section of the desktop window you add, reorder, rename, show or hide, duplicate, clear and delete pages,
and edit a page in a 2:1 preview of the phone drawn with the computer's live data. Drag a widget to move it, drag its
bottom-right corner to resize it, or select it and use the arrow keys (Shift + arrows resizes, Delete removes). A move or
size that would overlap, leave the grid or go below the minimum is refused. **Save** writes `panel.json` and updates every
connected phone; **Revert** drops the unsaved changes. Every phone shows the same pages.

| Widget         | Shows                                                                 | Default | Minimum | Options                                                     |
| -------------- | --------------------------------------------------------------------- | ------- | ------- | ----------------------------------------------------------- |
| Clock          | Large time, date, status line (computer name, latency, phone battery) | 6×3     | 3×2     | seconds, date, status line, 12-hour                         |
| World clocks   | The time in up to 4 time zones                                        | 4×2     | 2×1     | zones (label and IANA name)                                 |
| Countdown      | Time left until a date; "Done" afterwards                             | 3×2     | 2×1     | title, target (phone's local time)                          |
| Calendar       | Month view marking today and days with to-dos                         | 4×4     | 3×3     | week starts Monday or Sunday                                |
| Weather        | Current conditions; 5-day forecast from 3 rows high                   | 4×2     | 3×1     | forecast                                                    |
| To-do          | Your list; tap an item to tick it off                                 | 4×4     | 3×2     | show done                                                   |
| Note           | A short note typed on the computer                                    | 3×2     | 2×1     | title, text                                                 |
| Phone battery  | Level and charging state                                              | 2×1     | 2×1     | —                                                           |
| Metric tile    | One reading as a large number                                         | 3×2     | 2×1     | CPU, GPU, RAM, network, CPU or GPU temperature; small chart |
| Chart          | One-hour chart                                                        | 6×3     | 3×2     | CPU, GPU or network                                         |
| Memory & disks | RAM, video memory and up to 4 disks                                   | 6×3     | 3×2     | —                                                           |
| Top processes  | Up to 10 processes                                                    | 4×3     | 3×2     | sort by CPU or memory                                       |
| Now playing    | Cover, title, artist, progress, previous / play-pause / next          | 6×3     | 4×2     | —                                                           |
| Button grid    | One page of your buttons                                              | 12×6    | 2×1     | Which button page it starts on (one grid per page)          |

A new page starts blank or from a template:

| Template      | Contents                                                                                 |
| ------------- | ---------------------------------------------------------------------------------------- |
| Home          | Clock with status line, weather, Now playing, four metric tiles (CPU, GPU, RAM, network) |
| System        | CPU, GPU and network charts, Memory & disks                                              |
| Deck          | Full-page button grid                                                                    |
| Planner       | Clock, weather with forecast, calendar, to-do list                                       |
| Music         | Large Now playing, clock, CPU and network tiles                                          |
| Office & Call | Full-page button grid showing the button page `office`                                   |
| Dev           | Full-page button grid showing the button page `dev`                                      |

To change the buttons of a page, press **Edit buttons** above the phone or double-click a button on it: the button editor
opens on that page and button.

A new installation starts with Home, System, Planner, Office & Call and Dev. Its deck has the button pages **Office & Call**
(everyday shortcuts, microphone and Microsoft Teams call buttons, volume) and **Dev** (terminal, VS Code shortcuts, window
snapping, volume) next to the home page **Main**. A phone app that does not know the `page` option yet shows the home page in
every button grid.

### `panel.json`

The pages are stored in `panel.json` in the config folder, written atomically. The rules, checked on load and on save:

- `version` is 1; 1–16 pages, at least one shown; at most 24 widgets per page.
- Page and widget ids are 1–32 characters of `a-z`, `0-9` and `-`, and unique in the file.
- A page name is 1–40 characters (not only spaces); its icon is one of `home`, `gauge`, `grid`, `calendar`, `music`,
  `bolt`, `code`, `chat`, `star`, `heart`, `sun`, `moon`.
- Widgets stay on the grid, are not smaller than their minimum and do not overlap; at most one `deck` widget per page.
- Options: a missing one takes its default, an unknown one is an error. Titles are at most 40 characters and note text
  500; at most 4 time zones, each with a label of 1–20 characters; a countdown target is empty or `YYYY-MM-DDTHH:MM`.

If the file breaks a rule or is not valid JSON, the desktop window reports it, the file is never overwritten and the agent
does not start until it is fixed or deleted.

When there is no `panel.json` yet, a new installation gets the pages listed above. If the slides stored in `dashboard.json` were
arranged by the user, or `deck.json` has no `office` and `dev` pages, it is created from those slides instead (Details → System,
Deck → Deck, Agenda → Planner, keeping which were on), with a new Home page first. The agent still sends the old `slides`
message, so a phone app that was not updated keeps its three slides; an updated app talking to an older agent shows built-in
System, Deck and Planner pages. The messages are described in [protocol/PROTOCOL.md](protocol/PROTOCOL.md).

### Data behind the widgets

- The to-do list and the city are set in the **Planner** section; the city can also be set in the options of a Weather widget in **Pages**. They live in `dashboard.json` next to `devices.json`,
  written atomically; if it is corrupt the UI reports the error and the file is never overwritten. Ticking an item on a
  phone updates the desktop and the other phones.
- Computer readings are sent once a second, only to phones on a page with a metric, chart or memory widget; the agent keeps
  a 60 min history (720 points × 5 s) for the charts. Sensors that cannot be read (no NVIDIA GPU, no CPU temperature,
  no disk) show "—". Network rates use steps of 1000 (B/s, KB/s, MB/s).
- Top processes are sampled every 2 s and only while needed. On Windows the first list shows 0 % CPU for every process.
- **Now playing** has track information on Windows only (the system media session); elsewhere it shows "Nothing playing".
  The three buttons press the computer's media keys, which are not supported on macOS. There is no volume slider in this
  widget; use a volume button in the Button grid.
- Weather comes from [Open-Meteo](https://open-meteo.com) (no API key). The agent sends HTTPS requests to Open-Meteo containing the saved city's coordinates and timezone for the forecast, and the
  name you type (once with the UI language and once with Vietnamese, so "Hà Nội" is found on an English system) when you search for a city. It refreshes every 15 min and when the city changes, keeps the last data when a refresh fails, and retries after 1 min
  (doubling up to 15 min). Units are °C and km/h; the forecast is the 5 days starting tomorrow. The widget says so when the
  data is more than 3 h old.
- Verification: [docs/verification/2026-12-24-widget-pages.md](docs/verification/2026-12-24-widget-pages.md) (the earlier
  slides: [docs/verification/2026-12-21-slides.md](docs/verification/2026-12-21-slides.md)).

## The bubble on the phone

One bubble floats above every page of the phone app. Drag it to any edge; it fades after a moment. It shows what is on: the
speaker, the webcam, the microphone. While the webcam or the microphone is on it has a red border and never fades.

Tap it to open it, tap beside it (or wait 10 s) to close it. Open, it has a round button for each of the three, and below them
the controls of the chosen one:

- **Speaker**: play or pause the computer's sound, and the **volume of the phone** itself (−, + and a slider), which does the
  same as the phone's volume keys. The volume is there without the Phone audio plugin, too.
- **Webcam** (with the Webcam plugin): start, stop, switch between front and back camera.
- **Microphone** (with the Microphone plugin): start, stop.

## Phone as a speaker

Windows only for now. In **Phone audio**, click **Play on phone** next to a connected phone. Or add the **Speaker** widget to
a page (**Pages**, group Media) and tap it on the phone. The phone plays what the computer plays, also with the screen off or another app in front. Tap again, or press Stop in the
notification, to end it. Several phones can listen at once; the sound is encrypted like everything else the app sends.

The **Phone audio** section shows who is listening, with a volume for each phone and a **Stop** button. While a phone plays,
the [bubble](#the-bubble-on-the-phone) on it shows a speaker. The section offers:

- **Send one browser tab** — opens a page in Chrome or Edge (you pick which) where you choose a tab. Phones then play only
  that tab until you stop it or close the page. Safari and Firefox cannot share the sound of a tab.
- **Listen in a browser** — off by default. A link and a QR code let any device on the network listen without the app.
  Anyone with the link can listen and this sound is **not encrypted**, so use it on your home network only. **New link**
  makes the old one useless.

Volumes and the browser link are kept in `phone-audio.json` in the configuration folder.

The idea comes from [RustyRelay](https://github.com/Sujalx77/RustyRelay) (MIT); no code was copied.

## Notifications (due dates and low battery)

DeckStudio shows system notifications on the computer and on the phone for two things:

- **Due to-dos.** A to-do with a due time (`HH:MM`) reminds you a lead time before it falls due (5, 15, 30, 60 or
  120 min). A date-only to-do reminds you the day before and on the due day at a fixed time (default 09:00). Done
  to-dos never remind; editing the date or time re-arms the reminder. A reminder that was missed is shown once when the
  app or phone wakes up, unless its deadline has passed (15 min after the due time, or the end of the due day).
- **Low phone battery.** When the phone is not charging and drops to the first level (default 20 %) and then the second
  (default 10 %), the phone and the computer each notify once per discharge; plugging in re-arms both.

Settings are in the desktop window, **Planner** section → Notifications (reminders on/off, lead time, day time, battery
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
