# DeckStudio — Plugin và webcam

Ngày: 2026-12-25. Hướng (cách 2) đã được chủ dự án duyệt trong trò chuyện. Giao thức chi tiết:
[protocol/PLUGINS.md](../../../protocol/PLUGINS.md); mã dùng chung: `crates/deckstudio-plugin`.

## Mục đích

Người dùng chọn được tính năng mình cần: tải thêm, gỡ bớt, bật/tắt. Webcam (điện thoại cũ làm camera cho
máy tính) là plugin tải về đầu tiên và chứng minh cách làm này chạy được.

**Mục tiêu:** gỡ là gỡ thật; plugin hỏng không kéo sập app; nâng cấp từ v0.0.5 không mất gì; app điện thoại
v0.0.5 vẫn dùng được với máy tính bản mới.

**Không làm:** plugin của bên thứ ba, chợ plugin, plugin tự cập nhật riêng khỏi app, nạp mã tải về trên điện
thoại, webcam cho Windows 10/macOS/Linux, micro cho macOS/Linux.

**Chiều truyền (chủ dự án nhấn mạnh):** điện thoại làm micro và webcam **cho** máy tính. Không đưa micro hay camera của máy
tính sang điện thoại.

**Không được xảy ra:** chạy file không khớp SHA-256; mất trang, nút hay cài đặt của người dùng khi tắt/gỡ
plugin; xin quyền camera khi người dùng chưa đụng tới webcam.

## Các cách đã xét

1. **Chỉ bật/tắt** trong một file chạy: nhanh, nhưng không tải thêm hay gỡ ra được.
2. **Mỗi plugin một tiến trình** (đã chọn): tải/gỡ thật, cô lập lỗi; phải có kênh nối và đóng gói riêng.
3. **Nạp thư viện động**: nhẹ hơn, nhưng Rust không có ABI ổn định và plugin lỗi là sập cả app.

Kênh nối là stdin/stdout: chỉ hai tiến trình thấy, không cần cổng mạng hay khoá, giống nhau trên ba hệ điều hành.

## Người dùng thấy gì

- Mục **Plugins** trong cửa sổ máy tính: mỗi plugin một dòng với mô tả, trạng thái, công tắc, nút
  Install / Remove. Đang tải thì có trạng thái; lỗi thì có câu nói rõ lý do.
- Tắt hoặc gỡ plugin: mục của nó biến khỏi thanh bên; widget của nó không gửi xuống điện thoại và không có
  trong danh mục; nút bấm của nó không gửi xuống. Trên máy tính, chúng vẫn nằm trong trang và được làm mờ kèm
  tên plugin cần bật. `panel.json` và `deck.json` không bị sửa.
- Điện thoại: vẫn một app. Phần thuộc plugin không chạy thì ẩn (bong bóng loa, nút webcam).

## Lõi và plugin

Lõi: kết nối, ghép nối, trang, nút (phím tắt, văn bản, mở app/web, lệnh, âm thanh, âm lượng, nguồn), đồng hồ,
giờ thế giới, lịch, ghi chú, đếm ngược, pin.

| id | Gồm | Đợt này |
|---|---|---|
| `webcam` | Camera ảo + camera điện thoại | Tải về |
| `microphone` | Micro điện thoại dùng trên máy tính | Tải về |
| `phone-audio` | Loa điện thoại, gửi tab, nghe trên trình duyệt | Bật/tắt, tách sau |
| `obs` | Nút OBS | Bật/tắt, tách sau |
| `hardware` | Thông số máy, tiến trình, nút monitor | Bật/tắt, tách sau |
| `media` | Now playing | Bật/tắt, tách sau |
| `weather` | Thời tiết | Bật/tắt, tách sau |
| `planner` | Việc cần làm, nhắc hẹn | Bật/tắt, tách sau |

Tắt một plugin có sẵn phải dừng thật việc nền của nó (OBS ngắt, không lấy mẫu cảm biến...). Mặc định: plugin có
sẵn bật, webcam và micro chưa cài. Lưu ở `plugins.json`; file hỏng thì coi như mặc định, báo lỗi, không ghi đè.

## Tải và kiểm tra

App mang sẵn danh sách SHA-256 của các plugin cùng bản phát hành (tạo lúc build bản phát hành), nên không cần
khoá ký riêng. Tải từ GitHub Releases của đúng phiên bản app, kiểm tra SHA-256 **trước khi** giải nén, chặn
đường dẫn thoát ra ngoài khi giải nén, giải nén vào thư mục tạm rồi mới đổi tên. Bản build thử không có danh
sách: khi đó chỉ cài được từ thư mục trong biến `DECKSTUDIO_PLUGINS_DIR`. Khi app lên phiên bản mới, plugin tải về đang
cài được tải lại cho khớp; chưa tải được thì plugin tạm dừng, có nút thử lại.

