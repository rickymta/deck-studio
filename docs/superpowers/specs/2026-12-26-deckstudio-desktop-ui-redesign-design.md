# Sắp xếp lại giao diện app desktop

Ngày 2026-12-26 · Trạng thái: người dùng đã duyệt ngày 2026-12-26.

Chỗ ghi **(đề xuất)** là quyết định của người viết, người dùng chưa chốt.

## 1. Vì sao

Người dùng thấy app desktop "có nhiều điểm trùng và khó dùng". Thanh bên có 9 mục chia theo cách app được viết (trang,
nút, plugin) chứ không theo việc muốn làm:

- **Pages** và **Buttons** đều có danh sách trang, có trang cùng tên, nhưng là hai thứ khác nhau, lưu riêng. Thêm một trang
  nút mới phải đi qua cả hai mục và lưu hai lần.
- **Devices**, **Phone audio**, **Webcam**, **Microphone** đều liệt kê điện thoại.
- Tính năng bật ở **Plugins** nhưng dùng và cài đặt ở mục khác (OBS nằm trong Buttons).
- Có ba kiểu lưu khác nhau. Pages không có Undo, và **Clear** xoá hết widget mà không hỏi.
- Ở cửa sổ rộng khoảng 1280, ô chỉnh widget và các kho nằm dưới màn hình đầu, phải cuộn.

Người dùng đã đồng ý hướng gom còn 4 mục.

## 2. Mục tiêu và giới hạn

**Mục tiêu**

- Mỗi việc làm trọn trong một mục: thêm trang nút mới, dùng một máy làm webcam kèm micro, nối OBS.
- Mỗi cài đặt chỉ sửa ở một nơi.
- Ở cửa sổ 1280×800, khi soạn trang: thấy cùng lúc điện thoại, ô chỉnh và nút Save, không phải cuộn cả trang.

**Không làm**

- Không đổi `panel.json`, `deck.json`, giao thức với điện thoại, app Android hay giao thức plugin.
- Không thêm bố cục riêng cho từng điện thoại, không thêm ngôn ngữ: chữ trên app vẫn là tiếng Anh.
- Không thêm widget, hành động nút hay plugin mới.

**Coi là thất bại nếu**

- Mất nút, trang, việc cần làm, cài đặt hoặc điện thoại đã ghép khi nâng cấp.
- Có việc trước đây làm được mà giờ không còn chỗ làm. Mục 9 là danh sách để đối chiếu.
- Lệnh (`command`) hoặc nút nguồn (`power`) chạy được mà bớt đi một bước xác nhận so với hiện tại.

## 3. Các cách đã cân nhắc

1. **Đã chọn: gộp ở giao diện, giữ hai file.** Trình soạn mới giữ `panel` và `deck` trong một bản nháp chung, một lịch sử
   hoàn tác, một nút Save. Điện thoại và dữ liệu cũ không bị ảnh hưởng. Đổi lại, giao diện phải lo việc nối hai mô hình.
2. **Gộp luôn thành một file.** Mô hình gọn nhất, nhưng phải chuyển đổi dữ liệu, đổi giao thức và cập nhật app điện thoại cùng
   lúc. Rủi ro lớn mà người dùng không thấy khác gì so với cách 1.
3. **Chỉ gom thanh bên, giữ hai trình soạn.** Rẻ nhất, nhưng chỗ trùng nặng nhất vẫn còn.

## 4. Thanh bên và thanh trên

| Mục (chữ trên app) | Thay cho |
|---|---|
| **Phone screen** | Pages, Buttons |
| **Phones** | Devices, Phone audio, Webcam, Microphone |
| **To-dos** | Planner, trừ thành phố thời tiết |
| **Settings** | Plugins, General, OBS, thành phố thời tiết, cảnh báo pin |

- App mở ở **Phone screen**; chưa ghép điện thoại nào thì mở ở **Phones** (đề xuất).
- **To-dos** ẩn khi tính năng Planner tắt. Ba mục kia luôn có.
- Mỗi mục có biểu tượng. Dấu chấm "chưa lưu" chỉ còn ở **Phone screen**.
- Thanh trên: tên app, số điện thoại đang nối (bấm vào thì mở **Phones**). Riêng ở **Phone screen** có thêm **Undo**, **Redo**,
  **Revert**, **Save**. Số phiên bản chỉ còn trong **Settings**.
- **Quy tắc lưu:** chỉ **Phone screen** cần Save, vì mỗi lần lưu sẽ đẩy bố cục mới xuống điện thoại. Mọi nơi khác lưu ngay khi
  đổi, trừ hai form phải bấm nút: thêm/sửa việc cần làm, và kết nối OBS.

