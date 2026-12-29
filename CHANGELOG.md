# Changelog

Các thay đổi đáng chú ý của DeckStudio. File này do `pnpm release` cập nhật.

## v0.0.10 - 2026-12-30

Thay đổi từ v0.0.9.

- Bộ cài Windows kèm sẵn **VB-CABLE** nguyên gốc của VB-Audio (www.vb-cable.com, donationware), không phải tải thêm để dùng điện
  thoại làm micro. Máy chưa có thì bộ cài hỏi; trả lời No thì không cài và không hỏi lại. Cài im lặng không bao giờ cài driver.
- **Phones** có nút **Install VB-CABLE** khi máy chưa có cáp ảo. Cài xong cần khởi động lại máy.
- Gỡ DeckStudio thì VB-CABLE vẫn ở lại, vì chương trình khác có thể đang dùng.
- Micro điện thoại nhận ra VB-CABLE dù SoundStudio hay bạn đã đổi tên nó, và chỉ đúng tên micro cần chọn trong chương trình khác.
- Máy có thêm một cáp ảo thứ hai, như VB-CABLE A+B, thì điện thoại vẫn làm micro cho cuộc gọi trong khi SoundStudio đang dùng nó để
  xuyên âm. Phải tự chọn cáp đó trong phần cài đặt Microphone, và cần SoundStudio từ v0.0.4. Đầu thu của cáp đó mang tên
  **DeckStudio Microphone**.
- Mã nguồn có thêm driver micro riêng cho Windows (`drivers/microphone`). Driver chưa có chữ ký của Microsoft nên chỉ chạy trong máy
  thử, và **không** nằm trong bản phát hành.

Lưu ý:

- Triển khai VB-CABLE trong công ty hay tổ chức thì phải mua giấy phép của VB-Audio: <https://vb-audio.com/Services/licensing.htm>.
- App điện thoại không có gì mới ngoài số phiên bản. APK chưa có khoá ký cố định, nên Android có thể bắt gỡ app cũ trước khi cài;
  khi đó cần ghép nối lại.
- File cài và plugin chưa được ký số, Windows và macOS có thể cảnh báo khi mở.

## v0.0.9 - 2026-12-27

Thay đổi từ v0.0.8.

- **App điện thoại có nút Disconnect** ở cuối bong bóng: loa, webcam và micro dừng, kết nối tới máy tính đóng lại. Ghép nối vẫn
  giữ; bấm **Connect** để vào lại.

Lưu ý:

- App máy tính không có gì mới ngoài số phiên bản.
- APK chưa có khoá ký cố định, nên Android có thể bắt gỡ app cũ trước khi cài; khi đó cần ghép nối lại.

## v0.0.8 - 2026-12-26

Thay đổi từ v0.0.7.

**App máy tính có giao diện mới**, 4 mục thay cho 8:

- **Phone screen** gộp Pages và Buttons cũ. Bấm thẳng vào nút hoặc widget trên hình điện thoại để sửa; phần cài đặt mở ngay
  bên cạnh. Nhấp đúp một nút thư mục để vào trong.
- Trang, widget và nút dùng chung một lần **Save** (Ctrl+S), cùng **Undo** và **Redo** (Ctrl+Z, Ctrl+Y). Điện thoại chỉ đổi khi
  bạn bấm Save.
- **Button sets** liệt kê mọi bộ nút và thư mục, kèm trang đang dùng. Bộ nút đang được dùng thì không xoá được.
- **Phones**: mỗi điện thoại một thẻ, có công tắc loa, webcam và micro. Cài plugin Webcam và Microphone ngay tại đây.
- **To-dos**: danh sách việc và nhắc hẹn.
- **Settings**: bật, tắt, cài tính năng; OBS; thành phố thời tiết; cảnh báo pin.
- Cửa sổ thu nhỏ được tới 900 × 600.

Sửa lỗi:

- Micro điện thoại không còn tiếng "tách" khi mạng chập chờn làm tiếng tới trễ rồi có lại ngay.
- Khởi động plugin vừa cài không còn thỉnh thoảng hỏng trên Linux.

Lưu ý:

