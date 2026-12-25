//! `--install` and `--uninstall`: the media source must be a COM class of the whole computer, in a
//! place that the services of Windows can read. Two things are added, and taken away again:
//!
//! - `C:\Program Files\DeckStudio Webcam\deckstudio_webcam_source.dll`
//! - `HKLM\Software\Classes\CLSID\{…}` with that path

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use deckstudio_webcam_source::com::CLASS;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, HANDLE, WAIT_OBJECT_0, WIN32_ERROR,
};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::Storage::FileSystem::{MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcessToken, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS,
    SHELLEXECUTEINFOW, SHGetKnownFolderPath, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::{HRESULT, HSTRING, PCWSTR, w};

const DLL: &str = "deckstudio_webcam_source.dll";
const FOLDER: &str = "DeckStudio Webcam";
/// Extension of files that go at the next restart.
const OLD: &str = "old";
const INSTALL: &str = "--install";
const UNINSTALL: &str = "--uninstall";

/// Whether this version of the camera driver is installed. The error is a sentence for the user.
pub fn check() -> Result<(), String> {
    let missing = || {
        "The camera driver is not installed. Remove the Webcam plugin and install it again."
            .to_owned()
    };
    let installed = registered().ok_or_else(missing)?;
    let installed = std::fs::read(installed).map_err(|_| missing())?;
    // Without a copy next to the program, as while developing, there is nothing to compare with.
    match own_dll().and_then(std::fs::read) {
        Ok(own) if own != installed => Err(
            "The camera driver belongs to another version. Remove the Webcam plugin and install it \
             again."
                .to_owned(),
        ),
        _ => Ok(()),
    }
}

pub fn install() -> Result<(), String> {
    super::check_windows()?;
    if check().is_ok() && own_dll().is_ok_and(|dll| dll.exists()) {
        return Ok(());
    }
    let failed = |e| format!("The camera driver could not be installed: {e}");
    if !elevated().map_err(failed)? {
        return as_administrator(INSTALL).map_err(failed);
    }
    install_files().and_then(|dll| register(&dll)).map_err(|e| {
        let _ = remove_all();
        failed(e)
    })
}

pub fn uninstall() -> Result<(), String> {
    let failed = |e| format!("The camera driver could not be removed: {e}");
    if registered().is_none() && files().map_err(failed)?.is_empty() {
        return Ok(());
    }
    if !elevated().map_err(failed)? {
        return as_administrator(UNINSTALL).map_err(failed);
    }
    remove_all().map_err(failed)
}

fn own_dll() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(DLL))
}

/// Asked from Windows: the environment belongs to the user.
fn folder() -> io::Result<PathBuf> {
    // SAFETY: on success the path is a string of COM's allocator that is freed once.
    let programs = unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None)?;
        let programs = OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.as_ptr().cast()));
        programs
    };
    Ok(Path::new(&programs).join(FOLDER))
}

/// What is in the folder, apart from what goes at the next restart.
fn files() -> io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(folder()?) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_none_or(|e| e != OLD) {
            files.push(path);
        }
    }
    Ok(files)
}

fn install_files() -> io::Result<PathBuf> {
    let new = std::fs::read(own_dll()?)?;
    let folder = folder()?;
    std::fs::create_dir_all(&folder)?;
    let dll = folder.join(DLL);
    remove_file(&dll)?;
    std::fs::write(&dll, new)?;
    Ok(dll)
}

fn remove_all() -> io::Result<()> {
    // SAFETY: plain call with valid arguments.
    let removed = unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, &HSTRING::from(class_key())) };
    if removed != ERROR_FILE_NOT_FOUND {
        done(removed)?;
    }
    for file in files()? {
        remove_file(&file)?;
    }
    let folder = folder()?;
    match std::fs::remove_dir(&folder) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => remove_at_restart(&folder),
        _ => Ok(()),
    }
}

/// A DLL that a service still has open cannot be deleted, but it can get out of the way.
fn remove_file(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            let since_1970 = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
            let old = path.with_extension(format!("{}.{OLD}", since_1970.as_millis()));
            std::fs::rename(path, &old)?;
            remove_at_restart(&old)
        }
        _ => Ok(()),
    }
}

fn remove_at_restart(path: &Path) -> io::Result<()> {
    let path = HSTRING::from(path.as_os_str());
    // SAFETY: plain call with valid arguments.
    Ok(unsafe { MoveFileExW(&path, None, MOVEFILE_DELAY_UNTIL_REBOOT) }?)
}

fn class_key() -> String {
    format!(r"Software\Classes\CLSID\{{{CLASS:?}}}")
}

fn registered() -> Option<PathBuf> {
    let key = HSTRING::from(format!(r"{}\InprocServer32", class_key()));
    let mut path = [0_u16; 1024];
    let mut size = size_of_val(&path) as u32;
    // SAFETY: `size` is the size of `path` in bytes; Windows ends the text with a zero.
    let read = unsafe {
        let to = Some(path.as_mut_ptr().cast());
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &key,
            None,
            RRF_RT_REG_SZ,
            None,
            to,
            Some(&mut size),
        )
    };
    done(read).ok()?;
    let len = path.iter().position(|c| *c == 0)?;
    Some(OsString::from_wide(&path[..len]).into())
}

fn register(dll: &Path) -> io::Result<()> {
    let key = HSTRING::from(format!(r"{}\InprocServer32", class_key()));
    let mut open = HKEY::default();
    // SAFETY: plain calls with valid arguments; the key is closed once.
    unsafe {
        done(RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            &key,
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut open,
            None,
        ))?;
        let set = |name: PCWSTR, value: &HSTRING| {
            let bytes: Vec<u8> = value
                .iter()
                .chain(&[0])
                .flat_map(|c| c.to_le_bytes())
                .collect();
            done(RegSetValueExW(open, name, None, REG_SZ, Some(&bytes)))
        };
        let written = set(PCWSTR::null(), &HSTRING::from(dll.as_os_str()))
            .and_then(|()| set(w!("ThreadingModel"), &HSTRING::from("Both")));
        let _ = RegCloseKey(open);
        written
    }
}

fn done(result: WIN32_ERROR) -> io::Result<()> {
    Ok(result.ok()?)
}

fn elevated() -> io::Result<bool> {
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
fn as_administrator(argument: &str) -> io::Result<()> {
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
    let code = unsafe {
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
        code
    };
    match code {
        0 => Ok(()),
        // Its messages are lost; the state is not.
        code => Err(io::Error::other(format!(
            "the program that makes the change ended with {}",
            HRESULT(code as i32)
        ))),
    }
}
