# DeckStudio — Trình chỉnh nút, hành động văn phòng & stream, OBS: Thiết kế

Ngày: 2026-12-21 · Trạng thái: chờ duyệt · Thiết kế gốc: [2026-12-20-deckstudio-design.md](2026-12-20-deckstudio-design.md) · Lộ trình: giai đoạn 3 và phần OBS/toggle của giai đoạn 4

## 1. Ý tưởng và lý do

Hiện lưới nút **cố định trong code** (6 nút Copy, Paste, Undo, Desktop, Hello, Talk). Người dùng muốn tự sắp
deck cho **hai kiểu công việc**:

- **Văn phòng:** sao chép, dán, chụp màn hình, khoá máy, chuyển cửa sổ, mở Outlook/Teams/trình duyệt, tắt mic
  hoặc camera trong cuộc họp.
- **Stream/quay video:** đổi scene OBS, bắt đầu/dừng ghi và phát trực tiếp, tắt mic, phát hiệu ứng âm thanh.

Mỗi nút có **ảnh hoặc chữ** tuỳ chỉnh, đặt từ app desktop. Điện thoại cập nhật ngay, không cần cài lại.

Phần này gồm hai đợt, cùng một thiết kế:

- **Đợt A — Trình chỉnh nút** (giai đoạn 3): cấu hình nhiều trang và thư mục, ảnh/chữ, các hành động cơ bản,
  phát âm thanh, thư viện thao tác mẫu cho cả văn phòng và stream.
- **Đợt B — OBS và nút hai trạng thái** (phần OBS/toggle của giai đoạn 4): điều khiển OBS qua obs-websocket v5,
  nút đổi màu/biểu tượng theo trạng thái thật (đang ghi, đang phát, mic đang tắt).

Đợt A làm trước, dùng được ngay. Đợt B xây trên mô hình nút của đợt A.

## 2. Mục tiêu, không làm, coi là thất bại

**Mục tiêu**

- Tạo bố cục **nhiều trang có thư mục con** hoàn toàn từ app desktop, không sửa file tay. Điện thoại cập nhật
  ngay khi lưu.
- **Ảnh nút:** kéo file PNG/JPG/WebP vào ô, agent thu nhỏ về PNG 128×128, lưu theo hash.
- **Chữ hoặc biểu tượng nút:** chuỗi ngắn hoặc emoji vẽ lớn, hoặc biểu tượng có sẵn của DeckStudio.
- **Hành động đợt A:** `hotkey`, `text`, `launch` (mở ứng dụng/file), `url`, `media` (phát/dừng, bài trước/sau,
  tắt tiếng, âm lượng lên/xuống), `sound`, `page`.
- **Hành động `sound`:** agent tự phát file âm thanh ngắn. Bấm lần nữa thì dừng, phát hết tự tắt.
- **Hành động `page`:** chuyển tới một trang, mở thư mục, hoặc quay lại.
- **Thư viện thao tác mẫu** chia hai nhóm, Văn phòng và Stream. Kéo vào ô là xong.
- **Phím mẫu theo hệ điều hành:** phím tắt trong mẫu tự theo hệ điều hành của agent (Ctrl trên Windows, ⌘ trên macOS).
- **Hành động đợt B:** `obs` gồm đổi scene, bật/tắt ghi, bật/tắt phát trực tiếp, tắt/bật một nguồn âm thanh,
  ẩn/hiện một nguồn trong scene.
- **Trạng thái trên nút (đợt B):** nút có trạng thái bật/tắt lấy từ OBS. Bấm trong chính OBS thì nút trên điện
  thoại cũng đổi.
- **Thử từ desktop:** nút "Run" trong app desktop chạy thử hành động mà không cần điện thoại.

**Không làm (lần này)**

