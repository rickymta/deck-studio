# DeckStudio — Slide thông số, lịch và việc cần làm: Thiết kế

Ngày: 2026-12-21 · Trạng thái: chờ duyệt

> **Ghi chú 2026-12-21 (theo yêu cầu người dùng):** slide **Tổng quan** (kiểu B) đã được gộp vào slide **Chi tiết** (kiểu A) và bị xoá; còn ba slide `details`, `deck`, `agenda`. Slide Chi tiết giữ biểu đồ mạng 1 giờ ("Last hour"). `dashboard.json` cũ còn `overview` được tự chuyển đổi khi nạp. Các đoạn dưới đây nói về bốn slide/Tổng quan là bản thiết kế gốc.
 · Thiết kế gốc: [2026-12-20-deckstudio-design.md](2026-12-20-deckstudio-design.md)
Bản mẫu đã duyệt: [docs/design/2026-12-21-slides-mockup.html](../../design/2026-12-21-slides-mockup.html) (mở bằng trình duyệt)

## 1. Ý tưởng và lý do

Điện thoại cũ dựng cạnh màn hình hiện chỉ có một lưới nút. Người dùng muốn nó đồng thời là **màn hình
thông tin luôn bật**: nhìn nhanh tình trạng máy tính (tải, nhiệt độ, RAM, ổ đĩa, mạng), xem giờ, thời
tiết ngoài trời, lịch tháng và danh sách việc cần làm mà họ ghi từ app desktop. Các màn này là những
**slide vuốt ngang**, cùng chỗ với lưới nút hiện có.

Phần này làm trước một phần lộ trình giai đoạn 3–4 (slide vuốt, slide thông số) và thêm hai thứ chưa có
trong lộ trình: thời tiết và việc cần làm.

## 2. Mục tiêu, không làm, coi là thất bại

**Mục tiêu**

- Bốn slide, mặc định theo thứ tự: (1) **Tổng quan** — kiểu B của bản mẫu; (2) **Chi tiết** — kiểu A;
  (3) **Lưới nút** hiện có; (4) **Lịch & việc** — kiểu slide 3 của bản mẫu. Chung một tông tối (mục 6).
- Số liệu máy tính cập nhật mỗi giây khi slide đang hiện.
- Thời tiết hiện tại + 5 ngày tới theo thành phố người dùng chọn trong app desktop.
- Việc cần làm: thêm/sửa/xoá/sắp xếp trên desktop; trên điện thoại chạm để đánh dấu xong/bỏ xong, đồng
  bộ ngược về desktop ngay.
- Thứ tự slide và bật/tắt từng slide chỉnh trong app desktop.
- Vẫn chạy mượt trên Android 5.0, máy RAM 1–2 GB.

**Không làm (lần này)**

- Không đồng bộ với Google Calendar/Outlook; lịch chỉ hiện tháng và đánh dấu ngày có việc (theo hạn của việc).
- Không sửa nội dung việc trên điện thoại (chỉ đánh dấu xong).
- Không icon động trên từng nút, không tuỳ biến bố cục từng thẻ trong slide.
- Không cài driver bên thứ ba để đọc nhiệt độ/công suất CPU (LibreHardwareMonitor, WinRing0…).
- Không lưu lịch sử số liệu qua lần khởi động lại agent.
- Không WebView, không thư viện AndroidX.

**Coi là thất bại dù chạy được**

- Điện thoại cũ nóng/giật/tụt pin nhanh vì vẽ lại liên tục khi không có gì đổi.
- Vuốt chuyển slide làm bấm nhầm nút hoặc làm nhả phím `hold` đang giữ.
- Nội dung việc cần làm hoặc vị trí người dùng đi qua mạng LAN không mã hoá.
- Thẻ thông số "biến mất" trên máy không đọc được cảm biến khiến bố cục nhảy lung tung (phải hiện "—").

## 3. Ràng buộc

