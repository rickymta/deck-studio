//! Reads the installed camera the way programs do, through the Frame Server of Windows:
//!
//! ```text
//! cargo run --release -p deckstudio-webcam --example read_camera -- [seconds] [width height] [file]
//! ```
//!
//! With `fake_phone` running it also tells how old the pictures are. The last one is written to `file`
//! as a grey PGM picture.

#[cfg(windows)]
#[path = "../tests/support/mod.rs"]
mod support;

#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    example::main()
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
#[allow(unsafe_code)]
mod example {
    use std::time::{Duration, Instant};

    use deckstudio_webcam::win::start_media_foundation;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::core::{Interface, PWSTR, Result};

    use crate::support::{now, number};

    pub fn main() -> Result<()> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let get = |at: usize, default| {
            args.get(at)
                .map_or(default, |a| a.parse().expect("a number"))
        };
        let (seconds, width, height) = (get(0, 10), get(1, 1280), get(2, 720));
        start_media_foundation()?;
        let Some(camera) = find()? else {
            println!("DeckStudio Webcam is not there");
            return Ok(());
        };
        let first = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        unsafe {
            let start = Instant::now();
            let source: IMFMediaSource = camera.ActivateObject()?;
            let reader = MFCreateSourceReaderFromMediaSource(&source, None)?;
            let mut at = 0;
            while let Ok(format) = reader.GetNativeMediaType(first, at) {
                let size = format.GetUINT64(&MF_MT_FRAME_SIZE)?;
                let (w, h) = ((size >> 32) as u32, size as u32);
                let kind = format.GetGUID(&MF_MT_SUBTYPE)?;
                println!(
                    "format {at}: {w}×{h} {:?}",
                    String::from_utf8_lossy(&kind.data1.to_le_bytes())
                );
                if (w, h) == (width as u32, height as u32) && kind == MFVideoFormat_NV12 {
                    reader.SetCurrentMediaType(first, None, &format)?;
                }
                at += 1;
            }
            let (width, height) = (width as usize, height as usize);
            let (mut ages, mut different, mut last) = (Vec::new(), 0, None);
            let (mut count, mut nv12) = (0, Vec::new());
            let mut first_picture = None;
            while start.elapsed() < Duration::from_secs(seconds as u64) {
                let (mut sample, mut flags) = (None, 0);
                reader.ReadSample(first, 0, None, Some(&mut flags), None, Some(&mut sample))?;
                let time = now();
                if flags != 0 {
                    println!("stream flags {flags:#x}");
                }
                let Some(sample) = sample else { continue };
                first_picture.get_or_insert_with(|| start.elapsed());
                count += 1;
                nv12.resize(width * height * 3 / 2, 0);
                let buffer = sample.GetBufferByIndex(0)?;
                match buffer.cast::<IMF2DBuffer>() {
                    Ok(rows) => rows.ContiguousCopyTo(&mut nv12)?,
                    Err(_) => {
                        let (mut from, mut len) = (std::ptr::null_mut(), 0);
                        buffer.Lock(&mut from, None, Some(&mut len))?;
                        let len = nv12.len().min(len as usize);
                        std::ptr::copy_nonoverlapping(from, nv12.as_mut_ptr(), len);
                        buffer.Unlock()?;
                    }
                }
                let number = number(&nv12, width, height).filter(|n| *n != 0);
                if number.is_some() && number != last {
                    different += 1;
                    last = number;
                }
                // Not from this run of `fake_phone` when it is very old.
                let age = number.map(|n| time.wrapping_sub(n)).filter(|a| *a < 60_000);
                ages.extend(age);
            }
            ages.sort_unstable();
            println!(
                "{count} pictures, {different} different ones, the first after {:?}",
                first_picture.unwrap_or_default()
            );
            if let (Some(least), Some(most)) = (ages.first(), ages.last()) {
                println!(
                    "age: {least} to {most} ms, {} in the middle",
                    ages[ages.len() / 2]
                );
            }
            if let Some(file) = args.get(3) {
                let mut image = format!("P5 {width} {height} 255\n").into_bytes();
                image.extend_from_slice(&nv12[..width * height]);
                std::fs::write(file, image).expect("the file can be written");
            }
            // Shuts the source down as well.
            drop(reader);
            camera.ShutdownObject()
        }
    }

    fn find() -> Result<Option<IMFActivate>> {
        unsafe {
            let mut attributes = None;
            MFCreateAttributes(&mut attributes, 1)?;
            let attributes = attributes.expect("attributes");
            let camera = &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID;
            attributes.SetGUID(&MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, camera)?;
            let (mut devices, mut count) = (std::ptr::null_mut(), 0);
            MFEnumDeviceSources(&attributes, &mut devices, &mut count)?;
            let mut found = None;
            for at in 0..count as usize {
                let Some(device) = std::ptr::read(devices.add(at)) else {
                    continue;
                };
                let (mut name, mut len) = (PWSTR::null(), 0);
                device.GetAllocatedString(
                    &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME,
                    &mut name,
                    &mut len,
                )?;
                let text = name.to_string().unwrap_or_default();
                CoTaskMemFree(Some(name.as_ptr().cast()));

                // Never another one: opening it would turn the user's own camera on.
                if text.starts_with("DeckStudio Webcam") {
                    println!("camera: {text}");
                    found = Some(device);
                }
            }
            CoTaskMemFree(Some(devices.cast()));
            Ok(found)
        }
    }
}
