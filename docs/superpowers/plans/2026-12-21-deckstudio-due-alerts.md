# Due-date reminders & low-phone-battery alerts — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** System notifications on the desktop agent and the Android app when a to-do is about to fall due, and when the phone's battery runs low.

**Architecture:** The agent stores alert settings next to the to-dos and pushes them to the phone (`alerts`). Both apps evaluate the same pure rules (Rust `alerts.rs`, Kotlin `AlertRules.kt`) against one shared case table (`protocol/fixtures/alerts.cases.json`). The desktop polls every 30 s; the phone persists the last agenda + settings and uses one `AlarmManager` alarm. The phone watches its battery while `DeckActivity` lives, notifies locally and reports `battery` to the agent, which notifies on the desktop.

**Tech Stack:** Rust 1.90 (deckstudio-core, Tauri 2.12 + `tauri-plugin-notification`), React/TS (Vitest), Kotlin Android minSdk 21 without AndroidX.

**Spec:** `docs/superpowers/specs/2026-12-21-deckstudio-due-alerts-design.md` (read it first; section refs below are to it).

## Global Constraints

- `rust-version = 1.90`; `unsafe_code = "forbid"`; clippy clean with `-D warnings`.
- `PROTOCOL_VERSION = 2` unchanged; new messages only in the encrypted phase.
- All UI and notification strings in English; dark theme.
- No AndroidX; minSdk 21, targetSdk 36. No `SCHEDULE_EXACT_ALARM` / `USE_EXACT_ALARM`.
- deckstudio-core gets **no new dependencies** (date math is hand-written, see "Local minutes").
- Do not touch `emulator-5554` or the user's agent on port 8787; test with port **8788** and AVD **deck36** on **5556**.
- Rust env: `export PATH="$HOME/.rustup/toolchains/1.100.0-aarch64-apple-darwin/bin:$HOME/.cargo/bin:$PATH"`; Android: `export ANDROID_HOME=/opt/homebrew/share/android-commandlinetools`.
- Gates (all must pass before a task is done, for the parts it touches): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `pnpm lint && pnpm test && pnpm build`, `cd android && ./gradlew test lint assembleDebug`.
- Commits: Vietnamese conventional messages like the repo (`feat(alerts): …`), ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Commit only files you changed (`git add -- <paths>`).

### Local minutes (shared convention, both languages)

All rule code works in **local wall-clock minutes**: `i64`/`Long` minutes since `1970-01-01T00:00` *local* (no time zone, no DST: a naive civil count). `localMinute(y, m, d, hh, mm) = daysFromCivil(y, m, d) * 1440 + hh * 60 + mm` with Howard Hinnant's `days_from_civil`. The desktop gets `now` from `chrono::Local::now().naive_local()` (chrono only in `src-tauri`); Android from `java.util.Calendar.getInstance()` fields. Android converts a point back to epoch millis for `AlarmManager` with `Calendar.set(y, m-1, d, hh, mm, 0)` using `civilFromDays`. The case table writes times as `"YYYY-MM-DDTHH:MM"`.

## Review Focus

1. **Duplicate notifications** after reconnect / agenda re-push / app restart / phone reboot — the fired set must be consulted and persisted *before* or atomically with notifying. Tests: Task 3 case "already fired → nothing"; Task 5 test that `ReminderEngine::tick` twice with the same `now` notifies once and the reloaded fired store suppresses it; Task 8 `ReminderStoreTest.firedSurvivesReload`.
2. **Editing a to-do re-arms it, ticking it done silences it** — key includes `due|dueTime`; done to-dos produce no points. Cases in Task 3 table: "date changed re-arms", "done → nothing".
3. **Old data / old peers** — `dashboard.json` without `alerts`/`dueTime` loads with defaults; old phone ignores `alerts`; new phone with an old agent uses default settings (both on). Tests: Task 2 `loads_file_without_alerts_with_defaults`; Task 1 Kotlin `unknownAlertsFieldsIgnored`; Task 8 `ReminderStoreTest.defaultsWhenNeverReceived`.
4. **Bad input from the phone or UI** — `battery` with `pct > 100` → `badMessage`, session stays; `dueTime` without `due`, `"24:00"`, `"9:5"` rejected; `batterySecond >= batteryFirst` rejected; `leadMinutes` not in the set rejected. Tests in Tasks 2 and 4.
5. **Midnight / month / leap boundaries** — day-before point across a month or year boundary, timed to-do at 00:10 with a 30-min lead (point is the previous day 23:40; body must read "Tomorrow at 00:10"), 2028-02-29. Cases in Task 3 table.

---

## File structure