- Hành động `command` (chạy lệnh shell). Rủi ro cao, văn phòng và stream không cần.
- Chuỗi hành động (`multi`), nhấn giữ gán hành động riêng (long press), âm lượng/mic qua Core Audio.
- Nhiều profile hoặc mỗi điện thoại một profile (giai đoạn 5).
- Tích hợp riêng Teams/Zoom/Meet qua API. Thao tác cuộc họp dùng phím tắt của chính các app đó.
- Tải icon hoặc âm thanh từ Internet.
- Biểu tượng hay giao diện bắt chước sản phẩm thương mại.

**Coi là thất bại dù chạy được**

- Nút bấm nhầm hoặc kẹt phím sau khi đổi bố cục lúc đang giữ một nút.
- Ảnh hoặc âm thanh đi qua mạng không mã hoá, hoặc máy chưa ghép nối lấy được.
- File cấu hình hỏng làm mất bố cục người dùng đã sắp.
- Mật khẩu OBS bị lộ: ghi vào log, gửi xuống điện thoại, hoặc lưu dạng đọc được trong file dùng chung.
- Âm thanh phát chồng không dừng được, hoặc app treo khi file âm thanh lỗi.

## 3. Ràng buộc

- **Hệ điều hành chính là Windows** (người dùng chốt 2026-12-21). Mọi hành động, mẫu và kiểm thử tay ưu tiên Windows.
  macOS được hỗ trợ ở mức "dùng được" (đã có quyền Accessibility, `launch`/`url`/`sound`/`hotkey` chạy được); phím
  media và âm lượng trên macOS để sau (nút `media` trên macOS báo không hỗ trợ trong UI và không làm gì).

- Giữ mọi ràng buộc hiện có:
  - minSdk 21, không AndroidX;
  - Rust `rust-version = "1.90"`, `unsafe_code = "forbid"`;
  - `PROTOCOL_VERSION = 2`; message mới chỉ đi trong pha mã hoá; điện thoại bỏ qua `type` lạ.
- **Ảnh** chỉ đi qua kênh mã hoá (cách 1 đã chốt 2026-12-21). Không mở đường HTTP nào.
- **File cấu hình** đặt trong thư mục `dirs::config_dir()/DeckStudio/`:
  - `deck.json` (bố cục), `icons/<hash>.png`, `sounds/<hash>.<ext>`;
  - ghi nguyên tử; file hỏng thì báo lỗi lên UI và không ghi đè (giống `devices.json`).
- **OBS** kết nối tới obs-websocket v5 trên máy agent (mặc định `ws://127.0.0.1:4455`).
  - Mật khẩu OBS lưu trong kho bí mật của hệ điều hành: Keychain trên macOS, Credential Manager trên Windows.
    Không lưu trong `deck.json`.
  - Nếu không có kho bí mật thì lưu file riêng quyền 0600, kèm cảnh báo trên UI.
- **Chuỗi giao diện** cố định bằng tiếng Anh, như hiện tại. Tên thao tác mẫu cũng bằng tiếng Anh.

## 4. Các cách đã cân nhắc

**Đường đi của ảnh**

| Cách | Được | Mất | Kết luận |
|---|---|---|---|
| **1. Gửi qua kênh mã hoá** (`iconGet` → `icon`), điện thoại cache theo hash | Không mở đường mới; thu hồi thiết bị chặn luôn ảnh | Ảnh 10–30 KB đi qua WebSocket | **Chọn** (người dùng chốt 2026-12-21) |
| 2. HTTP `GET /icons/<hash>.png` | Đơn giản, tải song song | Không mã hoá; máy chưa ghép nối tải được | Loại |
| 3. Agent vẽ sẵn cả nút thành ảnh | Điện thoại không phải vẽ | Đổi chữ/màu/trạng thái là gửi lại ảnh; chữ mờ | Loại |

**Trang trên điện thoại** (quyết định của Claude)

Các trang và thư mục nằm **trong slide "Buttons"**, chuyển bằng nút `page`. Chúng không thành slide riêng, vì vuốt
ngang đã dùng để đổi slide.

- Thư mục tự có nút **Back** ở ô đầu tiên.
- Mỗi điện thoại nhớ trang đang xem của riêng nó (như thiết kế gốc mục 6).

## 5. Kiến trúc

