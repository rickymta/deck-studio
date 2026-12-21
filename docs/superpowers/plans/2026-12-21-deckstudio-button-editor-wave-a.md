# DeckStudio Trình chỉnh nút — Đợt A Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Người dùng tự sắp deck nhiều trang/thư mục từ app desktop, gồm ảnh/chữ/biểu tượng cho từng nút, các hành động `hotkey`, `text`, `launch`, `url`, `media`, `sound` và `page`, cùng thư viện mẫu Office/Stream; điện thoại cập nhật ngay.

**Architecture:**
- **Agent:**
  - thay `Page` cố định bằng `DeckConfig` lưu trong `deck.json` (`deckstudio-core::deck`, `deck_store`);
  - ảnh và âm thanh lưu theo hash (`icon_store`, crate mới `deckstudio-sound`);
  - dispatcher giữ trang hiện tại theo từng phiên;
  - ảnh gửi qua `iconGet` → `icon` trong kênh mã hoá.
- **App desktop:** có tab "Buttons".
- **Android:** vẽ mặt nút và cache ảnh.

**Tech Stack:**
- Rust: thêm `image` (png, jpeg, webp, tính năng tối thiểu), `rodio`, `resvg` (chỉ dev-tool dựng biểu tượng), `open`.
- React: HTML5 drag-and-drop thuần.
- Kotlin: `BitmapFactory`, `LruCache` (`android.util`).

**Spec:** [docs/superpowers/specs/2026-12-21-deckstudio-button-editor-design.md](../specs/2026-12-21-deckstudio-button-editor-design.md) — đợt A. Đợt B (OBS, trạng thái) có kế hoạch riêng sau.

## Global Constraints

- **Hệ điều hành:**
  - Windows là chính. macOS dùng được, nhưng phím media và âm lượng trên macOS không hỗ trợ (UI báo, agent bỏ qua và ghi log).
  - Android: minSdk 21, không AndroidX.
- **Rust và giao thức:**
  - `rust-version = "1.90"` (mọi crate mới phải thoả), `unsafe_code = "forbid"`, clippy `-D warnings`.
  - `PROTOCOL_VERSION = 2`. Message mới chỉ đi trong pha mã hoá. Điện thoại bỏ qua `type` lạ.
  - Ảnh **chỉ** đi qua kênh mã hoá. Không mở đường HTTP nào.
- **Thư mục cấu hình:**
  - File nằm trong `dirs::config_dir()/DeckStudio/`: `deck.json`, `icons/<hash>.png`, `sounds/<hash>.<ext>`.
  - Ghi nguyên tử bằng `persist::write_atomic`. File hỏng thì báo lỗi lên UI và không ghi đè.
- **`deck.json`:**
  - Dạng `{"version":1,"home":"main","pages":[{id,name,parent,rows,cols,buttons[]}]}`.
  - Mỗi nút: `{id, slot, label, face, bg, fg, mode, action, state}`. `state` luôn `null` ở đợt A, dành cho đợt B.
- **`face`:**
  - Các dạng: `{kind:"none"}`, `{kind:"image",hash}`, `{kind:"glyph",text}` (1–4 grapheme), `{kind:"builtin",name}`.
  - Trên dây, `builtin` được gửi dưới dạng `image {hash}`.
- **`action`:**
  - `hotkey{chord}`, `text{text}`, `launch{target,args[]}`, `url{url}` (chỉ `http`/`https`);
  - `media{key}` với `key` là một trong `playPause|next|prev|mute|volUp|volDown`;
  - `sound{hash,volume 0–100}`;
  - `page{op:"goto"|"open"|"back",target}`.
- **Ràng buộc bố cục:**
  - Lưới 1–8 × 1–8. Id nút **duy nhất trong cả deck**. Ô không trùng trong một trang.
  - `hold` chỉ dùng với `hotkey`.
  - `page.target` phải tồn tại. `open` chỉ tới thư mục (`parent` ≠ null).
  - Không có vòng cha–con.
  - Trên trang thư mục, ô 0 dành cho nút Back (id `__back`, agent tự thêm). Người dùng không được đặt nút ở ô 0.
- **Chuyển trang:**
  - `back` về trang cha. Trang hiện tại tính theo **từng phiên**, mỗi phiên bắt đầu ở `home`, không lưu lại.
  - Trang đang xem bị xoá thì phiên về `home`.
