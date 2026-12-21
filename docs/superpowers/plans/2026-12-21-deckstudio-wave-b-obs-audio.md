# DeckStudio Đợt B — OBS, nút hai trạng thái, âm lượng/mic tổng Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Điều khiển OBS (scene, ghi, phát trực tiếp, mute nguồn, ẩn/hiện nguồn) và âm thanh hệ thống (thanh trượt âm lượng, mute loa, tắt mic) từ điện thoại. Nút sáng/mờ theo trạng thái thật, đổi theo cả khi người dùng thao tác trên máy tính.

**Architecture:**
- **Agent:**
  - `ObsClient` (obs-websocket v5 trên `tokio-tungstenite`) và `SystemAudioWatcher` (đọc crate mới `deckstudio-audio` mỗi 500 ms) cùng ghi vào một `LiveHub`.
  - Mỗi phiên tính trạng thái hiển thị của các nút trên trang đang xem. Khi có thay đổi, phiên gửi `state`, chỉ gồm các nút đã đổi.
  - Dispatcher có thêm hành động `obs`, hành động `system` và message `setLevel`.
- **Desktop:** phần cài đặt OBS (mật khẩu lưu trong kho bí mật của hệ điều hành), form `obs`/`system`, phần chỉnh trạng thái nút, mẫu mới.
- **Android:**
  - nhận `state`;
  - vẽ `on` / `unavailable` / mặt khi bật;
  - nút `slider` mở thanh trượt phủ cả hàng.

**Tech Stack:** Rust: `tokio-tungstenite` (đã có), `sha2` + `base64` (đã có), `keyring`, `windows` (chỉ trong `deckstudio-audio`, chỉ trên Windows). React/vitest. Kotlin Canvas.

**Spec:**
- [docs/superpowers/specs/2026-12-21-deckstudio-button-editor-design.md](../specs/2026-12-21-deckstudio-button-editor-design.md) — các phần ghi "đợt B";
- [docs/superpowers/specs/2026-12-21-deckstudio-system-audio-design.md](../specs/2026-12-21-deckstudio-system-audio-design.md) — âm lượng/mic.

## Global Constraints

- **Hệ điều hành:**
  - Windows là chính; mọi kiểm thử tay ưu tiên Windows. macOS dùng được. Linux: âm thanh hệ thống báo không hỗ trợ.
  - Android minSdk 21, không AndroidX.
- **Rust:**
  - `rust-version = "1.90"`, mọi crate mới phải thoả (kiểm bằng `cargo metadata`, không gói nào > 1.90); clippy `-D warnings`.
  - `unsafe_code = "forbid"` ở mọi crate, **trừ** `deckstudio-audio`: crate này đặt `deny`, cho phép `#[allow(unsafe_code)]` cục bộ chỉ trong module Windows, mỗi khối có `// SAFETY:`.
- **Giao thức:** `PROTOCOL_VERSION = 2`; message mới chỉ trong pha mã hoá; điện thoại bỏ qua `type` lạ.
- **OBS:**
  - obs-websocket v5, mặc định `ws://127.0.0.1:4455`; xác thực theo tài liệu v5;
  - tự nối lại sau 2 s, 4 s, 8 s, … tối đa 30 s;
  - nghe `RecordStateChanged`, `StreamStateChanged`, `CurrentProgramSceneChanged`, `InputMuteStateChanged`, `SceneItemEnableStateChanged`.
- **Mật khẩu OBS:**
  - lưu trong kho bí mật của hệ điều hành (Keychain, Credential Manager) qua `keyring`, **không** lưu trong `deck.json` hay `obs.json`;
  - không có kho bí mật thì lưu file riêng quyền 0600 và UI hiện cảnh báo;
  - **không bao giờ** ghi vào log, gửi xuống điện thoại, hay trả về UI (UI chỉ biết "đã đặt mật khẩu: có/không").
- **Trạng thái hiển thị:**
  - OBS chưa kết nối: mọi nút có hành động `obs` (hoặc `state.source` bắt đầu bằng `obs.`) là `unavailable`, `on=false`, bấm không làm gì.
  - Không có thiết bị âm thanh: nút `system` là `unavailable`.
- **Màu:** Văn phòng `#1F2937`; Stream `#3B1F4F`; nút ghi hình khi đang bật `#B91C1C`.
- **Chuỗi UI** bằng tiếng Anh; tông tối hiện có.
- **Commit:**
  - message tiếng Việt kiểu conventional như `git log`;
  - stage file tường minh, không commit `.superpowers/`;
  - trailer `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>` (implementer).
- **Môi trường thử:** không đụng emulator-5554 hay cổng 8787 của người dùng; thử bằng cổng 8788 và AVD `deck36` cổng 5556.

## Mô hình chung (mọi task dùng đúng các tên này)

**`deck.json` (Rust `deck.rs`, TS `deck.ts`, camelCase trên dây):**
- **Hành động `obs`:** `ActionDef::Obs { op: ObsOp, scene: Option<String>, source: Option<String> }`. `ObsOp` có các giá trị:
  - `setScene` — cần `scene`;
  - `toggleRecord`;
  - `toggleStream`;
  - `toggleMute` — cần `source` (tên input);
  - `toggleSource` — cần `scene` và `source`.
