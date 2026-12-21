# DeckStudio — Các bước cần thực hiện tiếp

Cập nhật: 2026-12-20, tạm dừng sau Task 1 của giai đoạn 0–1.

## Trạng thái hiện tại

- Nhánh làm việc: `deckstudio-phase-0-1` (tách từ `main` @ `c2f6cc8`). Chưa push, chưa merge.
- Remote `origin` = `https://github.com/rickymta/deck-studio.git` (repo trên GitHub còn trống).
- Cách triển khai đã chọn: **subagent-driven** (mỗi task một subagent làm, một reviewer kiểm).
- Tài liệu:
  - Thiết kế: [docs/superpowers/specs/2026-12-20-deckstudio-design.md](superpowers/specs/2026-12-20-deckstudio-design.md)
  - Lộ trình: [docs/roadmap.md](roadmap.md)
  - Kế hoạch giai đoạn 0–1: [docs/superpowers/plans/2026-12-20-deckstudio-phase-0-1.md](superpowers/plans/2026-12-20-deckstudio-phase-0-1.md)
- Sổ theo dõi tiến độ (không đưa vào git):
  `.superpowers/sdd/2026-12-20-deckstudio-phase-0-1/progress.md`. Sổ ghi các quyết định R1–R3, kết quả review và các ghi chú để lại.

## Đã xong

| Task | Nội dung | Commit | Review |
|---|---|---|---|
| 1 | Cargo workspace, `deckstudio-core` với kiểu message giao thức v1, 8 fixtures dùng chung, `PROTOCOL.md` | `00c4083` | Đạt, chỉ có góp ý nhỏ |

## Còn lại (theo thứ tự)

| Task | Nội dung | Ghi chú |
|---|---|---|
| 2 | Phân tích tổ hợp phím (`parse_chord`) | Brief đã tạo sẵn: `task-2-brief.md` trong thư mục sổ theo dõi |
| 3 | Mô hình bố cục + trang mặc định 3×5 | Chuyển `serde_json` từ dev-dependency sang dependency nếu cần dùng trong `src` |
| 4 | Backend nhập liệu + bộ điều phối tap/hold | |
| 5 | Server WebSocket (axum) | Lần đầu kiểm chứng các bản crate `axum`, `tokio-tungstenite`. Logic phiên tách khỏi axum để giai đoạn 8 (Bluetooth) dùng lại |
| 6 | Backend enigo | Chỉ build. Không chạy example gõ phím (quyết định R2) |
| 7 | Vỏ Tauri + trang trạng thái React | Lần đầu chạy, Windows Firewall sẽ hỏi quyền: cho phép mạng Private |
| 8 | Khung Android + giao thức Kotlin | Dùng Gradle đã tải sẵn để tạo wrapper (xem bên dưới) |
| 9 | Kết nối WebSocket Android (OkHttp) | |
| 10 | Hình học lưới + theo dõi chạm nhiều ngón | |
| 11 | Giao diện Android | Bước kiểm trên điện thoại thật dành cho bạn (quyết định R3) |
| 12 | CI + hướng dẫn dev | Thêm `.gitattributes` để hết cảnh báo LF/CRLF |
| 13 | Kiểm thử đầu-cuối | Phần emulator do Claude làm; phần điện thoại thật và gõ phím thật do bạn làm |
| — | Review toàn nhánh, rồi quyết định merge/PR | Gỡ `unused_workspace_dependencies = "allow"` trong `Cargo.toml` khi mọi dependency đã được dùng |

## Tài nguyên đã tải sẵn

- **Gradle 9.9.4** (đã đối chiếu SHA-256): `C:\Users\ricky\.gradle\manual\gradle-9.9.4`.
  Task 8 tạo wrapper bằng lệnh:

  ```powershell
  & "$env:USERPROFILE\.gradle\manual\gradle-9.9.4\bin\gradle.bat" wrapper --gradle-version 9.9.4
  ```

  Chạy lệnh trên trong thư mục `android/`, sau khi đã có `settings.gradle.kts`.
- **System image Android 5.0** `system-images;android-21;google_apis;x86_64` nằm trong Android SDK.
  Dùng cho emulator ở Task 13. Chưa tạo AVD.

## Việc dành cho bạn

1. Chuẩn bị một điện thoại Android cũ: bật Developer options → USB debugging, và cho nó vào cùng Wi-Fi với máy tính.
2. Khi đến Task 7: cho phép DeckStudio qua Windows Firewall (mạng Private).
3. Khi đến Task 11 và 13: cài APK lên điện thoại và kiểm các nút theo
   checklist ở Task 13 của kế hoạch: Copy/Paste/Undo trong Notepad, gõ chữ có dấu, giữ phím
   F13, trượt ngón, tắt Wi-Fi khi đang giữ, đo độ trễ dưới 50 ms.

## Cách tiếp tục

Mở lại Claude Code trong `H:\Work\deck-studio` (hoặc thư mục `H:\Work`) và nói:

> Tiếp tục triển khai kế hoạch giai đoạn 0–1 của DeckStudio theo sổ theo dõi, bắt đầu từ Task 2.

Claude sẽ đọc sổ theo dõi và `git log` để biết chỗ dừng, rồi giao Task 2 cho subagent.
