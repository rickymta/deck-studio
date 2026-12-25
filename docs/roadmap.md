# DeckStudio — Lộ trình triển khai

Thiết kế chi tiết: [docs/superpowers/specs/2026-12-20-deckstudio-design.md](superpowers/specs/2026-12-20-deckstudio-design.md)

Nguyên tắc: mỗi giai đoạn kết thúc ở trạng thái **dùng được thật** trên một điện thoại Android cũ,
không có giai đoạn nào chỉ toàn khung rỗng. Windows đi trước, macOS ở giai đoạn 6.

---

## Giai đoạn 0 — Khung dự án

> **Đã xong, trừ** (nhánh `feature/quandh/deckstudio_phase_0_1`):
> zustand chưa cài (hoãn sang giai đoạn 3 theo plan); emulator API 21 chưa tạo được (máy dev Apple Silicon);
> chưa quan sát bằng mắt APK trống trên điện thoại cũ và cửa sổ Tauri.
> Xem [docs/verification/2026-12-20-phase-1.md](verification/2026-12-20-phase-1.md).

- Cargo workspace: `crates/deckstudio-core`, `crates/deckstudio-input`, `src-tauri`.
- UI cấu hình React 19 + Vite + Tailwind 4 + zustand (pnpm), chưa có chức năng.
- Dự án Android trong `android/` (Kotlin, minSdk 21, Gradle Kotlin DSL); version catalog ghim các
  thư viện ở bản còn hỗ trợ API 21.
- Tải system image và tạo emulator API 21 để test trên đúng mức thấp nhất.
- `protocol/PROTOCOL.md` bản đầu + vài fixture JSON; test đọc fixture ở cả Rust và Kotlin.
- Lint/format: clippy, rustfmt, eslint, prettier, Android Lint (ktlint để sau).

**Xong khi**: `cargo test`, `pnpm build`, `./gradlew test` đều chạy xanh; app Android trắng cài được
lên máy cũ; app Tauri mở được cửa sổ trắng.

## Giai đoạn 1 — Đường ống tối thiểu (bấm được phím)

> **Đã triển khai, chờ kiểm trên thiết bị thật.** Build/test xanh và đã kiểm đầu-cuối trên emulator API 36
> với agent harness; còn thiếu điện thoại thật qua Wi-Fi, phím thật trên Windows và đo RTT < 50 ms
> (danh sách ở [docs/verification/2026-12-20-phase-1.md](verification/2026-12-20-phase-1.md)).

- Agent: server WebSocket, bố cục cứng 3×5 nút trong code, hành động `hotkey` và `text` qua `enigo`.
- Chế độ nút `tap` (chạy khi nhấc tay) và `hold` (giữ phím, cho push-to-talk); mất kết nối thì thả
  mọi phím đang giữ.
- Giai đoạn này **chưa có bảo mật**: agent chỉ bật khi đang dev, không dùng hành động `command`.
- Android: màn hình nhập IP:port, kết nối, vẽ lưới nút từ message `layout`, gửi `press`/`release`,
  giữ màn hình sáng, toàn màn hình.
- `ping`/`pong` và hiển thị độ trễ trên màn hình debug.

**Xong khi**: trên Wi-Fi nhà, bấm nút trên điện thoại cũ → máy Windows nhận phím tắt, độ trễ đo
được < 50 ms.

## Giai đoạn 2 — Ghép nối, bảo mật, tự nối lại

> **Đã triển khai, chờ kiểm trên thiết bị thật.** Build/test xanh (Rust 101, Android 81, vitest 13) và đã kiểm
> đầu-cuối trên emulator API 36 với agent harness (ghép nối, thu hồi, ghép lại, tự nối lại sau khi agent khởi động lại,
> từ chối URI dùng lần hai). Còn lại: quét QR bằng camera thật, tự nối lại khi tắt/bật Wi-Fi trên điện thoại thật, thiết bị chưa ghép nối trên LAN thật không gửi được lệnh, mDNS khi IP đổi trên mạng thật, Wireshark,
> "Start with system" trên Windows, khay hệ thống / ghép nối desktop với app Tauri thật, phím thật trên Windows, API 21
> (chi tiết ở [docs/verification/2026-12-21-phase-2.md](verification/2026-12-21-phase-2.md)).

- Bí mật ghép nối một lần + QR trong agent; quét QR trên Android; token suy ra từ bí mật QR
  (HKDF), không đi qua mạng.
- Bắt tay `hello` → `challenge` → `auth` (HMAC-SHA256), sau đó mọi message mã hoá AES-256-GCM
  với khoá phiên và bộ đếm chống phát lại.
