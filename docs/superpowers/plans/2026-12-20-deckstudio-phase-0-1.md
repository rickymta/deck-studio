# DeckStudio Giai đoạn 0–1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Dựng khung monorepo DeckStudio và chạy được đường ống tối thiểu: bấm nút trên điện thoại Android 5+ → agent Windows giả lập phím tắt / gõ chữ, có chế độ `tap` và `hold`, đo được độ trễ.

**Architecture:** Agent Rust (crate `deckstudio-core` chứa giao thức, mô hình bố cục, bộ điều phối, server WebSocket axum; crate `deckstudio-input` giả lập phím bằng `enigo`) chạy trong vỏ Tauri 2 có một trang trạng thái React. App Android Kotlin thuần (không AndroidX) kết nối bằng OkHttp WebSocket, vẽ lưới nút bằng một custom View. `protocol/fixtures/*.json` là hợp đồng chung, test ở cả hai phía.

**Tech Stack:** Rust 2024 (rustc hiện có 1.100), Tauri 2, axum 0.8 (`ws`), tokio, enigo, React 19 + Vite + Tailwind 4 + vitest (pnpm 9, Node 22); Kotlin + AGP, OkHttp 4.12.x, kotlinx-serialization-json, JUnit 4, OkHttp MockWebServer.

**Spec:** [docs/superpowers/specs/2026-12-20-deckstudio-design.md](../specs/2026-12-20-deckstudio-design.md) · Lộ trình: [docs/roadmap.md](../../roadmap.md)

## Global Constraints

- Android: `minSdk 21`, `compileSdk`/`targetSdk` = 36 (bản cao nhất SDK máy dev đang có). Mọi thư viện ghim ở bản còn hỗ trợ API 21, khai báo trong `android/gradle/libs.versions.toml`.
- Android **không dùng AndroidX** ở giai đoạn này (dùng `android.app.Activity`, theme `@android:style/Theme.Material.NoActionBar.Fullscreen`) để tránh hoàn toàn vấn đề thư viện nâng minSdk.
- Không phụ thuộc Google Play Services.
- Rust: Cargo workspace, `edition = "2024"`, `rust-version = "1.90"`, `license = "MIT"`, `[workspace.lints.rust] unsafe_code = "forbid"`, clippy `all = warn`, `rustfmt.toml` giống CurlStudio (`max_width = 100`).
- Cổng mặc định của agent: `8787`, đổi được bằng biến môi trường `DECKSTUDIO_PORT`.
- Giao thức: JSON qua WebSocket tại `GET /ws`, trường phân loại `type`, tên trường camelCase, `PROTOCOL_VERSION = 1`.
- Giai đoạn 1 **chưa có bảo mật**: agent chỉ chạy khi dev, không có hành động `command`. Server bind `0.0.0.0`; việc thu hẹp về interface LAN + loopback (như thiết kế mục 6) làm ở giai đoạn 2.
- Kiểu serde trong Rust dùng `#[serde(rename_all = "camelCase")]` cho mọi struct đi qua giao thức (`LayoutMessage`, `ButtonView`, `Screen`).
- Định danh: Tauri `identifier = "dev.deckstudio.desktop"`, Android `applicationId`/`namespace = "io.github.rickymta.deckstudio"`, Vite dev port `1460`.
- Chuỗi giao diện viết bằng tiếng Anh ở giai đoạn này (quyết định của Claude, đa ngôn ngữ để sau).
- Mỗi lần tải thứ gì ngoài gói npm/cargo/Gradle thông thường (bản phân phối Gradle, system image Android) phải **hỏi người dùng trước**.

## Review Focus

1. **Ngón tay trượt khỏi nút hoặc bấm nhiều ngón**: `release` phải đi về đúng nút đã `press`, không dò lại vị trí lúc nhấc tay. Test ở Task 10 (`TouchTracker`).
2. **Mất kết nối khi đang giữ nút `hold`**: agent thả mọi phím đang giữ, không kẹt phím. Test ở Task 4 (`release_all`) và Task 5 (`dropping_connection_releases_held_keys`).
3. **Message hỏng, nút không tồn tại, `type` lạ**: agent trả `error` và giữ kết nối, không gõ gì; app bỏ qua `type` lạ. Test ở Task 5 và Task 9.
4. **Cổng 8787 đã bị chiếm**: agent hiện lỗi rõ trên cửa sổ trạng thái thay vì im lặng. Test ở Task 5 (`bind_reports_port_in_use`) và Task 7 (`endpoints` rỗng khi có lỗi).
5. **Chữ tiếng Việt có dấu**: hành động `text` gõ đúng từng ký tự. Test ở Task 4 (`tap_text_types_exact_unicode`), kiểm tay ở Task 13.

---

## Cấu trúc file

```
deck-studio/
├─ Cargo.toml, rustfmt.toml, .editorconfig
├─ crates/deckstudio-core/
│  ├─ Cargo.toml
│  ├─ src/lib.rs          re-export các module
│  ├─ src/protocol.rs     ClientMessage, ServerMessage, LayoutMessage, ErrorCode, PROTOCOL_VERSION
│  ├─ src/keys.rs         Key, Chord, parse_chord
│  ├─ src/layout.rs       Page, ButtonConfig, ButtonMode, Action, default_page, validate
│  ├─ src/input.rs        InputBackend, InputError, InputEvent, RecordingBackend
│  ├─ src/dispatcher.rs   Dispatcher, DeviceSession, DispatchError
│  ├─ src/server.rs       AgentState, bind, serve, router
│  └─ tests/{fixtures.rs, keys.rs, layout.rs, dispatcher.rs, server.rs}
├─ crates/deckstudio-input/
│  ├─ src/lib.rs          EnigoBackend, map_key
│  └─ examples/type_hello.rs
├─ src-tauri/             main.rs, lib.rs, tauri.conf.json, capabilities/, icons/, build.rs
├─ src/                   main.tsx, App.tsx, index.css, lib/serverInfo.ts(+ .test.ts)
├─ package.json, vite.config.ts, tsconfig*.json, eslint.config.js, .prettierrc.json, index.html, app-icon.svg
├─ android/
│  ├─ settings.gradle.kts, build.gradle.kts, gradle.properties, gradlew(.bat), gradle/
│  └─ app/
│     ├─ build.gradle.kts
│     └─ src/main/java/io/github/rickymta/deckstudio/
│        ├─ protocol/Messages.kt
│        ├─ net/DeckConnection.kt
│        ├─ ui/GridGeometry.kt, ui/TouchTracker.kt, ui/DeckGridView.kt
│        ├─ ConnectActivity.kt, DeckActivity.kt, DeviceIdentity.kt
│        └─ (res/, AndroidManifest.xml)
├─ protocol/PROTOCOL.md, protocol/fixtures/*.json
└─ .github/workflows/ci.yml
```

---

### Task 1: Workspace Rust + kiểu giao thức + fixtures

