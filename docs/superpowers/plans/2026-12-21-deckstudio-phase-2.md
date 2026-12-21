# DeckStudio Giai đoạn 2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Chỉ điện thoại đã ghép nối bằng QR mới điều khiển được máy tính. Mọi message sau bắt tay được mã hoá và chống phát lại. Điện thoại tự nối lại (kể cả khi IP agent đổi), và agent chạy nền trong khay hệ thống.

**Architecture:**
- **Mật mã:** thuần, không trạng thái, nằm trong `deckstudio-core::crypto`. Phía Kotlin có bản tương đương. Cả hai bên kiểm cùng một file vector `protocol/fixtures/crypto.vectors.json`.
- **Agent:** giữ danh sách thiết bị (`devices.json`) và một phiên ghép nối dùng một lần. `run_session` đổi thành máy trạng thái: `pair`/`hello` → `challenge` → `auth` → khung nhị phân AES-256-GCM có bộ đếm.
- **Desktop (Tauri):** hiện QR, danh sách thiết bị, thu hồi, khay hệ thống, chạy cùng hệ điều hành.
- **Android:** quét QR (Camera1 + zxing-core), lưu thông tin ghép nối, nối lại có backoff, tìm lại agent bằng mDNS.

**Tech Stack:**
- **Rust:** thêm `hmac`, `sha2`, `hkdf`, `aes-gcm`, `rand`, `base64`, `dirs`, `mdns-sd`, `qrcode`, `tokio-util` (CancellationToken), `tempfile` (dev). Chọn bản mới nhất chạy được với `rust-version = "1.90"`.
- **Tauri:** tính năng `tray-icon`, `tauri-plugin-autostart`.
- **Android:** `javax.crypto` (HmacSHA256, AES/GCM/NoPadding), okio (đi kèm OkHttp) cho base64url, `com.google.zxing:core` 3.5.x, `android.hardware.Camera`, `NsdManager`.

**Spec:** [docs/superpowers/specs/2026-12-20-deckstudio-design.md](../specs/2026-12-20-deckstudio-design.md) §6–8 · Lộ trình: [docs/roadmap.md](../../roadmap.md) Giai đoạn 2 · Kế hoạch trước: [2026-12-20-deckstudio-phase-0-1.md](2026-12-20-deckstudio-phase-0-1.md)

## Global Constraints

Giữ nguyên các ràng buộc của kế hoạch giai đoạn 0–1:
- minSdk 21, không AndroidX, không Play Services.
- Rust 2024, `rust-version = "1.90"`, `unsafe_code = "forbid"`, clippy `-D warnings`.
- Cổng `8787` / `DECKSTUDIO_PORT`; chuỗi UI bằng tiếng Anh.
- Tải thứ gì ngoài gói npm/cargo/Gradle thì hỏi trước.

Phần thêm cho giai đoạn này:

- **Phiên bản giao thức:** `PROTOCOL_VERSION = 2`. Client gửi `hello` với `protocol: 1` nhận `error unsupportedProtocol` rồi bị đóng.
- **Mã hoá chuỗi byte:** mọi chuỗi byte trong JSON dùng **base64url không padding** (RFC 4648 §5): secret, nonce, proof, mac, token, agentId.
- **Kích thước:**
  - bí mật ghép nối 32 byte ngẫu nhiên (OS RNG);
  - `nonce` của `pair`, `nonceC`, `nonceS`: mỗi cái 16 byte;
  - token 32 byte;
  - `agentId` 16 byte ngẫu nhiên, sinh một lần và lưu trong `devices.json`.
- **Hằng số mật mã (chép nguyên văn, hai phía phải khớp từng byte):**
  - `proof = HMAC-SHA256(key = secret, msg = utf8(deviceId) ‖ pairNonce)`
  - `token = HKDF-SHA256(ikm = secret, salt = rỗng, info = utf8("deckstudio/v2/token/" + deviceId), L = 32)`
  - `mac = HMAC-SHA256(key = token, msg = nonceC ‖ nonceS)`
  - `c2sKey = HKDF-SHA256(ikm = token, salt = nonceC ‖ nonceS, info = utf8("deckstudio/v2/c2s"), L = 32)`
  - `s2cKey`: như `c2sKey`, với `info = utf8("deckstudio/v2/s2c")`.
  - Khung mã hoá: AES-256-GCM, tag 16 byte, `nonce(12) = 4 byte 0x00 ‖ counter u64 big-endian`, `AAD = utf8("deckstudio/v2")`. Dữ liệu trên dây = `ciphertext ‖ tag`, không gửi kèm nonce.
  - Mỗi chiều có bộ đếm riêng, bắt đầu từ 0 và tăng 1 sau mỗi khung.
- **Chia hai pha trên dây:**
  - Pha bắt tay (`pair`, `paired`, `hello`, `challenge`, `auth` và `error` của bắt tay) là **khung text JSON rõ**.
  - Từ `welcome` trở đi mọi message là **khung binary đã mã hoá**, nội dung là JSON. `welcome` là khung s2c số 0.
  - Ở pha mã hoá, gặp khung text, khung không giải mã được, hoặc bộ đếm sai/lặp: agent **đóng ngay**, không trả `error`, và thả mọi phím.
  - Điện thoại xử lý tương tự: đóng và báo lỗi.
- **Ghép nối:**
  - QR có dạng `deckstudio://pair?host=<ip>&port=<port>&secret=<b64>&fp=<agentId>`.
  - Bí mật hết hạn sau **120 s** và chỉ dùng một lần: dùng thành công là hết.
  - `proof` sai không làm mất bí mật.
  - Bắt đầu ghép nối mới thì bí mật cũ bị huỷ.
- **Thời hạn bắt tay:** mỗi bước chờ message của điện thoại (bước đầu, `hello` sau `paired`, `auth` sau `challenge`) có hạn **5 s**. Idle timeout 6 s giữ nguyên ở pha mã hoá.
- **Lọc theo IP nguồn:** agent vẫn bind `0.0.0.0` nhưng trả HTTP 403 cho kết nối có IP nguồn ngoài các dải sau:
  - IPv4: loopback, RFC 1918 (`10/8`, `172.16/12`, `192.168/16`), link-local `169.254/16`, CGNAT `100.64/10`;
  - IPv6: loopback `::1`, ULA `fc00::/7`, link-local `fe80::/10`.

  Đây là cách làm mục 6 của spec ("chỉ LAN và loopback").
