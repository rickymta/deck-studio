# DeckStudio Widget Pages (wave 1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the phone's three fixed slides with user-arranged widget pages on a 12 × 6 grid, give the desktop window a new shell with a drag-and-drop page editor and live preview, and add Now Playing, Top processes, Note, Countdown and World clocks.

**Architecture:** The Rust core owns a new `panel.json` (pages → widgets) next to `deck.json` and pushes it to phones as a `panel` message inside the existing encrypted v2 session. Each widget type is rendered twice: a native Kotlin `View` on the phone and a React component in the desktop preview; both read the same wire data. The button deck is untouched and appears as one widget type (`deck`).

**Tech Stack:** Rust 2024 (axum, serde, sysinfo, `windows` 0.101), Tauri 2, React 19 + Tailwind 4 + Vitest, Kotlin (minSdk 21, hand-written Views, kotlinx.serialization, OkHttp).

**Spec:** `docs/superpowers/specs/2026-12-24-deckstudio-widget-pages-design.md`

One plan, five phases. Every phase ends green and committed, and is usable on its own (A: agent serves `panel`; B: new data flows; C: desktop editor works; D: phone renders pages; E: docs).

## Global Constraints

- Protocol stays **v2**, additive only. No re-pairing. A receiver ignores unknown `type`s in the encrypted phase.
- The agent **keeps sending `slides`** exactly as today (an old phone app keeps its three slides); the new app ignores `slides` and uses `panel`.
- Grid is **12 columns × 6 rows**; widgets never overlap, never leave the grid, never go below their type's minimum size.
- `panel.json`: 1–16 pages, ≥ 1 enabled, ≤ 24 widgets per page, ids match `[a-z0-9-]{1,32}` and are unique in the file, page `name` 1–40 chars, at most one `deck` widget per page.
- A corrupt `panel.json` is reported and **never overwritten**; the agent does not start (same as `deck.json`). Writes go through `persist::write_atomic`.
- Upgrading loses nothing: `deck.json`, `devices.json`, `dashboard.json` (to-dos, place, alerts, the stored `slides` list) keep their shape.
- Workspace lint `unsafe_code = "forbid"`. A crate that needs Windows COM/WinRT `unsafe` follows `crates/deckstudio-audio` (`deny` in its own `Cargo.toml`, local `#[allow]` with a `// SAFETY:` note).
- Desktop UI strings are English. Docs under `docs/` are Vietnamese; `README.md` and `protocol/PROTOCOL.md` are English.
- Nothing is copied from PhoneBox (code, icons, images, strings).
- Colours (exact): bg `#07080C`, card `#12141B`, card border `#23262F`, text `#F1F3F7`, muted `#8B93A4`, CPU `#2DD4BF`, GPU `#84CC16`, RAM `#A78BFA`, net down `#F59E0B`, net up `#60A5FA`, media `#E879F9`, danger `#F0525A`. Card radius 20 dp (phone) / 16 px (desktop).
- Checks that must pass before each commit, run from the repo root:
  `pnpm lint`, `pnpm test`, `pnpm build`, `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` (use `CARGO_TARGET_DIR=D:/Github/techblog/deck-studio/target`); Android: `./gradlew test lint assembleDebug` from `android/` (needs JDK 21).
- Commit after every task, conventional prefix + Vietnamese subject like the existing history (`feat(core): …`). Never push, never merge.

## Review Focus

1. **A phone on a page that is deleted or disabled by a save** → it lands on the first enabled page, held keys released, stats/procs subscriptions recomputed for the new page (Task D2 test `page_removed_falls_back_to_first`).
2. **A `panel.json` hand-edited with an overlapping or off-grid widget** → load fails as `Corrupt`, file untouched, message names the page and widget (Task A2 test `corrupt_file_is_reported_and_kept`).
3. **A widget dragged or resized so it would overlap / leave the grid / go under minimum size** → the edit is refused and the widget keeps its old rect (Task C3 tests `move_refuses_overlap`, `resize_refuses_below_min`).
4. **No media session, or the media app closes mid-song** → `media {none:true}` goes out once, the phone shows "Nothing playing", transport buttons still send `mediaCmd` (Task A4 test `media_none_after_session_ends`; Task D4 test `media_model_none`).
5. **A swipe that starts on a `deck` widget placed on any page** → the press is cancelled, a held `hold` button blocks the swipe (Task D2 test `swipe_rules_reach_every_deck_view`).

---

## File map

| Area | Create | Modify |
|---|---|---|
| Core | `crates/deckstudio-core/src/panel.rs`, `panel_store.rs`, `tests/panel.rs`, `tests/panel_store.rs` | `src/lib.rs`, `protocol.rs`, `push.rs`, `server.rs`, `server/session.rs`, `server/publish.rs`, `icon_store.rs`, `tests/server.rs`, `tests/fixtures.rs`, `tests/support/*` |
| Protocol | `protocol/fixtures/server.panel.json`, `server.procs.json`, `server.media.json`, `server.mediaNone.json`, `client.mediaCmd.json` | `protocol/PROTOCOL.md`, `protocol/fixtures/client.subscribe.json` |
| Sensors / media | `crates/deckstudio-sensors/src/processes.rs`, `crates/deckstudio-media/{Cargo.toml,src/lib.rs,src/windows.rs}` | `crates/deckstudio-sensors/src/lib.rs`, root `Cargo.toml` |
| Tauri | `src-tauri/src/panel_cmd.rs`, `media_task.rs` | `src-tauri/src/lib.rs`, `sampler.rs`, `dashboard_cmd.rs`, `src-tauri/Cargo.toml` |
| React | `src/lib/panel.ts`, `panel.test.ts`, `panelApi.ts`, `demo.ts`, `format.ts`, `format.test.ts`, `src/components/ui/*`, `src/components/shell/*`, `src/components/pages/*`, `src/components/widgets/*` | `src/App.tsx`, `src/main.tsx`, `src/index.css`, every existing component (class names only), remove `src/components/SlideOrder.tsx`, `DashboardPanel.tsx` |
| Android | `android/app/src/main/java/io/github/rickymta/deckstudio/panel/*`, `panel/widgets/*`, matching tests | `protocol/Messages.kt`, `net/DeckConnection.kt`, `DeckActivity.kt`, `slides/DashTheme.kt`; delete `slides/DetailsSlide.kt`, `slides/AgendaSlide.kt` |
| Docs | `docs/verification/2026-12-24-widget-pages.md` | `README.md`, `docs/roadmap.md` |

---

# Phase A — Core model and protocol

### Task A1: Panel model, validation, catalog, templates

**Files:**
- Create: `crates/deckstudio-core/src/panel.rs`, `crates/deckstudio-core/tests/panel.rs`
- Modify: `crates/deckstudio-core/src/lib.rs` (`pub mod panel;`)

**Interfaces:**
- Consumes: `dashboard::{is_valid_date, is_valid_hhmm}`, `dashboard::SlideSetting`, `protocol::SlideId`.
- Produces (all `pub`, serde `camelCase`):

