# Kết quả kiểm thử trình chỉnh nút — đợt A (2026-12-21)

Nhánh `feature/quandh/button_editor` (Task 1–9 đã gộp, HEAD `8026377`). Phần dưới do Claude chạy trên máy dev; các mục ở
"Việc còn lại cho người dùng" cần phần cứng/app thật nên **chưa kiểm**.

## 1. Môi trường

| Mục | Giá trị |
|---|---|
| Máy dev | macOS (Darwin 25.6, Apple Silicon `Apple M1 Max`, RAM 64 GB) — không phải Windows |
| Rust / Node / pnpm | rustc 1.100.0, Node v26.8.1, pnpm 9.15.0 |
| JDK / Gradle | JDK 21, Gradle 9.9.4 |
| Emulator | AVD `deck36`, Android 16 (API 36) arm64-v8a, 1080×2400 (420 dpi), `-port 5556 -no-window -no-audio` (serial `emulator-5556`; `emulator-5554` của người dùng không đụng tới, mọi lệnh adb đều có `-s emulator-5556`). Dữ liệu app xoá bằng `pm clear` trước khi ghép nối |
| Agent | **Không phải app Tauri thật.** Harness tạm `crates/deckstudio-core/examples/e2e_button_editor.rs` (đã xoá, không commit): bind `0.0.0.0:8788` (cổng 8787 của app đang chạy không bị đụng), `serve` + `AgentState` thật, `DeckStore`, `IconStore`, `SoundStore`, `DeviceStore`, `DashboardStore` thật trong thư mục tạm, `PairingManager`. Ba phần được thay bằng bản ghi log: `InputBackend` (in `INPUT Down/Up/Text/Media`), `Launcher` (in `LAUNCH target/args`, `OPEN_URL`) và `AudioOut` (in `SOUND play <tệp> volume`, `SOUND stop`; không có âm thanh thật). Lệnh stdin: `pair`, `deck1`, `deck2`, `deck3` (tự dựng ảnh PNG 200×200, tệp WAV 5 s 440 Hz, nhập qua `IconStore::import`/`SoundStore::import`, rồi `DeckStore::save` + gc ảnh như `DeckApi::save_deck`). Giao thức, mã hoá, dispatcher, kho dữ liệu là mã thật; chỉ khâu gõ phím, mở chương trình/trình duyệt, loa và giao diện desktop bị thay |
| Kết nối | App trong emulator → `10.0.2.2:8788`; ghép nối bằng "Pair with link" (dán `deckstudio://pair?…` bằng `adb shell input text`); màn hình điện thoại 2400×1080 (ngang) |

## 2. Build / test tự động — PASS

| Lệnh | Kết quả |
|---|---|
| `cargo fmt --check` | PASS |
| `cargo clippy --workspace --all-targets -- -D warnings` | PASS |
| `cargo test --workspace` | PASS (280 test, 0 lỗi, 5 ignored). Lần chạy đầu có 1 lỗi ngắt quãng `deckstudio-sensors sysinfo_source::tests::first_cpu_sample_is_unknown_then_known` (đang chạy song song pnpm/Gradle, máy bận); chạy lại hai lần liền đều PASS. Test này không thuộc phần trình chỉnh nút |
| `pnpm install --frozen-lockfile` / `pnpm lint` / `pnpm test` / `pnpm build` | PASS (vitest 87/87, 4 file) |
| `./gradlew test lint assembleDebug` (trong `android/`) | PASS (183 test JVM, 0 lỗi; `BUILD SUCCESSFUL`) |
| MSRV | PASS: `rust-version` của workspace và cả 6 crate `deckstudio-*` là `1.90`; `cargo metadata` (650 gói, 494 gói khai báo `rust-version`) cho giá trị lớn nhất là **1.90** (`tauri-runtime`, `tauri-utils`, `tray-icon`, …), không gói nào khai báo > 1.90 |

## 3. Emulator đầu-cuối

Bằng chứng (không commit): `.superpowers/sdd/2026-12-21-deckstudio-button-editor-wave-a/e2e/` — `harness-redacted.log`
(log harness, bí mật ghép nối đã che), `steps.log` (mốc ms của từng thao tác) và ảnh `*.png`. Ảnh chụp bằng
`adb -s emulator-5556 exec-out screencap -p`; chạm bằng `adb -s emulator-5556 shell input tap`/`swipe`. Mốc ms của log
harness và `steps.log` cùng đồng hồ nên đối chiếu trực tiếp được.

