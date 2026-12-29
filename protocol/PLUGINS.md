# DeckStudio plugins v1

A plugin is a program of its own that DeckStudio (the _host_) starts and talks to. Only official
plugins exist, each released with, and only run by, the same DeckStudio version. The Rust types and the
framing are in `crates/deckstudio-plugin`; that crate is the reference when this text is unclear.

## Files

A plugin is a folder `<config dir>/plugins/<id>/` with `plugin.json` and everything it needs. Its
settings live elsewhere, in `<config dir>/plugin-data/<id>/`, and survive updates and removal.

```json
{
  "id": "webcam",
  "name": "Webcam",
  "version": "0.0.5",
  "protocol": 1,
  "program": "deckstudio-webcam.exe",
  "setup": true
}
```

- `id` matches `[a-z][a-z0-9-]{0,31}`. `program` is a bare file name.
- With `setup`, the host runs `<program> --install` after unpacking and `<program> --uninstall` before
  deleting the folder, and waits. Exit code 0 is success. A program that needs administrator rights
  asks for them itself. `--install` over an older install must work.
- The release file is `deckstudio-plugin-<id>_<version>_<target>.zip` (`target` is the Rust target
  triple) with these files at the top level. The app carries the SHA-256 of every plugin file of its
  release and refuses anything else.

## Host ↔ plugin

The host starts `program` in its folder without a window. Frames go over stdin (host → plugin) and
stdout (plugin → host); stderr goes to DeckStudio's log. Nothing else may be printed to stdout.

```
length: u32 LE   bytes that follow, at most 4 MiB
kind:   u8       0 = JSON message, 1 = phone data
kind 0: UTF-8 JSON
kind 1: stream: u32 LE, then raw bytes
```

| Direction | `type` | Fields | Meaning |
|---|---|---|---|
| host → plugin | `hello` | `protocol`, `appVersion`, `dataDir` | First message. The folder `dataDir` exists |
| plugin → host | `ready` | — | Answer to `hello`, within 10 s |
| host → plugin | `call` | `id`, `method`, `params` | A user action in the desktop window |
| plugin → host | `reply` | `id`, `result` or `error` | Answer to `call`; `error` is a sentence for the user |
| plugin → host | `state` | `state` | What the plugin's page shows; replaces the one before |
| host → plugin | `open` | `stream`, `deviceId`, `deviceName` | A phone opened `/plugin/<id>` |
| either | `close` | `stream` | The phone left, or the plugin sends it away |
| plugin → host | `tell` | `deviceId`, `data` | Passed to the phone on `/ws` as `pluginMessage`; dropped if it is not connected |
| host → plugin | `shutdown` | — | Exit within 3 s or be killed. The end of stdin means the same |

- Stream numbers are never reused while a plugin runs. Data for a closed stream is ignored.
- Video must not pile up: when a plugin does not keep up, the host drops the connection of that
  phone instead of buffering more than 8 MiB.
- A plugin that ends by itself is started again after 1, 5 and 30 s, then marked as failed until the
  user turns it off and on.

## Phone ↔ plugin

See "Plugins" in `PROTOCOL.md`: `plugins` and `pluginMessage` on `/ws`, and `/plugin/<id>`.

## Desktop window

The pages of official plugins are part of the app and shown only while the plugin is installed and on.

| Tauri command | Result |
|---|---|
| `plugins()` | every known plugin: `{id, name, description, builtIn, supported, installed, enabled, status, error, state}` |
| `plugin_call(id, method, params)` | the `result`, or the `error` as the failure |
| `install_plugin(id)`, `uninstall_plugin(id)`, `enable_plugin(id, on)` | — |

`status` is `"off"`, `"installing"`, `"starting"`, `"running"` or `"failed"`; `state` is the last `state`
message or `null`. The event `plugins-changed` (no payload) says that `plugins()` would differ.

## Webcam (`webcam`)

`tell` / `pluginMessage` data, computer → phone: `{"type":"start"}` — open `/plugin/webcam` and send the
camera, after asking the user for the camera permission if needed.

Plugin data on `/plugin/webcam`. The first byte is the kind; numbers are big-endian.