| File | Responsibility |
|---|---|
| `crates/deckstudio-core/src/protocol.rs` | `Todo.due_time`, `AlertSettings`, `ServerMessage::Alerts`, `ClientMessage::Battery` |
| `crates/deckstudio-core/src/dashboard.rs` | persist + validate `dueTime` and `alerts`; `DashboardEvent::Alerts` |
| `crates/deckstudio-core/src/alerts.rs` (new) | pure rules: local minutes, points, firing, pruning, battery watch, texts |
| `crates/deckstudio-core/src/server.rs`, `server/session.rs` | send/broadcast `alerts`; accept `battery` → `AgentEvent::Battery` |
| `protocol/fixtures/*.json`, `protocol/PROTOCOL.md` | wire fixtures + docs; `alerts.cases.json` shared rule cases |
| `src-tauri/src/alerts_task.rs` (new) | 30 s reminder loop, fired-set file, battery watches, OS notifications |
| `src-tauri/src/dashboard_cmd.rs`, `lib.rs`, `Cargo.toml`, `capabilities/default.json` | commands, plugin wiring |
| `src/lib/dashboard.ts`, `src/components/TodoEditor.tsx`, `src/components/NotificationSettings.tsx` (new), `DashboardPanel.tsx` | UI |
| `android/.../protocol/Messages.kt` | `Todo.dueTime`, `Alerts`, `Battery` |
| `android/.../alerts/AlertRules.kt` (new) | Kotlin twin of `alerts.rs` |
| `android/.../alerts/ReminderStore.kt`, `Reminders.kt`, `ReminderReceiver.kt`, `BootReceiver.kt`, `Notifier.kt` (new) | persistence, scheduling, notifications |
| `android/.../alerts/BatteryMonitor.kt` (new) | battery broadcast → local alert + `battery` message |
| `android/.../DeckActivity.kt`, `net/DeckConnection.kt`, `slides/AgendaLogic.kt`, `AndroidManifest.xml` | wiring |

---

### Task 1: Protocol on both sides

**Files:**
- Modify: `crates/deckstudio-core/src/protocol.rs`, `crates/deckstudio-core/tests/fixtures.rs`, `protocol/PROTOCOL.md`, `protocol/fixtures/server.agenda.json`
- Create: `protocol/fixtures/server.alerts.json`, `protocol/fixtures/client.battery.json`
- Modify: `android/app/src/main/java/io/github/rickymta/deckstudio/protocol/Messages.kt`, `android/app/src/test/java/io/github/rickymta/deckstudio/protocol/FixturesTest.kt`

**Interfaces:**
- Produces (Rust):
  ```rust
  pub struct Todo { pub id, pub title, pub note, pub due: Option<String>,
      #[serde(default, skip_serializing_if = "Option::is_none")] pub due_time: Option<String>, // "HH:MM", wire `dueTime`
      pub done: bool, pub order: u32 }
  #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "camelCase", default)]
  pub struct AlertSettings { pub todo_reminders: bool, pub lead_minutes: u16, pub day_time: String,
      pub battery_alerts: bool, pub battery_first: u8, pub battery_second: u8 }
  impl Default for AlertSettings // true, 30, "09:00", true, 20, 10
  pub const LEAD_CHOICES: [u16; 5] = [5, 15, 30, 60, 120];
  ServerMessage::Alerts(AlertSettings)          // {"type":"alerts", ...fields flattened}
  ClientMessage::Battery { pct: u8, charging: bool }
  ```
  `Todo` must add `#[serde(rename_all = "camelCase")]` (check current attribute; `due_time` must serialize as `dueTime`). Every existing `Todo { … }` literal in the workspace gains `due_time: None`.
- Produces (Kotlin): `Todo(..., val dueTime: String? = null, ...)` (field placed after `due`, default null, `@EncodeDefault(NEVER)`-equivalent so a null is omitted — use `explicitNulls = false` only if it does not change other fixtures; otherwise annotate); `@SerialName("alerts") data class Alerts(todoReminders: Boolean = true, leadMinutes: Int = 30, dayTime: String = "09:00", batteryAlerts: Boolean = true, batteryFirst: Int = 20, batterySecond: Int = 10) : ServerMessage`; `@SerialName("battery") data class Battery(val pct: Int, val charging: Boolean) : ClientMessage`.

