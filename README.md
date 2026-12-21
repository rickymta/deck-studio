# DeckStudio

Turn an old Android phone into a Stream Deck–style macro pad for your Windows (and later macOS)
computer. The phone is only a touch surface; a Rust/Tauri agent on the computer holds the layout and
runs the actions.

Status: phase 0–1 implemented (Android app → Windows agent pipeline with tap/hold and latency
measurement); on-device hardware checks are still pending. See [docs/roadmap.md](docs/roadmap.md) and the
[design](docs/superpowers/specs/2026-12-20-deckstudio-design.md).

## Development

Requirements: Rust (stable), Node 22 with pnpm 9, JDK 21, Android SDK (platform 36). On Linux, the
Tauri system libraries plus `libxdo-dev` are also needed.

```sh
# Desktop agent (Tauri) with hot reload
pnpm install
pnpm tauri dev

# Android app (from android/), installs on a connected device or emulator
./gradlew installDebug
```

Checks (also run by the CI workflow): `pnpm lint`, `pnpm test`, `pnpm build`, `cargo fmt --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`; on Android
`./gradlew test lint assembleDebug`.

Keep the npm `@tauri-apps/api` minor version equal to the `tauri` crate's minor version (`pnpm tauri build` fails on a
mismatch); `package.json` pins it with `~`.

Notes on the agent:

- The agent listens on port `8787` by default; set `DECKSTUDIO_PORT` to change it.
- Idle timeout is 6 s: clients must send an app-level ping regularly or the connection is dropped.
- macOS needs the Accessibility permission to simulate input. Without it the status window shows the
  error and the server does not start.
- On Windows, the first run triggers a Windows Firewall prompt: allow **Private** networks.
- Phase 1 has no security. Run it only on trusted networks.