- **Hành động `system`:** `ActionDef::System { op: SystemOp }`, với `SystemOp` là `volume`, `mute` hoặc `micMute`.
- **Chế độ nút:** `ButtonMode` thêm `slider`. `slider` ⇔ `system{op:volume}`; `mute`/`micMute` dùng `tap`.
- **Trạng thái nút:** `ButtonDef.state: Option<StateDef>`, thay cho `Option<serde_json::Value>`. Deck cũ có `null` vẫn đọc được.
  - `StateDef { source: Option<String>, on_face: Option<Face>, on_bg: Option<String>, on_label: Option<String> }`.
- **Ruling P1 — nguồn trạng thái ngầm định.** Trạng thái lấy từ hành động, `state.source` chỉ dùng để ghi đè:
  - `toggleRecord` → `obs.recording`;
  - `toggleStream` → `obs.streaming`;
  - `setScene` → `obs.scene:<scene>`;
  - `toggleMute` → `obs.sourceMuted:<source>`;
  - `toggleSource` → nguồn đó hiện trong scene;
  - `system.mute` → loa đang mute; `system.micMute` → mic đang tắt; `system.volume` → `level`.
  - `state.source` tường minh nhận đúng dạng spec (`obs.recording`, `obs.streaming`, `obs.sourceMuted:<name>`, `obs.scene:<name>`), cho phép ví dụ một nút `hotkey` sáng khi OBS đang ghi.

**Giao thức (Rust `protocol.rs`, Kotlin `Messages.kt`):**
- `ButtonMode::Slider` (`"slider"`).
- `ButtonView.level: Option<u8>` (bỏ qua khi `None`).
- `ServerMessage::State { buttons: Vec<ButtonState> }` (`type:"state"`), với `ButtonState { id, on: bool, unavailable: bool, level: Option<u8>, face: Option<FaceView>, bg: Option<String>, label: Option<String> }`. `face`/`bg`/`label` chỉ có khi nút đang `on` và `state` có mặt, màu, nhãn khi bật. Khi về `off`, agent gửi lại giá trị gốc.
- `ClientMessage::SetLevel { button_id: String, page_id: Option<String>, value: u8 }` (`type:"setLevel"`, value 0–100).

**Trạng thái sống (`crates/deckstudio-core/src/live.rs`):**
```rust
pub struct ObsSnapshot { pub connected: bool, pub recording: bool, pub streaming: bool, pub scene: Option<String>,
                         pub muted: HashMap<String, bool>, pub visible: HashMap<(String, String), bool> }
pub struct AudioSnapshot { pub available: bool, pub volume: u8, pub muted: bool, pub mic_muted: bool }
pub struct LiveSnapshot { pub obs: ObsSnapshot, pub audio: AudioSnapshot }
pub struct LiveHub { /* tokio::sync::watch<LiveSnapshot> */ }
impl LiveHub { pub fn new() -> Self; pub fn subscribe(&self) -> watch::Receiver<LiveSnapshot>;
               pub fn update_obs(&self, f: impl FnOnce(&mut ObsSnapshot)); pub fn update_audio(&self, a: AudioSnapshot);
               pub fn snapshot(&self) -> LiveSnapshot }
pub struct LiveView { pub on: bool, pub unavailable: bool, pub level: Option<u8>,
                      pub face: Option<Face>, pub bg: Option<String>, pub label: Option<String> }
pub fn live_view(b: &ButtonDef, s: &LiveSnapshot) -> LiveView   // thuần
```

## Review Focus

1. **Mật khẩu OBS** đi vào log (`Debug` của struct cấu hình, lỗi xác thực), vào message lỗi trả về UI, hoặc xuống điện thoại → phải không bao giờ. Test ở Task 4 và Task 7.
2. **OBS tắt rồi bật lại** khi agent đang chạy → nút mờ ngay, tự nối lại, trạng thái đầy đủ lại (gồm mute/visible của các nguồn trong deck) mà không cần lưu deck. Test ở Task 4.
3. **Kéo thanh trượt rồi mất mạng / đổi `layout` giữa chừng** → không đổi slide, âm lượng dừng ở giá trị cuối đã gửi, không có `setLevel` của trang cũ được áp. Test ở Task 5 (bỏ qua lệch trang) và Task 9.
4. **Tên scene/nguồn có ký tự lạ** (dấu `:`, `/`, Unicode, khoảng trắng) hoặc đổi tên trong OBS sau khi lưu deck → không panic, nút chỉ `off`; `obs.sourceMuted:<name>` tách ở dấu `:` **đầu tiên**. Test ở Task 2 và Task 4.
5. **Máy không có loa/mic, hoặc thiết bị mặc định đổi** (cắm tai nghe) → không sập, nút `unavailable` hoặc theo thiết bị mới ở lần đọc kế. Test ở Task 3 (lỗi từ backend giả → `available=false`) và Task 6.

---

### Task 1: Giao thức — `state`, `setLevel`, `slider`, `level`

**Files:** Modify `crates/deckstudio-core/src/protocol.rs`, `crates/deckstudio-core/tests/fixtures.rs` (tên test fixture hiện có), `protocol/fixtures/*` (sinh lại). Android **không** sửa ở task này: bộ test Android đỏ từ đây tới Task 9 (tiền lệ R2 của đợt A).

