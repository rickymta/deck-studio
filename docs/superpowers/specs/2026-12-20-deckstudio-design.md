# DeckStudio — Thiết kế

Ngày: 2026-12-20 · Trạng thái: chờ duyệt

## 1. Ý tưởng và lý do

Biến điện thoại Android đời cũ (đang nằm trong ngăn kéo) thành một bàn phím macro kiểu Stream Deck
để điều khiển máy tính Windows (và macOS ở giai đoạn sau). Điện thoại chỉ là **màn hình bấm**:
hiển thị lưới nút, gửi sự kiện bấm, hiển thị trạng thái. Mọi logic, cấu hình và việc thực thi nằm ở
**agent** chạy trên máy tính.

Lý do chọn kiến trúc "điện thoại câm, máy tính thông minh":

- Máy cũ yếu và khó cập nhật: app trên điện thoại càng mỏng càng ít phải cài lại.
- Cấu hình (nút, icon, hành động) chỉ có một nguồn duy nhất, sửa trên máy tính là điện thoại cập
  nhật ngay.
- Việc điều khiển máy (giả lập phím, mở app, OBS…) vốn chỉ làm được ở phía máy tính.

## 2. Mục tiêu, không làm, và những điều coi là thất bại

**Mục tiêu**

- Chạy được trên Android 5.0 (API 21) trở lên, máy RAM 1–2 GB vẫn mượt.
- Bấm nút → máy tính thực hiện hành động với độ trễ cảm nhận gần như tức thì (mục tiêu < 50 ms
  trong LAN, đo từ lúc chạm tới lúc agent bắt đầu thực thi).
- Kết nối qua Wi-Fi LAN và qua USB (`adb reverse`).
- Ghép nối bằng mã QR, an toàn trước các máy khác trong cùng mạng.
- Nút có trạng thái hai chiều (ví dụ: mic đang tắt, OBS đang ghi).
- Windows trước, macOS sau.

**Không làm (ít nhất là ở v1)**

- iPhone/iOS (đã quyết định bỏ).
- Android dưới 5.0.
- Điều khiển qua Internet / cloud / relay.
- Bluetooth (để sang giai đoạn 8, sau v1; xem mục 8 "Đường truyền"). Nơi không có router thì dùng
  hotspot, không cần code thêm.
- Phát hành trên Google Play (v1 phát hành APK qua GitHub Releases).
- Hệ thống plugin cho bên thứ ba.
- Desktop Linux (để ngỏ, không chặn kiến trúc nhưng không cam kết).

**Coi là thất bại dù vẫn "chạy được"**

- Người khác trong cùng Wi-Fi điều khiển được máy tính mà không qua ghép nối.
- Đổi một nút hay một icon mà phải cài lại APK.
- Bấm nút thấy trễ rõ rệt, hoặc mất kết nối mà không tự nối lại.
- App làm điện thoại cũ nóng, giật, hoặc hao pin bất thường khi đứng yên.

## 3. Ràng buộc

- Stack đồng bộ với các dự án *-studio hiện có (CurlStudio): Cargo workspace, Rust edition 2024,
  Tauri 2, React 19 + Vite + Tailwind 4 + zustand, pnpm, giấy phép MIT.
- Workspace của các dự án hiện có đặt `unsafe_code = "forbid"`. Việc giả lập phím/chuột cần gọi API
  hệ điều hành, nên phần đó được cô lập trong một crate riêng được phép `unsafe`, hoặc dựa hoàn toàn
  vào crate `enigo` (xem mục 6).
- Android: Kotlin, **minSdk 21 (Android 5.0) — đã chốt với người dùng để phủ được nhiều máy nhất**,
  targetSdk theo bản mới nhất mà Google yêu cầu. Hệ quả: các thư viện AndroidX/Jetpack đang dần nâng
  minSdk lên 23, nên mỗi thư viện phải ghim ở bản cuối cùng còn hỗ trợ API 21, khai báo tập trung
  trong version catalog để dễ kiểm soát. Hạn chế tối đa số thư viện. Máy dev đã có JDK 21 và
  Android SDK (platform 33–36).