**Files:**
- Create: `Cargo.toml`, `rustfmt.toml`, `.editorconfig`, `crates/deckstudio-core/Cargo.toml`, `crates/deckstudio-core/src/lib.rs`, `crates/deckstudio-core/src/protocol.rs`
- Create: `protocol/PROTOCOL.md`, `protocol/fixtures/` (8 file bên dưới)
- Test: `crates/deckstudio-core/tests/fixtures.rs`

**Interfaces:**
- Produces (`deckstudio_core::protocol`):
  - `pub const PROTOCOL_VERSION: u32 = 1;`
  - `#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")] pub enum ClientMessage { Hello { protocol: u32, device_id: String, app_version: String, screen: Screen }, Press { button_id: String }, Release { button_id: String }, Ping { t: u64 } }`
  - `pub struct Screen { pub width: u32, pub height: u32 }`
  - `pub enum ServerMessage { Welcome { agent_name: String, agent_version: String }, Layout(LayoutMessage), Pong { t: u64 }, Error { code: ErrorCode, message: String } }` (cùng thuộc tính serde)
  - `pub struct LayoutMessage { pub page_id: String, pub rows: u8, pub cols: u8, pub buttons: Vec<ButtonView> }`
  - `pub struct ButtonView { pub id: String, pub slot: u16, pub label: String, pub bg: String, pub fg: String }`
  - `#[serde(rename_all = "camelCase")] pub enum ErrorCode { UnsupportedProtocol, HelloRequired, BadMessage, UnknownButton }`
  - Tất cả derive `Debug, Clone, PartialEq, Serialize, Deserialize`.

Workspace dependencies khai báo tập trung (bản mới nhất trên crates.io cùng major): `serde` (derive), `serde_json`, `thiserror 2`, `tokio` (macros, rt-multi-thread, net, sync, time), `axum 0.8` (`ws`), `futures-util`, `tracing`, `enigo`, `tokio-tungstenite` (chỉ dev-dependency), `local-ip-address`, `gethostname`. Profile và lints chép từ CurlStudio.

Nội dung fixtures (mỗi file một message, đúng nguyên văn):

| File | JSON |
|---|---|
| `client.hello.json` | `{"type":"hello","protocol":1,"deviceId":"7d9f3c2e-1b4a-4c8e-9f00-2a6b5d1e3c47","appVersion":"0.1.0","screen":{"width":1280,"height":720}}` |
| `client.press.json` | `{"type":"press","buttonId":"copy"}` |
| `client.release.json` | `{"type":"release","buttonId":"copy"}` |
| `client.ping.json` | `{"type":"ping","t":1734700000123}` |
| `server.welcome.json` | `{"type":"welcome","agentName":"DESKTOP-DEV","agentVersion":"0.1.0"}` |
| `server.layout.json` | `{"type":"layout","pageId":"main","rows":3,"cols":5,"buttons":[{"id":"copy","slot":0,"label":"Copy","bg":"#1F2937","fg":"#FFFFFF"},{"id":"ptt","slot":5,"label":"Talk","bg":"#B91C1C","fg":"#FFFFFF"}]}` |
| `server.pong.json` | `{"type":"pong","t":1734700000123}` |
| `server.error.json` | `{"type":"error","code":"unknownButton","message":"No button 'abc'"}` |

`PROTOCOL.md`: bảng message, luồng `hello → welcome → layout → press/release/ping`, quy tắc `slot` (0-based, theo hàng, `slot < rows*cols`), ping do điện thoại gửi, `t` là đồng hồ của bên gửi tính bằng ms và được trả lại nguyên vẹn.

- [ ] **Step 1: Viết test fixtures**

```rust
#[test]
fn every_fixture_round_trips() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../protocol/fixtures");
    let mut seen = 0;
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let original: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        let again = if name.starts_with("client.") {
            serde_json::to_value(serde_json::from_value::<ClientMessage>(original.clone()).unwrap())
        } else if name.starts_with("server.") {
            serde_json::to_value(serde_json::from_value::<ServerMessage>(original.clone()).unwrap())
        } else {
            panic!("{name}: fixture must start with client. or server.")
        }
        .unwrap();
        assert_eq!(again, original, "{name}");
        seen += 1;
    }
    assert_eq!(seen, 8);
}
```

- [ ] **Step 2: Chạy `cargo test -p deckstudio-core --test fixtures`** — Expected: FAIL (biên dịch lỗi, chưa có `protocol`).
- [ ] **Step 3: Viết workspace, crate core, `protocol.rs`, fixtures và `PROTOCOL.md`** theo Interfaces ở trên.
- [ ] **Step 4: Chạy `cargo test -p deckstudio-core --test fixtures`** — Expected: PASS. Chạy thêm `cargo fmt --check` và `cargo clippy --workspace -- -D warnings` sạch.
- [ ] **Step 5: Commit** `feat(core): giao thức v1 và fixtures dùng chung`

---

### Task 2: Phím và tổ hợp phím

**Files:**
- Create: `crates/deckstudio-core/src/keys.rs`
- Test: `crates/deckstudio-core/tests/keys.rs`

**Interfaces:**
- Produces (`deckstudio_core::keys`):
  - `pub enum Key { Ctrl, Shift, Alt, Meta, Char(char), F(u8), Enter, Escape, Tab, Space, Backspace, Delete, Up, Down, Left, Right, Home, End, PageUp, PageDown }` (`Debug, Clone, Copy, PartialEq, Eq, Hash`)
  - `pub struct Chord { pub modifiers: Vec<Key>, pub key: Key }` (`Debug, Clone, PartialEq, Eq`)
  - `pub fn parse_chord(s: &str) -> Result<Chord, ChordError>`; `ChordError` dùng `thiserror`, message chứa chuỗi gốc.

Quy tắc: tách theo `+`, bỏ khoảng trắng, không phân biệt hoa thường. Mọi phần trừ phần cuối phải là modifier: `ctrl|control`, `shift`, `alt`, `meta|win|cmd`. Modifier không được lặp. Phần cuối: modifier, `f1`–`f24`, `enter|return`, `esc|escape`, `tab`, `space`, `backspace`, `delete|del`, `up|down|left|right`, `home|end|pageup|pagedown`, hoặc đúng một ký tự (chữ cái được hạ về chữ thường).

- [ ] **Step 1: Viết test**