**Interfaces — Produces:** các kiểu trong mục "Giao thức" ở trên.

- [ ] **Step 1: Test** (`tests/protocol.rs` hoặc file test protocol hiện có):
  - `state_round_trips_with_optional_fields_omitted` — `level`/`face`/`bg`/`label` `None` thì không có khoá trên JSON;
  - `set_level_decodes_with_and_without_page_id`;
  - `slider_mode_serialises_as_slider`;
  - `button_view_level_defaults_to_none`.

  Fixture mới: `state.json`, `setLevel.json`, và `layout` có một nút `slider` kèm `level`. Cập nhật số đếm trong test fixture.
- [ ] **Step 2–4:** FAIL → cài → `cargo test --workspace` PASS (Android đỏ là chủ ý).
- [ ] **Step 5: Commit** `feat(protocol): message state, setLevel, chế độ slider`.

### Task 2: Mô hình deck — `obs`, `system`, `slider`, `StateDef`, `live_view`

**Files:** Modify `crates/deckstudio-core/src/deck.rs`, `crates/deckstudio-core/src/lib.rs`. Create `crates/deckstudio-core/src/live.rs`, `crates/deckstudio-core/tests/live.rs`. Modify `tests/deck.rs`.

**Interfaces:**
- Consumes: `ButtonMode::Slider`, `ButtonView.level` (Task 1).
- Produces:
  - `ActionDef::{Obs, System}`, `ObsOp`, `SystemOp`, `StateDef`;
  - `LiveHub`, `LiveSnapshot`, `ObsSnapshot`, `AudioSnapshot`, `LiveView`, `live_view` như mục "Mô hình chung";
  - `DeckConfig::to_layout(&self, page_id, icon_hash, live: &LiveSnapshot)` điền `on`, `unavailable`, `level` và mặt/màu/nhãn khi bật;
  - `pub fn state_message(deck: &DeckConfig, page_id: &str, icon_hash, old: &LiveSnapshot, new: &LiveSnapshot) -> Option<ServerMessage>` — chỉ các nút trên trang có `LiveView` đổi; không có thì `None`.
- **Validate** (lỗi mới trong `DeckError`, thông điệp tiếng Anh nêu tên nút):
  - `slider` mà action không phải `system.volume` → `SliderNeedsVolume`;
  - `system.volume` mà mode khác `slider` → lỗi tương tự;
  - `obs` thiếu trường theo op → `ObsMissingField { button, field }`;
  - `state.source` không đúng 4 dạng spec → `BadStateSource`;
  - `onBg` phải là `#RRGGBB`; `onFace` theo luật face hiện có.
- **Tách nguồn:** `obs.sourceMuted:<name>` và `obs.scene:<name>` tách ở dấu `:` **đầu tiên**; tên được phép có `:`.

- [ ] **Step 1: Test:**
  - `deck`:
    - `obs_actions_require_their_fields` (mỗi op);
    - `slider_only_with_system_volume` (cả hai chiều);
    - `state_source_forms` (4 dạng hợp lệ, 3 dạng sai);
    - `scene_name_with_colon_is_kept` (`obs.scene:Cam: 1` → `Cam: 1`);
    - `old_deck_with_null_state_still_loads`.
  - `live`:
    - `record_button_on_when_recording_and_uses_on_bg`;
    - `obs_buttons_unavailable_when_disconnected`;
    - `hotkey_with_obs_state_source_lights_up`;
    - `volume_slider_carries_level`;
    - `mute_on_when_muted`;
    - `audio_unavailable_marks_system_buttons`;
    - `state_message_contains_only_changed_buttons`;
    - `state_message_restores_base_face_when_turning_off`.
- [ ] **Step 2–4:** FAIL → cài → `cargo test --workspace` PASS. Sửa nơi gọi `to_layout` hiện có (truyền `&LiveSnapshot::default()` tạm thời ở chỗ chưa có hub).
- [ ] **Step 5: Commit** `feat(core): hành động obs/system, slider, trạng thái nút và live_view`.

### Task 3: Crate `deckstudio-audio`

**Files:** Create `crates/deckstudio-audio/{Cargo.toml,src/lib.rs,src/windows.rs,src/macos.rs,tests/audio.rs}`. Modify root `Cargo.toml` (members, `[workspace.dependencies]` theo thứ tự chữ cái). Crate này **không** dùng `[lints] workspace = true` cho `unsafe_code`: đặt `unsafe_code = "deny"` riêng, các lint khác giữ như workspace.

