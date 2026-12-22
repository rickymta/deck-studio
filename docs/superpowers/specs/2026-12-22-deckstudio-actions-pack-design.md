# DeckStudio — Bộ icon và hành động mở rộng, pin điện thoại trên slide thông số: Thiết kế

Ngày: 2026-12-22 · Trạng thái: chờ duyệt · Dựa trên: [button editor](2026-12-21-deckstudio-button-editor-design.md), [system audio](2026-12-21-deckstudio-system-audio-design.md)

## 1. Ý tưởng và lý do

Người dùng gửi thêm 4 tấm ảnh icon kiểu Stream Deck (48 icon) và muốn mỗi icon có hành động dùng được ngay:

| Nhóm | Icon |
|---|---|
| Hệ thống & theo dõi | CPU, RAM, GPU, Network, Brightness up/down, Do not disturb, Pomodoro, Smart light, Sleep, Restart, Shut down |
| Họp & gọi | Camera, Share screen, Raise hand, Leave call, Push-to-talk, Participants, Chat, Record meeting, Blur background, Reactions, Mute all, Schedule call |
| Cửa sổ & workspace | Snap left/right, Maximize, Minimize, Move to next screen, Prev/Next/New desktop, Always on top, Tile windows, Clean desktop, Lock aspect |
| Dev & coding | Terminal, Git pull/push/commit, Run/Build, Debug, Stop, Inspect/Logs, Format, Comment, Search in files, AI assistant |

Ngoài ra, slide đầu tiên (thông số máy tính) hiện thêm **pin còn lại của điện thoại**.

Tất cả được gộp với đợt icon trước (32 icon Office/Media đã cắt) rồi phát hành **v0.0.2**.

Người dùng chốt ngày 2026-12-22:

- **Git, chạy lệnh, nguồn máy: làm cả hai.**
  - Có mẫu phím tắt IDE và hành động nguồn máy cố định (giữ nút để xác nhận).
  - Có thêm hành động **Run command** do người dùng tự cấu hình.
- **Nút CPU/RAM/GPU/Network:** hiện số liệu sống trên nút.
- **App họp:** Microsoft Teams, Zoom, Google Meet, Lark, Zalo.
- **Smart light:** chỉ là icon, không có hành động mặc định.

## 2. Mục tiêu, không làm, coi là thất bại

**Mục tiêu**

- **48 icon mới** vào bộ biểu tượng có sẵn, cắt bằng cùng công cụ `crop_icon_tiles`.
- **Hành động mới:**
  - `command`;
  - `power`;
  - `monitor`;
  - `timer`;
  - `brightness` (chỉ Windows).
- **Mẫu mới**, chia 4 nhóm theo các tấm ảnh: System, Meeting (theo từng app), Window, Dev. Phím tắt theo hệ điều hành như đợt A. Mẫu nào không chạy được trên hệ điều hành hiện tại thì ẩn.
- **Pin điện thoại** trên slide thông số: phần trăm, đang sạc hay không, màu cảnh báo khi pin thấp.

**Không làm (lần này)**

- Điều khiển đèn thông minh hay thiết bị nhà thông minh: Smart light chỉ là icon.
- Bật/tắt Do not disturb thật:
  - Windows không có API hay phím tắt ổn định;
  - macOS Focus cũng không có phím tắt mặc định.
  - Mẫu DND là một mẫu phím tắt **rỗng**: người dùng tự ghi phím.
- Mẫu Zalo bấm là chạy: Zalo PC không công bố phím tắt cho cuộc gọi. Nhóm Zalo chỉ có các mẫu rỗng kèm icon, người dùng tự ghi phím nếu Zalo có.
- Độ sáng trên macOS (cần API riêng của Apple) và màn hình rời (DDC/CI).

**Coi là thất bại dù chạy được**

- Bấm nhầm một nút mà máy tắt, khởi động lại hoặc ngủ.
- `command` chạy qua shell với chuỗi lắp từ dữ liệu điện thoại gửi lên.
- `command` được cấu hình mà người dùng không được cảnh báo rằng điện thoại đã ghép nối có thể kích hoạt nó.
- Nút theo dõi làm điện thoại giật, hoặc đẩy dữ liệu khi không ai xem trang đó.
- Đồng hồ Pomodoro chạy sai sau khi đổi trang hay kết nối lại.

