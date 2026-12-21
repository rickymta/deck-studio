# DeckStudio Slide thông số, lịch và việc cần làm — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Điện thoại có bốn slide vuốt ngang chung tông tối — Tổng quan, Chi tiết (thông số máy tính), Lưới nút, Lịch & việc (đồng hồ, thời tiết, lịch tháng, việc cần làm) — với dữ liệu do agent gửi qua kênh mã hoá v2 và được quản lý từ app desktop.

**Architecture:**
- **Agent:**
  - đọc cảm biến (crate mới `deckstudio-sensors`);
  - lấy thời tiết từ Open-Meteo (crate mới `deckstudio-weather`);
  - lưu thành phố, thứ tự slide và việc cần làm trong `dashboard.json` (`deckstudio-core::dashboard`);
  - đẩy các message mới tới phiên qua kênh push trong `AgentState`.
- **App desktop:** có mục Dashboard.
- **Android:** vẽ các slide bằng Canvas trong một `SlidePager` tự viết.

**Tech Stack:**
- Rust: thêm `sysinfo`, `nvml-wrapper`, `reqwest` (rustls, json).
- Tauri/React: như hiện có.
- Kotlin: Canvas, `java.text`.
- Không thêm thư viện Android.

**Spec:** [docs/superpowers/specs/2026-12-21-deckstudio-slides-design.md](../specs/2026-12-21-deckstudio-slides-design.md) · Bản mẫu: [docs/design/2026-12-21-slides-mockup.html](../../design/2026-12-21-slides-mockup.html) · Giao thức: [protocol/PROTOCOL.md](../../../protocol/PROTOCOL.md)

## Global Constraints

- **Nền tảng:**
  - Android: minSdk 21, không AndroidX, không Play Services, không WebView.
  - Rust 2024, `rust-version = "1.90"`, `unsafe_code = "forbid"`, clippy `-D warnings`. Crate mới chọn bản mới nhất build được với 1.90.
  - Mỗi lần tải thứ gì ngoài gói npm/cargo/Gradle thì hỏi trước.
- **Giao thức:**
  - `PROTOCOL_VERSION` giữ **2**. Mọi message mới chỉ đi trong pha mã hoá (sau `welcome`).
  - Điện thoại bỏ qua `type` lạ ở pha mã hoá.
  - Tên trường camelCase. Fixture mới đặt trong `protocol/fixtures/` và được test ở cả Rust lẫn Kotlin.
- **Message mới** (đúng tên):
  - `slides {order}`, `subscribe {stats}`, `stats {…StatsSnapshot}`, `statsHistory {intervalMs, points}`;
  - `weather {place, current, daily, updatedAt}`, `agenda {todos}`, `todoSet {id, done}`, `cancel {buttonId}`;
  - `layout.buttons[].mode` nhận `"tap"` | `"hold"`.
- **Id slide:** `overview`, `details`, `deck`, `agenda`. Thứ tự mặc định: overview, details, deck, agenda, tất cả bật. Luôn ≥ 1 slide bật.
- **Số liệu:**
  - Trường số có thể `null`, điện thoại hiện "—", không ẩn thẻ.
  - `disks` tối đa 4 ổ cố định (bỏ ổ mạng/ảo, ổ < 1 GB).
  - Lịch sử: vòng 720 điểm × 5 s luôn chạy. Nhịp `stats` 1 s chỉ khi có ≥ 1 phiên `subscribe stats=true`, và chỉ gửi tới các phiên đó. `statsHistory` gửi một lần khi phiên chuyển sang `subscribe stats=true`.
- **Thời tiết:**
  - Open-Meteo, chỉ gửi toạ độ qua HTTPS. Làm mới mỗi 15 phút và ngay khi đổi thành phố.
  - Lỗi: thử lại sau 1 phút, giãn gấp đôi tới tối đa 15 phút, giữ dữ liệu cũ.
  - Đơn vị °C, km/h. `daily` = 5 ngày bắt đầu từ **ngày mai**.
- **Việc cần làm:** `title` ≤ 200 ký tự, không rỗng sau trim. `note` ≤ 1000. `due` dạng "YYYY-MM-DD" hoặc null. `id` ngẫu nhiên do agent sinh. `todoSet` với id lạ → `error badMessage`, giữ kết nối.
- **`dashboard.json`:**
  - Đặt tại `dirs::config_dir()/DeckStudio/dashboard.json`.
  - Ghi nguyên tử, file hỏng thì báo lỗi lên UI và không ghi đè (giống `devices.json`).
- **Vuốt:**
  - Ngưỡng 48 dp theo phương ngang, ngang > dọc.
  - Ngón đang trên nút mà bị nhận là vuốt thì gửi `cancel` thay vì `release`.
  - Đang giữ nút `mode=hold` thì không chuyển slide.
  - `press` vẫn gửi ngay khi chạm.
- **Màn hình:** `DeckActivity` khoá `sensorLandscape`.
- **Màu:**
  - nền `#0B0D12`, thẻ `#151922`, thẻ phụ `#1B2030`, viền `#262C3B`;
  - chữ `#E8ECF4`, chữ phụ `#8A93A6`;
  - CPU `#5B8CFF`, GPU/RAM `#2FD28A`, ổ đĩa `#C86BFF`, mạng `#22D3EE`, cảnh báo `#F5B942`, cuối tuần `#F08BB4`;
  - đồng hồ vòng nhiệt độ: xanh `#2FD28A` dưới 75 °C, vàng `#F5B942` từ 75 °C, đỏ `#F0525A` từ 90 °C;
  - bo góc thẻ 14 dp, ô con 9 dp.
