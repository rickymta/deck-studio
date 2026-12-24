# Kết quả kiểm thử trang widget đợt 1 (2026-12-24)

Nhánh `feature/quandh/widget_pages` (các task code đã xong; số liệu dưới đây lấy ở `de1e989`, sau lượt sửa của review cuối).
Phần dưới do Claude chạy trên máy dev; các mục ở "Việc còn lại cho người dùng" cần thiết bị hoặc app thật nên **chưa kiểm**.

## 1. Môi trường

| Mục | Giá trị |
|---|---|
| Máy dev | Windows 11 |
| Rust / Node / JDK | rustc 1.96.1, Node 24, JDK 21 |
| Điện thoại / emulator | **Không có**: máy không có system image Android và không có thiết bị |
| Giao diện máy tính | Trình duyệt Chromium ở chế độ demo (`pnpm dev`, `http://localhost:1460`) cho các ca 1–5 |
| App desktop thật | `pnpm tauri dev` trên Windows 11 (WebView2) với `DECKSTUDIO_CONFIG_DIR` trỏ vào thư mục tạm và `DECKSTUDIO_PORT=8797`; gọi lệnh thật của app qua giao thức DevTools của WebView2, **không** bấm chuột trong cửa sổ (ca 14, 16, 19) |

## 2. Build / test tự động — PASS