- Giữ mọi ràng buộc của thiết kế gốc và giao thức v2: minSdk 21, không AndroidX/Play Services, Rust 2024
  `rust-version = "1.90"`, `unsafe_code = "forbid"`, mọi message mới chỉ đi trong **pha mã hoá** (sau `welcome`).
- `PROTOCOL_VERSION` giữ là **2**: các message mới là bổ sung; điện thoại bỏ qua `type` lạ ở pha mã hoá.
- Thời tiết lấy từ **Open-Meteo** (miễn phí, không cần khoá API): geocoding API để tìm thành phố, forecast API
  để lấy thời tiết. Agent là bên duy nhất gọi Internet; điện thoại không gọi.
- Chuỗi giao diện cố định viết tiếng Anh như hiện tại; **tên thứ/tháng theo ngôn ngữ của điện thoại**
  (`java.text`), nên máy tiếng Việt sẽ thấy "Thứ Hai", "Tháng 12".

## 4. Các cách đã cân nhắc

| Cách | Được | Mất | Kết luận |
|---|---|---|---|
| **1. Vẽ bằng Canvas trên Android, agent gửi số liệu thô** | Nhẹ, mượt trên máy cũ, chạy API 21, không thư viện mới, vài trăm byte/giây | Nhiều code vẽ phía Android | **Chọn** (người dùng chốt 2026-12-21) |
| 2. WebView hiển thị HTML | Dùng lại gần nguyên bản mẫu | WebView API 21 là Chrome cũ: CSS hỏng, giật, tốn pin | Loại |
| 3. Agent vẽ ảnh rồi gửi xuống | Điện thoại không phải làm gì | Nặng mạng, trễ, chữ mờ, khó chạm đánh dấu việc | Loại |

## 5. Kiến trúc

```
Agent (Rust)                                             Điện thoại (Kotlin)
 sensors task ── mỗi 1 s ──► StatsSnapshot ──┐
 weather task ── mỗi 15'/khi đổi thành phố ──┤──► broadcast tới phiên có subscribe ──► SlidePager
 dashboard store (JSON) ── khi đổi ──────────┘        (khung mã hoá v2)                   ├ OverviewSlide (B)
   ▲  todo CRUD, thành phố, thứ tự slide                                                  ├ DetailsSlide (A)
   │                                                                                       ├ DeckGridView (có sẵn)
 Tauri UI "Dashboard"                    todoSet {id, done} ◄──────────────────────────── └ AgendaSlide
```

### 5.1 Giao thức (bổ sung vào v2, chỉ ở pha mã hoá)

| Chiều | `type` | Nội dung | Khi nào |
|---|---|---|---|
| agent → ĐT | `slides` | `order`: mảng id trong `overview`, `details`, `deck`, `agenda` (chỉ các slide đang bật, theo thứ tự) | Ngay sau `layout`; mỗi khi người dùng đổi |
| ĐT → agent | `subscribe` | `stats`: bool | Khi slide số liệu hiện/ẩn, khi app vào nền |
| agent → ĐT | `stats` | một `StatsSnapshot` (dưới) | Mỗi 1 s, chỉ tới phiên đang `subscribe stats=true` |
| agent → ĐT | `statsHistory` | `intervalMs`, mảng `StatsPoint` ≤ 720 điểm | Một lần khi phiên vừa `subscribe stats=true` |
| agent → ĐT | `weather` | `place`, `current`, `daily[5]`, `updatedAt` | Sau `layout` nếu có dữ liệu; mỗi lần làm mới thành công |
| agent → ĐT | `agenda` | `todos[]` | Sau `layout`; mỗi khi danh sách đổi (kể cả từ chính điện thoại) |
| ĐT → agent | `todoSet` | `id`, `done` | Người dùng chạm ô vuông |
| ĐT → agent | `cancel` | `buttonId` | Ngón chạm vào nút rồi bị nhận là vuốt: agent **bỏ** lần nhấn đó — nút `tap` không chạy hành động, nút `hold` thả phím đang giữ. `cancel` cho nút không đang nhấn → bỏ qua, không lỗi |

