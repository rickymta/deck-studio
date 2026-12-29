# Microphone Driver Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Windows shows a microphone "DeckStudio Microphone" that carries the sound of the phone, proven in a virtual machine.

**Architecture:** A capture-only WaveRT driver, cut down from Microsoft's `simpleaudiosample`, reads from a ring buffer in the
kernel. The microphone plugin fills that ring through a private KS property and paces itself by how much is waiting there. The
rest of the plugin (mixing, drift, SoundStudio) stays as it is.

**Tech Stack:** C++17 with the WDK from NuGet, PortCls/WaveRT; Rust (`windows` crate) for the plugin; VMware Workstation 16.2.4.

**Spec:** `docs/superpowers/specs/2026-12-28-deckstudio-microphone-driver-design.md`

## Changed while building

- The driver is written small, in one file with the structure of the sample, instead of cutting the sample down: no WDF, timer,
  DPC or notifications. The sound is copied when Windows asks for the position. So the untouched sample is not built (Task 1,
  step 3), and there is no `common` or `adapter` file.
- Tasks 3 and 4 were done together: the test program writes the tone, so the kernel has no `DSMIC_TONE`.
- `tests/probe.cpp` (records, writes, measures, sends rubbish) replaces `record.ps1` and `feed.cpp`.
- The test machine starts with BIOS, which asks for no key press, and has no network and no sound device. IBRS, STIBP and SSBD are
  hidden from it: beside the hypervisor of Windows, VMware showed them on some processors only, and Windows stopped with 0x5D.
- `get-wdk.ps1` downloads the kit, for CI and other computers.
- The tests of the player are in `src/driver.rs`; the calls to Windows are in `src/win_driver.rs`.
- The files of the driver lie beside the plugin's program, not in a folder: DeckStudio unpacks no folders.
- `--uninstall` fails when the driver stays, as with the webcam: DeckStudio then keeps the plugin, and the user can try again.
- That a restart is needed is only written to the log: DeckStudio shows nothing after a setup that worked.
- An unchanged driver is not installed again, because Windows would give the microphone a new id.
- Why the driver is not used is in its own field, `driverError`: the cable works, so it is no `error`.

## Global Constraints

- Windows 11 x64 only. macOS and Linux builds and CI jobs do not change.
- There is no company to sign for, so tasks end before signing. The driver is never installed on the main PC, never put in a
  release file, and Secure Boot, test signing and the driver policy of the main PC are not touched.
- Without driver files beside the plugin program, `--install` does nothing, asks for nothing and succeeds.
- Only new virtual machines, under `D:\DeckStudio-VM`. The existing ones are not opened, changed or listed in scripts.
- Files taken from Microsoft keep their copyright line; `drivers/microphone/LICENSE` is the MS-PL text.
- Format 48000 Hz, 16 bit, 1 channel. Ring 200 ms (9600 samples). One `WRITE` at most 100 ms (4800 samples).
- Texts in the app are English.

## Review Focus

1. The plugin is killed while a program records → the program gets silence at once, never repeated old sound (Task 4).
2. A property call with a wrong size, odd byte count or null buffer → an error code, no crash (Task 4).
3. Two programs record, one stops → the other goes on without a gap (Task 4).
4. The computer sleeps while recording → sound returns after waking without reopening (Task 7).
5. The driver is newer or older than the plugin → the cable is used and the reason is shown (Task 5).

---

### Task 1: Build tools and virtual machine

**Files:**
- Create: `drivers/microphone/build.ps1`, `drivers/microphone/vm/new-vm.ps1`, `drivers/microphone/vm/autounattend.xml`,
  `drivers/microphone/vm/in-vm.ps1`, `drivers/microphone/README.md`
- Modify: `.gitignore` (add `/drivers/**/out/`)

**Interfaces:**
- Produces: `build.ps1 [-Test] [-Analyze]` → `drivers/microphone/out/{deckstudio-microphone.sys,.inf,.cat}`;
  `in-vm.ps1 -Run <script> [-Files <paths>] [-Restore]` → output and exit code of a script run as administrator in the VM.

- [ ] **Step 1:** Unpack the NuGet packages `Microsoft.Windows.WDK.x64`, `Microsoft.Windows.SDK.CPP` and
  `Microsoft.Windows.SDK.CPP.x64`, all 10.0.28000.3231, to `target/wdk/`. `build.ps1` calls `cl` and `link` of Visual Studio
  directly with these headers: no Visual Studio component is installed.