- **File lưu thiết bị:** `dirs::config_dir()/DeckStudio/devices.json`.
  - Ghi nguyên tử (ghi file tạm rồi rename). Trên Unix đặt quyền `0600`.
  - File hỏng thì **không ghi đè**: agent báo lỗi lên UI và không chạy server.
- **mDNS:** loại dịch vụ `_deckstudio._tcp.local.`, TXT `id=<agentId>`, `v=2`.
- **Nối lại trên Android:**
  - Độ trễ 1 s, 2 s, 4 s, 8 s rồi giữ ở 15 s, mỗi lần ±20% ngẫu nhiên. Về lại 1 s sau mỗi `welcome`.
  - Sau 2 lần nối thất bại liên tiếp thì tìm mDNS trong 5 s.
  - Gặp `unknownDevice` hoặc `authFailed`: **không** thử lại, báo cần ghép nối lại.
- **Một agent trên mỗi điện thoại:** ghép nối lại thì thay agent cũ (quyết định của Claude cho v1).

## Review Focus

1. **Khung bị phát lại, sửa hoặc đảo thứ tự ở pha mã hoá:**
   - Chuyện có thể xảy ra: kẻ tấn công trong LAN gửi lại một khung `press` cũ.
   - Mong đợi: agent đóng phiên, không chạy hành động, thả phím đang giữ.
   - Test ở Task 5: `replayed_frame_closes_session`, `tampered_frame_closes_session`, `text_frame_after_auth_closes_session`.
2. **Thu hồi thiết bị đang kết nối và đang giữ phím `hold`:**
   - Mong đợi: phiên bị đóng ngay, phím được thả, lần nối sau nhận `unknownDevice`.
   - Test ở Task 5: `revoking_connected_device_closes_session_and_releases_keys`.
3. **QR hết hạn, QR bị quét hai lần, hoặc máy thứ hai quét cùng QR:**
   - Mong đợi: lần sau nhận `pairingFailed`, không ai có token.
   - Test ở Task 3 và Task 5: `second_pair_with_same_secret_fails`.
4. **Agent cài lại (mất `devices.json`) hoặc IP agent đổi:**
   - Mong đợi: điện thoại không thử lại vô hạn khi bị từ chối, và tự tìm agent mới qua mDNS khi chỉ đổi IP.
   - Test ở Task 10 (`unknown_device_reports_auth_rejected`) và Task 12 (`ReconnectPolicyTest`, `AgentMatcherTest`).
5. **`devices.json` hỏng hoặc không ghi được:**
   - Mong đợi: không âm thầm xoá danh sách ghép nối; UI hiện lỗi.
   - Test ở Task 2: `corrupt_file_is_reported_not_overwritten`, `save_failure_keeps_memory_unchanged`.

---

## Cấu trúc file

```
crates/deckstudio-core/src/
  crypto.rs      derive_token, pair_proof, auth_mac, session_keys, FrameCipher, b64e/b64d
  devices.rs     DeviceStore, PairedDevice, StoreError
  pairing.rs     PairingManager, PairError, pairing_uri, PAIRING_TTL
  netfilter.rs   is_lan_peer
  discovery.rs   advertise, Advertiser, SERVICE_TYPE
  protocol.rs    (sửa) v2 messages
  server.rs      (sửa) handshake v2, khung mã hoá, thu hồi, AgentEvent
crates/deckstudio-core/tests/
  crypto.rs devices.rs pairing.rs netfilter.rs server.rs(sửa) fixtures.rs(sửa) support/client.rs
protocol/PROTOCOL.md (viết lại v2), protocol/fixtures/*.json (cập nhật + crypto.vectors.json)
src-tauri/src/lib.rs (sửa), src-tauri/src/pairing_cmd.rs, src-tauri/src/tray.rs
src/App.tsx (sửa), src/components/PairingPanel.tsx, src/components/DeviceList.tsx, src/lib/pairing.ts(+test)
android/app/src/main/java/io/github/rickymta/deckstudio/
  crypto/Hkdf.kt crypto/SessionCrypto.kt crypto/B64.kt
  protocol/Messages.kt (sửa)   net/DeckConnection.kt (sửa)
  pairing/PairingUri.kt pairing/AgentStore.kt ScanActivity.kt ConnectActivity.kt(sửa)
  net/ReconnectPolicy.kt net/AgentFinder.kt DeckActivity.kt(sửa)
```

---

### Task 1: Mật mã phía Rust + vector dùng chung

**Files:**
- Create: `crates/deckstudio-core/src/crypto.rs`, `crates/deckstudio-core/tests/crypto.rs`, `protocol/fixtures/crypto.vectors.json`
- Modify: `Cargo.toml` (workspace deps), `crates/deckstudio-core/Cargo.toml`, `crates/deckstudio-core/src/lib.rs`

**Interfaces — Produces:**
```rust
pub const SECRET_LEN: usize = 32; pub const NONCE_LEN: usize = 16; pub const KEY_LEN: usize = 32;
pub type Secret = [u8; 32]; pub type Nonce16 = [u8; 16]; pub type Key32 = [u8; 32];
pub fn pair_proof(secret: &Secret, device_id: &str, nonce: &Nonce16) -> [u8; 32];
pub fn verify_pair_proof(secret: &Secret, device_id: &str, nonce: &Nonce16, proof: &[u8]) -> bool; // so sánh hằng thời gian
pub fn derive_token(secret: &Secret, device_id: &str) -> Key32;
pub fn auth_mac(token: &Key32, nonce_c: &Nonce16, nonce_s: &Nonce16) -> [u8; 32];
pub fn verify_auth_mac(token: &Key32, nonce_c: &Nonce16, nonce_s: &Nonce16, mac: &[u8]) -> bool;
pub struct SessionKeys { pub c2s: Key32, pub s2c: Key32 }
pub fn session_keys(token: &Key32, nonce_c: &Nonce16, nonce_s: &Nonce16) -> SessionKeys;
pub struct FrameCipher { /* key + counter */ }
impl FrameCipher { pub fn new(key: Key32) -> Self; pub fn seal(&mut self, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError>;
                   pub fn open(&mut self, frame: &[u8]) -> Result<Vec<u8>, CryptoError>; pub fn counter(&self) -> u64; }
#[derive(thiserror::Error, Debug, PartialEq, Eq)] pub enum CryptoError { Decrypt, CounterExhausted }
pub fn random_bytes<const N: usize>() -> [u8; N];   // OS RNG
pub fn b64e(bytes: &[u8]) -> String; pub fn b64d(s: &str) -> Option<Vec<u8>>;   // base64url không padding
pub fn b64d_array<const N: usize>(s: &str) -> Option<[u8; N]>;
```
`open` chỉ tăng bộ đếm khi giải mã thành công. Lỗi giải mã đã là tín hiệu đóng phiên nên không cần tăng.

