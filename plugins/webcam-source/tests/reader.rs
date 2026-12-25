//! Reads the camera the way programs do, but in this process: nothing is installed.
#![cfg(windows)]
#![allow(unsafe_code)]

use std::path::Path;
use std::time::{Duration, Instant};

use deckstudio_webcam_source::com::{CLASS, DllCanUnloadNow, DllGetClassObject};
use deckstudio_webcam_source::link::{KEY_ATTRIBUTE, Key, SIZES, picture_len};
use deckstudio_webcam_source::waiting;
use windows::Win32::Foundation::{S_FALSE, S_OK};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, IClassFactory};
use windows::core::{GUID, HSTRING, Interface};

/// Some Windows servers, among them build machines, come without it.
fn has_media_foundation() -> bool {
    let root = std::env::var_os("SystemRoot").unwrap_or_default();
    let found = Path::new(&root).join("System32/mfreadwrite.dll").exists();
    if !found {
        eprintln!("skipped: this Windows has no Media Foundation");
    }
    found
}

fn open(key: Option<&Key>) -> IMFActivate {
    unsafe {
        let mut factory = std::ptr::null_mut();
        DllGetClassObject(&CLASS, &IClassFactory::IID, &mut factory).unwrap();
        let factory = IClassFactory::from_raw(factory);
        let activate: IMFActivate = factory.CreateInstance(None).unwrap();
        if let Some(key) = key {
            let name = GUID::from_u128(KEY_ATTRIBUTE);
            activate
                .SetString(&name, &HSTRING::from(key.as_str()))
                .unwrap();
        }
        activate
    }
}

/// The next picture, without padding.
fn read(reader: &IMFSourceReader) -> Vec<u8> {
    let first = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        let mut sample = None;
        let mut flags = 0;
        unsafe {
            reader
                .ReadSample(first, 0, None, Some(&mut flags), None, Some(&mut sample))
                .unwrap();
            assert_eq!(flags & MF_SOURCE_READERF_ERROR.0 as u32, 0);
            if let Some(sample) = sample {
                let buffer = sample.GetBufferByIndex(0).unwrap();
                let rows: IMF2DBuffer = buffer.cast().unwrap();
                let mut picture = vec![0; rows.GetContiguousLength().unwrap() as usize];
                rows.ContiguousCopyTo(&mut picture).unwrap();
                return picture;
            }
        }
    }
    panic!("no picture");
}

#[test]
fn shows_the_waiting_picture_and_unloads() {
    if !has_media_foundation() {
        return;
    }
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
        MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
        // Nobody serves this pipe.
        let activate = open(Some(&Key::from_bytes([1; 32])));
        let source: IMFMediaSourceEx = activate.ActivateObject().unwrap();
        assert_eq!(DllCanUnloadNow(), S_FALSE);

        let attributes = source.GetStreamAttributes(0).unwrap();
        assert_eq!(attributes.GetUINT32(&MF_DEVICESTREAM_STREAM_ID), Ok(0));
        assert!(source.GetStreamAttributes(1).is_err());

        let reader = MFCreateSourceReaderFromMediaSource(&source, None).unwrap();
        let first = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        for (at, (width, height)) in SIZES.into_iter().enumerate() {
            let format = reader.GetNativeMediaType(first, at as u32).unwrap();
            reader.SetCurrentMediaType(first, None, &format).unwrap();
            let picture = read(&reader);
            assert_eq!(picture.len(), picture_len(width, height));
            assert!(
                picture == waiting::picture(width, height),
                "{width}×{height}"
            );
        }

        // Not as fast as it is asked, or a program would show it a thousand times per second.
        let start = Instant::now();
        for _ in 0..10 {
            read(&reader);
        }
        let took = start.elapsed();
        assert!(took > Duration::from_millis(400), "{took:?}");
        assert!(took < Duration::from_millis(1500), "{took:?}");

        drop(reader);
        // Releasing the reader shut the source down: it is made anew.
        let again: IMFMediaSource = activate.ActivateObject().unwrap();
        assert_ne!(again, source.cast().unwrap());
        again.CreatePresentationDescriptor().unwrap();
        again.Shutdown().unwrap();
        assert!(again.CreatePresentationDescriptor().is_err());
        drop((source, again, attributes));
        activate.DetachObject().unwrap();
        drop(activate);
        // Media Foundation lets go of the last ones on its own threads, a moment later.
        let start = Instant::now();
        while DllCanUnloadNow() != S_OK && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(DllCanUnloadNow(), S_OK);
    }
}
