# Kết quả kiểm thử bộ hành động mở rộng (2026-12-22)

Nhánh `feature/quandh/actions_pack` (Task 1–6 đã xong; HEAD trước tài liệu này `97f4f6a`).
Phần dưới do Claude chạy trên máy dev; các mục ở "Việc còn lại cho người dùng" cần Windows/thiết bị thật nên **chưa kiểm**.

## 1. Môi trường

| Mục | Giá trị |
|---|---|
| Máy dev | macOS (Darwin 25.6, Apple Silicon `Apple M1 Max`) — không phải Windows |
| Rust / Node / pnpm | rustc 1.100.0, pnpm 9.15, JDK 21, Gradle 9.9.4 |
| Emulator | AVD `deck36`, Android 16 (API 36), `-port 5556 -no-window -no-audio` (serial `emulator-5556`; `emulator-5554` của người dùng không đụng tới, mọi lệnh adb đều có `-s emulator-5556`), APK debug build từ `android/`, `pm clear` trước khi ghép nối |
| Agent | **Không phải app Tauri thật.** Harness tạm ngoài repo (dự án Cargo riêng trỏ tới các crate bằng đường dẫn, không commit): `serve` + `AgentState` thật ở `0.0.0.0:8788` (cổng 8787 của app đang chạy không bị đụng), `LiveHub`, `Timers` thật (đồng hồ hệ thống, ticker 1 s), **`ProcessRunner` thật** chạy `crates/deckstudio-core/examples/argv_echo`, `PairingManager`/`DeviceStore` thật. Giả: `PowerControl` (chỉ ghi log `FAKEPOWER`), `BrightnessControl` (không khả dụng), `InputBackend`, `Launcher`, âm thanh, OBS; số liệu `monitor` do harness đẩy thẳng vào `hub.update_monitor` (CPU 10 → 55 %) thay cho sampler; slide thông số dùng `SystemSource` thật của máy dev |
| Deck thử | 1 trang 2×3: `cpu` (monitor CPU), `ram` (monitor RAM, 40 % cố định), `pomo` (timer 1 phút), `power` (Sleep, mode `confirm`), `cmdok` (command `argv_echo` với args `["a b", "\"q\" & |", "é✓"]`, đã `confirmed` bằng `command_hash`), `cmdno` (cùng lệnh, `confirmed` rỗng) |
| Kết nối | App trong emulator → `10.0.2.2:8788`; ghép nối bằng "Pair with link"; chạm/giữ bằng `adb shell input` |

## 2. Build / test tự động — PASS

| Lệnh | Kết quả |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace --no-fail-fast` | PASS (489 test, 0 lỗi; các test `ignored` không tính) |
| `pnpm install --frozen-lockfile` / `pnpm lint` / `pnpm test` / `pnpm build` | PASS (vitest 128/128, 4 file) |
| `./gradlew test lint assembleDebug` (trong `android/`) | PASS (`BUILD SUCCESSFUL`; lần chạy cuối các task đã up-to-date do build trước đó, không có lỗi) |
| `cargo check --target x86_64-pc-windows-msvc -p deckstudio-core` | PASS (chỉ biên dịch, **không chạy**) |

## 3. Emulator đầu-cuối

Bằng chứng (không commit): `.superpowers/sdd/2026-12-22-deckstudio-actions-pack/e2e/` — `harness-redacted.log` (log harness,
bí mật ghép nối đã che: `FAKEPOWER` = lần gọi nguồn giả, `RUNNER` = đầu ra lần chạy cuối của `ProcessRunner`, `TIMER` = hết giờ,
`HARNESS` = thao tác của harness) và ảnh `*.png` chụp bằng `adb -s emulator-5556 exec-out screencap -p`.

| # | Kiểm tra | Kết quả | Bằng chứng |
|---|---|---|---|
| 1 | Nút `monitor` đổi số theo số liệu | PASS | `c1a-deck-cpu10.png`: nút "CPU 10%"; harness đẩy `cpu 55` → `c1b-deck-cpu55.png`: "CPU 55%" (trong 3 s); nút RAM giữ "RAM 40%" |
| 2 | Pomodoro 1 phút đếm ngược trên điện thoại | PASS | `c2a-pomo-start.png` "00:59" ngay sau khi chạm (viền sáng = đang chạy); `c2b`/`c2c`: giảm đều (00:31 sau ~30 s, 00:18 và 00:08 ở các ảnh sau); hết giờ: log `TIMER finished id=pomo` (nơi app thật gọi thông báo "Pomodoro finished") |
| 3 | `power` giả: giữ ngắn không chạy, giữ đủ thì chạy | PASS | `input swipe x y x y 500` (giữ 0,5 s) → không có dòng `FAKEPOWER` (`c3a-power-short.png`); giữ 2,2 s → đúng **một** `FAKEPOWER called op=Sleep` (`c3c-power-long.png`); `c3b-power-ring-mid.png`: vòng tiến trình vàng đang chạy khi giữ ~0,9 s |
| 4 | `command` | PASS | Chạm `cmdno` (chưa xác nhận): không có dòng `RUNNER` nào cho nó, tiến trình không chạy. Chạm `cmdok` (đã xác nhận): `RUNNER last_output cmdok: exit=0 lines=["[\"a b\",\"\\\"q\\\" & |\",\"é✓\"]"]` — chuỗi có khoảng trắng, `"`, `&`, `|`, Unicode đến `argv_echo` nguyên vẹn thành 3 argv, không qua shell |
| 5 | Ô pin điện thoại trên slide thông số | PASS | `01-paired.png`: ô "100%" + tia sét (xanh) ở góc phải thẻ GPU ngay khi ghép nối; `dumpsys battery set level 15` → `c5a`: "15%" màu vàng; `set ac 1` → `c5b`: "15%" vàng có tia sét; `dumpsys battery reset` → `c5c`: về 100 %. Agent nhận `Battery { pct: 15 }` (log `AGENT EVENT Battery`) |

