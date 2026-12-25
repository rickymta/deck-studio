# DeckStudio — Điện thoại làm loa, nghe qua trình duyệt (đợt 1/4)

Ý tưởng lấy từ [RustyRelay](https://github.com/Sujalx77/RustyRelay) (MIT); không chép mã nguồn.

## Vì sao

Chiếc điện thoại cũ đang làm Stream Deck kiêm luôn loa, micro và webcam cho máy tính, trong mạng
nhà, không qua đám mây. Bốn đợt, mỗi đợt dùng được ngay:

1. **Loa + nghe qua trình duyệt + nhiều máy cùng nghe** (tài liệu này).
2. USB (`adb reverse`), tự chuyển khi cắm cáp.
3. Micro điện thoại → PC (cần VB-CABLE).
4. Webcam (camera ảo của Windows 11).

## Mục tiêu

- Chạm widget **Speaker** trên điện thoại: âm thanh PC phát ra điện thoại; chạm lại thì tắt. Vẫn
  phát khi tắt màn hình hoặc rời app, có thông báo thường trực kèm nút Stop.
- Nhiều điện thoại và trình duyệt nghe cùng lúc.
- Chọn một tab trình duyệt trên PC (Chrome/Edge): điện thoại chỉ phát tiếng tab đó.
- Trình duyệt bất kỳ trong mạng nhà nghe được qua link/QR, khi người dùng đã bật trên PC.
- Mục **Phone audio** trên PC: ai đang nghe, âm lượng từng điện thoại, ngắt từng máy, bật/tắt và
  đổi link trình duyệt.

Không làm ở đợt này: chọn thiết bị thu khác thiết bị mặc định, nén âm thanh, thu tiếng trên
macOS/Linux (báo rõ "chưa hỗ trợ"), đồng bộ pha giữa nhiều loa.

Không được: làm chậm nút bấm; để người chưa ghép nối nghe được qua app; tự bật nghe qua trình duyệt.

## Ràng buộc

Android 5.0 (API 21) trở lên. Chỉ mạng LAN (`lan_only`). Không thêm thư viện C. Không mở cổng mới
(vẫn 8787, tường lửa đã cho phép).

## Các cách đã cân nhắc

| Cách | Được | Mất |
|---|---|---|
| **A. WebSocket mã hoá riêng `/audio` (chọn)** | Dùng lại ghép nối và AES-256-GCM; dịch vụ nền giữ được khi tắt màn hình; chạy được qua `adb reverse` ở đợt 2 | TCP có thể khựng khi Wi-Fi mất gói, bù bằng bộ đệm |
| B. Trộn vào `/ws` hiện có | Ít kết nối hơn | Âm thanh chen vào nút bấm; `/ws` đóng khi rời app |
| C. UDP như RustyRelay | Trễ thấp hơn khi mạng xấu | Thêm cổng, tự làm mã hoá, không đi qua `adb reverse` |

Âm thanh là PCM 16 bit, 48 kHz, stereo (~1,5 Mbit/s mỗi máy).

## Thiết kế

### Thu âm (PC)

- `deckstudio-audio`: WASAPI loopback trên thiết bị phát mặc định, Windows tự đổi sang 48 kHz
  stereo i16. Đổi thiết bị mặc định thì tự mở lại trong ~1 giây.
- Chỉ thu khi có ít nhất một máy đang nghe.
- Khung 10 ms (1920 byte). Máy nghe chậm bị bỏ khung cũ, không ảnh hưởng máy khác.

### `/audio` (điện thoại)

- Bắt tay y hệt `/ws` (`hello` → `challenge` → `auth` → `welcome`).
- Sau `welcome`, agent gửi `speaker {sampleRate, channels, frameMs}` rồi các khung âm thanh: khung
  mã hoá có bản rõ là byte `0x01` + PCM little-endian. Mọi message khác vẫn là JSON (bắt đầu bằng `{`).
- Điện thoại gửi `ping` mỗi 2 giây; im lặng 6 giây thì đóng.
- `speakerStop {}`: người dùng bấm Disconnect trên PC; điện thoại tắt loa, không nối lại.
- Không thu được trên hệ điều hành này: `error unavailable` rồi đóng.
- Thu hồi hoặc ghép nối lại thiết bị thì phiên loa cũng bị đóng ngay.
- Phiên loa không tính vào số máy "Connected" của deck.

### Điện thoại

- `SpeakerService` (foreground service, loại `mediaPlayback`) giữ kết nối, wake lock và Wi-Fi lock
  trong lúc bật.
- Bộ đệm: gom 120 ms mới phát; quá 300 ms thì bỏ phần cũ về 120 ms; cạn thì gom lại.
- Âm lượng là phím âm lượng media của điện thoại, nhân với mức đặt trên PC.
- Có app khác chiếm âm thanh lâu dài (nghe nhạc) thì tắt loa; tạm thời (cuộc gọi) thì im rồi phát tiếp.
- Mất kết nối: nối lại theo `ReconnectPolicy`; sau 10 phút không được thì tự tắt.
- Agent cũ chưa có `/audio`: báo "Update DeckStudio on the computer".

### Tiếng của một tab

- Nút "Choose a tab in the browser" mở `http://127.0.0.1:<port>/tab#k=<mã>` trong trình duyệt mặc định. Người dùng
  chọn tab trong bảng chọn của trình duyệt (`getDisplayMedia`), trang gửi PCM về agent qua `/tab/ws`.
- Chỉ nhận từ chính máy này và phải có mã (mới mỗi lần agent chạy): trang web lạ không phát được tiếng ra điện thoại.
- Trong lúc gửi, mọi máy nghe chỉ nghe tab đó. Dừng hoặc đóng trang thì về lại tiếng cả máy.
- Trang mới thay trang cũ. Có lựa chọn tắt tiếng tab trên PC.
- Cách khác đã cân nhắc: tiện ích Chrome (phải cài, phải duyệt), thu theo tiến trình của Windows (mọi tab chung một
  tiến trình âm thanh nên không tách được).

### Nghe trên trình duyệt

- Mặc định **tắt**. Bật trên PC mới có `GET /listen`; tắt thì 404.
- Link `http://<ip>:8787/listen#k=<128 bit ngẫu nhiên>`. Mã nằm sau `#` nên không đi vào log hay
  yêu cầu HTTP; trang gửi mã trong message đầu tiên của `/listen/ws`.
- Không mã hoá đường truyền (trình duyệt cần HTTPS mới có): giao diện nói rõ chỉ dùng trong mạng nhà.
- Tối đa 8 trình duyệt. "New link" đổi mã và ngắt mọi trình duyệt.
- Trang có nút nghe/dừng, âm lượng, tự nối lại; bị PC ngắt thì không tự nối lại.

### Lưu

`phone-audio.json` trong thư mục cấu hình: bật/tắt trình duyệt, mã, âm lượng theo `deviceId`.
File hỏng: giữ nguyên file, chạy với mặc định, trình duyệt tắt.

## Xong khi

- Điện thoại thật phát tiếng PC, tắt màn hình vẫn phát, tắt được từ điện thoại và từ PC.
- Hai máy nghe cùng lúc; trình duyệt nghe được bằng link và không nghe được khi sai mã hoặc đã tắt.
- Test Rust, UI, Android đều qua.