```
App desktop (React)                 Agent (Rust)                               Điện thoại (Kotlin)
 tab Buttons: cây trang, lưới,  ─►  DeckStore (deck.json) ── đổi ──►  server  ──► layout (trang hiện tại)
   bảng thuộc tính, thư viện mẫu    IconStore (icons/) ◄── iconGet ───────────────  DeckGridView vẽ ảnh/chữ
   kéo-thả, ghi phím, "Run"         SoundStore (sounds/) + SoundPlayer            ◄── icon {hash, png}
                                    Dispatcher: hotkey|text|launch|url|media|sound|page|obs
                                    ObsClient (đợt B) ── trạng thái ──► state {buttonId, on}
```

### 5.1 Mô hình cấu hình (`deck.json`)

```json
{ "version": 1,
  "home": "main",
  "pages": [ { "id": "main", "name": "Main", "parent": null, "rows": 3, "cols": 5,
               "buttons": [ { "id": "b1", "slot": 0, "label": "Copy",
                              "face": { "kind": "builtin", "name": "copy" },
                              "bg": "#1F2937", "fg": "#E8ECF4", "mode": "tap",
                              "action": { "type": "hotkey", "chord": "ctrl+c" },
                              "state": null } ] } ] }
```

- **`face`** — mặt nút, một trong:
  - `{kind:"none"}`;
  - `{kind:"image", hash}`: PNG trong `icons/`;
  - `{kind:"glyph", text}`: 1–4 ký tự hoặc emoji, vẽ lớn;
  - `{kind:"builtin", name}`: biểu tượng có sẵn của DeckStudio, lưu thành PNG theo hash lúc agent khởi động.
- **`action`** — một trong:
  - `hotkey {chord}`, `text {text}`;
  - `launch {target, args[]}`: đường dẫn app/file; trên macOS có thể là tên app;
  - `url {url}`: chỉ chấp nhận `http`/`https`;
  - `media {key}`: `playPause`, `next`, `prev`, `mute`, `volUp`, `volDown`;
  - `sound {hash, volume 0–100}`;
  - `page {op: "goto"|"open"|"back", target}`;
  - `obs {op, scene?, source?}` (đợt B).
- **`state`** (đợt B) — `{source: "obs.recording"|"obs.streaming"|"obs.sourceMuted:<name>"|"obs.scene:<name>",
  onFace?, onBg?, onLabel?}`: mặt, màu và nhãn khi đang bật.
- **Ràng buộc:**
  - lưới mỗi trang 1–8 × 1–8;
  - id nút **duy nhất trong cả deck** (agent sinh id ngẫu nhiên khi thêm nút); ô không trùng trong một trang;
  - `mode: hold` chỉ dùng với `hotkey`;
  - `page.target` phải tồn tại;
  - thư mục (`parent` khác null) không được lồng vòng;
  - trên trang thư mục, **ô 0 dành cho nút Back** do agent tự thêm: không nút nào của người dùng được đặt ở ô 0
    (editor làm mờ ô đó). Kéo một trang có nút ở ô 0 vào làm thư mục con thì editor chặn và báo cần dời nút trước.
- **Lần chạy đầu:** chưa có `deck.json` thì agent tạo từ bố cục mặc định hiện tại (6 nút). Phím tắt được đổi
  theo hệ điều hành của agent (trên macOS: `ctrl+c` → `meta+c`, `meta+d` → mẫu "Show desktop" của macOS).
- **Ngữ nghĩa `page`:** `goto` tới bất kỳ trang nào; `open` chỉ tới thư mục; `back` về **trang cha** của thư mục
  đang xem (trang gốc thì không làm gì). Trang đang xem **không** lưu qua kết nối lại: mỗi phiên bắt đầu ở `home`.

### 5.2 Giao thức (bổ sung vào v2, pha mã hoá)