- [ ] **Step 1: Viết test thất bại** trong `tests/crypto.rs`:
  - `hkdf_matches_rfc5869_case1`: dùng crate `hkdf` với vector của RFC 5869 A.1. Mục đích là giữ cách gọi HKDF đúng.
  - `seal_open_roundtrip_and_counter_advances`: seal 3 khung, mở lần lượt bằng một `FrameCipher` khác cùng khoá → đúng plaintext, `counter() == 3`.
  - `open_rejects_replayed_frame`: mở khung 0 hai lần → lần hai `Err(Decrypt)`.
  - `open_rejects_out_of_order_frame`: mở khung 1 trước khung 0 → `Err(Decrypt)`.
  - `open_rejects_tampered_frame`: lật 1 bit → `Err(Decrypt)`.
  - `c2s_and_s2c_keys_differ`.
  - `verify_rejects_wrong_proof_and_wrong_length`.
  - `b64_is_url_safe_without_padding`: `b64e(&[0xfb,0xff]) == "-_8"`, và `b64d("-_8")` trả lại đúng 2 byte đó.
  - `shared_vectors_match`: đọc `protocol/fixtures/crypto.vectors.json` và so mọi đầu ra.
- [ ] **Step 2: Chạy** `cargo test -p deckstudio-core --test crypto` → FAIL (module chưa có).
- [ ] **Step 3: Cài `crypto.rs`** bằng `hmac`+`sha2`, `hkdf`, `aes-gcm` (`Aes256Gcm`, `Payload { msg, aad }`), `rand::rngs::OsRng`, `base64::engine::general_purpose::URL_SAFE_NO_PAD`.
- [ ] **Step 4: Sinh vector.**
  - Thêm test `#[ignore] fn print_vectors()` in ra JSON với đầu vào cố định:
    - `secret` = 32 byte `0x01..=0x20`;
    - `deviceId = "android-test-device"`;
    - `pairNonce` = 16 byte `0xa0..=0xaf`;
    - `nonceC` = 16 byte `0xb0..=0xbf`;
    - `nonceS` = 16 byte `0xc0..=0xcf`.
  - Đầu ra cần có `proof`, `token`, `mac`, `c2sKey`, `s2cKey`, và mảng `frames`:
    - `{dir:"c2s", counter:0, plaintext:"{\"type\":\"ping\",\"t\":1}", frame:<b64>}`
    - `{dir:"c2s", counter:1, plaintext:"{\"type\":\"press\",\"buttonId\":\"copy\"}", frame:<b64>}`
    - `{dir:"s2c", counter:0, plaintext:"{\"type\":\"pong\",\"t\":1}", frame:<b64>}`
  - Chạy với `--ignored --nocapture`, lưu kết quả thành `protocol/fixtures/crypto.vectors.json`. Mọi trường bytes là base64url.
- [ ] **Step 5: Chạy** `cargo test -p deckstudio-core --test crypto` → PASS, và `cargo clippy --workspace --all-targets -- -D warnings` sạch.
- [ ] **Step 6: Commit** `feat(core): mật mã phiên v2 và vector dùng chung`.

### Task 2: Kho thiết bị đã ghép nối

**Files:** Create `crates/deckstudio-core/src/devices.rs`, `crates/deckstudio-core/tests/devices.rs`. Modify `lib.rs`, `Cargo.toml` (dev: `tempfile`).

**Interfaces:**
- **Consumes:** `crypto::{Key32, random_bytes, b64e, b64d_array}`.
- **Produces:**
```rust
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "camelCase")]
pub struct PairedDevice { pub device_id: String, pub name: String, #[serde(with = "b64_key")] pub token: Key32,
                          pub paired_at: u64 /* unix ms */, pub last_seen: Option<u64> }
pub struct DeviceStore { /* path: Option<PathBuf>, inner: Mutex<FileData> */ }
impl DeviceStore {
  pub fn load_or_create(path: PathBuf) -> Result<Self, StoreError>;   // thiếu file → tạo mới với agentId ngẫu nhiên và ghi ngay
  pub fn in_memory() -> Self;                                         // cho test, không ghi đĩa
  pub fn agent_id(&self) -> String;
  pub fn get(&self, device_id: &str) -> Option<PairedDevice>;
  pub fn list(&self) -> Vec<PairedDevice>;                            // sắp theo paired_at
  pub fn upsert(&self, d: PairedDevice) -> Result<(), StoreError>;    // ghép lại cùng deviceId thì thay
  pub fn remove(&self, device_id: &str) -> Result<bool, StoreError>;
  pub fn touch(&self, device_id: &str, now_ms: u64) -> Result<(), StoreError>;
}
#[derive(thiserror::Error, Debug)] pub enum StoreError { #[error("cannot read/write {path}: {source}")] Io{..}, #[error("{path} is corrupt: {reason}")] Corrupt{..} }
```
Định dạng file: `{"version":1,"agentId":"<b64>","devices":[PairedDevice…]}`. Mọi thao tác ghi đều làm trên **bản sao** và chỉ thay bộ nhớ khi ghi đĩa xong.

- [ ] **Step 1: Viết test thất bại**:
  - `creates_file_with_agent_id_on_first_load`: agentId giải mã ra đúng 16 byte.
  - `upsert_get_remove_roundtrip_persists_across_reload`.
  - `repairing_same_device_replaces_token`.
  - `corrupt_file_is_reported_not_overwritten`: ghi `"{oops"` vào file → `Err(Corrupt)` và nội dung file giữ nguyên.
  - `save_failure_keeps_memory_unchanged`: thư mục cha chỉ đọc (Unix; trên Windows `#[cfg(unix)]`) → `upsert` trả `Err(Io)`, `get` vẫn `None`.
  - `#[cfg(unix)] file_mode_is_0600`.
- [ ] **Step 2: Chạy** `cargo test -p deckstudio-core --test devices` → FAIL.
- [ ] **Step 3: Cài `devices.rs`.** Ghi nguyên tử: viết `devices.json.tmp`, gọi `sync_all`, rồi `rename`. Trên Unix đặt quyền bằng `std::os::unix::fs::PermissionsExt` (không cần unsafe).
- [ ] **Step 4: Chạy** lại → PASS. Clippy sạch.
- [ ] **Step 5: Commit** `feat(core): kho thiết bị đã ghép nối`.