```rust
#[test] fn parses_modifiers_and_key() {
    assert_eq!(parse_chord("Ctrl+Shift+M").unwrap(),
        Chord { modifiers: vec![Key::Ctrl, Key::Shift], key: Key::Char('m') });
}
#[test] fn accepts_aliases() {
    assert_eq!(parse_chord("control + win + d").unwrap(),
        Chord { modifiers: vec![Key::Ctrl, Key::Meta], key: Key::Char('d') });
    assert_eq!(parse_chord("cmd+alt+F13").unwrap(),
        Chord { modifiers: vec![Key::Meta, Key::Alt], key: Key::F(13) });
}
#[test] fn named_keys() {
    for (s, k) in [("enter", Key::Enter), ("esc", Key::Escape), ("pageup", Key::PageUp),
                   ("left", Key::Left), ("space", Key::Space), ("f24", Key::F(24))] {
        assert_eq!(parse_chord(s).unwrap(), Chord { modifiers: vec![], key: k }, "{s}");
    }
}
#[test] fn single_modifier_is_the_key() {
    assert_eq!(parse_chord("ctrl").unwrap(), Chord { modifiers: vec![], key: Key::Ctrl });
}
#[test] fn rejects_bad_input() {
    for s in ["", "+", "ctrl+", "ctrl+ctrl+c", "f0", "f25", "ctrl+hello", "c+ctrl"] {
        assert!(parse_chord(s).is_err(), "{s:?} should fail");
    }
}
```

- [ ] **Step 2: Chạy `cargo test -p deckstudio-core --test keys`** — Expected: FAIL.
- [ ] **Step 3: Cài đặt `parse_chord`** theo quy tắc trên.
- [ ] **Step 4: Chạy lại** — Expected: PASS.
- [ ] **Step 5: Commit** `feat(core): phân tích tổ hợp phím`

---

### Task 3: Mô hình bố cục và trang mặc định

**Files:**
- Create: `crates/deckstudio-core/src/layout.rs`
- Test: `crates/deckstudio-core/tests/layout.rs`

**Interfaces:**
- Consumes: `Chord`, `parse_chord` (Task 2); `LayoutMessage`, `ButtonView` (Task 1).
- Produces (`deckstudio_core::layout`):
  - `pub enum ButtonMode { Tap, Hold }`
  - `pub enum Action { Hotkey(Chord), Text(String) }`
  - `pub struct ButtonConfig { pub id: String, pub slot: u16, pub label: String, pub bg: String, pub fg: String, pub mode: ButtonMode, pub action: Action }`
  - `pub struct Page { pub id: String, pub rows: u8, pub cols: u8, pub buttons: Vec<ButtonConfig> }`
  - `impl Page { pub fn validate(&self) -> Result<(), LayoutError>; pub fn button(&self, id: &str) -> Option<&ButtonConfig>; pub fn to_message(&self) -> LayoutMessage }`
  - `pub enum LayoutError { BadSize { rows: u8, cols: u8 }, SlotOutOfRange { id: String }, DuplicateId { id: String }, DuplicateSlot { slot: u16 }, HoldNeedsHotkey { id: String } }`
  - `pub fn default_page() -> Page`

Ràng buộc: `rows`, `cols` trong `1..=8`; `slot < rows*cols`; `id` và `slot` không trùng; `Hold` chỉ đi với `Action::Hotkey`.

`default_page()`: id `main`, 3×5, các nút:

| id | slot | label | bg | mode | action |
|---|---|---|---|---|---|
| copy | 0 | Copy | #1F2937 | Tap | hotkey `ctrl+c` |
| paste | 1 | Paste | #1F2937 | Tap | hotkey `ctrl+v` |
| undo | 2 | Undo | #1F2937 | Tap | hotkey `ctrl+z` |
| desktop | 3 | Desktop | #1E3A8A | Tap | hotkey `meta+d` |
| hello | 4 | Hello | #065F46 | Tap | text `Xin chào từ DeckStudio` |
| ptt | 5 | Talk | #B91C1C | Hold | hotkey `f13` |

`fg` của mọi nút là `#FFFFFF`.

- [ ] **Step 1: Viết test**

```rust
#[test] fn default_page_is_valid() {
    let p = default_page();
    p.validate().unwrap();
    assert_eq!((p.id.as_str(), p.rows, p.cols), ("main", 3, 5));
    assert_eq!(p.button("ptt").unwrap().mode, ButtonMode::Hold);
}
#[test] fn to_message_keeps_slots_and_hides_actions() {
    let p = default_page();
    let m = p.to_message();
    assert_eq!(m.buttons.len(), p.buttons.len());
    assert_eq!(m.buttons[5], ButtonView { id: "ptt".into(), slot: 5, label: "Talk".into(),
        bg: "#B91C1C".into(), fg: "#FFFFFF".into() });
    let v = serde_json::to_value(&m).unwrap();
    assert!(v["buttons"][0].get("action").is_none() && v["buttons"][0].get("mode").is_none());
}
#[test] fn validate_rejects_bad_pages() {
    // dựng từ default_page() rồi sửa một chỗ cho từng trường hợp:
    // rows = 0 → BadSize; rows = 9 → BadSize
    // slot = 15 → SlotOutOfRange { id: "copy" }
    // thêm nút trùng id "copy" ở slot 10 → DuplicateId
    // thêm nút id "x" ở slot 0 → DuplicateSlot { slot: 0 }
    // nút "hello" đổi mode = Hold → HoldNeedsHotkey { id: "hello" }
}
```

(Viết đủ sáu `assert_eq!(p.validate(), Err(...))` như chú thích; `LayoutError` derive `PartialEq`.)

- [ ] **Step 2: Chạy `cargo test -p deckstudio-core --test layout`** — Expected: FAIL.
- [ ] **Step 3: Cài đặt `layout.rs`**.
- [ ] **Step 4: Chạy lại** — Expected: PASS.
- [ ] **Step 5: Commit** `feat(core): mô hình bố cục và trang mặc định`

---

### Task 4: Backend nhập liệu và bộ điều phối

**Files:**
- Create: `crates/deckstudio-core/src/input.rs`, `crates/deckstudio-core/src/dispatcher.rs`
- Test: `crates/deckstudio-core/tests/dispatcher.rs`

**Interfaces:**
- Consumes: `Key`, `Chord` (Task 2); `Page`, `ButtonMode`, `Action` (Task 3).
- Produces:
  - `pub trait InputBackend: Send + Sync { fn key_down(&self, key: Key) -> Result<(), InputError>; fn key_up(&self, key: Key) -> Result<(), InputError>; fn type_text(&self, text: &str) -> Result<(), InputError>; }`
  - `pub enum InputError { Unsupported(Key), Backend(String) }` (thiserror)
  - `pub enum InputEvent { Down(Key), Up(Key), Text(String) }`
  - `#[derive(Default)] pub struct RecordingBackend` (public, không gắn `cfg(test)`) với `pub fn events(&self) -> Vec<InputEvent>`; ghi lại mọi lời gọi vào `Mutex<Vec<InputEvent>>`.
  - `pub struct Dispatcher { .. }` với `pub fn new(page: Arc<Page>, backend: Arc<dyn InputBackend>) -> Self`, `pub fn press(&self, s: &mut DeviceSession, button_id: &str) -> Result<(), DispatchError>`, `pub fn release(&self, s: &mut DeviceSession, button_id: &str) -> Result<(), DispatchError>`, `pub fn release_all(&self, s: &mut DeviceSession)`.
  - `#[derive(Default)] pub struct DeviceSession` (trường private: các nút đang nhấn, các chord đang giữ theo thứ tự nhấn).
  - `pub enum DispatchError { UnknownButton(String), Input(InputError) }`

