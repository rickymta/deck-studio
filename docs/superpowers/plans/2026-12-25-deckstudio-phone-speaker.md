# Phone speaker and browser listening Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Paired phones and browsers on the LAN play what the computer plays.

**Architecture:** One loopback capture feeds a broadcast hub in `deckstudio-core`; every listener (encrypted `/audio` session of a phone, or `/listen/ws` of a browser) reads from it at its own pace. The phone holds its session in a foreground service, apart from the deck connection.

**Tech Stack:** Rust (axum 0.8, `windows` WASAPI, tokio broadcast), Kotlin (OkHttp, AudioTrack), React 19.

**Spec:** docs/superpowers/specs/2026-12-25-deckstudio-phone-speaker-design.md

## Global Constraints

- Android minSdk 21; no new Android or C libraries; no new port.
- PCM 16-bit LE, 48000 Hz, 2 channels, 10 ms frames (960 samples, 1920 bytes).
- Audio plaintext = `0x01` + PCM. Every other plaintext is JSON.
- Browser listening is off by default; key = 16 random bytes, base64url; at most 8 browsers.
- `unsafe` only inside `deckstudio-audio`, each block with `// SAFETY:`.
- UI text in English; docs in Vietnamese except `protocol/PROTOCOL.md`.

## Review Focus

- A listener that stops reading must not delay the others (hub test with a lagging receiver).
- Revoking or re-pairing a phone while it listens closes its audio at once (server test).
- Turning browser listening off, or "New link", cuts browsers already listening (server test).
- Nothing playing on the computer: no frames arrive, the phone stays connected and recovers (JitterQueue test).
- The user taps Speaker off while a reconnect is pending: it must not come back (SpeakerLogic test).

---

### Task 1: Loopback capture

**Files:** Create `crates/deckstudio-audio/src/loopback.rs`, `crates/deckstudio-audio/src/win_loopback.rs`; modify `lib.rs`, `Cargo.toml`.

**Produces:**
```rust
pub const SAMPLE_RATE: u32 = 48_000; pub const CHANNELS: u16 = 2;
pub trait LoopbackSource: Send + Sync {
    fn supported(&self) -> bool;
    /// Blocks, handing over interleaved i16 until `stop` is set or the device fails.
    fn run(&self, stop: &AtomicBool, sink: &mut dyn FnMut(&[i16])) -> Result<(), AudioError>;
}
pub struct SystemLoopback; // Windows: WASAPI; elsewhere supported() == false
```

- [ ] `#[ignore]` hardware test `captures_what_is_playing`: play a quiet tone, assert ≥ 0.5 s of samples with a non-zero peak.
- [ ] Implement with `AUDCLNT_STREAMFLAGS_LOOPBACK | AUTOCONVERTPCM | SRC_DEFAULT_QUALITY`; compare the default endpoint id once a second and return `Ok` to be reopened when it changed.
- [ ] Run the hardware test on this machine; commit.

### Task 2: Speaker hub and settings

**Files:** Create `crates/deckstudio-core/src/speaker.rs`, `crates/deckstudio-core/src/speaker_store.rs`, tests in `crates/deckstudio-core/tests/speaker.rs`.

**Produces:**
```rust
pub type Frame = Arc<[i16]>; // 960 samples
pub enum ListenerKind { Phone { device_id: String }, Browser { ip: String } }
pub struct ListenerInfo { pub id: u64, pub kind: ListenerKind, pub since: u64 }
impl SpeakerHub {
    pub fn new(source: Arc<dyn LoopbackSource>, store: SpeakerStore) -> Arc<Self>;
    pub fn supported(&self) -> bool;
    pub fn join(self: &Arc<Self>, kind: ListenerKind) -> Result<Listener, JoinError>; // Unsupported | Full
    pub fn listeners(&self) -> Vec<ListenerInfo>;
    pub fn disconnect(&self, id: u64) -> bool;       // End::Asked
    pub fn drop_device(&self, device_id: &str);      // End::Dropped
    pub fn drop_all(&self);
    pub fn volume(&self, device_id: &str) -> u8; pub fn set_volume(&self, device_id: &str, pct: u8) -> Result<(), StoreError>;
    pub fn browser_key(&self) -> Option<String>;     // Some only while enabled
    pub fn set_browser_enabled(&self, on: bool) -> Result<(), StoreError>;
    pub fn new_browser_key(&self) -> Result<(), StoreError>;
    pub fn last_error(&self) -> Option<String>;
}
impl Listener { pub async fn next(&mut self) -> Next; } // Next::Frame(Frame) | Next::End(End)
```