- **Giao thức:**
  - `press`/`release`/`cancel` kèm `pageId` tuỳ chọn. Nếu `pageId` khác trang hiện tại của phiên thì agent **bỏ qua** (không chạy, không lỗi).
  - Trước khi gửi `layout` mới (đổi trang hoặc lưu cấu hình), agent chạy `release_all` cho phiên đó.
  - `layout.buttons[]` thêm `face`, `on` (mặc định false), `unavailable` (mặc định false).
  - `iconGet {hash}` → `icon {hash, png (base64url)}`. Hash lạ → `error badMessage`, giữ kết nối. Điện thoại xin tối đa 4 ảnh cùng lúc.
- **Ảnh:**
  - Nhận PNG/JPG/WebP ≤ 10 MB.
  - Cắt vừa khung vuông giữ tỉ lệ, nền trong suốt, thu về 128×128 PNG, ≤ 64 KB.
  - Hash là 16 ký tự hex đầu của SHA-256 trên PNG đầu ra.
  - Khi lưu deck, xoá ảnh không còn nút nào dùng. Không xoá ảnh `builtin`.
- **Âm thanh:**
  - Nhận WAV/MP3/OGG ≤ 10 MB, ≤ 60 s, lưu theo hash (16 hex của SHA-256 trên file gốc) giữ phần mở rộng.
  - Mỗi nút `sound` là một kênh: bấm khi đang phát thì dừng. Nhiều nút phát song song được.
  - File lỗi thì ghi log và bỏ qua.
- **Lần chạy đầu:**
  - Tạo `deck.json` từ 6 nút mặc định hiện có.
  - Trên macOS đổi `ctrl+c/v/z` → `meta+c/v/z`, và `meta+d` thành mẫu Show desktop của macOS (`f11`).
- **Mẫu:**
  - Phím tắt ghi cho cả Windows và macOS. Agent trả bản đúng hệ điều hành.
  - Mẫu cần OBS (Record/Stream/Scene/Mute source) **chưa có ở đợt A**.
- **Chuỗi giao diện:** tiếng Anh. Màu mặc định: Office `#1F2937`, Stream `#3B1F4F`, chữ `#E8ECF4`.
- **Bộ biểu tượng:** khoảng 40 biểu tượng DeckStudio tự vẽ, nét trắng 2 px trên nền trong suốt. Nguồn SVG và PNG 128×128 dựng sẵn để trong repo. Không dùng icon của hãng khác.

## Review Focus

1. **Đổi trang hoặc lưu cấu hình đúng lúc đang giữ nút:**
   - Mong đợi: phím được thả, `press` cũ đến muộn không chạy trên trang mới.
   - Test: Task 6 `stale_page_press_is_ignored`, `layout_change_releases_held_keys`.
2. **Ảnh lỗi, quá lớn, sai định dạng; âm thanh hỏng:**
   - Mong đợi: báo lỗi rõ trên desktop, agent không sập.
   - Test: Task 3 `rejects_oversized_and_garbage`, Task 4 `corrupt_sound_is_logged_not_panic`.
3. **`deck.json` hỏng hoặc trang đích bị xoá:**
   - Mong đợi: không ghi đè, UI báo lỗi; phiên đang ở trang bị xoá thì về `home`.
   - Test: Task 2 `corrupt_file_is_reported_not_overwritten`, Task 6 `deleted_current_page_falls_back_home`.
4. **`launch`/`url` với đường dẫn sai hoặc scheme lạ (`file:`, `javascript:`):**
   - Mong đợi: từ chối khi lưu (`url`), báo lỗi khi chạy (`launch`), không chạy lệnh tuỳ ý.
   - Test: Task 1 `url_must_be_http_or_https`, Task 6 `launch_failure_is_reported`.
5. **Điện thoại nhận hash ảnh chưa có / agent không có hash đó:**
   - Mong đợi: hiện glyph hoặc nhãn tạm, không xin lặp vô hạn.
   - Test: Task 9 `IconCacheTest.inFlightRequestsAreCapped`, `missingIconIsNotRequestedTwice`.

---

## Cấu trúc file

```
crates/deckstudio-core/src/deck.rs          (mới) DeckConfig, PageConfig, ButtonDef, Face, ActionDef, validate, default_deck, to_layout
crates/deckstudio-core/src/deck_store.rs    (mới) DeckStore
crates/deckstudio-core/src/icon_store.rs    (mới) IconStore (image decode/resize/hash)
crates/deckstudio-core/src/presets.rs       (mới) thư viện mẫu (JSON nhúng)
crates/deckstudio-core/assets/icons/*.svg, *.png (mới) bộ biểu tượng; examples/render_icons.rs (resvg, chỉ dev)
crates/deckstudio-sound/                    (mới) SoundStore, SoundPlayer (rodio)
crates/deckstudio-core/src/{protocol.rs,dispatcher.rs,server.rs,server/session.rs} (sửa)
crates/deckstudio-core/src/layout.rs        (xoá dần — thay bằng deck.rs; giữ default 6 nút trong default_deck)
src-tauri/src/deck_cmd.rs (mới), lib.rs (sửa)
src/components/buttons/*.tsx, src/lib/deck.ts(+test) (mới); App.tsx (tab "Buttons")
android/.../protocol/Messages.kt, net/DeckConnection.kt, ui/DeckGridView.kt (sửa); ui/IconCache.kt, ui/FaceRenderer.kt (mới)
```