**Interfaces — Produces:**
```rust
pub trait AudioControl: Send + Sync {
    fn volume(&self) -> Result<u8, AudioError>; fn set_volume(&self, v: u8) -> Result<(), AudioError>;
    fn muted(&self) -> Result<bool, AudioError>; fn set_muted(&self, m: bool) -> Result<(), AudioError>;
    fn mic_muted(&self) -> Result<bool, AudioError>; fn set_mic_muted(&self, m: bool) -> Result<(), AudioError>;
}
pub enum AudioError { Unsupported, NoDevice, Backend(String) }   // thiserror, Display tiếng Anh
pub struct SystemAudio;  impl SystemAudio { pub fn new() -> Self }  impl AudioControl for SystemAudio
pub struct FakeAudio { /* Mutex state + fail switch */ }  // pub để core và src-tauri dùng trong test
```
- **Windows:**
  - crate `windows` với tính năng tối thiểu;
  - một luồng riêng `CoInitializeEx(COINIT_MULTITHREADED)`, nhận lệnh qua kênh, trả lời qua kênh, chờ tối đa 2 s rồi `Backend("timeout")`;
  - mỗi lệnh lấy lại thiết bị mặc định, để đổi tai nghe được phản ánh;
  - loa: `eRender`/`eConsole`;
  - mic: `eCapture` cho cả `eConsole` và `eCommunications`. Đọc: mic tắt khi thiết bị `eConsole` mute. Đặt: cả hai thiết bị, bỏ trùng nếu cùng id;
  - âm lượng là scalar 0.0–1.0 ↔ 0–100, làm tròn;
  - không có thiết bị (`ERROR_NOT_FOUND` / `E_NOTFOUND`) → `NoDevice`.
- **macOS:** `osascript -e` như spec. Tắt mic: nhớ input volume trước đó trong struct (mặc định 75 nếu không biết). Đọc mic tắt ⇔ input volume == 0.
- **Linux/khác:** `Unsupported`.

- [ ] **Step 1: Test** `tests/audio.rs`:
  - `fake_round_trips_and_can_fail` (FakeAudio);
  - `#[ignore] real_audio_reads_and_restores_volume` — đọc, đặt v±1, đọc lại, đặt về cũ; tương tự mute.
  - Chạy test `#[ignore]` một lần trên Mac này và ghi kết quả. Không đổi trạng thái mic thật trên Mac nếu không khôi phục được.
- [ ] **Step 2:** `cargo build --target x86_64-pc-windows-msvc -p deckstudio-audio`:
  - nếu target đã cài thì build kiểm tra phần Windows;
  - nếu chưa: thử `rustup target add` (là cài target chuẩn của Rust, được phép). Không được thì ghi rõ trong report là phần Windows chưa biên dịch;
  - `cargo clippy` cho target đó nếu build được.
- [ ] **Step 3–4:** cài → `cargo test --workspace` PASS; MSRV của `windows` ≤ 1.90 (ghi bằng chứng).
- [ ] **Step 5: Commit** `feat(audio): crate điều khiển âm lượng/mute/mic hệ thống`.

### Task 4: `ObsClient` (obs-websocket v5) và cài đặt OBS

**Files:** Create `crates/deckstudio-core/src/obs.rs`, `crates/deckstudio-core/src/obs_settings.rs`, `crates/deckstudio-core/tests/obs.rs` (kèm máy chủ obs-websocket giả trong test).

**Interfaces — Produces:**
```rust
pub struct ObsSettings { pub enabled: bool, pub host: String, pub port: u16 }   // obs.json; Default: false, "127.0.0.1", 4455
pub trait SecretStore: Send + Sync { fn get(&self) -> Result<Option<String>, String>; fn set(&self, p: Option<&str>) -> Result<(), String>; fn is_fallback(&self) -> bool; }
pub struct ObsSettingsStore { /* persist::write_atomic, obs.json */ }
impl ObsSettingsStore { pub fn load_or_create(path: PathBuf) -> Result<Self, ...>; pub fn get(&self) -> ObsSettings; pub fn save(&self, s: ObsSettings) -> Result<(), ...>; pub fn subscribe(&self) -> broadcast::Receiver<()> }
pub enum ObsCommand { SetScene(String), ToggleRecord, ToggleStream, ToggleMute(String), ToggleSource { scene: String, source: String } }
pub struct ObsLists { pub scenes: Vec<String>, pub inputs: Vec<String>, pub items: Vec<(String, String)> }  // (scene, source)
pub struct ObsClient;  // chạy task nền
impl ObsClient {
    pub fn spawn(settings: Arc<ObsSettingsStore>, secrets: Arc<dyn SecretStore>, hub: Arc<LiveHub>, watched: watch::Receiver<Watched>) -> Arc<Self>;
    pub async fn command(&self, c: ObsCommand) -> Result<(), ObsError>;   // chưa kết nối → ObsError::NotConnected
    pub async fn lists(&self) -> Result<ObsLists, ObsError>;
    pub async fn test(settings: &ObsSettings, password: Option<&str>) -> Result<String /* obs version */, ObsError>;
    pub fn status(&self) -> watch::Receiver<ObsStatus>;   // Disabled | Connecting | Connected | AuthFailed | Unreachable(String)
}
pub struct Watched { pub muted: BTreeSet<String>, pub visible: BTreeSet<(String, String)> }  // nguồn deck đang dùng; tính từ DeckConfig
pub fn watched_from(deck: &DeckConfig) -> Watched
```
- **Bắt tay:**
  - nhận `Hello` (op 0), gửi `Identify` (op 1) với `rpcVersion: 1`;
  - `eventSubscriptions` = Scenes (1<<2) | Inputs (1<<3) | Outputs (1<<6) | SceneItems (1<<7). Kiểm số bit với tài liệu v5 và ghi nguồn trong report;
  - có `authentication` thì `auth = base64(sha256(base64(sha256(password + salt)) + challenge))`;
  - chờ `Identified` (op 2).
