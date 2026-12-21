# DeckStudio — Âm lượng tổng, mute loa, tắt mic tổng: Thiết kế bổ sung đợt B

Ngày: 2026-12-21 · Trạng thái: chờ duyệt · Bổ sung cho: [2026-12-21-deckstudio-button-editor-design.md](2026-12-21-deckstudio-button-editor-design.md) (đợt B)

## 1. Ý tưởng và lý do

Người dùng muốn ba nút điều khiển âm thanh của cả máy:

- **Âm lượng tổng dạng thanh trượt:** chạm vào nút thì một thanh trượt ngang mở ra, kéo ngón tay để tăng giảm. Cách
  dùng giống Touch Bar của MacBook 2018.
- **Mute loa tổng.**
- **Tắt mic tổng.**

Thiết kế gốc để "âm lượng/mic qua Core Audio" ngoài phạm vi. Đợt A chỉ có phím media tăng/giảm, mỗi lần một nấc,
không đọc được mức hiện tại. Ngày 2026-12-21 người dùng chọn **cách 1**: gọi API âm thanh của hệ điều hành qua một
crate riêng. Crate này là nơi **duy nhất** được dùng `unsafe`.

Phần này làm **trong đợt B**, cùng OBS. Hai phần dùng chung cơ chế nút hai trạng thái và message `state`.

## 2. Mục tiêu, không làm, coi là thất bại

**Mục tiêu**

- **Nút thanh trượt âm lượng:**
  - mặt nút hiện mức âm lượng hiện tại (0–100), dạng thanh ngang mảnh ở đáy nút, kèm số %;
  - chạm vào thì thanh trượt mở rộng phủ **cả hàng nút** chứa nó. Vị trí ngón tay theo chiều ngang đặt âm lượng
    tuyệt đối, như Touch Bar;
  - kéo thì âm lượng đổi ngay;
  - nhấc tay rồi 1,5 s không chạm thì thanh thu lại.
- **Nút mute loa và nút tắt mic:** là nút hai trạng thái. Nút sáng (`on`) khi đang mute hoặc đang tắt mic.
  Người dùng đổi trên máy tính (phím tắt bàn phím, khay hệ thống, cài đặt Windows) thì nút trên điện thoại đổi theo
  trong vòng 1 s.
- Thanh trượt cũng đổi theo khi âm lượng được chỉnh ở nơi khác.
- **Mẫu trong thư viện:**
  - nhóm Stream có "Volume slider", "Mute speakers", "Mute mic";
  - nhóm Office có "Mute speakers", "Mute mic";
  - mẫu "Mic mute" cũ (phím `meta+alt+k`, chỉ Windows) được thay bằng "Mute mic" mới, chạy trên cả hai hệ điều hành.
- **Thử từ desktop:** nút Run chạy được mute loa và tắt mic. Thanh trượt thì Run chỉ đọc và hiện mức hiện tại.

**Không làm (lần này)**

- Chọn thiết bị âm thanh cụ thể, âm lượng riêng từng app, mixer.
- Thanh trượt cho thứ khác (độ sáng, âm lượng nguồn OBS).

**Coi là thất bại dù chạy được**

- Kéo thanh trượt làm đổi slide, hoặc bấm nhầm nút khác.
- Âm lượng nhảy giật hoặc "lùi lại" khi đang kéo, vì trạng thái cũ từ máy tính đè lên vị trí ngón tay.
- Ngắt kết nối giữa chừng làm âm lượng bị đặt sai.
- Crate âm thanh làm sập agent khi máy không có loa hoặc mic.

## 3. Ràng buộc

- **Windows là chính.** Dùng Core Audio (`IMMDeviceEnumerator` → thiết bị mặc định → `IAudioEndpointVolume`):
  - loa là thiết bị render mặc định (`eRender`, `eConsole`);
  - mic là thiết bị capture mặc định. **Tắt mic** đặt mute cho cả `eConsole` và `eCommunications` khi hai cái
    khác nhau. Bật lại thì bỏ mute cả hai;
  - không dùng phím media cho các nút này.
- **macOS:** dùng `osascript`, không cần `unsafe`:
  - âm lượng: `output volume of (get volume settings)` và `set volume output volume N`;
  - mute loa: `output muted` / `set volume output muted true|false`;
  - tắt mic: `set volume input volume 0`. Agent nhớ mức trước đó để bật lại; nếu không biết thì bật lại ở 75.