### Task 3: Phiên ghép nối dùng một lần

**Files:** Create `crates/deckstudio-core/src/pairing.rs`, `crates/deckstudio-core/tests/pairing.rs`. Modify `lib.rs`.

**Interfaces:**
- **Consumes:** `crypto::{Secret, Nonce16, Key32, random_bytes, verify_pair_proof, derive_token, b64e}`.
- **Produces:**
```rust
pub const PAIRING_TTL: Duration = Duration::from_secs(120);
pub struct PairingManager { /* Mutex<Option<(Secret, Instant)>> */ }
impl PairingManager {
  pub fn new() -> Self;
  pub fn start(&self, now: Instant) -> Secret;          // thay bí mật cũ
  pub fn cancel(&self);
  pub fn expires_at(&self, now: Instant) -> Option<Instant>; // None nếu không có hoặc đã hết hạn
  pub fn complete(&self, device_id: &str, nonce: &Nonce16, proof: &[u8], now: Instant) -> Result<Key32, PairError>;
}
#[derive(thiserror::Error, Debug, PartialEq, Eq)] pub enum PairError { NotActive, Expired, BadProof }
pub fn pairing_uri(host: &str, port: u16, secret: &Secret, agent_id: &str) -> String;
```
`pairing_uri`: host IPv6 được bọc `[...]` và mọi giá trị được percent-encode. Ví dụ: `deckstudio://pair?host=192.168.1.5&port=8787&secret=<b64>&fp=<agentId>`.

- [ ] **Step 1: Viết test thất bại**:
  - `complete_with_valid_proof_returns_token_and_consumes`: lần gọi thứ hai trả `NotActive`.
  - `second_pair_with_same_secret_fails`: giống trên nhưng với `deviceId` khác.
  - `wrong_proof_does_not_consume`: proof sai → `BadProof`, sau đó proof đúng → `Ok`.
  - `expired_after_ttl`: `now + 120 s + 1 ms` → `Expired`.
  - `start_replaces_previous_secret`.
  - `token_equals_derive_token`.
  - `pairing_uri_format_ipv4_and_ipv6`.
- [ ] **Step 2: Chạy** → FAIL. **Step 3: Cài.** **Step 4: Chạy** → PASS.
- [ ] **Step 5: Commit** `feat(core): ghép nối bằng bí mật dùng một lần`.

### Task 4: Giao thức v2 (kiểu message, fixture, PROTOCOL.md)

**Files:**
- Modify: `crates/deckstudio-core/src/protocol.rs`, `crates/deckstudio-core/tests/fixtures.rs`, `protocol/PROTOCOL.md`, `protocol/fixtures/client.hello.json`, `protocol/fixtures/server.welcome.json`
- Create: `protocol/fixtures/client.pair.json`, `server.paired.json`, `server.challenge.json`, `client.auth.json`

**Interfaces — Produces** (thêm vào các enum hiện có; `rename_all` giữ nguyên):
```rust
pub const PROTOCOL_VERSION: u32 = 2;
ClientMessage::Pair { device_id: String, device_name: String, nonce: String, proof: String }
ClientMessage::Hello { protocol: u32, device_id: String, app_version: String, screen: Screen, nonce_c: String }
ClientMessage::Auth { mac: String }
ServerMessage::Paired { agent_id: String }
ServerMessage::Challenge { nonce_s: String }
ServerMessage::Welcome { agent_name: String, agent_version: String, agent_id: String }
ErrorCode::{PairingFailed, UnknownDevice, AuthFailed}   // thêm vào bốn mã cũ → "pairingFailed", "unknownDevice", "authFailed"
```

- [ ] **Step 1: Cập nhật fixture.** Các trường bytes dùng giá trị trong `crypto.vectors.json` (ví dụ `nonceC` của vector) để fixture hợp lệ thật. Mở rộng `tests/fixtures.rs` để round-trip mọi fixture mới và kiểm chuỗi mã lỗi mới.
- [ ] **Step 2: Chạy** `cargo test -p deckstudio-core --test fixtures` → FAIL.
- [ ] **Step 3: Sửa `protocol.rs`.** Sửa chỗ gọi trong `server.rs` chỉ vừa đủ để build lại; logic bắt tay để Task 5.
- [ ] **Step 4: Viết lại `protocol/PROTOCOL.md` cho v2**:
  - bảng message;
  - sơ đồ hai luồng ghép nối lần đầu (`pair` → `paired` → `hello` → `challenge` → `auth` → [mã hoá] `welcome`, `layout`…) và kết nối thường;
  - nguyên văn các công thức trong Global Constraints;
  - quy tắc khung binary và bộ đếm;
  - bảng lỗi: mã nào đóng kết nối, mã nào không. `pairingFailed`, `unknownDevice`, `authFailed`, `unsupportedProtocol`, `helloRequired` đều đóng.
  - các hạn 5 s và 6 s;
  - nhắc tới vector dùng chung.
- [ ] **Step 5: Chạy** `cargo test --workspace` → PASS (test `server.rs` cũ có thể tạm `#[ignore]` kèm ghi chú "viết lại ở Task 5" nếu không còn biên dịch được với hello v2).
- [ ] **Step 6: Commit** `feat(protocol): giao thức v2 cho ghép nối và xác thực`.

### Task 5: Bắt tay v2, khung mã hoá, thu hồi, lọc IP trên server

**Files:**
- Modify: `crates/deckstudio-core/src/server.rs`, `crates/deckstudio-core/tests/server.rs`
- Create: `crates/deckstudio-core/src/netfilter.rs`, `crates/deckstudio-core/tests/netfilter.rs`, `crates/deckstudio-core/tests/support/client.rs`

