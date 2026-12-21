# Changelog

Các thay đổi đáng chú ý của DeckStudio. File này do `pnpm release` cập nhật.

## v0.0.1 - 2026-12-21

Phát hành đầu tiên: biến điện thoại Android cũ thành bàn phím macro kiểu Stream Deck cho máy tính
(Windows là nền tảng chính). Điện thoại chỉ là bề mặt cảm ứng; ứng dụng desktop (Tauri) giữ bố cục
và thực thi hành động.

- **Ghép nối và kết nối**: ghép nối bằng QR một lần, kênh mã hoá đầu-cuối (protocol v2: bắt tay HMAC-SHA256,
  AES-256-GCM, bộ đếm chống phát lại), danh sách và thu hồi thiết bị đã ghép; tự nối lại với backoff,
  tìm lại máy tính qua mDNS khi đổi IP; ứng dụng desktop chạy ở khay hệ thống và tuỳ chọn chạy cùng hệ thống.
- **Slide trên điện thoại** (vuốt ngang): thống kê máy tính (CPU, RAM, GPU, mạng…), slide nút bấm, lịch và
  danh sách việc cần làm, thời tiết (Open-Meteo, không cần API key).
- **Trình chỉnh nút**: nhiều trang và thư mục; mặt nút bằng ảnh, ký hiệu hoặc biểu tượng có sẵn;
  hành động phím tắt, gõ văn bản, mở ứng dụng, mở URL, phát/dừng media, phát âm thanh và chuyển trang;
  bộ mẫu Office và Stream.
- **OBS**: điều khiển OBS qua obs-websocket v5 (chuyển cảnh, ghi hình, phát trực tiếp…) và nút hai trạng thái
  phản ánh trạng thái thật.
- **Âm thanh hệ thống**: thanh trượt âm lượng, nút tắt/bật loa và tắt/bật micro.
- **Thông báo**: nhắc hạn việc cần làm (theo giờ hạn hoặc theo ngày) và cảnh báo pin điện thoại yếu,
  hiện trên cả điện thoại và máy tính.

Lưu ý:

- Windows là nền tảng chính; macOS và Linux có bản dựng nhưng chưa phải mục tiêu kiểm thử.
- Các bản dựng **chưa ký số**: macOS Gatekeeper và Windows SmartScreen sẽ cảnh báo, APK cần cho phép cài
  từ nguồn không rõ. Xem `docs/release.md`.
- Các đường dẫn Windows và OBS chưa được kiểm trên phần cứng thật (mới kiểm bằng test và emulator).
- APK Android của bản này là **bản thử (debug)**: cài được, nhưng khi lên bản sau có thể phải gỡ ứng dụng
  và ghép nối lại; dữ liệu ứng dụng đọc được qua adb. Bản ký chính thức sẽ có ở phiên bản sau.