`StatsSnapshot` (mọi trường số có thể `null` = không đọc được → điện thoại hiện "—"):

```json
{ "t": 1797825314000,
  "cpu": { "name": "AMD Ryzen 7 5700X3D", "loadPct": 6.1, "clockMHz": 3650, "tempC": 46.0,
           "powerW": null, "voltageV": null, "coreLoadPct": [3.0, 12.5, …] },
  "gpu": { "name": "NVIDIA GeForce RTX 3080 Ti", "loadPct": 0.0, "tempC": 49.0, "hotspotC": null,
           "powerW": 60.5, "vramUsedMB": 1536, "vramTotalMB": 12288, "clockMHz": 360 },
  "ram": { "usedMB": 19968, "totalMB": 32768 },
  "disks": [ { "name": "C:", "usedGB": 720, "totalGB": 4000 } ],
  "net": { "downBps": 3880000, "upBps": 1360000 } }
```

- `layout.buttons[]` thêm trường `mode` (`"tap"` | `"hold"`) để điện thoại biết nút nào đang giữ phím (bổ sung, fixture `server.layout.json` cập nhật theo).
- `gpu` là `null` khi không có GPU đọc được. `disks` tối đa 4 ổ cố định (bỏ ổ mạng/ổ ảo, ổ < 1 GB).
- `StatsPoint` = `{t, cpuLoadPct, gpuLoadPct, cpuTempC, gpuTempC, ramPct, downBps, upBps}` (trường có thể null).
- Lịch sử: agent giữ vòng 1 giờ ở độ phân giải 5 s (720 điểm) — đủ cho biểu đồ "1 giờ qua" của mạng và
  các biểu đồ nhỏ; điện thoại nối thêm mỗi `stats` mới vào bộ đệm riêng.
- `weather`: `place` {`name`, `country`}; `current` {`tempC`, `code` (mã WMO), `windKmh`, `isDay`};
  `daily[]` {`date` "YYYY-MM-DD", `code`, `maxC`, `minC`}; `updatedAt` (ms). Không có thành phố hoặc chưa lấy
  được lần nào → không gửi; điện thoại hiện "Set a city in DeckStudio on your computer".
- `todos[]`: {`id` (chuỗi ngẫu nhiên do agent sinh), `title` (≤ 200 ký tự), `note` (≤ 1000, có thể rỗng),
  `due` ("YYYY-MM-DD" hoặc null), `done`, `order`}. `todoSet` với `id` không tồn tại → `error badMessage`.
- Bảo mật: tất cả nằm trong khung AES-GCM như mọi message pha mã hoá. Agent chỉ gửi **toạ độ** thành phố
  (không gửi gì về người dùng) tới Open-Meteo qua HTTPS.

### 5.2 Agent

- **Đọc cảm biến** — crate mới `crates/deckstudio-sensors`, trait `SensorSource` để test bằng nguồn giả:
  - `sysinfo`: tải CPU tổng và từng nhân, xung nhịp, RAM, ổ đĩa, mạng (tốc độ = chênh lệch byte / thời gian),
    nhiệt độ qua `Components` khi nền tảng cho (Linux tốt; Windows/macOS thường không có → `null`).
  - NVIDIA: NVML (thư viện động có sẵn cùng driver NVIDIA, nạp lúc chạy; không có → `gpu = null`) cho tải,
    nhiệt độ, công suất, VRAM, xung nhịp. Hot spot/memory junction NVML không công khai → `null` ở v1.
  - Không đọc được cảm biến nào thì trường đó `null`, **không** báo lỗi lên UI.