## 5. Phone screen

```
┌ [⌂ Home] [◷ System] [▦ Office & Call] [</> Dev] [+] ⋯  [Button sets] ┐
│ ┌───────────────────────────────┐  ┌ Add ─────────────────┐ │
│ │                               │  │ [Widgets] [Buttons]  │ │
│ │     điện thoại, tỉ lệ 2:1     │  │ Search…              │ │
│ │                               │  │ …                    │ │
│ └───────────────────────────────┘  └──────────────────────┘ │
│  Main › Stream    Rows 3  Columns 5                         │
└─────────────────────────────────────────────────────────────┘
```

**Danh sách trang** là hàng ngang phía trên điện thoại, kéo để đổi thứ tự, nhiều quá thì cuộn ngang. Trang ẩn hiện mờ kèm biểu
tượng. Nút **+** mở hộp chọn mẫu như hiện nay. Menu **⋯** của trang đang mở có: đổi tên và biểu tượng, ẩn/hiện, chuyển sang
trái/phải, nhân bản, thay bằng mẫu, xoá hết widget, xoá trang.

- Xoá hết widget, thay bằng mẫu và xoá trang đều hỏi lại.
- Vẫn giữ quy tắc phải còn ít nhất một trang hiện.

**Cột phải** rộng cố định, tự cuộn riêng. Chưa chọn gì thì là kho **Add**; đang chọn thì là ô chỉnh của thứ được chọn, có nút
**×** để về kho.

- Thẻ **Widgets**: kho widget như hiện nay.
- Thẻ **Buttons**: kho nút mẫu, có tìm kiếm và nhóm như hiện nay. Trang không có lưới nút thì thẻ này hiện nút
  **Add a button grid**.
- Bấm một ô nút trống thì mở thẻ **Buttons**, và mẫu bấm tiếp theo rơi vào ô đó. Đầu thẻ có **Empty button** để tự tạo từ đầu
  (đề xuất).

### 5.1 Bấm và kéo trên điện thoại

| Thao tác | Kết quả |
|---|---|
| Bấm widget | Chọn widget, cột phải hiện ô chỉnh |
| Bấm một nút trong lưới | Chọn nút đó |
| Bấm khe giữa các nút, hoặc tay nắm của lưới | Chọn cả lưới |
| Kéo widget; kéo góc dưới phải | Chuyển chỗ; đổi cỡ |
| Kéo nút | Chuyển trong lưới. Giữ Ctrl/Alt để chép |
| Kéo tay nắm của lưới | Chuyển cả lưới |
| Kéo nút mẫu từ kho | Đặt vào ô được thả |
| Bấm đúp nút mở thư mục hoặc nút "Go to" | Vào thư mục, bộ nút đó |
| Phím mũi tên, Shift + mũi tên, Delete | Với widget: như hiện nay. Với nút: mũi tên chuyển ô, Delete xoá |
| Ctrl+Z, Ctrl+Y / Ctrl+Shift+Z, Ctrl+S | Hoàn tác, làm lại, lưu. Trong ô đang gõ, hoàn tác là của ô đó |

Tay nắm hiện ở góc trên trái của lưới khi rê chuột hoặc khi lưới được chọn. Mọi việc kéo đều có cách làm không cần kéo trong ô
chỉnh (vị trí, "Move to", "Copy to").

### 5.2 Bộ nút

"Bộ nút" là một trang trong `deck.json`. Chữ trên app gọi là **button set**, để không còn hai thứ cùng tên "page".

**Ô chỉnh của lưới** có:

- **Button set**: chọn bộ nút cho lưới này, hoặc **New set…**. Như hiện nay, danh sách gồm cả thư mục (thụt vào dưới bộ chứa nó), và
  dòng đầu là **Home set (tên)**: lưới luôn đi theo bộ nút chính, khác với chọn đích danh bộ đó.
- Đổi tên, số hàng và số cột của bộ nút.
- Dòng "Also used on: …" khi bộ nút có ở trang khác, vì sửa ở đây là sửa ở mọi nơi. Lưới đi theo bộ nút chính cũng được tính.

**Menu Button sets** ở cuối hàng trang là nơi quản lý mọi bộ nút, kể cả bộ không nằm ở trang nào (mở bằng nút "Go to"). Đây là cây thư
mục như hiện nay, mỗi bộ ghi đang ở trang nào hoặc **Not on any page**. Ở đây có:

- **Mở để sửa.** Bộ đang ở một trang thì mở trang đó. Bộ không ở trang nào thì điện thoại chỉ hiện lưới của bộ đó, kèm dải chữ
  "Not on any page" và nút **Add to a new page**. Chỉ xem và sửa nút, không đổi gì ở các trang. Bấm vào lỗi khi lưu cũng mở theo cách này.
- Tạo bộ mới, thêm thư mục, đổi tên, nhân bản (đề xuất).
- **Move to…**: chuyển thư mục sang chỗ khác, tách thư mục thành bộ riêng, hoặc đưa một bộ vào trong bộ khác. Hiện nay đều làm được.
- **Make home set**: hộp hỏi lại nêu các trang sẽ đổi nội dung vì đang đi theo bộ nút chính. Không có trang nào thì không hỏi.
- **Delete**: chỉ xoá được khi bộ đó và các thư mục bên trong không phải bộ nút chính, không có lưới nào dùng và không có nút nào ở bộ
  khác trỏ tới. Không xoá được thì nêu lý do và chỗ đang dùng. Chặt hơn hiện nay (đề xuất), vì xoá bộ đang dùng sẽ làm trang đó
  lặng lẽ hiện bộ nút chính.

**Vào thư mục:** lưới trên điện thoại hiện nội dung thư mục, ô đầu là Back như điện thoại thật, và dưới điện thoại có đường dẫn
`Main › Stream` để quay ra. Đường dẫn bắt đầu từ bộ của lưới, kể cả khi đó là một thư mục. Đây chỉ là chỗ đang xem trong trình soạn,
không được lưu. Bấm đúp nút "Go to" thì mở bộ mà nó trỏ tới, theo cách mở để sửa ở trên.

**Tự lo giúp người dùng**

- Thêm lưới nút từ kho, hoặc dùng mẫu **Deck**, thì tạo sẵn một bộ nút mới 2×4 trống, đặt tên theo trang. Như vậy thêm trang nút mới
  chỉ còn: **+** → mẫu **Deck** → thêm nút → **Save**.
- Mẫu **Office & Call** và **Dev** vẫn có sẵn nút: dùng bộ `office` / `dev` đang có, thiếu thì tạo lại từ bộ nút có sẵn của app. Agent phải gửi
  kèm nội dung hai bộ này cùng danh sách mẫu.
- Nhân bản trang thì hai trang dùng chung bộ nút, và dòng "Also used on" nói rõ (đề xuất; giống hiện nay).
- Đổi tên trang thì đổi tên bộ nút theo, nếu trước đó hai tên giống nhau và bộ nút chỉ dùng ở trang này (đề xuất).
- Xoá trang hoặc lưới không tự xoá bộ nút. Nếu bộ nút sau đó thoả điều kiện **Delete** ở trên, hộp hỏi lại có ô
  **Also delete the button set**, mặc định không chọn. Phím Delete trên một lưới thì xoá ngay, không hỏi, và bộ nút ở lại.

### 5.3 Bản nháp, lưu, xung đột

- Một bản nháp `{panel, deck}`, một lịch sử. Một thao tác chạm cả hai (thêm trang nút) là một bước hoàn tác. Gõ liên tục trong
  một ô được gộp thành một bước, như trình soạn nút hiện nay.
- **Revert** quay về bản đã lưu và cũng là một bước hoàn tác được.
- **Save** gọi một lệnh mới `save_screen {panel, deck}`: kiểm cả hai trước khi ghi, sai thì không ghi gì; đúng thì ghi `deck`
  trước, `panel` sau. Nếu ghi `panel` hỏng, bản nháp vẫn còn, app báo lỗi và Save lại được: điện thoại lúc đó vẫn hiện các trang cũ.
  Chỉ ghi và đẩy phần thật sự thay đổi, để đổi widget không làm nhả phím đang giữ.
- Lỗi cần sửa trước khi lưu hiện thành danh sách, bấm vào thì mở đúng bộ nút, thư mục và nút.
- `deck.json` đổi từ nơi khác: giữ cách xử lý hiện nay (**Reload** / **Keep mine**), áp cho bản nháp chung. **Reload** tải lại
  cả hai.
- **Allow command** lưu bản nháp trước rồi mới xác nhận, như hiện nay. Bước này không xoá lịch sử hoàn tác.
- Không đọc được một trong hai file thì trình soạn hiện lỗi và **Retry**, không cho sửa nửa còn lại.

### 5.4 Cửa sổ nhỏ

Từ 1100 px trở lên: hai cột như hình trên. Nhỏ hơn: cột phải xuống dưới điện thoại, và chọn một thứ thì tự cuộn tới ô chỉnh. Cửa sổ
không thu nhỏ hơn 900×600 (đề xuất; hiện chưa có giới hạn). Màn hình nhỏ hơn cỡ đó thì cửa sổ vừa màn hình.