- **Chuỗi:** chữ cố định viết tiếng Anh, tên thứ/tháng theo locale điện thoại.
- **Hiệu năng Android:** chỉ `invalidate()` khi có dữ liệu mới hoặc mỗi phút cho đồng hồ. Không animation liên tục.

## Review Focus

1. **Vuốt bắt đầu trên nút Copy:** nút không chạy và agent không ghi sự kiện nào; vuốt trong lúc giữ Talk thì không đổi slide và F13 vẫn được giữ. Test: Task 2 `cancel_after_tap_press_runs_nothing`, Task 9 `SwipeGateTest`.
2. **Máy không có GPU NVIDIA, không đọc được nhiệt độ CPU, hoặc không có ổ nào:** snapshot có `null`/mảng rỗng, điện thoại hiện "—", không crash. Test: Task 4 `snapshot_with_missing_sensors_serializes_nulls`, Task 10 `FormatTest.nullShowsDash`.
3. **Mất Internet hoặc Open-Meteo trả lỗi/JSON lạ:** vẫn giữ thời tiết cũ, có `updatedAt` cũ; không panic. Test: Task 5 `bad_json_is_error_not_panic`, `backoff_doubles_to_15_min`.
4. **Hai điện thoại cùng mở; một máy đánh dấu xong việc:** máy kia và desktop cập nhật ngay; điện thoại không xem slide số liệu thì không nhận `stats`. Test: Task 6 `todo_set_broadcasts_agenda_to_all_sessions`, `stats_only_to_subscribed_sessions`.
5. **`dashboard.json` hỏng hoặc tắt hết slide:** UI báo lỗi, không ghi đè; tắt slide cuối cùng bị từ chối. Test: Task 3 `corrupt_file_is_reported_not_overwritten`, `cannot_disable_last_slide`.

---

## Cấu trúc file

```
crates/deckstudio-core/src/protocol.rs   (sửa) message + kiểu StatsSnapshot/Weather/Todo/SlideId
crates/deckstudio-core/src/dispatcher.rs (sửa) cancel
crates/deckstudio-core/src/dashboard.rs  (mới) DashboardStore
crates/deckstudio-core/src/server.rs     (sửa) push channel, subscribe, todoSet, cancel, statsHistory
crates/deckstudio-sensors/               (mới) SensorSource, SysinfoSource, NvmlGpu, Sampler
crates/deckstudio-weather/               (mới) Open-Meteo client, parse, WeatherService
src-tauri/src/dashboard_cmd.rs           (mới) lệnh Dashboard; lib.rs (sửa) nối sampler + weather
src/components/Dashboard*.tsx, src/lib/dashboard.ts(+test)
android/.../protocol/Messages.kt, net/DeckConnection.kt, ui/TouchTracker.kt (sửa)
android/.../slides/{SlidePager,SwipeGate,DashTheme,Format,StatsBuffer,OverviewSlide,DetailsSlide,AgendaSlide,CalendarMonth,WeatherIcons}.kt
android/.../DeckActivity.kt, AndroidManifest.xml (sửa)
```

---

### Task 1: Giao thức — kiểu và fixture mới

**Files:**
- Modify: `crates/deckstudio-core/src/protocol.rs`, `crates/deckstudio-core/src/layout.rs` (`to_message` điền `mode`), `crates/deckstudio-core/tests/fixtures.rs`, `protocol/PROTOCOL.md`, `protocol/fixtures/server.layout.json`
- Create:
  - `protocol/fixtures/server.slides.json`, `server.stats.json`, `server.stats-nulls.json`, `server.statsHistory.json`;
  - `protocol/fixtures/server.weather.json`, `server.agenda.json`;
  - `protocol/fixtures/client.subscribe.json`, `client.todoSet.json`, `client.cancel.json`.

**Interfaces — Produces** (`rename_all = "camelCase"` như các kiểu hiện có):
```rust
#[serde(rename_all = "lowercase")] pub enum ButtonMode { Tap, Hold }       // chuyển vào protocol.rs hoặc derive serde tại layout.rs; ButtonView thêm `pub mode: ButtonMode`
#[serde(rename_all = "camelCase")] pub enum SlideId { Overview, Details, Deck, Agenda }
pub struct CpuStats { pub name: String, pub load_pct: Option<f32>, pub clock_mhz: Option<u32>, pub temp_c: Option<f32>,
                      pub power_w: Option<f32>, pub voltage_v: Option<f32>, pub core_load_pct: Vec<f32> }
pub struct GpuStats { pub name: String, pub load_pct: Option<f32>, pub temp_c: Option<f32>, pub hotspot_c: Option<f32>,
                      pub power_w: Option<f32>, pub vram_used_mb: Option<u64>, pub vram_total_mb: Option<u64>, pub clock_mhz: Option<u32> }
pub struct RamStats { pub used_mb: u64, pub total_mb: u64 }
pub struct DiskStats { pub name: String, pub used_gb: u64, pub total_gb: u64 }
pub struct NetStats { pub down_bps: u64, pub up_bps: u64 }
pub struct StatsSnapshot { pub t: u64, pub cpu: CpuStats, pub gpu: Option<GpuStats>, pub ram: RamStats, pub disks: Vec<DiskStats>, pub net: NetStats }
pub struct StatsPoint { pub t: u64, pub cpu_load_pct: Option<f32>, pub gpu_load_pct: Option<f32>, pub cpu_temp_c: Option<f32>,
                        pub gpu_temp_c: Option<f32>, pub ram_pct: Option<f32>, pub down_bps: Option<u64>, pub up_bps: Option<u64> }
impl StatsPoint { pub fn from_snapshot(s: &StatsSnapshot) -> Self; }
pub struct WeatherPlace { pub name: String, pub country: String }
pub struct WeatherNow { pub temp_c: f32, pub code: u16, pub wind_kmh: f32, pub is_day: bool }
pub struct WeatherDay { pub date: String, pub code: u16, pub max_c: f32, pub min_c: f32 }
pub struct WeatherMessage { pub place: WeatherPlace, pub current: WeatherNow, pub daily: Vec<WeatherDay>, pub updated_at: u64 }
pub struct Todo { pub id: String, pub title: String, pub note: String, pub due: Option<String>, pub done: bool, pub order: u32 }
ClientMessage::{ Cancel { button_id: String }, Subscribe { stats: bool }, TodoSet { id: String, done: bool } }
ServerMessage::{ Slides { order: Vec<SlideId> }, Stats(StatsSnapshot), StatsHistory { interval_ms: u64, points: Vec<StatsPoint> },
                 Weather(WeatherMessage), Agenda { todos: Vec<Todo> } }
```
- Option fields serialize as JSON `null` (no `skip_serializing_if`).
- `Stats` and `Weather` are newtype variants flattened under the tag, like `Layout`.

