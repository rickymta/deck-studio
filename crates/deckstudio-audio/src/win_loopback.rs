//! WASAPI loopback capture of the default render endpoint, converted by Windows to 16-bit
//! 48 kHz stereo.
#![allow(unsafe_code)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient,
    IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, WAVE_FORMAT_PCM,
    WAVEFORMATEX, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};

use crate::AudioError;
use crate::loopback::{CHANNELS, SAMPLE_RATE};

/// Room for a stall of this thread, in 100 ns units (200 ms).
const BUFFER: i64 = 2_000_000;
/// How often the buffer is emptied; loopback has no usable event on older Windows 10.
const POLL: Duration = Duration::from_millis(5);
/// How often the default device is looked up again.
const DEVICE_CHECK: Duration = Duration::from_secs(1);

fn backend(e: windows::core::Error) -> AudioError {
    AudioError::Backend(e.message())
}

/// COM on this thread for as long as it lives.
struct Com;

impl Com {
    fn init() -> Result<Self, AudioError> {
        // SAFETY: no preconditions; a success is paired with CoUninitialize in `drop`.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
            .ok()
            .map_err(backend)?;
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: only built after CoInitializeEx succeeded on this thread (it is not `Send`
        // across threads here: `run` creates and drops it), after every COM object is gone.
        unsafe { CoUninitialize() }
    }
}

/// Stops the stream however the loop ends.
struct Running<'a>(&'a IAudioClient);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        // SAFETY: a live interface; stopping twice is allowed.
        let _ = unsafe { self.0.Stop() };
    }
}

fn default_device(devices: &IMMDeviceEnumerator) -> Result<IMMDevice, AudioError> {
    // SAFETY: a live interface and valid enum values.
    unsafe { devices.GetDefaultAudioEndpoint(eRender, eConsole) }.map_err(|_| AudioError::NoDevice)
}

fn device_id(device: &IMMDevice) -> Result<String, AudioError> {
    // SAFETY: GetId returns a NUL-terminated string we own; it is read, then freed once.
    unsafe {
        let id = device.GetId().map_err(backend)?;
        let text = id.to_string();
        CoTaskMemFree(Some(id.0.cast_const().cast()));
        text.map_err(|e| AudioError::Backend(e.to_string()))
    }
}

pub(crate) fn run(stop: &AtomicBool, sink: &mut dyn FnMut(&[i16])) -> Result<(), AudioError> {
    // Declared first, so it is dropped after every interface below.
    let _com = Com::init()?;
    // SAFETY: COM is initialized on this thread.
    let devices: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.map_err(backend)?;
    let device = default_device(&devices)?;
    let id = device_id(&device)?;
    // SAFETY: a live device; no activation parameters are needed for IAudioClient.
    let client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }.map_err(backend)?;

    let block = CHANNELS * 2;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: CHANNELS,
        nSamplesPerSec: SAMPLE_RATE,
        nAvgBytesPerSec: SAMPLE_RATE * u32::from(block),
        nBlockAlign: block,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_LOOPBACK
        | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
        | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    // SAFETY: `format` is a complete PCM description that outlives the call.
    unsafe { client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, BUFFER, 0, &format, None) }
        .map_err(backend)?;
    // SAFETY: the client is initialized for capture.
    let capture: IAudioCaptureClient = unsafe { client.GetService() }.map_err(backend)?;
    // SAFETY: the client is initialized.
    unsafe { client.Start() }.map_err(backend)?;
    let _running = Running(&client);
    sink(&[]); // it works, even if nothing plays yet

    let mut silence: Vec<i16> = Vec::new();
    let mut checked = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        drain(&capture, &mut silence, sink)?;
        if checked.elapsed() >= DEVICE_CHECK {
            checked = Instant::now();
            if device_id(&default_device(&devices)?)? != id {
                return Ok(());
            }
        }
        std::thread::sleep(POLL);
    }
    Ok(())
}

/// Hands over everything Windows has buffered.
fn drain(
    capture: &IAudioCaptureClient,
    silence: &mut Vec<i16>,
    sink: &mut dyn FnMut(&[i16]),
) -> Result<(), AudioError> {
    loop {
        let mut data = std::ptr::null_mut::<u8>();
        let mut frames = 0u32;
        let mut flags = 0u32;
        // SAFETY: the out pointers are valid for the call. An empty buffer is a success code
        // with 0 frames.
        unsafe { capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None) }
            .map_err(backend)?;
        if frames == 0 {
            return Ok(());
        }
        let samples = frames as usize * usize::from(CHANNELS);
        if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
            silence.resize(samples, 0);
            sink(&silence[..samples]);
        } else {
            // SAFETY: until ReleaseBuffer, `data` points to `frames` blocks of the requested
            // format: `samples` aligned, initialized i16.
            sink(unsafe { std::slice::from_raw_parts(data.cast::<i16>(), samples) });
        }
        // SAFETY: releases exactly the packet obtained above.
        unsafe { capture.ReleaseBuffer(frames) }.map_err(backend)?;
    }
}