- Không phụ thuộc Google Play Services (nhiều máy cũ không có hoặc bản quá cũ).

## 4. Các cách đã cân nhắc

| Cách | Mô tả | Được | Mất | Kết luận |
|---|---|---|---|---|
| A. App Android native + agent Rust/Tauri | Kotlin vẽ lưới nút, nói chuyện với agent qua WebSocket | Nhẹ nhất trên máy yếu, có rung phản hồi, giữ màn hình sáng, toàn màn hình, USB qua adb | Phải viết giao diện điện thoại bằng Kotlin | **Chọn** |
| B. Web app do agent phục vụ, điện thoại mở bằng trình duyệt/WebView | Một giao diện web dùng chung | Không cần cài app, giao diện cập nhật từ agent | WebView trên máy cũ chậm và lỗi thời, khó giữ màn hình sáng / toàn màn hình, rung kém | Loại — chỉ đáng giá khi cần hỗ trợ iPhone, mà iPhone đã bị bỏ |
| C. Flutter | Một codebase UI | Quen thuộc nếu đã biết Flutter | APK nặng, render trên GPU cũ kém, thêm một ngôn ngữ vào stack | Loại |

## 5. Kiến trúc tổng thể

```
┌──────────────────────┐   WebSocket (JSON)    ┌────────────────────────────────────┐
│ Android app (Kotlin) │ ◀──────────────────▶ │ Agent (Rust, Tauri tray app)       │
│ - lưới nút           │   HTTP GET icon       │ - server WS + HTTP                 │
│ - gửi press/release  │                       │ - cấu hình & bố cục                │
│ - hiện trạng thái    │   Wi-Fi LAN           │ - thực thi hành động               │
│ - tự nối lại         │   hoặc USB (adb)      │ - nguồn trạng thái (OBS, mic…)     │
└──────────────────────┘                       │ - UI cấu hình (React)              │
                                               └────────────────────────────────────┘
```

### 5.1 Cấu trúc thư mục (monorepo)

```
deck-studio/
├─ Cargo.toml                 workspace
├─ crates/
│  ├─ deckstudio-core/        giao thức, mô hình cấu hình, bộ điều phối hành động, server WS/HTTP
│  └─ deckstudio-input/       giả lập phím/chuột/media theo từng OS (cho phép unsafe nếu cần)
├─ src-tauri/                 vỏ Tauri mỏng: tray, cửa sổ cấu hình, lệnh gọi xuống core
├─ src/                       UI cấu hình (React 19 + Vite + Tailwind 4 + zustand)
├─ android/                   app Android (Gradle Kotlin DSL)
├─ protocol/
│  ├─ PROTOCOL.md             đặc tả giao thức
│  └─ fixtures/*.json         message mẫu, dùng làm test cho cả Rust lẫn Kotlin
└─ docs/
```

`protocol/fixtures` là "hợp đồng" giữa hai bên: test Rust và test Kotlin cùng đọc các file này để
bảo đảm hai phía hiểu message giống nhau.

## 6. Agent trên máy tính

**Thành phần**

- **Server**: một cổng TCP duy nhất (mặc định 8787, đổi được), dùng axum: `GET /ws` cho WebSocket,
  `GET /icons/<hash>.png` cho icon. Chỉ lắng nghe trên các interface LAN và loopback.
- **Cấu hình**: file JSON trong thư mục config của người dùng (`dirs::config_dir()/DeckStudio/`).
  Gồm profiles → pages → buttons. Icon lưu riêng theo hash nội dung.
- **Bộ điều phối hành động**: nhận `press`/`release` → tra nút → chạy hành động trên một task
  tokio riêng, không chặn kết nối.
- **Nguồn trạng thái** (state providers): tác vụ nền theo dõi trạng thái bên ngoài (OBS, mic…) và
  đẩy `state` xuống mọi điện thoại đang kết nối.