- [ ] **Step 1: Viết fixture và test.**
  - Dùng đúng ví dụ JSON ở spec §5.1. `server.stats-nulls.json` có `gpu: null`, `cpu.tempC: null`, `disks: []`.
  - Mở rộng `tests/fixtures.rs`:
    - round-trip mọi fixture mới;
    - `layout_buttons_carry_mode`: `default_page().to_message()` có `ptt` là `Hold`, `copy` là `Tap`;
    - `snapshot_point_projection`: `StatsPoint::from_snapshot` với ram 19968/32768 cho `ram_pct ≈ 60.9`, và `gpu_load_pct = None` khi `gpu` là None.
- [ ] **Step 2:** `cargo test -p deckstudio-core --test fixtures` → FAIL.
- [ ] **Step 3:** Thêm các kiểu và variant. Sửa chỗ match trong `server.rs` chỉ vừa đủ để build: message mới từ client tạm thời trả `badMessage`. Task 2 và 6 sẽ nối thật.
- [ ] **Step 4:** Cập nhật `protocol/PROTOCOL.md`:
  - bảng message mới và trường `mode`;
  - quy tắc subscribe và lịch sử;
  - quy tắc `cancel`;
  - giới hạn của việc cần làm.

  Viết bằng tiếng Anh như file hiện có. Chạy `cargo test --workspace` → PASS.
- [ ] **Step 5: Commit** `feat(protocol): message slide, stats, thời tiết, việc cần làm và cancel`.

### Task 2: Dispatcher — `cancel`

**Files:** Modify `crates/deckstudio-core/src/dispatcher.rs`, `crates/deckstudio-core/src/server.rs` (route `ClientMessage::Cancel`), `crates/deckstudio-core/tests/dispatcher.rs`, `crates/deckstudio-core/tests/server.rs`

**Interfaces — Produces:** `impl Dispatcher { pub fn cancel(&self, s: &mut DeviceSession, button_id: &str) }`. Hàm không trả lỗi. Nút không đang nhấn hoặc không tồn tại thì không làm gì.

- [ ] **Step 1: Test** (`tests/dispatcher.rs`):
  - `cancel_after_tap_press_runs_nothing`: press `copy` → cancel `copy` → backend không có sự kiện nào; sau đó release `copy` cũng không chạy gì.
  - `cancel_after_hold_press_releases_key`: press `ptt` → cancel → backend ghi `Down(F13), Up(F13)`.
  - `cancel_unknown_or_idle_is_ignored`.

  `tests/server.rs`: `cancel_message_over_session_runs_nothing` qua client v2. Phiên không nhận `error` nào.
- [ ] **Step 2–4:** FAIL → cài → PASS. Clippy sạch.
- [ ] **Step 5: Commit** `feat(core): lệnh cancel để vuốt không bấm nhầm`.

### Task 3: Kho dashboard

**Files:** Create `crates/deckstudio-core/src/dashboard.rs`, `crates/deckstudio-core/tests/dashboard.rs`. Modify `lib.rs`.

**Interfaces — Produces:**
```rust
pub struct SavedPlace { pub name: String, pub country: String, pub lat: f64, pub lon: f64, pub timezone: String }   // serde camelCase
pub struct SlideSetting { pub id: SlideId, pub enabled: bool }
#[derive(thiserror::Error, Debug)] pub enum DashboardError { #[error(transparent)] Store(#[from] StoreError), #[error("{0}")] Invalid(String), #[error("not found")] NotFound }
#[derive(Clone, Debug, PartialEq)] pub enum DashboardEvent { Agenda, Slides, Place }
pub struct DashboardStore { /* Mutex<Data>, path: Option<PathBuf>, events: broadcast::Sender<DashboardEvent> */ }
impl DashboardStore {
  pub fn load_or_create(path: PathBuf) -> Result<Self, StoreError>;   pub fn in_memory() -> Self;
  pub fn place(&self) -> Option<SavedPlace>;                          pub fn set_place(&self, p: Option<SavedPlace>) -> Result<(), DashboardError>;
  pub fn slides(&self) -> Vec<SlideSetting>;                          pub fn set_slides(&self, s: Vec<SlideSetting>) -> Result<(), DashboardError>; // phải chứa đúng 4 id, mỗi id một lần, ≥1 enabled
  pub fn enabled_order(&self) -> Vec<SlideId>;
  pub fn todos(&self) -> Vec<Todo>;                                    // theo order tăng dần
  pub fn add_todo(&self, title: &str, note: &str, due: Option<String>) -> Result<Todo, DashboardError>;
  pub fn update_todo(&self, id: &str, title: &str, note: &str, due: Option<String>) -> Result<Todo, DashboardError>;
  pub fn set_done(&self, id: &str, done: bool) -> Result<(), DashboardError>;
  pub fn remove_todo(&self, id: &str) -> Result<(), DashboardError>;
  pub fn reorder_todos(&self, ids: &[String]) -> Result<(), DashboardError>; // phải là hoán vị đúng các id hiện có
  pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<DashboardEvent>;
}
```
- Dùng lại cơ chế ghi nguyên tử/0600 và `StoreError` của `devices.rs`. Tách helper ghi nguyên tử dùng chung nếu cần, không copy logic.
- File: `{"version":1,"place":…|null,"slides":[{id,enabled}…],"todos":[…]}`. File thiếu thì tạo với mặc định.
- Mỗi mutation thành công phát đúng event: Agenda, Slides hoặc Place.