Hành vi:
- `press`: nút không có → `UnknownButton`. Nút đang nhấn → bỏ qua. `Hold` → `key_down` từng modifier theo thứ tự rồi `key_down(key)`. `Tap` → chỉ ghi nhận.
- `release`: nút không có → `UnknownButton`. Chưa nhấn → bỏ qua. `Hold` → `key_up(key)` rồi `key_up` modifier theo thứ tự ngược. `Tap` + `Hotkey` → down modifier, down key, up key, up modifier ngược. `Tap` + `Text` → `type_text`.
- `release_all`: thả mọi chord đang giữ (như `release` của `Hold`), xoá mọi nút đang nhấn.

- [ ] **Step 1: Viết test** (helper `fn setup() -> (Dispatcher, Arc<RecordingBackend>)` dùng `default_page()`)

```rust
use InputEvent::*;
#[test] fn tap_hotkey_fires_on_release_only() {
    let (d, b) = setup(); let mut s = DeviceSession::default();
    d.press(&mut s, "copy").unwrap();
    assert!(b.events().is_empty());
    d.release(&mut s, "copy").unwrap();
    assert_eq!(b.events(), vec![Down(Key::Ctrl), Down(Key::Char('c')), Up(Key::Char('c')), Up(Key::Ctrl)]);
}
#[test] fn tap_text_types_exact_unicode() {
    let (d, b) = setup(); let mut s = DeviceSession::default();
    d.press(&mut s, "hello").unwrap(); d.release(&mut s, "hello").unwrap();
    assert_eq!(b.events(), vec![Text("Xin chào từ DeckStudio".into())]);
}
#[test] fn hold_keeps_key_down_until_release() {
    let (d, b) = setup(); let mut s = DeviceSession::default();
    d.press(&mut s, "ptt").unwrap();
    assert_eq!(b.events(), vec![Down(Key::F(13))]);
    d.release(&mut s, "ptt").unwrap();
    assert_eq!(b.events(), vec![Down(Key::F(13)), Up(Key::F(13))]);
}
#[test] fn hold_chord_releases_in_reverse_order() {
    // trang tự dựng: nút "mute" Hold, hotkey ctrl+shift+m
    // press → [Down(Ctrl), Down(Shift), Down(Char('m'))]
    // release → thêm [Up(Char('m')), Up(Shift), Up(Ctrl)]
}
#[test] fn stray_and_repeated_events_are_ignored() {
    let (d, b) = setup(); let mut s = DeviceSession::default();
    d.release(&mut s, "copy").unwrap();
    d.press(&mut s, "ptt").unwrap(); d.press(&mut s, "ptt").unwrap();
    assert_eq!(b.events(), vec![Down(Key::F(13))]);
}
#[test] fn unknown_button_is_an_error() {
    let (d, _) = setup(); let mut s = DeviceSession::default();
    assert!(matches!(d.press(&mut s, "nope"), Err(DispatchError::UnknownButton(id)) if id == "nope"));
}
#[test] fn release_all_lets_go_of_held_keys() {
    let (d, b) = setup(); let mut s = DeviceSession::default();
    d.press(&mut s, "ptt").unwrap(); d.press(&mut s, "copy").unwrap();
    d.release_all(&mut s);
    assert_eq!(b.events(), vec![Down(Key::F(13)), Up(Key::F(13))]);
    d.release(&mut s, "ptt").unwrap();
    assert_eq!(b.events().len(), 2);
}
#[test] fn rapid_taps_keep_order() {
    let (d, b) = setup(); let mut s = DeviceSession::default();
    for _ in 0..20 { d.press(&mut s, "undo").unwrap(); d.release(&mut s, "undo").unwrap(); }
    assert_eq!(b.events().len(), 80);
    assert!(b.events().chunks(4).all(|c| c == [Down(Key::Ctrl), Down(Key::Char('z')), Up(Key::Char('z')), Up(Key::Ctrl)]));
}
```

- [ ] **Step 2: Chạy `cargo test -p deckstudio-core --test dispatcher`** — Expected: FAIL.
- [ ] **Step 3: Cài đặt `input.rs` và `dispatcher.rs`**.
- [ ] **Step 4: Chạy lại** — Expected: PASS.
- [ ] **Step 5: Commit** `feat(core): bộ điều phối tap/hold và backend ghi lại`

---

### Task 5: Server WebSocket

**Files:**
- Create: `crates/deckstudio-core/src/server.rs`
- Test: `crates/deckstudio-core/tests/server.rs`

**Interfaces:**
- Consumes: `ClientMessage`, `ServerMessage`, `ErrorCode`, `PROTOCOL_VERSION` (Task 1); `Page` (Task 3); `Dispatcher`, `DeviceSession`, `InputBackend` (Task 4).
- Produces (`deckstudio_core::server`):
  - `#[derive(Clone)] pub struct AgentState` với `pub fn new(page: Arc<Page>, backend: Arc<dyn InputBackend>, agent_name: String, agent_version: String) -> Self`, `pub fn with_hello_timeout(self, d: Duration) -> Self` (mặc định 5 s), `pub fn connected(&self) -> usize`.
  - `pub async fn bind(addr: SocketAddr) -> Result<TcpListener, BindError>`; `BindError::InUse(u16)` hiển thị `"Port {port} is already in use by another application"`, `BindError::Io(std::io::Error)` cho lỗi khác.
  - `pub fn router(state: AgentState) -> axum::Router` (route `GET /ws`).
  - `pub async fn serve(listener: TcpListener, state: AgentState) -> std::io::Result<()>`.

Luồng mỗi kết nối:
1. Chờ message text đầu tiên trong `hello_timeout`. Hết giờ → đóng.
2. Không phải `hello` → gửi `error helloRequired`, đóng. `protocol != PROTOCOL_VERSION` → gửi `error unsupportedProtocol`, đóng.
3. Gửi `welcome`, rồi `layout` (`page.to_message()`), tăng `connected`.
4. Vòng lặp: `press`/`release` → dispatcher (lỗi `UnknownButton` → `error unknownButton`; lỗi input → log, không gửi). `ping {t}` → `pong {t}`. Text không parse được hoặc frame nhị phân → `error badMessage`, giữ kết nối. `hello` lần hai → `error badMessage`.
5. Khi đóng (bất kỳ lý do gì): `release_all`, giảm `connected`.

Mỗi kết nối xử lý message tuần tự trong một task, nên thứ tự bấm được giữ nguyên.