| # | Kiểm tra | Kết quả | Bằng chứng |
|---|---|---|---|
| 1 | Lưu deck hai trang có thư mục, điện thoại cập nhật ngay: lưu `deck1` (trước khi ghép nối) rồi ghép nối, điện thoại nhận bố cục; sau đó lưu `deck2` (đổi nhãn Star → Star2, thêm nút Extra) khi điện thoại đang kết nối | PASS | `02-slide2.png` (8 nút của `deck1` sau khi vuốt sang slide nút); `03-live-update-deck2.png`: nhãn "Star2" và nút "Extra" xuất hiện ngay, không thao tác trên điện thoại. Log: `DECK SAVED deck2` @…136511, `STEP` @…136466 (ảnh chụp 2 s sau) |
| 2 | Nút ảnh hiện đúng sau `iconGet` | PASS | `02-slide2.png`, `03-live-update-deck2.png`: nút "Photo" hiện ảnh ca-rô cam–tím 128×128 của `IconStore` (hash `8e63decb4d39b614`), không phải ô trống hay nhãn tạm. Ảnh `builtin` đi cùng đường (xem ca 3) |
| 3 | Nút glyph và builtin | PASS | `02-slide2.png`: glyph "★" (nút Star), glyph chữ "OK" (nút Extra, `03-…png`), builtin `copy`, `folder`, `browser`, `app`, `sound` vẽ đúng biểu tượng trắng trên nền màu; nút "Talk" `face none` chỉ có nhãn |
| 4 | Vào thư mục rồi Back | PASS | Chạm "Stream" (nút `page open fx`) → `04-folder-page.png`: trang thư mục 2×4 có nút **Back** (ô 0, do agent thêm) và Rec, Mic; chạm Back → `05-after-back.png` về trang chính, giống `03-…png`. Chuyển trang không cần `press`/log vì không có hành động bên ngoài |
| 5 | Nút `url` và `launch`, harness in lệnh | PASS | `OPEN_URL https://example.com/deckstudio` @…142287 (chạm Web @…142248); `LAUNCH target="/usr/bin/true" args=["--flag", "a b"]` @…143366 (chạm App @…143327): `args` giữ nguyên hai phần tử riêng biệt, không qua shell |
| 6 | Lưu deck lúc đang giữ nút `hold` thì phím được thả | PASS | Giữ "Talk" 5 s (`input swipe` cùng toạ độ, 5000 ms): `INPUT Down(F(13))` @…149487; lưu `deck3` @…151500 (bỏ nút thư mục, đổi nhãn Star2 → Star) → `INPUT Up(F(13))` @…151548 ngay trước dòng `DECK SAVED`; khi ngón tay nhả @…157268 (5.7 s sau) **không** có thêm `Up`. `07-after-save-while-held.png` hiện bố cục mới (không còn Stream/Extra) |
| 7 | `sound` toggle, ghi log phát/dừng | PASS | Chạm Beep bốn lần: `SOUND play 584436ebbe6aac71.wav volume=0.8` @…144462 → `SOUND stop` @…146224 → `play` @…147303 → `stop` @…148392 (chạm chẵn dừng, lẻ phát; âm lượng 80 → 0.8). Tệp lưu theo hash của file gốc giữ phần mở rộng `.wav`. `06-sound-playing.png` chụp lúc đang "phát" |

Ghi chú: ghép nối lần đầu app mở ở slide Details (harness không gửi `slides`), nên phải vuốt sang slide nút trước khi chụp
(`01-after-pair.png` là slide Details với số liệu "—"). Âm thanh là bản giả ghi log, không phát ra loa. Các tên thư mục/ảnh
dùng bộ biểu tượng DeckStudio thật trong `IconStore`.

## 4. Việc còn lại cho người dùng

Chưa kiểm (NOT RUN):

1. **UI tab Buttons trên app thật** (kéo-thả, chọn ảnh/âm thanh bằng hộp thoại, thư viện mẫu, báo lỗi khi lưu, "thử hành động") — harness thay cho app Tauri; chỉ có test vitest và lệnh Tauri được kiểm bằng build/test.
2. **Phím media trên Windows** (play/pause, next, prev, mute, âm lượng); máy dev là macOS nên chỉ kiểm đường `MediaUnsupported`.
3. **`launch` thật trên Windows** (mở chương trình/tài liệu bằng `ShellExecuteExW`, đường dẫn có khoảng trắng, lỗi khi sai đường dẫn); harness chỉ in lệnh. Code hiện làm: `CreateProcess` trực tiếp; nếu `NotFound` và không có `args`, tên trần (không `/`, `\\`, `:`) kết thúc `.exe` → `open::that_detached` (ShellExecuteExW tra App Paths, vd. `outlook.exe` của preset "Open mail"); tên trần có `args` → lỗi "was not found on PATH; use the full path to the program"; còn lại giữ nhánh tài liệu đang tồn tại. Quyết định nằm trong hàm thuần `app_paths_fallback` (đã test trên mọi OS); đường Windows thật chưa chạy.
4. **Âm thanh qua loa thật** (`rodio` mở thiết bị, phát hết tự tắt, nhiều nút phát song song, tệp hỏng); harness dùng `AudioOut` giả ghi log.
5. **Thiết bị thật** (điện thoại thật qua Wi-Fi, độ trễ, nhiều điện thoại cùng lúc, API 21).

## 4b. Khác biệt có chủ đích so với spec

- Id nút là id dễ đọc, xác định và duy nhất trong deck (`copy`, `copy-2`) thay vì ngẫu nhiên như spec §5.1 (quyết định của controller).
- Không hỗ trợ kéo file ảnh từ Explorer/Finder thả vào ô (`dragDropEnabled: false` cần cho kéo-thả trong app trên Windows); dùng "Choose image…".
- Lỗi gửi xuống điện thoại là câu chung theo loại; chi tiết chỉ nằm trong log của agent.

## 5. Nhận xét

- Không phát hiện lỗi sản phẩm trong bảy ca. Test ngắt quãng của `deckstudio-sensors` ở mục 2 là test thời gian CPU, không liên quan tới trình chỉnh nút.
- Điện thoại mở ở slide Details sau khi ghép nối khi chưa nhận `slides` (cùng hành vi đã ghi ở tài liệu slide); không phải lỗi trình chỉnh nút.