- [ ] **Step 1: Test:**
  - `defaults_have_four_slides_all_enabled_in_order`;
  - `add_update_done_remove_todo_roundtrip_persists`;
  - `title_validation` (rỗng sau trim, 201 ký tự → Invalid);
  - `due_must_be_yyyy_mm_dd` (`"2026-12-31"` ok, `"31/12"` → Invalid);
  - `reorder_requires_exact_permutation`;
  - `cannot_disable_last_slide`;
  - `set_slides_rejects_duplicates_or_missing`;
  - `corrupt_file_is_reported_not_overwritten`;
  - `mutations_emit_events`;
  - `unknown_id_is_not_found`.
- [ ] **Step 2–4:** FAIL → cài → PASS.
- [ ] **Step 5: Commit** `feat(core): kho dashboard cho thành phố, slide và việc cần làm`.

### Task 4: Crate cảm biến

**Files:** Create `crates/deckstudio-sensors/{Cargo.toml,src/lib.rs,src/sysinfo_source.rs,src/nvml.rs,tests/sampler.rs}` and `crates/deckstudio-core/src/history.rs` (`History` lives in core so the server can send `statsHistory`; sensors re-exports it). Add to workspace members/deps.

**Interfaces:**
- **Consumes:** `StatsSnapshot`, `StatsPoint` (Task 1).
- **Produces:**
```rust
pub trait SensorSource: Send { fn sample(&mut self, now_ms: u64) -> StatsSnapshot; }
pub struct SystemSource { /* sysinfo::System, Disks, Networks, Components, Option<NvmlGpu>, last net totals + instant */ }
impl SystemSource { pub fn new() -> Self; }               // NVML không nạp được → gpu luôn None, chỉ log debug một lần
impl SensorSource for SystemSource {}
pub const HISTORY_INTERVAL_MS: u64 = 5_000; pub const HISTORY_LEN: usize = 720;
pub struct History { /* VecDeque<StatsPoint> */ }
impl History { pub fn new() -> Self; pub fn push(&mut self, p: StatsPoint); pub fn points(&self) -> Vec<StatsPoint>; }
pub fn pick_disks(all: &[(String, u64 /*total bytes*/, u64 /*avail*/, bool /*removable*/, bool /*network or virtual*/)]) -> Vec<DiskStats>;
pub fn net_rate(prev_total: u64, now_total: u64, elapsed_ms: u64) -> u64;   // byte/s, wrap/reset → 0
```
- `nvml-wrapper` nạp động. Mọi lỗi NVML → `None`, không panic.
- CPU `temp_c` lấy từ `Components` có nhãn chứa "cpu"/"package"/"tctl"/"core" (lấy max). Không có thì `None`.
- `power_w` và `voltage_v` của CPU luôn `None` ở v1.

- [ ] **Step 1: Test:**
  - `snapshot_with_missing_sensors_serializes_nulls`: dùng một `SensorSource` giả. JSON có `"gpu":null`, `"tempC":null`.
  - `history_is_capped_at_720` (push 800 → còn 720, giữ 720 điểm mới nhất).
  - `pick_disks_filters_and_caps`: bỏ removable/network/< 1 GB, tối đa 4, sắp theo total giảm dần, `used_gb = (total - avail) / 1e9` làm tròn.
  - `net_rate_handles_reset`: now < prev → 0; 1 MB trong 1000 ms → 1_000_000.
  - `#[ignore] real_system_sample_has_ram`: `SystemSource::new().sample()` có `ram.total_mb > 0`. Chạy tay một lần và ghi kết quả.
- [ ] **Step 2–4:** FAIL → cài → PASS. Chạy bài `--ignored` trên máy dev.
- [ ] **Step 5: Commit** `feat(sensors): đọc thông số máy tính và lịch sử 1 giờ`.

### Task 5: Crate thời tiết

**Files:** Create `crates/deckstudio-weather/{Cargo.toml,src/lib.rs,src/open_meteo.rs,src/service.rs,tests/parse.rs,tests/fixtures/forecast.json,tests/fixtures/geocode.json}`.