- **Sau khi kết nối:**
  - lấy đủ trạng thái: `GetRecordStatus`, `GetStreamStatus`, `GetCurrentProgramScene`, `GetInputMute` cho mỗi nguồn trong `watched.muted`, `GetSceneItemId` + `GetSceneItemEnabled` cho mỗi cặp trong `watched.visible` (lỗi từng mục thì bỏ qua mục đó);
  - rồi `hub.update_obs(connected=true, …)`;
  - khi `watched` đổi thì lấy lại phần còn thiếu.
- **Request:** op 6, `requestId` tăng dần; response op 7; timeout 5 s.
- **Event:** op 5, cập nhật hub. `SceneItemEnableStateChanged` có `sceneItemId`, nên giữ bảng `(scene, id) → source`.
- **Mất kết nối, lỗi, đổi settings:**
  - `connected=false`, xoá trạng thái cũ;
  - nối lại sau 2, 4, 8, 16, 30, 30… s;
  - đổi settings hoặc mật khẩu thì nối lại ngay, bộ đếm về 0;
  - `enabled=false` thì không nối, `status=Disabled`.
- **Mật khẩu:** chỉ đọc từ `SecretStore` lúc nối.
  - `ObsSettings` không chứa mật khẩu.
  - Mọi lỗi/log thay mật khẩu bằng `***`; không `Debug` nào in nó.
  - `AuthFailed` không kèm chi tiết từ server có thể chứa input.
- **`SecretStore` dự phòng** (`FileSecretStore`, trong core):
  - file `obs.secret` quyền 0600 trên Unix;
  - trên Windows ghi file trong thư mục cấu hình của người dùng;
  - `is_fallback() = true`.

- [ ] **Step 1: Test** (máy chủ giả trên `127.0.0.1:0` bằng `tokio-tungstenite` server):
  - `identifies_without_auth`;
  - `identifies_with_auth_using_v5_formula` (vector tự tính trong test bằng công thức);
  - `wrong_password_reports_auth_failed`;
  - `initial_state_fetched_after_identify`;
  - `events_update_hub` (cả 5 loại event);
  - `disconnect_marks_unavailable_and_reconnects` (backoff rút ngắn qua tham số thời gian tiêm được);
  - `command_when_disconnected_is_not_connected_error`;
  - `commands_send_expected_requests` (5 lệnh → tên request + `requestData` đúng);
  - `lists_returns_scenes_inputs_items`;
  - `password_never_in_logs_or_errors` (bắt `tracing` bằng subscriber test, chuỗi mật khẩu không xuất hiện; `format!("{:?}")` của settings và lỗi không chứa nó);
  - `settings_change_reconnects`;
  - `weird_names_round_trip` (tên có `:`, `/`, Unicode).
- [ ] **Step 2–4:** FAIL → cài → `cargo test --workspace` PASS.
- [ ] **Step 5: Commit** `feat(core): ObsClient obs-websocket v5, cài đặt OBS và kho mật khẩu`.

### Task 5: Dispatcher — `obs`, `system`, `setLevel`

**Files:** Modify `crates/deckstudio-core/src/dispatcher.rs`, `crates/deckstudio-core/src/server/session.rs`, `crates/deckstudio-core/src/server.rs`, `tests/dispatcher.rs`, `tests/server.rs`.

**Interfaces:**
- Consumes: Task 2–4.
- Produces:
  - `trait ObsControl: Send + Sync { fn command(&self, c: ObsCommand) -> Result<(), String>; }`. Bản thật gói `ObsClient`, gọi qua `Handle::block_on` **từ luồng blocking** (dispatcher đã chạy trên `spawn_blocking`). Bản giả ghi lại lệnh.
  - `Dispatcher::new(..., obs: Arc<dyn ObsControl>, audio: Arc<dyn AudioControl>, hub: Arc<LiveHub>)`.
  - `Dispatcher::set_level(&self, s: &mut DeviceSession, page_id: Option<&str>, button_id: &str, value: u8) -> Result<(), DispatchError>`.
  - `AgentState::new(...)` nhận thêm `hub`, `obs`, `audio`.
- **Luật:**
  - `release` của nút `obs` → lệnh tương ứng. Nếu `hub.snapshot().obs.connected == false` thì không làm gì, trả `Ok`.
  - `system.mute` / `micMute` → đảo theo giá trị đọc **ngay lúc bấm** từ `audio`, rồi đẩy `AudioSnapshot` mới vào hub ngay (không chờ lần đọc 500 ms).
  - `setLevel`:
    - lệch trang → bỏ qua;
    - nút không tồn tại → `UnknownButton`;
    - nút không phải `slider` → `BadMessage`;
    - đúng thì `set_volume(min(value,100))` và cập nhật hub.
  - Nút `unavailable` theo `live_view` → `press`/`release` không chạy gì.
  - Lỗi `obs`/`system` → log chi tiết, gửi điện thoại thông điệp chung (`"The action failed on the computer"`), như đợt A.
  - `setLevel` đi cùng hàng đợi đầu vào có thứ tự của phiên (cùng giới hạn 64), chạy trên `spawn_blocking`.