---

### Task 1: Mô hình deck và kiểm tra hợp lệ

**Files:**
- Create: `crates/deckstudio-core/src/deck.rs`, `crates/deckstudio-core/tests/deck.rs`
- Modify: `lib.rs`

**Interfaces — Produces** (serde camelCase, `action`/`face` dùng `#[serde(tag = "type")]`/`tag = "kind"` đúng tên ở Global Constraints):
```rust
pub struct DeckConfig { pub version: u32, pub home: String, pub pages: Vec<PageConfig> }
pub struct PageConfig { pub id: String, pub name: String, pub parent: Option<String>, pub rows: u8, pub cols: u8, pub buttons: Vec<ButtonDef> }
pub struct ButtonDef { pub id: String, pub slot: u16, pub label: String, pub face: Face, pub bg: String, pub fg: String,
                       pub mode: ButtonMode, pub action: ActionDef, pub state: Option<serde_json::Value> }
pub enum Face { None, Image { hash: String }, Glyph { text: String }, Builtin { name: String } }
pub enum MediaKey { PlayPause, Next, Prev, Mute, VolUp, VolDown }
pub enum PageOp { Goto, Open, Back }
pub enum ActionDef { Hotkey { chord: String }, Text { text: String }, Launch { target: String, args: Vec<String> }, Url { url: String },
                     Media { key: MediaKey }, Sound { hash: String, volume: u8 }, Page { op: PageOp, target: Option<String> } }
pub const BACK_ID: &str = "__back";
#[derive(thiserror::Error, Debug, PartialEq)] pub enum DeckError { /* một biến thể có thông điệp tiếng Anh rõ ràng cho mỗi luật ở Global Constraints, kèm id nút/trang */ }
impl DeckConfig {
  pub fn validate(&self) -> Result<(), DeckError>;
  pub fn page(&self, id: &str) -> Option<&PageConfig>;
  pub fn find_button(&self, page_id: &str, button_id: &str) -> Option<&ButtonDef>;   // gồm nút Back ảo trên thư mục
  pub fn to_layout(&self, page_id: &str, icon_hash: &dyn Fn(&Face) -> Option<String>) -> LayoutMessage; // thêm nút Back ở ô 0 cho thư mục
  pub fn image_hashes(&self) -> std::collections::HashSet<String>;   // ảnh do người dùng nhập (không tính builtin)
  pub fn sound_hashes(&self) -> std::collections::HashSet<String>;
}
pub fn default_deck(os: TargetOs) -> DeckConfig;   // 6 nút hiện có, đổi phím theo OS; trang "main", 3×5
pub enum TargetOs { Windows, MacOs, Linux }  pub fn current_os() -> TargetOs;
```
- Nút Back ảo: `label "Back"`, `face builtin "back"`, `action page back`, `bg #374151`.
- Chord phải parse được bằng `keys::parse_chord`. Glyph 1–4 grapheme (đếm bằng `char` + biến thể emoji là đủ; ghi rõ cách đếm).

- [ ] **Step 1: Test:**
  - `default_deck_is_valid_and_has_six_buttons`;
  - `default_deck_macos_uses_meta` (`copy` → `meta+c`);
  - `duplicate_button_id_across_pages_rejected`;
  - `slot_zero_on_folder_rejected`;
  - `cycle_rejected`;
  - `missing_target_rejected`;
  - `open_requires_folder`;
  - `hold_requires_hotkey`;
  - `url_must_be_http_or_https` (`file:///x`, `javascript:alert(1)` → lỗi);
  - `bad_chord_rejected`;
  - `glyph_length_limit`;
  - `to_layout_adds_back_on_folder`;
  - `json_roundtrip_matches_spec_example` (đúng ví dụ §5.1 của spec).
- [ ] **Step 2–4:** FAIL → cài → `cargo test -p deckstudio-core --test deck` PASS. Clippy sạch.
- [ ] **Step 5: Commit** `feat(core): mô hình deck nhiều trang và kiểm tra hợp lệ`.