**Interfaces:**
- **Consumes:** `SavedPlace` (Task 3), `WeatherMessage` and related types (Task 1).
- **Produces:**
```rust
pub struct PlaceCandidate { pub name: String, pub country: String, pub admin1: Option<String>, pub lat: f64, pub lon: f64, pub timezone: String }
pub fn geocode_url(query: &str) -> String;     // https://geocoding-api.open-meteo.com/v1/search?name=<enc>&count=5&language=vi&format=json
pub fn forecast_url(p: &SavedPlace) -> String; // https://api.open-meteo.com/v1/forecast?latitude=..&longitude=..&current=temperature_2m,weather_code,wind_speed_10m,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=<enc tz>&forecast_days=6&wind_speed_unit=kmh
pub fn parse_geocode(json: &str) -> Result<Vec<PlaceCandidate>, WeatherError>;      // không có "results" → Ok(vec![])
pub fn parse_forecast(json: &str, place: &SavedPlace, now_ms: u64) -> Result<WeatherMessage, WeatherError>; // daily bỏ ngày đầu (hôm nay), lấy 5 ngày
#[derive(thiserror::Error, Debug)] pub enum WeatherError { Http(String), Parse(String) }
pub struct Backoff { /* current */ } impl Backoff { pub fn new() -> Self; pub fn on_error(&mut self) -> Duration; pub fn on_success(&mut self) -> Duration; } // lỗi: 60s,120s,240s,…≤900s; thành công: 900s và reset
pub async fn search_places(client: &reqwest::Client, query: &str) -> Result<Vec<PlaceCandidate>, WeatherError>;
pub async fn fetch_forecast(client: &reqwest::Client, p: &SavedPlace) -> Result<WeatherMessage, WeatherError>;
```
- `reqwest` dùng `default-features = false, features = ["rustls-tls", "json"]`, timeout 10 s.
- Test **không** gọi mạng. File fixture là JSON mẫu đúng định dạng Open-Meteo, chỉ cần các trường dùng tới.

- [ ] **Step 1: Test:**
  - `parse_forecast_maps_current_and_five_days`;
  - `parse_geocode_empty_results`;
  - `bad_json_is_error_not_panic` (cả JSON thiếu trường);
  - `backoff_doubles_to_15_min` (60, 120, 240, 480, 900, 900; on_success → 900 rồi lỗi lại 60);
  - `urls_encode_query_and_timezone` ("Hà Nội" và "Asia/Ho_Chi_Minh" được percent-encode).
  - `#[ignore] live_search_hanoi`: chạy tay một lần, ghi kết quả.
- [ ] **Step 2–4:** FAIL → cài → PASS.
- [ ] **Step 5: Commit** `feat(weather): client Open-Meteo`.

### Task 6: Server — đẩy slide, số liệu, thời tiết, việc cần làm

**Files:** Modify `crates/deckstudio-core/src/server.rs` (tách phần push sang `src/push.rs` nếu server.rs vượt ~900 dòng), `crates/deckstudio-core/tests/server.rs`, `tests/support/client.rs`. Modify `src-tauri/src/lib.rs` chỉ vừa đủ để build với chữ ký mới.

**Interfaces:**
- **Consumes:** Task 1–3.
- **Produces:**
```rust
impl AgentState {
  // new() thêm tham số `dashboard: Arc<DashboardStore>` (sau `pairing`)
  pub fn dashboard(&self) -> &Arc<DashboardStore>;
  pub fn stats_subscribers(&self) -> usize;              // số phiên đang subscribe stats=true
  pub fn publish_stats(&self, s: StatsSnapshot);          // gửi tới phiên đã subscribe
  pub fn push_history(&self, p: StatsPoint);              // vào History dùng chung (HISTORY_LEN 720 — định nghĩa lại hằng ở core hoặc nhận cap qua tham số)
  pub fn publish_weather(&self, w: WeatherMessage);       // lưu bản mới nhất + gửi tới mọi phiên
}
```
- Sau `layout`, phiên nhận lần lượt `slides`, rồi `weather` (nếu đã có), rồi `agenda`.
- Mỗi `DashboardEvent::Agenda` hoặc `Slides` thì gửi lại message tương ứng tới mọi phiên.
- `Subscribe { stats: true }` chuyển từ false sang true thì gửi `statsHistory {intervalMs: 5000, points}`.
- `TodoSet`: `set_done`; NotFound → `badMessage`; thành công thì agenda được phát qua event, kể cả tới phiên gửi.
- Gửi push qua cùng đường mã hoá như reply hiện có. Mỗi phiên dùng một kênh nhận có giới hạn. Phiên đọc chậm bị bỏ `stats` cũ, không bị chặn.
- Dùng `deckstudio_core::history::History` (Task 4) cho vòng lịch sử dùng chung; crate sensors chỉ gọi `push_history`.

- [ ] **Step 1: Test:**
  - `after_layout_session_gets_slides_weather_agenda`;
  - `stats_only_to_subscribed_sessions` (hai phiên, chỉ một subscribe);
  - `subscribe_sends_history_once`;
  - `todo_set_broadcasts_agenda_to_all_sessions`;
  - `todo_set_unknown_id_is_bad_message_and_keeps_session`;
  - `slides_change_is_pushed`;
  - `slow_reader_does_not_block_stats` (một phiên không đọc, phiên kia vẫn nhận đều).
- [ ] **Step 2–4:** FAIL → cài → PASS. Toàn bộ test server cũ vẫn xanh.
- [ ] **Step 5: Commit** `feat(core): đẩy slide, số liệu, thời tiết và việc cần làm tới điện thoại`.

### Task 7: Desktop — nối sampler, thời tiết và lệnh Dashboard

**Files:** Create `src-tauri/src/dashboard_cmd.rs`. Modify `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`.

**Interfaces:**
- **Consumes:** Task 3–6.
- **Produces** (lệnh Tauri, serde camelCase, lỗi là `Err(String)`):
  - `search_places(query) -> Vec<PlaceCandidate>`, `set_place(place: Option<SavedPlace>)`, `get_place() -> Option<SavedPlace>`, `weather_now() -> Option<WeatherMessage>`;
  - `list_todos() -> Vec<Todo>`, `add_todo(title, note, due) -> Todo`, `update_todo(id, title, note, due) -> Todo`, `set_todo_done(id, done)`, `remove_todo(id)`, `reorder_todos(ids)`;
  - `get_slides() -> Vec<SlideSetting>`, `set_slides(slides)`;
  - event `"dashboard-changed"` với payload `{kind: "agenda"|"slides"|"place"|"weather"}`.