| Chiều | `type` | Nội dung |
|---|---|---|
| agent → ĐT | `layout` (mở rộng) | `pageId`, `rows`, `cols`, `buttons[]`. Mỗi nút thêm `face` (`none`, `image {hash}`, `glyph {text}`; `builtin` được gửi dưới dạng `image {hash}`). Trường `on` và `unavailable` (bool, mặc định false) có sẵn từ đợt A nhưng chỉ đợt B mới đặt. Nút Back của thư mục là nút thường có id cố định `__back` ở ô 0 |
| ĐT → agent | `press` / `release` / `cancel` (mở rộng) | thêm `pageId` (tuỳ chọn). Khác trang hiện tại của phiên thì agent **bỏ qua** (không chạy, không lỗi), tránh bấm nhầm khi `layout` mới chưa tới điện thoại |
| ĐT → agent | `iconGet` | `hash` |
| agent → ĐT | `icon` | `hash`, `png` (base64url, ≤ 64 KB sau khi thu nhỏ) |
| agent → ĐT | `state` (đợt B) | `buttons[]` gồm `{id, on, face?, bg?, label?}`: chỉ các nút trên trang đang xem bị đổi |

- **Chuyển trang:** nút `page` chạy trong agent, đổi trang hiện tại **của phiên đó**, rồi gửi `layout` mới. Trang
  khác của điện thoại khác không bị ảnh hưởng.
- **Khi lưu cấu hình:** mọi phiên nhận `layout` của trang đang xem. Trang đó bị xoá thì về `home`.
- **Nút đang giữ khi đổi bố cục:** agent thả phím trước (`release_all` cho phiên đó), rồi mới gửi `layout` mới.
  Điện thoại huỷ mọi chạm đang có khi nhận `layout` khác `pageId` hoặc khác danh sách nút.
- **`iconGet` hash lạ** thì trả `error badMessage`, giữ kết nối. Điện thoại xin tối đa 4 ảnh cùng lúc.

### 5.3 Agent

- **`DeckStore`:**
  - tải, kiểm tra và lưu `deck.json`;
  - phát sự kiện khi đổi; dùng chung `persist.rs`.
- **`IconStore`:**
  - nhận file ảnh (≤ 10 MB) từ app desktop;
  - giải mã PNG/JPG/WebP, cắt vừa khung vuông (giữ tỉ lệ, nền trong suốt), thu nhỏ 128×128, mã hoá PNG;
  - hash SHA-256, lấy 16 ký tự hex đầu làm tên file;
  - xoá ảnh không còn nút nào dùng khi lưu.
- **`SoundStore` và `SoundPlayer`:**
  - nhận file WAV/MP3/OGG (≤ 10 MB, ≤ 60 giây), lưu theo hash;
  - phát bằng `rodio` trên luồng riêng;
  - mỗi nút `sound` là một kênh: bấm khi đang phát thì dừng, nhiều nút phát song song được;
  - file lỗi thì ghi log và bỏ qua, không làm sập agent.
- **Dispatcher**, thêm các hành động mới:
  - **`launch`:** macOS dùng `open -a <app>` hoặc `open <file>`; Windows dùng `ShellExecuteW` qua crate `open`
    hoặc tương đương không cần `unsafe` trong code của mình;
  - **`url`:** mở bằng trình duyệt mặc định, chỉ `http`/`https`;
  - **`media`:** phím media qua `enigo`;
  - **`page`:** đổi trang của phiên.
- **Thư viện mẫu:** file JSON nhúng trong agent, mỗi mục gồm tên, nhóm (`office`/`stream`), mặt (`builtin`),
  hành động.
  - Phím tắt ghi theo cả hai hệ điều hành, agent chọn đúng bản lúc trả danh sách cho UI.
  - **Văn phòng:** Copy, Cut, Paste, Undo, Redo, Select all, Save, Find, Screenshot (vùng), Lock screen, Show
    desktop, Switch window, New tab, Close tab, Reopen tab, Zoom in/out, Mute mic (Teams), Camera (Teams),
    Mute mic (Zoom), Camera (Zoom), Mute (Google Meet), Open browser, Open mail, Open calculator.
  - **Stream:** Record start/stop, Stream start/stop, Scene (chọn scene), Mute source (chọn nguồn),
    Show/hide source, Play sound, Media play/pause, Next track, Volume up/down, Mute mic (phím hệ thống).
  - Mẫu Stream dùng OBS chỉ hiện khi đợt B đã có. Trước đó chúng dùng phím tắt OBS do người dùng tự đặt.