Logic phiên (bước 1–5) viết thành một hàm không phụ thuộc axum, ví dụ `async fn run_session(state: &AgentState, incoming: impl Stream<Item = Incoming>, outgoing: impl Sink<ServerMessage>)` với `enum Incoming { Text(String), Binary, Closed }`. Handler WebSocket chỉ chuyển frame thành `Incoming` và `ServerMessage` thành text. Mục đích: giai đoạn 8 thêm Bluetooth mà dùng lại được nguyên logic này (thiết kế mục 8 "Đường truyền"). Không viết đường truyền nào khác ở task này. Tên và kiểu cụ thể do người làm quyết định; test vẫn đi qua WebSocket thật.

- [ ] **Step 1: Viết test.** Helper `start() -> (String /*ws url*/, Arc<RecordingBackend>, AgentState)` bind `127.0.0.1:0`, `hello_timeout` 200 ms, `tokio::spawn(serve(..))`. Helper `handshake(url) -> WsStream` gửi hello hợp lệ, đọc bỏ welcome và layout. Các test `#[tokio::test]`:

```rust
hello_gets_welcome_then_layout      // welcome.agent_name == "TEST-PC"; tiếp theo là Layout với page_id "main", 6 nút
press_release_types_chord           // press+release "copy" → backend có đúng 4 event của ctrl+c
ping_echoes_t                       // ping t=42 → Pong { t: 42 }
unknown_button_keeps_connection     // press "abc" → Error{code: UnknownButton}; sau đó ping → pong
malformed_json_keeps_connection     // gửi "not json" → Error{code: BadMessage}; sau đó ping → pong; backend rỗng
first_message_must_be_hello         // gửi ping trước → Error{code: HelloRequired}, rồi socket đóng
wrong_protocol_is_rejected          // hello protocol 99 → Error{code: UnsupportedProtocol}, rồi socket đóng
silent_client_times_out             // kết nối, không gửi gì → socket đóng trong 1 s
dropping_connection_releases_held_keys  // press "ptt", đóng socket → trong 1 s events() == [Down(F(13)), Up(F(13))]
connected_counts_sessions           // sau handshake connected()==1; đóng → về 0 trong 1 s
bind_reports_port_in_use            // bind cùng một cổng lần hai → Err(BindError::InUse(port)), to_string() chứa "already in use"
```

(Các chỗ "trong 1 s" dùng vòng lặp kiểm tra mỗi 10 ms với `tokio::time::timeout`.)

- [ ] **Step 2: Chạy `cargo test -p deckstudio-core --test server`** — Expected: FAIL.
- [ ] **Step 3: Cài đặt `server.rs`** (axum `WebSocketUpgrade`; `bind` nhận `ErrorKind::AddrInUse` thành `InUse`).
- [ ] **Step 4: Chạy lại, rồi `cargo test --workspace`** — Expected: PASS hết.
- [ ] **Step 5: Commit** `feat(core): server WebSocket giao thức v1`

---

### Task 6: Backend enigo

**Files:**
- Create: `crates/deckstudio-input/Cargo.toml`, `crates/deckstudio-input/src/lib.rs`, `crates/deckstudio-input/examples/type_hello.rs`
- Test: unit test trong `src/lib.rs`

**Interfaces:**
- Consumes: `InputBackend`, `InputError`, `Key` (Task 2, 4).
- Produces: `pub struct EnigoBackend` với `pub fn new() -> Result<Self, InputError>`; `impl InputBackend for EnigoBackend`; `pub fn map_key(key: Key) -> Result<enigo::Key, InputError>`.

`EnigoBackend::new` tạo một luồng OS riêng sở hữu `Enigo` và nhận lệnh qua `std::sync::mpsc`; các phương thức trait chỉ gửi lệnh rồi trả về. Nhờ vậy không vướng chuyện `Enigo` không `Send`/`Sync`, không chặn runtime tokio khi gõ chuỗi dài, và mọi thao tác phím đi tuần tự. Phím enigo không hỗ trợ trên OS hiện tại (ví dụ F21–F24) → `InputError::Unsupported`. Crate không cần `unsafe`.

- [ ] **Step 1: Viết test** `maps_keys`: `Ctrl→Control`, `Meta→Meta`, `Char('c')→Unicode('c')`, `F(13)→F13`, `Enter→Return`, `Escape→Escape`, `PageUp→PageUp`, `Left→LeftArrow`.
- [ ] **Step 2: Chạy `cargo test -p deckstudio-input`** — Expected: FAIL.
- [ ] **Step 3: Cài đặt `map_key`, `EnigoBackend`, và example** `type_hello` (chờ 3 s rồi `type_text("Xin chào từ DeckStudio")` rồi gửi `ctrl+a`).
- [ ] **Step 4: Chạy test** — Expected: PASS. Kiểm tay: mở Notepad, chạy `cargo run -p deckstudio-input --example type_hello`, bấm vào Notepad trong 3 s → chữ có dấu hiện đúng và được bôi đen.
- [ ] **Step 5: Commit** `feat(input): backend enigo chạy trên luồng riêng`

---

### Task 7: Vỏ Tauri và trang trạng thái

**Files:**
- Create: `package.json` (scripts `dev`, `build`, `lint`, `format`, `test`, `tauri` như CurlStudio), `vite.config.ts` (port `1460`, `strictPort`), `tsconfig.json`, `tsconfig.app.json`, `tsconfig.node.json`, `eslint.config.js`, `.prettierrc.json`, `index.html`, `app-icon.svg`
- Create: `src/main.tsx`, `src/App.tsx`, `src/index.css` (`@import "tailwindcss";`), `src/lib/serverInfo.ts`, `src/lib/serverInfo.test.ts`
- Create: `src-tauri/Cargo.toml`, `src-tauri/build.rs`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, `src-tauri/icons/*` (sinh bằng `pnpm tauri icon app-icon.svg`), `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `AgentState`, `bind`, `serve` (Task 5); `default_page` (Task 3); `EnigoBackend` (Task 6).
- Produces:
  - Tauri command `server_info() -> ServerInfo`, `#[serde(rename_all = "camelCase")] struct ServerInfo { addresses: Vec<String>, port: u16, connected: usize, error: Option<String> }`. `addresses`: mọi IPv4 không phải loopback từ `local_ip_address::list_afinet_netifas`.
  - TS: `export interface ServerInfo { addresses: string[]; port: number; connected: number; error: string | null }`, `export function endpoints(info: ServerInfo): string[]`.

`lib.rs::run()`: trong `setup`, đọc `DECKSTUDIO_PORT` (mặc định 8787), `bind("0.0.0.0:port")`. Thành công thì spawn `serve` trên `tauri::async_runtime`. Lỗi bind hoặc lỗi tạo `EnigoBackend` thì lưu vào `error`, ứng dụng vẫn mở. `agent_name` lấy từ `gethostname`, `agent_version` từ `CARGO_PKG_VERSION`. Cửa sổ `720×480`, tiêu đề `DeckStudio`. `App.tsx` gọi `server_info` mỗi 2 s và hiển thị: danh sách `endpoints`, số thiết bị đang kết nối, khung lỗi đỏ nếu `error` khác null. Chưa dùng zustand (để giai đoạn 3).

