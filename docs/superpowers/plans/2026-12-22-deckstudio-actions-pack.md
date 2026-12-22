# DeckStudio bộ icon và hành động mở rộng — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Thêm 48 icon, 5 hành động mới (`command`, `power`, `monitor`, `timer`, `brightness`), mode `confirm`, các mẫu System/Meeting/Window/Dev và ô pin điện thoại trên slide thông số. Sau đó phát hành v0.0.2 cùng 32 icon đã cắt ở đợt trước.

**Architecture:**
- Hành động mới là các biến thể `ActionDef`, chạy trong dispatcher (`spawn_blocking`).
- Trạng thái sống được đẩy qua `LiveHub` → `state`, như OBS/âm thanh:
  - `monitor` lấy từ luồng thông số đã có;
  - `timer` lấy từ bảng hẹn giờ của agent;
  - `command` lấy cờ "đang chạy".
- Mode `confirm`: agent tự kiểm thời gian giữ nút; điện thoại vẽ vòng tiến trình.

**Tech Stack:** Rust (std::process, không shell), React/vitest, Kotlin Canvas, `tauri-plugin-notification` (đã có từ bản nhắc todo).

**Spec:** [docs/superpowers/specs/2026-12-22-deckstudio-actions-pack-design.md](../specs/2026-12-22-deckstudio-actions-pack-design.md)

## Global Constraints

- Mọi ràng buộc cũ vẫn giữ:
  - `rust-version 1.90` (mọi crate mới phải thoả);
  - `unsafe` chỉ trong `deckstudio-audio`;
  - clippy `-D warnings`;
  - `PROTOCOL_VERSION = 2`;
  - minSdk 21, không AndroidX;
  - Windows là chính;
  - chuỗi giao diện bằng tiếng Anh.
- **Không có shell:**
  - `command` chạy `program` với `args` tách riêng;
  - `power` và `brightness` dùng tham số cố định trong code;
  - điện thoại không bao giờ gửi tên chương trình hay tham số.
- **Xác nhận `command`:**
  - deck lưu `confirmed: Option<String>` = hex SHA-256 của chuỗi JSON chuẩn `[program, args, cwd]`;
  - `confirmed` không khớp thì không chạy, ghi log, điện thoại nhận lỗi chung;
  - chỉ app desktop đặt được `confirmed` (lệnh `confirm_command`).
- **Mode `confirm`:**
  - `power` ⇔ `confirm`, validate cả hai chiều ở Rust và TS;
  - agent chỉ chạy khi `release − press ≥ 1500 ms`, đo bằng `Instant` của agent.
- **Định dạng nhãn `monitor`:** `CPU 37%`, `RAM 62%`, `GPU 12%` / `GPU —`, `↓2.1 ↑0.3 Mbps`. Chỉ đẩy khi trang đang hiện, tối đa 1 lần / 2 s.
- **`timer`:**
  - `minutes` 1–180;
  - trạng thái theo nút, nằm ở agent;
  - nhãn `mm:ss`, cập nhật 1 lần / s;
  - hết giờ: thông báo desktop "Pomodoro finished", nút nhấp nháy 5 lần rồi về idle.
- **`brightness`:**
  - chỉ Windows, bước ±10;
  - chạy `powershell.exe -NoProfile -NonInteractive -Command <chuỗi cố định>` qua WMI `WmiMonitorBrightness` / `WmiMonitorBrightnessMethods`;
  - lỗi hoặc không hỗ trợ thì `unavailable`.
- **Commit:**
  - message kiểu conventional tiếng Việt;
  - stage file tường minh;
  - không commit `.superpowers/` hay `android/.kotlin/sessions/*.salive`;
  - implementer dùng trailer `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`.
- **Môi trường:**
  - không đụng emulator-5554 và cổng 8787;
  - thử bằng cổng 8788 và `deck36` cổng 5556; kiểm `adb devices` trước, vì phiên khác cũng có thể dùng `deck36`.

## Review Focus