### Task 2: DeckStore

**Files:** Create `crates/deckstudio-core/src/deck_store.rs`, `tests/deck_store.rs`.

**Interfaces — Produces:**
```rust
pub struct DeckStore; impl DeckStore {
  pub fn load_or_create(path: PathBuf) -> Result<Self, StoreError>;  // thiếu file → default_deck(current_os()) và ghi
  pub fn in_memory(deck: DeckConfig) -> Self;
  pub fn get(&self) -> DeckConfig;
  pub fn save(&self, deck: DeckConfig) -> Result<(), DeckSaveError>;   // validate rồi ghi nguyên tử; phát sự kiện
  pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<()>;
}
pub enum DeckSaveError { Invalid(DeckError), Store(StoreError) }
```
- Dùng `persist::write_atomic` và `StoreError`, như `dashboard.rs`. File hợp lệ JSON nhưng không qua `validate` cũng là `Corrupt`.

- [ ] **Step 1: Test:**
  - `creates_default_on_first_load`;
  - `save_invalid_is_rejected_and_unchanged`;
  - `save_persists_and_emits`;
  - `corrupt_file_is_reported_not_overwritten`;
  - `invalid_but_parseable_file_is_corrupt`.
- [ ] **Step 2–4:** FAIL → cài → PASS.
- [ ] **Step 5: Commit** `feat(core): DeckStore cho deck.json`.

### Task 3: IconStore và bộ biểu tượng có sẵn

**Files:**
- Create: `crates/deckstudio-core/src/icon_store.rs`, `tests/icon_store.rs`
- Create: `crates/deckstudio-core/assets/icons/{name}.svg` và `{name}.png` (khoảng 40), `crates/deckstudio-core/examples/render_icons.rs` (dev; `resvg` là dev-dependency)

**Interfaces — Produces:**
```rust
pub const ICON_PX: u32 = 128; pub const MAX_ICON_INPUT: usize = 10 * 1024 * 1024; pub const MAX_ICON_PNG: usize = 64 * 1024;
pub struct IconStore; impl IconStore {
  pub fn open(dir: PathBuf) -> Result<Self, StoreError>;        // tạo thư mục; nạp builtin vào bộ nhớ theo hash
  pub fn import(&self, bytes: &[u8]) -> Result<String, IconError>;  // trả hash
  pub fn get(&self, hash: &str) -> Option<Vec<u8>>;
  pub fn builtin_hash(&self, name: &str) -> Option<String>;
  pub fn builtin_names(&self) -> Vec<String>;
  pub fn gc(&self, keep: &HashSet<String>) -> Result<usize, StoreError>;   // xoá file không trong keep (không đụng builtin)
}
pub enum IconError { TooLarge, Unsupported, Decode(String), Store(StoreError) }
```
- Tên biểu tượng (tối thiểu):
  - nhóm chung: `back, copy, cut, paste, undo, redo, select-all, save, find, screenshot, lock, desktop, switch-window`;
  - nhóm trình duyệt và ứng dụng: `tab-new, tab-close, tab-reopen, zoom-in, zoom-out, browser, mail, calculator`;
  - nhóm cuộc họp và stream: `mic, mic-off, camera, camera-off, record, stream, scene, source, eye, sound`;
  - nhóm media: `play-pause, next, prev, volume-up, volume-down, mute`;
  - nhóm khác: `folder, page, app, link, keyboard, text`.
- PNG builtin nhúng bằng `include_bytes!` qua một bảng tĩnh. `render_icons` đọc SVG và ghi PNG 128×128.
- [ ] **Step 1: Test:**
  - `import_png_resizes_to_128`;
  - `import_jpeg_and_webp`;
  - `hash_is_stable_16_hex`;
  - `rejects_oversized_and_garbage`;
  - `output_under_64kb`;
  - `builtin_names_include_required_set` (đủ danh sách trên);
  - `gc_removes_orphans_keeps_builtin`.
- [ ] **Step 2:** Vẽ SVG cho đủ danh sách, nét trắng 2 px, viewBox 24×24. Chạy `cargo run -p deckstudio-core --example render_icons` để sinh PNG. Commit cả hai.
- [ ] **Step 3–4:** FAIL → cài → PASS. Kiểm MSRV của `image`/`resvg` ≤ 1.90.
- [ ] **Step 5: Commit** `feat(core): kho ảnh nút và bộ biểu tượng DeckStudio`.

### Task 4: Âm thanh — crate `deckstudio-sound`