| Lệnh | Kết quả |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings -A clippy::nonminimal_bool -A clippy::needless_range_loop` | PASS. Không có hai cờ `-A` thì clippy 1.96.1 báo lỗi ở ba dòng có từ trước đợt này (`dispatcher.rs`, `server.rs`, `examples/crop_icon_tiles.rs`) |
| `cargo test --workspace` | PASS (569 test, 0 lỗi, 7 bỏ qua) |
| `pnpm lint` / `pnpm test` / `pnpm build` | PASS (vitest 190/190) |
| `./gradlew test lint assembleDebug` (trong `android/`) | PASS (`BUILD SUCCESSFUL`; 318 unit test, 0 lỗi; lint 0 lỗi, 6 cảnh báo, không cái nào ở file mới) |

Test thỉnh thoảng lỗi khi máy đang tải nặng: `live_state::state_bursts_are_coalesced` (`crates/deckstudio-core/tests/server.rs`);
chạy riêng thì qua.

## 3. Kiểm tay

Ca 1–5: giao diện máy tính ở chế độ demo, cỡ 1280×800 và 1440×900. Ca 6: đọc thẳng phiên media của Windows. Ca 14, 16, 19:
app desktop thật chạy cô lập (xem mục 1); thư mục cấu hình thật `%APPDATA%\DeckStudio` được kiểm lại sau khi chạy và không đổi.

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
| 14 | Nâng cấp từ v0.0.3 có `dashboard.json`: `panel.json` tạo theo thứ tự slide đang lưu, Home ở đầu | PASS trên app thật chạy cô lập: `dashboard.json` có slide `agenda` bật, `details` tắt, `deck` bật → `panel.json` gồm Home (bật), Planner (bật), System (tắt), Deck (bật). NOT RUN trên một bản v0.0.3 đã cài thật |
| 15 | App điện thoại cũ (v0.0.3) với agent mới vẫn hiện 3 slide | NOT RUN — không có điện thoại/emulator |
| 16 | Cửa sổ Tauri thật (WebView2): app chạy bằng dữ liệu thật (không có viên "Demo data"); `get_panel`, `widget_catalog` (14), `panel_templates` (5) trả đúng; `save_panel` ghi `panel.json` và đọc lại đúng; panel có hai widget chồng nhau bị từ chối với thông báo "page `home`: widget `home-weather` overlaps widget `home-clock`"; xem trước sống khi không có điện thoại (tên máy, CPU/RAM, tiến trình thật); `server_info` trả đúng thư mục cấu hình đang dùng; ảnh chụp trình chỉnh trang với dữ liệu thật | PASS (gọi lệnh thật qua DevTools) |
| 16b | Cũng trong cửa sổ thật, bằng chuột/bàn phím: kéo đổi thứ tự trang, mũi tên ở ô số trong bảng widget, bấm nút Save/Revert, dòng phiên bản và thư mục cấu hình ở General | NOT RUN — không thao tác chuột trong cửa sổ thật |
| 17 | `pnpm tauri dev` với trình phát nhạc thật: phiên media Windows → agent → điện thoại/xem trước | NOT RUN đầu-cuối. Đã thấy trên app thật: không có gì đang phát thì xem trước hiện "Nothing playing"; chưa thử lúc có nhạc |
| 18 | macOS và Linux (kể cả WebKit trên macOS) | NOT RUN — chưa biên dịch hay chạy gì ở đó |
| 19 | Đóng cửa sổ xuống khay thì thôi lấy dữ liệu xem trước: giao diện không gọi `preview_data` nữa (0 lần trong 7 giây) và lệnh `preview_data` trả `procs: null` (agent không lấy mẫu tiến trình, không gia hạn "đang xem trước") | PASS trên app thật. NOT RUN: thu nhỏ cửa sổ, và mở lại từ khay (dữ liệu phải làm mới ngay) |

## 4. Việc còn lại cho người dùng

1. **Điện thoại thật**: các ca 7–13 và 15.
2. **App desktop thật trên Windows**: ca 16b, 17, phần còn lại của ca 19, và ca 14 trên một bản v0.0.3 đã cài thật.
3. **macOS / Linux**: build và chạy (ca 18). Thông tin bài hát chỉ có trên Windows theo thiết kế; phím media chưa hỗ trợ
   trên macOS.

## 5. Nhận xét

- Top processes trên Windows: danh sách đầu tiên sau khi đăng ký hiện 0 % cho mọi tiến trình, và số CPU của `sysinfo` ở
  lần đọc thứ hai chỉ là xấp xỉ.
- Bìa bài hát: agent chỉ đọc lại bìa khi tên bài/nghệ sĩ/album/ứng dụng đổi. Nếu trình phát công bố tên bài mới trước khi đổi
  bìa (hay gặp ở trình duyệt), bìa cũ có thể đứng nguyên cả bài. Chưa thấy xảy ra; cần thử với trình phát trong trình duyệt.
- `DECKSTUDIO_CONFIG_DIR` không tách mật khẩu OBS: mật khẩu nằm trong kho bí mật của hệ điều hành dưới một tên cố định, nên
  hai agent dùng chung; đừng lưu hay xoá mật khẩu OBS khi chạy thử cô lập.
- So với slide Lịch & việc cũ: bỏ mũi tên chuyển tháng và màu cuối tuần. Giữ lại: dòng báo thời tiết cũ (quá 3 giờ),
  ngày theo ngôn ngữ máy trên điện thoại, dòng ghi chú của việc (ở danh sách hẹp hơn 6 cột và cao từ 4 hàng).

## 6. Góp ý nhỏ đã hoãn

Các lượt review từng task và review toàn nhánh ghi lại những điểm nhỏ dưới đây. Reviewer cuối xếp tất cả vào loại "để sau
được", không điểm nào chặn việc gộp nhánh.

**Agent (Rust)**

- `panel.rs`: nhãn múi giờ chỉ toàn dấu cách vẫn qua kiểm tra; khoá lạ nằm cạnh `options` của widget bị bỏ qua im lặng;
  thông báo lỗi ghi cứng các giới hạn thay vì lấy từ hằng số; file dài 751 dòng (nên tách phần kiểm tra).
- `panel_store.rs`: panel tạo lần đầu mà không hợp lệ bị báo là "hỏng" kèm đường dẫn file chưa tồn tại; phần đọc/ghi lặp lại
  `deck_store.rs`. `panel_load_message` lặp lại `obs_load_message`.
- `mediaCmd`: mỗi lệnh chạy một tác vụ riêng, không giới hạn số lượng và không giữ thứ tự. `{"none": false}` vẫn được đọc là
  "không có bài". Giới hạn 10 dòng của `procs` chỉ nằm trong chú thích.
- Top processes: lần đẩy đầu tiên sau khi đăng ký toàn 0 %.
- Media: vị trí phát giả định tốc độ 1×; bìa có thể đứng nguyên cả bài (mục 5).
- Thiếu test trực tiếp cho vòng lặp của bộ lấy mẫu, vòng lặp media và `preview_snapshot`; vòng ngủ của media lặp lại của bộ
  lấy mẫu.
- README chưa nói `DECKSTUDIO_CONFIG_DIR` dạng đường dẫn tương đối được tính từ thư mục đang chạy.

**Giao diện máy tính (React)**

- Trình chỉnh nút chuyển sang bố cục 3 cột từ 1280 px, nên màn 1920 px ở mức phóng 125 % mở ra dạng xếp chồng.
- Nút Revoke/Delete bước đầu dùng cùng kiểu đỏ với bước xác nhận. "No network address found." hiện cả khi agent lỗi khởi động.
- Trình chỉnh trang: ngón thứ hai trên màn cảm ứng có thể làm hỏng thao tác kéo; thông báo lỗi lưu biến mất sau bất kỳ chỉnh
  sửa nào; hộp thoại vẫn đóng khi nhấn ở nền rồi nhả bên trong; vùng khung điện thoại chưa chặn bôi đen chữ;
  `PagesSection.tsx` dài 332 dòng.
- Dữ liệu mẫu của chế độ demo là bản chép tay từ `panel.rs`, chưa có kiểm tra lệch; lớp demo vẫn nằm trong gói bản phát hành
  (chỉ tắt lúc chạy).
- Vài hàm nhỏ bị lặp (`percent`, `two`); màu chấm trạng thái của đồng hồ ghi cứng; `pageFromTemplate` chưa chặn 24 widget.
- README: một dòng quá dài; dòng trạng thái đầu file chưa dẫn tới bản thiết kế trang widget.

**Android**

- Mỗi giây widget đồng hồ, thời tiết, lịch và media vẫn làm lại việc không cần thiết (tạo `SimpleDateFormat`, dựng lại mô hình,
  dựng lại shader của bìa), kể cả ở trang đang ẩn.
- Cắt chữ dài có thể cắt đôi một emoji. Dòng "updated N h ago" co còn khoảng 5 dp ở widget thời tiết 3×3 trên máy 640×320 dp.
- Vùng chạm của nút media lấn lên thanh tiến độ. Quy tắc "chưa gửi được thì chưa đánh dấu" của To-do chưa có test.
- Đồng hồ thế giới: múi giờ mà dữ liệu múi giờ của máy cũ không có (ví dụ `Europe/Kyiv`) hiện "—" trên điện thoại trong khi
  bản xem trước hiện giờ.