1. **`command` có chuỗi lạ** (khoảng trắng, dấu `"`, `&`, `|`, Unicode trong `args`) → được truyền nguyên vẹn làm một argv, không qua shell. Test ở Task 3: chương trình in ra argv.
2. **Sửa `command` sau khi đã xác nhận** (đổi một `arg`) → hash không khớp, nút không chạy cho tới khi xác nhận lại. Test ở Task 2 (validate/hash) và Task 3 (dispatcher).
3. **Giữ nút `power` rồi trượt ngón ra ngoài, hoặc mạng gửi `release` trễ** → không chạy khi `cancel`. Agent đo thời gian bằng đồng hồ của mình. Test ở Task 3.
4. **Pomodoro khi phiên ngắt rồi nối lại, hoặc nhiều điện thoại cùng xem** → mọi phiên thấy cùng `mm:ss`, không chạy hai đồng hồ. Test ở Task 3.
5. **Máy không có GPU hoặc NVML** → nút GPU hiện `GPU —`, không sập. Test ở Task 3.

---

### Task 1: 48 icon mới

**Files:**
- Modify: `crates/deckstudio-core/examples/crop_icon_tiles.rs` (thêm 4 tấm `system`, `meeting`, `window`, `dev`, mỗi tấm 4×3 ô).
- Modify: `crates/deckstudio-core/src/icon_store.rs` (BUILTIN), `tests/icon_store.rs`.
- Create: `assets/icons/<48 tên>.png`.

Tên theo spec §4.1, thứ tự hàng từ trái sang phải.

- [ ] Chạy công cụ cắt, kiểm số ô (12 ô mỗi tấm). Xem contact sheet bằng mắt; sửa đến khi mọi ô sạch.
- [ ] Đăng ký 48 tên mới vào BUILTIN (theo thứ tự chữ cái); test REQUIRED có đủ tên.
- [ ] Đủ bộ kiểm tra Rust → commit `feat(icons): 48 icon hệ thống, họp, cửa sổ, dev`.

### Task 2: Mô hình — hành động và mode mới

**Files:**
- Modify: `crates/deckstudio-core/src/{deck.rs, protocol.rs, keys.rs}`.
- Modify: fixtures. Android đỏ cho tới Task 6 nếu số lượng fixture đổi.
- Tests: `tests/deck.rs`, `tests/keys.rs`.

**Interfaces — Produces:**
```rust
ActionDef::Command { program: String, args: Vec<String>, cwd: Option<String>, confirmed: Option<String> }
ActionDef::Power { op: PowerOp }            // sleep | restart | shutdown
ActionDef::Monitor { metric: Metric }       // cpu | ram | gpu | net
ActionDef::Timer { minutes: u16 }           // 1..=180
ActionDef::Brightness { op: BrightnessOp }  // up | down
ButtonMode::Confirm                         // "confirm" (deck + wire)
pub fn command_hash(program: &str, args: &[String], cwd: Option<&str>) -> String  // hex sha256 of serde_json::to_string(&(program, args, cwd))
```

- **Validate:**
  - `command`: `program` không rỗng;
  - `timer`: 1–180;
  - `confirm` ⇔ `power`.
