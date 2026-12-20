# DeckStudio — Lộ trình triển khai

Thiết kế chi tiết: [docs/superpowers/specs/2026-12-20-deckstudio-design.md](superpowers/specs/2026-12-20-deckstudio-design.md)

Nguyên tắc: mỗi giai đoạn kết thúc ở trạng thái **dùng được thật** trên một điện thoại Android cũ,
không có giai đoạn nào chỉ toàn khung rỗng. Windows đi trước, macOS ở giai đoạn 6.

---

## Giai đoạn 0 — Khung dự án

> **Đang làm** (cùng giai đoạn 1) trên nhánh `deckstudio-phase-0-1`. Đã xong Task 1/13. Các bước
> còn lại xem [docs/next-steps.md](next-steps.md).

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

- Mô hình cấu hình: profile → page → button; lưu JSON trong thư mục config người dùng.
- UI: lưới nút, kéo-thả, nhãn, màu, icon (nhập ảnh → agent thu nhỏ và lưu theo hash), chọn số hàng/cột.
- Hành động: `hotkey`, `text`, `launch`, `url`, `command`, `media`, `page` (trang và thư mục).
- Lưu là đẩy `layout` mới xuống mọi điện thoại đang kết nối; icon tải qua HTTP và cache theo hash.

**Xong khi**: tạo bố cục 2 trang có thư mục con hoàn toàn từ UI, không sửa file tay, và điện thoại
cập nhật ngay không cần cài lại app.

## Giai đoạn 4 — Hành động nâng cao và trạng thái hai chiều

- `multi`: chuỗi hành động có độ trễ.
- Nút toggle với hai trạng thái (icon/màu theo trạng thái).
- `volume` và mute mic qua Windows Core Audio, có nguồn trạng thái.
- OBS qua obs-websocket v5: đổi scene, bật/tắt ghi/stream; trạng thái OBS hiện trên nút.
- Nhấn giữ (long press) gán được hành động riêng.

**Xong khi**: nút "Ghi hình" trên điện thoại đổi màu đúng khi bắt đầu/dừng ghi, kể cả khi bấm trong
chính OBS chứ không phải từ điện thoại.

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
- Script phát hành giống CurlStudio.

**Xong khi**: một người khác tải bản phát hành về, cài và ghép nối được mà không cần đọc mã nguồn.

---

## Sau v1 (chưa cam kết)

- Hệ thống plugin / nguồn trạng thái do người dùng viết.
- Desktop Linux.
- Icon động (đồng hồ, CPU, ảnh album đang phát).
- Nhập/xuất profile để chia sẻ.
