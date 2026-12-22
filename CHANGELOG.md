# Changelog

Các thay đổi đáng chú ý của DeckStudio. File này do `pnpm release` cập nhật.

## v0.0.3 - 2026-12-22

Thay đổi từ v0.0.2.

- **Terminal mở được ngay**: mẫu "Terminal" (nhóm Dev) mở terminal của hệ thống, tìm theo biến môi trường PATH —
  Windows lần lượt thử `wt.exe`, `pwsh.exe`, `powershell.exe`, rồi `cmd.exe`; macOS dùng Terminal.app; Linux dùng
  terminal có sẵn. Phím tắt terminal của VS Code tách thành mẫu riêng "VS Code terminal".
- **Git dùng được ngay**: mẫu Git pull/push/commit lấy đường dẫn `git` từ PATH (Windows có dò thêm thư mục cài
  Git for Windows) và đặt sẵn thư mục làm việc là thư mục người dùng, nên lưu deck không còn bị chặn; chọn thư mục
  repo của bạn trong ô thư mục trước khi dùng.
- Các mẫu mở ứng dụng (Calculator, Outlook, khoá màn hình) dùng đường dẫn đầy đủ tìm được trên PATH.
- **Cửa sổ app** mở bằng 80 % kích thước màn hình và nằm giữa màn hình.

Lưu ý: nút đã lưu từ bản trước giữ nguyên cấu hình cũ; muốn dùng mẫu mới thì kéo lại mẫu vào ô.

## v0.0.2 - 2026-12-22

Thay đổi từ v0.0.1.

- **Bộ icon mới**: 80 icon dạng ô màu cho nút (văn phòng, media, hệ thống, họp, cửa sổ, dev), thay cho icon nét
  trắng cũ; thêm icon `volume` cho thanh trượt âm lượng.
- **Hành động mới**:
  - **Run command**: chạy chương trình với tham số tách riêng, không qua shell. Mỗi lệnh phải được xác nhận
    trên máy tính một lần (lệnh sửa thì phải xác nhận lại); app desktop hiện mã thoát và 20 dòng output gần nhất.
    Có sẵn mẫu Git pull/push/commit (chọn thư mục repo).
  - **Ngủ / Khởi động lại / Tắt máy**: phải giữ nút 1,5 giây (vòng tiến trình + rung trên điện thoại);
    máy tính tự đo thời gian giữ, nhả sớm thì không chạy.
  - **Nút theo dõi** CPU / RAM / GPU / mạng hiện số liệu sống trên nút; bấm để mở Task Manager / Activity Monitor.
  - **Pomodoro**: đếm ngược trên nút, hết giờ có thông báo trên máy tính.
  - **Độ sáng** tăng/giảm cho màn hình laptop Windows.
- **Mẫu mới**: nhóm System, Meeting (Teams, Zoom, Google Meet, Lark; Zalo là mẫu trống tự ghi phím),
  Window và Dev (phím tắt VS Code), theo phím tắt Windows/macOS.
- **Pin điện thoại** hiện ở góc slide thông số máy tính (đổi màu khi pin thấp, tia sét khi đang sạc).

Lưu ý:

- APK Android vẫn là **bản thử (debug)**: khi lên bản này có thể phải gỡ bản cũ và ghép nối lại.
- Chưa kiểm trên máy thật: tắt/ngủ máy, độ sáng Windows, phím tắt của từng app họp. Nút nguồn chưa hỗ trợ Linux.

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