- **Linux:** báo không hỗ trợ (`unavailable`).
- **`unsafe`:**
  - chỉ crate mới `crates/deckstudio-audio` được phép dùng, chỉ trong module Windows;
  - mỗi khối `unsafe` có chú thích `// SAFETY:`;
  - crate này đặt `unsafe_code = "deny"` và mỗi khối Windows `#[allow(unsafe_code)]` cục bộ. Các crate khác giữ
    `forbid`.
- Giữ `rust-version = "1.90"`, `PROTOCOL_VERSION = 2`; message mới chỉ đi trong pha mã hoá.
- Trên Windows, COM chạy trên **một luồng riêng** của crate (khởi tạo COM một lần). Mọi lệnh gửi qua kênh tới luồng
  đó, giống `RodioOut`.

## 4. Các cách đã cân nhắc

| Cách | Được | Mất | Kết luận |
|---|---|---|---|
| **1. Crate riêng gọi API hệ điều hành** (Core Audio / osascript) | Đọc và đặt mức chính xác, có trạng thái mute và mic | Có `unsafe` trong một crate nhỏ | **Chọn** (người dùng chốt 2026-12-21) |
| 2. Gửi phím media tăng/giảm | Không cần `unsafe` | Không có mức thật, không mute có trạng thái, không tắt được mic | Loại |

**Đọc trạng thái** (quyết định của Claude): agent **đọc định kỳ mỗi 500 ms** thay vì đăng ký callback Core Audio.
Callback cần cài đặt interface COM, tức nhiều `unsafe` hơn. Đọc định kỳ đủ cho yêu cầu "đổi theo trong 1 s".

**Thanh trượt trên điện thoại** (quyết định của Claude): mở rộng phủ cả hàng nút, kéo ngang, vị trí tuyệt đối.
Giống Touch Bar và dễ trúng hơn một nút nhỏ. Vuốt dọc không dùng, để tránh nhầm với cuộn.

## 5. Thiết kế

### 5.1 Cấu hình (`deck.json`)

- Hành động mới: `system {op}`, với `op` là `"volume"`, `"mute"` hoặc `"micMute"`.
- `mode` mới: `"slider"`, chỉ dùng với `system {op:"volume"}`. Hai op còn lại dùng `tap`.
- Trạng thái của nút `system` **ngầm định**, không cần trường `state`:
  - `mute` sáng khi loa đang mute;
  - `micMute` sáng khi mic đang tắt;
  - `volume` mang `level`.
- Có thể dùng `state.onFace` / `onBg` / `onLabel` của đợt B để đổi mặt khi sáng.
- Ví dụ thanh trượt: `"mode": "slider", "action": { "type": "system", "op": "volume" }`.

### 5.2 Giao thức (pha mã hoá)

| Chiều | `type` | Nội dung |
|---|---|---|
| agent → ĐT | `layout` | `ButtonView` thêm `level` (0–100, tuỳ chọn; chỉ nút `slider`). `mode` có thêm giá trị `slider` |
| agent → ĐT | `state` | mỗi mục trong `buttons[]` có thể có thêm `level` |
| ĐT → agent | `setLevel` | `{buttonId, pageId?, value 0–100}`. Lệch trang thì bỏ qua như `press`. Nút không phải `slider` thì `badMessage`. Điện thoại gửi tối đa 20 lần/giây và luôn gửi giá trị cuối khi nhấc tay |

- **Không lùi lại khi đang kéo:** khi đang kéo, điện thoại không áp `level` từ `state` cho nút đó. Nhấc tay xong
  1,5 s, điện thoại lại theo `state`.
- **Điện thoại bản cũ:** gặp `mode` lạ thì coi như `tap`. Gặp `system` thì nút vẫn vẽ được nhưng không trượt được.
  Chấp nhận, vì APK luôn cập nhật cùng agent.

### 5.3 Agent

- **Crate `deckstudio-audio`:**
  - API: `SystemAudio::new() -> SystemAudio`, cùng `volume() -> Result<u8>`, `set_volume(u8)`, `muted() -> Result<bool>`,
    `set_muted(bool)`, `mic_muted() -> Result<bool>`, `set_mic_muted(bool)`;
  - lỗi `AudioError::{Unsupported, NoDevice, Backend(String)}`;
  - không panic;
  - có trait `AudioControl` để test bằng bản giả.