- Danh sách thiết bị đã ghép nối, thu hồi thiết bị.
- Tự nối lại với backoff; tìm lại agent qua mDNS khi IP đổi.
- Agent thành ứng dụng tray (chạy nền, menu tray, tuỳ chọn chạy cùng Windows).

**Xong khi**: một thiết bị chưa ghép nối trong cùng LAN không gửi được lệnh; gói tin bắt được bằng
Wireshark không đọc được và phát lại không có tác dụng; tắt/bật Wi-Fi hoặc
khởi động lại agent thì điện thoại tự kết nối lại mà không cần thao tác.

## Giai đoạn 3 — Trình cấu hình trên máy tính

> **Đợt A đã triển khai, chờ kiểm trên thiết bị thật** (nhánh `feature/quandh/button_editor`): `deck.json` nhiều trang/thư mục,
> tab **Buttons** trên app desktop (lưới, kéo-thả, mặt nút ảnh/chữ/biểu tượng, thư viện mẫu Office/Stream, bộ ~40 biểu tượng
> tự vẽ), hành động `hotkey`, `text`, `launch`, `url`, `media`, `sound`, `page`; ảnh lưu theo hash (`icons/`), âm thanh
> (`sounds/`); Android vẽ mặt nút, cache ảnh qua `iconGet`/`icon` trong kênh mã hoá, `pageId` chống `press` cũ. Build/test xanh
> (Rust 280, Android 183, vitest 87) và đã kiểm đầu-cuối trên emulator API 36 với agent harness (7 ca PASS);
> chi tiết và các ca NOT RUN (UI tab Buttons trên app thật, phím media/`launch` thật trên Windows, âm thanh qua loa thật,
> thiết bị thật) ở [docs/verification/2026-12-21-button-editor.md](verification/2026-12-21-button-editor.md).
> **Đợt B (OBS, nút hai trạng thái, âm lượng/mic) đã triển khai, chờ kiểm trên OBS/Windows/thiết bị thật** (nhánh `feature/quandh/obs`): hành động `obs` (scene, ghi, stream, mute nguồn, ẩn/hiện nguồn) qua obs-websocket v5, hành động `system` (thanh trượt âm lượng, mute loa, tắt mic), `state` hai chiều trên nút (sáng/mờ, đổi mặt/màu/nhãn khi bật, theo cả thao tác trên máy tính), mật khẩu OBS trong Keychain/Credential Manager. Build/test xanh (Rust 432, Android 237, vitest 116) và đã kiểm đầu-cuối trên emulator API 36 với agent harness (7 ca PASS, máy chủ OBS giả + FakeAudio); NOT RUN: OBS thật, Core Audio thật trên Windows (kể cả tắt mic trong Teams/Zoom), kho bí mật Windows, thiết bị thật, UI desktop trên app thật — xem [docs/verification/2026-12-21-wave-b.md](verification/2026-12-21-wave-b.md). Còn lại: hành động `command`. Slide vuốt ngang đã làm ở phần slide của giai đoạn 4.

- Mô hình cấu hình: profile → page → button; lưu JSON trong thư mục config người dùng.
- UI: lưới nút, kéo-thả, nhãn, màu, icon (nhập ảnh → agent thu nhỏ và lưu theo hash), chọn số hàng/cột.
- Hành động: `hotkey`, `text`, `launch`, `url`, `command`, `media`, `page` (trang và thư mục).
- Nút hiện ảnh hoặc chữ tuỳ chỉnh (font, màu chữ, màu nền) đặt từ app desktop.
- Hành động `sound`: agent tự phát một file âm thanh ngắn; bấm lần nữa thì dừng, phát hết tự tắt
  (không mở trình phát nhạc ngoài).
- Thư viện thao tác mẫu để kéo vào nút: copy/paste, chụp màn hình, khoá máy, tắt mic, âm lượng,
  chuyển bài, mở app/web, đổi trang (tên và icon riêng của DeckStudio).
- Android: các trang hiện thành **slide vuốt ngang** (có chấm chỉ trang). Chỉ tính là vuốt khi ngón
  đi ngang đủ xa; nút đang chạm bị huỷ; đang giữ nút `hold` thì không chuyển slide.
- Lưu là đẩy `layout` mới xuống mọi điện thoại đang kết nối; icon tải qua kênh mã hoá (`iconGet`/`icon`) và cache theo hash.

**Xong khi**: tạo bố cục 2 trang có thư mục con hoàn toàn từ UI, không sửa file tay, và điện thoại
cập nhật ngay không cần cài lại app.

## Giai đoạn 4 — Hành động nâng cao và trạng thái hai chiều

