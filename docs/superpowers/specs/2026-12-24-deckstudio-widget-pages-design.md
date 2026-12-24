# DeckStudio — Trang widget và giao diện mới (đợt 1): Thiết kế

Ngày: 2026-12-24 · Trạng thái: đã triển khai trên nhánh `feature/quandh/widget_pages`, chờ người dùng soát và kiểm trên thiết bị thật · Dựa trên:
[thiết kế gốc](2026-12-20-deckstudio-design.md), [slides](2026-12-21-deckstudio-slides-design.md),
[button editor](2026-12-21-deckstudio-button-editor-design.md) · Tham khảo:
[ersinkoc/phonebox](https://github.com/ersinkoc/phonebox) (MIT)

## 1. Ý tưởng và lý do

DeckStudio đang là "bàn phím macro": điện thoại hiện 3 slide cố định (Thông số, Nút bấm, Lịch & việc) và cửa sổ
máy tính là 3 tab gần như chưa có thiết kế. Người dùng muốn đưa nó sang hướng **"màn hình bàn làm việc"** như
PhoneBox: nhiều trang, mỗi trang tự xếp widget trên lưới; giao diện tối, thẻ bo tròn, số to nét mảnh; và một trình
chỉnh trên máy tính kéo-thả có xem trước. Được phép làm lại những phần chưa ổn.

PhoneBox viết bằng .NET và JavaScript trong WebView nên **không bê mã sang được**; mọi thứ ở đây viết lại bằng Rust,
Kotlin và React, chỉ theo ý tưởng và bố cục. Không sao chép icon, ảnh hay chuỗi văn bản của PhoneBox.

Người dùng chốt ngày 2026-12-24:

- **Giữ Kotlin native** cho màn hình điện thoại. Mỗi widget viết hai lần: Kotlin (điện thoại) và React (xem trước
  trên máy tính).
- Phạm vi đợt 1 như mục 2; các nhóm còn lại của PhoneBox để đợt sau.

## 2. Mục tiêu, không làm, coi là thất bại

**Mục tiêu**

- **Điện thoại:** bỏ 3 slide cố định; thay bằng các **trang widget** trên lưới 12 cột × 6 hàng, vuốt ngang để
  chuyển trang, giao diện theo hướng PhoneBox.
- **14 loại widget** (mục 4): 9 loại chuyển từ nội dung đang có, 5 loại mới.
- **5 mẫu trang:** Home, System, Deck, Planner, Music.
- **Máy tính:** khung mới (thanh trên, thanh bên), trình chỉnh trang kéo-thả có xem trước sống, kho widget có tìm
  kiếm; các màn hình cũ (nút bấm, thiết bị, lịch & việc) chuyển vào khung mới và dùng chung bộ kiểu.
- **Chế độ demo trên trình duyệt:** `pnpm dev` mở được giao diện máy tính trong trình duyệt thường với dữ liệu giả
  (không cần Tauri), để xem và kiểm giao diện.
- Cấu hình cũ không mất: lần chạy đầu sau khi nâng cấp tự tạo trang từ thứ tự slide đang lưu.

**Không làm (đợt này)**

- Hạn mức / phiên AI coding, GitHub, Home Assistant, MQTT, webhook, quy tắc tự động.
- Bộ trộn âm thanh từng ứng dụng, thanh âm lượng trong widget Now Playing (dùng nút trượt âm lượng sẵn có trong
  widget nút bấm).
- Panel trên trình duyệt cho iPhone/tablet, kết nối USB, bố cục dọc (điện thoại vẫn khoá ngang như hiện tại).
- Mỗi điện thoại một bố cục riêng (mọi điện thoại dùng chung một bộ trang).
- Bộ giao diện thay thế (depth / neumorphism / terminal), Smart Stack, đổi phông chữ.
- Đa ngôn ngữ: chuỗi giao diện máy tính giữ tiếng Anh như hiện tại.

**Coi là thất bại nếu**

- Nâng cấp làm mất nút bấm, việc cần làm, thành phố thời tiết, thiết bị đã ghép nối, hoặc buộc ghép nối lại.
- Một widget hiện khác hẳn giữa xem trước và điện thoại (sai nội dung; lệch vài pixel thì chấp nhận).
- Nút `hold`/`confirm` kém an toàn hơn hiện tại (kẹt phím, chạy nhầm khi vuốt).
- File cấu hình hỏng bị ghi đè âm thầm.

## 3. Mô hình dữ liệu

### 3.1 `panel.json` (mới, cùng thư mục với `deck.json`)

```json
{
  "version": 1,
  "pages": [
    {
      "id": "home", "name": "Home", "icon": "home", "enabled": true,
      "widgets": [
        { "id": "w1", "type": "clock", "x": 0, "y": 0, "w": 6, "h": 3,
          "options": { "seconds": true, "date": true, "status": true, "hour12": false } }
      ]
    }
  ]
}
```

- Lưới: `x` 0–11, `y` 0–5, `w`/`h` ≥ kích thước tối thiểu của loại widget, không tràn lưới, **không chồng nhau**.
- 1–16 trang, ít nhất một trang `enabled`; mỗi trang tối đa 24 widget; `id` trang và widget duy nhất trong file
  (chuỗi đọc được, `[a-z0-9-]`, ≤ 32 ký tự); `name` 1–40 ký tự; `icon` là một tên trong bộ icon trang (mục 6.2).
- `options` có kiểu theo từng loại widget (mục 4); thiếu trường thì lấy mặc định, trường lạ là lỗi.
- Ghi nguyên tử; file hỏng thì báo lỗi, **không ghi đè**, agent không khởi động (như `deck.json`).
- Trang đầu tiên đang bật là trang chủ.

### 3.2 Tạo lần đầu (di trú)

Khi chưa có `panel.json`: đọc `slides` trong `dashboard.json` và tạo trang theo đúng thứ tự, cờ bật/tắt đang lưu:
`details` → trang **System**, `deck` → trang **Deck**, `agenda` → trang **Planner**; rồi thêm trang **Home** lên
đầu (bật). Trường `slides` ở nguyên trong `dashboard.json` và agent **vẫn gửi `slides` như cũ** (để app điện thoại
bản cũ còn hiện đủ 3 slide); chỉ giao diện xếp slide và hai lệnh Tauri `get_slides`/`set_slides` bị gỡ. To-do, thành phố, cài đặt thông báo ở nguyên `dashboard.json`.

### 3.3 Quan hệ với bộ nút (`deck.json`)

Không đổi. Widget `deck` hiện **trang nút hiện tại của phiên** (mỗi điện thoại vẫn có một vị trí điều hướng trong
bộ nút, bắt đầu ở trang `home` của deck). Nhiều widget `deck` trên các trang khác nhau cùng hiện một trang nút.
Mỗi trang widget tối đa một widget `deck`.

## 4. Danh mục widget (đợt 1)

Kích thước ghi `rộng × cao` theo ô lưới; "tối thiểu" là cỡ nhỏ nhất được phép.

| Loại | Tên hiển thị | Nhóm | Mặc định | Tối thiểu | Tuỳ chọn | Nội dung |
|---|---|---|---|---|---|---|
| `clock` | Clock | Time | 6×3 | 3×2 | `seconds`, `date`, `status`, `hour12` (bool) | Giờ to, ngày; dòng trạng thái: tên máy tính · độ trễ · pin điện thoại |
| `worldClock` | World clocks | Time | 4×2 | 2×1 | `zones[]` ≤ 4 `{label ≤ 20, tz}` (tên IANA) | Giờ ở vài múi giờ |
| `countdown` | Countdown | Time | 3×2 | 2×1 | `title` ≤ 40, `target` `YYYY-MM-DDTHH:MM` (giờ máy điện thoại) | Đếm ngược tới một thời điểm; quá hạn hiện "Done" |
| `calendar` | Calendar | Time | 4×4 | 3×3 | `weekStart`: `mon` \| `sun` | Lịch tháng, đánh dấu hôm nay và ngày có việc |
| `weather` | Weather | Weather | 4×2 | 3×1 | `forecast` (bool) | Hiện tại; cao ≥ 3 và bật `forecast` thì thêm 5 ngày |
| `todo` | To-do | Personal | 4×4 | 3×2 | `showDone` (bool) | Danh sách việc, chạm để đánh dấu |
| `note` | Note | Personal | 3×2 | 2×1 | `title` ≤ 40, `text` ≤ 500 | Ghi chú tĩnh soạn trên máy tính |
| `battery` | Phone battery | Personal | 2×1 | 2×1 | — | Pin điện thoại, tia sét khi sạc |
| `metric` | Metric tile | Computer | 3×2 | 2×1 | `source`: `cpu` \| `gpu` \| `ram` \| `net` \| `cpuTemp` \| `gpuTemp`; `chart` (bool) | Nhãn màu, số to, dòng phụ, biểu đồ nhỏ ở đáy |
| `chart` | Chart | Computer | 6×3 | 3×2 | `source`: `cpu` \| `gpu` \| `net` | Biểu đồ lớn 1 giờ, tên linh kiện, nhiệt độ/công suất |
| `memory` | Memory & disks | Computer | 6×3 | 3×2 | — | Thanh RAM, VRAM và tối đa 4 ổ đĩa |
| `processes` | Top processes | Computer | 4×3 | 3×2 | `sort`: `cpu` \| `memory` | Các tiến trình nặng nhất (số dòng theo chiều cao, tối đa 10) |
| `media` | Now playing | Media | 6×3 | 4×2 | — | Bìa, tên bài, nghệ sĩ, ứng dụng, thanh tiến độ, lùi / phát-dừng / tới |
| `deck` | Button grid | Controls | 12×6 | 2×1 | — | Trang nút hiện tại (thư mục, OBS, thanh trượt, nút nguồn như cũ) |

Quy tắc chung:

- Số liệu không đọc được hiện "—" (như hiện tại). Widget chưa có dữ liệu hiện khung thẻ với nhãn, không để trống.
- Điện thoại gặp `type` lạ (agent mới hơn app) thì vẽ thẻ trống có tên loại; không lỗi.
- `media`: chỉ Windows có dữ liệu bài hát (GlobalSystemMediaTransportControls). Hệ khác hiện "Nothing playing";
  ba nút vẫn gửi `mediaCmd` và agent bấm phím media như hành động `media` của nút bấm. Trên macOS phím media
  hiện chưa hỗ trợ: agent trả lỗi sẵn có "Media keys are not supported on this computer" (không thêm cờ khả năng
  ở đợt này). Không có bài nào: hiện "Nothing playing".

### Mẫu trang

| Mẫu | Widget |
|---|---|
| Home | `clock` (0,0,6,3) có dòng trạng thái, `weather` (0,3,6,1), `media` (6,0,6,4), 4 `metric` cpu/gpu/ram/net có biểu đồ tại (0,4,3,2) (3,4,3,2) (6,4,3,2) (9,4,3,2) |
| System | `chart` cpu (0,0,6,3), `chart` gpu (6,0,6,3), `memory` (0,3,6,3), `chart` net (6,3,6,3) |
| Deck | `deck` (0,0,12,6) |
| Planner | `clock` (0,0,4,2) không dòng trạng thái, `weather` (0,2,4,4) có dự báo, `calendar` (4,0,4,6), `todo` (8,0,4,6) |
| Music | `media` (0,0,8,6), `clock` (8,0,4,2), `metric` cpu (8,2,4,2), `metric` net (8,4,4,2) |

Mẫu được định nghĩa một chỗ ở lõi Rust (dùng cho di trú và cho giao diện qua một lệnh), không lặp lại ở TypeScript.

## 5. Protocol (vẫn là v2, chỉ thêm)

Không đổi phiên bản, không cần ghép nối lại. Mọi message mới chỉ có ở pha mã hoá; bên nhận bỏ qua `type` lạ.

| Hướng | `type` | Trường | Ghi chú |
|---|---|---|---|
| agent → phone | `panel` | `pages[]` `{id, name, widgets[] {id, type, x, y, w, h, options}}` | Chỉ các trang đang bật, đúng thứ tự. Gửi ngay sau `slides`, và mỗi lần lưu. App mới dùng `panel` và bỏ qua `slides`; `slides` thành message cũ (legacy), agent vẫn gửi |
| phone → agent | `subscribe` | thêm `procs` (bool, mặc định `false`) | `stats` như cũ |
| agent → phone | `procs` | `byCpu[]` ≤ 10 `{name, cpuPct, memMB}` xếp theo CPU giảm dần, và `byMem[]` ≤ 10 cùng dạng xếp theo bộ nhớ (widget chọn danh sách theo tuỳ chọn `sort` của nó) | 2 giây một lần, chỉ tới phiên có `procs=true` |
| agent → phone | `media` | `app`, `title`, `artist`, `album`, `playing`, `positionMs`, `durationMs`, `at` (ms, đồng hồ agent lúc đo `positionMs`), `art` (hash hoặc `null`) — hoặc chỉ `{ "none": true }` | Sau `panel` nếu có; mỗi khi đổi. Bìa tải qua `iconGet`/`icon` sẵn có (PNG vuông ≤ 160 px) |
| phone → agent | `mediaCmd` | `cmd`: `playPause` \| `next` \| `prev` | Agent bấm phím media tương ứng (đường `media` sẵn có) |

- Điện thoại bật `stats` khi trang đang xem có `metric`, `chart` hoặc `memory`; bật `procs` khi có `processes`;
  tắt cả hai khi vào nền (như hiện tại).
- Agent chỉ chạy bộ theo dõi media khi có ít nhất một phiên đang kết nối **và** có trang đang bật chứa `media`;
  chỉ lấy mẫu tiến trình khi có phiên `procs=true`. Trình chỉnh trang đang mở trên máy tính cũng tính là một nơi
  cần dữ liệu (mục 6.2): khi đó thông số, tiến trình và media đều chạy dù không có điện thoại nào.
- Điện thoại tự nội suy vị trí phát từ `positionMs` + thời gian trôi kể từ lúc nhận (khi `playing`).
- App mới gặp agent cũ (không có `panel`): dùng 3 trang mặc định System / Deck / Planner dựng sẵn trong app.
  App cũ gặp agent mới: vẫn nhận `slides` và hiện 3 slide như trước (bỏ qua `panel`).
- Fixture mới trong `protocol/fixtures/` (`server.panel.json`, `server.procs.json`, `server.media.json`,
  `server.mediaNone.json`, `client.mediaCmd.json`, cập nhật `client.subscribe.json`), test ở cả Rust và Kotlin;
  `PROTOCOL.md` cập nhật theo.

## 6. Giao diện

### 6.1 Bộ kiểu chung (cả điện thoại lẫn máy tính)

- Nền gần đen `#07080C`, có vệt sáng rất nhẹ ở góc. Thẻ: nền `#12141B`, viền 1 px `#23262F`, bo 20 dp (điện thoại)
  / 16 px (máy tính). Chữ `#F1F3F7`, chữ phụ `#8B93A4`.
- Màu nhấn theo nguồn: CPU xanh ngọc `#2DD4BF`, GPU xanh chanh `#84CC16`, RAM tím `#A78BFA`, mạng hổ phách
  `#F59E0B` (tải lên xanh dương `#60A5FA`), media hồng `#E879F9`, cảnh báo đỏ `#F0525A`. Nút chính trên máy tính
  dùng xanh ngọc.
- Nhãn thẻ: chữ in hoa, giãn chữ, đậm, cùng màu nhấn. Số: to, nét mảnh, đơn vị nhỏ và nhạt bên cạnh.
- Chấm trang: viên thuốc sáng cho trang hiện tại, chấm mờ cho các trang khác (đã có, giữ).

### 6.2 Máy tính

- **Thanh trên:** logo + tên + phiên bản; viên trạng thái "N phones connected" (xám khi 0); bên phải là
  **Revert** và **Save** của trình chỉnh trang (chỉ hiện ở mục Pages, mờ khi không có thay đổi). Mục Buttons giữ
  nút Save riêng trong màn hình của nó như hiện tại (logic xử lý xung đột khi lưu không đổi).
- **Thanh bên:** Pages · Buttons · Planner · Devices · General. Rời một mục đang có thay đổi chưa lưu thì giữ
  thay đổi (không mất) và hiện dấu chấm ở mục đó.
  - **Pages:** trình chỉnh trang (dưới).
  - **Buttons:** trình chỉnh nút hiện có (kèm OBS), đổi kiểu, không đổi hành vi.
  - **Planner:** thành phố thời tiết, việc cần làm, thông báo (nội dung tab Dashboard cũ, trừ phần xếp slide).
  - **Devices:** ghép nối QR, danh sách thiết bị, địa chỉ để nhập tay.
  - **General:** chạy cùng hệ thống, cổng, phiên bản, thư mục cấu hình.
- **Trình chỉnh trang:**
  - Cột trái: danh sách trang (số thứ tự, icon, tên, số widget), kéo để đổi thứ tự, nút **New page** (trang trống
    hoặc từ mẫu).
  - Đầu trang: chọn icon (bộ ~12 icon nét: home, gauge, grid, calendar, music, bolt, code, chat, star, heart, sun,
    moon), ô tên, công tắc **Shown**, ↑ ↓, **Replace with template…**, **Duplicate page**, **Clear**,
    **Delete page** (hỏi lại; không xoá được trang cuối cùng).
  - Khung điện thoại tỉ lệ 2:1 với lưới 12×6. Widget vẽ bằng **thành phần xem trước thật** với dữ liệu sống của
    máy (thông số, thời tiết, việc, bài đang phát, tiến trình), lấy lại 2 giây một lần khi mục Pages đang mở.
    Giá trị chỉ điện thoại mới có: pin lấy từ điện thoại báo gần nhất (không có thì "—"), độ trễ hiện "—".
    Kéo để di chuyển, kéo góc dưới-phải để đổi cỡ;
    vị trí không hợp lệ (chồng, tràn, nhỏ hơn tối thiểu) thì không nhận và widget về chỗ cũ. Chọn widget rồi dùng
    phím mũi tên để dời, Delete để xoá.
  - Bảng widget đang chọn: mô tả, tuỳ chọn theo loại, bốn ô Column / Row / Width / Height, **Duplicate**,
    **Remove**.
  - Kho widget: theo nhóm, có ô tìm; bấm để thêm vào ô trống đầu tiên vừa cỡ mặc định (không còn chỗ thì báo).
  - **Save** kiểm tra, ghi `panel.json`, đẩy `panel` xuống mọi điện thoại; lỗi kiểm tra hiện ngay tại chỗ.
- **Chế độ demo:** khi không chạy trong Tauri, mọi lệnh gọi xuống agent được chặn ở tầng `invoke` (bộ giả lập
  chính thức `@tauri-apps/api/mocks`) và trả dữ liệu giả, nên **không sửa cách gọi lệnh của các màn hình cũ**.
  Mọi mục đều phải hiện được với dữ liệu giả hợp lý (5 trang mẫu, thông số dao động, 2 thiết bị, một bộ nút nhỏ,
  3 việc, thời tiết, một bài đang phát). Lưu trang, lưu nút và sửa việc cập nhật trạng thái trong bộ nhớ; các lệnh
  cần hệ thống thật (ghép nối QR, nhập ảnh/âm thanh, thử OBS, tìm thành phố, chạy thử hành động) trả kết quả mẫu
  hoặc lỗi "Not available in demo". Thanh trên có viên "Demo data".

### 6.3 Điện thoại

- Mỗi trang là một khung lưới: lề 10 dp, khe 8 dp giữa các widget, chừa dải đáy cho chấm trang (như hiện tại).
- Vuốt ngang ≥ 48 dp để chuyển trang; quy tắc huỷ nút đang chạm và chặn vuốt khi đang giữ nút `hold` giữ nguyên,
  áp dụng cho widget `deck` ở bất kỳ trang nào.
- Chữ và nét co theo kích thước ô của widget, không theo cả màn hình, để widget nhỏ vẫn đọc được.
- Trang đang xem được nhớ qua lần mở lại (theo `id` trang). Trang bị xoá thì về trang đầu.
- Màn hình kết nối / lỗi / ghép nối lại: giữ hành vi, đổi sang bộ kiểu mới.

## 7. Cách xây (đã chốt)

- **Lõi Rust (`deckstudio-core`):** `panel.rs` (mô hình, kiểm tra, mẫu trang, di trú) và `panel_store.rs` (đọc/ghi,
  phát sự kiện) theo đúng khuôn `deck.rs`/`deck_store.rs`. `AgentState` giữ thêm `PanelStore`; vòng phiên gửi
  `panel` sau `layout` và khi store đổi. Thêm `procs`/`media` vào `protocol.rs`, hộp thư phiên (`push.rs`) và
  `publish.rs`.
- **Nguồn dữ liệu mới:** tiến trình qua `sysinfo` trong `deckstudio-sensors`; media qua crate mới
  `deckstudio-media` (WinRT trên Windows, bản rỗng trên hệ khác) theo khuôn `deckstudio-audio`.
- **Tauri:** `panel_cmd.rs` — `get_panel`, `save_panel`, `panel_templates`, `widget_catalog`, `preview_data`.
- **React:** `src/lib/panel.ts` (kiểu, hình học lưới, đặt chỗ, kiểm tra — có test vitest), `src/lib/demo.ts`
  (dữ liệu giả cho chế độ demo), `src/components/ui/*` (nút, thẻ, ô nhập, công
  tắc), `src/components/pages/*` (trình chỉnh), `src/components/widgets/*` (14 thành phần xem trước).
- **Android:** gói `panel/` — mô hình + phân tích `panel`, `PanelPageView` (đặt widget theo lưới), lớp nền
  `WidgetView` (kế thừa bộ vẽ `DashView`), `widgets/*` (14 lớp), `PanelData` (kho dữ liệu chung để widget đọc).
  `SlidePager` dùng lại với id trang; `DeckGridView` dùng lại nguyên trong widget `deck`. `DetailsSlide` và
  `AgendaSlide` bị thay bằng các widget; phần logic thuần (`AgendaLogic`, `CalendarMonth`, `Format`,
  `StatsBuffer`, `WeatherIcons`…) và test của chúng giữ lại.

### Các hướng đã cân nhắc

1. **WebView như PhoneBox** — viết widget một lần cho cả điện thoại và xem trước, thêm widget nhanh. Rủi ro:
   WebView cũ trên Android 5–6 không cập nhật được dễ vỡ giao diện; bỏ phần vẽ native đang có và đã test.
2. **Giữ Kotlin native, viết widget hai lần** — chạy chắc từ Android 5, giữ được `DeckGridView`, bộ vẽ và test;
   đổi lại mỗi widget tốn công gấp đôi và phải canh cho xem trước khớp điện thoại. **Người dùng chọn hướng này.**
3. **Giữ 3 slide, chỉ đổi màu** — rẻ nhất nhưng không cho xếp trang tự do, tức không đạt điều người dùng muốn.

## 8. Thứ tự làm và kiểm thử

Mỗi bước kết thúc ở trạng thái build/test xanh và commit riêng:

1. **Lõi + protocol:** `panel.json`, di trú, message `panel`, fixture. Test Rust: kiểm tra hợp lệ, di trú từ từng
   tổ hợp slide, file hỏng không bị ghi đè, phiên gửi `panel` đúng thứ tự và khi lưu.
2. **Máy tính:** bộ kiểu, khung mới, chế độ demo, trình chỉnh trang, 14 thành phần xem trước, chuyển các màn hình
   cũ vào khung. Test vitest cho hình học lưới và đặt chỗ; kiểm bằng mắt trên trình duyệt ở chế độ demo.
3. **Dữ liệu mới:** tiến trình, media (Windows), `mediaCmd`; test Rust với nguồn giả.
4. **Android:** trang widget native và 14 widget; test JVM cho phân tích `panel`, hình học lưới, quyết định
   `subscribe`, định dạng đếm ngược/múi giờ.
5. **Tài liệu:** README, `PROTOCOL.md`, roadmap, file kiểm thử `docs/verification/2026-12-24-widget-pages.md`
   ghi rõ ca nào PASS, ca nào NOT RUN.

**Giới hạn kiểm thử đã biết:** máy phát triển hiện tại không có JDK nên bước 4 chưa build/test được tại chỗ cho
tới khi cài JDK 21; kiểm trên điện thoại thật vẫn là việc của người dùng như các đợt trước.

## 9. Quyết định của người viết (người dùng chưa nói, có thể sửa)

- Agent vẫn gửi `slides` để app cũ không vỡ trong lúc phần Android chưa build được (mục 3.2, 5).
- Trình chỉnh trang đang mở được tính là nơi cần dữ liệu sống (mục 5, 6.2).
- Save/Revert ở thanh trên chỉ dành cho Pages; Buttons giữ nút Save riêng (mục 6.2).
- Chế độ demo chặn ở tầng `invoke`, không refactor màn hình cũ (mục 6.2).
- macOS: nút media trong widget trả lỗi sẵn có, chưa làm phím media cho macOS (mục 4).
- Giao diện máy tính giữ tiếng Anh; điện thoại chỉ bố cục ngang; mọi điện thoại chung một bộ trang (mục 2).
- Thêm trang Home lên đầu khi tạo `panel.json` lần đầu (mục 3.2).

## 10. Để người xây tự quyết

- Tên lớp/hàm cụ thể, cách chia file trong từng gói, chi tiết thuật toán kéo-thả.
- Hình vẽ từng widget ở các cỡ trung gian (miễn đúng nội dung mục 4 và bộ kiểu mục 6.1).
- Bộ icon trang (vẽ SVG nét đơn giản, không lấy từ PhoneBox).
- Số dòng tối đa của `todo`/`processes` theo chiều cao, cách cắt chữ dài.