- **`SystemAudioWatcher`** (trong core):
  - đọc mỗi 500 ms, giữ `{volume, muted, micMuted, available}`;
  - phát qua `watch` khi có thay đổi;
  - dùng chung cơ chế phát `state` với `ObsClient`: mỗi phiên tính lại `on`/`unavailable`/`level` cho các nút trên
    trang đang xem và chỉ gửi những nút đã đổi.
- **Dispatcher:**
  - `mute` và `micMute` khi `release` thì đảo trạng thái theo giá trị đọc được mới nhất;
  - `setLevel` gọi `set_volume`;
  - mọi lệnh chạy trên `spawn_blocking`;
  - lỗi ghi log, gửi lỗi chung xuống điện thoại như đợt A.
- **Không có thiết bị** (Windows không có loa/mic, Linux): nút tương ứng `unavailable`, bấm không làm gì.

### 5.4 App desktop

- Form hành động `system`: chọn op. Chọn `volume` thì `mode` tự thành `slider` và bị khoá.
- Kiểm tra trước khi lưu, cùng luật với Rust: `slider` ⇔ `system.volume`.
- Thanh trạng thái nhỏ trong tab Buttons hiện mức âm lượng, mute, mic (đọc từ agent), để thử nhanh.

### 5.5 Điện thoại

- **`DeckGridView`:**
  - nút `slider` vẽ thanh mức ở đáy và số %;
  - chạm vào thì vẽ thanh trượt phủ cả hàng (cùng `bg`), có vạch mức và số % lớn;
  - kéo ngang đổi giá trị theo vị trí ngón tay;
  - chạm lần đầu vào nút đã đặt giá trị theo vị trí chạm; nếu chạm không di chuyển thì chỉ mở thanh, không đổi;
  - khi thanh đang mở, chạm vào hàng đó cũng điều khiển thanh;
  - chạm ra ngoài hàng thì đóng thanh và chạm đó không bấm nút nào.
- **Cử chỉ:**
  - khi đang kéo thanh, `SwipeDecider` không đổi slide, giống nút `hold`;
  - nhận `layout` mới thì đóng thanh, gửi giá trị cuối nếu đang kéo.
- Logic thuần, có test: ánh xạ vị trí → giá trị (kẹp 0–100), throttle 20 Hz, quy tắc "không lùi lại".

## 6. Kiểm thử

- **Rust:**
  - `deckstudio-audio` với bản giả qua trait;
  - test thật trên máy chạy thủ công, `#[ignore]`: đọc rồi đặt lại đúng mức cũ;
  - watcher phát khi đổi;
  - dispatcher `mute`/`micMute`/`setLevel`;
  - `setLevel` lệch trang bị bỏ qua, nút sai loại trả `badMessage`;
  - validate `slider` ⇔ `system.volume`;
  - fixture cho `setLevel` và `level`.
- **Kotlin:** ánh xạ vị trí, throttle, "không lùi lại", hành vi khi đổi `layout`, gặp `mode` lạ thì coi như `tap`.
- **Desktop:** vitest cho validate và mẫu mới.
- **Thử tay:**
  - Windows thật: kéo thanh, nhìn âm lượng hệ thống đổi; mute bằng phím bàn phím thì nút sáng; tắt mic thì Teams/Zoom
    thấy mic tắt;
  - macOS: như trên, trừ phần Teams.

## 7. Quyết định của Claude (có thể đổi)

- Đọc trạng thái định kỳ 500 ms, không dùng callback COM.
- Thanh trượt phủ cả hàng, kéo ngang, vị trí tuyệt đối. Thu lại sau 1,5 s.
- Tắt mic trên Windows mute cả thiết bị capture mặc định `eConsole` và `eCommunications`. Trên macOS đặt input
  volume 0 và nhớ mức cũ.
- Trạng thái của nút `system` là ngầm định, không cần cấu hình `state`.
- Thay mẫu "Mic mute" cũ (phím tắt Windows) bằng "Mute mic" mới.

## 8. Để người xây dựng tự quyết

- Phiên bản crate `windows` (tính năng tối thiểu: `Win32_Media_Audio`, `Win32_Media_Audio_Endpoints`,
  `Win32_System_Com`), miễn đúng `rust-version`.
- Cách vẽ pixel của thanh trượt.
