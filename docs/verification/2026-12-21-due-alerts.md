# Kết quả kiểm thử nhắc hạn và cảnh báo pin (2026-12-21)

Nhánh `feature/quandh/due_alerts` (Task 1–9 đã gộp, HEAD `afc9a6c`). Phần dưới do Claude chạy trên máy dev; các mục ở
"Việc còn lại cho người dùng" cần app/phần cứng thật nên **chưa kiểm**.

## 1. Môi trường

| Mục | Giá trị |
|---|---|
| Máy dev | macOS (Darwin 25.6, Apple Silicon `Apple M1 Max`) |
| Rust / Node / pnpm / JDK / Gradle | rustc 1.100.0, Node v26.8.1, pnpm 9.15.0, JDK 21, Gradle 9.9.4 |
| Emulator | AVD `deck36`, Android 16 (API 36), `-port 5556 -no-window -no-audio -no-snapshot-save` (serial `emulator-5556`; `emulator-5554` và cổng 8787 của người dùng không đụng tới, mọi lệnh adb có `-s emulator-5556`). `pm clear` trước khi ghép nối; quyền `POST_NOTIFICATIONS` thu hồi trước, bấm "Allow" ở hộp thoại hệ thống |
| Agent | **Không phải app Tauri thật.** Harness tạm `crates/deckstudio-core/examples/e2e_alerts.rs` (đã xoá, không commit), theo mẫu `docs/verification/2026-12-21-button-editor.md`: bind `0.0.0.0:8789` (8788 do phiên khác dùng), `serve` + `AgentState` thật, `DashboardStore`/`DeviceStore`/`IconStore`/`SoundStore` thật trong thư mục tạm; `InputBackend`/`Launcher`/`AudioOut` là bản giả. Một "alerts engine" viết lại đúng logic `src-tauri/src/alerts_task.rs` (30 s + khi có sự kiện `Agenda`/`Alerts`, `due_firings` + tập đã bắn trong RAM + `prune_fired`; `BatteryWatch` mỗi thiết bị khi có `AgentEvent::Battery`) và **in `NOTIFY <ms> | <title> | <body>` thay cho thông báo hệ điều hành**. Lệnh stdin: `pair`, `add <phút> <tiêu đề>` (to-do có giờ hạn = bây giờ + N phút), `today <tiêu đề>` (chỉ ngày, hạn hôm nay), `done`, `alerts todo|battery on|off`. Phần phía điện thoại là APK debug thật |
| Kết nối | App trong emulator → `10.0.2.2:8789`, ghép nối bằng "Pair with link" (dán `deckstudio://pair?…` bằng `adb shell input text`); màn hình 2400×1080 (ngang) |

## 2. Build / test tự động — PASS

| Lệnh | Kết quả |
|---|---|
| `cargo fmt --all --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` | PASS (308 test, 0 lỗi, 5 ignored) |
| `pnpm lint` / `pnpm test` / `pnpm build` | PASS (vitest 97/97, 4 file) |
| `./gradlew test lint assembleDebug` (trong `android/`) | PASS (212 test JVM, 0 lỗi; `BUILD SUCCESSFUL`) |

## 3. Emulator đầu-cuối

Bằng chứng (không commit): `.superpowers/sdd/2026-12-21-deckstudio-due-alerts/e2e/` — `harness-redacted.log` (log harness,
mốc ms Unix, bí mật ghép nối đã che), ảnh `*.png` (`screencap` ngăn thông báo), `gate-*.log`. Mốc phía điện thoại lấy từ
`dumpsys notification --noredact` (`when=` cùng đồng hồ máy với harness). Đồng hồ máy và emulator trùng nhau.