- **`ObsClient` (đợt B):**
  - kết nối obs-websocket v5 với xác thực theo tài liệu v5 (SHA-256 của mật khẩu + salt + challenge);
  - tự nối lại: 2 s, 4 s, 8 s, tối đa 30 s;
  - nghe các sự kiện `RecordStateChanged`, `StreamStateChanged`, `CurrentProgramSceneChanged`,
    `InputMuteStateChanged`, `SceneItemEnableStateChanged`;
  - giữ bảng trạng thái, phát `state` tới các phiên có nút liên quan trên trang đang xem.
  - OBS chưa chạy thì nút OBS hiện mờ (`on` = false kèm cờ `unavailable`) và bấm không làm gì.

### 5.4 App desktop — tab "Buttons"

- **Bên trái:** cây trang và thư mục, có thêm, đổi tên, xoá, kéo để đổi cha, đặt trang `home`.
- **Giữa:** lưới đúng như điện thoại; chọn số hàng/cột; kéo-thả để đổi chỗ, chép, xoá nút.
- **Bên phải — bảng thuộc tính nút:**
  - nhãn, màu nền, màu chữ;
  - mặt nút gồm Image (kéo file hoặc chọn file), Glyph (gõ chữ/emoji), Built-in (chọn từ bộ biểu tượng), None;
  - chế độ tap/hold;
  - hành động với form theo loại:
    - **ghi phím:** bấm "Record" rồi nhấn tổ hợp phím; tổ hợp hệ thống chặn không bắt được thì nhập tay;
    - **chọn file:** cho `launch` và `sound`;
    - **danh sách:** scene/nguồn OBS lấy từ OBS khi đã kết nối;
  - trạng thái (đợt B);
  - nút **Run** để chạy thử.
- **Thư viện mẫu:** hai tab Office / Stream, có ô tìm kiếm. Kéo mẫu vào ô trống hoặc thả đè lên nút.
- **Lưu:**
  - có nút Save và hoàn tác trong phiên chỉnh;
  - kiểm tra lỗi trước khi lưu; lỗi hiện tại chỗ, có `role="alert"`;
  - sửa xong mà chưa lưu thì điện thoại chưa đổi.
- **Cài đặt OBS (đợt B):** địa chỉ, cổng, mật khẩu, trạng thái kết nối, nút "Test".

### 5.5 Điện thoại

- **`DeckGridView` vẽ mặt nút:**
  - ảnh: scale vừa ô, chừa chỗ cho nhãn;
  - glyph: chữ lớn căn giữa;
  - nhãn dưới cùng; màu nền/chữ;
  - ô có `on` vẽ viền sáng và dùng mặt/màu trạng thái;
  - ô `unavailable` vẽ mờ.
- **Cache ảnh:**
  - bộ nhớ: LruCache theo số byte, tối đa 1/16 bộ nhớ app;
  - đĩa: `filesDir/icons/<hash>.png`, xoá bớt khi quá 20 MB, ảnh dùng lâu nhất bị xoá trước.
- **Tải ảnh thiếu:** xin `iconGet` khi gặp hash chưa có. Trong lúc chờ hiện glyph hoặc nhãn.
- **Nhận `layout` mới:** huỷ các chạm đang có (`cancelForSwipe`/`cancelAll` không phát `release` cho nút `tap`),
  vẽ lại.
- **Nút Back của thư mục** do agent đặt ở ô 0 (id `__back`); điện thoại chỉ vẽ như nút thường. Mọi `press`/`release`/`cancel` gửi kèm `pageId` của trang đang hiện.

## 6. Giao diện