- **Lấy mẫu**: hai nhịp. (1) Vòng lịch sử **5 s luôn chạy** khi agent chạy (kể cả không có điện thoại), để biểu
  đồ "1 giờ qua" có sẵn dữ liệu ngay khi mở slide; chi phí nhỏ (một lần đọc `sysinfo` + NVML mỗi 5 s). (2) Nhịp
  **1 s** chỉ chạy khi có ≥ 1 phiên `subscribe stats=true`, và chỉ nhịp này gửi `stats`.
- **Thời tiết**: task làm mới mỗi 15 phút và ngay khi đổi thành phố; lỗi mạng → giữ dữ liệu cũ, thử lại sau
  1 phút rồi giãn dần tới 15 phút; dữ liệu cũ hơn 3 giờ vẫn gửi kèm `updatedAt` để điện thoại hiện "updated 3 h ago".
- **Kho dashboard**: `dirs::config_dir()/DeckStudio/dashboard.json` — `{version, place {name,country,lat,lon,timezone}?,
  slides {order[], enabled{}}, todos[]}`; ghi nguyên tử, file hỏng thì báo lỗi lên UI và không ghi đè (như
  `devices.json`).
- **Phát tới điện thoại**: mỗi thay đổi kho (UI desktop hoặc `todoSet`) phát `agenda`/`slides` tới mọi phiên.

### 5.3 App desktop (Tauri + React)

Mục mới **Dashboard** trong cửa sổ:
- **Thời tiết**: ô tìm thành phố (gọi geocoding qua agent, hiện 5 kết quả "Hà Nội, Việt Nam"), chọn → lưu và
  lấy thời tiết ngay; hiện thời tiết hiện tại để người dùng thấy đã chạy.
- **Việc cần làm**: thêm (tiêu đề, ghi chú, hạn), sửa, xoá, kéo-thả sắp xếp, đánh dấu xong; cập nhật trực tiếp
  khi điện thoại đánh dấu.
- **Slide**: bốn slide với công tắc bật/tắt và nút lên/xuống để đổi thứ tự; luôn phải còn ≥ 1 slide bật.

### 5.4 Điện thoại

- `DeckActivity` chứa `SlidePager` (custom `ViewGroup`) với các slide theo `slides.order`; mặc định khi chưa nhận
  `slides`: chỉ lưới nút (tương thích agent cũ trong cùng v2).
- **Vuốt**: chỉ tính là vuốt khi ngón đi ngang ≥ 48 dp và theo phương ngang nhiều hơn dọc. Khi một ngón bắt đầu trên
  nút rồi được nhận là vuốt, điện thoại gửi `cancel {buttonId}` thay vì `release`, nên nút `tap` **không chạy** (hiện
  nay trượt khỏi nút vẫn chạy khi nhấc tay — hành vi này đổi theo). `press` vẫn gửi ngay khi chạm để push-to-talk
  không bị trễ. **Đang có ngón giữ một nút `mode = hold` thì không chuyển slide** (cử chỉ vuốt bị bỏ qua, nút vẫn giữ). Chấm chỉ trang ở đáy; slide
  mở lại đúng slide cuối cùng đã xem.
- **Hướng màn**: các slide thiết kế cho màn ngang; `DeckActivity` khoá `sensorLandscape` (quyết định của Claude —
  lưới nút vẫn dùng tốt ở màn ngang).
- **Vẽ**: mỗi slide là một `View` vẽ bằng Canvas, chỉ `invalidate()` khi nhận dữ liệu mới (≤ 1 lần/giây) hoặc
  mỗi phút cho đồng hồ; không animation liên tục. Bộ đệm lịch sử tối đa 720 điểm.
- **Subscribe**: gửi `subscribe stats=true` khi slide Tổng quan/Chi tiết đang hiện và app ở foreground;
  `false` khi rời slide hoặc `onPause`.