- `multi`: chuỗi hành động có độ trễ.
- Nút toggle với hai trạng thái (icon/màu theo trạng thái).
- `volume` và mute mic qua Windows Core Audio, có nguồn trạng thái.
- OBS qua obs-websocket v5: đổi scene, bật/tắt ghi/stream; trạng thái OBS hiện trên nút.
- Nhấn giữ (long press) gán được hành động riêng.
- **Slide thông số phần cứng** (đã triển khai): một slide thông số Chi tiết (slide Tổng quan đã gộp vào đây ngày 2026-12-21; CPU/GPU %, RAM, nhiệt độ, công suất, mạng
  lên/xuống, ổ đĩa, lịch sử), agent đẩy số liệu 1 giây một lần chỉ khi có điện thoại đang xem; thứ tự và bật/tắt slide do app
  desktop quyết định. Kèm slide **Lịch & việc** (đồng hồ, thời tiết Open-Meteo 5 ngày, lịch tháng, việc cần làm) — đã triển khai.

> **Đã triển khai (phần slide), chờ kiểm trên thiết bị thật:** slide vuốt ngang, slide Chi tiết (thông số máy tính,
> lịch sử 1 giờ), slide Lịch & việc (đồng hồ, thời tiết Open-Meteo, lịch tháng, việc cần làm) và mục Dashboard trên app desktop.
> Build/test xanh (Rust 157, Android 146, vitest 41) và đã kiểm đầu-cuối trên emulator API 36 với agent harness
> (chi tiết và các ca NOT RUN ở [docs/verification/2026-12-21-slides.md](verification/2026-12-21-slides.md)).
> OBS, volume/mic và nút hai trạng thái đã làm ở đợt B (xem giai đoạn 3); `multi` và long press vẫn chưa làm.

**Xong khi**: nút "Ghi hình" trên điện thoại đổi màu đúng khi bắt đầu/dừng ghi, kể cả khi bấm trong
chính OBS chứ không phải từ điện thoại.

## Trang widget (đợt 1)

Thiết kế: [docs/superpowers/specs/2026-12-24-deckstudio-widget-pages-design.md](superpowers/specs/2026-12-24-deckstudio-widget-pages-design.md)

> **Đã triển khai, chờ kiểm trên điện thoại và app desktop thật** (nhánh `feature/quandh/widget_pages`): điện thoại bỏ 3
> slide cố định, hiện các trang widget tự xếp trên lưới 12 × 6 (`panel.json`); 14 loại widget, 5 mẫu trang; widget mới
> Now playing (chỉ Windows có thông tin bài), Top processes, Note, Countdown, World clocks; cửa sổ máy tính có thanh trên,
> thanh bên (Pages · Buttons · Planner · Devices · General), trình chỉnh trang kéo-thả có xem trước, và chế độ demo trên
> trình duyệt (`pnpm dev`). Build/test xanh (Rust 558, vitest 190, Android 318). Chưa chạy trên điện thoại hay emulator nào,
> chưa kiểm trong cửa sổ Tauri thật, chưa build trên macOS/Linux; chi tiết ở
> [docs/verification/2026-12-24-widget-pages.md](verification/2026-12-24-widget-pages.md).

Nâng cấp từ v0.0.3: `panel.json` được tạo ở lần chạy đầu từ thứ tự slide đang lưu, thêm trang Home lên đầu; agent vẫn
gửi `slides` nên app điện thoại bản cũ còn đủ 3 slide. Tab Dashboard thành mục Planner, bỏ phần xếp slide. Lịch trên điện
thoại bỏ mũi tên chuyển tháng và màu cuối tuần. Tốc độ mạng tính theo bước 1000 (B/s, KB/s, MB/s).

Đợt này không làm:

- Hạn mức / phiên AI coding, GitHub, Home Assistant, MQTT, webhook, quy tắc tự động.
- Bộ trộn âm thanh từng ứng dụng, thanh âm lượng trong widget Now playing.
- Panel trên trình duyệt cho iPhone/tablet, kết nối USB, bố cục dọc.
- Mỗi điện thoại một bố cục riêng.
- Bộ giao diện thay thế, Smart Stack, đổi phông chữ.
- Đa ngôn ngữ cho giao diện.

## Điện thoại làm loa, micro, webcam (4 đợt)