**Interfaces:**
- **Consumes:** Task 1–4.
- **Produces:**
```rust
pub enum Incoming { Text(String), Binary(Vec<u8>), Closed }      // Binary nay mang dữ liệu
pub enum Outgoing { Text(String), Binary(Vec<u8>) }
pub async fn run_session<I, O>(state: &AgentState, incoming: I, outgoing: O)
  where I: Stream<Item = Incoming> + Unpin, O: Sink<Outgoing> + Unpin;
impl AgentState {
  pub fn new(page: Arc<Page>, backend: Arc<dyn InputBackend>, devices: Arc<DeviceStore>,
             pairing: Arc<PairingManager>, agent_name: String, agent_version: String) -> Self;
  pub fn devices(&self) -> &Arc<DeviceStore>;  pub fn pairing(&self) -> &Arc<PairingManager>;
  pub fn revoke_device(&self, device_id: &str) -> Result<bool, StoreError>; // xoá khỏi kho + đóng mọi phiên của máy đó
  pub fn connected_devices(&self) -> Vec<String>;                         // deviceId đang có phiên
  pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<AgentEvent>;
}
#[derive(Clone, Debug, PartialEq, Eq)] pub enum AgentEvent { Paired(String), Connected(String), Disconnected(String), Revoked(String) }
pub fn is_lan_peer(ip: std::net::IpAddr) -> bool;   // trong netfilter.rs
```
`with_hello_timeout`, `with_idle_timeout`, `connected()`, `bind`, `serve`, `router` giữ nguyên tên. `serve` dùng `into_make_service_with_connect_info::<SocketAddr>()`, và handler `/ws` trả 403 khi `!is_lan_peer(addr.ip())`.

Máy trạng thái trong `run_session`:
1. Message đầu (hạn 5 s):
   - `pair` đúng: `upsert` thiết bị, gửi `paired{agentId}`, phát `AgentEvent::Paired`, rồi chờ `hello` (hạn 5 s).
   - `pair` sai: `error pairingFailed`, đóng.
   - `hello`: sang bước 2.
2. `hello`:
   - `protocol != 2`: `unsupportedProtocol`, đóng.
   - `deviceId` không có trong kho: `unknownDevice`, đóng.
   - `nonceC` không phải 16 byte: `badMessage`, đóng.
   - Hợp lệ: gửi `challenge{nonceS ngẫu nhiên}`.
3. `auth` (hạn 5 s): `mac` sai thì `authFailed`, đóng. Đúng thì tạo `FrameCipher` hai chiều, `touch`, phát `Connected`, gửi `welcome` (mã hoá, khung 0) rồi `layout`.
4. Vòng lặp như giai đoạn 1 nhưng đọc và ghi khung binary đã mã hoá.
   - Khung text, lỗi giải mã: đóng không trả lời.
   - `badMessage`/`unknownButton`: trả lỗi đã mã hoá, giữ kết nối.
   - Mỗi phiên đăng ký một `CancellationToken` theo deviceId. `revoke_device` huỷ token, `select!` trong vòng lặp thoát ra.
   - `ActiveSession` (RAII) vẫn thả phím và phát `Disconnected` khi drop.

`tests/support/client.rs` là client test viết bằng `crypto`, dùng `tokio-tungstenite`. Nó lo ghép nối, xác thực, gửi và nhận khung mã hoá, và cho phép gửi khung thô để thử tấn công.

- [ ] **Step 1: Viết test thất bại** trong `tests/server.rs` (viết lại các test giai đoạn 1 với client v2; giữ ý nghĩa cũ):
  - `pair_then_hello_auth_gets_encrypted_welcome_and_layout`;
  - `known_device_connects_without_pairing`;
  - `v1_hello_gets_unsupported_protocol_and_close`;
  - `unknown_device_gets_unknown_device_and_close`;
  - `wrong_mac_gets_auth_failed_and_close`;
  - `bad_pair_proof_gets_pairing_failed`;
  - `second_pair_with_same_secret_fails`;
  - `replayed_frame_closes_session`: gửi lại byte của khung `press` trước đó → phiên đóng, backend chỉ ghi một lần nhấn;
  - `tampered_frame_closes_session`;
  - `text_frame_after_auth_closes_session`;
  - `hold_press_then_drop_releases_keys` (giữ từ giai đoạn 1);
  - `idle_session_closes_after_timeout` (giữ);
  - `revoking_connected_device_closes_session_and_releases_keys`: `hold`, `revoke_device`, rồi kiểm phím đã thả, socket đóng trong 500 ms, lần nối sau `unknownDevice`;
  - `events_are_broadcast_for_pair_connect_disconnect_revoke`;
  - `auth_timeout_closes`: không gửi `auth` → đóng sau hạn (dùng `with_hello_timeout(200ms)`).

  `tests/netfilter.rs`: bảng ca cho `is_lan_peer`. Ví dụ `192.168.1.5`, `10.0.0.1`, `172.31.0.1`, `100.64.1.1`, `127.0.0.1`, `fe80::1`, `fd00::1` → true; `8.8.8.8`, `172.32.0.1`, `2001:4860::1` → false.
- [ ] **Step 2: Chạy** `cargo test -p deckstudio-core` → FAIL.
- [ ] **Step 3: Cài** `netfilter.rs` và các thay đổi `server.rs`. Thêm `tokio-util` vào workspace deps.
- [ ] **Step 4: Chạy** `cargo test --workspace` và `cargo clippy --workspace --all-targets -- -D warnings` → PASS. Gỡ mọi `#[ignore]` tạm của Task 4.
- [ ] **Step 5: Commit** `feat(core): bắt tay v2, khung AES-GCM, thu hồi thiết bị, chỉ nhận kết nối LAN`.

### Task 6: Quảng bá mDNS

**Files:** Create `crates/deckstudio-core/src/discovery.rs`, `crates/deckstudio-core/tests/discovery.rs`. Modify `lib.rs`, Cargo deps (`mdns-sd`).

**Interfaces — Produces:**
```rust
pub const SERVICE_TYPE: &str = "_deckstudio._tcp.local.";
pub fn txt_properties(agent_id: &str) -> Vec<(String, String)>; // [("id", agent_id), ("v", "2")]
pub fn instance_name(agent_name: &str) -> String;                // ký tự ngoài [A-Za-z0-9-] → '-', tối đa 63 byte
pub struct Advertiser { /* ServiceDaemon + fullname */ }        // Drop: unregister + shutdown
pub fn advertise(agent_id: &str, agent_name: &str, port: u16) -> Result<Advertiser, DiscoveryError>;
```

- [ ] **Step 1: Viết test thất bại**:
  - `txt_has_id_and_version`;
  - `instance_name_sanitizes_and_truncates`;
  - `#[ignore = "needs multicast"] advertise_is_browsable_locally`: browse bằng `mdns-sd` trong 3 s, tìm thấy đúng `id`.
- [ ] **Step 2–4:** FAIL → cài → PASS. Chạy thử bài `#[ignore]` một lần trên máy dev và ghi kết quả vào báo cáo.
- [ ] **Step 5: Commit** `feat(core): quảng bá agent qua mDNS`.

