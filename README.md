<div align="center">

<img src="app-icon.svg" width="96" alt="">

# DeckStudio

**Turn an old Android phone into a control deck for your computer: buttons, live widgets, speaker, webcam and microphone.**

[![Latest release](https://img.shields.io/github/v/release/rickymta/deck-studio)](https://github.com/rickymta/deck-studio/releases/latest)
[![CI](https://github.com/rickymta/deck-studio/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/rickymta/deck-studio/actions/workflows/ci.yml)

[Download](https://github.com/rickymta/deck-studio/releases/latest) ·
[Get started](#get-started) ·
[Features](#features) ·
[Guide](docs/guide.md) ·
[Changelog](CHANGELOG.md)

<img src="docs/images/home.png" width="860" alt="The Home page on the phone: clock with phone battery, weather, now playing, CPU, GPU, RAM and network">

</div>

DeckStudio has two parts: an app for your computer and an app for your phone (Android 5 or later, so that old phone in the
drawer is fine). The computer keeps the layout and does the work; the phone shows it and takes your taps. They talk to each
other directly over your own network, encrypted, with no account and no cloud server.

## Features

### Buttons for everything you do often

<p>
<img src="docs/images/office-call.png" width="49%" alt="Button page for office work and calls">
<img src="docs/images/dev.png" width="49%" alt="Button page for developers">
</p>

One tap on the phone can:

- press a **keyboard shortcut** (tap or hold), type a **text**, open a **program** or a **website**;
- control **media** and the **volume** with a slider, mute the speakers or the microphone;
- control **OBS Studio**: switch scenes, record, stream, mute an input, show or hide a source;
- play a **sound**, start a **Pomodoro timer**, show live **CPU, RAM, GPU or network** numbers;
- change the screen **brightness**, put the computer to **sleep, restart or shut it down** (held for 1.5 s, so never by
  accident), or run a **command** that you confirmed on the computer.

Buttons show the real state: they light up while OBS records or the microphone is muted, also when you change it on the
computer. Use your own images, short text or the built-in icons, group buttons into sets and folders, and start from ready-made
sets for Office, streaming, meetings, windows, system and development.

### Pages of live widgets

<p>
<img src="docs/images/system.png" width="49%" alt="System page with CPU, GPU, memory and network charts">
<img src="docs/images/planner.png" width="49%" alt="Planner page with clock, weather, calendar and to-do list">
</p>

Swipe between pages that you put together yourself from 15 widgets:

| Group              | Widgets                                                           |
| ------------------ | ----------------------------------------------------------------- |
| Time               | Clock with the phone's battery, world clocks, countdown, calendar |
| Day                | Weather with a 5-day forecast, to-do list, note                   |
| Computer           | Metric tile, one-hour chart, memory and disks, top processes      |
| Media              | Now playing with cover and controls, speaker                      |
| Phone and controls | Phone battery, button grid                                        |

To-dos remind you on the computer and on the phone, and both warn you when the phone's battery gets low.

### The phone as speaker, webcam and microphone

<img src="docs/images/bubble.png" alt="The bubble on the phone: speaker with volume, webcam and microphone">

- **Wireless speaker**: hear the computer on one or several phones at once, or send them only **one tab of Chrome or Edge**.
  Devices without the app can listen in a browser, if you allow it.
- **Webcam**: programs such as Zoom, Teams and OBS see a camera named **DeckStudio Webcam**. Front or back camera, up to
  Full HD and 30 pictures per second. A small **preview window** on the computer opens by itself, so you see what the camera
  sees.
- **Microphone**: use the phone in calls and recordings, with mute, volume and noise reduction. With
  [SoundStudio](https://github.com/rickymta/sound-studio) 0.0.3 or later you can also hear it straight in your headphones.

On the phone all three are in one **bubble** that floats above every page, together with the phone's own volume. It shows what
is on, and stays clearly visible for as long as the camera or the microphone is. **Disconnect** in it leaves the computer; the
phone stays paired.

### Arrange everything on the computer

<p>
<img src="docs/images/pages-editor.png" width="49%" alt="The Phone screen page with a live preview of the phone">
<img src="docs/images/buttons-editor.png" width="49%" alt="A button and its settings on the Phone screen page">
</p>

Drag and resize widgets in a live preview of the phone, or start from a template. Press **Save** and every connected phone
changes at once. Connect several phones if you like.

### Only the parts you want

DeckStudio is made of plugins. Turn off what you do not use (phone audio, OBS, hardware monitor, now playing, weather,
planner) and install the webcam and the microphone when you need them. Downloads come from this project's releases and are
checked before they are installed.

### Private by design

- **Pair once** with a QR code that works one time, for two minutes. You can remove a phone at any time.
- **Everything the two apps send each other is encrypted** (AES-256-GCM). Listening in a
  browser is not encrypted, and is off until you turn it on.
- **Local network only**: the computer refuses connections from the internet.
- The internet is used for the weather (from [Open-Meteo](https://open-meteo.com), which gets the city you search for and its
  location) and for plugins you install.

## What works where

Windows is the main platform. The phone app needs Android 5.0 or later; there is no iPhone app.

| Feature                                          | Windows        | macOS | Linux |
| ------------------------------------------------ | -------------- | ----- | ----- |
| Shortcuts, text, programs, websites, sounds, OBS | Yes            | Yes   | Yes   |
| Pages and widgets                                | Yes            | Yes¹  | Yes¹  |
| System volume and mute                           | Yes            | Yes   | No    |
| Media keys                                       | Yes            | No    | Yes   |
| Sleep, restart, shut down                        | Yes            | Yes   | No    |
| Screen brightness                                | Yes            | No    | No    |
| Phone as speaker                                 | Yes            | No    | No    |
| Phone as webcam (plugin)                         | Windows 11     | No    | No    |
| Phone as microphone (plugin)                     | With VB-CABLE² | No    | No    |

¹ Now playing shows the song on Windows only. GPU readings need an NVIDIA card. A sensor that cannot be read shows "—".\
² [VB-CABLE](https://vb-audio.com/Cable/) is a separate program by VB-Audio ([www.vb-cable.com](https://www.vb-cable.com)). The
Windows installer brings it unchanged and asks before it installs it; you can also do it later in **Phones**. VB-CABLE is a
donationware, all participations are welcome. **Companies and other organizations** that deploy it must buy licenses from VB-Audio,
see their [terms](https://vb-audio.com/Services/licensing.htm). It stays when you uninstall DeckStudio, because other programs may
use it.

macOS and Linux have been tested much less than Windows.

## Get started

1. **Install the app on the computer.** Download it from the
   [latest release](https://github.com/rickymta/deck-studio/releases/latest):

   | Computer            | File                                |
   | ------------------- | ----------------------------------- |
   | Windows             | `…_windows-x64-setup.exe` or `.msi` |
   | macOS Apple Silicon | `…_macos-aarch64.dmg`               |
   | macOS Intel         | `…_macos-x64.dmg`                   |
   | Linux x64           | `.deb`, `.rpm` or `.AppImage`       |

   The files are not signed yet, so the system warns you: on Windows choose **More info → Run anyway**; for macOS see the
   [install notes](docs/release.md#bản-không-ký) (in Vietnamese). When Windows Firewall asks, allow **Private networks**.
   macOS also asks for the Accessibility permission, which the buttons need.

2. **Install the app on the phone.** Connect the phone to the same Wi-Fi. In DeckStudio on the computer open **Phones → Add
   phone → Get the phone app** and scan the QR code with the phone. Allow installing apps from your browser if Android asks. The APK is also
   on the release page.

3. **Pair them.** Choose **Add phone** on the computer and **Scan QR to pair** on the phone. From now on the phone connects by
   itself.

4. **Make it yours.** Change the pages, widgets and buttons in **Phone screen**, then press **Save**.

5. **Use the phone as webcam or microphone (optional).** Install **Webcam** or **Microphone** in **Phones**, then start it
   there or from the bubble on the phone. The microphone needs VB-CABLE²: say yes when the Windows installer offers it, or choose
   **Install VB-CABLE** in **Phones**, then restart the computer.

Every option is explained in the [guide](docs/guide.md).

## Good to know

- Update the computer and the phone together. The APKs do not have a fixed signing key yet, so Android may ask you to uninstall
  the old app first; pair the phone again after that.
- With one phone as speaker **and** microphone, the microphone picks up the speaker. Use headphones, or turn the speaker off
  during a call.
- Closing the window keeps DeckStudio running in the system tray, so that phones stay connected. Use **Quit** there to stop it.

## Development

The desktop app is Rust and [Tauri 2](https://tauri.app) with a React interface, the phone app is Kotlin.

You need Rust (stable), Node 22 with pnpm 9, JDK 21 and the Android SDK (platform 36); on Linux also the
[Tauri system libraries](https://tauri.app/start/prerequisites/#linux) and `libxdo-dev`.

```sh
pnpm install
pnpm tauri dev     # the desktop app with hot reload
pnpm dev           # only its interface, with demo data, at http://localhost:1460

cd android
./gradlew installDebug   # the phone app, on a connected device
```

Checks, also run by CI:

```sh
pnpm lint && pnpm test && pnpm build
cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
cd android && ./gradlew test lint assembleDebug
```

Keep the minor version of `@tauri-apps/api` in `package.json` equal to that of the `tauri` crate, or `pnpm tauri build` fails.

| Folder                              | Contents                                                            |
| ----------------------------------- | ------------------------------------------------------------------- |
| `src/`                              | Interface of the desktop app (React, TypeScript)                    |
| `src-tauri/`                        | The desktop app: window, tray, commands                             |
| `crates/deckstudio-core/`           | Server for the phones, actions, widgets, plugin host                |
| `plugins/`                          | Webcam and microphone plugins                                       |
| `android/`                          | Phone app (Kotlin)                                                  |
| [`protocol/`](protocol/PROTOCOL.md) | How the phone, the computer and [plugins](protocol/PLUGINS.md) talk |

More: [guide](docs/guide.md), [releases](docs/release.md) and [roadmap](docs/roadmap.md) (the last two in Vietnamese).

## Credits

- The idea of using the phone as a speaker comes from [RustyRelay](https://github.com/Sujalx77/RustyRelay). No code was copied.
- Weather data by [Open-Meteo](https://open-meteo.com).

DeckStudio is an independent project. It is not affiliated with or endorsed by Elgato, OBS, VB-Audio or the other products
named here. The Windows installer contains the original VB-CABLE package, Copyright V. Burel, under
[the terms of VB-Audio](https://vb-audio.com/Services/licensing.htm); its license is in `vb-cable\readme.txt` in the folder of the app.
