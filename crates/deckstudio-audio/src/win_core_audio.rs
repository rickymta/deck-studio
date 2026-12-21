//! Windows backend: Core Audio (`IMMDeviceEnumerator` → default endpoint →
//! `IAudioEndpointVolume`).
//!
//! COM lives on one dedicated thread (`CoInitializeEx` once, `CoUninitialize`
//! when the thread ends). Calls are commands over a channel with a 2 s reply
//! timeout, like `RodioOut` in the sound crate. Every command looks up the
//! current default device again, so switching to headphones is picked up on
//! the next read.
#![allow(unsafe_code)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    EDataFlow, ERole, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eCommunications, eConsole,
    eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::core::HRESULT;

use crate::{AudioError, percent_to_scalar, scalar_to_percent};

const REPLY_TIMEOUT: Duration = Duration::from_secs(2);
/// `HRESULT_FROM_WIN32(ERROR_NOT_FOUND)`, what Core Audio returns when there
/// is no default endpoint of the requested kind.
const E_NOTFOUND: HRESULT = HRESULT(0x8007_0490_u32 as i32);

#[derive(Clone, Copy)]
enum Cmd {
    Volume,
    SetVolume(u8),
    Muted,
    SetMuted(bool),
    MicMuted,
    SetMicMuted(bool),
}

enum Value {
    Level(u8),
    Flag(bool),
    Done,
}

struct Request {
    cmd: Cmd,
    /// The caller stops waiting at this instant; a request still queued after
    /// it is dropped unexecuted, so a late `set` cannot surprise the user.
    deadline: Instant,
    reply: Sender<Result<Value, AudioError>>,
}

pub(crate) struct Backend {
    tx: Mutex<Option<Sender<Request>>>,
}

impl Backend {
    pub(crate) fn new() -> Self {
        Self {
            tx: Mutex::new(spawn_worker()),
        }
    }

    fn call(&self, cmd: Cmd) -> Result<Value, AudioError> {
        let (reply, rx) = mpsc::channel();
        {
            let mut guard = self.tx.lock().unwrap_or_else(|e| e.into_inner());
            let request = Request {
                cmd,
                deadline: Instant::now() + REPLY_TIMEOUT,
                reply,
            };
            // A dead worker (it only ends if COM setup failed or the channel
            // broke) is replaced once.
            let mut request = Some(request);
            for _ in 0..2 {
                if guard.is_none() {
                    *guard = spawn_worker();
                }
                let Some(tx) = guard.as_ref() else { break };
                match tx.send(request.take().expect("request is set")) {
                    Ok(()) => break,
                    Err(mpsc::SendError(back)) => {
                        request = Some(back);
                        *guard = None;
                    }
                }
            }
            if request.is_some() {
                return Err(AudioError::Backend("audio thread is not running".into()));
            }
        }
        match rx.recv_timeout(REPLY_TIMEOUT) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(AudioError::Backend("timeout".into())),
            // The worker ended (COM init failed); the next call respawns it.
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err(AudioError::Backend("audio thread stopped".into()))
            }
        }
    }

    pub(crate) fn volume(&self) -> Result<u8, AudioError> {
        match self.call(Cmd::Volume)? {
            Value::Level(v) => Ok(v),
            _ => Err(unexpected()),
        }
    }

    pub(crate) fn set_volume(&self, v: u8) -> Result<(), AudioError> {
        self.call(Cmd::SetVolume(v)).map(drop)
    }

    pub(crate) fn muted(&self) -> Result<bool, AudioError> {
        flag(self.call(Cmd::Muted)?)
    }

    pub(crate) fn set_muted(&self, m: bool) -> Result<(), AudioError> {
        self.call(Cmd::SetMuted(m)).map(drop)
    }

    pub(crate) fn mic_muted(&self) -> Result<bool, AudioError> {
        flag(self.call(Cmd::MicMuted)?)
    }

    pub(crate) fn set_mic_muted(&self, m: bool) -> Result<(), AudioError> {
        self.call(Cmd::SetMicMuted(m)).map(drop)
    }
}

fn flag(v: Value) -> Result<bool, AudioError> {
    match v {
        Value::Flag(b) => Ok(b),
        _ => Err(unexpected()),
    }
}

fn unexpected() -> AudioError {
    AudioError::Backend("unexpected reply from audio thread".into())
}

fn spawn_worker() -> Option<Sender<Request>> {
    let (tx, rx) = mpsc::channel::<Request>();
    let spawned = std::thread::Builder::new()
        .name("deckstudio-com".into())
        .spawn(move || worker(rx));
    match spawned {
        Ok(_) => Some(tx),
        Err(e) => {
            tracing::error!("cannot spawn COM audio thread: {e}");
            None
        }
    }
}

/// Uninitializes COM when the thread ends, however it ends.
struct ComGuard;

impl Drop for ComGuard {
    fn drop(&mut self) {
        // SAFETY: paired with the successful `CoInitializeEx` on this same
        // thread in `worker`; the guard is only created after it succeeded.
        unsafe { CoUninitialize() };
    }
}