### Task 7: Desktop: lệnh ghép nối, danh sách thiết bị, khởi động có kho thiết bị

**Files:**
- Create: `src-tauri/src/pairing_cmd.rs`
- Modify: `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml` (`dirs`, `qrcode`), `src-tauri/capabilities/default.json` (nếu cần cho event)

**Interfaces:**
- **Consumes:** `AgentState::{devices, pairing, revoke_device, connected_devices, subscribe}`, `pairing_uri`, `advertise`.
- **Produces** (Tauri command, serde camelCase):
```rust
#[tauri::command] fn start_pairing(agent: State<Agent>) -> Result<PairingView, String>;
#[tauri::command] fn cancel_pairing(agent: State<Agent>);
#[tauri::command] fn list_devices(agent: State<Agent>) -> Vec<DeviceView>;
#[tauri::command] fn revoke_device(agent: State<Agent>, device_id: String) -> Result<bool, String>;
pub struct PairingView { pub uri: String, pub qr_svg: String, pub host: String, pub port: u16, pub expires_in_ms: u64 }
pub struct DeviceView { pub device_id: String, pub name: String, pub paired_at: u64, pub last_seen: Option<u64>, pub connected: bool }
pub fn pick_pairing_host(addrs: &[Ipv4Addr]) -> Option<Ipv4Addr>; // non-loopback qua is_lan_peer; ưu tiên 192.168/16, rồi 10/8, rồi 172.16/12, rồi 100.64/10
```
- Event `"devices-changed"` gửi tới cửa sổ mỗi khi có `AgentEvent`.
- `ServerInfo` thêm `agentId: Option<String>`.
- Thứ tự khởi động: mở `DeviceStore` (lỗi → `error` hiện trên UI, không chạy server), rồi `EnigoBackend`, `bind`, `serve`, `advertise`. Lỗi mDNS chỉ ghi `tracing::warn`, không chặn server.
- Không có IP LAN nào: `start_pairing` trả `Err("No LAN address found…")`.

- [ ] **Step 1: Viết test thất bại** (`#[cfg(test)]` trong `pairing_cmd.rs`):
  - `pick_prefers_192_168`;
  - `pick_skips_loopback_and_public`;
  - `pick_none_when_empty`;
  - `qr_svg_is_svg`: chuỗi bắt đầu bằng `<svg` hoặc `<?xml`.
- [ ] **Step 2–4:** `cargo test -p deckstudio-desktop` FAIL → cài → PASS. Clippy sạch.
- [ ] **Step 5: Commit** `feat(desktop): lệnh ghép nối và quản lý thiết bị`.

### Task 8: Desktop UI: QR ghép nối và danh sách thiết bị

**Files:**
- Create: `src/components/PairingPanel.tsx`, `src/components/DeviceList.tsx`, `src/lib/pairing.ts`, `src/lib/pairing.test.ts`
- Modify: `src/App.tsx`

**Interfaces:**
- **Consumes:** các lệnh và event của Task 7.
- **Produces:**
```ts
export function formatRemaining(ms: number): string;            // 120000 → "2:00", 5000 → "0:05", ≤0 → "expired"
export function formatLastSeen(lastSeen: number | null, now: number): string; // null → "never", <60 s → "just now", "5 min ago", "2 h ago", "3 days ago"
export function sortDevices<T extends { connected: boolean; pairedAt: number }>(d: T[]): T[]; // đang kết nối lên đầu, rồi mới ghép trước
```

UI:
- **Nút "Add device":** hiện QR (SVG từ backend), dòng `host:port`, đồng hồ đếm ngược và nút "Cancel".
  - Hết giờ: chữ "QR expired", nút "New QR".
  - Nhận event `Paired`: ẩn QR, hiện "Paired: <tên>".
- **Danh sách thiết bị:** tên, chấm xanh khi đang kết nối, "last seen", nút "Revoke". Bấm Revoke phải xác nhận bằng `window.confirm`.
- **Trạng thái cũ** (địa chỉ, cổng, số kết nối, lỗi) giữ nguyên.

- [ ] **Step 1: Viết test thất bại** `pairing.test.ts` với đủ các ca trong chú thích trên.
- [ ] **Step 2–4:** `pnpm test` FAIL → cài → PASS. `pnpm lint` và `pnpm build` cũng phải PASS.
- [ ] **Step 5: Commit** `feat(ui): QR ghép nối và danh sách thiết bị`.

### Task 9: Desktop: khay hệ thống và chạy cùng hệ điều hành

**Files:**
- Create: `src-tauri/src/tray.rs`
- Modify: `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml` (tính năng `tray-icon`, `tauri-plugin-autostart`), `src-tauri/capabilities/default.json`, `package.json` (`@tauri-apps/plugin-autostart`, ghim cùng bản nhỏ với crate), `src/App.tsx` (công tắc "Start with system")

Hành vi:
- **Khay hệ thống:** icon có tooltip `DeckStudio — N connected`, cập nhật theo `AgentEvent`. Menu gồm "Open DeckStudio", "Add device…" (mở cửa sổ và bắt đầu ghép nối), "Quit".
- **Đóng cửa sổ:** ẩn xuống khay, không thoát. "Quit" mới thoát.
- **Công tắc "Start with system":** dùng `plugin-autostart` (`enable`/`disable`/`isEnabled`).

- [ ] **Step 1: Test** `#[cfg(test)] fn tooltip_text_counts_connections()`: 0 → `"DeckStudio — no devices connected"`, 1 → `"DeckStudio — 1 device connected"`, 2 → `"DeckStudio — 2 devices connected"`.
- [ ] **Step 2–4:** FAIL → cài → PASS.
  - Chạy `pnpm tauri build --bundles app` (macOS) để chắc build xanh. Lưu ý: cần `@tauri-apps/api` khớp bản nhỏ với crate `tauri`, xem README.
  - Kiểm tay: đóng cửa sổ thì app vẫn ở khay, menu "Quit" thoát được.
- [ ] **Step 5: Commit** `feat(desktop): khay hệ thống và tuỳ chọn chạy cùng hệ điều hành`.

### Task 10: Android: mật mã và kết nối v2

**Files:**
- Create: `android/app/src/main/java/io/github/rickymta/deckstudio/crypto/{B64.kt,Hkdf.kt,SessionCrypto.kt}`, `android/app/src/test/java/io/github/rickymta/deckstudio/crypto/SessionCryptoTest.kt`
- Modify: `protocol/Messages.kt`, `net/DeckConnection.kt`, `test/.../protocol/FixturesTest.kt`, `test/.../net/DeckConnectionTest.kt`