```rust
pub const GRID_COLS: u8 = 12;
pub const GRID_ROWS: u8 = 6;
pub const PANEL_VERSION: u32 = 1;
pub const PAGE_ICONS: [&str; 12] = ["home","gauge","grid","calendar","music","bolt","code","chat","star","heart","sun","moon"];

pub struct PanelConfig { pub version: u32, pub pages: Vec<PanelPage> }
pub struct PanelPage { pub id: String, pub name: String, pub icon: String, pub enabled: bool, pub widgets: Vec<Widget> }
/// Wire and file shape: {"id","type","x","y","w","h","options":{…}}. `options` may be absent on input
/// (defaults apply) and is always written on output.
pub struct Widget { pub id: String, pub x: u8, pub y: u8, pub w: u8, pub h: u8, pub kind: WidgetKind }
pub enum WidgetKind {
    Clock { seconds: bool, date: bool, status: bool, hour12: bool },      // defaults: true, true, false, false
    WorldClock { zones: Vec<Zone> },                                        // default: []
    Countdown { title: String, target: String },                            // default: "", ""  (target "" = not set)
    Calendar { week_start: WeekStart },                                     // default: Mon
    Weather { forecast: bool },                                             // default: true
    Todo { show_done: bool },                                               // default: true
    Note { title: String, text: String },                                   // default: "", ""
    Battery {},
    Metric { source: MetricSource, chart: bool },                           // default: Cpu, true
    Chart { source: ChartSource },                                          // default: Cpu
    Memory {},
    Processes { sort: ProcSort },                                           // default: Cpu
    Media {},
    Deck {},
}
pub struct Zone { pub label: String, pub tz: String }
pub enum WeekStart { Mon, Sun }
pub enum MetricSource { Cpu, Gpu, Ram, Net, CpuTemp, GpuTemp }
pub enum ChartSource { Cpu, Gpu, Net }
pub enum ProcSort { Cpu, Memory }

/// Type names on the wire: clock, worldClock, countdown, calendar, weather, todo, note, battery,
/// metric, chart, memory, processes, media, deck.
pub struct WidgetSpec { pub r#type: &'static str, pub name: &'static str, pub group: &'static str,
    pub description: &'static str, pub w: u8, pub h: u8, pub min_w: u8, pub min_h: u8 }
pub fn catalog() -> Vec<WidgetSpec>;                 // the 14 rows of spec §4, in table order
impl WidgetKind { pub fn spec(&self) -> WidgetSpec; pub fn type_name(&self) -> &'static str; }

pub struct PageTemplate { pub id: &'static str, pub name: &'static str, pub icon: &'static str, pub widgets: Vec<Widget> }
pub fn templates() -> Vec<PageTemplate>;             // home, system, deck, planner, music — rects from spec §4
/// A page built from template `id`; page id and widget ids are made unique against `taken`.
pub fn page_from_template(id: &str, taken: &HashSet<String>) -> Option<PanelPage>;
/// First-run panel: Home (enabled) first, then one page per stored slide in order with its flag:
/// details → system, deck → deck, agenda → planner.
pub fn panel_from_slides(slides: &[SlideSetting]) -> PanelConfig;

#[derive(thiserror::Error, Debug, PartialEq)]
pub enum PanelError { /* one variant per rule below; Display names the page id and widget id */ }
impl PanelConfig { pub fn validate(&self) -> Result<(), PanelError>; }
```

Validation rules (each its own `PanelError` variant): version ≠ 1; page count outside 1–16; no enabled page; id not `[a-z0-9-]{1,32}`; duplicate page id; duplicate widget id (file-wide); name empty after trim or > 40 chars; icon not in `PAGE_ICONS`; > 24 widgets on a page; `w == 0 || h == 0`; `x + w > 12` or `y + h > 6`; below `min_w`/`min_h`; two widgets overlap; second `deck` on a page; `zones.len() > 4`; zone `label` empty or > 20 chars; zone `tz` empty, > 64 chars or with a char outside `[A-Za-z0-9_+\-/]`; countdown `title` > 40; countdown `target` not `""` and not `YYYY-MM-DDTHH:MM` (date via `is_valid_date`, time via `is_valid_hhmm`); note `title` > 40; note `text` > 500. Unknown option keys and unknown `type` fail deserialisation.

- [ ] **Step 1: Write failing tests in `tests/panel.rs`**

```rust
#[test] fn catalog_has_the_14_types_with_spec_sizes() {
    let c = catalog();
    assert_eq!(c.iter().map(|s| s.r#type).collect::<Vec<_>>(),
        ["clock","worldClock","countdown","calendar","weather","todo","note","battery","metric","chart","memory","processes","media","deck"]);
    let m = c.iter().find(|s| s.r#type == "media").unwrap();
    assert_eq!((m.w, m.h, m.min_w, m.min_h), (6, 3, 4, 2));
    let d = c.iter().find(|s| s.r#type == "deck").unwrap();
    assert_eq!((d.w, d.h, d.min_w, d.min_h), (12, 6, 2, 1));
}
#[test] fn every_template_validates_as_a_page() { /* for t in templates(): a one-page PanelConfig from page_from_template(t.id, &empty) validates */ }
#[test] fn home_template_matches_the_spec_rects() { /* clock (0,0,6,3) status=true; weather (0,3,6,1); media (6,0,6,4); metrics cpu,gpu,ram,net at x=0,3,6,9 y=4 w=3 h=2 chart=true */ }
#[test] fn widget_json_shape_and_defaults() {
    let w: Widget = serde_json::from_str(r#"{"id":"w1","type":"clock","x":0,"y":0,"w":6,"h":3}"#).unwrap();
    assert_eq!(w.kind, WidgetKind::Clock { seconds: true, date: true, status: false, hour12: false });
    assert_eq!(serde_json::to_value(&w).unwrap(),
        serde_json::json!({"id":"w1","type":"clock","x":0,"y":0,"w":6,"h":3,
            "options":{"seconds":true,"date":true,"status":false,"hour12":false}}));
}
#[test] fn unknown_option_key_and_unknown_type_are_rejected() { /* {"type":"clock","options":{"nope":1}} and {"type":"nope"} → Err */ }
#[test] fn overlap_off_grid_and_below_min_are_rejected() { /* three configs → the three matching PanelError variants */ }
#[test] fn needs_an_enabled_page_and_unique_ids() {}
#[test] fn second_deck_widget_on_a_page_is_rejected() {}
#[test] fn countdown_target_and_zone_rules() { /* "2027-02-30T10:00" Err; "2027-01-01T24:00" Err; "" Ok; tz "Asia/Ho_Chi_Minh" Ok; tz "bad tz!" Err; 5 zones Err */ }
#[test] fn panel_from_slides_keeps_order_and_flags() {
    // slides [agenda:on, details:off, deck:on] → pages [home(on), planner(on), system(off), deck(on)]
}
#[test] fn page_from_template_makes_ids_unique() { /* taken = {"home","home-clock"} → page id "home-2", no widget id in taken */ }
```

- [ ] **Step 2:** `cargo test -p deckstudio-core --test panel` → FAIL (module missing).
- [ ] **Step 3:** Implement `panel.rs`. `Widget` (de)serialises through a private raw struct `{id, type, x, y, w, h, options: Option<serde_json::Value>}`: pick the variant by `type`, deserialise `options` (or `{}`) into that variant's `#[serde(default, deny_unknown_fields, rename_all = "camelCase")]` options struct. Overlap test is pairwise rectangle intersection per page.
- [ ] **Step 4:** `cargo test -p deckstudio-core --test panel` → PASS; `cargo clippy -p deckstudio-core --all-targets -- -D warnings` clean.
- [ ] **Step 5:** Commit `feat(core): mô hình trang widget, kiểm tra hợp lệ và mẫu trang`.

### Task A2: Panel store

**Files:**
- Create: `crates/deckstudio-core/src/panel_store.rs`, `crates/deckstudio-core/tests/panel_store.rs`
- Modify: `crates/deckstudio-core/src/lib.rs`

**Interfaces:**
- Consumes: Task A1; `persist::write_atomic`; `devices::StoreError`.
- Produces:

```rust
pub struct PanelStore { /* path: Option<PathBuf>, inner: Mutex<PanelConfig>, events: broadcast::Sender<()> */ }
#[derive(Debug, thiserror::Error)]
pub enum PanelSaveError { #[error(transparent)] Invalid(PanelError), #[error(transparent)] Store(StoreError) }
impl PanelStore {
    /// Missing file → `first_run()` is validated, written and used. Present → parsed and validated;
    /// failure is `StoreError::Corrupt` and the file is left as it is.
    pub fn load_or_create(path: PathBuf, first_run: impl FnOnce() -> PanelConfig) -> Result<Self, StoreError>;
    pub fn in_memory(panel: PanelConfig) -> Self;
    pub fn get(&self) -> PanelConfig;
    pub fn save(&self, panel: PanelConfig) -> Result<(), PanelSaveError>;   // validate → write → swap → notify
    pub fn subscribe(&self) -> broadcast::Receiver<()>;
    /// True when an enabled page holds a widget of wire type `type_name`.
    pub fn uses(&self, type_name: &str) -> bool;
}
```

- [ ] **Step 1: Failing tests** (`tempfile::tempdir`):

```rust
#[test] fn missing_file_is_created_from_first_run() { /* file exists afterwards and equals panel_from_slides(default slides) */ }
#[test] fn corrupt_file_is_reported_and_kept() {
    // write a panel whose two widgets overlap; load → Err(StoreError::Corrupt{reason}) with the page id
    // and a widget id in `reason`; file bytes unchanged; first_run was not called
}
#[test] fn not_json_is_corrupt_and_kept() {}
#[test] fn save_rejects_invalid_and_keeps_file_and_memory() {}
#[test] fn save_notifies_subscribers_once() {}
#[test] fn uses_only_counts_enabled_pages() {}
```

- [ ] **Step 2:** run → FAIL. **Step 3:** implement after `deck_store.rs`. **Step 4:** run → PASS.
- [ ] **Step 5:** Commit `feat(core): kho panel.json, tạo lần đầu từ thứ tự slide`.

### Task A3: `panel` message in the session

**Files:**
- Modify: `crates/deckstudio-core/src/protocol.rs`, `server.rs`, `server/session.rs`, `tests/server.rs`, `tests/support/*` (harness builds an `AgentState` with a `PanelStore`), `tests/fixtures.rs`, `src-tauri/src/lib.rs` (pass the store)
- Create: `protocol/fixtures/server.panel.json`
- Modify: `protocol/PROTOCOL.md`

**Interfaces:**
- Consumes: `PanelStore`, `PanelConfig`.
- Produces:

```rust
// protocol.rs
ServerMessage::Panel(PanelMessage)                     // type "panel"
pub struct PanelMessage { pub pages: Vec<PanelPageView> }
pub struct PanelPageView { pub id: String, pub name: String, pub widgets: Vec<crate::panel::Widget> }
// panel.rs
impl PanelConfig { pub fn to_message(&self) -> PanelMessage; }   // enabled pages only, file order
// server.rs — `panel: Arc<PanelStore>` is the new parameter right after `dashboard` in AgentState::new
impl AgentState { pub fn panel(&self) -> &Arc<PanelStore>; }
```

Session behaviour: the login order becomes `welcome`, `layout`, `slides`, `panel`, `weather?`, `agenda`, `alerts` (`slides` unchanged, `panel` right after it); the session subscribes to `PanelStore` before reading it and re-sends `panel` on every event (a lagged receiver re-sends once). Nothing about `slides` changes in the core (`DashboardStore`, `SlideId`, the fixture and the `Slides` event all stay).

`src-tauri/src/lib.rs`: `PanelStore::load_or_create(config_dir.join("panel.json"), || panel_from_slides(&dashboard.slides()))`; a load error becomes the startup message `panel.json is corrupt: {reason} — fix or delete the file at {path}`.