- [ ] **Step 1: Viết test**

```ts
describe('endpoints', () => {
  it('lists host:port for each LAN address', () => {
    expect(endpoints({ addresses: ['192.168.1.10', '10.0.0.5'], port: 8787, connected: 0, error: null }))
      .toEqual(['192.168.1.10:8787', '10.0.0.5:8787'])
  })
  it('is empty when the server failed to start', () => {
    expect(endpoints({ addresses: ['192.168.1.10'], port: 8787, connected: 0,
      error: 'Port 8787 is already in use by another application' })).toEqual([])
  })
})
```

- [ ] **Step 2: `pnpm install` rồi `pnpm test`** — Expected: FAIL.
- [ ] **Step 3: Cài đặt frontend và `src-tauri`.**
- [ ] **Step 4: Kiểm tra** — `pnpm lint && pnpm test && pnpm build` đều PASS; `cargo clippy --workspace -- -D warnings` sạch. `pnpm tauri dev` mở cửa sổ hiện ít nhất một địa chỉ `x.x.x.x:8787` và `0 devices`. Kiểm lỗi cổng: chạy `python -m http.server 8787` ở terminal khác rồi mở lại app → khung đỏ ghi "Port 8787 is already in use…". Lần đầu chạy, Windows Firewall hỏi quyền → cho phép mạng Private.
- [ ] **Step 5: Commit** `feat(desktop): vỏ Tauri chạy server và trang trạng thái`

---

### Task 8: Khung Android + giao thức Kotlin

**Files:**
- Create: `android/settings.gradle.kts`, `android/build.gradle.kts`, `android/gradle.properties`, `android/gradle/libs.versions.toml`, `android/gradlew`, `android/gradlew.bat`, `android/gradle/wrapper/*`
- Create: `android/app/build.gradle.kts`, `android/app/src/main/AndroidManifest.xml`, `android/app/src/main/java/io/github/rickymta/deckstudio/protocol/Messages.kt`
- Test: `android/app/src/test/java/io/github/rickymta/deckstudio/protocol/FixturesTest.kt`

**Interfaces:**
- Produces (`io.github.rickymta.deckstudio.protocol`):
  - `object Protocol { const val VERSION = 1; val json: Json; fun encode(m: ClientMessage): String; fun decodeClient(s: String): ClientMessage; fun encodeServer(m: ServerMessage): String; fun decodeServer(s: String): ServerMessage? }`. `json` = `Json { classDiscriminator = "type"; ignoreUnknownKeys = true }`. `decodeServer` trả `null` khi `type` lạ hoặc JSON hỏng.
  - `@Serializable sealed interface ClientMessage` gồm `@SerialName("hello") Hello(protocol: Int, deviceId: String, appVersion: String, screen: Screen)`, `Press(buttonId: String)`, `Release(buttonId: String)`, `Ping(t: Long)`; `@Serializable data class Screen(width: Int, height: Int)`.
  - `@Serializable sealed interface ServerMessage` gồm `Welcome(agentName: String, agentVersion: String)`, `Layout(pageId: String, rows: Int, cols: Int, buttons: List<ButtonView>)`, `Pong(t: Long)`, `@SerialName("error") ErrorMsg(code: String, message: String)`; `@Serializable data class ButtonView(id: String, slot: Int, label: String, bg: String, fg: String)`.

Gradle: `minSdk 21`, `compileSdk 36`, `targetSdk 36`, Java/Kotlin target 17, plugin `org.jetbrains.kotlin.plugin.serialization`. Dependencies: `okhttp 4.12.x`, `kotlinx-serialization-json`; test: `junit 4.13.2`, `okhttp mockwebserver` cùng bản OkHttp. Không AndroidX. Test resources trỏ tới fixtures dùng chung: `android { sourceSets["test"].resources.srcDir("../../protocol/fixtures") }`. AGP và Kotlin dùng bản ổn định mới nhất còn cho phép `minSdk 21`; ghi rõ bản trong `libs.versions.toml`.

Gradle wrapper: máy chưa có Gradle. **Hỏi người dùng** trước khi tải bản phân phối Gradle chính thức (services.gradle.org) vào thư mục scratch, rồi chạy `gradle wrapper` trong `android/`. Commit wrapper (`gradlew`, `gradlew.bat`, `gradle/wrapper/`). Cách khác: người dùng mở `android/` bằng Android Studio để nó tạo wrapper.

- [ ] **Step 1: Viết test**

```kotlin
class FixturesTest {
    @Test fun everyFixtureRoundTrips() {
        val dir = File(javaClass.classLoader!!.getResource("client.hello.json")!!.toURI()).parentFile!!
        val files = dir.listFiles { f -> f.name.endsWith(".json") }!!.sortedBy { it.name }
        assertEquals(8, files.size)
        for (f in files) {
            val text = f.readText()
            val original = Json.parseToJsonElement(text)
            val again = when {
                f.name.startsWith("client.") -> Json.parseToJsonElement(Protocol.encode(Protocol.decodeClient(text)))
                f.name.startsWith("server.") -> Json.parseToJsonElement(Protocol.encodeServer(Protocol.decodeServer(text)!!))
                else -> fail("${f.name}: must start with client. or server.")
            }
            assertEquals(f.name, original, again)
        }
    }
    @Test fun unknownServerTypeDecodesToNull() {
        assertNull(Protocol.decodeServer("""{"type":"future","x":1}"""))
        assertNull(Protocol.decodeServer("not json"))
    }
}
```

- [ ] **Step 2: Chạy `./gradlew test`** (trong `android/`) — Expected: FAIL.
- [ ] **Step 3: Cài đặt Gradle project, manifest tối thiểu (chưa có Activity) và `Messages.kt`.**
- [ ] **Step 4: Chạy `./gradlew test lint`** — Expected: PASS, lint không có error.
- [ ] **Step 5: Commit** `feat(android): khung dự án và giao thức Kotlin`

---

### Task 9: Kết nối WebSocket phía Android

**Files:**
- Create: `android/app/src/main/java/io/github/rickymta/deckstudio/net/DeckConnection.kt`
- Test: `android/app/src/test/java/io/github/rickymta/deckstudio/net/DeckConnectionTest.kt`

**Interfaces:**
- Consumes: `Protocol`, `ClientMessage`, `ServerMessage` (Task 8).
- Produces:
  - `class DeckConnection(client: OkHttpClient, url: String, hello: ClientMessage.Hello, listener: Listener, clock: () -> Long = SystemClock::elapsedRealtime)`. Trong test truyền `clock` giả để không đụng API Android.
  - `interface Listener { fun onWelcome(m: ServerMessage.Welcome); fun onLayout(m: ServerMessage.Layout); fun onLatency(ms: Long); fun onServerError(code: String, message: String); fun onClosed(reason: String) }`. Callback chạy trên luồng của OkHttp; bên gọi tự chuyển về main thread.
  - Phương thức: `connect()`, `press(buttonId: String)`, `release(buttonId: String)`, `ping()` (gửi `Ping(clock())`), `close()`.