- [ ] **Step 2:** `new-vm.ps1` makes the VM: EFI, Secure Boot off, 4 CPUs, 8 GB, a growing 64 GB disk, HD Audio, NAT; installs
  Windows 11 (22H2, from an image whose path is a parameter) and VMware Tools unattended with a local account made for the
  test; turns on test signing; imports the test
  certificate; takes the snapshot `clean`.
- [ ] **Step 3:** Build the untouched `simpleaudiosample` and install it in the VM.
  Expected: `Get-PnpDevice` shows it with status `OK`, and its microphone is listed as a recording device.
- [ ] **Step 4:** Restore `clean`; commit the scripts (not the sample).

### Task 2: Ring buffer

**Files:**
- Create: `drivers/microphone/src/ring.h` (no kernel headers), `drivers/microphone/tests/ring_test.cpp`

**Interfaces:**
- Produces: `dsmic::Ring` with `void Reset()`, `void Write(const int16_t*, uint32_t count)`, `void Read(int16_t*, uint32_t count)`,
  `uint32_t Pending() const`, `uint64_t Consumed() const`, `uint32_t Dropped() const`. The caller holds the lock.

- [ ] **Step 1: Failing tests:** what is written comes out in order across the end of the ring; reading more than there is gives
  the rest and then zeros, and `Consumed` counts only real samples; writing 9600 + 100 keeps the newest 9600 and `Dropped() == 100`;
  after `Reset`, `Pending() == 0` and the next read is silent; `count == 0` changes nothing.
- [ ] **Step 2:** `build.ps1 -Test` → fails to compile. Implement. Run again → passes, also with `/fsanitize=address`.
- [ ] **Step 3:** Commit.

### Task 3: A microphone with the right name

**Files:**
- Create: `drivers/microphone/src/` (adapter, common, wave and topology miniports, stream, filter tables from the sample),
  `drivers/microphone/deckstudio-microphone.inx`, `drivers/microphone/LICENSE`, `drivers/microphone/tests/record.ps1`

**Interfaces:**
- Consumes: `build.ps1`, `in-vm.ps1`, `Ring`.
- Produces: device `ROOT\DeckStudioMicrophone`; `record.ps1 -Seconds n -Out file.wav [-Count n]` records it through WASAPI and
  fails if no recording device's name begins with `DeckStudio Microphone`.

- [ ] **Step 1:** Take the sample over; remove the speaker, the tone generator, `savedata`, and the volume and mute nodes.
  Topology pin category `KSNODETYPE_MICROPHONE`, pin name through `MediaCategories`.
- [ ] **Step 2:** `WriteBytes` of the stream reads from the `Ring` under a spin lock. For this task only, a build switch
  `DSMIC_TONE` lets the driver write a 440 Hz tone of amplitude 0.25 into the ring.
- [ ] **Step 3:** In the VM: `record.ps1 -Seconds 5`. Expected: 48000 Hz, peak 0.25 ± 0.01, no silent gap over 1 ms. Without
  `DSMIC_TONE`: only zeros. The slider and mute of Windows act on the recording.
- [ ] **Step 4:** `InfVerif /w` and `build.ps1 -Analyze` report nothing. Commit.

### Task 4: The way in

**Files:**
- Create: `drivers/microphone/src/interface.h`, `drivers/microphone/tests/feed.cpp`
- Modify: the wave miniport and its filter table

**Interfaces:**
- Produces, in `interface.h`: `DSMIC_INTERFACE_VERSION = 1`; the property set `KSPROPSETID_DeckStudioMicrophone`
  (a new GUID) with `DSMIC_PROPERTY_STATUS = 0` (get) and `DSMIC_PROPERTY_WRITE = 1` (set, 16-bit samples);
  `struct DSMIC_STATUS { uint32_t version, recording, pending, dropped; uint64_t consumed; }`.

- [ ] **Step 1: Failing test in the VM:** `feed.exe tone` writes a 1 kHz tone while `record.ps1` records. Expected: the tone, no gaps.
- [ ] **Step 2:** Implement both properties. `WRITE` refuses 0 bytes, odd sizes and more than 9600 bytes with
  `STATUS_INVALID_PARAMETER`; `STATUS` refuses a buffer that is too small with `STATUS_BUFFER_TOO_SMALL`. The ring is reset when
  the stream goes to `KSSTATE_RUN` for the first time.