- [ ] **Step 1: Fixtures.** `server.agenda.json` gets two to-dos: one with `"due":"2026-12-23","dueTime":"14:30"`, one date-only (no `dueTime` key). `server.alerts.json` = `{"type":"alerts","todoReminders":true,"leadMinutes":30,"dayTime":"09:00","batteryAlerts":true,"batterySecond":10,"batteryFirst":20}` (any key order). `client.battery.json` = `{"type":"battery","pct":18,"charging":false}`.
- [ ] **Step 2: Tests.** Rust `every_fixture_round_trips`: `assert_eq!(seen, 26)`. Add Rust test `alert_settings_default_and_partial` — `serde_json::from_str::<AlertSettings>("{}")` equals `AlertSettings::default()`; `{"leadMinutes":5}` keeps the other defaults. Kotlin `everyFixtureRoundTrips`: `assertEquals(27, files.size)`; add `unknownAlertsFieldsIgnored` (an `alerts` JSON with an extra `"snooze":1` decodes to `Alerts` with the given values) and `agendaWithoutDueTimeDecodes` (`dueTime == null`).
- [ ] **Step 3: Run, expect FAIL** (`cargo test -p deckstudio-core --test fixtures`; `./gradlew test --tests '*FixturesTest*'`).
- [ ] **Step 4: Implement** the Rust and Kotlin types above. On an unrecognised message the Kotlin `decodeServer` already returns null — keep it. `DeckConnection`'s server `when` ignores `Alerts` for now (Task 8 wires it): add a listener method `fun onAlerts(m: Alerts) {}` with a default empty body in the listener interface, called from the `when`. Add `fun battery(pct: Int, charging: Boolean): Boolean = sendEncrypted(Battery(pct, charging))` to `DeckConnection`.
- [ ] **Step 5: PROTOCOL.md**: rows for `alerts` (agent → phone, "After `agenda`; whenever the settings change") and `battery` (phone → agent, "After `welcome`; whenever `pct` or `charging` changes; `pct > 100` → `error badMessage`, connection stays"), and note `dueTime` (optional `"HH:MM"`, only with `due`) in the `agenda` row.
- [ ] **Step 6: Run all Rust + Kotlin gates for touched code, expect PASS. Commit** `feat(protocol): dueTime, alerts và battery`.

### Task 2: Dashboard store — dueTime and alert settings

**Files:** Modify `crates/deckstudio-core/src/dashboard.rs`, `crates/deckstudio-core/tests/dashboard.rs`; callers of `add_todo`/`update_todo` (`src-tauri/src/dashboard_cmd.rs`, tests in `crates/deckstudio-core/tests/server.rs`).

**Interfaces:**
- Consumes: `AlertSettings`, `LEAD_CHOICES` (Task 1).
- Produces:
  ```rust
  pub fn add_todo(&self, title: &str, note: &str, due: Option<String>, due_time: Option<String>) -> Result<Todo, DashboardError>
  pub fn update_todo(&self, id: &str, title: &str, note: &str, due: Option<String>, due_time: Option<String>) -> Result<Todo, DashboardError>
  pub fn alerts(&self) -> AlertSettings
  pub fn set_alerts(&self, a: AlertSettings) -> Result<(), DashboardError>   // emits DashboardEvent::Alerts
  pub enum DashboardEvent { Agenda, Slides, Place, Alerts }
  pub fn is_valid_hhmm(s: &str) -> bool   // pub, reused by alerts.rs
  ```
  `Data` and `RawData` gain `#[serde(default)] alerts: AlertSettings`; `FILE_VERSION` stays 1.