- **UI cấu hình**: cửa sổ Tauri — lưới nút kéo-thả, chọn icon, màu, nhãn, gán hành động, quản lý
  trang và thiết bị đã ghép nối. Lưu là đẩy bố cục mới xuống điện thoại ngay.
- **Tray**: trạng thái kết nối, mở cửa sổ cấu hình, hiện QR ghép nối, thoát. Tuỳ chọn chạy cùng
  Windows.

**Hành động (v1)**

| Loại | Ví dụ | Cài đặt |
|---|---|---|
| `hotkey` | Ctrl+Shift+M | `enigo` (Windows `SendInput`, macOS `CGEvent`) |
| `text` | gõ một đoạn chữ | `enigo` |
| `launch` | mở app / file | `std::process::Command` / `open` |
| `url` | mở URL | `tauri-plugin-opener` hoặc `open` crate |
| `command` | chạy lệnh shell | `std::process::Command`, có timeout |
| `media` | play/pause, next, mute | phím media qua `enigo` |
| `volume` | tăng/giảm/đặt mức | Windows Core Audio (giai đoạn sau) |
| `page` | chuyển trang / vào thư mục / quay lại | xử lý trong agent, đẩy layout mới |
| `multi` | chuỗi hành động có độ trễ | bộ điều phối |
| `obs` | đổi scene, bật/tắt ghi, stream | obs-websocket v5 (giai đoạn sau) |

Mỗi nút có thể là **toggle**: có hai trạng thái, icon/màu theo trạng thái, trạng thái lấy từ nguồn
trạng thái nếu có (ví dụ OBS) hoặc agent tự nhớ.

**Cách nút kích hoạt** (mỗi nút chọn một chế độ):

- `tap` (mặc định): chạy hành động khi ngón tay **nhấc lên** (`release`). Nếu nút có gán hành động
  nhấn giữ thì giữ quá 500 ms sẽ chạy hành động nhấn giữ thay vì hành động thường.
- `hold`: chỉ dành cho `hotkey`. Nhấn xuống thì giữ phím, nhấc lên thì thả phím (push-to-talk).
  Chế độ này không đi kèm hành động nhấn giữ.
- Mất kết nối khi đang giữ: agent tự thả mọi phím đang giữ của thiết bị đó, không để kẹt phím.

**Nhiều điện thoại cùng lúc**

- **Trang đang xem** tính riêng cho từng điện thoại: điện thoại này mở thư mục không làm điện thoại
  kia đổi trang.
- **Trạng thái toggle** dùng chung, vì nó phản ánh trạng thái của máy tính (mic, OBS…), nên mọi điện
  thoại cùng thấy.
- Trước giai đoạn 5, mọi điện thoại dùng chung một profile. Từ giai đoạn 5 mỗi thiết bị chọn được
  profile riêng.

**Lưu ý hệ điều hành**

- Windows: cơ chế UIPI chặn gửi phím vào cửa sổ chạy quyền Admin nếu agent không chạy Admin. Ghi
  rõ trong tài liệu; có tuỳ chọn "chạy agent với quyền Admin".
- macOS: cần quyền Accessibility; UI phải phát hiện thiếu quyền và hướng dẫn mở System Settings.

## 7. App Android

- Kotlin, View truyền thống (không dùng Compose) để nhẹ trên máy yếu. Một Activity chính vẽ lưới
  nút bằng một custom View (vẽ thẳng lên Canvas), tránh tạo hàng chục View lồng nhau.
- WebSocket bằng OkHttp (hỗ trợ API 21).
- Giữ màn hình sáng (`FLAG_KEEP_SCREEN_ON`), toàn màn hình immersive, khoá hướng xoay theo lựa
  chọn, tuỳ chọn giảm độ sáng sau N giây không chạm.