Ý tưởng lấy từ [RustyRelay](https://github.com/Sujalx77/RustyRelay). Windows trước, macOS/Linux sau.

- [x] **Đợt 1**: điện thoại làm loa (nhiều máy cùng lúc), phát riêng tiếng một tab trình duyệt, nghe qua trình duyệt.
      Thiết kế: [phone-speaker-design](superpowers/specs/2026-12-25-deckstudio-phone-speaker-design.md).
      Chưa thử trên điện thoại thật.
- [ ] **Đợt 2**: USB qua `adb reverse`, tự chuyển khi cắm cáp.
- [ ] **Đợt 3**: micro điện thoại → máy tính (cần VB-CABLE), làm cùng webcam, dạng plugin tải về.
- [ ] **Đợt 4**: webcam (camera ảo của Windows 11), làm trước đợt 2 và 3, dạng plugin tải về.
      Thiết kế: [plugins-design](superpowers/specs/2026-12-25-deckstudio-plugins-design.md).

## Giai đoạn 5 — USB và hoàn thiện phía Android

- Agent phát hiện `adb`, tự chạy `adb reverse` cho thiết bị đã ghép nối; điện thoại ưu tiên USB.
- Giảm độ sáng sau N giây không chạm, khoá hướng xoay, rung phản hồi, tuỳ chọn tự mở khi khởi động.
- Hỗ trợ nhiều điện thoại cùng lúc, mỗi máy một profile.
- Kiểm tra hao pin và nhiệt độ khi để chạy cả ngày; thêm cảnh báo pin phồng trong hướng dẫn.

**Xong khi**: cắm USB, tắt Wi-Fi điện thoại, mọi nút vẫn hoạt động; hai điện thoại chạy hai profile
khác nhau cùng lúc.

## Giai đoạn 6 — macOS

- `deckstudio-input` cho macOS (CGEvent qua `enigo`), phím media, âm lượng.
- Phát hiện thiếu quyền Accessibility và hướng dẫn cấp quyền ngay trong UI.
- Kiểm tra lại `launch`/`command`/mDNS/adb trên macOS.

**Xong khi**: toàn bộ kịch bản của giai đoạn 1–5 chạy được trên một máy Mac.

## Giai đoạn 7 — Đóng gói và phát hành

- Bộ cài Windows (NSIS/MSI) và macOS (`.dmg`) qua Tauri; `SHA256SUMS.txt`.
- APK ký bằng khoá release trên GitHub Releases.
- README, hướng dẫn cài đặt, giới hạn đã biết (UIPI, Accessibility, không TLS trong LAN).
- Hướng dẫn dùng khi **không có router**: bật Mobile hotspot của Windows (hoặc hotspot của điện
  thoại) rồi cho điện thoại và máy tính vào chung mạng đó. Không cần code thêm. Ghi chú: agent phải
  nhận địa chỉ IP của interface hotspot (kiểm trong QR ghép nối và trang trạng thái).
- Script phát hành giống CurlStudio.

**Xong khi**: một người khác tải bản phát hành về, cài và ghép nối được mà không cần đọc mã nguồn;
làm theo hướng dẫn hotspot thì dùng được ở nơi không có Wi-Fi.

---

## Giai đoạn 8 — Bluetooth RFCOMM (sau v1)

Đường truyền tuỳ chọn cho lúc không có mạng nào. Wi-Fi vẫn là mặc định.

- Tách lớp đường truyền: logic phiên (bắt tay, mã hoá, `press`/`release`, `state`) chạy trên một
  luồng message trừu tượng; WebSocket và Bluetooth chỉ là hai cách chở message.
- Đóng gói message trên RFCOMM: mỗi message = độ dài 4 byte (big-endian) + nội dung. Bắt tay và
  mã hoá AES-256-GCM giữ nguyên như Wi-Fi.
- Agent: mở RFCOMM server với UUID dịch vụ riêng của DeckStudio. Windows dùng WinRT
  `Windows.Devices.Bluetooth.Rfcomm`, macOS dùng IOBluetooth. UI có công tắc bật/tắt Bluetooth.
- Android: `BluetoothSocket` (có từ API 5, chạy được trên Android 5). Chọn thiết bị trong danh
  sách đã ghép đôi của hệ điều hành; ghép nối DeckStudio vẫn bằng QR.
- Tự nối lại khi Bluetooth rớt; app chọn được Wi-Fi, USB hay Bluetooth, mặc định Wi-Fi rồi tới USB.
- Không làm: điện thoại giả làm bàn phím Bluetooth HID (cần Android 9+, mất các tính năng hai chiều),
  Bluetooth Low Energy (nhiều máy Android 5 không phát được ở vai trò ngoại vi).

**Xong khi**: tắt Wi-Fi ở cả hai máy, mọi nút vẫn hoạt động qua Bluetooth trên Windows; độ trễ đo
được ghi lại để so với Wi-Fi.

---

## Sau v1 (chưa cam kết)

- Hệ thống plugin / nguồn trạng thái do người dùng viết.
- Desktop Linux.
- Icon động trên từng nút (đồng hồ, CPU, ảnh album đang phát); thông số phần cứng dạng slide đã đưa vào giai đoạn 4.
- Nhập/xuất profile để chia sẻ.
