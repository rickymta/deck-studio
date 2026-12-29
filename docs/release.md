# Phát hành DeckStudio

Bản phát hành được CI (`.github/workflows/release.yml`) tự build và đăng lên GitHub Releases khi có tag
`vX.Y.Z` (hoặc `vX.Y.Z-beta.1`) nằm trên nhánh `main` được push. CI (`ci.yml`) chạy khi push lên `main`
và với pull request. Làm việc trên các nhánh feature rồi merge vào `main`.

## Lần phát hành đầu tiên (v0.0.1)

Các file đã ở version 0.0.1 sẵn nên **không chạy `pnpm release`**. Sau khi nhánh đã merge và nằm trên
`origin/main`, tag đúng commit đang ở `origin/main` (không tag commit trên nhánh feature):

```bash
git checkout main && git pull
node scripts/release.mjs --check 0.0.1
git tag -a v0.0.1 -m "DeckStudio v0.0.1"
git push origin v0.0.1
```

## Quy trình

1. Merge nhánh feature vào `main` rồi, trên `main` (đã cập nhật, working tree sạch), chạy:

   ```bash
   pnpm release patch            # hoặc minor | major | 1.2.3 | 1.3.0-beta.1
   pnpm release minor --dry-run  # chỉ xem thay đổi, không ghi gì
   ```

   Script `scripts/release.mjs` (chỉ cần Node) sẽ: sửa version ở `package.json`,
   `src-tauri/tauri.conf.json`, `plugins/*/plugin.json`, `Cargo.toml` (`[workspace.package]`) và
   `android/app/build.gradle.kts`
   (`versionName` = version, `versionCode` = `major*10000 + minor*100 + patch`, ví dụ 0.0.1 → 1,
   1.2.3 → 10203; hậu tố `-beta.1` không tính vào code, minor/patch phải ≤ 99); chạy
   `cargo update -w --offline` cho `Cargo.lock` (cần `cargo` trên PATH, nếu không sẽ cảnh báo); thêm mục
   mới vào `CHANGELOG.md` từ các commit kể từ tag trước; tạo commit `chore(release): vX.Y.Z` và tag
   annotated `vX.Y.Z`. Script từ chối chạy khi working tree có thay đổi chưa commit, hoặc khi không ở nhánh
   `main` (dùng `--allow-branch <tên>` nếu cố ý; workflow vẫn từ chối tag không nằm trên `main`).
   Script **không push**.

2. Xem lại commit và `CHANGELOG.md` (sửa tay được, rồi `git commit --amend` và tạo lại tag nếu cần),
   sau đó push:

   ```bash
   git push origin main
   git push origin vX.Y.Z
   ```

