# DeckStudio — Các bước cần thực hiện tiếp

Cập nhật: 2026-12-21, sau Task 13 của giai đoạn 0–1.

## Trạng thái hiện tại

- Task 2–13 đã triển khai trên nhánh `feature/quandh/deckstudio_phase_0_1` (Task 1 ở nhánh gốc
  `deckstudio-phase-0-1`). Chưa push, chưa merge.
- Remote `origin` = `https://github.com/rickymta/deck-studio.git`.
- Build/test tự động xanh: `pnpm lint/test/build`, `cargo fmt/clippy/test`, `./gradlew test lint assembleDebug`.
- Đã kiểm đầu-cuối trên emulator API 36 với agent harness ghi sự kiện: tap, hold, trượt ngón, mất mạng
  khi đang giữ, kết nối lại. Kết quả: [docs/verification/2026-12-20-phase-1.md](verification/2026-12-20-phase-1.md).
- Tài liệu: [thiết kế](superpowers/specs/2026-12-20-deckstudio-design.md) ·
  [lộ trình](roadmap.md) · [kế hoạch 0–1](superpowers/plans/2026-12-20-deckstudio-phase-0-1.md).

## Việc dành cho bạn

1. Kiểm trên **Windows + điện thoại Android thật** theo danh sách mục 5 của
   [file kết quả kiểm thử](verification/2026-12-20-phase-1.md): Notepad Copy/Paste/Undo, chữ tiếng Việt,
   Desktop, F13 giữ/thả trên trang thử phím, tắt Wi-Fi khi đang giữ, hai ngón, RTT < 50 ms.
2. Kiểm trên máy/emulator **API 21** (chưa chạy được trên Mac Apple Silicon).
3. Lần đầu chạy agent trên Windows: cho phép Windows Firewall (mạng Private). Trên macOS: cấp quyền Accessibility.
4. Khi các mục trên đạt: ghi kết quả vào file kiểm thử, đổi giai đoạn 1 trong `docs/roadmap.md` thành "xong".

## Việc kỹ thuật tiếp theo

- Review toàn nhánh rồi quyết định merge/PR; gỡ `unused_workspace_dependencies = "allow"` trong `Cargo.toml`
  khi mọi dependency đã được dùng.
- Các góp ý nhỏ để lại trong sổ theo dõi (`.superpowers/sdd/.../progress.md`), ví dụ: Android chưa có
  pong timeout phía app, lint.xml suppress toàn dự án, lưới 3×5 (3 hàng × 5 cột) bị kéo cao khi màn dọc.
- Sau đó: giai đoạn 2 (ghép nối, bảo mật, tự nối lại) — xem [roadmap](roadmap.md).