- [ ] Tests: capture starts with the first listener and stops after the last; odd-sized chunks become 960-sample frames; a lagging listener skips and others get everything; a failing source is retried and reported; 9th browser is `Full`; settings survive a reload; a corrupt file keeps the file and leaves browsers off; disabling and re-keying end browser listeners only.
- [ ] Implement; commit.

### Task 3: `/audio`

**Files:** Modify `server.rs`, `protocol.rs`; create `server/audio.rs`; modify `protocol/PROTOCOL.md`; add fixtures `server.speaker.json`, `server.speakerStop.json`; tests in `tests/server_audio.rs`.

**Produces:** `AgentState::with_speaker(self, Arc<SpeakerHub>) -> Self`, `speaker(&self) -> Option<&Arc<SpeakerHub>>`; `ServerMessage::{Speaker { sample_rate, channels, frame_ms }, SpeakerStop {}}`; `ErrorCode::Unavailable`; `pub const AUDIO_FRAME: u8 = 1`.

- [ ] Tests: paired phone gets `welcome`, `speaker`, then frames equal to the source; volume 50 halves samples; wrong token refused; revoke and re-pair close it; `disconnect` sends `speakerStop`; unsupported → `error unavailable`; silence for the idle timeout closes; does not change `connected()`.
- [ ] Implement (TCP_NODELAY on the listener); commit.

### Task 4: Browser listening

**Files:** Create `server/listen.rs`, `server/listen.html`; tests in `tests/server_listen.rs`.

- [ ] Tests: `/listen` 404 while off, 200 with CSP and `no-store` while on; `/listen/ws` with the right key gets `{"sampleRate":48000,"channels":2}` then frames; wrong key or none in 5 s closes with 4401 and no audio; full closes 4429; PC disconnect closes 4000.
- [ ] Page: play/stop, volume, status, 100 ms target / 300 ms cap, reconnect except after 4000/4401; commit.

### Task 5: Phone

**Files:** Create `speaker/{JitterQueue,SpeakerLogic,Speaker,SpeakerService,PcmPlayer}.kt`, `panel/widgets/SpeakerWidget.kt`; modify `DeckConnection.kt`, `Messages.kt`, `AgentAddress.kt`, `PanelData.kt`, `WidgetFactory.kt`, `DeckActivity.kt`, manifest, strings.

- [ ] Tests: JitterQueue (prebuffer 120 ms, cap 300 → 120, rebuffer after empty); SpeakerLogic (off cancels a pending reconnect; `speakerStop`, rejection and `unavailable` stop for good; 10 minutes without a session stops); DeckConnection hands `0x01` frames to `onAudio` and reports a 404 as `NO_ENDPOINT`; fixtures.
- [ ] Implement; `testDebugUnitTest lintDebug assembleDebug`; commit.

### Task 6: Desktop

**Files:** Create `src-tauri/src/phone_audio_cmd.rs`, `src/lib/phoneAudio.ts` (+ test), `src/components/sections/PhoneAudioSection.tsx`, `src/components/widgets/SpeakerWidget.tsx`; modify `lib.rs`, `dirty.ts`, `App.tsx`, `panel.rs`, `panel.ts`, `demo.ts`, widget index.

**Produces:** commands `phone_audio`, `set_speaker_volume`, `disconnect_listener`, `set_browser_listening`, `new_browser_link`; widget type `speaker` (3×2, min 2×1, group Media).

- [ ] Tests for URL building and view labels; implement; commit.

### Task 7: Verify

- [ ] Whole Rust, UI and Android suites; run the desktop app isolated and listen from a real browser; review of the whole branch by a fresh reviewer; roadmap and README; commit.
