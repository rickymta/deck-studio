# Driver micro ảo của DeckStudio

Ngày 2026-12-28. Đã duyệt. Hướng "driver kernel riêng" và "chỉ Windows" do người dùng chọn. Không có công ty đứng tên để ký, nên
chỉ làm tới hết phần kiểm thử trong máy ảo (bước 1–5); bước 6 chờ.

## Để làm gì

Khi gọi bằng Telegram, Meet, Zoom, Lark hay Zalo, người dùng chọn thẳng **DeckStudio Microphone**, như đã chọn được
**DeckStudio Webcam**. Không phải cài cáp ảo của hãng khác, và SoundStudio vẫn chạy cùng lúc.

**Đạt khi:** micro hiện trong app gọi với tên bắt đầu bằng **DeckStudio Microphone** (Windows thêm tên thiết bị trong ngoặc), chỉ có tiếng điện thoại (không lẫn nhạc), và chạy được trên máy Windows 11
bật Secure Boot, không ở chế độ thử.

**Không làm:** macOS, Linux, Windows 10, ARM64; loa ảo; camera (đã có); thay cáp của SoundStudio.

## Hành vi

- Cài plugin Microphone thì Windows hỏi quyền quản trị một lần, rồi có thêm micro **DeckStudio Microphone**. Gỡ plugin thì
  micro mất.
- Micro luôn có mặt khi plugin đã cài, kể cả lúc không có điện thoại; khi đó nó im lặng. App gọi vì vậy không quên lựa chọn.
- **Send the sound to** có thêm **DeckStudio Microphone**, và lựa chọn tự động ưu tiên nó hơn cáp ảo. Ai đã tự chọn một
  đầu ra thì giữ nguyên.
- SoundStudio lấy điện thoại thì micro này vẫn nhận tiếng.
- Driver không cài được hoặc không chạy: plugin dùng cáp ảo như hiện nay và nói rõ lý do.
- Người dùng được chọn micro này làm mặc định của Windows. Nhưng nếu Windows tự chuyển sang nó lúc cài thì trình cài trả lại
  micro cũ, bằng `IPolicyConfig` (không có tài liệu chính thức, SoundStudio đang dùng cho loa). Không dùng thuộc tính "không bao
  giờ làm mặc định" của INF, vì nó cấm luôn việc chọn bằng tay.

## Cách làm

### Các hướng đã xét

1. **Đã chọn: driver kernel riêng.** Đúng nghĩa thiết bị của mình, không phụ thuộc ai. Đổi lại phải có chữ ký của
   Microsoft, và lỗi của driver làm sập máy.
2. Micro USB ảo trên usbip-win2: không phải tự ký, nhưng phụ thuộc driver từng gây màn hình xanh với âm thanh USB.
3. Cáp ảo thứ hai rồi đổi tên: đã làm ở nhánh `feature/microphone-own-cable`, giữ làm dự phòng.

### Driver (`drivers/microphone/`, C++, WDK)

- Viết gọn trong một tệp theo cấu trúc `audio/simpleaudiosample` của Microsoft (giấy phép MS-PL: giữ thông báo bản quyền và
  giấy phép trong thư mục đó), không dùng WDF. Không có loa, bộ phát tiếng thử và phần ghi ra tệp. Rust chưa có đủ phần cho PortCls nên dùng C++.
- Một thiết bị `ROOT\DeckStudioMicrophone`, một đầu thu WaveRT, một định dạng: 48 kHz, 16 bit, 1 kênh. Windows tự đổi cho
  từng app và tự cho nhiều app cùng thu.
- Tên lấy từ INF, không đổi tên sau khi cài: đăng ký tên của chân cắm trong `MediaCategories`, loại chân là micro thường chứ
  không phải dàn micro như trong mẫu.
- Bỏ nút âm lượng và tắt tiếng của mẫu, vì mẫu không áp chúng vào tiếng thu; Windows sẽ tự làm bằng phần mềm. Kiểm tra lại
  trong máy ảo.
- **Đường tiếng vào:** hai thuộc tính KS riêng trên bộ lọc, gọi qua `IOCTL_KS_PROPERTY`, nên không cần mở thêm thiết bị điều
  khiển và không phải chen vào hàm xử lý của PortCls.
  - `WRITE`: tối đa 100 ms mẫu PCM, chép vào bộ đệm vòng 200 ms trong bộ nhớ không phân trang. Đầy thì bỏ phần cũ nhất.
  - `STATUS`: phiên bản giao tiếp, có app nào đang thu không, tổng số mẫu đã lấy, số mẫu đang chờ.
- Mỗi lần Windows hỏi vị trí thu, driver chép từ bộ đệm vòng sang bộ đệm của Windows; thiếu thì điền im lặng. Không cần bộ hẹn
  giờ. Bộ đệm được xoá khi một lượt thu
  bắt đầu để không phát tiếng cũ.
- Mọi độ dài và định dạng từ ngoài vào đều được kiểm tra trong driver. Driver không đọc tệp, không mở mạng, không giữ con
  trỏ của chương trình người dùng.
