//! For the `--install` and `--uninstall` of plugins that change the whole computer.
#![allow(unsafe_code)] // Windows calls

use std::io;

use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcessToken, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HRESULT, HSTRING, PCWSTR, w};

/// Whether this program has administrator rights.
pub fn elevated() -> io::Result<bool> {
    // SAFETY: the structure and its size belong together; the handle is closed once.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        );
        let _ = CloseHandle(token);
        read?;
        Ok(elevation.TokenIsElevated != 0)
    }
}

/// Runs this program again with `argument`; Windows asks the user first.
pub fn as_administrator(argument: &str) -> io::Result<()> {
    match exit_code_as_administrator(argument)? {
        0 => Ok(()),
        // Its messages are lost; the state is not.
        code => Err(io::Error::other(format!(
            "the program that makes the change ended with {}",
            HRESULT(code as i32)
        ))),
    }
}

/// Like [`as_administrator`], for a program whose exit code says more than whether it worked.
pub fn exit_code_as_administrator(argument: &str) -> io::Result<u32> {
    let program = HSTRING::from(std::env::current_exe()?.as_os_str());
    let argument = HSTRING::from(argument);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(program.as_ptr()),
        lpParameters: PCWSTR(argument.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: the strings live until the end; the process handle is closed once.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        if let Err(e) = ShellExecuteExW(&mut info) {
            return Err(if e.code() == ERROR_CANCELLED.to_hresult() {
                io::Error::other("Windows was not allowed to make the change.")
            } else {
                e.into()
            });
        }
        let mut code = 0;
        let ended = WaitForSingleObject(info.hProcess, INFINITE) == WAIT_OBJECT_0;
        let read = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        read?;
        if !ended {
            return Err(io::Error::last_os_error());
        }
        Ok(code)
    }
}