- **`command` chưa xác nhận vẫn lưu được** (desktop nhắc xác nhận). Chặn chỉ khi chạy.
- **Phím `grave`** (`` ` ``) thêm vào parser nếu chưa có.

- [ ] **Test:**
  - `new_actions_round_trip`;
  - `power_requires_confirm_mode_and_back`;
  - `timer_minutes_range`;
  - `command_hash_is_stable_and_changes_with_args`;
  - `grave_key_parses`.
- [ ] Đủ bộ kiểm tra Rust → commit `feat(core): hành động command/power/monitor/timer/brightness và mode confirm`.

### Task 3: Agent — chạy hành động mới và trạng thái sống

**Files:**
- Create: `crates/deckstudio-core/src/{runner.rs, timers.rs, monitor.rs}`.
- Modify: `dispatcher.rs`, `live.rs` (thêm `LiveSnapshot.monitor`, `.timers`, `.running`), `server/session.rs`, `server.rs`, `src-tauri/src/lib.rs`.
- Tests: `tests/{runner.rs, timers.rs, dispatcher.rs, server.rs}`.

**Interfaces — Produces:**
- **`CommandRunner`** (trait để giả lập), `fn start(&self, button_id, program, args, cwd) -> Result<(), String>`:
  - chạy tiến trình con, giới hạn 10 phút;
  - giữ 20 dòng cuối output trong `last_output(button_id) -> Option<(i32, Vec<String>)>`;
  - đánh dấu đang chạy qua hub.
- **`PowerControl`** (trait), `fn run(op)`: bản thật dùng lệnh cố định theo hệ điều hành.
- **`BrightnessControl`** (trait), `fn step(up: bool) -> Result<u8, String>`: Windows dùng PowerShell WMI; nơi khác trả `Unsupported`.
- **`Timers`:**
  - `fn toggle(button_id, minutes, now)`, `fn tick(now) -> Vec<Finished>`, `fn view(button_id, now) -> Option<Remaining>`;
  - đồng hồ tiêm được;
  - một task `tokio` tick 1 s, cập nhật hub, gửi thông báo desktop khi xong qua callback `on_finished`.
- **Monitor:** `fn monitor_label(metric, &StatsSnapshot) -> String` (thuần). Hub nhận snapshot thông số mới nhất từ sampler.
- **`live_view`:**
  - `monitor` → `label`;
  - `timer` → `on` + `label`;
  - `command` → `on` khi đang chạy;
  - `brightness` → `unavailable` khi không hỗ trợ.
- **`state` từ `monitor`:** giới hạn tối đa 1 lần / 2 s mỗi phiên; dùng cơ chế gộp sẵn có nhưng nới khoảng cho các nút `monitor`, hoặc lọc trước khi đẩy — implementer chọn cách gọn.
- **Dispatcher:**
  - `confirm`: ghi `Instant` khi `press`, `release` chạy chỉ khi ≥ 1500 ms, `cancel` thì xoá;
  - `command`: kiểm hash trước khi chạy;
  - lỗi: ghi log và gửi điện thoại lỗi chung.

- [ ] **Test:**
  - `command_args_are_passed_verbatim_without_shell` — chạy chính test binary hoặc một example in argv;
  - `unconfirmed_command_does_not_run`;
  - `edited_command_needs_reconfirm`;
  - `command_running_marks_button_on`;
  - `command_timeout_kills`, với giới hạn rút ngắn tiêm vào;
  - `power_short_press_does_nothing`;
  - `power_cancel_does_nothing`;
  - `power_long_press_runs` (bản giả);
  - `timer_counts_down_and_finishes` (đồng hồ giả);
  - `timer_shared_across_sessions`;
  - `monitor_labels` (gồm không có GPU, định dạng mạng);
  - `monitor_state_rate_limited`;
  - `brightness_unsupported_marks_unavailable`.
- [ ] Nối vào app (src-tauri): runner, power, brightness thật; `Timers` với `on_finished` gửi thông báo; truyền snapshot thông số vào hub.
- [ ] Đủ bộ kiểm tra Rust và build desktop → commit `feat(core): chạy command/power/brightness, pomodoro và nút theo dõi`.

### Task 4: Desktop — lệnh và mẫu

**Files:**
- Modify: `assets/presets.json`, `presets.rs`, `src-tauri/src/deck_cmd.rs`.
- Tests: `presets.rs`, `deck_cmd` tests.

**Interfaces — Produces:**
- `confirm_command({buttonId}) -> deck mới với confirmed = hash`. Nút chưa lưu thì báo lỗi; desktop gọi sau khi lưu.
- `command_output({buttonId}) -> {exitCode, lines} | null`.
- `list_presets`:
  - thêm nhóm `system | meeting | window | dev`;
  - thêm trường `app` (`teams | zoom | meet | lark | zalo | null`) cho nhóm meeting;
  - mẫu `command` / `timer` / `monitor` / `power` / `brightness` đúng spec §4.3.
- `run_action` cho hành động mới. `power` từ desktop cũng phải qua nút "Hold to run" ở UI, không có đường tắt.

**Mẫu:** đúng bảng §4.3.
- Phím tắt Windows/macOS ghi đúng như bảng.
- Mẫu "ẩn" trên macOS thì không có bản macOS.
- Mẫu rỗng được phép: DND, Smart light, Lock aspect, Blur background, Reactions, Schedule call, Push-to-talk, nhóm Zalo, Git (thiếu `cwd`).

- [ ] **Test:**
  - mẫu hợp lệ trên từng hệ điều hành (điền giá trị giả cho mẫu rỗng);
  - danh sách mẫu rỗng cho phép;
  - meeting có `app`;
  - brightness ẩn trên macOS;
  - `confirm_command` đặt đúng hash.
- [ ] Đủ bộ kiểm tra → commit `feat(desktop): mẫu System/Meeting/Window/Dev, xác nhận và xem kết quả command`.

### Task 5: Desktop UI

**Files:** `src/lib/{deck.ts, deckApi.ts}` (+ test), `src/components/buttons/{PresetLibrary, ActionForm, Inspector, StateEditor}.tsx`.

- **Thư viện mẫu:** 6 tab (Office, Stream, System, Meeting, Window, Dev). Tab Meeting có bộ chọn app.
- **Form theo từng hành động:**
  - `command`: `program` (chọn file hoặc gõ), `args` mỗi dòng một mục, `cwd` (chọn thư mục).
  - Cảnh báo `role="alert"` và nút "Allow this command" khi `confirmed` không khớp hash tính ở client. Hàm `commandHash` trong TS phải cho đúng kết quả như Rust: test bằng vector cố định lấy từ Rust.
  - Ô "Last run" hiện mã thoát và output.
  - `power`: chọn `op`; mode khoá ở `confirm`; Run cần giữ nút 1,5 s.
  - `monitor`: chọn chỉ số.
  - `timer`: số phút.
  - `brightness`: chọn `op`; trên macOS ghi "Not supported on this OS".
- **`validateDeck`:** cùng luật với Task 2.

- [ ] **Test:**
  - `commandHash` khớp vector Rust;
  - `confirm` ⇔ `power`;
  - `timer` trong khoảng;
  - lọc mẫu meeting theo app.
- [ ] `pnpm lint && pnpm test && pnpm build` → commit `feat(ui): tab mẫu mới, form command/power/monitor/timer/brightness`.

### Task 6: Android — mode confirm và pin trên slide thông số

**Files:**
- Modify: `protocol/Messages.kt`, `ui/{TouchTracker, DeckGridView}.kt`, `slides/DetailsSlide.kt`, `DeckActivity.kt`.
- Tests: `FixturesTest`, `TouchTrackerTest`, test mới `BatteryChipTest`.

- **Mode `confirm`:**
  - `ButtonMode` có `confirm`;
  - khi chạm, gửi `press` ngay và vẽ vòng tiến trình 1,5 s quanh ô;
  - nhả trước 1,5 s thì gửi `cancel` (không gửi `release`);
  - đủ thời gian thì vòng đầy và rung ngắn; khi nhả thì gửi `release`;
  - vuốt slide bị chặn trong lúc giữ.
- **Ô pin trên Details:**
  - đặt ở góc trên phải;
  - gồm icon pin, `%`, tia sét khi sạc;
  - màu theo `DashTheme`: xanh khi ≥ 20, vàng khi 10–19, đỏ khi < 10;
  - dữ liệu lấy từ `ACTION_BATTERY_CHANGED` đã có, logic chọn màu và chữ là hàm thuần.

- [ ] **Test:**
  - `confirmShortPressSendsCancel`;
  - `confirmLongPressSendsRelease`;
  - `BatteryChipTest` (ngưỡng, chữ, khi sạc);
  - `FixturesTest` xanh.
- [ ] `./gradlew test lint assembleDebug` → commit `feat(android): nút giữ để xác nhận, pin điện thoại trên slide thông số`.

### Task 7: E2E, tài liệu

- [ ] Đủ bộ kiểm tra cả ba phía.
- [ ] Harness tạm, không commit: cổng 8788, `deck36` cổng 5556 (kiểm `adb devices` trước). Các ca:
  1. nút `monitor` CPU đổi số;
  2. Pomodoro 1 phút đếm ngược trên điện thoại;
  3. `power` (bản giả): giữ ngắn không chạy, giữ đủ thì chạy;
  4. `command` đã xác nhận chạy một chương trình vô hại (in argv), còn bản chưa xác nhận thì không chạy;
  5. ô pin hiện trên slide thông số. Đổi pin giả bằng `adb shell dumpsys battery set level 15`, sau đó `dumpsys battery reset`.
- [ ] Tài liệu kiểm thử `docs/verification/2026-12-22-actions-pack.md`. Ghi NOT RUN:
  - tắt hoặc ngủ máy thật;
  - độ sáng thật trên Windows;
  - phím tắt thật của từng app họp;
  - điện thoại thật.
- [ ] Cập nhật README: hành động mới, cảnh báo `command`, mẫu.
- [ ] Commit `docs: kiểm thử và hướng dẫn bộ hành động mở rộng`.
