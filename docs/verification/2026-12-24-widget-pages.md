# Kết quả kiểm thử trang widget đợt 1 (2026-12-24)

Nhánh `feature/quandh/widget_pages` (các task code đã xong; HEAD trước tài liệu này `acef2ad`).
Phần dưới do Claude chạy trên máy dev; các mục ở "Việc còn lại cho người dùng" cần thiết bị hoặc app thật nên **chưa kiểm**.

## 1. Môi trường

| Mục | Giá trị |
|---|---|
| Máy dev | Windows 11 |
| Rust / Node / JDK | rustc 1.96.1, Node 24, JDK 21 |
| Điện thoại / emulator | **Không có**: máy không có system image Android và không có thiết bị |
| Giao diện máy tính | Trình duyệt Chromium ở chế độ demo (`pnpm dev`, `http://localhost:1460`), **không phải** cửa sổ Tauri |

## 2. Build / test tự động — PASS

| Lệnh | Kết quả |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings -A clippy::nonminimal_bool -A clippy::needless_range_loop` | PASS. Không có hai cờ `-A` thì clippy 1.96.1 báo lỗi ở ba dòng có từ trước đợt này (`dispatcher.rs`, `server.rs`, `examples/crop_icon_tiles.rs`) |
| `cargo test --workspace` | PASS (558 test, 0 lỗi) |
| `pnpm lint` / `pnpm test` / `pnpm build` | PASS (vitest 190/190) |
| `./gradlew test lint assembleDebug` (trong `android/`) | PASS (`BUILD SUCCESSFUL`; 318 unit test, 0 lỗi; lint 0 lỗi, 6 cảnh báo, không cái nào ở file mới) |

Test thỉnh thoảng lỗi khi máy đang tải nặng: `live_state::state_bursts_are_coalesced` (`crates/deckstudio-core/tests/server.rs`);
chạy riêng thì qua.

## 3. Kiểm tay

Giao diện máy tính chạy ở chế độ demo, cỡ 1280×800 và 1440×900.

| # | Kiểm tra | Kết quả |
|---|---|---|
| 1 | Năm mục (Pages, Buttons, Planner, Devices, General) hiện đủ với dữ liệu giả, console không có lỗi | PASS |
| 2 | Năm trang mẫu vẽ mạch lạc | PASS |
| 3 | Trình chỉnh trang: chọn widget thấy tuỳ chọn; dời đè lên widget khác bị từ chối; thêm vào trang đầy báo "No room on this page"; xoá widget; dời widget sang chỗ trống | PASS |
| 4 | Hộp thoại New page có ảnh thu nhỏ mẫu sống; tạo trang từ mẫu System | PASS |
| 5 | Revert trả về trạng thái đã lưu; Save/Revert và chấm ở thanh bên theo đúng thay đổi chưa lưu | PASS |
| 6 | Đọc phiên media thật của Windows bằng `SystemMedia::poll()`: tên bài, nghệ sĩ, album, vị trí, bìa đúng; không có gì đang phát thì `None` | PASS |
| 7 | Năm trang mẫu và 14 widget trên điện thoại (bố cục, cỡ chữ ở widget nhỏ) | NOT RUN — không có điện thoại/emulator |
| 8 | Đặt ngón cái nghỉ ở mép trang, bấm một nút, rồi vuốt từ lề (ngón nghỉ không được chặn nút) | NOT RUN — như trên |
| 9 | Giữ nút `hold` rồi thử vuốt (không được chuyển trang); lần bấm biến thành vuốt thì bị huỷ | NOT RUN — như trên |
| 10 | Widget To-do: đánh dấu việc, cuộn, vuốt trang; dòng ghi chú trên hàng hai dòng | NOT RUN — như trên |
| 11 | Ngày và tên thứ theo ngôn ngữ máy; icon trăng khuyết ban đêm ở widget thời tiết không có khung thẻ | NOT RUN — như trên |
| 12 | Widget media: tải bìa; bấm lùi/phát/tới (chạm gần thanh tiến độ không bấm nhầm); vị trí khi kết nối giữa bài | NOT RUN — như trên |
| 13 | Sửa trang trên máy tính, Save, điện thoại cập nhật; xoá trang điện thoại đang xem thì về trang đầu | NOT RUN — như trên |
| 14 | Nâng cấp từ v0.0.3 có `dashboard.json`: `panel.json` tạo theo thứ tự slide đang lưu, Home ở đầu | NOT RUN trên bản cài thật |
| 15 | App điện thoại cũ (v0.0.3) với agent mới vẫn hiện 3 slide | NOT RUN — không có điện thoại/emulator |
| 16 | Cửa sổ Tauri thật (WebView2): kéo đổi thứ tự trang, mũi tên ở ô số trong bảng widget, dòng phiên bản và thư mục cấu hình ở General, Save với agent thật (kể cả thông báo lỗi khi panel không hợp lệ), xem trước sống khi không có điện thoại | NOT RUN — chỉ chạy bản demo trên trình duyệt |
| 17 | `pnpm tauri dev` với trình phát nhạc thật: phiên media Windows → agent → điện thoại/xem trước | NOT RUN đầu-cuối; mới kiểm từng đoạn |
| 18 | macOS và Linux (kể cả WebKit trên macOS) | NOT RUN — chưa biên dịch hay chạy gì ở đó |

## 4. Việc còn lại cho người dùng

1. **Điện thoại thật**: các ca 7–13 và 15.
2. **App desktop thật trên Windows**: các ca 14, 16, 17.
3. **macOS / Linux**: build và chạy (ca 18). Thông tin bài hát chỉ có trên Windows theo thiết kế; phím media chưa hỗ trợ
   trên macOS.

## 5. Nhận xét

- Top processes trên Windows: danh sách đầu tiên sau khi đăng ký hiện 0 % cho mọi tiến trình, và số CPU của `sysinfo` ở
  lần đọc thứ hai chỉ là xấp xỉ.
- So với slide Lịch & việc cũ: bỏ mũi tên chuyển tháng và màu cuối tuần. Giữ lại: dòng báo thời tiết cũ (quá 3 giờ),
  ngày theo ngôn ngữ máy trên điện thoại, dòng ghi chú của việc (ở danh sách hẹp hơn 6 cột và cao từ 4 hàng).
