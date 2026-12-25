//! The parts that need Windows. Every `unsafe` of the plugin is here.
#![allow(unsafe_code)]

pub mod camera;
pub mod decoder;
pub mod pipe;
pub mod run;
pub mod setup;

use windows::Win32::Foundation::FreeLibrary;
use windows::Win32::Media::MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFStartup};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{HSTRING, PCSTR, s};

/// Prepares this thread for Media Foundation. Never undone: the process ends with it.
pub fn start_media_foundation() -> windows::core::Result<()> {
    // SAFETY: plain calls.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)
    }
}

/// Why this Windows cannot have the camera, if so. These libraries are loaded late, and calling
/// into a missing one would end the process: ask first.
pub fn check_windows() -> Result<(), String> {
    if !has_function("mfplat.dll", s!("MFStartup")) {
        return Err(
            "The media features of Windows are missing. Install the Media Feature Pack in the \
             optional features of Windows."
                .to_owned(),
        );
    }
    if !has_function("mfsensorgroup.dll", s!("MFCreateVirtualCamera")) {
        return Err("The webcam needs Windows 11.".to_owned());
    }
    Ok(())
}

fn has_function(library: &str, function: PCSTR) -> bool {
    // SAFETY: loads a library of Windows from its own folder and releases it again.
    unsafe {
        let name = HSTRING::from(library);
        let Ok(library) = LoadLibraryExW(&name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) else {
            return false;
        };
        let found = GetProcAddress(library, function).is_some();
        let _ = FreeLibrary(library);
        found
    }
}