fn worker(rx: mpsc::Receiver<Request>) {
    // SAFETY: plain FFI call on a thread that has not initialized COM yet.
    let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if init.is_err() {
        // Leaving drops `rx`: pending and future sends fail, and `call`
        // spawns a fresh worker (which retries COM) on the next command.
        tracing::error!("CoInitializeEx failed: {init:?}");
        return;
    }
    let _guard = ComGuard;
    while let Ok(req) = rx.recv() {
        if Instant::now() >= req.deadline {
            tracing::debug!("dropping an audio command that waited past its deadline");
            continue; // the caller already got a timeout
        }
        let result = match catch_unwind(AssertUnwindSafe(|| execute(req.cmd))) {
            Ok(r) => r,
            Err(_) => {
                tracing::error!("panic while handling an audio command");
                Err(AudioError::Backend("internal error".into()))
            }
        };
        let _ = req.reply.send(result);
    }
}

/// A default endpoint's volume interface and device id. The id lets the mic
/// code skip the second device when `eConsole` and `eCommunications` are the
/// same one; `None` (unreadable id) counts as a different device.
struct Endpoint {
    volume: IAudioEndpointVolume,
    id: Option<String>,
}

fn map_err(e: windows::core::Error) -> AudioError {
    if e.code() == E_NOTFOUND {
        AudioError::NoDevice
    } else {
        AudioError::Backend(e.to_string())
    }
}

fn endpoint(flow: EDataFlow, role: ERole) -> Result<Endpoint, AudioError> {
    // SAFETY: COM is initialized on this thread (`worker`); every call below
    // uses valid arguments and the returned interfaces are owned smart
    // pointers released on drop.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(map_err)?;
        let device = enumerator
            .GetDefaultAudioEndpoint(flow, role)
            .map_err(map_err)?;
        // A device whose id cannot be read still works; it just counts as a
        // different device (`None`), so a failed `GetId` never fails the command.
        let id = match device.GetId() {
            Ok(raw) => {
                let id = raw.to_string().ok();
                // SAFETY: `GetId` documents the string as CoTaskMem-allocated
                // and owned by the caller; `raw` is not used afterwards.
                CoTaskMemFree(Some(raw.0.cast_const().cast()));
                id
            }
            Err(e) => {
                tracing::debug!("cannot read the audio device id: {e}");
                None
            }
        };
        let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).map_err(map_err)?;
        Ok(Endpoint { volume, id })
    }
}

fn execute(cmd: Cmd) -> Result<Value, AudioError> {
    match cmd {
        Cmd::Volume => {
            let ep = endpoint(eRender, eConsole)?;
            // SAFETY: `ep.volume` is a live interface owned by `ep`.
            let scalar = unsafe { ep.volume.GetMasterVolumeLevelScalar() }.map_err(map_err)?;
            Ok(Value::Level(scalar_to_percent(scalar)))
        }
        Cmd::SetVolume(v) => {
            let ep = endpoint(eRender, eConsole)?;
            // SAFETY: live interface; a null event context is allowed.
            unsafe {
                ep.volume
                    .SetMasterVolumeLevelScalar(percent_to_scalar(v), std::ptr::null())
            }
            .map_err(map_err)?;
            Ok(Value::Done)
        }
        Cmd::Muted => {
            let ep = endpoint(eRender, eConsole)?;
            // SAFETY: live interface owned by `ep`.
            let m = unsafe { ep.volume.GetMute() }.map_err(map_err)?;
            Ok(Value::Flag(m.as_bool()))
        }
        Cmd::SetMuted(m) => {
            let ep = endpoint(eRender, eConsole)?;
            // SAFETY: live interface; a null event context is allowed.
            unsafe { ep.volume.SetMute(m, std::ptr::null()) }.map_err(map_err)?;
            Ok(Value::Done)
        }
        Cmd::MicMuted => {
            let ep = endpoint(eCapture, eConsole)?;
            // SAFETY: live interface owned by `ep`.
            let m = unsafe { ep.volume.GetMute() }.map_err(map_err)?;
            Ok(Value::Flag(m.as_bool()))
        }
        Cmd::SetMicMuted(m) => {
            let console = endpoint(eCapture, eConsole)?;
            // Communications apps (Teams, Zoom) follow their own default. No
            // such device is fine; any other failure aborts before changes.
            let comms = match endpoint(eCapture, eCommunications) {
                Ok(c) if c.id.is_some() && c.id == console.id => None,
                Ok(c) => Some(c),
                Err(AudioError::NoDevice) => None,
                Err(e) => {
                    tracing::warn!("cannot resolve the communications microphone: {e}");
                    return Err(e);
                }
            };
            // SAFETY: live interface owned by `console`.
            let before = unsafe { console.volume.GetMute() }
                .map_err(map_err)?
                .as_bool();
            // SAFETY: live interface; a null event context is allowed.
            unsafe { console.volume.SetMute(m, std::ptr::null()) }.map_err(map_err)?;
            if let Some(comms) = comms {
                // SAFETY: live interface; a null event context is allowed.
                if let Err(e) = unsafe { comms.volume.SetMute(m, std::ptr::null()) } {
                    // Do not leave only one of the two microphones changed.
                    // SAFETY: live interface; a null event context is allowed.
                    let _ = unsafe { console.volume.SetMute(before, std::ptr::null()) };
                    return Err(map_err(e));
                }
            }
            Ok(Value::Done)
        }
    }
}