Hành vi: `onOpen` → gửi `hello`. `Pong(t)` → `onLatency(clock() - t)`. Message `decodeServer` trả null → bỏ qua. `onFailure` hoặc `onClosed` → `onClosed(reason)` đúng một lần.

- [ ] **Step 1: Viết test** dùng `MockWebServer` + `withWebSocketUpgrade(serverListener)`, listener ghi vào `LinkedBlockingQueue`, chờ tối đa 2 s:

```kotlin
@Test fun sendsHelloFirst()              // message đầu tiên server nhận được decode thành Hello với protocol == 1
@Test fun deliversWelcomeAndLayout()     // server gửi nội dung server.welcome.json rồi server.layout.json → onWelcome, rồi onLayout có 2 nút
@Test fun pressAndReleaseSendButtonId()  // press("copy"), release("copy") → server nhận {"type":"press","buttonId":"copy"} rồi release
@Test fun pongReportsRoundTrip()         // clock trả 1000 khi ping, 1037 khi nhận pong; server trả {"type":"pong","t":1000} → onLatency(37)
@Test fun unknownTypeIsIgnored()         // server gửi {"type":"future"} rồi welcome → chỉ onWelcome được gọi
@Test fun serverErrorIsForwarded()       // server gửi server.error.json → onServerError("unknownButton", "No button 'abc'")
@Test fun serverCloseReportsClosedOnce() // server đóng socket → onClosed gọi đúng 1 lần
```

- [ ] **Step 2: Chạy `./gradlew test`** — Expected: FAIL.
- [ ] **Step 3: Cài đặt `DeckConnection`.**
- [ ] **Step 4: Chạy lại** — Expected: PASS.
- [ ] **Step 5: Commit** `feat(android): kết nối WebSocket tới agent`

---

### Task 10: Hình học lưới và theo dõi chạm

**Files:**
- Create: `android/app/src/main/java/io/github/rickymta/deckstudio/ui/GridGeometry.kt`, `.../ui/TouchTracker.kt`
- Test: `android/app/src/test/java/io/github/rickymta/deckstudio/ui/GridGeometryTest.kt`, `.../ui/TouchTrackerTest.kt`

**Interfaces:**
- Produces:
  - `data class Box(val left: Float, val top: Float, val right: Float, val bottom: Float)`
  - `class GridGeometry(rows: Int, cols: Int, width: Float, height: Float, gap: Float)` với `fun slotAt(x: Float, y: Float): Int?` (null nếu rơi vào khe hoặc ra ngoài) và `fun box(slot: Int): Box`. Ô giãn theo màn hình: `cellW = (width - gap*(cols+1))/cols`, `cellH = (height - gap*(rows+1))/rows`, ô `(r,c)` bắt đầu tại `(gap + c*(cellW+gap), gap + r*(cellH+gap))`, `slot = r*cols + c`. Ô là khoảng nửa mở: tính cả mép trái/trên, không tính mép phải/dưới.
  - `class TouchTracker(onPress: (String) -> Unit, onRelease: (String) -> Unit)` với `fun down(pointerId: Int, buttonId: String?)`, `fun up(pointerId: Int)`, `fun cancelAll()`.

Quy tắc `TouchTracker`: mỗi ngón gắn với nút nó chạm lúc `down`; `up` thả đúng nút đó, không dò lại vị trí. Ngón thứ hai chạm vào nút đang được giữ thì bị bỏ qua. `cancelAll` thả mọi nút đang giữ theo thứ tự đã nhấn.

- [ ] **Step 1: Viết test**

```kotlin
// GridGeometryTest, g = GridGeometry(3, 5, 1000f, 600f, 10f)
@Test fun hitsCells() { assertEquals(0, g.slotAt(15f, 15f)); assertEquals(14, g.slotAt(985f, 580f)) }
@Test fun gapsAndOutsideMiss() { assertNull(g.slotAt(5f, 5f)); assertNull(g.slotAt(203f, 15f)); assertNull(g.slotAt(995f, 595f)); assertNull(g.slotAt(-1f, 10f)) }
@Test fun boxOfSlot6() { val b = g.box(6); assertEquals(208f, b.left, 0.01f); assertEquals(206.67f, b.top, 0.01f); assertEquals(396f, b.right, 0.01f); assertEquals(393.33f, b.bottom, 0.01f) }
@Test fun rotationJustSwapsSize() { assertEquals(14, GridGeometry(3, 5, 600f, 1000f, 10f).slotAt(585f, 985f)) }
@Test fun edgesAreHalfOpen() { assertEquals(0, g.slotAt(10f, 10f)); assertNull(g.slotAt(198f, 15f)) }

// TouchTrackerTest, ghi vào list events: "P:a", "R:a"
@Test fun downUp()                    // down(0,"a"); up(0) → [P:a, R:a]
@Test fun downOnGapDoesNothing()      // down(0,null); up(0) → []
@Test fun twoFingersTwoButtons()      // down(0,a); down(1,b); up(0); up(1) → [P:a, P:b, R:a, R:b]
@Test fun secondFingerOnHeldButton()  // down(0,a); down(1,a); up(1); up(0) → [P:a, R:a]
@Test fun cancelAllReleasesInOrder()  // down(0,a); down(1,b); cancelAll(); up(0) → [P:a, P:b, R:a, R:b]
```

- [ ] **Step 2: Chạy `./gradlew test`** — Expected: FAIL.
- [ ] **Step 3: Cài đặt hai class.**
- [ ] **Step 4: Chạy lại** — Expected: PASS.
- [ ] **Step 5: Commit** `feat(android): hình học lưới và theo dõi chạm nhiều ngón`

---

### Task 11: Giao diện Android

**Files:**
- Create: `.../ui/DeckGridView.kt`, `.../ConnectActivity.kt`, `.../DeckActivity.kt`, `.../DeviceIdentity.kt`
- Create: `android/app/src/main/res/layout/activity_connect.xml`, `res/values/strings.xml`, `res/xml/network_security_config.xml`, launcher icon (vector đơn giản)
- Modify: `android/app/src/main/AndroidManifest.xml`

**Interfaces:**
- Consumes: `DeckConnection` + `Listener` (Task 9); `GridGeometry`, `TouchTracker` (Task 10); `ServerMessage.Layout` (Task 8).
- Produces:
  - `class DeckGridView(context: Context) : View` với `fun setLayout(m: ServerMessage.Layout)`, `fun cancelAll()` (chuyển tới `TouchTracker.cancelAll`), `var onButtonPress: (String) -> Unit`, `var onButtonRelease: (String) -> Unit`.
  - `object DeviceIdentity { fun deviceId(context: Context): String }`: UUID tạo lần đầu, lưu trong `SharedPreferences` tên `deckstudio`.