## 3. Ràng buộc

- Giữ mọi ràng buộc cũ:
  - `rust-version 1.90`;
  - `unsafe` chỉ trong `deckstudio-audio`;
  - `PROTOCOL_VERSION = 2`, message mới chỉ đi trong pha mã hoá;
  - minSdk 21, không AndroidX;
  - Windows là chính.
- Không thêm message giao thức mới nếu dùng lại được `state` và `layout`.
- Hành động chỉ được kích hoạt bằng nút đã cấu hình trong `deck.json`. Điện thoại không bao giờ gửi tên chương trình hay tham số.

## 4. Thiết kế

### 4.1 Icon

- Bốn tấm ảnh mới được lưu vào `assets/icon-sheets/` (`system.webp`, `meeting.webp`, `window.webp`, `dev.webp`).
- Công cụ cắt dùng lại cho cả 6 tấm, ánh xạ tên theo thứ tự hàng.
- Tên mới (kebab-case):
  - **system:** `cpu`, `ram`, `gpu`, `network`, `brightness-up`, `brightness-down`, `dnd`, `timer`, `smart-light`, `sleep`, `restart`, `shutdown`;
  - **meeting:** `camera-toggle`, `share-screen`, `raise-hand`, `leave-call`, `push-to-talk`, `participants`, `chat`, `record-meeting`, `blur-background`, `reactions`, `mute-all`, `schedule-call`;
  - **window:** `snap-left`, `snap-right`, `maximize`, `minimize`, `next-screen`, `prev-desktop`, `next-desktop`, `new-desktop`, `always-on-top`, `tile-windows`, `clean-desktop`, `lock-aspect`;
  - **dev:** `terminal`, `git-pull`, `git-push`, `git-commit`, `run-build`, `debug`, `stop`, `inspect-logs`, `format-code`, `comment-code`, `search-files`, `ai-assistant`.
- Đợt trước đã có `camera` / `camera-off` vẽ nét trắng. `camera-toggle` là icon mới, còn hai cái cũ giữ nguyên.

### 4.2 Hành động mới (`deck.json`)

**`command {program, args[], cwd?}` — Run command**

- **Cách chạy:**
  - chạy `program` với `args` tách riêng, **không qua shell**;
  - `cwd` tuỳ chọn, phải là thư mục tồn tại;
  - muốn dùng shell thì người dùng tự đặt `program` là `cmd.exe` hoặc `bash` và tự chịu.
- **Trên nút:**
  - đang chạy thì nút `on`;
  - bấm lại khi đang chạy thì không làm gì;
  - quá 10 phút thì dừng tiến trình.
- **Kết quả:**
  - mã thoát ≠ 0 thì điện thoại nhận lỗi chung ("The action failed on the computer");
  - app desktop hiện 20 dòng cuối của stdout/stderr ở lần chạy gần nhất (trong Inspector);
  - log ghi mã thoát, không ghi output.
- **Cảnh báo khi lưu:**
  - lần đầu lưu deck có `command`, app desktop hiện cảnh báo, có `role="alert"`: "Anyone with a paired phone can run this command on this computer.";
  - người dùng phải bấm xác nhận một lần cho mỗi nút `command` mới hoặc đã đổi;
  - xác nhận được lưu bằng hash của `program` + `args` + `cwd` trong `deck.json`, trường `confirmed`;
  - lệnh chưa xác nhận thì không chạy, kể cả từ điện thoại.
- **Mẫu Git:**
  - Git pull: `git pull`;
  - Git push: `git push`;
  - Git commit: `git commit -am "WIP"`, kèm ghi chú gợi ý đổi message.
  - Cả ba để trống `cwd`: người dùng phải chọn thư mục repo trước khi lưu.

**`power {op: sleep|restart|shutdown}`**

- Bắt buộc mode mới **`confirm`**: phải giữ nút ≥ 1,5 s.
  - Điện thoại vẽ vòng tiến trình quanh nút khi giữ.
  - Agent tự kiểm khoảng thời gian giữa `press` và `release` (≥ 1,5 s), không tin điện thoại.
  - Nhả sớm thì không làm gì.
