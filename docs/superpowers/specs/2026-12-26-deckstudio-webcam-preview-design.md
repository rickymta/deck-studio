# Cửa sổ xem trước camera

Ngày 2026-12-26. Đã duyệt trong trò chuyện.

## Để làm gì

Người dùng thấy hình của mình trên máy tính trước và trong khi gọi video, dù camera được bật từ điện thoại hay từ
app trên máy tính.

## Hành vi

- Cửa sổ tự mở khi một điện thoại bắt đầu gửi camera, kể cả khi cửa sổ chính đang ẩn dưới khay. Không cướp focus.
- Nhỏ, luôn nổi trên cùng, kéo và đổi cỡ được, nhớ chỗ và cỡ cũ. Lần đầu nằm ở góc dưới phải màn hình chính.
- Hình giống hình các chương trình nhận: đã xoay, đã lật. Có tên điện thoại. Chưa có hình thì hiện "Waiting for the
  picture" (giao diện app là tiếng Anh).
- Đóng cửa sổ không tắt camera, và không tự hiện lại cho tới lần bật camera sau.
- Camera dừng thì cửa sổ tự đóng. Chờ 5 giây, vì điện thoại rớt mạng rồi nối lại không phải là dừng.
- Trang Webcam có nút **Show preview** và công tắc **Open the preview when the camera starts** (mặc định bật).
- Xem trước không tính là "có chương trình đang dùng camera" (`inUse`).

Không làm: xem trước trên màn hình điện thoại, nút điều khiển trong cửa sổ, macOS/Linux (plugin chỉ có Windows 11).

## Cách làm

1. **Đã chọn:** cửa sổ hỏi plugin từng ảnh JPEG nhỏ (rộng 640, tối đa 15 hình/giây) qua `plugin_call`. Không có ảnh nào dồn
   lại vì mỗi lần chỉ hỏi một ảnh. Chạy cả khi camera ảo lỗi; vì vậy có hình ở đây chưa chứng minh Zoom hay Zalo cũng thấy.
2. Mở camera ảo bằng `getUserMedia`: đúng thứ chương trình khác thấy, nhưng làm sai `inUse` và hỏng theo camera ảo.
3. Plugin tự vẽ cửa sổ Win32: nhanh nhất, nhưng thêm một giao diện riêng phải nuôi.

Plugin chỉ giải mã khi có người xem. Mỗi lần hỏi giữ việc giải mã thêm 3 giây.