- [ ] **Step 1: Failing tests** in `tests/dashboard.rs`:
  - `due_time_roundtrip_and_validation`: `add_todo("a","",Some("2026-12-31"),Some("14:30"))` ok and persisted after reload; `Some("00:00")`, `Some("23:59")` ok; `Some("24:00")`, `Some("9:05")`, `Some("09:5")`, `Some("ab:cd")` → `Invalid`; `due_time` with `due = None` → `Invalid("dueTime needs a due date")`; same rules in `update_todo`.
  - `alerts_default_set_and_persist`: new store `alerts() == AlertSettings::default()`; `set_alerts` with `lead_minutes: 60, day_time: "07:30", battery_first: 30, battery_second: 15` persists across reload and sends `DashboardEvent::Alerts`.
  - `alerts_validation`: rejected → `Invalid` and nothing changes: `lead_minutes: 10`; `day_time: "7:30"`; `battery_second: 20, battery_first: 20`; `battery_first: 51`; `battery_second: 4`.
  - `loads_file_without_alerts_with_defaults`: the existing `OLD_FOUR` JSON style file (no `alerts`, to-dos without `dueTime`) loads; `alerts()` is default; a todo's `due_time` is `None`.
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement** per Interfaces. Validation messages: `"dueTime must be HH:MM (00:00–23:59)"`, `"dueTime needs a due date"`, `"leadMinutes must be one of 5, 15, 30, 60, 120"`, `"dayTime must be HH:MM"`, `"battery levels must satisfy 5 ≤ warn again < warn at ≤ 50"`. Update every caller (pass `None` where tests don't care; `dashboard_cmd` gets a `due_time: Option<String>` argument, Tauri arg name `dueTime`). `dashboard_cmd::event_payload` maps `Alerts` → `"alerts"`; the lagged branch in `lib.rs::forward_dashboard_events` adds `"alerts"`.
- [ ] **Step 4: Gates PASS. Commit** `feat(dashboard): giờ hạn cho todo và cài đặt cảnh báo`.

### Task 3: Pure alert rules (`alerts.rs`) + shared case table

**Files:** Create `crates/deckstudio-core/src/alerts.rs`, `crates/deckstudio-core/tests/alerts.rs`, `protocol/fixtures/alerts.cases.json`; modify `crates/deckstudio-core/src/lib.rs`, `crates/deckstudio-core/tests/fixtures.rs` (skip `alerts.cases.json`, count unchanged at 26), `android/.../protocol/FixturesTest.kt` (skip it; count 28).

**Interfaces:**
- Consumes: `Todo`, `AlertSettings`, `is_valid_hhmm`, the existing date validator.
- Produces:
  ```rust
  pub fn local_minute(y: i32, m: u32, d: u32, hh: u32, mm: u32) -> i64
  pub fn parse_local(s: &str) -> Option<i64>          // "YYYY-MM-DDTHH:MM"
  #[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum ReminderKind { Lead, DayBefore, DueDay }  // key strings "lead","dayBefore","dueDay"
  pub struct ReminderPoint { pub key: String, pub kind: ReminderKind, pub at: i64, pub deadline: i64 }
  pub fn reminder_points(todo: &Todo, s: &AlertSettings) -> Vec<ReminderPoint>
  pub struct Firing { pub todo_id: String, pub kind: ReminderKind, pub title: String, pub body: String, pub mark: Vec<String> }
  pub fn due_firings(todos: &[Todo], s: &AlertSettings, fired: &HashSet<String>, now: i64) -> Vec<Firing>
  pub fn next_point(todos: &[Todo], s: &AlertSettings, fired: &HashSet<String>, now: i64) -> Option<i64>  // earliest `at > now` not fired, not past deadline
  pub fn prune_fired(fired: &HashSet<String>, todos: &[Todo], s: &AlertSettings, now: i64) -> HashSet<String>
  #[derive(Debug, Default, Clone)] pub struct BatteryWatch { warned_first: bool, warned_second: bool }
  #[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum BatteryAlert { First, Second }
  impl BatteryWatch { pub fn on_reading(&mut self, pct: u8, charging: bool, s: &AlertSettings) -> Option<BatteryAlert> }
  pub fn battery_text_desktop(device_name: &str, pct: u8) -> (String, String)
  pub fn battery_text_phone(pct: u8) -> (String, String)
  ```
  Rules exactly §5.1–§5.4, plus the 15-min grace: timed deadline = due time + 15. Key = `format!("{id}|{due}|{due_time_or_empty}|{kind}")`. `due_firings`: per to-do, among points with `at <= now < deadline` and key not fired, emit one `Firing` for the latest such point; `mark` = keys of **all** that to-do's points with `at <= now`. `on_reading` with `battery_alerts == false` returns `None` but still updates state. `prune_fired` keeps a key only if some current to-do point has that key and `now < deadline`.
  Texts (§5.4): lead title — let `m = due_minute - now`: `m <= 0` → `"Due now: {t}"`; `m < 60` → `"Due in {m} min: {t}"`; `m % 60 == 0` → `"Due in {m/60} h: {t}"`; else `"Due in {h} h {r} min: {t}"`. Lead body: `"Today at HH:MM"` / `"Tomorrow at HH:MM"` (relative to `now`'s day) / `"DD/MM at HH:MM"`; if `m <= 0` the body is `"Was due at HH:MM"`. Date-only titles `"Due tomorrow: {t}"` / `"Due today: {t}"`, body = note. Note part = first line of `note`, trimmed, max 80 chars (cut to 79 + `…`); appended to a lead body as `" · {note}"`. Title text `t` max 60 chars (59 + `…`). Battery: desktop `("Phone battery low: {pct}%", "Plug in {name} to keep the deck running.")`, phone `("Battery low: {pct}%", "Plug in your phone to keep the deck running.")`.

- [ ] **Step 1: Write `protocol/fixtures/alerts.cases.json`** with this shape, used verbatim by Rust and Kotlin tests:
  ```json
  { "reminders": [ { "name": "...", "settings": { /* optional AlertSettings override, else defaults */ },
        "todos": [ /* protocol Todo objects */ ], "fired": ["key", ...], "now": "2026-12-23T09:00",
        "expect": [ { "todoId": "a", "kind": "dueDay", "title": "...", "body": "...", "mark": ["..."] } ],
        "next": "2026-12-23T14:00" /* or null */ } ],
    "battery": [ { "name": "...", "settings": { }, "readings": [[25,false],[20,false],[19,false],[10,false],[50,true],[20,false]],
        "expect": [null, "first", null, "second", null, "first"] } ] }
  ```
  Required reminder cases (names as given): `date-only day before at 09:00`; `date-only due day at 09:00`; `catch-up on due day fires only dueDay and marks dayBefore` (now 2026-12-23T11:00, nothing fired); `past deadline → nothing` (date-only due 2026-12-22, now 2026-12-23T00:00); `timed lead 30 min` (due 14:30, now 14:00 → `"Due in 30 min: …"`, `"Today at 14:30"`); `timed late within grace` (now 14:40 → `"Due now: …"`, `"Was due at 14:30"`); `timed after grace → nothing` (now 14:45); `timed 00:10 from previous evening` (due 2026-12-24 00:10, now 2026-12-23T23:40 → body `"Tomorrow at 00:10"`); `lead 120 → "Due in 2 h"`; `lead 60 at 13:45 for 15:00 → "Due in 1 h 15 min"`; `done → nothing`; `no due → nothing`; `reminders off → nothing`; `already fired → nothing`; `date changed re-arms` (fired holds the key for the old due); `day before across year end` (due 2027-01-01, now 2026-12-31T09:00); `leap day` (due 2028-02-29, now 2028-02-28T09:00); `long title and note truncated`; `next point skips fired`. Battery cases: the sequence above; `start at 8% fires only second`; `charging resets`; `jump above first resets`; `alerts off → none`; `custom 30/15`.
- [ ] **Step 2: `tests/alerts.rs`** — `reminder_cases_match_table` and `battery_cases_match_table` iterate the file (path `env!("CARGO_MANIFEST_DIR")/../../protocol/fixtures/alerts.cases.json`), comparing `due_firings` (order by todo `order`) and `next_point`; plus `local_minute_known_values` (`local_minute(1970,1,1,0,0) == 0`, `local_minute(2000,3,1,0,0) == 11017*1440`) and `prune_drops_gone_and_expired`.
- [ ] **Step 3: Run, expect FAIL. Step 4: Implement. Step 5: Gates PASS** (Kotlin count change included). **Commit** `feat(alerts): quy tắc nhắc hạn và pin dùng chung`.

### Task 4: Agent session — send `alerts`, accept `battery`

**Files:** Modify `crates/deckstudio-core/src/server.rs`, `crates/deckstudio-core/src/server/session.rs`, `crates/deckstudio-core/tests/server.rs`, `crates/deckstudio-core/tests/support/client.rs`; `src-tauri/src/pairing_cmd.rs` / `lib.rs::forward_events` (ignore the new variant).

**Interfaces:**
- Produces: `AgentEvent::Battery { device_id: String, pct: u8, charging: bool }` emitted on every valid `battery` message. `AgentState::subscribe()` already exposes it.

- [ ] **Step 1: Failing tests** in `tests/server.rs`:
  - Rename/extend `after_layout_session_gets_slides_weather_agenda` (and the `read_slides_and_agenda` helper → `read_slides_agenda_alerts`) so the session start sequence ends with `ServerMessage::Alerts(AlertSettings::default())` right after `agenda`. Fix every test that reads the start sequence.
  - `set_alerts_broadcasts_to_all_sessions`: two sessions; `dashboard().set_alerts(..)` → both receive `Alerts` with the new values.
  - `battery_emits_agent_event`: subscribe to `state.subscribe()`; phone sends `Battery{pct:18,charging:false}` → event `AgentEvent::Battery{device_id, pct:18, charging:false}`; no reply to the phone (`expect_silence`).
  - `battery_over_100_is_bad_message_and_keeps_session`: `pct:101` → `Error{code: BadMessage}`; then a `ping` still gets `pong`.
- [ ] **Step 2: Run, expect FAIL. Step 3: Implement**: `alerts_message(state)` sent after `agenda_message` at session start; `Ok(DashboardEvent::Alerts)` → push it; lagged dashboard branch also pushes it if it pushes the others. `handle_message` gets the session's `device_id` (thread it in) for `Battery`. `forward_events` must not emit `devices-changed` for `Battery` (skip it in the match, or make `event_payload` return `Option`).
- [ ] **Step 4: Gates PASS. Commit** `feat(server): gửi alerts và nhận battery`.

### Task 5: Desktop notifications (Tauri)

**Files:** Create `src-tauri/src/alerts_task.rs`; modify `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`, `src-tauri/src/dashboard_cmd.rs`, `src-tauri/capabilities/default.json` (only if the plugin requires a permission for Rust-side sending; it should not).

**Interfaces:**
- Consumes: `due_firings`, `prune_fired`, `BatteryWatch`, `battery_text_desktop`, `local_minute` (Task 3); `AgentEvent::Battery` (Task 4); `DashboardStore::{todos, alerts, subscribe}`.
- Produces:
  ```rust
  pub trait Notify: Send + Sync { fn notify(&self, title: &str, body: &str); }
  pub struct FiredStore { /* path + HashSet<String> */ }   // alerts-fired.json: {"version":1,"fired":[...]}
  impl FiredStore { pub fn load(path: PathBuf) -> Self; pub fn get(&self) -> HashSet<String>; pub fn save(&mut self, s: HashSet<String>) -> std::io::Result<()> }  // write via persist::write_atomic
  pub struct ReminderEngine { … }
  impl ReminderEngine { pub fn tick(&mut self, todos: &[Todo], s: &AlertSettings, now: i64, out: &dyn Notify) }  // saves fired BEFORE notifying
  pub fn spawn(app: tauri::AppHandle, state: AgentState, data_dir: PathBuf)
  #[tauri::command] pub fn get_alerts(..) -> Result<AlertSettings, String>
  #[tauri::command] pub fn set_alerts(.., alerts: AlertSettings) -> Result<(), String>
  ```
- [ ] **Step 1: Dependencies.** Add `tauri-plugin-notification` pinned with `~` to the newest release that resolves against the locked `tauri 2.12.x` without bumping it (verify: `cargo tree -p deckstudio-desktop -i tauri` — or the package's actual name — shows one tauri version, and `Cargo.lock` tauri version unchanged). Add `chrono = { version = "0.4", default-features = false, features = ["clock"] }` to `src-tauri` only. Do **not** add the JS package. Register the plugin in `run()`.
- [ ] **Step 2: Failing unit tests** in `alerts_task.rs` `#[cfg(test)]` with a recording `Notify`: `tick_twice_notifies_once`; `fired_store_reload_suppresses` (tempfile dir; new engine from the same file, same `now` → no notify); `corrupt_fired_file_starts_empty`; `battery_per_device_survives_reconnect` (two `Battery` readings 19 % for the same device with a simulated disconnect between → one notify; a different device id → its own notify).
- [ ] **Step 3: Implement.** `spawn`: one task with `tokio::select!` over a 30 s `interval` (`MissedTickBehavior::Delay`), dashboard events (`Agenda`/`Alerts` → tick now), and agent events (`Battery` → per-device `HashMap<String, BatteryWatch>`, name from `state.devices().get(id).map(|d| d.name)`, fallback `"your phone"`). Startup tick runs immediately (catch-up). `now` from `chrono::Local::now().naive_local()` → `local_minute`. The real `Notify` uses `app.notification().builder().title(..).body(..).show()`; log and ignore errors. Click-to-focus is best effort: skip unless the plugin exposes it on desktop. File in the same data dir as `dashboard.json`.
- [ ] **Step 4: Commands** `get_alerts`/`set_alerts` registered in `invoke_handler`. `add_todo`/`update_todo` already take `dueTime` (Task 2).
- [ ] **Step 5: Gates PASS** (incl. `pnpm build` for the bundle config). **Commit** `feat(desktop): thông báo nhắc hạn và pin yếu`.

### Task 6: Desktop UI

**Files:** Modify `src/lib/dashboard.ts`, `src/lib/dashboard.test.ts`, `src/components/TodoEditor.tsx`, `src/components/DashboardPanel.tsx`; create `src/components/NotificationSettings.tsx`.

**Interfaces:**
- Consumes: commands `get_alerts`, `set_alerts(alerts)`, `add_todo({title,note,due,dueTime})`, `update_todo({id,title,note,due,dueTime})`; event `dashboard-changed` kind `"alerts"`.
- Produces (TS): `type AlertSettings = { todoReminders: boolean; leadMinutes: 5|15|30|60|120; dayTime: string; batteryAlerts: boolean; batteryFirst: number; batterySecond: number }`; `Todo.dueTime?: string | null`; `validateTodo(title, note, due, dueTime): string | null`; `validateAlerts(a: AlertSettings): string | null` (same messages as Task 2); `formatDue(due, dueTime): string` (`"2026-12-23 14:30"` / `"2026-12-23"`); `getAlerts()`, `setAlerts(a)`.

- [ ] **Step 1: Failing Vitest** in `dashboard.test.ts`: `validateTodo` rejects time without date and `"24:00"`; `validateAlerts` accepts defaults, rejects `batterySecond >= batteryFirst`, `batteryFirst 51`, `batterySecond 4`, `dayTime "7:30"`; `formatDue` both forms.
- [ ] **Step 2: FAIL → implement → PASS.**
- [ ] **Step 3: UI.** TodoEditor: `<input type="time" aria-label="Due time">` beside the date, disabled and cleared when the date is empty (add and edit rows); list rows use `formatDue`. `NotificationSettings` card titled **Notifications** inside `DashboardPanel`, following the panel's existing card/switch styles: switch "Due-date reminders"; select "Remind before timed to-dos" (5 min, 15 min, 30 min, 1 h, 2 h); time input "Reminder time for date-only to-dos"; switch "Low phone battery"; number inputs "Warn at (%)" and "Warn again at (%)". Inputs under an off switch are disabled. Save on change via `setAlerts`; show `validateAlerts` / backend error with the existing `Alert` component and do not send invalid values; reload on `dashboard-changed` `alerts`.
- [ ] **Step 4: `pnpm lint && pnpm test && pnpm build` PASS. Commit** `feat(ui): giờ hạn todo và mục Notifications`.

### Task 7: Android rules twin + agenda label

**Files:** Create `android/app/src/main/java/io/github/rickymta/deckstudio/alerts/AlertRules.kt`, `android/app/src/test/java/io/github/rickymta/deckstudio/alerts/AlertRulesTest.kt`; modify `slides/AgendaLogic.kt`, `slides/AgendaSlide.kt` (call site only), `test/.../slides/AgendaLogicTest.kt`.

**Interfaces:**
- Consumes: `Todo`, `Alerts` (Task 1); `alerts.cases.json` (Task 3).
- Produces: `object AlertRules` with Kotlin twins of every Task 3 function, same semantics and texts: `localMinute(y,m,d,hh,mm): Long`, `parseLocal(s): Long?`, `civilFromMinute(min): IntArray /* y,m,d,hh,mm */`, `enum class ReminderKind(val key: String) { Lead("lead"), DayBefore("dayBefore"), DueDay("dueDay") }`, `data class Firing(todoId, kind, title, body, mark: List<String>)`, `dueFirings(todos, s: Alerts, fired: Set<String>, now: Long): List<Firing>`, `nextPoint(...): Long?`, `pruneFired(...): Set<String>`, `class BatteryWatch { fun onReading(pct: Int, charging: Boolean, s: Alerts): BatteryAlert? }`, `enum class BatteryAlert { First, Second }`, `batteryTextPhone(pct): Pair<String,String>`. `AgendaLogic.dueLabel(due, dueTime: String? = null)` → `"Due 23/12 14:30"` when a time is given.

- [ ] **Step 1: Failing tests**: `AlertRulesTest.reminderCasesMatchTable`, `batteryCasesMatchTable` (load `alerts.cases.json` via the classloader like `FixturesTest`), `localMinuteKnownValues`, `civilRoundTrip` (for every minute in a sample over 2026-12-31…2027-01-01 and 2028-02-28…03-01); `AgendaLogicTest.dueLabelWithTime`.
- [ ] **Step 2: FAIL → implement (pure Kotlin, no Android APIs) → PASS. Commit** `feat(android): quy tắc nhắc hạn và nhãn giờ hạn`.

### Task 8: Android reminders (store, alarm, notifications, permission)

**Files:** Create `alerts/ReminderStore.kt`, `alerts/Reminders.kt`, `alerts/ReminderReceiver.kt`, `alerts/BootReceiver.kt`, `alerts/Notifier.kt`, `test/.../alerts/ReminderStoreTest.kt`; modify `AndroidManifest.xml`, `DeckActivity.kt`, wherever the pairing is cleared (`AgentStore.clear()` callers).

**Interfaces:**
- Consumes: `AlertRules` (Task 7), `DeckConnection.Listener.onAlerts` (Task 1).
- Produces:
  ```kotlin
  interface KeyValue { fun getString(k: String): String?; fun putString(k: String, v: String?) }   // prefs adapter, in-memory impl for tests
  class ReminderStore(kv: KeyValue) {
      fun agentId(): String?; fun todos(): List<Todo>; fun alerts(): Alerts /* Alerts() defaults if never received */
      fun fired(): Set<String>
      fun saveAgenda(agentId: String, todos: List<Todo>)   // different agentId than stored → wipe fired + alerts first
      fun saveAlerts(agentId: String, a: Alerts)            // same wipe rule
      fun saveFired(s: Set<String>); fun wipe()
  }
  object Reminders { fun run(context: Context) }  // load store → dueFirings(now) → saveFired(prune(fired ∪ marks)) → Notifier.reminder(..) each → schedule nextPoint
  object Notifier { fun ensureChannels(c); fun reminder(c, f: Firing); fun battery(c, title, body) }
  ```
  Prefs file `"reminders"`; keys `agentId`, `todos` (JSON list via `Protocol.json`), `alerts`, `fired` (JSON array).
- [ ] **Step 1: Failing JVM tests** `ReminderStoreTest`: `defaultsWhenNeverReceived` (`alerts() == Alerts()`, empty todos/fired); `firedSurvivesReload` (new store over same `KeyValue`); `otherAgentWipes` (saveAgenda with agent B after A clears fired and alerts); `wipeClearsAll`; `corruptJsonFallsBackToEmpty`.
- [ ] **Step 2: FAIL → implement → PASS.**
- [ ] **Step 3: Android wiring** (no JVM test; verified in Task 10):
  - Manifest: `POST_NOTIFICATIONS`, `RECEIVE_BOOT_COMPLETED`; `<receiver android:name=".alerts.ReminderReceiver" android:exported="false"/>`; `<receiver android:name=".alerts.BootReceiver" android:exported="true">` with `BOOT_COMPLETED` and `MY_PACKAGE_REPLACED`.
  - Scheduling: one alarm, request code 1, `PendingIntent.getBroadcast` to `ReminderReceiver` with `FLAG_UPDATE_CURRENT` (+ `FLAG_IMMUTABLE` on API 23+); `setAndAllowWhileIdle(RTC_WAKEUP, millis, pi)` on API 23+, `set` below; `cancel` when `nextPoint` is null. Both receivers call `Reminders.run`.
  - Channels (API 26+): `"reminders"` "Reminders" `IMPORTANCE_DEFAULT`; `"battery"` "Battery" `IMPORTANCE_HIGH`. Small icon: the app's existing launcher/monochrome drawable. Content intent opens `ConnectActivity` (`FLAG_ACTIVITY_NEW_TASK`). Reminder notification id = `todoId.hashCode()`; battery id = `2001`. Skip posting silently if notifications are disabled/denied.
  - `DeckActivity`: in `onAgenda` (after the existing UI update) `ReminderStore.saveAgenda(agentId, m.todos)` + `Reminders.run(this)`; new `onAlerts` → `saveAlerts` + `Reminders.run`; after the local optimistic `todoSet` tick, update the stored todo list the same way. Do **not** clear the store where the activity clears the on-screen agenda on reconnect. Wipe the store wherever the saved pairing is cleared. Agent id = the one from `welcome`.
  - Permission (API 33+): when the effective settings (stored `alerts()`) have any switch on and prefs flag `notifAsked` is false, call `requestPermissions(arrayOf(POST_NOTIFICATIONS), 7)` once after the first `agenda`/`alerts`, and set the flag.
- [ ] **Step 4: `./gradlew test lint assembleDebug` PASS. Commit** `feat(android): thông báo nhắc hạn todo`.

### Task 9: Android battery monitor

**Files:** Create `alerts/BatteryMonitor.kt`, `test/.../alerts/BatteryMonitorTest.kt`; modify `DeckActivity.kt`.

**Interfaces:**
- Consumes: `AlertRules.BatteryWatch`, `batteryTextPhone`, `Notifier.battery`, `ReminderStore.alerts()`, `DeckConnection.battery(pct, charging)`.
- Produces:
  ```kotlin
  class BatteryMonitor(private val settings: () -> Alerts, private val notify: (String, String) -> Unit, private val send: (Int, Boolean) -> Boolean) {
      fun onReading(pct: Int, charging: Boolean)   // local alert via BatteryWatch; send() if (pct, charging) differs from last *successfully sent*
      fun onWelcomed()                             // forget last sent, re-send the latest reading if any
  }
  ```
- [ ] **Step 1: Failing tests** `BatteryMonitorTest`: `sendsOnlyOnChange` (same reading twice → one send); `resendsAfterWelcome`; `failedSendRetriedOnNextReading` (`send` returns false → next identical reading sends again); `localAlertOncePerThreshold` (25,20,19,18 → one notify).
- [ ] **Step 2: FAIL → implement → PASS.**
- [ ] **Step 3: Wiring**: `DeckActivity.onCreate` registers a receiver for `Intent.ACTION_BATTERY_CHANGED` (sticky; read the returned intent immediately), `onDestroy` unregisters. `pct = level * 100 / scale`; `charging` = `EXTRA_PLUGGED != 0` or status `CHARGING`/`FULL`. `send` = `conn?.battery(...) ?: false` only when welcomed. Call `onWelcomed()` from `onWelcomeUi`.
- [ ] **Step 4: Gates PASS. Commit** `feat(android): cảnh báo pin yếu và gửi battery`.

### Task 10: End-to-end check, docs, finish

- [ ] **Step 1:** Run every gate from Global Constraints on the branch; all green.
- [ ] **Step 2: Manual test** (agent on port 8788 via the existing dev/env mechanism — `port_from_env()` in `lib.rs`; AVD `deck36` on 5556; never 5554 / 8787). Pair, then check: (a) timed to-do due in ~35 min with lead 30 → notification on both after ~5 min; (b) date-only due today added → "Due today" on both right away; (c) force-stop the phone app, add a timed to-do, reconnect once, force-stop again → phone still notifies (alarm); (d) `adb -s emulator-5556 shell dumpsys battery unplug; … set level 19` → both notify once; `set level 9` → second on both; `set ac 1` then `set level 19` with `unplug` → first again; (e) reconnect the phone → no duplicates; (f) toggle switches off → nothing fires. `adb -s emulator-5556 shell dumpsys battery reset` afterwards.
- [ ] **Step 3:** Add a short "Notifications" section to `README.md` (what fires, where the settings are, Android permission, phone-closed behaviour). Update the spec's status line to "implemented". **Commit** `docs: nhắc hạn và cảnh báo pin`.
- [ ] **Step 4:** Final whole-branch review, then (per the user's routine) merge into local `main` and rebuild DeckStudio.app and the APK — handled by the orchestrator, not a task subagent.