- Trang, nút và cài đặt cũ giữ nguyên, không phải làm lại gì.
- App điện thoại lần này không có tính năng mới. APK chưa có khoá ký cố định, nên Android có thể bắt gỡ app cũ trước khi cài;
  khi đó cần ghép nối lại.
- Plugin Webcam và Microphone tự cập nhật khi mở app bản mới.
- File cài và plugin chưa được ký số, Windows và macOS có thể cảnh báo khi mở.

## v0.0.7 - 2026-12-26

Thay đổi từ v0.0.6.

- **Cửa sổ xem trước webcam**: khi camera của điện thoại bật, từ điện thoại hay từ máy tính, một cửa sổ nhỏ tự mở và luôn nổi
  trên cùng để bạn thấy hình đang gửi. Đóng cửa sổ thì camera vẫn chạy; tắt tự mở trong mục Webcam.
- **Micro điện thoại vào thẳng SoundStudio**: với SoundStudio 0.0.3 trở lên, chọn điện thoại ở mục Xuyên âm để nghe thẳng
  trong tai nghe. Khi đang chọn ở đó, các chương trình khác không nghe được điện thoại.
- **App máy tính dễ dùng hơn**: hỏi lại trước khi Clear xoá hết widget của một trang; danh sách điện thoại đã ghép lên đầu mục
  Devices; OBS xuống cuối mục Buttons; nhiều chữ khó hiểu được thay (Glyph thành Text, Revoke thành Unpair...).
- Sửa lỗi cửa sổ có thể không bấm được khi chọn "Add device…" ở khay hệ thống lúc một hộp hỏi đang mở.
- README và hướng dẫn được viết lại, có ảnh mới.

Lưu ý:

- Cập nhật cả app máy tính và app điện thoại. App điện thoại lần này không có tính năng mới so với 0.0.6. APK chưa có khoá ký
  cố định, nên Android có thể bắt gỡ app cũ trước khi cài; khi đó cần ghép nối lại.
- Plugin Webcam và Microphone tự cập nhật khi mở app bản mới.
- File cài và plugin chưa được ký số, Windows và macOS có thể cảnh báo khi mở.

## v0.0.6 - 2026-12-25

Thay đổi từ v0.0.5.

- **Điện thoại làm loa không dây** (máy tính Windows): phát tiếng máy tính ra một hoặc nhiều điện thoại cùng lúc, hoặc chỉ
  tiếng của một tab Chrome/Edge. Thiết bị không cài app nghe được qua link trên trình duyệt (tắt sẵn; tiếng qua link không
  được mã hoá).
- **Điện thoại làm webcam** (plugin, Windows 11): các chương trình thấy camera tên "DeckStudio Webcam"; đổi camera
  trước/sau, chọn chất lượng hình.
- **Điện thoại làm micro** (plugin, Windows, cần cài VB-CABLE): chọn micro "CABLE Output" trong chương trình họp hoặc ghi
  âm.
- **Plugin**: mục Plugins bật tắt từng phần của app (tiếng, OBS, phần cứng, bài đang phát, thời tiết, lịch việc) và tải thêm
  Webcam, Microphone. Plugin tải từ GitHub Releases và được kiểm mã SHA-256.
- **Bong bóng trên điện thoại**: loa, camera, micro và âm lượng của chính điện thoại gom vào một bong bóng nổi trên mọi
  slide, kéo được tới bốn cạnh và tự mờ. Khi camera hoặc micro đang bật, nó có viền đỏ và không mờ.
- **Pin điện thoại** hiện lớn cạnh giờ trong widget Clock.
- Sửa lỗi bàn phím tiếng Việt đổi chữ trong ô nhập link và địa chỉ.

Lưu ý:

- Cập nhật cả app máy tính và app điện thoại. APK chưa có khoá ký cố định, nên Android có thể bắt gỡ app cũ trước khi cài;
  khi đó cần ghép nối lại.
- Dùng loa và micro trên cùng một điện thoại thì micro thu lại tiếng loa: tắt loa hoặc đeo tai nghe khi họp.
- File cài và plugin chưa được ký số, Windows và macOS có thể cảnh báo khi mở.

## v0.0.5 - 2026-12-24