- [ ] **Step 1: Test:**
  - `obs_record_button_sends_toggle_record`;
  - `obs_button_does_nothing_when_disconnected`;
  - `mute_toggles_from_current_value`;
  - `mic_mute_toggles`;
  - `set_level_sets_volume`;
  - `set_level_on_stale_page_is_ignored`;
  - `set_level_on_tap_button_is_bad_message`;
  - `set_level_on_unknown_button_is_unknown_button`;
  - `obs_error_reports_generic_text` (server);
  - `set_level_over_the_wire` (server).
- [ ] **Step 2–4:** FAIL → cài → `cargo test --workspace` PASS.
- [ ] **Step 5: Commit** `feat(core): dispatcher cho obs, âm thanh hệ thống và setLevel`.

### Task 6: Đẩy trạng thái — `SystemAudioWatcher`, `state` theo phiên, nối vào app

**Files:** Create `crates/deckstudio-core/src/audio_watch.rs`. Modify `server/session.rs`, `server.rs`, `src-tauri/src/lib.rs` (mở `ObsSettingsStore`, `KeyringSecretStore` — impl `SecretStore` bằng crate `keyring`, dự phòng `FileSecretStore`; `ObsClient::spawn`; `SystemAudioWatcher`), `src-tauri/Cargo.toml`. Tests: `tests/server.rs`, `tests/audio_watch.rs`.

**Interfaces — Produces:**
- `SystemAudioWatcher::spawn(audio: Arc<dyn AudioControl>, hub: Arc<LiveHub>, every: Duration) -> JoinHandle`:
  - đọc trên `spawn_blocking` mỗi `every` (500 ms trong app);
  - lỗi `NoDevice`/`Unsupported`/`Backend` → `available=false`;
  - chỉ `update_audio` khi giá trị đổi.
- **Phiên:**
  - subscribe `hub`;
  - mỗi lần đổi, so `LiveSnapshot` cũ/mới bằng `state_message` cho trang đang xem, có thì gửi;
  - `layout` luôn dùng snapshot hiện tại;
  - gom thay đổi dồn dập: tối đa 1 `state` mỗi 50 ms mỗi phiên.
- **`watched_from(deck)`:** cập nhật cho `ObsClient` mỗi khi `DeckStore` đổi.
- **`keyring`:**
  - crate mới phải ≤ 1.90 và dùng backend gốc: Windows Credential Manager, macOS Keychain;
  - service `"DeckStudio"`, user `"obs"`;
  - `keyring` báo lỗi nền tảng → dùng `FileSecretStore` và `is_fallback() = true`.
- [ ] **Step 1: Test:**
  - `watcher_publishes_only_on_change`;
  - `watcher_marks_unavailable_on_error`;
  - `session_receives_state_when_hub_changes` (server, chỉ nút trang hiện tại);
  - `no_state_for_buttons_on_other_pages`;
  - `layout_after_save_reflects_live_state`;
  - `state_bursts_are_coalesced`.
- [ ] **Step 2–4:** FAIL → cài → `cargo test --workspace`, `cargo build -p deckstudio-desktop` PASS.
- [ ] **Step 5: Commit** `feat: đẩy trạng thái OBS/âm thanh tới điện thoại, nối ObsClient vào app`.

### Task 7: Desktop — lệnh OBS/âm thanh và mẫu mới

**Files:** Create `src-tauri/src/obs_cmd.rs`. Modify `src-tauri/src/lib.rs`, `src-tauri/src/deck_cmd.rs` (`run_action` cho `obs`/`system`), `crates/deckstudio-core/assets/presets.json`, `crates/deckstudio-core/src/presets.rs`, tests.

**Interfaces — Produces** (Tauri, camelCase):
- `get_obs_settings() -> {enabled, host, port, hasPassword: bool, passwordFallback: bool}`.
- `save_obs_settings({enabled, host, port})`.
- `set_obs_password({password: string | null})`: `null` = xoá. Mật khẩu không bao giờ được trả về.
- `test_obs({enabled, host, port, password?: string})` → `{ok: true, version}` hoặc `{ok: false, error}`. Nếu `password` vắng thì dùng mật khẩu đã lưu.
- `obs_lists() -> {scenes, inputs, items: [{scene, source}]}`. Chưa kết nối thì lỗi `"OBS is not connected"`.
- `audio_status() -> {available, volume, muted, micMuted}`.
- Sự kiện:
  - `"obs-status"`: `{state: "disabled"|"connecting"|"connected"|"authFailed"|"unreachable", detail?}`, `detail` không chứa mật khẩu;
  - `"audio-status"`: mỗi khi hub audio đổi.
- `save_deck`: thêm kiểm tra như Task 2 (đã nằm trong `validate`).