## Webcam

Điện thoại: Camera2 → MediaCodec H.264 (camera ghi thẳng vào bộ mã hoá, máy yếu vẫn chạy) → `/plugin/webcam`.
Máy tính: plugin giải mã H.264, xoay/lật, đưa NV12 vào camera ảo của Windows 11 (`MFCreateVirtualCamera`).

- Camera ảo cần một thư viện COM đăng ký ở HKLM và do dịch vụ Frame Server (tài khoản Local Service) nạp, nên
  `--install` chép DLL vào Program Files và xin quyền quản trị một lần. `--uninstall` dọn sạch.
- Mặc định 1280×720, 30 hình/giây, 4 Mbps, camera sau. Không có điện thoại nào gửi thì camera hiện hình chờ.
- Đóng DeckStudio hay tắt plugin thì camera ảo biến mất khỏi danh sách.
- Điện thoại luôn hiện rõ là camera đang gửi, có nút dừng; màn hình tắt hay chuyển app khác thì dừng
  gửi nếu hệ điều hành không cho tiếp tục.
- Tên camera trong Zoom/Teams: "DeckStudio Webcam".

## Micro

Điện thoại ghi âm (48 kHz, mono) và gửi qua `/plugin/microphone`. Plugin phát tiếng vào **VB-CABLE**, chương trình khác chọn
"CABLE Output" làm micro.

- VB-CABLE là phần mềm của bên khác, không đóng gói kèm. Chưa có thì trang Microphone nói rõ và mở trang tải chính thức;
  người dùng tự cài. Không bao giờ tự phát ra loa thường, vì sẽ hú.
- Trang Microphone: chọn điện thoại, bật/dừng, tắt tiếng, âm lượng, lọc ồn, vạch mức tiếng.
- Điện thoại luôn hiện rõ là micro đang gửi, có nút dừng; quyền micro chỉ hỏi khi dùng lần đầu. Chạy cùng lúc với webcam được.
- Loa điện thoại và micro cùng một điện thoại: tiếng máy tính có thể lọt vào micro. Dùng khử vọng của điện thoại nếu có.

## Chia việc

Đợt 1, song song, mỗi phần một nhánh và thư mục riêng:

1. **Khung plugin** (`crates/deckstudio-core`, `src-tauri`, `src`, workflow phát hành).
2. **Webcam trên máy tính** (`plugins/webcam`, `plugins/webcam-source`, trang Webcam trong `src`).
3. **Webcam rồi micro trên điện thoại** (`android/`).
4. **Micro trên máy tính** (`plugins/microphone`, trang Microphone trong `src`).

Ghép bốn nhánh rồi thử trên máy và điện thoại thật. Đợt 2, sau khi ghép: tách `phone-audio`, `obs`,
`hardware` + `media`, `weather` + `planner` thành plugin tải về, mỗi phần lại làm song song được.

## Xong khi

- Cài Webcam từ mục Plugins, chọn điện thoại, và thấy hình trong ứng dụng Camera của Windows.
- Gỡ Webcam: không còn tiến trình, file, khoá registry hay camera ảo nào của nó.
- Nói vào điện thoại và nghe được trong một chương trình ghi âm trên máy tính.
- Giết tiến trình plugin: app vẫn chạy, plugin tự chạy lại.
- Tắt từng plugin có sẵn rồi bật lại: trang và nút trở về y như cũ.

## Đã quyết khi làm khung plugin

- Một plugin chết được chạy lại sau 1, 5 rồi 30 giây, tính chung cho cả lần bật (không đếm lại từ đầu khi nó đã
  chạy ổn); lần chết thứ tư thì dừng hẳn, có nút Try again.
- "Đã cài" nghĩa là có thư mục `plugins/<id>/` với `plugin.json` đọc được; `plugins.json` chỉ ghi những plugin bị tắt.
- App bị giết thì plugin tự thoát vì stdin đóng, không dùng job object. Trường hợp không xử lý: plugin đang treo
  đúng lúc app bị giết thì tiến trình của nó ở lại.
- Plugin đang tắt mà app lên phiên bản mới thì chỉ tải lại khi bật, để không hỏi quyền quản trị lúc khởi động.
- Trang mà mọi widget đều thuộc plugin đang tắt thì không gửi xuống điện thoại, trừ khi đó là trang duy nhất.
- Nút phím media (Play/Pause...) thuộc lõi; chỉ widget Now playing theo plugin `media`.
- Cảnh báo pin điện thoại thuộc lõi nên chuyển từ mục Planner sang mục Devices. Tắt `planner` mà còn `weather` thì mục
  Planner thành mục Weather, chỉ còn chọn thành phố.
- Zip của plugin chỉ được có file ở cấp cao nhất, tên gồm chữ, số, `.`, `_`, `-`.