| # | Kiểm tra | Kết quả | Bằng chứng |
|---|---|---|---|
| a | To-do có giờ hạn 19:47, lead 30 → nhắc lúc 19:17 trên cả hai | PASS (điện thoại trễ ~3 phút) | Desktop `NOTIFY` 19:17:24 "Due in 30 min: Call Anna timed \| Today at 19:47". Điện thoại đăng lúc 19:20:08 "Due in 27 min: Call Anna timed" / "Today at 19:47" (`04-a-shade-lead.png`): báo thức không chính xác của `setAndAllowWhileIdle` (cửa sổ `window=+3m8s` trong `dumpsys alarm`); chữ dùng thời gian còn lại thật nên ghi 27 min. Đúng thiết kế §5.1 (không dùng exact alarm) |
| b | Thêm to-do chỉ ngày hạn hôm nay → "Due today" ngay trên cả hai | PASS | Thêm 19:12:49; `NOTIFY` desktop `Due today: Pay rent` cùng giây, điện thoại `when` trước đó (≤1 s) (`03-b-shade-due-today.png`); body rỗng (không ghi chú) |
| c | App đóng vẫn nhắc (báo thức) | PASS (điện thoại trễ ~2 phút) | Khi đang kết nối thêm to-do hạn 19:58 (điểm 19:28); bấm HOME rồi `am kill` (không dùng `force-stop` vì nó huỷ báo thức): `pidof` rỗng, harness ghi `disconnected`, `dumpsys alarm` có `ReminderReceiver origWhen=19:28:00 window=+5m42s`. Desktop `NOTIFY` 19:28:24; điện thoại đăng 19:30:18 "Due in 28 min: Closed app" khi tiến trình đã chết (receiver dựng lại tiến trình, `pidof` = 5057) (`05-c-shade-closed-app.png`). Không thực hiện đúng chuỗi "force-stop → thêm → kết nối → force-stop" của kế hoạch vì force-stop huỷ báo thức Android; xem mục 5 |
| d1 | `unplug`+`set status 3`, `level 19` → cảnh báo thứ nhất, một lần | PASS | Báo cáo 19% → desktop `NOTIFY` "Phone battery low: 19% \| Plug in sdk_gphone64_arm64 to keep the deck running." và điện thoại "Battery low: 19%" / "Plug in your phone to keep the deck running." (`07-d-shade-19.png`); `level 18` không lặp lại |
| d2 | `level 9` → cảnh báo thứ hai, một lần | PASS | Desktop `NOTIFY` "Phone battery low: 9%"; điện thoại "Battery low: 9%" (`08-d-shade-9.png`); `level 8` không lặp lại |
| d3 | `set ac 1` (+`status 2`, `level 50`) rồi `unplug`+`status 3`, `level 19` → cảnh báo thứ nhất lại | PASS | Desktop `NOTIFY` 19% lần hai; điện thoại "Battery low: 19%" (`09-d-shade-rearm.png`). Lưu ý: chỉ `unplug` mà không `set status 3` thì `dumpsys battery` vẫn báo `status: 2` (đang sạc) và app đúng khi báo `charging=true` → không có cảnh báo; xem mục 5 |
| e | Kết nối lại → không nhắc trùng | PASS | Ngắt/kết nối lại và khởi động lại tiến trình (`force-stop` + mở + Connect): số `NOTIFY` desktop giữ nguyên (7), không có nhắc hạn mới trên điện thoại (kho "đã bắn" lưu bền); desktop không báo pin lần hai dù điện thoại báo lại 19% (`BatteryWatch` giữ theo thiết bị). Ngăn thông báo vẫn chỉ 3 nhắc hạn (`09-…png`) |
| f | Tắt công tắc → không bắn | PASS | `alerts todo off` + `alerts battery off`, thêm to-do có giờ hạn 19:44 (điểm đã qua) và to-do chỉ ngày hôm nay, rồi cắm sạc → rút → 19% → 9%: số `NOTIFY` desktop vẫn 7 (chờ >30 s qua một chu kỳ), điện thoại không có thông báo mới của DeckStudio (chỉ có thông báo "9% battery left" của `systemui`) (`11-f-off.png`) |

Khởi động lại tiến trình điện thoại ở mức pin 19 % (ca e) làm điện thoại báo cục bộ "Battery low: 19%" thêm một lần (trạng thái
`warned` của điện thoại nằm trong bộ nhớ tiến trình); desktop không lặp lại. Đây là hành vi theo spec §8 (theo dõi khi `DeckActivity` sống), không coi là lỗi.

## 4. Việc còn lại cho người dùng

Chưa kiểm (NOT RUN):

1. **Thông báo thật trên macOS từ DeckStudio.app**: harness chỉ in `NOTIFY`; chưa thấy popup hệ điều hành, biểu tượng/âm, và hộp thoại xin quyền thông báo lần chạy đầu (quyền macOS gắn với bản build/ký của app — mỗi lần build lại có thể phải cấp lại); `tauri-plugin-notification` chưa chạy thật. Cần: mở app, thêm to-do hạn sau ~35 phút (lead 30), kiểm popup; cắm/rút điện thoại để thấy cảnh báo pin trên máy tính.
2. **Điện thoại thật** (Android 13+ hỏi quyền, tiết kiệm pin/Doze, độ trễ báo thức không chính xác trên máy thật, `BootReceiver` sau khi khởi động lại máy, thông báo khi màn hình khoá).
3. Cổng Windows của thông báo máy tính (`tauri-plugin-notification` trên Windows).

## 5. Nhận xét

- Không phát hiện lỗi sản phẩm. Hai điểm cần lưu ý, đều do cách kiểm thử: (1) `adb shell dumpsys battery unplug` không đổi `status`, phải thêm `set status 3` mới mô phỏng "đang xả"; (2) `am force-stop` huỷ báo thức đã hẹn (hành vi Android), nên ca (c) dùng HOME + `am kill`.
- Độ trễ 2–3 phút của điện thoại là do báo thức không chính xác (chủ ý, không có `SCHEDULE_EXACT_ALARM`); thông báo trễ ghi thời gian còn lại thật.
