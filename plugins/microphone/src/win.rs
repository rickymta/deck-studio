//! The output devices of Windows (WASAPI, shared with other programs).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::AvSetMmThreadCharacteristicsW;
use windows::core::w;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, DeviceDirection, ErrorKind, StreamConfig};

use crate::names::name_microphone;
use crate::outputs::Output;
use crate::playback::{Feed, Playback};
use crate::player::{Outputs, Stream};

/// Windows asks for sound every 10 ms; without that for so long, the device is gone.
const SILENT: Duration = Duration::from_secs(2);

pub struct WindowsOutputs(cpal::Host);

impl Default for WindowsOutputs {
    fn default() -> Self {
        Self(cpal::default_host())
    }
}

impl WindowsOutputs {
    fn devices(&self) -> Result<impl Iterator<Item = (String, cpal::Device)>, String> {
        let devices = self
            .0
            .devices()
            .map_err(|e| format!("Windows does not list its sound devices: {e}"))?;
        Ok(devices.filter_map(|device| Some((device.id().ok()?.id().to_owned(), device))))
    }
}

impl Outputs for WindowsOutputs {
    type Stream = OpenOutput;

    fn list(&mut self) -> Result<Vec<Output>, String> {
        let (mut outputs, mut inputs) = (Vec::new(), Vec::new());
        for (id, device) in self.devices()? {
            let Ok(about) = device.description() else {
                continue;
            };
            let driver = about.driver().unwrap_or_default().to_owned();
            let name = about.name().to_owned();
            match about.direction() {
                DeviceDirection::Output => outputs.push((Output::new(id, name, &driver), driver)),
                DeviceDirection::Input => inputs.push((name, driver)),
                _ => {}
            }
        }
        // Both ends of a cable have the same driver.
        let recording = |driver: &str| inputs.iter().find(|(_, d)| d == driver);
        Ok(outputs
            .into_iter()
            .map(|(mut output, driver)| {
                if output.cable && !driver.is_empty() {
                    output.recording = recording(&driver).map(|(name, _)| name.clone());
                }
                output
            })
            .collect())
    }

    fn open(&mut self, id: &str, playback: Arc<Playback>) -> Result<OpenOutput, String> {
        let (_, device) = self
            .devices()?
            .find(|(found, _)| found == id)
            .ok_or("The output is not connected.")?;
        let failed = |e: cpal::Error| format!("The output does not work: {e}");
        if let Ok(about) = device.description()
            && let Some(driver) = about.driver()
            && Output::new(id.to_owned(), about.name().to_owned(), driver).own()
            && let Err(e) = name_microphone(driver)
        {
            // Only the name: it works under the old one.
            eprintln!("the microphone could not be named: {e}");
        }
        // Exactly what the device mixes, so that Windows converts nothing.
        let format = device.default_output_config().map_err(failed)?;
        let config = StreamConfig {
            channels: format.channels(),
            sample_rate: format.sample_rate(),
            buffer_size: BufferSize::Default,
        };
        let mut feed = Feed::new(config.sample_rate, config.channels);
        let health = Arc::new(Health {
            opened: Instant::now(),
            asked: AtomicU64::new(0),
            error: Mutex::new(None),
        });
        let mut urgent = false;
        let (asked, broken) = (health.clone(), health.clone());
        let stream = device
            .build_output_stream(
                config,
                move |block: &mut [f32], _| {
                    if !std::mem::replace(&mut urgent, true) {
                        hurry();
                    }
                    asked.asked();
                    feed.fill(&playback, block);
                },
                move |e: cpal::Error| broken.failed(&e),
                None,
            )
            .map_err(failed)?;
        stream.play().map_err(failed)?;
        Ok(OpenOutput {
            _stream: stream,
            health,
        })
    }
}

#[allow(unsafe_code)]
pub(crate) fn hurry() {
    let mut task = 0;
    // SAFETY: a constant string and a live out pointer. It ends with the thread, so the handle
    // is not needed.
    if let Err(e) = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task) } {
        eprintln!("sound may stutter when the computer is busy: {e}");
    }
}

struct Health {
    opened: Instant,
    /// When the device last wanted sound, in ms after `opened`.
    asked: AtomicU64,
    error: Mutex<Option<String>>,
}

impl Health {
    fn asked(&self) {
        let time = self.opened.elapsed().as_millis() as u64;
        self.asked.store(time, Ordering::Relaxed);
    }

    fn failed(&self, e: &cpal::Error) {
        if matches!(e.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied) {
            return;
        }
        let mut error = self.error.lock().unwrap_or_else(PoisonError::into_inner);
        *error = Some(e.to_string());
    }
}

pub struct OpenOutput {
    _stream: cpal::Stream,
    health: Arc<Health>,
}

impl Stream for OpenOutput {
    fn failure(&self) -> Option<String> {
        let error = self.health.error.lock();
        if let Some(e) = &*error.unwrap_or_else(PoisonError::into_inner) {
            return Some(e.clone());
        }
        let asked = Duration::from_millis(self.health.asked.load(Ordering::Relaxed));
        let silent = self.health.opened.elapsed().saturating_sub(asked) > SILENT;
        silent.then(|| "it does not want any sound".to_owned())
    }
}