| Direction | Bytes |
|---|---|
| phone → plugin | `0x00`, JSON `{"type":"format","codec":"h264","width","height","fps","rotation","facing"}` — before the first picture and after every change |
| phone → plugin | `0x01`, `flags: u8` (bit 0: key frame), `pts: u64` µs, one H.264 access unit in Annex B. Every key frame starts with SPS and PPS |
| plugin → phone | `0x00`, JSON `{"type":"settings","width","height","fps","bitrate","facing"}` — first message, and after every change; the phone uses the nearest it can. A `facing` equal to the one before does not undo a switch made on the phone |
| plugin → phone | `0x00`, JSON `{"type":"keyframe"}` — send a key frame now |
| plugin → phone | `0x00`, JSON `{"type":"stop"}` — stop the camera; do not reconnect |

- `width` × `height` is the coded picture, landscape. `rotation` (0, 90, 180, 270) is how far the plugin
  turns it clockwise so that it is upright. `facing` is `"back"` or `"front"`.
- No B-frames; a key frame at least every 2 s. The phone drops pictures up to the next key frame
  when more than 500 ms of them wait to be sent.

`call` methods and `state`, for the page in the desktop window:

| `method` | `params` | |
|---|---|---|
| `start` | `{deviceId}` | ask this phone for its camera; another one sending is stopped |
| `stop` | `{}` | |
| `settings` | `{width, height, fps, bitrate, facing, mirror}` | saved; all fields required |
| `preview` | `{seen: number \| null}` | a small picture as programs get it, for the preview window: `{number, image}`. `image` is a JPEG in Base64, or `null` when there is none. `seen` is the `number` of the picture before; the result is `null` when there is no other one within 500 ms |

`state`: `{camera: "ready" | "error", error: string | null, source: null | {deviceId, name, width, height,
fps, facing}, inUse: bool, settings}`. `fps` is measured. `source.facing` is the camera that the phone uses,
`null` until it says so; it can be switched on the phone, which leaves `settings` as they are.
`inUse` says whether a program has the camera open; the preview does not count.

## Microphone (`microphone`)

The phone is the microphone of the computer; sound never goes the other way here.

`tell` / `pluginMessage` data, computer → phone: `{"type":"start"}` — open `/plugin/microphone` and send the
microphone, after asking the user for the permission if needed.

Plugin data on `/plugin/microphone`. The first byte is the kind; numbers are big-endian, samples
little-endian.

| Direction | Bytes |
|---|---|
| phone → plugin | `0x00`, JSON `{"type":"format","codec":"pcm16","sampleRate","channels","frameMs"}` — before the first sound; always 48000, 1, 10 in this version |
| phone → plugin | `0x01`, `pts: u64` µs, one frame of 16-bit samples |
| plugin → phone | `0x00`, JSON `{"type":"settings","noiseSuppression"}` — first message, and after every change. The phone opens the microphone only after the first one |
| plugin → phone | `0x00`, JSON `{"type":"stop"}` — stop the microphone; do not reconnect |

- The phone drops sound instead of sending it late: never more than 200 ms wait to be sent.
- The plugin plays the sound into an output device that programs see as a microphone (VB-CABLE: it plays
  into "CABLE Input", programs record "CABLE Output"; SoundStudio and the user can rename both). It never picks an ordinary speaker by itself.
- While [SoundStudio](https://github.com/rickymta/sound-studio) wants the phone, it has the named pipe
  `\\.\pipe\SoundStudio-phone` open. The plugin then writes there, and plays only into a virtual cable other than the ordinary VB-CABLE, which
  carries the music of SoundStudio: 8 bytes `DSMIC1\0\0`, then
  16-bit samples, little-endian, one channel at 48 kHz, 10 ms at a time. When the pipe closes, it plays as before.

| `method` | `params` | |
|---|---|---|
| `start` | `{deviceId}` | ask this phone for its microphone; another one sending is stopped |
| `stop` | `{}` | |
| `settings` | `{output, gain, muted, noiseSuppression}` | saved; all fields required. `output` is a device id or `null` for the virtual cable that was found, `gain` is in percent, 0–400 |

`state`: `{outputs: [{id, name, virtual, recording}], output: null | {id, name, virtual, recording}, error: string | null, driverError: string | null, soundStudio: boolean,
source: null | {deviceId, name}, level: 0–100, settings}`. `recording` is what programs now call the end of the
cable they record, without the name of its driver, or `null`; a cable other than VB-CABLE is named “DeckStudio Microphone” there when the phone first plays into
it, unless the user has renamed it. `driverError` is why
DeckStudio's own microphone is not among `outputs` although it is installed. `soundStudio` says that the sound goes straight there; `output` is then `null` unless it gets
the sound as well. It is also `null` when no virtual cable is installed and none was chosen. `level` is the loudness now, sent at most 10 times a second and only while sound arrives.