**Files:** Create `crates/deckstudio-sound/{Cargo.toml,src/lib.rs,tests/sound.rs}` + `tests/fixtures/beep.wav` (sinh trong test hoặc tạo bằng code, ≤ 50 KB).

**Interfaces — Produces:**
```rust
pub struct SoundStore; impl SoundStore { pub fn open(dir: PathBuf) -> Result<Self, SoundError>; pub fn import(&self, bytes: &[u8], ext: &str) -> Result<String, SoundError>;
  pub fn path(&self, hash: &str) -> Option<PathBuf>; pub fn gc(&self, keep: &HashSet<String>) -> Result<usize, SoundError>; }
pub trait AudioOut: Send + Sync { fn play(&self, path: &Path, volume: f32) -> Result<Box<dyn Playing>, SoundError>; }
pub trait Playing: Send { fn stop(&self); fn finished(&self) -> bool; }
pub struct SoundPlayer { /* map button_id -> Box<dyn Playing> */ } impl SoundPlayer {
  pub fn new(out: Arc<dyn AudioOut>) -> Self; pub fn toggle(&self, button_id: &str, path: &Path, volume: u8) -> Result<(), SoundError>; pub fn stop_all(&self); }
pub struct RodioOut;  // impl AudioOut bằng rodio trên luồng riêng; không có thiết bị âm thanh → SoundError::NoDevice (không panic)
```
- `import` kiểm tra kích thước, phần mở rộng `wav|mp3|ogg` và độ dài ≤ 60 s (giải mã header bằng rodio/symphonia).
- [ ] **Step 1: Test** (dùng `AudioOut` giả):
  - `toggle_starts_then_stops`;
  - `finished_sound_restarts_on_next_toggle`;
  - `two_buttons_play_in_parallel`;
  - `corrupt_sound_is_logged_not_panic`;
  - `import_rejects_long_or_large_or_bad_ext`;
  - `#[ignore] real_rodio_plays_beep`.
- [ ] **Step 2–4:** FAIL → cài → PASS. MSRV ≤ 1.90.
- [ ] **Step 5: Commit** `feat(sound): kho âm thanh và trình phát theo nút`.

### Task 5: Giao thức — mặt nút, pageId, iconGet/icon

**Files:**
- Modify: `crates/deckstudio-core/src/protocol.rs`, `tests/fixtures.rs`, `protocol/PROTOCOL.md`, `protocol/fixtures/server.layout.json`, `client.press.json`, `client.release.json`, `client.cancel.json`
- Create: `client.iconGet.json`, `server.icon.json`

**Interfaces — Produces:**
```rust
#[serde(tag = "kind", rename_all = "camelCase")] pub enum FaceView { None, Image { hash: String }, Glyph { text: String } }
ButtonView += pub face: FaceView /* #[serde(default)] = None */, pub on: bool /* default false */, pub unavailable: bool /* default false */
ClientMessage::Press/Release/Cancel += page_id: Option<String> /* #[serde(default, skip_serializing_if = "Option::is_none")] */
ClientMessage::IconGet { hash: String }   ServerMessage::Icon { hash: String, png: String }
```
- [ ] **Step 1:** Cập nhật fixture và test round-trip, gồm press cũ không có `pageId` vẫn parse. Cập nhật PROTOCOL.md: bảng message, quy tắc `pageId`, Back `__back`, giới hạn ảnh, `on`/`unavailable` dành cho đợt B.
- [ ] **Step 2–4:** FAIL → cài; sửa chỗ gọi tối thiểu để build → PASS. Test Android FixturesTest có thể đỏ tới Task 9 (ghi trong báo cáo).
- [ ] **Step 5: Commit** `feat(protocol): mặt nút, pageId và iconGet/icon`.

### Task 6: Dispatcher và server theo deck

**Files:** Modify `crates/deckstudio-core/src/{dispatcher.rs,server.rs,server/session.rs,server/publish.rs}`, `tests/{dispatcher.rs,server.rs}`; xoá `layout.rs` (chuyển phần còn dùng sang `deck.rs`). Modify `src-tauri/src/lib.rs` chỉ vừa đủ để build: mở `DeckStore`, `IconStore`, `SoundStore`, dùng `RodioOut`.