Yêu cầu:
- **Manifest**: quyền `INTERNET`; `android:networkSecurityConfig="@xml/network_security_config"` với `<base-config cleartextTrafficPermitted="true"/>` (bắt buộc vì `ws://` là cleartext và targetSdk ≥ 28 chặn mặc định); `ConnectActivity` là launcher; `DeckActivity` có `android:configChanges="orientation|screenSize|screenLayout|keyboardHidden"` để xoay màn hình không tạo lại kết nối.
- **ConnectActivity**: ô nhập host, ô nhập port (mặc định 8787), nút "Connect". Lưu giá trị lần trước vào prefs, mở `DeckActivity` kèm `host` và `port`.
- **DeckActivity**: `FLAG_KEEP_SCREEN_ON`; immersive sticky (`SYSTEM_UI_FLAG_IMMERSIVE_STICKY | HIDE_NAVIGATION | FULLSCREEN | LAYOUT_*`, đặt lại trong `onWindowFocusChanged`). Tạo `OkHttpClient` với `pingInterval` 0 (tự gửi `ping` bằng `Handler` mỗi 2 s). URL `ws://host:port/ws`. Mọi callback của `Listener` chuyển về main thread bằng `runOnUiThread`. Góc trên phải hiện độ trễ dạng `37 ms`. Khi `onClosed`: `grid.cancelAll()`, hiện lớp phủ "Disconnected" có hai nút "Reconnect" và "Change address". `onDestroy` → `close()`.
- **DeckGridView**: vẽ thẳng lên `Canvas` bằng `GridGeometry` (gap = 8dp): bo góc 12dp, nền `bg`, nhãn `fg` căn giữa, tự co cỡ chữ cho vừa ô. Nút đang nhấn vẽ sáng hơn. `onTouchEvent` xử lý `ACTION_DOWN`/`ACTION_POINTER_DOWN` → `tracker.down(pointerId, buttonAt(x,y))`; `ACTION_UP`/`ACTION_POINTER_UP` → `tracker.up(pointerId)`; `ACTION_CANCEL` → `tracker.cancelAll()`. Không dò vị trí khi `up`. Rung nhẹ (`performHapticFeedback(VIRTUAL_KEY)`) khi press. `setLayout` gọi `tracker.cancelAll()` trước khi thay bố cục.

- [ ] **Step 1: Cài đặt các file trên.**
- [ ] **Step 2: Chạy `./gradlew test lint assembleDebug`** — Expected: PASS, lint không có error, có `app/build/outputs/apk/debug/app-debug.apk`.
- [ ] **Step 3: Kiểm tay trên điện thoại thật** (bật USB debugging, `adb install -r app/build/outputs/apk/debug/app-debug.apk`), agent chạy bằng `pnpm tauri dev`: nhập IP agent → lưới 3×5 hiện 6 nút. Xoay màn hình → lưới vẽ lại, vẫn kết nối. Tắt agent → lớp phủ "Disconnected"; bật lại agent, bấm "Reconnect" → nối lại được.
- [ ] **Step 4: Commit** `feat(android): màn hình kết nối và lưới nút toàn màn hình`

---

### Task 12: CI và hướng dẫn dev

**Files:**
- Create: `.github/workflows/ci.yml`
- Modify: `README.md` (thêm mục "Development")

CI giống quy ước của CurlStudio: chỉ chạy `workflow_dispatch` (và `workflow_call` cho bản phát hành sau này).
- Job `desktop`, ma trận `windows-latest`, `macos-latest`, `ubuntu-latest`: cài thư viện Tauri trên Ubuntu (giống CurlStudio, thêm `libxdo-dev` cho enigo); pnpm, Node 22, Rust stable (rustfmt, clippy), rust-cache; chạy `pnpm install --frozen-lockfile`, `pnpm lint`, `pnpm test`, `pnpm build`, `cargo fmt --check`, `cargo clippy --workspace -- -D warnings`, `cargo test --workspace`.
- Job `android` (`ubuntu-latest`): `actions/setup-java` (Temurin 21), `./gradlew test lint assembleDebug` trong `android/`.

README mục Development:
- Yêu cầu: Rust, pnpm, JDK 21, Android SDK.
- Lệnh: `pnpm tauri dev`, `./gradlew installDebug`.
- `DECKSTUDIO_PORT`.
- Lần đầu chạy, Windows Firewall hỏi quyền: chọn cho phép mạng Private.
- Giai đoạn 1 chưa có bảo mật, chỉ chạy trong mạng tin cậy.

- [ ] **Step 1: Viết `ci.yml` và README.**
- [ ] **Step 2: Kiểm tra cú pháp YAML** bằng `npx --yes yaml-lint .github/workflows/ci.yml` (hoặc `actionlint` nếu có). Chạy thật trên GitHub khi người dùng đã push.
- [ ] **Step 3: Commit** `ci: kiểm tra desktop và android`

---

### Task 13: Kiểm thử đầu-cuối giai đoạn 1

Không viết code mới. Ghi kết quả vào `docs/verification/2026-12-20-phase-1.md` (thiết bị, phiên bản Android, kết quả từng mục, độ trễ đo được).

- [ ] **Step 1: Emulator API 21.** **Hỏi người dùng** trước khi tải `system-images;android-21;google_apis;x86_64` bằng `sdkmanager`. Đồng ý thì tạo AVD, `./gradlew installDebug`, kết nối tới agent qua `10.0.2.2:8787`. Ghi nhận app chạy được trên API 21. Không đồng ý thì ghi "chưa kiểm trên API 21".
- [ ] **Step 2: Điện thoại thật qua Wi-Fi**, agent trên Windows:
  - `Copy`/`Paste`/`Undo` trong Notepad hoạt động.
  - `Hello` gõ đúng "Xin chào từ DeckStudio".
  - `Desktop` thu nhỏ mọi cửa sổ.
  - `Talk` giữ F13 suốt thời gian giữ ngón: kiểm bằng một trang thử bàn phím, keydown khi chạm, keyup khi nhấc.
- [ ] **Step 3: Ca biên**:
  - Trượt ngón từ `Talk` sang nút khác rồi nhấc → F13 được thả, nút kia không chạy.
  - Giữ `Talk` rồi tắt Wi-Fi điện thoại → trong vài giây agent thả F13 (thấy keyup ở trang thử).
  - Hai ngón bấm `Copy` và `Talk` cùng lúc → cả hai đều đúng.
- [ ] **Step 4: Độ trễ** — đọc số ms ở góc màn hình trong 1 phút: RTT trung bình phải < 50 ms trên Wi-Fi nhà. Ghi lại trung bình và cao nhất.
- [ ] **Step 5: Đánh dấu giai đoạn 0 và 1 xong trong `docs/roadmap.md`**, commit `docs: kết quả kiểm thử giai đoạn 1`.