Thay đổi từ v0.0.4.

- **Hai slide nút mới**: Office & Call (phím tắt văn phòng, micro, nút gọi Microsoft Teams, âm lượng) và Dev (terminal,
  phím tắt VS Code, xếp cửa sổ, âm lượng). Bộ slide mặc định cho máy cài mới: Home, System, Planner, Office & Call, Dev.
- **Mỗi slide một bộ nút**: widget lưới nút chọn được trang nút để hiện. Cần cập nhật app điện thoại lên v0.0.5; bản cũ
  hiện trang nút chính ở mọi slide.
- **Sửa nút ngay từ slide**: trong mục Pages, bấm đúp một nút hoặc bấm Edit buttons để mở đúng nút đó.
- **Tải app điện thoại từ máy tính**: mục Devices hiện link và mã QR theo đúng IP và cổng đang dùng; bộ cài máy tính kèm
  sẵn APK.
- **Thời tiết**: chọn thành phố ngay trong tuỳ chọn của widget; tìm được "Hà Nội" trên máy dùng tiếng Anh; báo rõ khi
  không có kết quả.
- Nút mặc định dùng bộ icon có sẵn; lưới nút thẳng mép, cùng khoảng cách với các trang khác.
- Sửa lỗi mục Buttons không lưu được nút dùng phím ` (ví dụ terminal của VS Code).
- Bản v0.0.4 không được đăng lên GitHub Releases; các thay đổi của nó có trong bản này.

## v0.0.4 - 2026-12-24

Thay đổi từ v0.0.3.

- **Trang widget trên điện thoại**: ba slide cố định được thay bằng các trang tự xếp trên lưới 12 × 6. Có 14 loại
  widget: đồng hồ, giờ thế giới, đếm ngược, lịch tháng, thời tiết, việc cần làm, ghi chú, pin điện thoại, ô thông số,
  biểu đồ, bộ nhớ, tiến trình, bài đang phát và lưới nút bấm.
- **Trình chỉnh trang trên máy tính** (mục Pages): kéo-thả và đổi cỡ widget trên khung điện thoại, xem trước bằng số
  liệu thật của máy; thêm trang từ 5 mẫu (Home, System, Deck, Planner, Music); ẩn/hiện, đổi thứ tự, nhân bản trang.
  Tối đa 16 trang, 24 widget mỗi trang.
- **Giao diện máy tính mới**: thanh trên và thanh bên với 5 mục Pages, Buttons, Planner, Devices, General; bộ màu
  tối mới.
- **Dữ liệu mới**: tiến trình dùng nhiều CPU / RAM nhất; bài đang phát (tên bài, nghệ sĩ, ảnh bìa, tiến độ) kèm nút
  phát/dừng, bài trước, bài sau. Thông tin bài hát chỉ có trên Windows.
- Số liệu chỉ được lấy mẫu khi có điện thoại đang xem hoặc khi trình chỉnh trang đang mở và cửa sổ đang hiện.
- Biến môi trường `DECKSTUDIO_CONFIG_DIR` để chạy agent với thư mục cấu hình riêng (không tách mật khẩu OBS, vì
  mật khẩu nằm trong kho bí mật của hệ điều hành).
- `pnpm dev` chạy được giao diện máy tính trên trình duyệt với dữ liệu mẫu (nhãn "Demo data").

Nâng cấp từ v0.0.3: `panel.json` được tạo ở lần chạy đầu từ thứ tự slide đang lưu, thêm trang Home lên đầu.
Protocol vẫn là v2 nên máy tính bản mới vẫn dùng được với app điện thoại bản cũ (app cũ hiện ba slide như trước).

Lưu ý:

- Lịch tháng không còn nút chuyển tháng và màu ngày cuối tuần như slide lịch cũ.
- Ngày tháng trên điện thoại theo ngôn ngữ của máy; bản xem trước trên máy tính dùng tiếng Anh.
- Tốc độ mạng tính theo bước 1000 (trước đây điện thoại dùng 1024).
- Chưa kiểm trên máy thật: các widget trên điện thoại, widget bài đang phát với trình phát nhạc thật, macOS và Linux.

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