**Interfaces — Produces:**
```rust
pub trait Launcher: Send + Sync { fn launch(&self, target: &str, args: &[String]) -> Result<(), String>; fn open_url(&self, url: &str) -> Result<(), String>; }
pub struct SystemLauncher; // Windows: crate `open`/`std::process::Command` (không shell); macOS: `open -a`/`open`; Linux: `xdg-open`
InputBackend += fn media(&self, key: MediaKey) -> Result<(), InputError>;   // EnigoBackend: Windows/Linux phím media; macOS → InputError::Unsupported
DeviceSession += pub page_id: String
Dispatcher::new(deck: Arc<DeckStore>, backend, launcher: Arc<dyn Launcher>, sounds: Arc<SoundPlayer>, sound_store: Arc<SoundStore>)
Dispatcher::{press, release, cancel}(&self, s: &mut DeviceSession, page_id: Option<&str>, button_id: &str) -> …   // page_id khác s.page_id → Ok, không làm gì
pub enum Nav { Stay, Goto(String) }   // release của nút `page` trả Nav::Goto để session gửi layout mới
AgentState::new(..., deck: Arc<DeckStore>, icons: Arc<IconStore>, dispatcher deps ...)  // thay tham số page
```
- **Chạy hành động** (khi `release`, giống tap hiện nay):
  - `launch`/`url` gọi `Launcher`; lỗi thì ghi log và trả `error` (`ErrorCode::BadMessage` kèm thông điệp) cho điện thoại;
  - `media` gọi `InputBackend::media`; `sound` gọi `SoundPlayer::toggle`;
  - `page` đổi `s.page_id` (`back` về trang cha).
- **Session:**
  - phiên bắt đầu ở `home`;
  - khi `DeckStore` phát sự kiện: `release_all` rồi gửi `layout` trang hiện tại; trang không còn thì về `home`;
  - `iconGet` trả `icon` (base64url), hash lạ trả `badMessage`.
- [ ] **Step 1: Test:**
  - `stale_page_press_is_ignored`;
  - `layout_change_releases_held_keys`;
  - `page_open_and_back_per_session` (hai phiên độc lập);
  - `deleted_current_page_falls_back_home`;
  - `launch_failure_is_reported`;
  - `url_action_uses_launcher`;
  - `media_unsupported_on_macos_is_logged` (backend giả trả Unsupported → không sập);
  - `sound_toggle_via_player`;
  - `icon_get_returns_png`;
  - `unknown_icon_is_bad_message`;
  - `deck_save_pushes_layout_to_all_sessions`.

  Toàn bộ test server cũ phải xanh. Sửa lại test nào còn dựa vào `default_page()`.
- [ ] **Step 2–4:** FAIL → cài → `cargo test --workspace` PASS.
- [ ] **Step 5: Commit** `feat(core): dispatcher theo deck, trang theo phiên, hành động mới`.

### Task 7: Desktop — lệnh deck và thư viện mẫu

**Files:** Create `crates/deckstudio-core/src/presets.rs` (+ `assets/presets.json`), `src-tauri/src/deck_cmd.rs`. Modify `src-tauri/src/lib.rs`.

**Interfaces — Produces** (Tauri, camelCase):
- `get_deck() -> DeckConfig`;
- `save_deck({deck}) -> Result<(), String>`: lỗi validate trả thông điệp tiếng Anh, có id nút/trang;
- `import_icon({path}) -> String` (hash);
- `icon_data({hash}) -> String` (base64 PNG, để UI hiển thị);
- `builtin_icons() -> {name,hash}[]`;
- `import_sound({path}) -> String`;
- `list_presets() -> Preset[]`, với `Preset {id, name, group: "office"|"stream", face, action, bg}` theo `current_os()`;
- `run_action({action}) -> Result<(), String>`: chạy thử trên desktop;
- event `"deck-changed"`.

`presets.json` gồm các mục sau (phím ghi theo cả hai hệ):

| Mẫu | Windows | macOS |
|---|---|---|
| Copy | `ctrl+c` | `meta+c` |
| Cut | `ctrl+x` | `meta+x` |
| Paste | `ctrl+v` | `meta+v` |
| Undo | `ctrl+z` | `meta+z` |
| Redo | `ctrl+y` | `meta+shift+z` |
| Select all | `ctrl+a` | `meta+a` |
| Save | `ctrl+s` | `meta+s` |
| Find | `ctrl+f` | `meta+f` |
| Screenshot | `meta+shift+s` | `meta+shift+4` |
| Lock screen | `meta+l` | `ctrl+meta+q` |
| Show desktop | `meta+d` | `f11` |
| Switch window | `alt+tab` | `meta+tab` |
| New tab | `ctrl+t` | `meta+t` |
| Close tab | `ctrl+w` | `meta+w` |
| Reopen tab | `ctrl+shift+t` | `meta+shift+t` |
| Zoom in | `ctrl+=` | `meta+=` |
| Zoom out | `ctrl+-` | `meta+-` |
| Teams mute | `ctrl+shift+m` | `meta+shift+m` |
| Teams camera | `ctrl+shift+o` | `meta+shift+o` |
| Zoom mute | `alt+a` | `meta+shift+a` |
| Zoom camera | `alt+v` | `meta+shift+v` |
| Meet mute | `ctrl+d` | `meta+d` |
| Meet camera | `ctrl+e` | `meta+e` |