- Giữ tông tối hiện có.
- **Bộ biểu tượng có sẵn:** DeckStudio tự vẽ khoảng 40 biểu tượng nét đơn giản (copy, paste, chụp màn hình, khoá,
  mic, camera, ghi hình, phát trực tiếp, scene, âm thanh, trình duyệt, thư…), đồng nhất nét 2 px, trắng trên
  nền trong suốt.
  - Nguồn SVG lưu trong repo, kèm PNG 128×128 dựng sẵn.
  - Không dùng icon của hãng khác.
- **Màu mặc định của mẫu:** Văn phòng `#1F2937`; Stream `#3B1F4F`; nút ghi hình khi đang bật `#B91C1C`.

## 7. Kiểm thử

- **Rust:**
  - kiểm tra `deck.json`: lỗi lưới, ô trùng, `page.target` sai, thư mục lồng vòng, file hỏng không bị ghi đè,
    tạo mặc định lần đầu;
  - `IconStore`: thu nhỏ, hash ổn định, từ chối file quá lớn/sai định dạng, dọn ảnh mồ côi;
  - dispatcher cho từng hành động, với backend giả và launcher giả;
  - `page` theo từng phiên;
  - thả phím khi đổi bố cục;
  - server: `iconGet` → `icon`, hash lạ → `badMessage`, `layout` đẩy sau khi lưu;
  - `SoundPlayer` với nguồn giả: dừng khi bấm lần hai, tự hết;
  - `ObsClient` với máy chủ obs-websocket giả: xác thực, sự kiện → `state`, mất kết nối → `unavailable`.
- **Fixture dùng chung** cho mọi message mới, test ở cả Rust và Kotlin.
- **Kotlin:**
  - vẽ mặt nút: logic chọn mặt và trạng thái là hàm thuần;
  - cache ảnh LRU: giới hạn byte, xoá cũ;
  - huỷ chạm khi đổi `layout`.
- **Desktop:** vitest cho logic thuần (kiểm tra bố cục trước khi lưu, ánh xạ phím ghi được → chuỗi tổ hợp, lọc
  thư viện, hoàn tác).
- **Thử tay:**
  - tạo bố cục 2 trang có thư mục từ UI, điện thoại cập nhật ngay;
  - phát/dừng âm thanh;
  - OBS thật: ghi hình bấm từ điện thoại và từ OBS, nút đổi màu đúng.

## 8. Quyết định của Claude (có thể đổi)

- Trang và thư mục nằm trong slide "Buttons", chuyển bằng nút `page`. Chúng không thành slide riêng.
- Id nút duy nhất trong cả deck; `press`/`release`/`cancel` kèm `pageId` để bỏ qua lần bấm tới muộn.
- Ô 0 của thư mục dành cho Back (id `__back`); trang đang xem không lưu qua kết nối lại.
- Hai kế hoạch riêng: đợt A trước (đã chừa sẵn trường `state`, `on`, `unavailable`), đợt B sau.
- Không làm hành động `command` lần này.
- Mật khẩu OBS lưu trong kho bí mật của hệ điều hành.
- Ảnh thu nhỏ 128×128 PNG, tối đa 64 KB.
- Âm thanh tối đa 60 giây, 10 MB.
- Một profile cho mọi điện thoại; mỗi điện thoại tự nhớ trang đang xem.
- Thao tác cuộc họp (Teams/Zoom/Meet) dùng phím tắt có sẵn của các app đó, không gọi API riêng.
- Bộ biểu tượng do DeckStudio tự vẽ, khoảng 40 cái, có thể bổ sung dần.

## 9. Để người xây dựng tự quyết

- Crate cụ thể cho giải mã/thu nhỏ ảnh (`image` với tính năng tối thiểu), phát âm thanh (`rodio`), kho bí mật
  (`keyring`), obs-websocket (tự viết trên `tokio-tungstenite` hoặc crate có sẵn), miễn đúng `rust-version`.
- Cách chia component React và thư viện kéo-thả (ưu tiên HTML5 drag-and-drop thuần, không thêm thư viện nặng).
- Bố cục pixel của bảng thuộc tính và thư viện mẫu.
