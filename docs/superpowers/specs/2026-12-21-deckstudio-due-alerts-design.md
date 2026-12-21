# DeckStudio — Due-date reminders and low-phone-battery alerts

Date: 2026-12-21 · Status: draft for approval (builder check done) · Branch: `feature/quandh/due_alerts`

## 1. Intent

The user's words: "Với các todo thì khi gần đến hạn cần có cảnh báo ở cả 2 app bằng các
thông báo, khi điện thoại gần hết pin thì cũng cần có thông báo tương tự để cắm sạc."

- A to-do that is about to fall due raises a **system notification on both apps**: the
  desktop agent (Tauri, macOS/Windows/Linux notification centre) and the Android app.
- When the phone's battery runs low, **both apps** raise a notification telling the user to
  plug the phone in. The phone usually sits next to the computer as a deck with the screen
  on, so a dead phone means a dead deck.

Why: not missing tasks, and not having the deck die mid-session.

## 2. Decisions taken with the user

| Topic | Decision |
|---|---|
| Due time | To-dos get an **optional time** (`HH:MM`) next to the existing date. |
| Timed to-do | One reminder **N minutes before** the due time. N is a setting: 5 / 15 / 30 / 60 / 120, default **30**. |
| Date-only to-do | Two reminders: **the day before** and **on the due day**, both at a set time of day (setting, default **09:00**). |
| Repeat | Each reminder point fires **once per device**. Overdue to-dos are not nagged. A to-do marked done fires nothing more. |
| Missed point (device asleep/off/app closed) | Fired late, **once**, if the to-do is not past its deadline yet (see §5.2). |
| Battery | Warn when the phone is **not charging** and drops to **≤ 20 %**, warn again at **≤ 10 %**. Both levels are settings. Charging re-arms both. |
| Switch defaults | Both switches **on** by default (desktop and a phone that never received `alerts`, e.g. paired to an older agent). |
| Settings | Desktop app has a **Notifications** section: two on/off switches (due-date reminders, low phone battery) plus the adjustable values. The phone follows the desktop's settings. |
| Architecture | **Each app schedules its own reminders** from the synced to-dos + settings (approach 1 below). |

## 3. Approaches considered

1. **Each app schedules (chosen).** The agent already pushes `agenda` to the phone; it also
   pushes a new `alerts` settings message. Both sides compute reminder points with the same
   rules. The phone persists the last agenda + settings and uses Android system alarms, so it
   reminds even when the app is closed or the PC is off. Cost: the rule code exists twice
   (Rust + Kotlin); it is small, pure and unit-tested on both sides against shared cases.
2. **Agent pushes "notify now" to the phone.** One copy of the logic, but the phone only
   hears it while connected and in the foreground (the app disconnects in `onPause`), so most
   phone reminders would be lost. Rejected.
3. **Hybrid of 1 and 2.** More moving parts than 1 with no gain. Rejected.

Battery has one sensible design: the phone watches its own battery while the app runs,
notifies locally, and reports the level to the agent, which notifies on the desktop.

## 4. Goals / non-goals / anti-goals

Goals
- Reminders for due to-dos on both devices, matching §5 rules.
- Low-battery alerts on both devices while the phone app is running.
- Settings editable on the desktop, synced to the phone.