Ghi chú:

- Trong ca 5, `dumpsys battery unplug` rồi `set level 15` vẫn hiện tia sét ở ảnh `c5a`: trình giả lập báo trạng thái sạc theo cách
  riêng, nên ca không phân biệt được "đang sạc" với "không sạc"; màu theo mức pin (vàng ở 15 %) đúng.
- Ghép nối lần đầu hiện hộp xin quyền thông báo (bấm "Don't allow", không ảnh hưởng ca nào).
- Vòng giữ của `power` chạy thật trên điện thoại, nhưng ngưỡng 1500 ms do agent đo bằng thời điểm nhận tin; ca 3 xác nhận cả hai đầu
  (0,5 s không chạy; 2,2 s chạy), không đo sát ngưỡng (các test `dispatcher`/`server` đã đo sát ngưỡng).
- Thông báo desktop "Pomodoro finished" và nút nhấp nháy 5 lần cuối giờ không chụp được: harness chỉ ghi log `TIMER finished`; ảnh
  `c2d-pomo-done.png` là khung sau khi hết giờ.

## 4. Việc còn lại cho người dùng

Chưa kiểm (NOT RUN):

1. **Tắt / ngủ / khởi động lại máy thật**: harness dùng `PowerControl` giả; lệnh thật (`rundll32`/`shutdown` trên Windows, `pmset`/`osascript` trên macOS; Linux không hỗ trợ)
   chỉ được kiểm bằng test về tham số cố định.
2. **Độ sáng thật trên Windows**: `SystemBrightness` (PowerShell + WMI `WmiMonitorBrightness`) chỉ được biên dịch cho Windows,
   chưa chạy; nhiều màn hình ngoài không hỗ trợ WMI (nút sẽ mờ).
3. **Phím tắt thật của từng app họp** (Zoom, Teams, Meet, Lark, Zalo): các mẫu Meeting gửi tổ hợp phím, chưa thử trong app thật.
4. **Điện thoại thật** (Wi-Fi, vòng giữ trên màn cảm ứng thật, API 21, đọc pin thật).
5. **UI desktop trên app thật**: form `command` (cảnh báo, nút Confirm, hiển thị "đang chạy"), form `power` (mode `confirm`), nhóm mẫu
   System/Meeting/Window/Dev, thông báo desktop "Pomodoro finished" — harness thay cho app Tauri; chỉ có test vitest và build.
6. **`command` thật dài hơi**: giới hạn 10 phút, lệnh `.bat`/`.cmd` trên Windows, lệnh có `cwd`.

## 5. Nhận xét

- Không phát hiện lỗi sản phẩm trong năm ca.