- Rung nhẹ khi bấm (tuỳ chọn).
- Icon tải qua HTTP, lưu cache trên đĩa theo hash — chỉ tải icon mới khi hash đổi.
- Tự nối lại với backoff khi mất kết nối; hiện lớp phủ "Đang kết nối lại…".
- Màn hình ghép nối: quét QR bằng camera (thư viện quét mã không phụ thuộc Play Services, ví dụ
  ZXing), hoặc nhập tay địa chỉ.
- Phân phối: APK ký bằng khoá release, đăng trên GitHub Releases.

## 8. Giao thức

WebSocket. Sau bắt tay, mỗi message là một object JSON có trường `type`, được **mã hoá và xác thực**
(xem mục "Bảo mật" bên dưới). Bản nháp các message:

| Chiều | `type` | Nội dung chính |
|---|---|---|
| ĐT → agent | `pair` | `deviceId`, tên thiết bị, `proof` = HMAC(bí mật QR, deviceId ‖ nonce) — chỉ dùng lần đầu |
| agent → ĐT | `paired` | xác nhận (không gửi token nào qua mạng) |
| ĐT → agent | `hello` | `protocol` (số phiên bản), `deviceId`, `appVersion`, kích thước màn hình, `nonceC` |
| agent → ĐT | `challenge` | `nonceS` |
| ĐT → agent | `auth` | `mac` = HMAC-SHA256(token, nonceC ‖ nonceS) |
| agent → ĐT | `welcome` / `error` | tên máy tính, phiên bản agent — từ đây mọi message đều mã hoá |
| agent → ĐT | `layout` | trang hiện tại: `rows`, `cols`, danh sách nút (`id`, `label`, `iconHash`, `bg`, `fg`, `state`) |
| agent → ĐT | `state` | cập nhật trạng thái/nhãn/icon của một hoặc vài nút |
| ĐT → agent | `press` / `release` | `buttonId`, thời điểm |
| hai chiều | `ping` / `pong` | giữ kết nối, đo độ trễ |

Ghép nối lần đầu:

1. Người dùng bấm "Thêm thiết bị" trên agent → agent tạo **bí mật ghép nối dùng một lần** (32 byte
   ngẫu nhiên), hiện QR chứa
   `deckstudio://pair?host=<ip>&port=<port>&secret=<bí mật>&fp=<định danh agent>`. Hết hạn sau 2 phút.
2. ĐT quét QR, gửi `pair` kèm `proof`. Agent kiểm tra rồi cả hai bên **tự suy ra token** của thiết bị
   = HKDF-SHA256(bí mật QR, `deviceId`). Token chỉ đi qua camera, không bao giờ đi qua mạng.
3. Các lần sau dùng `hello` → `challenge` → `auth`.
4. Thu hồi thiết bị từ UI agent.

### Bảo mật

Mô hình đe doạ: kẻ tấn công **chủ động** trong cùng LAN (nghe lén, ARP spoofing, chèn gói tin). Lý do
phải tính tới kẻ chủ động: hành động `command` chạy lệnh shell, nên chèn được một `press` giả là
chiếm được máy.

- Không dùng TLS (chứng chỉ tự ký trên Android cũ rất phiền), thay bằng mã hoá ở tầng message.
- Sau `auth`, hai bên suy ra **khoá phiên** = HKDF-SHA256(token, nonceC ‖ nonceS), mỗi chiều một khoá.
- Mỗi message sau đó được mã hoá bằng **AES-256-GCM** (có sẵn trong `javax.crypto` từ API 21; phía
  Rust dùng crate `aes-gcm`), nonce tạo từ bộ đếm tăng dần. Message có bộ đếm sai, lặp lại hoặc
  không giải mã được thì agent đóng kết nối.
- Kết quả: người trong LAN không đọc được, không chèn được và không phát lại được message.
- Icon phục vụ qua HTTP không mã hoá, nhưng chỉ đọc được và tên file là hash nội dung, không đoán
  được. Chấp nhận ở v1.
- Giao thức có trường `protocol` trong `hello` để sau này đổi phiên bản mà không gãy tương thích.