**Mẫu** (`presets.json`), id mới:
- **Stream, OBS** — `face` dùng icon có sẵn, `bg` `#3B1F4F`:
  - `obs-record`: `toggleRecord`, mặt `record`, `state.onBg = "#B91C1C"`, `onLabel = "REC"`;
  - `obs-stream`: `toggleStream`, mặt `stream`, `onBg = "#B91C1C"`, `onLabel = "LIVE"`;
  - `obs-scene`: `setScene`, `scene: ""` (mẫu rỗng, UI bắt chọn), mặt `scene`;
  - `obs-mute-source`: `toggleMute`, `source: ""`, mặt `mic`, `state.onFace = builtin mic-off`;
  - `obs-toggle-source`: `toggleSource`, `scene: ""`, `source: ""`, mặt `eye`.
- **Âm thanh hệ thống:**
  - `system-volume`: `system.volume`, mode `slider`, mặt `volume-up`, nhóm `stream`;
  - `system-mute`: `system.mute`, mặt `mute`, trong **cả hai nhóm**. Thêm trường `groups` hoặc nhân bản id `system-mute-office`, chọn cách ít đụng code;
  - `system-mic-mute`: `system.micMute`, mặt `mic`, `state.onFace = builtin mic-off`, cả hai nhóm.
- **Xoá** mẫu `mic-mute` cũ (phím `meta+alt+k`).
- **Mẫu rỗng:** cập nhật test `only_play_sound_is_an_unfinished_template` thành danh sách mẫu rỗng cho phép: `play-sound`, `obs-scene`, `obs-mute-source`, `obs-toggle-source`. `save_deck` từ chối `obs` có trường rỗng (`ObsMissingField`).

- [ ] **Step 1: Test:**
  - `presets_all_valid_for_each_os` (mẫu rỗng điền giá trị giả);
  - `old_mic_mute_preset_is_gone`;
  - `system_presets_available_on_windows_and_macos`;
  - `obs_settings_never_return_password`;
  - `test_obs_uses_stored_password_when_absent` (máy chủ giả của Task 4);
  - `run_action_obs_and_system` (bản giả).
- [ ] **Step 2–4:** FAIL → cài → `cargo test --workspace`, `cargo build -p deckstudio-desktop` PASS.
- [ ] **Step 5: Commit** `feat(desktop): lệnh OBS, trạng thái âm thanh, mẫu OBS và âm lượng/mic`.

### Task 8: Desktop UI — cài đặt OBS, form `obs`/`system`, trạng thái nút

**Files:** Create `src/components/buttons/{ObsSettings,StateEditor,AudioStatus}.tsx`, `src/lib/obsApi.ts`. Modify `src/lib/deck.ts` (+ test), `src/components/buttons/{ActionForm,Inspector,ButtonsPanel,PresetLibrary}.tsx`.

- **Cài đặt OBS:**
  - nằm trong tab Buttons, nút "OBS…" mở bảng gập ở đầu tab;
  - gồm địa chỉ, cổng, bật/tắt, ô mật khẩu (luôn để trống, placeholder "Saved" nếu `hasPassword`), "Clear password", "Test" (hiện version hoặc lỗi), trạng thái kết nối sống từ `obs-status`;
  - `passwordFallback` thì hiện cảnh báo `role="alert"`: "No system keychain — the OBS password is stored in a private file".
- **ActionForm:**
  - `obs`: chọn op, rồi chọn scene/nguồn từ `obs_lists()` (dropdown). Chưa kết nối thì ô nhập tay kèm ghi chú;
  - `system`: chọn op. Chọn `volume` thì mode thành `slider` và bị khoá; đổi khỏi `volume` thì mode về `tap`;
  - trên Linux: ghi chú "Not supported on this OS".
- **StateEditor:**
  - nguồn trạng thái: "Automatic (from the action)" hoặc 4 dạng spec, với ô tên;
  - mặt, màu nền, nhãn khi bật (tuỳ chọn);
  - xem trước nút ở trạng thái on/off.
- **AudioStatus:** dải nhỏ hiện volume %, mute, mic từ `audio-status`.
- **`validateDeck`:** thêm đúng các luật Task 2, cùng thông điệp.
- [ ] **Step 1: Test** `deck.test.ts`:
  - `slider ⇔ system.volume`;
  - `obs missing field per op`;
  - `state source forms` (kể cả tên có `:`);
  - `onBg hex`;
  - `obs-scene template blocks save until scene chosen`;
  - test thuần cho map op → trường bắt buộc.
- [ ] **Step 2–4:** FAIL → cài → `pnpm lint && pnpm test && pnpm build` PASS.
- [ ] **Step 5: Commit** `feat(ui): cài đặt OBS, form obs/system, chỉnh trạng thái nút`.

### Task 9: Android — `state`, `on`/`unavailable`, thanh trượt

**Files:** Modify `protocol/Messages.kt`, `net/DeckConnection.kt` (`setLevel(buttonId, pageId, value)`, `Listener.onState`), `ui/DeckGridView.kt`, `ui/FaceRenderer.kt`, `ui/TouchTracker.kt`, `slides/SwipeDecider.kt` hoặc nơi quyết định vuốt, `DeckActivity.kt`. Create `ui/SliderLogic.kt`, tests `SliderLogicTest.kt`, cập nhật `FixturesTest`, `FaceRendererTest`, `TouchTrackerTest`.