- `DashboardStore::load_or_create(dirs::config_dir()/DeckStudio/dashboard.json)`. Lỗi thì hiện lên UI như lỗi kho thiết bị.
- **Sampler:** task tokio. Mỗi 5 s: `push_history(StatsPoint::from_snapshot(sample))`. Mỗi 1 s khi `stats_subscribers() > 0`: `publish_stats(sample)`. Chỉ một `SystemSource`, chạy `spawn_blocking` hoặc trên luồng riêng.
- **Weather:** task theo `Backoff` + `DashboardEvent::Place` (đổi thành phố thì làm mới ngay). Thành công: `publish_weather` + emit `weather`.
- **Thoát app:** cả hai task dừng khi `shutdown()` (I3).
- [ ] **Step 1: Test:**
  - `#[cfg(test)]`: `event_kind_payload_is_camel_case`;
  - `sampler_cadence`: tách logic nhịp thành hàm thuần `due_ticks(elapsed_ms, subscribers) -> (history: bool, stats: bool)` và test.
- [ ] **Step 2–4:** FAIL → cài → PASS. `cargo build -p deckstudio-desktop` và clippy sạch.
- [ ] **Step 5: Commit** `feat(desktop): sampler, thời tiết và lệnh Dashboard`.

### Task 8: Desktop UI — mục Dashboard

**Files:** Create `src/components/DashboardPanel.tsx`, `src/components/TodoEditor.tsx`, `src/components/PlacePicker.tsx`, `src/components/SlideOrder.tsx`, `src/lib/dashboard.ts`, `src/lib/dashboard.test.ts`. Modify `src/App.tsx` (thêm tab "Devices" | "Dashboard", giữ nguyên nội dung cũ ở "Devices").

**Interfaces:**
- **Consumes:** lệnh và event của Task 7.
- **Produces** (`src/lib/dashboard.ts`):
```ts
export function sortTodos<T extends { done: boolean; order: number }>(t: T[]): T[]   // chưa xong trước, rồi order
export function moveSlide(s: SlideSetting[], index: number, dir: -1 | 1): SlideSetting[]
export function canToggle(s: SlideSetting[], index: number): boolean                  // false nếu là slide bật cuối cùng
export function validateTodo(title: string, note: string, due: string): string | null // trả thông báo lỗi tiếng Anh hoặc null
export function placeLabel(p: { name: string; admin1?: string | null; country: string }): string // "Hà Nội, Việt Nam" hoặc "Springfield, Illinois, United States"
```
UI:
- **Đọc dữ liệu:** gọi lại dữ liệu khi mount và mỗi `dashboard-changed`, theo mẫu listener an toàn khi unmount của `DeviceList`.
- **PlacePicker:** debounce 400 ms, tối đa 5 kết quả, chọn thì `set_place`. Hiện thời tiết hiện tại nếu có. Nút "Clear".
- **TodoEditor:**
  - form có tiêu đề, ghi chú, ngày hạn (`<input type="date">`);
  - danh sách có ô xong, sửa tại chỗ, xoá (xác nhận hai bước trong app, không `window.confirm`), lên/xuống để sắp xếp.
- **SlideOrder:** bốn dòng gồm công tắc và nút lên/xuống, tên "Overview" / "Details" / "Buttons" / "Calendar & to-dos".
- **Giao diện:** cùng tông tối của app hiện tại (Tailwind zinc).
- [ ] **Step 1: Test:** `dashboard.test.ts` cover mọi hàm trên, gồm biên: title 200/201 ký tự, due sai, slide bật cuối cùng, di chuyển ở đầu/cuối danh sách.
- [ ] **Step 2–4:** FAIL → cài → `pnpm lint && pnpm test && pnpm build` PASS.
- [ ] **Step 5: Commit** `feat(ui): mục Dashboard — thời tiết, việc cần làm, thứ tự slide`.

### Task 9: Android — message, kết nối, cancel và cử chỉ vuốt

**Files:**
- Modify: `protocol/Messages.kt`, `net/DeckConnection.kt`, `ui/TouchTracker.kt`, `ui/DeckGridView.kt`, test `protocol/FixturesTest.kt`, `net/DeckConnectionTest.kt`, `ui/TouchTrackerTest.kt`
- Create: `slides/SwipeGate.kt`, test `slides/SwipeGateTest.kt`

**Interfaces — Produces:**
```kotlin
// Messages.kt: ButtonView thêm `val mode: String = "tap"`; Slides(order: List<String>), Stats(snapshot fields như Rust, nullable), StatsHistory(intervalMs: Long, points: List<StatsPoint>),
// Weather(place, current, daily, updatedAt), Agenda(todos: List<Todo>); client: Subscribe(stats: Boolean), TodoSet(id: String, done: Boolean), Cancel(buttonId: String)
class DeckConnection { fun cancel(buttonId: String): Boolean; fun subscribe(stats: Boolean): Boolean; fun todoSet(id: String, done: Boolean): Boolean }
interface Listener { /* thêm, có thân rỗng mặc định */ fun onSlides(m: Slides) {}; fun onStats(m: Stats) {}; fun onStatsHistory(m: StatsHistory) {}; fun onWeather(m: Weather) {}; fun onAgenda(m: Agenda) {} }
class TouchTracker(onPress, onRelease, onCancel: (String) -> Unit) { fun cancelAll(); fun cancelForSwipe(): Unit; fun holdingHold(modeOf: (String) -> String?): Boolean }
class SwipeGate(private val thresholdPx: Float) {
  enum class Result { NONE, SWIPE_LEFT, SWIPE_RIGHT, BLOCKED }
  fun down(x: Float, y: Float); fun move(x: Float, y: Float, holdActive: Boolean): Result; fun up(): Result; fun reset()
}
```
- `SwipeGate`:
  - Một cử chỉ thành swipe khi |dx| ≥ ngưỡng và |dx| > |dy|.
  - `holdActive` thì trả `BLOCKED` và cử chỉ đó không bao giờ thành swipe.
  - Hướng: dx âm là `SWIPE_LEFT` (sang slide sau).