- **Lịch & việc**: đồng hồ lớn (giờ điện thoại), thứ/ngày, thời tiết hiện tại + 5 ngày (biểu tượng vẽ bằng
  Canvas theo mã WMO: nắng, mây, mưa, tuyết, sấm, sương mù), lịch tháng (hôm nay viền xanh, ngày có việc chưa
  xong gạch chân vàng, mũi tên đổi tháng), danh sách việc (chưa xong trước, rồi theo `order`; chạm ô vuông gửi
  `todoSet` và đổi ngay trên máy, agent xác nhận bằng `agenda`); quá nhiều việc thì cuộn dọc trong khung.

## 6. Giao diện chung (tông tối)

Theo bản mẫu v2: nền `#0B0D12`, thẻ `#151922`, thẻ phụ `#1B2030`, viền `#262C3B`, chữ `#E8ECF4`, chữ phụ `#8A93A6`;
màu chỉ để phân biệt số liệu — CPU `#5B8CFF`, GPU/RAM `#2FD28A`, ổ đĩa `#C86BFF`, mạng `#22D3EE`, cảnh báo `#F5B942`,
cuối tuần `#F08BB4`. Đồng hồ vòng nhiệt độ đổi xanh → vàng (≥ 75 °C) → đỏ (≥ 90 °C). Bo góc 14 dp (thẻ), 9 dp
(ô con). Chữ số lớn mảnh (light), nhãn viết hoa nhỏ. Lưới nút giữ màu nút do bố cục quy định nhưng nền slide đổi sang `#0B0D12`.

## 7. Kiểm thử

- Rust: snapshot JSON từ nguồn cảm biến giả (gồm trường `null`); parse phản hồi Open-Meteo từ file mẫu
  (không gọi mạng trong test); backoff làm mới thời tiết; kho dashboard (CRUD, file hỏng, giữ ≥ 1 slide);
  server: `stats` chỉ tới phiên đã subscribe, `todoSet` phát `agenda` tới mọi phiên, id lạ → `badMessage`;
  dispatcher: `cancel` sau `press` của nút `tap` không chạy hành động, của nút `hold` thả phím; `cancel` thừa bị bỏ qua.
- Fixture dùng chung trong `protocol/fixtures/` cho mọi message mới; test ở cả Rust và Kotlin.
- Kotlin: tạo lưới lịch tháng (tuần bắt đầu theo locale, tháng nhuận), bộ đệm lịch sử, ánh xạ mã WMO → biểu tượng,
  logic vuốt (ngưỡng, huỷ chạm, chặn khi đang giữ `hold`) bằng lớp thuần, định dạng số ("—", MB/GB, Mbps).
- UI desktop: vitest cho phần logic thuần (sắp xếp việc, giữ ≥ 1 slide).
- Thử tay: emulator + điện thoại thật; theo dõi nhiệt và pin khi để slide Tổng quan 30 phút.

## 8. Quyết định của Claude (có thể đổi)

- Khoá màn ngang cho `DeckActivity`.
- Nhiệt độ/công suất/điện áp CPU trên Windows và Mac thường là "—" ở v1 (không cài driver).
- Lịch sử 1 giờ ở độ phân giải 5 s, không lưu qua khởi động lại.
- Thời tiết làm mới 15 phút; đơn vị °C và km/h.
- Nhịp 1 s chỉ chạy khi có điện thoại đang xem slide số liệu; vòng lịch sử 5 s luôn chạy.
- Thêm `cancel {buttonId}` và `layout.buttons[].mode` vào giao thức v2 (bổ sung) để vuốt không bấm nhầm và để chặn vuốt khi đang giữ `hold`.
- Tên thứ/tháng theo ngôn ngữ điện thoại; chuỗi cố định tiếng Anh.

## 9. Để người xây dựng tự quyết

- Bố cục pixel cụ thể của từng thẻ trên các kích thước màn khác nhau (giữ tinh thần bản mẫu).
- Thư viện HTTP phía Rust cho Open-Meteo (ưu tiên `reqwest` với rustls) và crate NVML.
- Cách chia file/lớp trong Kotlin, miễn có lớp thuần để test như mục 7.
