#![allow(unsafe_code)] // The registry, and starting a program as administrator.

use std::path::Path;

use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, FILETIME};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryInfoKeyW,
};
use windows::Win32::System::SystemInformation::{GetSystemTimeAsFileTime, GetTickCount64};
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
    ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

/// VB-CABLE in the list of installed apps of Windows. It is there before the restart, and also
/// when the user has renamed the cable or turned it off.
const APP: PCWSTR =
    w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\VB:VBCABLE {87459874-1236-4469}");

/// When VB-CABLE was installed, if it is there; in the units of [`started`].
pub fn installed() -> Option<u64> {
    let mut key = HKEY::default();
    let mut when = FILETIME::default();
    // SAFETY: a constant string and live out pointers; the key is closed once.
    unsafe {
        RegOpenKeyExW(HKEY_LOCAL_MACHINE, APP, None, KEY_READ, &mut key)
            .ok()
            .ok()?;
        // Without an answer it counts as installed long ago.
        let _ = RegQueryInfoKeyW(
            key,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(&mut when),
        );
        let _ = RegCloseKey(key);
    }
    Some(units(when))
}

/// When Windows started, in units of 100 ns.
pub fn started() -> u64 {
    // SAFETY: neither has any condition.
    let (now, up_ms) = unsafe { (GetSystemTimeAsFileTime(), GetTickCount64()) };
    units(now).saturating_sub(up_ms * 10_000)
}

fn units(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

/// Runs the setup and waits for its end. The error is a sentence for the user.
pub fn run_as_administrator(setup: &Path) -> Result<(), String> {
    let failed = |e: windows::core::Error| {
        eprintln!("the setup of VB-CABLE did not start: {e}");
        if e.code() == ERROR_CANCELLED.to_hresult() {
            "Windows was not allowed to install VB-CABLE. Try again and choose Yes.".to_owned()
        } else {
            "The setup of VB-CABLE did not start. Try again, or get it from VB-Audio.".to_owned()
        }
    };
    // The shell does not take the long form of a path that `canonicalize` gives.
    let setup = setup.to_string_lossy();
    let setup = HSTRING::from(setup.strip_prefix(r"\\?\").unwrap_or(&setup));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // The reason of a failure is told by whoever called this.
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(setup.as_ptr()),
        lpParameters: w!("-i -h"),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: the strings live until the end; the process handle is closed once.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        ShellExecuteExW(&mut info).map_err(failed)?;
        WaitForSingleObject(info.hProcess, INFINITE);
        let _ = CloseHandle(info.hProcess);
    }
    Ok(())
}