- **Thả nút khi vuốt:** `cancelForSwipe()` gửi `cancel` cho mọi nút đang giữ **không phải** `hold`. Nút `hold` thì không bao giờ có swipe.

- [ ] **Step 1: Test:**
  - `FixturesTest`: round-trip mọi fixture mới, và `server.stats-nulls.json` parse được.
  - `DeckConnectionTest`:
    - `stats_and_agenda_reach_listener`;
    - `cancel_subscribe_todoSet_are_encrypted_binary`;
    - `unknown_encrypted_type_is_ignored`.
  - `SwipeGateTest`:
    - `small_move_is_none`;
    - `horizontal_past_threshold_is_swipe`;
    - `vertical_dominant_is_none`;
    - `hold_active_blocks_whole_gesture`;
    - `direction_sign`.
  - `TouchTrackerTest`:
    - `cancel_for_swipe_sends_cancel_not_release`;
    - `holding_hold_detects_mode`.
- [ ] **Step 2–4:** FAIL → cài → `./gradlew test lint` PASS.
- [ ] **Step 5: Commit** `feat(android): message slide, cancel khi vuốt và cổng cử chỉ`.

### Task 10: Android — SlidePager, chủ đề và hai slide thông số

**Files:**
- Create: `slides/SlidePager.kt`, `slides/DashTheme.kt`, `slides/Format.kt`, `slides/StatsBuffer.kt`, `slides/OverviewSlide.kt`, `slides/DetailsSlide.kt`, test `slides/FormatTest.kt`, `slides/StatsBufferTest.kt`
- Modify: `DeckActivity.kt`, `AndroidManifest.xml` (`android:screenOrientation="sensorLandscape"` cho DeckActivity)

**Interfaces:**
- **Consumes:** Task 9.
- **Produces:**
```kotlin
object DashTheme { /* các màu Global Constraints dạng Int + dp helper */ fun tempColor(c: Float?): Int }
object Format { fun pct(v: Float?): String /* "6.1 %" | "—" */; fun temp(v: Float?): String /* "46°" */; fun mb(used: Long?, total: Long?): String /* "19.5 / 32 GB" */
               fun rate(bps: Long?): String /* "3.7 MB/s", "640 KB/s" */; fun ghz(mhz: Int?): String; fun watts(v: Float?): String }
class StatsBuffer(capacity: Int = 720) { fun seed(points: List<StatsPoint>); fun add(p: StatsPoint); fun series(sel: (StatsPoint) -> Number?): FloatArray /* NaN cho null */; fun lastMinutes(n: Int): List<StatsPoint> }
class SlidePager(ctx: Context) : ViewGroup { fun setSlides(ids: List<String>, viewFor: (String) -> View); var onSlideChanged: ((String) -> Unit)?; fun current(): String? }
class OverviewSlide(ctx) : View { fun update(s: Stats, buf: StatsBuffer) }   // kiểu B
class DetailsSlide(ctx) : View { fun update(s: Stats, buf: StatsBuffer) }    // kiểu A
```
- **SlidePager:**
  - nhận touch, dùng `SwipeGate`, chuyển slide có hiệu ứng trượt ngắn (≤ 200 ms, chỉ khi chuyển);
  - chấm chỉ trang ở đáy;
  - nhớ slide hiện tại qua `onSaveInstanceState` và `SharedPreferences` (mở lại app thì về đúng slide cuối cùng đã xem, nếu slide đó còn bật);
  - gọi `DeckGridView.cancelForSwipe()` khi swipe bắt đầu trên lưới.
  - Lưới chưa nhận `slides` thì chỉ có `deck`.
- **DeckActivity:**
  - **Gửi subscribe:** `subscribe(true)` khi slide hiện tại là `overview`/`details` và activity đang resumed; `false` khi rời slide hoặc `onPause`. Lặp lại sau mỗi lần welcome nếu vẫn đang ở slide đó.
  - **Nhận dữ liệu:** `onStatsHistory` seed buffer, `onStats` add rồi update slide đang hiện.
  - **Bố cục:** vẽ theo bản mẫu kiểu A/B tông tối, co giãn theo kích thước view (không số pixel cứng), trường null hiện "—".
- [ ] **Step 1: Test:**
  - `FormatTest`: `nullShowsDash`, đơn vị rate (999 B/s → "999 B/s", 3_880_000 → "3.7 MB/s"), mb dùng GB khi ≥ 1024 MB, temp làm tròn;
  - `DashTheme.tempColor` (74.9 xanh, 75 vàng, 90 đỏ, null xám);
  - `StatsBufferTest`: giới hạn 720, seed rồi add, series có NaN cho null, `lastMinutes(5)` ở 5 s/điểm = 60 điểm.
- [ ] **Step 2–4:** FAIL → cài → `./gradlew test lint assembleDebug` PASS.
- [ ] **Step 5: Commit** `feat(android): trình chuyển slide và hai slide thông số`.