Non-goals
- Recurring to-dos, snooze, per-to-do reminder overrides, notification actions (e.g. "Mark
  done" button on the notification).
- Battery alerts while the phone app is not running (Android does not deliver battery
  broadcasts to a stopped app on API 26+; the system's own low-battery warning covers it).
- Showing the phone's battery level in the desktop UI (possible follow-up).
- Time zones: due date/time are **local wall-clock time of each device**. Phone and PC are
  assumed to be in the same zone.

Anti-goals (failure even if it "works")
- Duplicate notifications for the same point on the same device (e.g. on every reconnect,
  every agenda push, every app restart).
- Notifications for done to-dos, or a burst of stale reminders for long-overdue items after
  the app was closed for days.
- Battery spam: one notification per threshold per discharge, not per percent.
- Breaking older phones/agents: unknown messages must be ignored as today.

## 5. Rules (shared by both apps)

### 5.1 Reminder points

Settings `s`: `todoReminders: bool`, `leadMinutes ∈ {5,15,30,60,120}`, `dayTime: "HH:MM"`.

For an open (not done) to-do with a `due`:
- **Timed** (`dueTime` set): one point `lead` at `due+dueTime − leadMinutes`.
  Deadline = `due+dueTime` **+ 15 min grace** (builder-check call: Android may hold an
  inexact alarm back ~10 min, so a short lead must not be lost; a late firing says
  "Due now" / "Was due at 14:30").
- **Date-only**: point `dayBefore` at `(due − 1 day)+dayTime`, point `dueDay` at
  `due+dayTime`. Deadline = end of the due day (`due+1 day 00:00`).

No points when `todoReminders` is false, the to-do is done, or it has no `due`.

### 5.2 Firing (catch-up)

At any check time `now`:
- A point is **pending** if `point ≤ now < deadline` and its key is not in the device's
  *fired set*.
- Of a to-do's pending points, fire **only the latest** one and mark all of that to-do's
  points `≤ now` as fired (so a phone that was off over the day-before point and wakes on the
  due day shows only "Due today").
- A point already past its deadline is never fired (no stale bursts).
- A brand-new to-do whose point is already passed but not past its deadline fires at the next
  check (e.g. adding a date-only to-do due today at 11:00 shows "Due today"). Builder's call
  confirmed: this is acceptable.

**Fired key** = `todoId|due|dueTime|kind` (`kind` ∈ `lead`, `dayBefore`, `dueDay`). Editing
the date or time therefore re-arms the to-do; changing `leadMinutes`/`dayTime` does not
re-fire a point already fired. Keys of to-dos that no longer exist, or whose deadline has
passed, are pruned whenever the set is saved.

### 5.3 Battery

Settings: `batteryAlerts: bool`, `batteryFirst` (default 20), `batterySecond` (default 10),
`5 ≤ batterySecond < batteryFirst ≤ 50`.

State per phone: `warnedFirst`, `warnedSecond` (start false).
- On a reading `(pct, charging)`: if `charging` → reset both flags, no alert.
- Else if `pct ≤ batterySecond` and not `warnedSecond` → alert "second", set both flags.
- Else if `pct ≤ batteryFirst` and not `warnedFirst` → alert "first", set `warnedFirst`.
- If `pct > batteryFirst` (not charging, e.g. calibration jump) → reset both flags.
- Starting at 8 % fires only the second alert (one notification).

### 5.4 Notification texts (English, as all UI)

| Case | Title | Body |
|---|---|---|
| `lead` | `Due in 30 min: <title>` (`in 1 h`, `in 2 h` for 60/120) | `Today at 14:30` / `Tomorrow at 00:30` + ` · <note first line>` if any |
| `dayBefore` | `Due tomorrow: <title>` | note first line, or empty |
| `dueDay` | `Due today: <title>` | note first line, or empty |
| Battery (desktop) | `Phone battery low: 18%` | `Plug in <device name> to keep the deck running.` |
| Battery (phone) | `Battery low: 18%` | `Plug in your phone to keep the deck running.` |

Late (catch-up) `lead` firing uses the real remaining time ("Due in 12 min"; "Due now" when
< 1 min). Titles are truncated to ~60 chars with `…`.

## 6. Protocol (v2 stays `PROTOCOL_VERSION = 2`)

All additions travel only in the encrypted phase. Fixtures in `protocol/fixtures/`, table
and notes in `protocol/PROTOCOL.md`.

1. **`Todo.dueTime`**: `Option<String>` `"HH:MM"` (24 h), serialized as `dueTime`, omitted when
   `None`, `#[serde(default)]`. Only valid when `due` is set. Old phones ignore it
   (`ignoreUnknownKeys = true`) and keep working date-only. Update `server.agenda.json` to
   include one timed and one date-only to-do.
2. **`alerts`** (agent → phone): `{todoReminders, leadMinutes, dayTime, batteryAlerts,
   batteryFirst, batterySecond}`. Sent right after `agenda` on every session start and
   broadcast whenever the settings change. Older phones drop the unknown type
   (`decodeServer` returns null). New fixture `server.alerts.json`.
3. **`battery`** (phone → agent): `{pct: u8 (0–100), charging: bool}`. Sent once after
   `welcome`, then whenever `pct` or `charging` changes. `pct > 100` → `error badMessage`,
   session stays open. New fixture `client.battery.json`.

Note: the OBS session (`.claude/worktrees/obs`) also edits `protocol.rs` and fixtures — expect
merge conflicts in the enums/PROTOCOL.md table; resolve by keeping both sides.

## 7. Desktop agent

### 7.1 Core (`crates/deckstudio-core`)
- `protocol.rs`: `Todo.due_time`, `ServerMessage::Alerts(AlertSettings)`,
  `ClientMessage::Battery { pct, charging }`.
- `dashboard.rs`: `Data` gains `alerts: AlertSettings` (`#[serde(default)]`, file version
  stays 1; old files load with defaults). `add_todo`/`update_todo` take `due_time`;
  validation: `HH:MM` 00:00–23:59, requires `due`. `alerts()` / `set_alerts()` with
  validation (§5.1, §5.3 ranges) and a new `DashboardEvent::Alerts`.
- New pure module `alerts.rs`: reminder points, firing decision (§5.2), fired-key
  pruning, battery state machine (§5.3), text formatting (§5.4). Works on
  `chrono`-free plain types or whatever date handling the crate already uses (builder's
  call; no new heavy deps). Fully unit-tested, including the cross-platform cases in §9.
- Session (`server/session.rs`): send `alerts` after `agenda`; forward
  `DashboardEvent::Alerts` to sessions; handle `battery` by publishing an event
  `(device_id, device_name, pct, charging)` on a broadcast channel the Tauri layer can
  subscribe to (same pattern as existing agent events).

### 7.2 Tauri (`src-tauri`)
- Add `tauri-plugin-notification` (pin to a version compatible with `tauri 2.12.x`, like the
  other plugins are pinned with `~`) and the matching JS package only if the UI needs it
  (it should not: notifications are sent from Rust).
- New `alerts_task.rs`: every 30 s (and immediately on `DashboardEvent::Agenda`/`Alerts`)
  evaluate §5.2 over `dashboard.todos()` and send notifications. Fired set persisted to
  `alerts-fired.json` next to `dashboard.json` (atomic write via `persist::write_atomic`).
  Also runs once at startup (catch-up) and after wake (the 30 s tick covers wake).
- Battery: subscribe to the session battery events; keep battery state per `device_id` in
  memory (not per session, so reconnecting does not re-warn); notify per §5.3 when
  `batteryAlerts` is on.
- Clicking a notification should bring the main window forward where the platform/plugin
  supports it; best effort, not a requirement.
- New commands: `get_alerts`, `set_alerts`; `add_todo`/`update_todo` gain `dueTime`.

### 7.3 Desktop UI (React)
- **TodoEditor**: a `time` input next to the date (disabled and cleared when the date is
  empty); list rows show `2026-12-23 14:30`.
- **DashboardPanel**: new card **Notifications**:
  - Switch "Due-date reminders" · select "Remind before timed to-dos" (5 min … 2 h) · time
    input "Reminder time for date-only to-dos".
  - Switch "Low phone battery" · number inputs "Warn at" (%) and "Warn again at" (%), with the
    §5.3 validation message.
  - Dependent inputs are disabled when their switch is off. Saves on change like the rest of
    the panel.
- `src/lib/dashboard.ts`: types + validation helpers with Vitest tests.

## 8. Android app

No AndroidX. All notification code uses `android.app.Notification(.Builder)`,
`NotificationManager`, channels on API 26+.

- **Manifest**: `POST_NOTIFICATIONS`, `RECEIVE_BOOT_COMPLETED`; receivers
  `ReminderReceiver` (alarm) and `BootReceiver` (`BOOT_COMPLETED`, `MY_PACKAGE_REPLACED`),
  both `exported=false` except the boot one as required.
- **Protocol**: `Todo.dueTime: String? = null`, `Alerts` server message, `Battery` client
  message.
- **`AlertRules.kt`** (pure, JVM-tested): same rules as §5 — points, firing, pruning,
  battery state, texts.
- **`ReminderStore`** (SharedPreferences): last `todos` JSON, last `alerts` JSON (defaults if
  never received), fired set, and the `agentId` they came from. It is **kept across
  disconnects** (that is the point of offline reminders) even though the on-screen agenda is
  cleared on reconnect. It is **wiped** when the saved pairing is forgotten or the phone pairs
  with a different agent. Known limitation (accepted): a to-do ticked/deleted on the PC while
  the phone is offline can still remind on the phone until the next `agenda` arrives.
- **Scheduling**: on every `agenda`/`alerts`, the activity saves to `ReminderStore`, runs a
  check (fire pending now), then schedules **one** alarm at the earliest future point via
  `AlarmManager.setAndAllowWhileIdle(RTC_WAKEUP, …)` (inexact is acceptable — no
  `SCHEDULE_EXACT_ALARM`; on API < 23 use `set`). `ReminderReceiver` runs the check and
  reschedules; `BootReceiver` reschedules. The receiver uses `goAsync` only if needed; the
  work is tiny.
- Tick on the phone (`todoSet`) updates the local list immediately (it already does
  optimistically), so a done to-do stops reminding even before the agent echoes.
- **Battery**: `DeckActivity` registers an `ACTION_BATTERY_CHANGED` receiver while created;
  each change runs §5.3 locally (notification on the "Battery" channel, if
  `batteryAlerts`) and, when welcomed, sends `battery` if `pct`/`charging` changed since the
  last send (and once right after `welcome`).
- **Permission**: on API 33+, request `POST_NOTIFICATIONS` once from `DeckActivity` the first
  time the effective settings (received `alerts`, or defaults after the first `agenda` from an
  agent that sends none) have any switch on; if denied, don't ask again
  (remember in prefs) and everything else keeps working.
- **Channels**: "Reminders" (default importance, heads-up), "Battery" (high importance).
  Notification tap opens `ConnectActivity` (the normal launcher path) with
  `PendingIntent.FLAG_IMMUTABLE` on API 23+.
- **AgendaSlide**: show `Due 23/12 14:30` for timed to-dos.

## 9. Testing

- Rust unit tests for `alerts.rs` and dashboard validation/migration (old file without
  `alerts`/`dueTime` loads); server tests: `alerts` after `agenda`, broadcast on change,
  `battery` accepted / `pct > 100` → `badMessage` keeps session; fixtures round-trip.
- Kotlin JVM tests for `AlertRules` with **the same table of cases** as the Rust tests
  (copy the cases; listed once in the plan), protocol fixture decode tests.
- Vitest for the UI helpers.
- Gates: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`,
  `pnpm lint && pnpm test && pnpm build`, `./gradlew test lint assembleDebug`.
- Manual: agent on port **8788**, AVD **deck36** on **5556** (never emulator-5554 or the
  user's app on 8787). Check: timed reminder fires on both; date-only due-today fires on
  both; app closed on phone still fires (alarm); `adb shell dumpsys battery set level 18`
  / `unplug` triggers both battery alerts once, `set level 8` the second, `set ac 1` re-arms;
  no duplicates after reconnect.

## 10. Left to the builder

- Exact module/file names, how the session battery event is plumbed to Tauri (follow the
  existing event-forwarding pattern), date arithmetic implementation.
- Wording tweaks of UI labels within the tone above.
- Whether the desktop check interval is 30 s or 60 s.