- Mẫu nhóm Office còn có thêm: Open browser (`url https://`), Open mail (`url mailto:` bị cấm, nên dùng `launch` Outlook trên Windows / Mail trên macOS), Open calculator (`launch calc.exe` / `Calculator`).
- Nhóm Stream: Play sound (mẫu rỗng, người dùng chọn file), Play/Pause, Next, Prev, Volume up, Volume down, Mute (đều là `media`), Mic mute (Windows `meta+alt+k`; macOS không có mặc định, ẩn).
- Kiểm tra chord parser hỗ trợ `=`/`-`/`f11`. Nếu thiếu thì thêm vào `keys.rs` kèm test.
- [ ] **Step 1: Test:**
  - `presets_all_valid_for_each_os` (mọi mẫu qua `validate` khi gắn vào một nút);
  - `presets_have_unique_ids_and_known_builtin_faces`;
  - `save_deck_error_message_names_the_button`;
  - `#[cfg(test)]` cho chuyển đổi payload.
- [ ] **Step 2–4:** FAIL → cài → `cargo test --workspace`, `cargo build -p deckstudio-desktop` PASS.
- [ ] **Step 5: Commit** `feat(desktop): lệnh deck, nhập ảnh/âm thanh, thư viện mẫu Office/Stream`.

### Task 8: Desktop UI — tab "Buttons"

**Files:** Create `src/components/buttons/{ButtonsPanel,PageTree,GridEditor,Inspector,FacePicker,ActionForm,HotkeyRecorder,PresetLibrary}.tsx`, `src/lib/deck.ts`, `src/lib/deck.test.ts`. Modify `src/App.tsx` (tab thứ ba "Buttons").

**Interfaces — Produces** (`src/lib/deck.ts`, thuần, có test):
```ts
export function validateDeck(d: DeckConfig): DeckIssue[]          // cùng luật với Rust (lỗi hiển thị trước khi lưu)
export function chordFromKeyEvent(e: {key: string; code: string; ctrlKey: boolean; altKey: boolean; shiftKey: boolean; metaKey: boolean}): string | null
export function placeButton(d: DeckConfig, pageId: string, slot: number, b: ButtonDef): DeckConfig   // thay hoặc thêm, sinh id mới duy nhất
export function moveButton(d: DeckConfig, pageId: string, from: number, to: number): DeckConfig     // đổi chỗ nếu ô đích có nút
export function reparentPage(d: DeckConfig, pageId: string, parent: string | null): DeckConfig | DeckIssue  // chặn vòng và nút ở ô 0
export function filterPresets(p: Preset[], group: 'office' | 'stream', q: string): Preset[]
export class History { push(d: DeckConfig): void; undo(): DeckConfig | null; redo(): DeckConfig | null }
```
- Bố cục và luật theo spec §5.4: cây trang bên trái, lưới ở giữa, bảng thuộc tính bên phải, thư viện mẫu ở dưới có hai tab Office/Stream.
- Ô 0 của thư mục làm mờ. Kéo-thả bằng HTML5.
- Ghi phím: nút "Record" rồi bắt `keydown`. Tổ hợp hệ thống không bắt được thì có ô nhập tay.
- Có nút Run, Save, Undo/Redo, và cảnh báo khi rời tab còn thay đổi chưa lưu.
- Lỗi hiện tại chỗ, có `role="alert"`. Không dùng `window.confirm`/`alert`/`prompt`.
- Trên macOS, chọn `media` thì hiện "Not supported on macOS yet".
- [ ] **Step 1: Test** `deck.test.ts` cho mọi hàm trên, gồm: vòng cha–con, ô 0 thư mục, id sinh duy nhất, chord từ phím (`ctrl+shift+m`, `meta+=`, phím đơn `f13`), history undo/redo.
- [ ] **Step 2–4:** FAIL → cài → `pnpm lint && pnpm test && pnpm build` PASS.
- [ ] **Step 5: Commit** `feat(ui): tab Buttons — trang, lưới, thuộc tính, mẫu Office/Stream`.

### Task 9: Android — mặt nút, cache ảnh, pageId

