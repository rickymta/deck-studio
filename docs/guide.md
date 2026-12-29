# DeckStudio guide

Every feature in detail: options, files, limits and how things behave. For an overview and how to install, see the
[README](../README.md).

- [Agent settings](#agent-settings)
- [Pairing and security](#pairing-and-security)
- [Desktop window](#desktop-window)
- [Pages and widgets](#pages-and-widgets)
- [Buttons](#buttons)
- [OBS, system volume and microphone mute](#obs-system-volume-and-microphone-mute)
- [More actions: command, power, monitor, timer, brightness](#more-actions-command-power-monitor-timer-brightness)
- [The bubble on the phone](#the-bubble-on-the-phone)
- [Phone as a speaker](#phone-as-a-speaker)
- [Phone as a webcam](#phone-as-a-webcam)
- [Phone as a microphone](#phone-as-a-microphone)
- [Features and plugins](#features-and-plugins)
- [Notifications](#notifications-due-dates-and-low-battery)

## Agent settings

"Agent" is the part of the desktop app that phones connect to. It keeps running in the system tray.

- The agent listens on port `8787` by default; set `DECKSTUDIO_PORT` to change it.
- Set `DECKSTUDIO_CONFIG_DIR` to a folder to keep every file of the agent (devices, dashboard, deck, pages, OBS
  settings, icons, sounds) there instead of in `DeckStudio` under the user config folder, e.g. to try a development
  build next to the installed one (give it its own `DECKSTUDIO_PORT` too). **Settings → About** shows the folder in use.
  An OBS password in the OS secret store (macOS, Windows) is not a file: both agents share it.
- Idle timeout is 6 s: clients must send an app-level ping regularly or the connection is dropped.
- **Settings → Features** in the desktop window lists the parts of the app that can be turned off (phone audio, OBS, hardware monitor,
  now playing, weather, to-dos) and the ones to download. A release downloads a plugin from its own GitHub release and
  checks its SHA-256; a development build takes the release file from the folder in `DECKSTUDIO_PLUGINS_DIR` instead (see
  "Plugin" in [docs/release.md](release.md)). What is off is kept in `plugins.json`, downloaded plugins in
  `plugins/`, both in the config folder. How plugins talk to the app: [protocol/PLUGINS.md](../protocol/PLUGINS.md).
- macOS needs the Accessibility permission to simulate input. Without it the status window shows the
  error and the server does not start.
- On Windows, the first run triggers a Windows Firewall prompt: allow **Private** networks.
- The agent only accepts connections from LAN/loopback addresses (private, link-local, CGNAT, ULA).

## Pairing and security

- **Phones → Add phone → Get the phone app** shows a link and a QR code (`http://<this computer>:<port>/app`) to download the Android
  app straight from the agent, with the address and port really in use. Installers built by the release workflow carry the
  APK; a development build offers the one last built with `./gradlew assembleDebug`.
- In the desktop window choose **Phones → Add phone** to show a pairing QR. On the phone tap **Scan QR to pair**,
  or paste the `deckstudio://pair?…` link into **Paste pairing link** (useful on emulators without a camera).
- The pairing secret is valid for 120 s and works once; starting a new pairing cancels the previous one.
- After pairing, every message is encrypted (AES-256-GCM) and replay-protected; the phone reconnects by
  itself and finds the agent again through mDNS if its IP changes.
- Paired devices are stored in `devices.json` under the user config folder
  (`~/Library/Application Support/DeckStudio/` on macOS, `%APPDATA%\DeckStudio\` on Windows,
  `~/.config/DeckStudio/` on Linux). It holds the device tokens: keep it private. If the file is
  corrupt the agent reports an error and does not start (it never overwrites the file). Unpair a phone
  from its **⋯** menu in **Phones**; delete the file to forget every device.
- Tray: closing the window keeps the agent running in the system tray (tooltip shows the connection
  count; menu: Open DeckStudio, Add device…, Quit). Use **Quit** to stop it. An option starts it with the system.
- Protocol v2 is not compatible with phase 1: after upgrading, the phone app must be **paired again**
  (a real v1 hello, which has no `nonceC`, gets `unsupportedProtocol`; covered by
  `literal_phase1_hello_gets_unsupported_protocol_and_close`).

## Desktop window

![The Phone screen page with sample data](images/pages-editor.png)

A top bar (number of connected phones; click it to open **Phones**) and a sidebar with four pages. A dot marks unsaved
changes, which are kept while you look at another page.

- **Phone screen** — what phones show: pages, widgets and buttons (see [Pages and widgets](#pages-and-widgets) and
  [Buttons](#buttons)).
- **Phones** — every paired phone with what it can do now: play the computer's sound, be the webcam, be the microphone. Also
  pairing, and the settings of the three.
- **To-dos** — the to-do list and its reminders (not shown while To-dos is off in Settings).
- **Settings** — start with the system, the features to turn on, off or install, OBS, the weather city, battery warnings, port,
  version and configuration folder.

## Pages and widgets

The phone shows pages of widgets on a grid of 12 columns × 6 rows, held in landscape. Swipe sideways between pages
(at least 48 dp; page dots at the bottom). A button under the finger is cancelled by a swipe, and while a `hold` button is
held the page never changes. The phone reopens on the page it showed last, or on the first page if that one is gone.

**Phone screen** in the desktop window shows the pages as tabs, in the order of the phone, above a 2:1 preview of the open page
drawn with the computer's live data. Drag a tab to move the page, **+** adds one, and **⋯** has the rest: name and icon, hide on
the phone, move, duplicate, replace with a template, remove all widgets, delete.

Click a widget under **Add** to put it on the page. Drag a widget to move it, drag its bottom-right corner to resize it, or
select it and use the arrow keys (Shift + arrows resizes, Delete removes). A move or size that would overlap, leave the grid or
go below the minimum is refused.

Pages, widgets and buttons are one draft: nothing reaches a phone until you press **Save** (Ctrl+S), which writes `panel.json`
and `deck.json` and updates every connected phone. **Undo** (Ctrl+Z) and **Redo** (Ctrl+Y) go through all of it, also after
saving. **Revert** goes back to what was saved, and can be undone. If something is missing, such as the shortcut of a new button,
Save lists what to fix and saves nothing. Every phone shows the same pages.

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
| Speaker        | Plays the sound of the computer on this phone; tap to start and stop  | 3×2     | 2×1     | —                                                           |
| Button grid    | One of your button sets                                               | 12×6    | 2×1     | Which button set it shows (one grid per page)               |

A new page starts blank or from a template:

| Template      | Contents                                                                                 |
| ------------- | ---------------------------------------------------------------------------------------- |
| Home          | Clock with status line, weather, Now playing, four metric tiles (CPU, GPU, RAM, network) |
| System        | CPU, GPU and network charts, Memory & disks                                              |
| Deck          | Full-page button grid with a new, empty button set                                       |
| Planner       | Clock, weather with forecast, calendar, to-do list                                       |
| Music         | Large Now playing, clock, CPU and network tiles                                          |
| Office & Call | Full-page button grid showing the button set `office`                                    |
| Dev           | Full-page button grid showing the button set `dev`                                       |

A new installation starts with Home, System, Planner, Office & Call and Dev. It has the button sets **Office & Call**
(everyday shortcuts, microphone and Microsoft Teams call buttons, volume) and **Dev** (terminal, VS Code shortcuts, window
snapping, volume) next to the home set **Main**. A phone app that does not know the `page` option yet shows the home set in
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
System, Deck and Planner pages. The messages are described in [protocol/PROTOCOL.md](../protocol/PROTOCOL.md).

### Data behind the widgets

- The to-do list is on the **To-dos** page. The city is in the options of a Weather widget and in **Settings → Features → Weather**. They live in `dashboard.json` next to `devices.json`,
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
- Verification: [docs/verification/2026-12-24-widget-pages.md](verification/2026-12-24-widget-pages.md) (the earlier
  slides: [docs/verification/2026-12-21-slides.md](verification/2026-12-21-slides.md)).

## Buttons

![A button selected on the Phone screen page](images/buttons-editor.png)

A **Button grid** on a page shows a **button set**. Click a button in the preview to change it; its settings open beside the
phone (below it in a narrow window).

- **Add**: click an empty slot, then pick a ready-made button in the **Buttons** tab, or **Empty button** to make your own. You
  can also drag a ready-made button onto the phone.
- **Move**: drag a button, or select it and use the arrow keys; it trades places with what is there. Hold Ctrl (Option on a
  Mac) while dragging to copy it. Delete removes the selected button.
- **Folders**: double-click a button that opens a folder or another set to go there. The path below the phone shows where you
  are. The first slot of a folder is its Back button.
- **Rows and columns** (1–8 each) are below the phone.
- **The grid itself**: click between two buttons, or the handle at its top left corner, to choose which set it shows, rename the
  set, move the grid or remove it. A page has at most one grid.

A set belongs to no single page: two pages may show the same one, and then a change shows on both (the settings of the grid say
so). **Button sets** at the top right lists every set and folder with the pages it is on. There you add, rename, duplicate, move
and delete them, open one that is on no page, and choose the **home set**, which a grid shows when no other is chosen. A set
that a page shows or a button opens cannot be deleted; the list says what uses it. When you delete a page, you are asked whether
to delete its set too, if nothing else uses it.

Every button has an icon — your own
image, up to four characters of text, or one of the built-in DeckStudio icons. Actions: `hotkey` (tap or hold), `text`,
`launch`, `url` (http/https only), `media` (play/pause, next, prev, mute, volume; not supported on macOS), `sound` (press to
play, press again to stop; WAV/MP3/OGG ≤ 10 MB and ≤ 60 s) and `page` (go to a button set, open a folder, back). The ready-made
buttons are in six groups: Office, Stream, System, Meeting, Window and Dev.

- Files live in the user config folder next to `devices.json`: `deck.json` (all button sets; written atomically, and if it is
  corrupt the UI reports the error and the file is never overwritten), `icons/<hash>.png` (images are cropped to a square and
  scaled to 128×128 PNG) and `sounds/<hash>.<ext>`. Files no button uses are deleted on save.
- Every phone session has its own current button set (it starts at the one its page names and is not saved). A `press` for a set the phone
  is no longer on is ignored, and held keys are released before a new layout is sent.
- A corrupt `deck.json` keeps the agent from starting (phones cannot connect and no widget data is sent) until the file is fixed
  or removed.
- Button ids are readable, deterministic and unique within the deck (`copy`, `copy-2`, …).
- Dragging image files from Explorer/Finder onto a cell is not supported (the window keeps `dragDropEnabled: false`, which
  in-app drag-and-drop needs on Windows); use **Choose image…** instead.
- `launch` on Windows: a bare `name.exe` with no arguments that CreateProcess cannot find (programs registered only under App
  Paths, e.g. `outlook.exe`) is opened through the shell; a bare name with arguments gets an error asking for the full path.
- Images only travel inside the encrypted session (`iconGet` → `icon`); the agent opens no HTTP route.
- Verification: [docs/verification/2026-12-21-button-editor.md](verification/2026-12-21-button-editor.md).

## OBS, system volume and microphone mute

Buttons can control OBS and the computer's sound, and they light up (or dim) with the real state, also when you change
something on the computer.

- **OBS** (obs-websocket v5, built into OBS 28+): in OBS open **Tools → WebSocket Server Settings**, enable the WebSocket
  server and set a password. In the DeckStudio window, **Settings → Features → OBS**: turn OBS on, enter host/port
  (default `127.0.0.1:4455`) and the password, and press Test. Actions: switch scene, toggle record, toggle stream, mute an
  input, show/hide a source in a scene. While OBS is not connected (it reconnects by itself after 2 s, 4 s, … up to 30 s)
  OBS buttons are dimmed and do nothing; other buttons that only show OBS state are dimmed but still run their own
  action.
- **System sound**: `volume` (a slider button: touch it and a bar covers the whole row, drag to set 0–100 %), speaker `mute`
  and microphone mute. A button without a sound device is dimmed. Windows is the main target (Core Audio); macOS works;
  on Linux system sound reports "not supported".
- **Two-state buttons**: a button's `state` sets how it looks while on (icon, colour, label). The state comes from the action
  (record → recording, scene → current scene, mute → muted, …); a source can also be set explicitly (`obs.recording`,
  `obs.streaming`, `obs.sourceMuted:<input>`, `obs.scene:<scene>`), e.g. a hotkey button that lights while OBS records.
- **Files and secrets**: the host/port/enabled flag live in `obs.json` next to `deck.json`. The OBS **password is never
  written there** (nor to `deck.json`, logs, the phone or the UI): it is kept in the OS secret store (macOS Keychain, Windows
  Credential Manager). Without a usable secret store it falls back to a private file `obs.secret` (0600 on macOS/Linux; on Windows it inherits the config folder's permissions) and the OBS settings
  show a warning.
- Verification: [docs/verification/2026-12-21-wave-b.md](verification/2026-12-21-wave-b.md).

## More actions: command, power, monitor, timer, brightness

Buttons can do these, too, and the ready-made groups **System**, **Meeting**,
**Window** and **Dev** add ready-made buttons in one click.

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
- Verification: [docs/verification/2026-12-22-actions-pack.md](verification/2026-12-22-actions-pack.md).

## The bubble on the phone

One bubble floats above every page of the phone app. Drag it to any edge; it fades after a moment. It shows what is on: the
speaker, the webcam, the microphone. While the webcam or the microphone is on it has a red border and never fades.

Tap it to open it, tap beside it (or wait 10 s) to close it. Open, it has a round button for each of the three, and below them
the controls of the chosen one:

- **Speaker**: play or pause the computer's sound, and the **volume of the phone** itself (−, + and a slider), which does the
  same as the phone's volume keys. The volume is there with Phone audio off, too.
- **Webcam** (with the Webcam plugin): start, stop, switch between front and back camera.
- **Microphone** (with the Microphone plugin): start, stop.

**Disconnect**, at the end, leaves the computer: speaker, webcam and microphone stop, and the phone goes back to its first
screen. It stays paired: tap **Connect** there to come back.

## Phone as a speaker

![The Phones page with sample data](images/phones.png)

Windows only for now. In **Phones**, turn on **Speaker** at a connected phone. Or add the **Speaker** widget to
a page (group Media) and tap it on the phone. The phone plays what the computer plays, also with the screen off or another app in front. Tap again, or press Stop in the
notification, to end it. Several phones can listen at once; the sound is encrypted like everything else the app sends.

While a phone plays, its card in **Phones** has a volume, and the [bubble](#the-bubble-on-the-phone) on
the phone shows a speaker. Below the phones:

- **What phones play** — all sound of the computer, or one browser tab. For a tab, it opens a page in Chrome or Edge (you pick which) where you choose a tab. Phones then play only
  that tab until you stop it or close the page. Safari and Firefox cannot share the sound of a tab.
- **Listen without the app** — off by default. A link and a QR code let any device on the network listen without the app.
  Anyone with the link can listen and this sound is **not encrypted**, so use it on your home network only. **New link**
  makes the old one useless.

Volumes and the browser link are kept in `phone-audio.json` in the configuration folder.

The idea comes from [RustyRelay](https://github.com/Sujalx77/RustyRelay) (MIT); no code was copied.

## Phone as a webcam

Needs Windows 11 and the **Webcam** plugin (**Install** in **Phones** or in **Settings → Features**). Windows asks for administrator rights to add the
camera.

- Turn on **Webcam** at the phone in **Phones**, or start it from the [bubble](#the-bubble-on-the-phone) on the phone. The
  phone asks for the camera permission the first time.
- In Zoom, Teams, OBS and other programs choose the camera **DeckStudio Webcam**.
- Under **Webcam settings** choose front or back camera, up to 1920 × 1080, 15, 24 or 30 pictures per second, and whether to mirror the picture. A phone
  that cannot do this sends the nearest it can. The phone can switch cameras, too.
- The picture is H.264 over the same encrypted connection. If the network is too slow, pictures are left out rather than
  delayed.
- One phone at a time is the webcam.
- A small **Webcam preview** window opens on the computer when the camera starts, wherever you started it, and closes about
  5 seconds after it stops. It stays above other windows and remembers its place. Closing it does not stop the camera;
  **Show preview** at the phone in **Phones** brings it back, and a switch in **Webcam settings** keeps it from opening by itself. The
  preview comes straight from the phone, so check in your video program that it has chosen **DeckStudio Webcam**.

## Phone as a microphone

Needs Windows, the **Microphone** plugin and [VB-CABLE](https://vb-audio.com/Cable/) by VB-Audio ([www.vb-cable.com](https://www.vb-cable.com)):
Windows programs can only record a phone through such a virtual cable. VB-CABLE is a donationware, all participations are welcome.

- The Windows installer brings VB-CABLE and asks whether to install it. Later, **Install VB-CABLE** in **Phones** does the same
  when the cable is missing. Windows asks for administrator rights; restart the computer afterwards.
- Uninstalling DeckStudio leaves VB-CABLE, because other programs may use it. Remove it in Windows under **Settings → Apps**.

- Turn on **Microphone** at the phone in **Phones**, or start it from the bubble on the phone. In your other programs choose the microphone
  that **Phones** names: **CABLE Output**, unless you or SoundStudio have renamed it.
- Mute, volume (0–400 %) and noise reduction are in **Phones**, at the phone and under **Microphone settings**. How much the noise reduction does depends on
  the phone.
- Do not use one phone as speaker and microphone at the same time without headphones: the microphone picks up the speaker.
- With [SoundStudio](https://github.com/rickymta/sound-studio), choose the phone under **Xuyên âm** there: the phone then
  goes straight into your headphones, apart from the music. SoundStudio sends the music through VB-CABLE, so other programs do
  not hear the phone there.
- For calls while SoundStudio runs, install a **second** virtual cable, such as
  [VB-CABLE A+B](https://vb-audio.com/Cable/), and choose its input under **Microphone settings → Send the sound to**. The
  phone then goes to both, and other programs show the cable as **DeckStudio Microphone**. SoundStudio 0.0.4 or later leaves
  that cable alone.
- If the computer is silent after installing the cable, Windows has made it the output: choose your speakers again.

## Features and plugins

![The Settings page](images/settings.png)

**Settings → Features** lists the parts of the app that can be turned off (phone audio, OBS, hardware monitor, now playing,
weather, to-dos) and the ones to download (webcam, microphone). A part that is off does nothing in the background and phones
do not get its widgets and buttons; your pages, buttons and settings stay. OBS and Weather have their settings here, too.

Only official plugins can be installed, always in the version of the app: a release downloads them from its own GitHub
release and checks their SHA-256. A downloaded plugin runs as a separate program that DeckStudio starts and stops. How they
talk to the app: [protocol/PLUGINS.md](../protocol/PLUGINS.md).

## Notifications (due dates and low battery)

DeckStudio shows system notifications on the computer and on the phone for two things:

- **Due to-dos.** A to-do with a due time (`HH:MM`) reminds you a lead time before it falls due (5, 15, 30, 60 or
  120 min). A date-only to-do reminds you the day before and on the due day at a fixed time (default 09:00). Done
  to-dos never remind; editing the date or time re-arms the reminder. A reminder that was missed is shown once when the
  app or phone wakes up, unless its deadline has passed (15 min after the due time, or the end of the due day).
- **Low phone battery.** When the phone is not charging and drops to the first level (default 20 %) and then the second
  (default 10 %), the phone and the computer each notify once per discharge; plugging in re-arms both.

Settings are in the desktop window: **To-dos** → Reminders (on/off, lead time, day time) and **Settings** → Battery warnings
(on/off and levels). They are stored in `dashboard.json` and sent to every phone. The agent must be running to notify on
the computer; the first run on macOS asks for notification permission.

On Android 13+ the app asks for the notification permission once, the first time a switch is on; if you decline,
everything else keeps working. Reminders do not need the agent or a connection: the phone keeps the last to-do list and
settings and schedules one alarm (inexact, so it can be a few minutes late; there is no exact-alarm permission). The
battery alert needs the app open (it watches while the app is alive). Verification:
[docs/verification/2026-12-21-due-alerts.md](verification/2026-12-21-due-alerts.md).