**Tìm lại agent khi IP đổi**: agent quảng bá mDNS `_deckstudio._tcp`; ĐT dùng `NsdManager` để tìm
lại theo định danh agent đã lưu.

**USB**: agent phát hiện `adb` (trong PATH hoặc Android SDK), chạy `adb reverse tcp:8787 tcp:8787`
cho thiết bị đã bật USB debugging; ĐT kết nối tới `127.0.0.1:8787`. ĐT ưu tiên USB nếu có.
Bộ cài **không** đóng gói sẵn `adb` (tránh vấn đề giấy phép và dung lượng). Nếu không tìm thấy `adb`,
UI hướng dẫn từng bước: tải gói platform-tools chính thức của Google, chọn thư mục giải nén, bật USB
debugging trên điện thoại. Kết nối USB là tuỳ chọn; Wi-Fi vẫn là cách mặc định.

### Đường truyền

- v1 chở message qua WebSocket (Wi-Fi hoặc USB qua `adb reverse`). Ở nơi không có router, dùng
  hotspot của Windows hoặc của điện thoại; giao thức không đổi.
- Để sau này thêm **Bluetooth RFCOMM** (giai đoạn 8) mà không phải viết lại: logic phiên phía agent
  không phụ thuộc trực tiếp vào axum/WebSocket mà nhận và gửi `ClientMessage`/`ServerMessage` qua
  một kênh trừu tượng. Trên RFCOMM, mỗi message được đóng gói là độ dài 4 byte big-endian + nội dung.
- Loại bỏ: điện thoại giả làm bàn phím Bluetooth HID (cần Android 9+, chỉ gửi được phím) và
  Bluetooth Low Energy (nhiều máy Android 5 không hỗ trợ vai trò ngoại vi).

## 9. Kiểm thử

- Rust: unit test cho mô hình cấu hình, giao thức (đọc `protocol/fixtures`), bộ điều phối (với một
  `InputBackend` giả, không bấm phím thật).
- Kotlin: unit test cho phân tích message (cùng fixtures), logic nối lại.
- Thử thật trên ít nhất một điện thoại Android 5.x/6.x cũ ở mỗi giai đoạn có thay đổi phía ĐT.
- Thêm emulator API 21 (máy dev hiện mới có platform 33–36, cần tải system image API 21) để test
  tự động trên đúng mức thấp nhất; CI build và chạy test với minSdk 21.
- Đo độ trễ bằng `ping`/`pong` và hiện trên màn hình debug của app.

## 10. Quyết định đã chốt và quyết định tạm (của Claude)

Đã chốt với người dùng:

- Chỉ Android, bỏ iPhone.
- Agent Rust + Tauri, điện thoại là màn hình bấm.
- Android tối thiểu 5.0 (minSdk 21).

Quyết định tạm của Claude (có thể đổi):

- Tên dự án **DeckStudio**, thư mục `H:\Work\deck-studio`, theo kiểu đặt tên các dự án *-studio.
- Dự án mã nguồn mở MIT, phát hành như CurlStudio (GitHub Releases), chưa ký số.
- Windows trước, macOS ở giai đoạn sau.
- View truyền thống thay vì Jetpack Compose.
- Một cổng TCP cho cả WebSocket và icon.
- Chống được kẻ tấn công chủ động trong LAN: token suy ra từ QR, message mã hoá AES-256-GCM (mục 8).
- Nút mặc định chạy khi nhấc tay; chế độ `hold` cho push-to-talk (mục 6).
- Trang đang xem tính riêng từng điện thoại, trạng thái toggle dùng chung (mục 6).
- Không đóng gói `adb`, hướng dẫn người dùng tự tải (mục 8).

## 11. Để người xây dựng tự quyết

- Thư viện cụ thể cho mDNS phía Rust, quét QR phía Android, sinh QR phía agent.
- Cấu trúc chi tiết file cấu hình JSON và schema message (miễn là có fixtures và PROTOCOL.md).
- Giao diện chi tiết của UI cấu hình.
- Cách bố trí màu/kiểu chữ mặc định của nút.