**Interfaces — Produces:**
```kotlin
object B64 { fun encode(b: ByteArray): String; fun decode(s: String): ByteArray? }  // base64url không padding, dùng okio.ByteString
fun hkdfSha256(ikm: ByteArray, salt: ByteArray, info: ByteArray, length: Int): ByteArray
fun hmacSha256(key: ByteArray, msg: ByteArray): ByteArray
object SessionCrypto {
  fun pairProof(secret: ByteArray, deviceId: String, nonce: ByteArray): ByteArray
  fun deriveToken(secret: ByteArray, deviceId: String): ByteArray
  fun authMac(token: ByteArray, nonceC: ByteArray, nonceS: ByteArray): ByteArray
  fun sessionKeys(token: ByteArray, nonceC: ByteArray, nonceS: ByteArray): Pair<ByteArray, ByteArray> // (c2s, s2c)
  fun randomBytes(n: Int): ByteArray   // SecureRandom
}
class FrameCipher(key: ByteArray) { fun seal(plain: ByteArray): ByteArray; fun open(frame: ByteArray): ByteArray? } // null = lỗi; không tăng bộ đếm khi lỗi
// Messages.kt: Pair, Paired, Challenge, Auth; Hello thêm nonceC; Welcome thêm agentId; Protocol.VERSION = 2
sealed interface Credentials {
  data class Pairing(val secret: ByteArray, val deviceName: String) : Credentials
  data class Paired(val token: ByteArray) : Credentials
}
class DeckConnection(client: OkHttpClient, url: String, deviceId: String, appVersion: String, screen: Screen,
                     credentials: Credentials, listener: Listener, clock: () -> Long = SystemClock::elapsedRealtime)
interface Listener {
  fun onPaired(agentId: String, token: ByteArray)     // lưu token trước khi chờ welcome
  fun onWelcome(m: Welcome); fun onLayout(m: Layout); fun onLatency(ms: Long)
  fun onServerError(code: String, message: String)
  fun onAuthRejected(code: String)                    // pairingFailed, unknownDevice, authFailed
  fun onClosed(reason: String)                        // chỉ báo một lần như cũ
}
```
Các tính chất phải giữ:
- `DeckConnection` vẫn chỉ dùng một lần và báo đóng một lần.
- `press`/`release`/`ping` trả `false` cho tới khi có `welcome`. Đây là thay đổi so với giai đoạn 1, khi mốc là `hello`.
- Sau `auth`, mọi gửi là `webSocket.send(ByteString)` đã mã hoá.
- Nhận khung text ở pha mã hoá hoặc khung không mở được thì đóng và gọi `onClosed("protocol violation")`.

- [ ] **Step 1: Viết test thất bại.**

  `SessionCryptoTest`:
  - `hkdfMatchesRfc5869Case1`;
  - `hmacMatchesRfc4231Case2`;
  - `sharedVectorsMatch`: đọc `../../protocol/fixtures/crypto.vectors.json` theo cùng cách `FixturesTest` đang đọc fixture;
  - `frameCipherRejectsReplayAndTamper`;
  - `b64IsUrlSafeWithoutPadding`.

  `DeckConnectionTest` (MockWebServer đóng vai agent, dùng `SessionCrypto` để trả lời):
  - `pairing_flow_reports_paired_then_welcome`;
  - `paired_flow_authenticates_and_decrypts_layout`;
  - `sends_are_encrypted_binary_frames`;
  - `unknown_device_reports_auth_rejected`: `onAuthRejected("unknownDevice")` và chỉ một `onClosed`;
  - `text_frame_after_auth_closes`;
  - `press_before_welcome_returns_false`.

  `FixturesTest`: các fixture mới round-trip.
- [ ] **Step 2: Chạy** `./gradlew test` (trong `android/`) → FAIL.
- [ ] **Step 3: Cài.** AES/GCM dùng `Cipher.getInstance("AES/GCM/NoPadding")` với `GCMParameterSpec(128, nonce12)` và `updateAAD`.
- [ ] **Step 4: Chạy** `./gradlew test lint` → PASS.
- [ ] **Step 5: Commit** `feat(android): mật mã và kết nối giao thức v2`.

### Task 11: Android: quét QR, lưu agent, màn hình kết nối

**Files:**
- Create: `pairing/PairingUri.kt`, `pairing/AgentStore.kt`, `ScanActivity.kt`, `test/.../pairing/PairingUriTest.kt`, `test/.../pairing/AgentStoreTest.kt`
- Modify: `ConnectActivity.kt`, `DeckActivity.kt` (nhận agent từ `AgentStore` thay vì extras host/port), `AndroidManifest.xml` (`CAMERA`, `<uses-feature android:name="android.hardware.camera" android:required="false"/>`, khai báo `ScanActivity`), `gradle/libs.versions.toml` + `app/build.gradle.kts` (`zxing-core = "com.google.zxing:core:3.5.3"`; nếu bản mới nhất 3.5.x đòi Java 8 thì bật `coreLibraryDesugaring` hoặc giữ 3.5.x tương thích, ghi lý do)

**Interfaces — Produces:**
```kotlin
data class PairingUri(val host: String, val port: Int, val secret: ByteArray, val agentId: String) {
  companion object { fun parse(s: String): PairingUri? }   // scheme deckstudio, host "pair", đủ 4 tham số, secret giải mã ra đúng 32 byte, port 1..65535, host IPv6 trong []
}
data class SavedAgent(val agentId: String, val host: String, val port: Int, val token: ByteArray, val agentName: String?)
interface AgentStore { fun load(): SavedAgent?; fun save(a: SavedAgent); fun updateAddress(host: String, port: Int); fun clear() }
class PrefsAgentStore(prefs: SharedPreferences) : AgentStore   // token lưu dạng B64
class MemoryAgentStore : AgentStore                            // cho test
```

Hành vi màn hình:
- **`ConnectActivity` khi chưa có agent:** hai nút.
  - "Scan QR to pair": xin quyền camera (API 23+ dùng `requestPermissions`), mở `ScanActivity`.
  - "Paste pairing link": ô nhập chuỗi URI, dùng cho emulator và máy không có camera.