- **Windows:**
  - sleep: `rundll32.exe powrprof.dll,SetSuspendState 0,1,0`;
  - restart: `shutdown /r /t 0`;
  - shutdown: `shutdown /s /t 0`.
- **macOS:**
  - sleep: `pmset sleepnow`;
  - restart / shutdown: `osascript -e 'tell app "System Events" to restart'` hoặc `shut down`.
- Chạy không qua shell, tham số cố định trong code.

**`monitor {metric: cpu|ram|gpu|net}`**

- Nút hiện giá trị sống qua `state` (trường `label`), mỗi 2 s và chỉ khi trang đó đang hiện. Nguồn là luồng thông số đã có.
- Định dạng nhãn:
  - `CPU 37%`;
  - `RAM 62%`;
  - `GPU 12%` (không có GPU: `GPU —`);
  - `↓2.1 ↑0.3 Mbps`.
- Bấm thì mở trình quản lý tiến trình: Windows `taskmgr.exe`, macOS `Activity Monitor.app`.

**`timer {minutes 1–180}` — Pomodoro**

- Trạng thái nằm ở agent, theo từng nút, không theo phiên:
  - `idle`, bấm thì sang `running`;
  - `running`, bấm thì về `idle` (dừng và đặt lại).
- **Trên nút:**
  - đang chạy thì nút `on`, nhãn đếm ngược `mm:ss`, cập nhật mỗi giây qua `state` cho phiên đang xem trang;
  - hết giờ thì nút nhấp nháy `on`/`off` 5 lần rồi về `idle`.
- **Thông báo:** hết giờ thì app desktop gửi thông báo hệ thống (dùng cơ chế thông báo của bản nhắc todo), và điện thoại rung nếu đang mở.
- Đổi trang hay kết nối lại không làm mất thời gian: giờ kết thúc nằm ở agent.

**`brightness {op: up|down}`** (chỉ Windows)

- Màn hình laptop, bước ±10 %, qua WMI `WmiMonitorBrightnessMethods`, gọi bằng `powershell.exe` với tham số cố định.
- Máy không hỗ trợ thì nút mờ (`unavailable`).
- macOS ẩn mẫu.

**Mode mới `confirm`:** chỉ dùng với `power`; `power` bắt buộc dùng `confirm`. Validate ở cả Rust và TS.

### 4.3 Mẫu (preset)

| Nhóm | Mẫu (Windows · macOS) |
|---|---|
| **System** | CPU/RAM/GPU/Network (`monitor`); Brightness up/down (`brightness`, Windows); Do not disturb (phím tắt rỗng); Pomodoro 25 phút (`timer`); Smart light (rỗng, chỉ icon); Sleep/Restart/Shut down (`power`, `confirm`) |
| **Window** | Snap left/right `meta+left`/`meta+right` · ẩn; Maximize `meta+up` · `ctrl+meta+f`; Minimize `meta+down` · `meta+m`; Next screen `meta+shift+right` · ẩn; Prev/Next desktop `ctrl+meta+left`/`ctrl+meta+right` · `ctrl+left`/`ctrl+right`; New desktop `ctrl+meta+d` · ẩn; Always on top `ctrl+meta+t` (PowerToys) · ẩn; Tile windows `meta+z` · ẩn; Clean desktop `meta+m` · `meta+alt+h`; Lock aspect (rỗng) |
| **Dev** (VS Code) | Terminal `ctrl+grave` · `ctrl+grave`; Run/Build `ctrl+shift+b` · `meta+shift+b`; Debug `f5`; Stop `shift+f5`; Inspect/Logs `ctrl+shift+u` · `meta+shift+u`; Format `shift+alt+f` · `shift+alt+f`; Comment `ctrl+/` · `meta+/`; Search in files `ctrl+shift+f` · `meta+shift+f`; AI assistant `ctrl+alt+i` · `ctrl+meta+i`; Git pull/push/commit (`command`, cần chọn thư mục) |
| **Meeting · Teams** | Mic `ctrl+shift+m`; Camera `ctrl+shift+o`; Share `ctrl+shift+e`; Raise hand `ctrl+shift+k`; Leave `ctrl+shift+h`. Trên macOS dùng `meta` thay `ctrl`. |
| **Meeting · Zoom** | Mic `alt+a` · `meta+shift+a`; Camera `alt+v` · `meta+shift+v`; Share `alt+s` · `meta+shift+s`; Raise hand `alt+y` · `alt+y`; Participants `alt+u` · `meta+u`; Chat `alt+h` · `meta+shift+h`; Record `alt+r` · `meta+shift+r`; Mute all `alt+m` · `ctrl+meta+m`; Leave `alt+q` · `meta+w` |
| **Meeting · Google Meet** | Mic `ctrl+d` · `meta+d`; Camera `ctrl+e` · `meta+e`; Raise hand `ctrl+alt+h` · `ctrl+meta+h`; Chat `ctrl+alt+c` · `ctrl+meta+c`; Participants `ctrl+alt+p` · `ctrl+meta+p` |
| **Meeting · Lark** | Mic `ctrl+shift+d` · `meta+shift+d`; Camera `ctrl+shift+v` · `meta+shift+v` |
| **Meeting · Zalo** | Mic, Camera, Share, Leave: mẫu phím tắt rỗng có icon, người dùng tự ghi phím |
| **Meeting (chung)** | Push-to-talk (`hold`, phím tắt rỗng); Blur background, Reactions, Schedule call (rỗng) |