- [ ] **Step 3:** `feed.exe rubbish` sends 10,000 random sizes and contents: every call returns, the driver still records.
- [ ] **Step 4:** Kill `feed.exe` while recording: silence within 200 ms. Two recorders, one stops: the other has no gap.
- [ ] **Step 5:** Commit.

### Task 5: The plugin plays into it

**Files:**
- Create: `plugins/microphone/src/driver.rs`, `plugins/microphone/tests/driver.rs`
- Modify: `outputs.rs`, `win.rs`, `lib.rs`, `src/lib/microphone.ts` with its tests, `protocol/PLUGINS.md`, `docs/guide.md`

**Interfaces:**
- Consumes: `interface.h`, mirrored in Rust.
- Produces: `trait Device { fn status(&self) -> Result<Status, String>; fn write(&self, samples: &[i16]) -> Result<(), String>; }`;
  `fn missing(waiting: u32) -> usize` with `LEVEL = 1200` samples (25 ms), tuned in Task 7;
  `driver::Player<D: Device>` implementing `Stream`; `Output::driver(id: String) -> Output` with `cable == true`, `own() == true`,
  `recording == Some("DeckStudio Microphone")`.

- [ ] **Step 1: Failing tests:** `choose` prefers the driver over every cable, but not over an output the user chose; a fake device
  that is polled late, once by 40 ms, gets back to 25 ms waiting and no higher; nothing is written while `recording == 0`; every new
  recording begins with a new `Feed`; an error of the device becomes `failure()`; version 2 is not listed and the error reads
  "The DeckStudio microphone belongs to another version. Remove the Microphone plugin and install it again."
- [ ] **Step 2:** Implement: a thread with `hurry()` polls every 10 ms. `WindowsOutputs::list` adds the driver when it is found and
  leaves its recording end out of the search for cable ends.
- [ ] **Step 3:** `cargo test -p deckstudio-microphone`, clippy, fmt, `pnpm test`, `pnpm lint`, `pnpm build` pass. Commit.

### Task 6: Installing with the plugin

**Files:**
- Create: `plugins/microphone/src/setup.rs`
- Modify: `plugins/microphone/src/main.rs`, `plugins/microphone/plugin.json` (`"setup": true`),
  `plugins/microphone/tests/stdio.rs` (`the_manifest_fits`)

**Interfaces:**
- Produces: `setup::install() -> Result<(), String>`, `setup::uninstall() -> Result<(), String>`, called for `--install` and
  `--uninstall`. The administrator part is shared with the webcam plugin's `elevated` and `as_administrator`, moved to
  `crates/deckstudio-plugin/src/win_setup.rs`.

- [ ] **Step 1: Failing test:** without driver files beside the program, both succeed and change nothing.
- [ ] **Step 2:** Implement: add the package, create the device `ROOT\DeckStudioMicrophone` if there is none, update it if there is;
  put the default recording device back if Windows changed it. A refused permission or a failed driver is logged and still succeeds.
  Uninstalling removes the device and the package.
- [ ] **Step 3:** In the VM: install, install again, uninstall. Expected: one device, one device, none; the default microphone is
  the one from before. With the permission refused: the plugin stays installed.
- [ ] **Step 4:** Tests of both plugins pass. Commit.

### Task 7: Endurance

**Files:**
- Create: `drivers/microphone/tests/endurance.ps1`, `drivers/microphone/RESULTS.md`
- Modify: `.github/workflows/ci.yml` (a Windows job: `build.ps1`, `build.ps1 -Test`, `build.ps1 -Analyze`)

- [ ] **Step 1:** With Driver Verifier (standard settings) on: 200 times install/uninstall; 200 times open/close while the plugin
  feeds; one hour of recording; sleep and wake while recording. Independent runs use clones of the VM side by side, two at most.
  Expected: no bug check, no lost sample in the hour, pool use of the driver's tag back to its start.
- [ ] **Step 2:** Measure the delay from `write` to the recorder; choose the smallest `LEVEL` without gaps in 10 minutes.
- [ ] **Step 3:** In the VM, a page in Edge using `getUserMedia` shows and records "DeckStudio Microphone" fed by the real plugin,
  with the SoundStudio pipe open at the same time.
- [ ] **Step 4:** Write what was measured to `RESULTS.md`. Commit. A review of the whole branch follows.

## Not in this plan

Signing, the test on the main PC with Telegram, Meet and Vanguard, and the release. They wait for a company that can sign.