## 6. Phones

```
Phones                                         [Add phone]
┌─────────────────────────────────────────────────────────┐
│ ● ASUS_I001DA   Connected                            ⋯  │
│   Speaker      [on ]  ────●── 80%                       │
│   Webcam       [on ]  1280 × 720, 30/s   [Show preview] │
│   Microphone   [off]                                    │
└─────────────────────────────────────────────────────────┘
┌ ○ Galaxy S9     Last seen 3 h ago                    ⋯ ┐
▸ Webcam settings   ▸ Microphone settings   ▸ Listen without the app
```

**Thẻ điện thoại:** máy đang nối đứng trước và có ba dòng Speaker, Webcam, Microphone. Máy không nối chỉ còn một dòng tên. Menu
**⋯** có **Unpair** (thay chữ "Revoke"), hỏi lại như hiện nay.

- Chỉ một máy làm webcam và một máy làm micro tại một thời điểm. Bật ở máy khác thì máy cũ tự tắt, và công tắc ở thẻ cũ gạt về.
  Loa thì nhiều máy cùng lúc được.
- Bật xong mà máy chưa trả lời: dòng đó ghi "Starting…" và nhắc cho phép trên điện thoại. Quá thời gian chờ hiện nay thì công tắc
  về tắt và hiện hướng dẫn hiện có.
- Dòng Webcam và Microphone khi đang bật có câu chỉ cách chọn trong Zoom, Lark, Zalo: camera **DeckStudio Webcam**, và tên micro thật
  của cáp. Khi micro đang đi vào SoundStudio thì hiện câu của SoundStudio thay cho câu này.
- Dòng Webcam cho biết có chương trình nào đang dùng camera không. Dòng Microphone có thanh mức âm và **Mute**.

**Dòng tính năng khi chưa dùng được:**

| Tình trạng | Dòng đó hiện |
|---|---|
| Plugin chưa cài | **Install**, kèm câu mô tả ngắn |
| Đang cài | "Installing…" và lời nhắc về hộp hỏi của Windows |
| Plugin lỗi | Lỗi và **Try again** |
| Tính năng đang tắt | "Turned off" và **Turn on** |
| Máy tính không hỗ trợ | Lý do, không có nút |
| Micro thiếu VB-CABLE | Hướng dẫn và nút mở trang VB-CABLE, công tắc bị khoá |

Để không lặp trên từng thẻ, khi không ở tình trạng dùng được thì các thông báo này gom thành một dòng chung phía trên các thẻ, và
các thẻ ẩn dòng tính năng tương ứng.

**Khối cài đặt dưới các thẻ**, thu gọn sẵn, vì chúng áp cho cả máy tính chứ không riêng một điện thoại:

- **Webcam settings:** camera trước/sau, độ phân giải, tốc độ hình, lật hình, tự mở preview.
- **Microphone settings:** âm lượng, giảm ồn, thiết bị phát vào.
- **What phones play:** toàn bộ máy tính hay một tab trình duyệt, kèm nút mở trình duyệt để chọn tab.
- **Listen without the app:** bật/tắt nghe bằng trình duyệt, QR, đường dẫn, **New link**, danh sách trình duyệt đang nghe kèm **Stop**.

Khối của tính năng chưa cài hoặc đang tắt thì ẩn.

**Add phone** mở hộp thoại hai bước: (1) lấy app: QR và đường dẫn; (2) ghép máy: QR kèm thời gian còn lại, bên dưới là địa chỉ gõ
tay. Mở thẳng ở bước 2, có đường dẫn về bước 1. Riêng khi chưa có máy nào thì mở ở bước 1 (đề xuất). Ghép xong thì báo tên máy.
**Add device…** ở khay hệ thống mở mục này cùng hộp thoại. Đóng hộp thoại thì huỷ mã ghép.

## 7. To-dos

Giữ danh sách và phần nhắc hẹn. Đổi (đề xuất):

- Form thêm việc còn một dòng tiêu đề và nút **Add**; ghi chú, ngày và giờ mở ra khi bắt đầu gõ.
- **Edit**, **Delete** và mũi tên của từng việc chỉ hiện khi rê chuột hoặc khi có focus bàn phím.

## 8. Settings

Một trang, bốn khối:

- **General:** chạy cùng hệ thống.
- **Features:** một danh sách gồm mọi tính năng (thay "Downloads" và "Parts of DeckStudio"). Mỗi dòng có công tắc, mô tả, trạng thái.
  Webcam và Microphone có thêm **Install** / **Remove**. Hai dòng mở rộng được:
  - **OBS:** bật kết nối, địa chỉ, cổng, mật khẩu, một nút **Save and connect** cho cả form, và trạng thái. Ô mật khẩu để trống là
    giữ mật khẩu cũ; có nút **Clear password** riêng.
  - **Weather:** thành phố.
- **Notifications:** cảnh báo pin điện thoại, hai mức. Nhắc hẹn nằm ở To-dos.
- **About:** phiên bản, cổng, thư mục cấu hình.

Chỗ khác cần tới thì dẫn tới đúng dòng, không lặp lại form:

- Ô chỉnh widget Weather hiện tên thành phố và nút **Change** mở **Settings → Weather**. Bản nháp vẫn còn khi quay lại.
- Ô chỉnh nút dùng OBS hiện trạng thái kết nối và nút **OBS settings** khi chưa nối.

Dòng âm lượng/loa/micro của máy tính ở đầu trang Buttons bỏ đi (đề xuất): nút tương ứng trên điện thoại đã hiện trạng thái đó.

## 9. Không được mất

| Hiện nay | Sau này |
|---|---|
| Pages: kho widget, ô chỉnh, xem trước sống, mẫu trang | Phone screen |
| Buttons: hành động, mặt nút, hai trạng thái, ghi phím tắt, chạy thử, xác nhận lệnh, cây thư mục, bộ nút chính | Phone screen: ô chỉnh nút, ô chỉnh lưới, menu Button sets |
| OBS: form, thử kết nối, cảnh báo file hỏng và mật khẩu lưu dự phòng | Settings → Features → OBS |
| Planner: việc, nhắc hẹn / thành phố | To-dos / Settings → Weather |
| Devices: app, ghép, địa chỉ, danh sách / pin | Phones / Settings → Notifications |
| Phone audio, Webcam, Microphone: mọi nút và cài đặt | Phones |
| Plugins, General | Settings |

Hai chỗ cố ý đổi hành vi: **Test** của OBS được thay bằng **Save and connect**, vì nó báo kết quả nối ngay; và không xoá được bộ nút
đang có chỗ dùng (mục 5.2).

## 10. Từ ngữ

| Đang dùng | Đổi thành |
|---|---|
| Face / Glyph / Built-in | Icon / Text / Icons |
| Mode: Tap / Hold | Press: Tap / Hold |
| State | When it is on |
| Play into | Send the sound to |
| Revoke | Unpair |
| Shown | Show on phone |
| Parts of DeckStudio, Downloads | Features |

## 11. Thứ tự làm

Mỗi bước là một nhánh riêng, dùng được ngay, người dùng thử trên điện thoại thật rồi mới sang bước sau.

1. **Sửa nhỏ:** hỏi lại khi **Clear**; danh sách máy đã ghép lên đầu Devices; OBS xuống cuối trang Buttons; bỏ mô tả lặp; đổi từ ngữ
   (mục 10).
2. **Phones, To-dos, Settings** (mục 6–8). Pages và Buttons còn nguyên, nên tạm thời thanh bên có 5 mục.
3. **Phone screen** (mục 5), gồm lệnh `save_screen`. Xong thì bỏ Pages và Buttons.

**Trước bước 1:** commit rồi gộp `feature/webcam-preview` và `feature/soundstudio-link`, vì cả hai sửa các màn hình này.

## 12. Kiểm

- Logic thuần có unit test như hiện nay: nối trang với bộ nút (tạo, đổi tên, xoá, tìm chỗ dùng), lịch sử chung, tình trạng từng dòng
  điện thoại.
- `save_screen` có test ở Rust: một bên sai thì không ghi gì; chỉ đổi panel thì không đẩy lại layout nút.
- Dữ liệu mẫu (`pnpm dev`) có đủ: máy đang nối và không nối, plugin chưa cài, lỗi, bộ nút dùng ở hai trang, bộ nút không ở trang nào,
  lưới đi theo bộ nút chính, lưới bắt đầu từ một thư mục.
- Mở app với `panel.json` và `deck.json` của bản 0.0.6, không sửa gì: không hiện "chưa lưu", và hai file không đổi.
- Xem bằng mắt ở 900×600, 1280×800 và 2048×1152, và thử hết mục 9 trên điện thoại thật.

## 13. Để người làm quyết định

Cách chia component, dùng pointer hay kéo-thả của trình duyệt, biểu tượng cụ thể, khoảng cách và chuyển động, miễn theo bộ kiểu
đang có.