- **`ConnectActivity` khi đã có agent:** hiện tên agent và `host:port`, cùng các nút "Connect", "Pair again", "Edit address" (giữ `AgentAddress.parse` cũ; chỉ đổi địa chỉ, giữ token).
- **`ScanActivity`:** `android.hardware.Camera` preview trên `SurfaceView`. Mỗi khung `onPreviewFrame` được giải mã bằng `QRCodeReader` + `PlanarYUVLuminanceSource`, ở luồng nền, mỗi lúc tối đa một khung. Gặp `PairingUri.parse` hợp lệ đầu tiên thì trả về qua `setResult` rồi đóng. Thả camera ở `onPause`.
- **Ghép nối thành công:** trong `onPaired`, `DeckActivity` lưu `SavedAgent` ngay, tên agent cập nhật khi có `welcome`.

- [ ] **Step 1: Viết test thất bại.**
  - `PairingUriTest`:
    - `parsesValidUri`, `parsesIpv6Host`;
    - `rejectsWrongScheme`, `rejectsMissingParam`;
    - `rejectsShortSecret`, `rejectsBadPort`;
    - `roundTripsWithRustFormat`: chuỗi mẫu chép từ test `pairing_uri_format_ipv4_and_ipv6` của Task 3.
  - `AgentStoreTest`: chạy trên `MemoryAgentStore`, kiểm hợp đồng `save`/`load`/`updateAddress` giữ token/`clear`.
- [ ] **Step 2–4:** FAIL → cài → `./gradlew test lint assembleDebug` PASS.
- [ ] **Step 5: Kiểm tay trên emulator** bằng "Paste pairing link". Lấy URI từ UI desktop, nhớ thay host bằng `10.0.2.2`. Ghi kết quả vào báo cáo.
- [ ] **Step 6: Commit** `feat(android): ghép nối bằng QR và lưu agent`.

### Task 12: Android: tự nối lại và tìm lại agent qua mDNS

**Files:**
- Create: `net/ReconnectPolicy.kt`, `net/AgentFinder.kt`, `test/.../net/ReconnectPolicyTest.kt`, `test/.../net/AgentMatcherTest.kt`
- Modify: `DeckActivity.kt`

**Interfaces — Produces:**
```kotlin
class ReconnectPolicy(private val random: java.util.Random = java.util.Random()) {
  fun nextDelayMs(): Long   // 1000, 2000, 4000, 8000, 15000, 15000… mỗi giá trị ×[0.8, 1.2]
  fun failures(): Int; fun onConnected(); fun shouldDiscover(): Boolean  // true đúng một lần khi failures() == 2, rồi mỗi 4 lần thất bại tiếp
}
data class FoundService(val host: String, val port: Int, val txt: Map<String, String>)
object AgentMatcher { fun pick(found: List<FoundService>, agentId: String): FoundService? } // khớp txt["id"], bỏ txt["v"] != "2"
class AgentFinder(context: Context) { fun find(agentId: String, timeoutMs: Long = 5000, callback: (FoundService?) -> Unit); fun stop() } // NsdManager discover + resolve; đọc TXT qua NsdServiceInfo.getAttributes()
```

Hành vi `DeckActivity`:
- **`onClosed` không phải do bị từ chối:** hiện lớp phủ "Reconnecting… (attempt N)" kèm nút "Change address", rồi hẹn `connect()` sau `nextDelayMs()`.
- **Đến lúc `shouldDiscover()`:** chạy `AgentFinder`. Tìm thấy địa chỉ khác thì `AgentStore.updateAddress` rồi nối ngay.
- **`onAuthRejected`:** dừng mọi lần thử. Lớp phủ ghi "This phone is no longer paired with <agent>", kèm nút "Pair again" (xoá store, về `ConnectActivity`).
- **`onPause`:** huỷ hẹn giờ và `AgentFinder`. `onResume` thì nối lại ngay.
- **Khi có `welcome`:** gọi `ReconnectPolicy.onConnected()`.

- [ ] **Step 1: Viết test thất bại.**
  - `ReconnectPolicyTest` (dùng `Random` có seed):
    - `delaysFollowScheduleWithinJitter`;
    - `capsAt15s`;
    - `resetsOnConnected`;
    - `discoversAtSecondFailureThenEveryFourth`.
  - `AgentMatcherTest`:
    - `picksMatchingId`;
    - `ignoresOtherAgents`;
    - `ignoresWrongVersion`;
    - `nullWhenNone`.
- [ ] **Step 2–4:** FAIL → cài → `./gradlew test lint assembleDebug` PASS.
- [ ] **Step 5: Commit** `feat(android): tự nối lại có backoff và tìm lại agent qua mDNS`.

### Task 13: Kiểm đầu-cuối, tài liệu, lộ trình

**Files:**
- Create: `docs/verification/2026-12-21-phase-2.md`
- Modify: `docs/roadmap.md` (ghi chú trạng thái giai đoạn 2), `README.md` (ghép nối, file `devices.json`, khay hệ thống)

- [ ] **Step 1: Chạy toàn bộ kiểm tra.**
  - `pnpm install --frozen-lockfile && pnpm lint && pnpm test && pnpm build`
  - `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
  - `./gradlew test lint assembleDebug`

  Tất cả phải PASS.
- [ ] **Step 2: Chạy thật trên máy dev.** Dùng app Tauri thật (macOS, đã có quyền Accessibility) và emulator, hoặc điện thoại thật nếu người dùng đang có. Các ca cần chạy:
  1. ghép nối bằng "Paste pairing link";
  2. bấm nút có tác dụng;
  3. thu hồi từ desktop → điện thoại hiện "no longer paired";
  4. ghép nối lại;
  5. tắt agent rồi bật lại → điện thoại tự nối lại trong ≤ 15 s;
  6. hai lần quét cùng một QR → lần hai bị từ chối;
  7. đóng cửa sổ → agent vẫn ở khay;
  8. dùng `websocat` hoặc client tay gửi `hello` v1 → `unsupportedProtocol`.
- [ ] **Step 3: Ghi `docs/verification/2026-12-21-phase-2.md`** theo mẫu file giai đoạn 1. Các ca chỉ người dùng làm được ghi là **NOT RUN**:
  - quét QR bằng camera thật;
  - đổi IP agent để thử mDNS;
  - Wireshark: không đọc được nội dung, và phát lại không có tác dụng;
  - "Start with system" trên Windows.
- [ ] **Step 4: Cập nhật `docs/roadmap.md`.** Ghi chú giai đoạn 2 thành "Đã triển khai, chờ kiểm trên thiết bị thật", kèm danh sách còn lại.
- [ ] **Step 5: Commit** `docs: kiểm thử và trạng thái giai đoạn 2`.