**Files:** Modify `protocol/Messages.kt`, `net/DeckConnection.kt`, `ui/DeckGridView.kt`, `DeckActivity.kt`, tests. Create `ui/IconCache.kt`, `ui/FaceRenderer.kt`, tests `IconCacheTest.kt`, `FaceRendererTest.kt`.

**Interfaces — Produces:**
```kotlin
// Messages: FaceView (None/Image(hash)/Glyph(text)), ButtonView.face/on/unavailable (mặc định), Press/Release/Cancel(buttonId, pageId: String? = null), IconGet(hash), Icon(hash, png)
class DeckConnection { fun press(buttonId: String, pageId: String?); fun release(...); fun cancel(...); fun iconGet(hash: String): Boolean }   // Listener.onIcon(m: Icon) {} mặc định
class IconCache(memBytes: Int, diskDir: File, diskMaxBytes: Long = 20L shl 20, maxInFlight: Int = 4, request: (String) -> Unit) {
  fun get(hash: String): Bitmap?          // bộ nhớ → đĩa; không có thì xin (không trùng, tối đa 4 đang chờ)
  fun put(hash: String, png: ByteArray)   // ghi đĩa, giải mã, báo listener vẽ lại
  var onLoaded: ((String) -> Unit)?
}
object FaceRenderer { fun plan(face: FaceView, hasBitmap: Boolean, label: String): FacePlan }   // quyết định vẽ ảnh/glyph/nhãn — thuần, test được
```
- Mọi chạm gửi kèm `pageId` của `layout` đang hiện.
- Nhận `layout` có `pageId` khác, hoặc danh sách nút khác, thì gọi `cancelAll` để huỷ chạm. Phải gửi `cancel` cho nút tap, không gửi `release`.
- Glyph vẽ cỡ 40% cạnh ô. Nhãn ở đáy. Ô `on` có viền sáng, ô `unavailable` vẽ mờ (đợt B mới dùng).
- [ ] **Step 1: Test:**
  - `FixturesTest` xanh lại (fixture mới, count đúng);
  - `IconCacheTest`: `inFlightRequestsAreCapped`, `missingIconIsNotRequestedTwice`, `diskEvictsOldestOverLimit`, `memoryLruBytes`;
  - `FaceRendererTest` cho mọi kiểu mặt, kể cả ảnh chưa tải thì dùng glyph/nhãn;
  - `DeckConnectionTest`: press kèm pageId được mã hoá, `icon` tới listener;
  - test huỷ chạm khi đổi layout.
- [ ] **Step 2–4:** FAIL → cài → `./gradlew test lint assembleDebug` PASS.
- [ ] **Step 5: Commit** `feat(android): mặt nút ảnh/chữ, cache ảnh, pageId`.

### Task 10: Kiểm đầu-cuối và tài liệu

**Files:** Create `docs/verification/2026-12-21-button-editor.md`. Modify `docs/roadmap.md`, `README.md`.

- [ ] **Step 1:** Chạy đủ kiểm tra: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `pnpm install --frozen-lockfile && pnpm lint && pnpm test && pnpm build`, `./gradlew test lint assembleDebug`, và kiểm MSRV ≤ 1.90. Tất cả phải PASS.
- [ ] **Step 2: Chạy thật trên emulator.**
  - Dùng harness tạm, không commit: server thật + DeckStore/IconStore/SoundStore trong thư mục tạm, backend in sự kiện, launcher in lệnh, cổng 8788, AVD `deck36` cổng 5556. Không đụng emulator-5554 hay cổng 8787.
  - Các ca cần chạy:
    1. lưu deck 2 trang có thư mục, điện thoại cập nhật ngay;
    2. nút ảnh hiện đúng sau `iconGet`;
    3. nút glyph/builtin;
    4. vào thư mục rồi Back;
    5. bấm nút `url`/`launch`, harness in lệnh;
    6. lưu deck lúc đang giữ nút hold thì phím được thả;
    7. `sound` toggle, ghi log phát/dừng.
  - Chụp màn hình làm bằng chứng.
- [ ] **Step 3:** Viết tài liệu kiểm thử theo mẫu file slides. Các ca sau ghi NOT RUN:
  - UI tab Buttons trên app thật;
  - phím media trên Windows;
  - `launch` thật trên Windows;
  - âm thanh qua loa thật;
  - thiết bị thật.
- [ ] **Step 4:** Cập nhật roadmap: giai đoạn 3 phần trình chỉnh nút đã triển khai, đợt B (OBS) còn lại. README: tab Buttons, `deck.json`, `icons/`, `sounds/`.
- [ ] **Step 5: Commit** `docs: kiểm thử và trạng thái trình chỉnh nút (đợt A)`.