3. Workflow `Release` chạy theo thứ tự, job sau chỉ chạy khi job trước thành công:
   - `prepare`: kiểm version trong tag khớp mọi file (kể cả Android, lệch thì fail và ghi rõ file nào) và
     tag phải nằm trên `main`.
   - `test`: chạy **toàn bộ CI** (`ci.yml` qua `workflow_call`) trên đúng commit của tag: version-sync, lint,
     test frontend, clippy, `cargo test` trên 3 hệ điều hành và test/lint Android. Có lỗi thì dừng: không
     build, không tạo release.
   - `draft`: tạo GitHub Release ở trạng thái **draft** tên `DeckStudio vX.Y.Z`. Release notes lấy từ mục
     `## vX.Y.Z` của `CHANGELOG.md`, không có thì GitHub tự sinh. Tag có dấu `-` được đánh dấu prerelease.
   - `plugins` (song song với `android`): build và đóng zip các plugin tải về trên Windows x64, đăng vào
     draft, đưa danh sách SHA-256 sang job `build`. Xem [Plugin](#plugin).
   - `android`, rồi `build` (chờ APK để đóng gói kèm vào bộ cài, cho điện thoại tải thẳng từ máy tính, và
     chờ `plugins` để nhúng SHA-256; bản Windows còn tải và kèm [VB-CABLE](#vb-cable)):
     macOS Apple Silicon (`.dmg`), macOS Intel (`.dmg`), Windows x64
     (`.msi`, `-setup.exe`), Linux x64 (`.deb`, `.rpm`, `.AppImage`, build trên Ubuntu 22.04 để glibc tương
     thích rộng) và APK Android. Hai bản macOS được tách thay vì universal vì universal biên dịch mọi crate
     hai lần trong một job.
   - Tag pre-release (có `-`): WiX không nhận hậu tố không phải số, nên trên Windows chỉ build bản NSIS
     (`-setup.exe`), không có `.msi`.
   - `publish`: chỉ chạy khi **mọi** build thành công; tạo `SHA256SUMS.txt` cho mọi file rồi chuyển release
     từ draft sang published. Một build lỗi thì release vẫn là draft, không ai thấy bản thiếu file.

4. Kiểm tra release trên trang GitHub. CI cũng có job `version-sync` kiểm các file version luôn khớp nhau
   (`pnpm check:version`).

## Asset

Tên file dạng `DeckStudio_<version>_<nền-tảng>.<đuôi>`:

| Nền tảng      | File                                                                 |
| ------------- | -------------------------------------------------------------------- |
| macOS Apple Silicon | `DeckStudio_<v>_macos-aarch64.dmg`                             |
| macOS Intel   | `DeckStudio_<v>_macos-x64.dmg`                                       |
| Windows x64   | `DeckStudio_<v>_windows-x64.msi`, `DeckStudio_<v>_windows-x64-setup.exe` |
| Linux x64     | `DeckStudio_<v>_linux-x64.deb`, `.rpm`, `.AppImage`                  |
| Android       | `DeckStudio_<v>_android.apk`                                         |
| Plugin        | `deckstudio-plugin-<id>_<v>_<target>.zip` (app tự tải; hiện có `webcam` và `microphone` cho Windows x64) |
| Kiểm tra      | `SHA256SUMS.txt`                                                     |

## Plugin

App chỉ cài plugin của **đúng version của nó**, và chỉ khi file tải về có đúng mã SHA-256 đã nhúng lúc build.

- Job `plugins` chạy `scripts/pack-plugins.ps1`; thêm plugin tải về mới thì thêm vào bảng `$plugins` ở đó và
  vào `KNOWN` trong `crates/deckstudio-core/src/plugins.rs`.
- Job `build` đặt `DECKSTUDIO_PLUGIN_SUMS` là đường dẫn tới danh sách (định dạng của `sha256sum`);
  `src-tauri/build.rs` nhúng nó vào app và làm build lỗi khi danh sách trống hay sai dạng.
- Vì mã đã nằm trong app, **không** thay riêng file zip trên một release đã đăng: chạy lại cả workflow, hoặc
  phát hành bản vá. `publish` kiểm lại các zip với danh sách đó.
- File exe và dll của plugin chưa được ký, kể cả khi có `WINDOWS_CERTIFICATE`.
- Bản build không có danh sách (máy phát triển) lấy zip từ thư mục `DECKSTUDIO_PLUGINS_DIR` và không kiểm mã:

  ```powershell
  powershell -ExecutionPolicy Bypass -File scripts/pack-plugins.ps1 -Out plugin-files
  $env:DECKSTUDIO_PLUGINS_DIR = "$PWD\plugin-files"
  pnpm tauri dev
  ```

## VB-CABLE

Bộ cài Windows (`.msi` và `-setup.exe`) kèm gói **VB-CABLE** nguyên gốc của VB-Audio, để dùng điện thoại làm micro mà không
phải tải thêm. macOS, Linux và Android không có.

- Được phép theo mục "VB-CABLE Distribution with another product" ở <https://vb-audio.com/Services/licensing.htm> (đọc ngày
  2026-12-29): kèm nguyên trạng, và người dùng phải thấy nguồn gốc (www.vb-cable.com) cùng câu "VB-CABLE is a donationware, all
  participations are welcome". Bộ cài, app và README đều ghi; đừng bỏ. **Không** được kèm VB-CABLE A+B hay C+D.
- `scripts/bundle-cable.mjs` tải `VBCABLE_Driver_Pack46.zip` từ download.vb-audio.com lúc build, kiểm mã SHA-256 ghi trong
  script, giải nén vào `src-tauri/vb-cable` rồi kiểm từng file theo `crates/deckstudio-cable/vb-cable.sha256`. Gói không nằm
  trong git. VB-Audio không công bố mã; mã này là của file tải ngày 2026-12-29, có chữ ký hợp lệ (bộ cài: Vincent Burel, driver
  Windows 10: Microsoft).
- Tải lỗi hoặc sai mã thì job `build` của Windows đỏ và release vẫn là draft. Máy chủ của họ chậm hoặc nghẽn thì chạy lại job.
  Họ ra gói mới thì tải về, kiểm chữ ký, thử trong máy ảo, rồi sửa mã trong script và danh sách
  (`sha256sum *` trong thư mục đã giải nén). Gói mới bỏ hay đổi tên file nào thì `installer-hooks.nsh` phải xoá
  file cũ đó khi cài đè, vì app từ chối thư mục có file lạ.
- `src-tauri/tauri.cable.conf.json` thêm gói và `installer-hooks.nsh` vào bản build. Bộ cài `-setup.exe` hỏi khi máy chưa có
  VB-CABLE, mặc định là No, và nhớ câu No. Cài im lặng (`/S`), thụ động (`/P`) hay cập nhật (`/UPDATE`) thì không hỏi, không
  cài. Bản `.msi` không hỏi: người dùng bấm **Install VB-CABLE** trong **Phones**.
- App chỉ chạy đúng `vb-cable\VBCABLE_Setup_x64.exe` cạnh nó, sau khi kiểm mọi file, và giữ các file mở để không ai sửa, xoá
  hay đổi tên được cho tới khi cài xong. Còn lại: bản `-setup.exe` cài vào thư mục của người dùng, nên một chương trình khác
  đang chạy dưới quyền người đó vẫn có thể thêm một file DLL lạ vào thư mục này đúng lúc Windows đang hỏi quyền.
- Tham số `-i -h` của bộ cài VB-CABLE không có trong tài liệu của họ; xem [kết quả thử](verification/2026-12-29-vb-cable.md).

Build bộ cài trên máy mình (PowerShell):

```powershell
node scripts/bundle-cable.mjs
pnpm tauri build --bundles nsis --config src-tauri/tauri.cable.conf.json
```

## Secret ký số (tuỳ chọn)

Vào Settings > Secrets and variables > Actions của repo. Không có secret thì build vẫn thành công nhưng
không ký.

| Nền tảng | Secret |
| -------- | ------ |
| macOS | `APPLE_CERTIFICATE` (file .p12 mã hoá base64), `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY` (vd. `Developer ID Application: Tên (TEAMID)`) |
| macOS (notarize) | `APPLE_ID`, `APPLE_PASSWORD` (app-specific password), `APPLE_TEAM_ID` |
| Windows | `WINDOWS_CERTIFICATE` (file .pfx mã hoá base64), `WINDOWS_CERTIFICATE_PASSWORD` |
| Android | `ANDROID_KEYSTORE` (file .jks mã hoá base64), `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` |
| Updater (chưa bật) | `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` |

- macOS ký khi có đủ nhóm chứng chỉ (3 secret đầu), notarize khi có thêm nhóm Apple ID; thiếu một phần của
  nhóm thì cả nhóm đó bị bỏ qua.
- Mã hoá base64: `base64 -i cert.p12 | pbcopy` (macOS) hoặc `base64 -w0 cert.pfx` (Linux).
- Windows: workflow import pfx vào kho chứng chỉ của runner rồi truyền thumbprint cho Tauri
  (`bundle.windows.certificateThumbprint`, SHA-256, timestamp DigiCert).
- Android: tạo keystore một lần (`keytool -genkeypair -v -keystore deckstudio.jks -alias deckstudio
  -keyalg RSA -keysize 2048 -validity 10000`), **giữ kỹ file này**: mất keystore thì không cập nhật đè
  được app đã cài. Khi đủ 4 secret, job `android` giải mã keystore vào thư mục tạm của runner, chạy
  `./gradlew assembleRelease` (`build.gradle.kts` đọc `DECKSTUDIO_KEYSTORE_FILE`,
  `DECKSTUDIO_KEYSTORE_PASSWORD`, `DECKSTUDIO_KEY_ALIAS`, `DECKSTUDIO_KEY_PASSWORD` từ môi trường; không
  đặt thì build local không đổi) và đăng APK đã ký. Thiếu secret thì job build `assembleDebug` (APK
  release không ký thì không cài được) và đăng APK đó, ký bằng khoá debug.
- Updater chỉ mới chuẩn bị chỗ truyền khoá; để bật cần thêm plugin updater và `createUpdaterArtifacts`.

## Bản không ký

- **macOS Gatekeeper** báo "đã hỏng" hoặc "không thể xác minh nhà phát triển". Kéo app vào
  `/Applications` rồi chạy:

  ```bash
  xattr -dr com.apple.quarantine /Applications/DeckStudio.app
  ```

  Hoặc chuột phải vào app > Open lần đầu (Sequoia trở lên: System Settings > Privacy & Security >
  Open Anyway).

- **Windows SmartScreen** hiện "Windows protected your PC": chọn More info > Run anyway. Độ tin cậy với
  SmartScreen tích luỹ dần theo số lượt tải khi đã có chứng chỉ ký.

- **Android**: tải APK về điện thoại và cho phép "Cài đặt ứng dụng không rõ nguồn" (Install unknown apps)
  cho trình duyệt hoặc trình quản lý file đang dùng. Khi chưa cấu hình keystore, APK ký bằng khoá debug **khác
  nhau ở mỗi lần chạy CI**, nên cập nhật từ bản trước sang bản mới có thể báo xung đột chữ ký: gỡ app cũ
  rồi cài lại (cài lại sẽ phải ghép nối lại). Cấu hình keystore ở trên để cập nhật đè được.

- Có thể đối chiếu file tải về với `SHA256SUMS.txt` (`shasum -a 256 -c SHA256SUMS.txt`).

## Phát hành lại một tag

- Chạy lại bằng **Run workflow** trên tag đã publish sẽ đưa release về draft cho đến khi publish xong; release
  notes không được làm mới (vẫn là bản cũ).
- Build lỗi do hạ tầng (mạng, runner): vào Actions > Release > chạy lại các job lỗi, hoặc **Run workflow**
  và nhập tag đã có (vd. `v0.0.1`). Release được đưa về draft, asset ghi đè (`--clobber`), rồi publish lại.
  Workflow chạy trên chính commit mà tag trỏ tới.
- Cần sửa code: không dời tag đã công khai. Phát hành bản vá mới (`pnpm release patch`). Chỉ khi release
  chưa ai dùng mới xoá release + tag (`git push origin :refs/tags/vX.Y.Z`), sửa, tạo lại tag rồi push.
- Version trong tag lệch file: sửa version (hoặc xoá tag, chạy lại `pnpm release`), không phải lỗi workflow.