`server.panel.json` (also used by Kotlin in Task D1): two pages — `home` with a `clock` (options as in A1's JSON test) and a `metric` `{source:"net",chart:true}` at (6,0,3,2); `deck` with one `deck` widget at (0,0,12,6).

- [ ] **Step 1: Failing tests** in `tests/server.rs`:

```rust
#[tokio::test] async fn panel_follows_slides_on_login() {
    // login; frames in order: welcome, layout, slides, panel, [weather], agenda, alerts
}
#[tokio::test] async fn saving_the_panel_pushes_it_to_live_sessions() {
    // save a panel with one extra page → the session receives `panel` with that page; a disabled page is absent
}
```
and in `tests/fixtures.rs`: `server.panel.json` round-trips through `ServerMessage`.

- [ ] **Step 2:** run → FAIL. **Step 3:** implement. **Step 4:** `cargo test --workspace` → PASS (existing tests that read frames after `slides` now see `panel` first: update them).
- [ ] **Step 5:** `PROTOCOL.md`: add the `panel` row and widget shape; mark `slides` as "legacy: still sent, ignored by apps that understand `panel`". Commit `feat(core): gửi trang widget (panel) cho điện thoại`.

### Task A4: `procs`, `media`, `mediaCmd` plumbing

**Files:**
- Modify: `crates/deckstudio-core/src/protocol.rs`, `push.rs`, `server.rs`, `server/publish.rs`, `server/session.rs`, `icon_store.rs`, `tests/server.rs`, `tests/fixtures.rs`, `tests/icon_store.rs`
- Create: `protocol/fixtures/server.procs.json`, `server.media.json`, `server.mediaNone.json`, `client.mediaCmd.json`; modify `client.subscribe.json` (add `"procs":true`), `protocol/PROTOCOL.md`

**Interfaces:**
- Produces:

```rust
// protocol.rs
ClientMessage::Subscribe { stats: bool, #[serde(default)] procs: bool }
ClientMessage::MediaCmd { cmd: MediaCmd }             // type "mediaCmd"
pub enum MediaCmd { PlayPause, Next, Prev }           // "playPause" | "next" | "prev"
ServerMessage::Procs(ProcsMessage)                    // type "procs"
pub struct ProcsMessage { pub by_cpu: Vec<ProcEntry>, pub by_mem: Vec<ProcEntry> }      // ≤ 10 each
pub struct ProcEntry { pub name: String, pub cpu_pct: f32, #[serde(rename = "memMB")] pub mem_mb: u64 }
ServerMessage::Media(MediaMessage)                    // type "media"
/// Serialises as {"none":true} for `Nothing`, else the flat track object.
pub enum MediaMessage { Nothing, Track(MediaTrack) }
pub struct MediaTrack { pub app: String, pub title: String, pub artist: String, pub album: String,
    pub playing: bool, pub position_ms: u64, pub duration_ms: u64, pub at: u64, pub art: Option<String> }
// publish.rs
impl AgentState {
    pub fn procs_subscribers(&self) -> usize;
    pub fn publish_procs(&self, m: ProcsMessage);       // lossy, latest wins, only to procs=true sessions
    pub fn publish_media(&self, m: MediaMessage);       // caches, marks every session dirty
    pub fn latest_media(&self) -> Option<MediaMessage>; // None until the first publish
    /// The desktop page editor is open: it called `touch_preview` less than 10 s ago.
    pub fn touch_preview(&self, now_ms: u64);
    pub fn preview_active(&self, now_ms: u64) -> bool;
    /// `preview_active`, or at least one session is connected and an enabled page has a `media` widget.
    pub fn media_wanted(&self, now_ms: u64) -> bool;
    pub fn set_latest_stats(&self, s: StatsSnapshot);   // for the desktop preview (Task C1)
    pub fn latest_stats(&self) -> Option<StatsSnapshot>;
    pub fn history_points(&self) -> Vec<StatsPoint>;
    /// The newest `battery` report of any phone: (pct, charging).
    pub fn last_battery(&self) -> Option<(u8, bool)>;
}
// icon_store.rs
impl IconStore {
    /// Keeps `png` in memory only (the newest 4 transient entries) and returns its hash, in the same
    /// hash format as `import`. `get` serves transient entries too.
    pub fn put_transient(&self, png: Vec<u8>) -> String;
}
```

Session behaviour: `subscribe` sets both flags (the stats history rule is unchanged); `procs` leave through the mailbox like `stats`; `media` is a dirty flag like `weather` — on wake the session sends `latest_media()` if there is one. On login, after `panel`, the session sends `media` when `latest_media()` is `Some`. `mediaCmd` presses the media key through the same backend call the deck's `media` action uses (`PlayPause`/`Next`/`Prev`), on `spawn_blocking`, fire and forget; a backend error is logged and answered with `error badMessage "Media keys are not supported on this computer"`.

- [ ] **Step 1: Failing tests** (`tests/server.rs`):

```rust
#[tokio::test] async fn procs_go_only_to_procs_subscribers() {
    // A: subscribe{stats:false,procs:true}; B: no subscribe; publish_procs → A gets `procs`, B gets nothing
}
#[tokio::test] async fn subscribe_without_procs_field_means_false() { /* raw JSON {"type":"subscribe","stats":true} parses; procs_subscribers()==0 */ }
#[tokio::test] async fn media_reaches_every_session_and_new_logins() {
    // publish_media(Track{..}) → live session gets `media`; a session that logs in afterwards gets it after `panel`
}
#[tokio::test] async fn media_none_after_session_ends() {
    // publish Track then Nothing → the phone receives {"type":"media","none":true}
}
#[tokio::test] async fn media_cmd_presses_the_media_key() { /* RecordingBackend records the PlayPause media key */ }
#[tokio::test] async fn media_wanted_needs_a_session_and_a_media_widget_or_an_open_preview() {
    // no session → false; session + panel without media → false; session + media page → true;
    // no session but touch_preview(t) → true at t+9_999, false at t+10_000
}
#[tokio::test] async fn last_battery_remembers_the_newest_report() {}
```
`tests/icon_store.rs`: `transient_icons_are_served_and_capped_at_4`. `tests/fixtures.rs`: the five fixtures round-trip; `server.mediaNone.json` is exactly `{"type":"media","none":true}`.

- [ ] **Step 2:** run → FAIL. **Step 3:** implement. **Step 4:** `cargo test --workspace` → PASS.
- [ ] **Step 5:** `PROTOCOL.md` rows for `procs`, `media`, `mediaCmd`, `subscribe.procs`. Commit `feat(core): tiến trình, bài đang phát và lệnh media trong protocol`.

---

# Phase B — New data sources

### Task B1: Top processes

**Files:**
- Create: `crates/deckstudio-sensors/src/processes.rs`
- Modify: `crates/deckstudio-sensors/src/lib.rs`, `src-tauri/src/sampler.rs`

**Interfaces:**
- Produces:

```rust
pub struct ProcSample { pub name: String, pub cpu_pct: f32, pub mem_mb: u64 }
pub trait ProcessSource: Send { fn sample(&mut self) -> Vec<ProcSample>; }   // one entry per process
pub struct SystemProcesses { /* sysinfo::System */ }
impl SystemProcesses { pub fn new() -> Self; }
/// Sums samples that share a name, then returns the top `n` by CPU and the top `n` by memory.
/// `cpu_pct` is divided by `cores` so 100 means the whole machine; ties break by name.
pub fn rank(samples: Vec<ProcSample>, cores: usize, n: usize) -> (Vec<ProcSample>, Vec<ProcSample>);
```
`sampler.rs`: every second tick (`PROCS_GAP_MS = 2000`), when `state.procs_subscribers() > 0`, publish `rank(source.sample(), cores, 10)` as `ProcsMessage`. A snapshot is also taken every tick while `state.preview_active(now)` (so the editor preview moves once a second), and `state.set_latest_stats(snapshot.clone())` is called whenever a snapshot is taken. `due_ticks(elapsed_ms, stats_subscribers, procs_subscribers, preview) -> (history, stats, procs, sample_for_preview)`.

- [ ] **Step 1: Failing tests** in `processes.rs`:

```rust
#[test] fn rank_merges_same_name_and_orders_both_lists() {
    // [chrome 40%/300, chrome 20%/200, code 30%/900, idle 0%/1] cores=4 n=2
    // by_cpu = [chrome 15.0 / 500, code 7.5 / 900]; by_mem = [code, chrome]
}
#[test] fn rank_handles_zero_cores_and_empty_input() { /* cores=0 treated as 1; [] → ([], []) */ }
```
and in `sampler.rs`: extend `sampler_cadence` — procs due at 2000, 4000 with a procs subscriber, never without; with `preview = true` and no subscribers a sample is due every tick but `stats` (the push to phones) stays false.

- [ ] **Step 2–4:** run FAIL → implement (`sysinfo` `refresh_processes`, process name lossy, memory bytes → MB) → PASS.
- [ ] **Step 5:** Commit `feat(sensors): tiến trình nặng nhất cho widget Top processes`.

### Task B2: Now playing (Windows)

**Files:**
- Create: `crates/deckstudio-media/Cargo.toml`, `src/lib.rs`, `src/windows.rs`, `src-tauri/src/media_task.rs`
- Modify: root `Cargo.toml` (member + workspace dep), `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`

**Interfaces:**
- Produces:

```rust
// deckstudio-media
pub struct NowPlaying { pub app: String, pub title: String, pub artist: String, pub album: String,
    pub playing: bool, pub position_ms: u64, pub duration_ms: u64, pub art: Option<Vec<u8>> }   // art = encoded image bytes
#[derive(Debug, thiserror::Error)] pub enum MediaError { #[error("{0}")] Os(String) }
pub trait MediaSource: Send { fn poll(&mut self) -> Result<Option<NowPlaying>, MediaError>; }
pub struct SystemMedia; impl SystemMedia { pub fn new() -> Self; }   // Windows: GSMTC current session; elsewhere: Ok(None)
pub struct FakeMedia { /* queue of results for tests */ }
/// True when `next` should be sent to phones given the last sent `prev`: any text/playing/duration/art
/// change, appearing or disappearing, or a position more than 2000 ms away from where `prev` would be
/// now (`elapsed_ms` since `prev` was sent, advancing only while playing).
pub fn changed(prev: Option<&NowPlaying>, next: Option<&NowPlaying>, elapsed_ms: u64) -> bool;
// src-tauri/media_task.rs
pub fn spawn(state: AgentState, icons: Arc<IconStore>, source: Box<dyn MediaSource>);
/// Square centre crop, 160×160, PNG. None when the bytes are not an image.
pub fn art_png(bytes: &[u8]) -> Option<Vec<u8>>;
```
`media_task` runs on its own thread, polls every 1000 ms while `state.media_wanted(now)`, and publishes on `changed`; when it stops being wanted it publishes nothing and forgets `prev`. Art goes through `art_png` → `IconStore::put_transient` → `MediaTrack.art`. Before writing the Windows module, read the `windows` 0.101 docs for `Media::Control::GlobalSystemMediaTransportControlsSessionManager` (features `Media_Control`, `Storage_Streams`, `Foundation`) — do not write these calls from memory. `app` is the session's `SourceAppUserModelId` with a trailing `.exe` and any `!…` suffix removed.

- [ ] **Step 1: Failing tests**

```rust
// deckstudio-media/src/lib.rs
#[test] fn changed_on_new_track_pause_and_seek_but_not_on_normal_progress() {
    // same track, playing, prev pos 10_000, elapsed 3_000, next pos 13_200 → false
    // next pos 60_000 → true; playing false → true; title differs → true; Some→None → true; None→None → false
}
// src-tauri/src/media_task.rs
#[test] fn art_png_is_160_square_png_and_rejects_garbage() {}
#[test] fn task_publishes_track_then_nothing() { /* FakeMedia: Some(track), Some(track), None → publish_media called twice: Track, Nothing */ }
```
- [ ] **Step 2–4:** FAIL → implement → `cargo test --workspace` PASS, clippy clean on Windows.
- [ ] **Step 5:** Manual check on this Windows machine: `pnpm tauri dev`, play a track in any player, confirm the log line `media: <title>` once per change. Commit `feat(media): bài đang phát từ Windows (GSMTC)`.

---

# Phase C — Desktop

### Task C1: Tauri panel commands and preview data

**Files:**
- Create: `src-tauri/src/panel_cmd.rs`
- Modify: `src-tauri/src/lib.rs` (register commands, start `media_task`)

**Interfaces:**
- Produces Tauri commands (JSON camelCase):

| Command | Args | Returns |
|---|---|---|
| `get_panel` | — | `PanelConfig` |
| `save_panel` | `panel: PanelConfig` | `()`; error string is the `PanelError` text |
| `widget_catalog` | — | `WidgetSpec[]` (`type,name,group,description,w,h,minW,minH`) |
| `panel_templates` | — | `PageTemplate[]` (`id,name,icon,widgets`) |
| `preview_data` | — | `{agentName, stats: StatsSnapshot\|null, history: StatsPoint[], weather: WeatherMessage\|null, todos: Todo[], media: MediaMessage\|null, procs: ProcsMessage\|null, phoneBattery: {pct, charging}\|null}` |
| `icon_data` (existing) | `hash` | also serves transient art |

`preview_data` calls `state.touch_preview(now)` and samples processes itself through a `Mutex<SystemProcesses>` kept in `Agent` (the UI polls every 2 s, so CPU % is measured across calls). The two slide commands (`get_slides`, `set_slides`) are removed from `dashboard_cmd.rs` and the handler list in Task C2, together with their UI.

- [ ] **Step 1: Failing tests** in `panel_cmd.rs`: `catalog_json_is_camel_case` (`minW` present, `min_w` absent); `template_json_has_widget_options`; `preview_json_is_camel_case` (`agentName`, `phoneBattery` keys).
- [ ] **Step 2–4:** FAIL → implement → PASS.
- [ ] **Step 5:** Commit `feat(desktop): lệnh panel và dữ liệu xem trước`.

### Task C2: Design tokens, UI kit, shell, demo mode

**Files:**
- Create: `src/components/ui/{Button,Card,Field,Toggle,Pill,Select,Dialog}.tsx`, `src/components/shell/{AppShell,Sidebar,TopBar}.tsx`, `src/components/sections/{PlannerSection,DevicesSection,GeneralSection}.tsx`, `src/lib/demo.ts`, `src/lib/dirty.ts`
- Modify: `src/index.css`, `src/main.tsx`, `src/App.tsx`, every file under `src/components/` (class names only); delete `src/components/SlideOrder.tsx`, `src/components/DashboardPanel.tsx`; `src/lib/dashboard.ts` (drop slide types/helpers and their tests); `src-tauri/src/dashboard_cmd.rs` + `src-tauri/src/lib.rs` (remove the `get_slides`/`set_slides` commands)

**Interfaces:**
- Produces:

```ts
// index.css — Tailwind 4 @theme tokens with the exact Global Constraints colours:
// --color-bg, --color-card, --color-line, --color-text, --color-muted, --color-cpu, --color-gpu,
// --color-ram, --color-net, --color-netup, --color-media, --color-danger, --color-accent (= cpu), --radius-card: 16px
// lib/demo.ts
export const isTauri: boolean                     // '__TAURI_INTERNALS__' in window
export function installDemo(): void               // mockIPC + mockWindows from '@tauri-apps/api/mocks', shouldMockEvents
// lib/dirty.ts
export type SectionId = 'pages' | 'buttons' | 'planner' | 'devices' | 'general'
export interface SectionActions { dirty: boolean; save?: () => void; revert?: () => void; saving?: boolean }
// shell
<AppShell section onSection info actions dirty>{children}</AppShell>
// TopBar shows Revert/Save from `actions` (only the Pages section supplies them); `dirty: Record<SectionId, boolean>` drives the sidebar dots
```
`main.tsx` calls `installDemo()` before rendering when `!isTauri`. The demo handler answers **every** command the UI calls today (list them with `grep -rn "invoke<\|invoke(" src`; about 37, plus `plugin:autostart|*` and `plugin:dialog|open`) from an in-memory state: the five template pages, two devices, a small deck, three to-dos, a weather sample, stats that move with `Date.now()`, a playing track. `save_panel`, `save_deck` and the to-do commands update that state; commands that need the real system (`start_pairing`, `import_icon`, `import_sound`, `test_obs`, `search_places`, `run_action`, `confirm_command`, `run_power_confirmed`) reject with `Not available in demo` or return a canned sample; an unknown command rejects with `demo: unknown command <name>` (so a missed one is visible in the console). No existing component changes how it calls `invoke`. The top bar shows a `Demo data` pill.

Shell layout: top bar 56 px (logo mark, `DeckStudio`, `v{version}`, connection pill `N phones connected` — green dot when N > 0, right side `Revert` + `Save`); sidebar 200 px with the five sections, a dot on a section with unsaved changes; content scrolls. Sections stay mounted when hidden (as `ButtonsPanel` is today) so unsaved edits survive switching. Window default stays 80 % of the screen.

Existing components keep behaviour and tests; only wrappers/classes change: Buttons = `ButtonsPanel` (it keeps its own Save button and save logic; only its dirty flag reaches the shell, as today's `onDirtyChange`); Planner = `PlacePicker` + `TodoEditor` + `NotificationSettings`; Devices = `PairingPanel` + `DeviceList` + manual addresses; General = autostart toggle, port, version, config folder path.

- [ ] **Step 1:** `pnpm test` must stay green after removing the slide helpers (delete their tests in `dashboard.test.ts`).
- [ ] **Step 2:** Implement tokens, kit, shell, sections, demo.
- [ ] **Step 3:** `pnpm lint && pnpm test && pnpm build` → PASS.
- [ ] **Step 4:** Browser check in demo mode (`pnpm dev`, open `http://localhost:1460`): every section renders with data and without console errors; editing a button shows the unsaved dot on Buttons and it survives switching sections; `cargo test --workspace` still passes after the command removal. Take a screenshot per section.
- [ ] **Step 5:** Commit `feat(ui): khung giao diện mới, bộ kiểu và chế độ demo trên trình duyệt`.

### Task C3: Panel library (grid geometry and editing)

**Files:**
- Create: `src/lib/panel.ts`, `src/lib/panel.test.ts`, `src/lib/panelApi.ts`

**Interfaces:**
- Produces:

```ts
export const GRID = { cols: 12, rows: 6 } as const
export type WidgetType = 'clock'|'worldClock'|'countdown'|'calendar'|'weather'|'todo'|'note'|'battery'|'metric'|'chart'|'memory'|'processes'|'media'|'deck'
export interface Rect { x: number; y: number; w: number; h: number }
export interface Widget extends Rect { id: string; type: WidgetType; options: Record<string, unknown> }
export interface PanelPage { id: string; name: string; icon: string; enabled: boolean; widgets: Widget[] }
export interface PanelConfig { version: 1; pages: PanelPage[] }
export interface WidgetSpec { type: WidgetType; name: string; group: string; description: string; w: number; h: number; minW: number; minH: number }
export interface PageTemplate { id: string; name: string; icon: string; widgets: Widget[] }

export function overlaps(a: Rect, b: Rect): boolean
export function inGrid(r: Rect): boolean
/** Why `rect` cannot be the place of widget `id` on `page` (ignoring that widget itself), or null. */
export function placementError(page: PanelPage, id: string, rect: Rect, spec: WidgetSpec): 'grid' | 'min' | 'overlap' | null
/** Row-major first free top-left for a w×h rect, or null when the page is full. */
export function firstFree(page: PanelPage, w: number, h: number): { x: number; y: number } | null
export function moveWidget(page: PanelPage, id: string, x: number, y: number, specs: WidgetSpec[]): PanelPage   // unchanged page when refused
export function resizeWidget(page: PanelPage, id: string, w: number, h: number, specs: WidgetSpec[]): PanelPage
export function addWidget(page: PanelPage, spec: WidgetSpec, taken: Set<string>): PanelPage | null   // null: no room, or second deck
export function removeWidget(page: PanelPage, id: string): PanelPage
export function duplicateWidget(page: PanelPage, id: string, specs: WidgetSpec[], taken: Set<string>): PanelPage | null
export function uniqueId(base: string, taken: Set<string>): string            // "clock", "clock-2", …
export function allIds(panel: PanelConfig): Set<string>
export function pageFromTemplate(t: PageTemplate, taken: Set<string>): PanelPage
export function cellFromPoint(px: number, py: number, frame: { width: number; height: number }): { x: number; y: number }
// panelApi.ts
export const getPanel, savePanel, widgetCatalog, panelTemplates, previewData   // thin invoke wrappers
```

- [ ] **Step 1: Failing tests** (`panel.test.ts`):

```ts
it('move_refuses_overlap', () => { /* a at (0,0,6,3), b at (6,0,6,3): moveWidget(b → x 3) returns the same page object */ })
it('move_refuses_leaving_the_grid', () => { /* x 7 for a 6-wide widget */ })
it('resize_refuses_below_min', () => { /* media min 4×2: resize to 3×2 refused; 4×2 accepted */ })
it('firstFree scans row-major and returns null when full', () => {})
it('addWidget uses the default size, a unique id and refuses a second deck', () => {})
it('duplicateWidget copies options and lands on the first free spot', () => {})
it('cellFromPoint clamps to 0..11 / 0..5', () => {})
it('uniqueId counts from 2', () => { expect(uniqueId('clock', new Set(['clock', 'clock-2']))).toBe('clock-3') })
```
- [ ] **Step 2–4:** FAIL → implement (pure, immutable) → PASS.
- [ ] **Step 5:** Commit `feat(ui): thư viện lưới và chỉnh sửa trang widget`.

### Task C4: Preview widgets

**Files:**
- Create: `src/lib/format.ts`, `src/lib/format.test.ts`, `src/components/widgets/{WidgetCard,Sparkline,Bar,index}.tsx`, and one file per type: `ClockWidget, WorldClockWidget, CountdownWidget, CalendarWidget, WeatherWidget, TodoWidget, NoteWidget, BatteryWidget, MetricWidget, ChartWidget, MemoryWidget, ProcessesWidget, MediaWidget, DeckWidget`

**Interfaces:**
- Consumes: Task C3 types; `preview_data` shape (Task C1); `iconDataUrl` (existing).
- Produces:

```ts
export interface PreviewData { agentName: string; stats: StatsSnapshot | null; history: StatsPoint[]; weather: WeatherMessage | null;
  todos: Todo[]; media: MediaMessage | null; procs: ProcsMessage | null; phoneBattery: { pct: number; charging: boolean } | null;
  deck: DeckConfig | null; now: number }
export function WidgetPreview(props: { widget: Widget; data: PreviewData }): JSX.Element   // switch on widget.type; unknown → empty card with the type name
// format.ts — same rules as android slides/Format.kt, so preview and phone agree
export function fmtRate(bps: number | null): string        // "—", "850 B/s", "251 KB/s", "5.7 MB/s"
export function fmtGb(usedMb: number | null, totalMb: number | null): string   // "21.8 / 64 GB"
export function fmtTemp(c: number | null): string          // "53°C" | "—"
export function fmtCountdown(targetMs: number, nowMs: number): string   // "12d 4h", "3h 05m", "4:59", "Done"
export function fmtDuration(ms: number): string            // "2:51"
export function zoneTime(tz: string, nowMs: number, hour12: boolean): string | null   // null for an unknown zone
```
Each widget fills its cell (`container-type: size`; font sizes in `cqh`/`cqw`) so it scales with the cell like the phone does. Content per type is spec §4; look per spec §6.1: coloured uppercase label top-left, big light number, small muted unit, sparkline flush to the card's bottom edge. `DeckWidget` draws the home deck page as a grid of mini buttons (bg colour, face thumb via existing `FaceThumb`, label). `MediaWidget` extrapolates position from `positionMs`, `at` and `now`. Phone-only values: `BatteryWidget` and the clock status line use `phoneBattery` or "—"; latency is always "—" in the preview.

- [ ] **Step 1: Failing tests** (`format.test.ts`):

```ts
expect(fmtRate(null)).toBe('—'); expect(fmtRate(850)).toBe('850 B/s'); expect(fmtRate(251_000)).toBe('251 KB/s'); expect(fmtRate(5_700_000)).toBe('5.7 MB/s')
expect(fmtCountdown(t0 + 12*DAY + 4*HOUR, t0)).toBe('12d 4h'); expect(fmtCountdown(t0 + 3*HOUR + 5*MIN, t0)).toBe('3h 05m')
expect(fmtCountdown(t0 + 4*MIN + 59_000, t0)).toBe('4:59'); expect(fmtCountdown(t0 - 1, t0)).toBe('Done')
expect(fmtDuration(171_000)).toBe('2:51'); expect(zoneTime('Nope/Zone', t0, false)).toBeNull()
expect(zoneTime('Asia/Ho_Chi_Minh', Date.UTC(2027, 0, 1, 0, 0), false)).toBe('07:00')
```
- [ ] **Step 2–4:** FAIL → implement → `pnpm lint && pnpm test && pnpm build` PASS.
- [ ] **Step 5:** Commit `feat(ui): 14 thành phần xem trước widget`.

### Task C5: Pages editor

**Files:**
- Create: `src/components/pages/{PagesSection,PageList,PageHeader,PhoneCanvas,WidgetInspector,WidgetCatalog,TemplateDialog,PageIcon,options}.tsx`, `src/lib/usePreviewData.ts`
- Modify: `src/App.tsx` (mount `PagesSection` as the first section)

**Interfaces:**
- Consumes: Tasks C1–C4.
- Produces: `<PagesSection onActions={(a: SectionActions) => void} />`; `usePreviewData(active: boolean): PreviewData` (polls `preview_data` every 2000 ms while `active`, ticks `now` every second, loads the deck once).

Behaviour (spec §6.2): state = loaded panel + working copy; `dirty` = deep inequality; Save calls `save_panel`, shows the returned error text in an alert above the canvas on failure, reloads on success; Revert restores the loaded panel.

- `PageList`: rows `n · icon · name · widget count`; HTML5 drag to reorder; selected row highlighted; `New page` opens `TemplateDialog` (Blank + the templates). New page ids via `uniqueId` from the name slug.
- `PageHeader`: icon popover (the 12 `PAGE_ICONS`, drawn in `PageIcon` as inline SVG strokes), name input (max 40), `Shown` toggle (refuses to turn off the last enabled page, with an inline message), ↑ ↓, `Replace with template…`, `Duplicate page`, `Clear`, `Delete page` (confirm dialog; disabled when it is the only page).
- `PhoneCanvas`: a 2:1 frame (max width 960 px) with rounded bezel; widgets absolutely positioned from grid rects with an 8 px gap; pointer-event drag on the body moves, drag on the bottom-right handle resizes; while dragging a ghost outline shows the snapped target, red when `placementError` is non-null; on release the edit applies only when valid. Click selects (accent ring). Keyboard on the selected widget: arrows move by one cell, Shift+arrows resize, Delete removes. Empty cells show a faint dot grid.
- `WidgetInspector`: type name + description, the option form from `options.tsx`, Column/Row/Width/Height number inputs (refused values revert), `Duplicate`, `Remove`.
- `options.tsx`: one form per type — bool → `Toggle`; enums → `Select` (`source`, `sort`, `weekStart`); `title`/`text` → inputs with the spec's max lengths; `target` → `datetime-local`; `zones` → up to 4 rows `{label, tz}` with a `Select` over `Intl.supportedValuesOf('timeZone')`.
- `WidgetCatalog`: search box filtering name/description, groups in spec order (Time, Weather, Personal, Computer, Media, Controls); click adds via `addWidget`; when it returns null show `No room on this page` (or `This page already has a button grid`).

- [ ] **Step 1:** Implement.
- [ ] **Step 2:** `pnpm lint && pnpm test && pnpm build` → PASS.
- [ ] **Step 3:** Browser check in demo mode: add a page from each template; drag the clock onto the media card → refused; resize `media` below 4×2 → refused; add widgets until `No room`; rename, reorder, disable, delete a page; Save then Revert; reload keeps saved state (demo memory). No console errors. Screenshot the Home and System pages next to the spec's reference look.
- [ ] **Step 4:** Commit `feat(ui): trình chỉnh trang widget kéo-thả có xem trước`.

---

# Phase D — Android

All paths below are under `android/app/src/main/java/io/github/rickymta/deckstudio/` (tests under `src/test/java/...`).

### Task D1: Protocol messages

**Files:**
- Modify: `protocol/Messages.kt`, `net/DeckConnection.kt`; tests `protocol/FixturesTest.kt`, `net/DeckConnectionTest.kt`

**Interfaces:**
- Produces:

```kotlin
data class Subscribe(val stats: Boolean, val procs: Boolean = false) : ClientMessage
data class MediaCmd(val cmd: String) : ClientMessage                      // "playPause" | "next" | "prev"
data class WidgetDef(val id: String, val type: String, val x: Int, val y: Int, val w: Int, val h: Int, val options: JsonObject = JsonObject(emptyMap()))
data class PanelPage(val id: String, val name: String, val widgets: List<WidgetDef>)
data class Panel(val pages: List<PanelPage>) : ServerMessage
data class ProcEntry(val name: String, val cpuPct: Float, val memMB: Long)
data class Procs(val byCpu: List<ProcEntry>, val byMem: List<ProcEntry>) : ServerMessage
data class Media(val none: Boolean = false, val app: String = "", val title: String = "", val artist: String = "", val album: String = "",
    val playing: Boolean = false, val positionMs: Long = 0, val durationMs: Long = 0, val at: Long = 0, val art: String? = null) : ServerMessage
// DeckConnection
fun subscribe(stats: Boolean, procs: Boolean): Boolean
fun mediaCmd(cmd: String): Boolean
interface Listener { fun onPanel(m: Panel) {}; fun onProcs(m: Procs) {}; fun onMedia(m: Media) {} }
```
`Slides` stays decodable and is ignored by the activity.

- [ ] **Step 1: Failing tests:** the five new fixtures + updated `client.subscribe.json` decode/encode to the same JSON; `server.panel.json` → 2 pages, first widget `clock` with `options["seconds"] == true`; `server.mediaNone.json` → `Media(none = true)`; `DeckConnectionTest`: a `panel` frame reaches `onPanel`.
- [ ] **Step 2–4:** FAIL → implement → `./gradlew test` PASS.
- [ ] **Step 5:** Commit `feat(android): message panel, procs, media`.

### Task D2: Panel pages, grid, data hub, deck widget, activity rewire

**Files:**
- Create: `panel/PanelGrid.kt`, `panel/PanelModel.kt`, `panel/PanelData.kt`, `panel/Subscriptions.kt`, `panel/WidgetView.kt`, `panel/PanelPageView.kt`, `panel/WidgetFactory.kt`, `panel/widgets/DeckWidget.kt`, `panel/widgets/PlaceholderWidget.kt`; tests `panel/PanelGridTest.kt`, `PanelModelTest.kt`, `SubscriptionsTest.kt`
- Modify: `DeckActivity.kt`, `slides/DashTheme.kt` (colours → Global Constraints, `CARD_RADIUS_DP = 20f`), `slides/SlidePager.kt` (background), `slides/DashView.kt` (`u()` scales from the view's own size against a 200 × 100 dp reference cell)

**Interfaces:**
- Produces:

```kotlin
object PanelGrid {
    const val COLS = 12; const val ROWS = 6
    /** Pixel rect of a widget in a page area of widthPx × heightPx: 10 dp outer margin, 8 dp gap, 18 dp bottom strip for the dots. */
    fun rect(x: Int, y: Int, w: Int, h: Int, widthPx: Int, heightPx: Int, density: Float): android.graphics.Rect
}
object PanelModel {
    /** Pages to show: the agent's, minus widgets that leave the grid or overlap an earlier one. Empty input → [defaults]. */
    fun sanitize(pages: List<PanelPage>): List<PanelPage>
    /** System / Deck / Planner, used until (or unless) the agent sends `panel`. */
    val defaults: List<PanelPage>
    /** The page to show after the list changed: `wanted` if present, else `current` if present, else the first. */
    fun pick(wanted: String?, current: String?, ids: List<String>): String
}
object Subscriptions {
    data class Want(val stats: Boolean, val procs: Boolean)
    /** stats for metric/chart/memory, procs for processes; nothing while paused or without a page. */
    fun want(page: PanelPage?, paused: Boolean): Want
}
class PanelData {            // main-thread holder; widgets read it in onDraw
    var agentName: String?; var latencyMs: Long?; var battery: Pair<Int, Boolean>?
    var stats: Stats?; val buffer: StatsBuffer; var weather: Weather?; var todos: List<Todo>
    var procs: Procs?; var media: Media?; var mediaReceivedAt: Long
    fun listen(kinds: Set<Kind>, onChange: () -> Unit): () -> Unit      // returns the unsubscribe
    fun changed(kind: Kind)
    enum class Kind { STATUS, STATS, WEATHER, TODOS, PROCS, MEDIA, CLOCK }
    fun clear()                                                          // on reconnect
}
abstract class WidgetView(context: Context, val def: WidgetDef, val data: PanelData) : DashView(context) {
    protected open val kinds: Set<PanelData.Kind> = emptySet()           // invalidate on these
    protected fun drawCard(c: Canvas)                                    // card fill + 1 dp border, radius 20 dp
    protected fun label(c: Canvas, text: String, color: Int)             // uppercase, letter-spaced, bold, top-left
}
class PanelPageView(context: Context, val page: PanelPage, factory: WidgetFactory) : ViewGroup(context)
class WidgetFactory(val data: PanelData, val actions: Actions, val icons: IconCache<Bitmap>) {
    interface Actions { fun todoSet(id: String, done: Boolean); fun mediaCmd(cmd: String)
        fun press(id: String, page: String?); fun release(id: String, page: String?); fun cancel(id: String, page: String?); fun setLevel(id: String, page: String?, v: Int) }
    fun create(context: Context, def: WidgetDef): View                   // unknown type → PlaceholderWidget
    val deckViews: List<DeckGridView>                                    // every live deck grid, for layout/state fan-out
}
```
`DeckActivity`: the pager's ids are page ids and its views are `PanelPageView`s (rebuilt only when `sanitize(pages)` differs from what is shown); `onLayout`/`onState` fan out to every `factory.deckViews`; `onSwipeStart` cancels every deck view; `isHolding` is true when any deck view reports `holdingBlocksSwipe()`; `cancelAll` on pause/close reaches every deck view; subscriptions follow `Subscriptions.want(currentPage, paused)` and are re-sent only when the pair changes; the remembered page key in prefs stays `slide` (value is now a page id). A one-second ticker (running only while resumed) fires `PanelData.changed(CLOCK)`. Battery intents and latency feed `PanelData` (`STATUS`). The connection overlay (reconnecting / rejected / pair again) keeps its behaviour and texts and takes the new colours (bg `#07080C` at 90 % alpha, text `#F1F3F7`, buttons on card `#12141B` with the `#23262F` border). `DetailsSlide`/`AgendaSlide` are no longer referenced after Task D4; until then keep the build green by leaving them in place unused.

- [ ] **Step 1: Failing JVM tests**

```kotlin
@Test fun full_grid_widget_fills_the_area_minus_margins() { /* rect(0,0,12,6, 800,400, 1f) == Rect(10,10,790,372) */ }
@Test fun neighbours_are_8dp_apart_and_share_edges_with_no_rounding_gap() { /* rect(0..5).right + 8 == rect(6..).left, for widths 799..803 */ }
@Test fun sanitize_drops_off_grid_and_overlapping_widgets_and_keeps_order() {}
@Test fun empty_panel_gives_the_three_default_pages() { /* ids: system, deck, planner */ }
@Test fun page_removed_falls_back_to_first() { assertEquals("a", PanelModel.pick("gone", "gone", listOf("a", "b"))) }
@Test fun want_follows_the_widgets_on_the_page() {
    // page with metric → Want(true,false); with processes → Want(false,true); both → (true,true); paused → (false,false); null → (false,false)
}
@Test fun swipe_rules_reach_every_deck_view() { /* two fake deck handles in the factory: cancelForSwipe hits both; one holding → isHolding true */ }
```
- [ ] **Step 2–4:** FAIL → implement → `./gradlew test lint assembleDebug` PASS.
- [ ] **Step 5:** Commit `feat(android): trang widget native, lưới 12×6 và widget nút bấm`.

### Task D3: Time and personal widgets

**Files:**
- Create: `panel/widgets/{ClockWidget,WorldClockWidget,CountdownWidget,CalendarWidget,WeatherWidget,TodoWidget,NoteWidget,BatteryWidget}.kt`, `panel/TimeText.kt`; tests `panel/TimeTextTest.kt`
- Modify: `panel/WidgetFactory.kt`

**Interfaces:**
- Consumes: Task D2; existing `AgendaLogic`, `CalendarMonth`, `WeatherIcons`, `BatteryChip`, `Format`.
- Produces:

```kotlin
object TimeText {
    fun countdown(targetMs: Long, nowMs: Long): String                  // "12d 4h", "3h 05m", "4:59", "Done" — same cases as format.test.ts
    fun parseTarget(s: String, zone: java.util.TimeZone): Long?         // "YYYY-MM-DDTHH:MM" in `zone`; null when malformed or ""
    fun zoneTime(tz: String, nowMs: Long, hour12: Boolean): String?     // null when tz is not in TimeZone.getAvailableIDs()
    fun clock(nowMs: Long, zone: java.util.TimeZone, hour12: Boolean): Pair<String, String>   // "20:31" to "00" (seconds)
}
```
Content per spec §4. `ClockWidget` status line: `● {agentName} · {latency} ms · {battery}%` (parts without data are left out). `TodoWidget` reuses the tap-to-tick, scrolling and optimistic-tick logic now in `AgendaSlide` (move it, with `AgendaLogic`); `showDone=false` hides done items. `CalendarWidget` honours `weekStart`. `WeatherWidget` shows the 5-day row only when `forecast` and `def.h >= 3`. `CountdownWidget` with an unset/malformed target shows the title and "—".

- [ ] **Step 1: Failing tests** (`TimeTextTest`): the four `countdown` cases; `parseTarget("2027-01-01T07:00", UTC) == 1798786800000`; `parseTarget("", UTC) == null`; `zoneTime("Asia/Ho_Chi_Minh", utcMidnight, false) == "07:00"`; `zoneTime("Nope/Zone", …) == null`; `clock(…, hour12 = true)` for 20:31:05 → `"8:31" to "05"`.
- [ ] **Step 2–4:** FAIL → implement → `./gradlew test lint assembleDebug` PASS.
- [ ] **Step 5:** Commit `feat(android): widget đồng hồ, lịch, thời tiết, việc, ghi chú, pin`.

### Task D4: Computer and media widgets, remove the old slides

**Files:**
- Create: `panel/widgets/{MetricWidget,ChartWidget,MemoryWidget,ProcessesWidget,MediaWidget}.kt`, `panel/MediaModel.kt`; tests `panel/MediaModelTest.kt`
- Modify: `panel/WidgetFactory.kt`, `slides/Format.kt` (+ test) if a formatter is missing
- Delete: `slides/DetailsSlide.kt`, `slides/AgendaSlide.kt` (and tests that only cover them)

**Interfaces:**
- Produces:

```kotlin
object MediaModel {
    data class View(val nothing: Boolean, val title: String, val subtitle: String, val app: String,
        val positionMs: Long, val durationMs: Long, val progress: Float?, val playing: Boolean, val art: String?)
    /** `subtitle` = "artist · album" (either part may be missing). Position advances by (nowMs - receivedAt) while playing, capped at duration; progress null when duration is 0. */
    fun view(m: Media?, receivedAt: Long, nowMs: Long): View
    fun time(ms: Long): String                                            // "2:51"
    /** Which transport button a tap at (x, y) hits, for a button row centred at cx with spacing gap: "prev" | "playPause" | "next" | null. */
    fun hit(x: Float, y: Float, cx: Float, cy: Float, gap: Float, radius: Float): String?
}
```
`MetricWidget`: sources and looks per spec §4/§6.1 (label colour by source; `net` shows down as the big number and `↑ up` as the sub line; `ram` shows used GB and `/ total GB`; temps colour by `DashTheme.tempColor`); sparkline from `PanelData.buffer` over the last 10 min when `chart`. `ChartWidget`: 60 min series, name right-aligned, a chip with temperature · power; `net` draws down (amber, filled) and up (blue). `MemoryWidget`: RAM, VRAM, then up to 4 disks. `ProcessesWidget`: rows `name … cpu% … mem`, as many as fit, list chosen by `sort`. `MediaWidget`: art (via `IconCache`, fallback: a note glyph on a media-tinted square), app name in media colour, title, subtitle, progress bar with times, three buttons; taps call `Actions.mediaCmd`; redraws on the `CLOCK` tick while playing.

- [ ] **Step 1: Failing tests** (`MediaModelTest`): `media_model_none` (null and `none=true` → `nothing`, title "Nothing playing"); position extrapolates while playing and not while paused; capped at duration; `progress == null` for duration 0; `time(171_000) == "2:51"`; `hit` returns the three ids and null between/outside.
- [ ] **Step 2–4:** FAIL → implement → delete the old slides → `./gradlew test lint assembleDebug` PASS.
- [ ] **Step 5:** Emulator/device check if one is available (`adb devices`): pair with `pnpm tauri dev`, walk the five template pages, edit a page on the desktop and watch the phone update. Record what ran in the verification file (Task E1). Commit `feat(android): widget thông số, tiến trình, bài đang phát; bỏ slide cũ`.

---

# Phase E — Docs

### Task E1: README, roadmap, verification record

**Files:**
- Create: `docs/verification/2026-12-24-widget-pages.md`
- Modify: `README.md`, `docs/roadmap.md`

- [ ] **Step 1:** `README.md`: replace the "Dashboard (slides)" section with "Pages and widgets" (the widget table, templates, `panel.json` rules, the browser demo mode `pnpm dev`), update the status line and the desktop tab names; keep every other section accurate (Buttons → section name, Dashboard tab → Planner).
- [ ] **Step 2:** `docs/roadmap.md`: add a "Trang widget (đợt 1)" entry with its status and the list of what wave 1 does not do (spec §2).
- [ ] **Step 3:** `docs/verification/2026-12-24-widget-pages.md` in the format of `docs/verification/2026-12-22-actions-pack.md`: automated results (test counts per suite), each manual case as PASS or NOT RUN with the reason (real phone, real Windows media session, macOS/Linux).
- [ ] **Step 4:** Run the full check list from Global Constraints one last time; commit `docs: trang widget đợt 1 — README, lộ trình, kết quả kiểm thử`.