### Task 11: Android — slide Lịch & việc

**Files:** Create `slides/AgendaSlide.kt`, `slides/CalendarMonth.kt`, `slides/WeatherIcons.kt`, test `slides/CalendarMonthTest.kt`, `slides/WeatherIconsTest.kt`. Modify `DeckActivity.kt` (nối `onWeather`/`onAgenda`/`todoSet`).

**Interfaces — Produces:**
```kotlin
object CalendarMonth { data class Cell(val day: Int, val inMonth: Boolean, val weekend: Boolean, val isToday: Boolean, val hasTodo: Boolean)
  fun build(year: Int, month0: Int, firstDayOfWeek: Int /* Calendar.MONDAY... */, today: java.util.Calendar, dueDates: Set<String>): List<List<Cell>> } // luôn 6 hàng × 7
enum class WxIcon { CLEAR, PARTLY, CLOUDY, FOG, DRIZZLE, RAIN, SNOW, STORM }
object WeatherIcons { fun forCode(code: Int): WxIcon; fun draw(c: Canvas, icon: WxIcon, isDay: Boolean, bounds: RectF, paint: Paint) }
class AgendaSlide(ctx) : View { fun setWeather(w: Weather?); fun setAgenda(a: Agenda); var onToggle: ((id: String, done: Boolean) -> Unit)?; fun tickMinute() }
```
- **Mã WMO:** 0 → CLEAR; 1–2 → PARTLY; 3 → CLOUDY; 45, 48 → FOG; 51–57 → DRIZZLE; 61–67, 80–82 → RAIN; 71–77, 85–86 → SNOW; 95–99 → STORM; khác → CLOUDY.
- **Bố cục:** theo bản mẫu slide 3. Đồng hồ HH:mm đổi mỗi phút bằng một `postDelayed` canh tới đầu phút.
- **Thời tiết:**
  - không có dữ liệu thì hiện "Set a city in DeckStudio on your computer";
  - dữ liệu cũ hơn 3 giờ thì hiện thêm "updated N h ago".
- **Lịch:**
  - ngày có việc chưa xong được gạch chân vàng;
  - mũi tên đổi tháng;
  - tên tháng/thứ lấy từ `java.text.DateFormatSymbols` theo locale.
- **Danh sách việc:**
  - chưa xong trước, rồi theo `order`;
  - chạm ô vuông thì đổi ngay trên máy và gọi `onToggle`, agent xác nhận bằng `agenda`;
  - danh sách dài thì cuộn dọc trong khung (xử lý cuộn trong view, không chặn vuốt ngang của pager).
- [ ] **Step 1: Test:**
  - `CalendarMonthTest`:
    - tháng 2/2028 (nhuận, 29 ngày);
    - tuần bắt đầu T2 so với CN;
    - 6 hàng;
    - `isToday`;
    - `hasTodo` từ dueDates;
    - ô ngoài tháng có `inMonth=false`.
  - `WeatherIconsTest`: bảng mã trên, gồm 0, 3, 45, 61, 75, 95, 999.
- [ ] **Step 2–4:** FAIL → cài → `./gradlew test lint assembleDebug` PASS.
- [ ] **Step 5: Commit** `feat(android): slide lịch, thời tiết và việc cần làm`.

### Task 12: Kiểm đầu-cuối và tài liệu

**Files:** Create `docs/verification/2026-12-21-slides.md`. Modify `docs/roadmap.md`, `README.md`.

- [ ] **Step 1:** Chạy đủ kiểm tra:
  - `pnpm install --frozen-lockfile && pnpm lint && pnpm test && pnpm build`;
  - `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`;
  - từ `android/`: `./gradlew test lint assembleDebug`.

  Tất cả phải PASS.
- [ ] **Step 2: Chạy thật trên emulator.**
  - Dùng harness tạm, không commit. Harness gồm server thật + `SystemSource` thật + `DashboardStore` trong thư mục tạm, cổng 8788, AVD `deck36` cổng 5556. Không đụng emulator-5554 hay app ở cổng 8787.
  - Ca cần chạy:
    1. bốn slide hiện đúng thứ tự, vuốt qua lại;
    2. slide số liệu cập nhật mỗi giây và có biểu đồ lịch sử;
    3. vuốt bắt đầu trên nút Copy thì harness không ghi sự kiện nào;
    4. giữ Talk rồi vuốt thì không chuyển slide và F13 vẫn giữ;
    5. thêm việc trong store của harness, điện thoại cập nhật; chạm đánh dấu xong thì harness thấy `done`;
    6. đặt thành phố "Hà Nội" thì thời tiết hiện (cần Internet trên máy dev);
    7. rời slide số liệu thì harness ngừng gửi `stats`.
  - Chụp màn hình làm bằng chứng.
- [ ] **Step 3:** Viết `docs/verification/2026-12-21-slides.md` theo mẫu file giai đoạn 2. Các ca sau ghi NOT RUN:
  - UI Dashboard trên app desktop thật;
  - GPU NVIDIA thật trên Windows;
  - pin và nhiệt khi để slide Tổng quan 30 phút trên điện thoại thật;
  - nhiều điện thoại cùng lúc trên thiết bị thật.
- [ ] **Step 4:** Cập nhật `docs/roadmap.md`: ghi slide vuốt, slide thông số, thời tiết, việc cần làm là đã triển khai, kèm link tài liệu kiểm thử. Cập nhật README: mục Dashboard, `dashboard.json`, Open-Meteo.
- [ ] **Step 5: Commit** `docs: kiểm thử và trạng thái slide thông số, lịch và việc cần làm`.
