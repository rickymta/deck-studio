# Webcam preview Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task.

**Goal:** A small always-on-top window that shows the phone's camera while it sends.

**Architecture:** The webcam plugin answers a new call `preview` with a small JPEG, made on its own thread. The desktop
app follows the plugin's state and opens or closes the window. The page in it asks for one picture at a time.

**Tech Stack:** Rust, Tauri 2, React 19, `image` (JPEG).

**Spec:** `docs/superpowers/specs/2026-12-26-deckstudio-webcam-preview-design.md`

## Global Constraints

- UI text in English. Windows 11 only. No change to the phone or its protocol.
- Picture 640 wide, at most 15 per second. Decoding goes on 3 s after the last call. The window closes 5 s after the camera stops.

## Review Focus

- The phone's Wi-Fi drops for 2 s: the window stays; one the user closed stays closed.
- Closing the preview must not hide the main window or tell the UI that it is hidden.
- The screen the window was on is unplugged: it opens at the default place.
- A program leaves the camera while the preview is open: the preview goes on, and the reverse.
- The settings file is broken: defaults, and the window still opens.

### Task 1: Plugin call `preview`

**Files:** create `plugins/webcam/src/preview.rs`; modify `app.rs`, `win/run.rs`, `lib.rs`, `tests/stream.rs`, `protocol/PLUGINS.md`.

**Produces:** `preview {seen: number | null}` → `{number, image: base64 JPEG | null}`; `image` is `null` when there is no
picture, the result is `null` when nothing changed for 500 ms.

- [x] Tests in `app.rs`: a call starts decoding and asks for a key frame; `inUse` stays false; it ends after 3 s; a program
      and the preview do not end each other.
- [x] Test in `preview.rs`: colours survive NV12 → JPEG; in `stream.rs`: a picture arrives without any program.
- [x] Implement; `cargo test -p deckstudio-webcam`.

### Task 2: The window

**Files:** create `src-tauri/src/webcam_preview.rs`, `src-tauri/capabilities/webcam-preview.json`; modify `src-tauri/src/lib.rs`.

**Produces:** commands `show_webcam_preview()`, `webcam_preview_auto() -> bool`, `set_webcam_preview_auto(on)`; window label
`webcam-preview`; file `webcam-preview.json`.

- [x] Tests of the pure `Follow` (open, dismissed, short gap, stop, auto off) and of `visible_on` (monitor gone).
- [x] Implement; `cargo test -p deckstudio-desktop`.

### Task 3: The page and the Webcam section

**Files:** create `src/components/WebcamPreview.tsx`, `src/lib/webcamPreview.ts` and its test; modify `src/main.tsx`,
`WebcamSection.tsx`, `WebcamPage.tsx`, `src/lib/demo.ts`.

- [x] Test of the loop: one call at a time, at most 15 per second, goes on after an error, stops when told.
- [x] Implement; `pnpm test`, `pnpm lint`, `pnpm build`.

### Task 4: Try it, and the docs

- [x] Run the app with its own configuration folder and a simulated phone; look at the window.
- [x] `docs/guide.md`.