**Interfaces — Produces:**
```kotlin
object SliderLogic {
  fun valueAt(x: Float, left: Float, width: Float): Int            // kẹp 0..100, làm tròn
  class Throttle(val minIntervalMs: Long = 50, val now: () -> Long) { fun offer(v: Int): Int?; fun flush(): Int? }  // 20 Hz + giá trị cuối
  class Hold(val graceMs: Long = 1500, val now: () -> Long) { fun dragging(): Unit; fun released(): Unit; fun acceptRemote(): Boolean }  // "không lùi lại"
}
```
- **Messages:**
  - `ButtonMode` có `slider`; giá trị lạ → `tap` (deserializer mặc định);
  - `ButtonView.level: Int? = null`;
  - `State(buttons: List<ButtonState>)`;
  - `SetLevel(buttonId, pageId?, value)`.
- **Nhận `state`:**
  - cập nhật `on`/`unavailable`/`level`/`face`/`bg`/`label` của nút cùng id trong layout đang hiện rồi vẽ lại;
  - id không có trong layout thì bỏ qua;
  - `level` của nút đang kéo chỉ áp khi `Hold.acceptRemote()`.
- **Vẽ:**
  - `on` có viền sáng 3dp (đã có), dùng `bg`/`face`/`label` từ `state`;
  - `unavailable` mờ (đã có), chạm không gửi gì;
  - `slider`: thanh mức mảnh ở đáy và số %.
- **Thanh trượt:**
  - chạm nút `slider` thì mở thanh phủ cả hàng của nút đó (hình chữ nhật hàng trong `GridGeometry`);
  - chạm không di chuyển thì chỉ mở; kéo ngang thì `valueAt` → `Throttle.offer` → `setLevel`;
  - nhấc tay → `flush`;
  - khi mở: chạm trong hàng điều khiển thanh; chạm ngoài hàng thì đóng thanh và chạm đó không bấm nút;
  - 1,5 s không chạm thì đóng;
  - đang kéo thì vuốt ngang **không** đổi slide (giống `isHolding`);
  - nhận `layout` mới thì `flush` rồi đóng.
- [ ] **Step 1: Test:**
  - `SliderLogicTest`: `valueAtClampsAndRounds`, `throttleEmitsAt20HzAndFlushesLast`, `holdRejectsRemoteWhileDraggingAndForGrace`;
  - `FixturesTest` xanh lại (fixture mới, số đếm);
  - `unknownModeDecodesAsTap`;
  - `stateMessageUpdatesOnlyMatchingIds`;
  - `FaceRendererTest` cho mặt khi bật;
  - `TouchTrackerTest`: `sliderDragBlocksSlideSwipe`, `touchOutsideOpenSliderRowClosesWithoutPress`, `layoutChangeFlushesAndCloses`;
  - `DeckConnectionTest`: `setLevelEncodesPageId`.
- [ ] **Step 2–4:** FAIL → cài → `./gradlew test lint assembleDebug` PASS.
- [ ] **Step 5: Commit** `feat(android): trạng thái nút, thanh trượt âm lượng, setLevel`.

### Task 10: Kiểm đầu-cuối và tài liệu

**Files:** Create `docs/verification/2026-12-21-wave-b.md`. Modify `docs/roadmap.md`, `README.md`.

- [ ] **Step 1:** Đủ kiểm tra như đợt A, cộng thêm:
  - `cargo build --target x86_64-pc-windows-msvc -p deckstudio-audio` (nếu target có);
  - MSRV ≤ 1.90.
- [ ] **Step 2:** Harness tạm, không commit. Dùng server thật (cổng 8788), **máy chủ obs-websocket giả** (của test Task 4, chạy riêng) và `FakeAudio`; emulator `deck36` cổng 5556. Các ca:
  1. nút Record mờ khi OBS giả tắt;
  2. bật OBS giả thì nút sáng/tắt theo `RecordStateChanged` do harness phát;
  3. bấm Record trên điện thoại thì OBS giả nhận `ToggleRecord`;
  4. đổi scene từ "OBS" (harness phát event) thì nút scene sáng;
  5. thanh trượt: kéo trên emulator (`adb shell input swipe` trong hàng), `FakeAudio` nhận dãy `set_volume` và giá trị cuối, slide không đổi;
  6. mute: bấm trên điện thoại thì nút sáng; đổi `FakeAudio` từ harness thì nút đổi trong 1 s;
  7. lưu deck khi đang kéo thì thanh đóng, không `setLevel` lệch trang được áp.

  Chụp màn hình làm bằng chứng.
- [ ] **Step 3:** Tài liệu kiểm thử theo mẫu `docs/verification/2026-12-21-button-editor.md`. Ghi NOT RUN:
  - OBS thật;
  - âm thanh thật trên Windows (Core Audio), tắt mic thấy trong Teams/Zoom;
  - keyring Windows;
  - thiết bị thật;
  - UI desktop trên app thật.
- [ ] **Step 4:** Roadmap: đợt B xong. README: cài đặt OBS (bật WebSocket server trong OBS → Tools → WebSocket Server Settings, nhập mật khẩu), các nút âm lượng/mic, `obs.json`, mật khẩu trong kho bí mật.
- [ ] **Step 5: Commit** `docs: kiểm thử và trạng thái đợt B (OBS, âm lượng/mic)`.