- Chương trình khác của cùng máy cũng ghi được vào micro, giống như cáp ảo hiện nay. Chấp nhận.

### Plugin

- Một đầu ra mới cạnh các loa, cùng giao diện `Outputs`/`Stream`. Nhịp do driver quyết định: cứ khoảng 10 ms plugin hỏi
  `STATUS`, rồi dùng `Feed` có sẵn lấy vừa đủ mẫu để hàng chờ trong driver trở lại mức cố định (khoảng 20–30 ms, chỉnh khi đo).
  Không ghi theo số mẫu đã tiêu thụ: mỗi lần hỏi trễ sẽ cộng dồn độ trễ. `Feed` vì vậy vẫn chạy theo đồng hồ của driver và phần
  bù lệch đồng hồ dùng lại được. Mỗi lượt thu dùng một `Feed` mới. Không ai thu thì không ghi.
- `Output::own()` đúng với đầu ra này, nên phần tách tiếng khi có SoundStudio dùng lại nguyên vẹn.
- `--install` / `--uninstall` theo cách plugin Webcam đang làm: xin quyền quản trị, thêm gói driver, tạo thiết bị; cài đè bản
  cũ được (driver không đổi thì không cài lại, vì Windows sẽ cấp mã micro mới và app gọi quên lựa chọn); đòi khởi động lại thì ghi
  vào nhật ký. Gỡ không được thì báo lỗi và giữ plugin để thử lại. `plugin.json` đổi sang `"setup": true`.
- Driver không cài được, hoặc người dùng từ chối quyền quản trị, thì `--install` vẫn trả về thành công: nếu không, DeckStudio gỡ
  luôn cả plugin. Khi chạy, plugin thấy thiếu driver thì dùng cáp ảo và nêu lý do.
- Plugin từ chối driver khác phiên bản giao tiếp và dùng cáp ảo.

## Chữ ký

| Giai đoạn | Chữ ký | Chạy ở đâu |
|---|---|---|
| Phát triển | chứng chỉ thử tự tạo | chỉ trong máy ảo ở chế độ thử |
| Phát hành | Microsoft ký qua Partner Center | mọi máy Windows 11 |

- Để Microsoft ký, **người dùng** phải có chứng chỉ EV và tài khoản Hardware Developer Program. Trang đăng ký đòi tài khoản
  quản trị Microsoft Entra, thông tin công ty hoặc số D-U-N-S, và người có quyền ký thay công ty; không nêu cách cho cá nhân.
- Có hai loại chữ ký: attestation (không cần chạy bộ kiểm thử HLK) và WHCP (phải đạt HLK). Microsoft ghi attestation là "chỉ để
  thử nghiệm", và trang chính sách driver năm 2026 chỉ nhắc WHCP. Vì vậy coi như cần WHCP, và **trước khi mua chứng chỉ** phải hỏi Microsoft xem attestation có đủ cho máy người dùng không.
- Chưa có chữ ký thì driver không vào bản phát hành, và không cài lên máy chính. Không tắt Secure Boot hay chính sách driver
  của máy chính: Riot Vanguard có thể từ chối chạy.

## Kiểm thử

- Bộ đệm vòng và phép tính vị trí nằm trong tệp không phụ thuộc kernel, có kiểm thử chạy như chương trình thường.
- Plugin: kiểm thử với driver giả, gồm mất driver giữa chừng, sai phiên bản, và SoundStudio cùng lúc.
- Trong một máy ảo Windows 11 **mới** trên VMware đã có sẵn (không đụng các máy ảo hiện có), có snapshot trước khi cài:
  - tiếng mẫu ra đúng, không mất mẫu, đo độ trễ; nhiều app thu cùng lúc; thu liền 1 giờ;
  - Driver Verifier bật, cài/gỡ và mở/đóng 200 lần, ngủ rồi dậy, tắt plugin giữa lúc thu, gửi dữ liệu rác vào hai thuộc tính;
  - không màn hình xanh, không rò bộ nhớ. Một lần sập là chưa đạt.
- Phân tích tĩnh của WDK (Code Analysis, InfVerif) không còn lỗi.
- Sau khi có chữ ký: thử trên máy chính với Telegram và Meet, và xem Vanguard có chạy bình thường không.
- CI Windows build driver và chạy kiểm thử thường, không cài driver. CI macOS và Linux không đổi.

## Thứ tự

1. Dựng máy ảo và WDK; build mẫu của Microsoft, cài được trong máy ảo.
2. Rút gọn thành một micro đúng tên, phát tiếng thử do driver sinh ra.
3. Đường tiếng vào, kèm chương trình thử nhỏ.
4. Nối plugin và trình cài; gọi thử thật trong máy ảo.
5. Chạy hết phần kiểm thử ở trên.
6. Ký, thử trên máy chính, phát hành. Bước này chờ chứng chỉ.

Bước 1 cần: thành phần Windows Driver Kit cho Visual Studio 2026, và một ISO Windows 11. Cả hai tải từ Microsoft và phải được
người dùng đồng ý trước. Ổ C chỉ còn khoảng 33 GB nên máy ảo đặt ở ổ D.