- Thư viện mẫu đang có 2 tab (Office, Stream). Thêm 4 tab: **System**, **Meeting**, **Window**, **Dev**. Tab Meeting có bộ lọc theo app.
- Mẫu rỗng được phép lưu ở thư viện, nhưng khi đặt lên lưới thì UI chọn sẵn nút đó và mở form ghi phím.
- Phím tắt nằm trong bảng mẫu được kiểm bằng parser hiện có. Riêng `grave` (`` ` ``) cần thêm vào bộ phân tích phím nếu chưa có.

### 4.4 Pin điện thoại trên slide thông số

- Điện thoại đọc `ACTION_BATTERY_CHANGED`, đã có từ bản nhắc pin. Slide **Computer stats** hiện một ô nhỏ ở góc trên phải:
  - icon pin, `%`, tia sét khi đang sạc;
  - màu xanh khi ≥ 20 %, vàng khi 10–19 %, đỏ khi < 10 %.
- Dữ liệu là của chính điện thoại, không cần agent hay giao thức.

## 5. Kiểm thử

- **Rust:**
  - validate cho các hành động và mode mới, trong đó `power` không có `confirm` bị từ chối;
  - `command` chưa xác nhận thì không chạy;
  - `command` chạy với tham số tách riêng, không có shell. Test bằng chương trình in ra argv;
  - nhãn của `monitor`;
  - `timer` chạy, đếm ngược và dừng khi đổi trang, với đồng hồ giả;
  - `power` nhả sớm thì không chạy, với launcher giả;
  - mẫu mới đều hợp lệ trên từng hệ điều hành.
- **TS:** validate cùng luật; luồng xác nhận `command`; bộ lọc theo app họp.
- **Kotlin:**
  - mode `confirm`: vòng tiến trình, nhả sớm thì không gửi gì;
  - ô pin: định dạng và ngưỡng màu.
- **E2E emulator:**
  - nút `monitor` cập nhật số;
  - Pomodoro đếm ngược;
  - `power` nhả sớm thì không chạy (launcher giả).
- **NOT RUN:**
  - tắt hoặc ngủ máy thật;
  - độ sáng thật trên Windows;
  - phím tắt thật của từng app họp.

## 6. Quyết định của Claude (có thể đổi)

- Git dùng `command` (`git pull` / `git push` / `git commit -am "WIP"`). Mở Source Control của VS Code không đủ cho pull/push.
- Nguồn máy bắt buộc giữ 1,5 s. Agent tự kiểm thời gian, không tin điện thoại.
- `command` phải được xác nhận theo hash trên desktop. Không có shell trừ khi người dùng tự chọn `cmd.exe` hoặc `bash`.
- Nút theo dõi bấm vào mở Task Manager / Activity Monitor (agent không chuyển được slide trên điện thoại).
- DND, Smart light, Lock aspect, Blur background, Reactions, Schedule call và cả nhóm Zalo là mẫu rỗng có icon.
- Pin điện thoại hiển thị ở góc slide thông số, không thêm slide mới.
