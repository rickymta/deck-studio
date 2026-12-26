# Bước 3: Phone screen — kế hoạch

**Mục tiêu:** gộp Pages và Buttons thành một trang **Phone screen**: sửa trang và nút ngay trên hình điện thoại, một bản nháp, một nút Save.

**Thiết kế:** [2026-12-26-deckstudio-desktop-ui-redesign-design.md](../specs/2026-12-26-deckstudio-desktop-ui-redesign-design.md), mục 4, 5, 9–12.

**Cách làm:** `panel.json`, `deck.json` và giao thức giữ nguyên. Giao diện giữ `Screen { panel, deck }` làm bản nháp chung. Mọi phép sửa
chạm cả hai là hàm thuần trong `src/lib/screen.ts`. Agent thêm `save_screen` và `template_button_sets`.

## Ràng buộc chung

- Chữ trên app: tiếng Anh, "button set" thay cho "page" của bộ nút.
- Kéo widget: pointer như hiện nay. Kéo nút và nút mẫu: kéo-thả của trình duyệt như hiện nay (`SLOT_MIME`, `PRESET_MIME`).
- Không sửa `panel.json` / `deck.json` khi chỉ mở app.

## Dễ sai

- Lưu hỏng ở nửa sau (deck đã ghi, panel chưa): Save lại được, không báo nhầm "đổi từ nơi khác".
- `page` của lưới rỗng hoặc trỏ tới bộ đã mất: cả hai đều là "đi theo bộ nút chính", phải tính vào chỗ dùng.
- Hoàn tác làm mất trang, bộ nút hoặc widget đang mở: màn hình lùi về chỗ còn tồn tại.
- Ctrl+Z trong ô đang gõ là của ô đó; Ctrl+S khi đang gõ dở vẫn lưu cả phần đang gõ.
- Chọn file cho nút "Play sound" lúc bộ nút bị xoá hoặc ô bị chiếm: không đặt bừa.

## Việc 1: agent

**File:** `src-tauri/src/{deck_cmd,panel_cmd,lib}.rs`, `src-tauri/tauri.conf.json`

- [ ] `DeckApi::save_screen(&self, panels: &PanelStore, panel: PanelConfig, deck: DeckConfig) -> Result<Screen, String>`, với
      `Screen { panel, deck }` là thứ đang lưu sau khi ghi. Kiểm cả hai trước; ghi deck rồi panel; phần không đổi thì không ghi, không báo.
- [ ] Lệnh `save_screen` thay cho `save_panel` và `save_deck`; lệnh `template_button_sets() -> Vec<PageConfig>` trả `preset_pages`.
- [ ] Test: panel sai → deck không đổi; deck sai → panel không đổi; chỉ đổi panel → kho deck không báo; chỉ đổi deck → kho panel không báo;
      không đổi gì → không báo gì.
- [ ] Cửa sổ nhỏ nhất 900×600, và vừa màn hình khi màn hình nhỏ hơn.

## Việc 2: `src/lib/screen.ts`

**Tạo:** `src/lib/screen.ts`, `src/lib/screen.test.ts`. **Sửa:** `src/lib/deck.ts` (`History<T>` và `replaceTop`; bỏ `DeckTarget`, `deckPageChoices`)

- [ ] `gridOf(page)`, `gridSet(deck, widget)`, `pagesShowing(screen, setId)`, `usedOn(screen, setId, exceptPage)`, `followers(panel, deck)`.
- [ ] `openSet(screen, setId, pageId) -> View`: ở lại trang đang mở nếu lưới của nó chứa bộ đó; không thì trang đầu tiên chứa nó; không có thì
      `{ page: null, set }`. `resolveView(screen, view) -> { page, grid, set, crumbs }` luôn trả thứ còn tồn tại.
- [ ] `addPageFrom`, `replaceWith`, `addGrid`, `renamePanelPage`, `removeFromPanel` (kèm "Also delete the button set").
- [ ] `deleteRefusal(screen, setId)`: bộ chính; đang ở trang nào; nút nào trỏ tới. Tính cả các thư mục bên trong.
- [ ] `duplicateSet`, `parentChoices`, `setChoices`.

## Việc 3: bản nháp chung

**Tạo:** `src/lib/useScreen.ts`

- [ ] Tải, `commit(next, key?)`, hoàn tác, làm lại, `revert` (là một bước), `save`, `allowCommand`, xung đột **Reload** / **Keep mine**
      (Keep mine lấy bản từ nơi khác làm mốc so sánh).

## Việc 4: trang Phone screen

**Tạo:** `src/components/screen/`: `ScreenSection`, `PageTabs`, `PageDialogs`, `ButtonCells`, `SetBar`, `ButtonSets`, `AddPanel`, `GridSettings`.
**Sửa:** `PhoneCanvas`, `WidgetInspector`, `Inspector`, `PresetLibrary`, `DeckWidget`, `AppShell`, `TopBar`, `App`.
**Xoá:** `PagesSection`, `PageHeader`, `PageList`, `ButtonsPanel`, `GridEditor`, `PageTree`.

- [ ] Bảng thao tác 5.1, menu Button sets 5.2, cửa sổ nhỏ 5.4.
- [ ] `SectionId` còn `screen | phones | todos | settings`.

## Việc 5: dữ liệu mẫu, hướng dẫn, kiểm

- [ ] Mẫu có: bộ nút ở hai trang, bộ không ở trang nào, lưới đi theo bộ chính, lưới bắt đầu từ thư mục.
- [ ] `docs/guide.md`, `README.md`, `CHANGELOG.md`, ảnh chụp lại.
- [ ] Mọi test, lint, build, clippy; xem ở 900×600, 1280×800, 2048×1152; người khác đọc lại toàn bộ thay đổi.
