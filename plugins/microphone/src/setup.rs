//! `--install` and `--uninstall`: DeckStudio's own microphone in Windows. A release without the
//! driver in `driver/` beside the program installs nothing, and the phone needs a virtual cable.
//!
//! The plugin works without the driver, so it is installed even when the driver is not.
#![allow(unsafe_code)] // device installation and COM

use std::ffi::c_void;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use deckstudio_plugin::win_setup::{as_administrator, elevated};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DICD_GENERATE_ID, DIF_REGISTERDEVICE, DIGCF_ALLCLASSES, DiUninstallDevice, GUID_DEVCLASS_MEDIA,
    HDEVINFO, INSTALLFLAG_FORCE, SP_DEVINFO_DATA, SPDRP_HARDWAREID, SUOI_FORCEDELETE,
    SetupDiCallClassInstaller, SetupDiCreateDeviceInfoList, SetupDiCreateDeviceInfoW,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDevicePropertyW, SetupDiGetDeviceRegistryPropertyW,
    SetupDiSetDeviceRegistryPropertyW, SetupUninstallOEMInfW, UpdateDriverForPlugAndPlayDevicesW,
};
use windows::Win32::Devices::Properties::{DEVPKEY_Device_DriverInfPath, DEVPROPTYPE};
use windows::Win32::Foundation::HWND;
use windows::Win32::Media::Audio::{
    ERole, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture, eCommunications, eConsole,
    eMultimedia,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows::core::{BOOL, GUID, HRESULT, HSTRING, IUnknown, PCWSTR, interface, w};

use crate::win_driver::Driver;

const INSTALL: &str = "--install";
const UNINSTALL: &str = "--uninstall";
const INF: &str = "deckstudio-microphone.inf";
const HARDWARE: &str = r"ROOT\DeckStudioMicrophone";
/// How long Windows gets to show the new microphone.
const APPEARS: Duration = Duration::from_secs(10);

pub fn install() -> Result<(), String> {
    let Some(inf) = own_inf().filter(|inf| inf.exists()) else {
        return Ok(());
    };
    if let Err(e) = install_driver(&inf) {
        eprintln!("The DeckStudio microphone could not be installed: {e}");
    }
    Ok(())
}

pub fn uninstall() -> Result<(), String> {
    if let Err(e) = uninstall_driver() {
        eprintln!("The DeckStudio microphone could not be removed: {e}");
    }
    Ok(())
}

fn own_inf() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    Some(program.with_file_name("driver").join(INF))
}

fn install_driver(inf: &Path) -> io::Result<()> {
    if elevated()? {
        return add(inf);
    }
    // Windows likes to make a new microphone the default one. The user did not ask for that.
    let before = defaults();
    as_administrator_checked(INSTALL)?;
    let until = Instant::now() + APPEARS;
    while Driver::find().is_none() {
        if Instant::now() >= until {
            return Err(io::Error::other("Windows does not show it."));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // The default changes a moment after the device is there.
    std::thread::sleep(Duration::from_secs(1));
    before.restore()?;
    Ok(())
}

fn uninstall_driver() -> io::Result<()> {
    if Devices::ours()?.each()?.is_empty() {
        Ok(())
    } else if elevated()? {
        remove()
    } else {
        as_administrator_checked(UNINSTALL)
    }
}

/// The other process always succeeds; what it did shows in the devices.
fn as_administrator_checked(argument: &str) -> io::Result<()> {
    as_administrator(argument)?;
    if Devices::ours()?.each()?.is_empty() == (argument == INSTALL) {
        return Err(io::Error::other("Windows refused the change."));
    }
    Ok(())
}

/// Installs the driver, or changes to this version of it. Needs administrator rights.
fn add(inf: &Path) -> io::Result<()> {
    let old = packages()?;
    if Devices::ours()?.each()?.is_empty() {
        create()?;
    }
    let inf = HSTRING::from(inf.as_os_str());
    let hardware = HSTRING::from(HARDWARE);
    let mut restart = BOOL::default();
    // SAFETY: plain call with valid arguments.
    let added = unsafe {
        let restart = Some(&raw mut restart);
        UpdateDriverForPlugAndPlayDevicesW(None, &hardware, &inf, INSTALLFLAG_FORCE, restart)
    };
    if let Err(e) = added {
        if old.is_empty() {
            // A device without a driver is of no use.
            let _ = remove();
        }
        return Err(e.into());
    }
    let new = packages()?;
    for package in old.iter().filter(|old| !new.contains(old)) {
        forget(package)?;
    }
    say_restart(restart);
    Ok(())
}

/// Without a place for the answer Windows asks the user itself, and waits.
fn say_restart(needed: BOOL) {
    if needed.as_bool() {
        eprintln!("The microphone is in use. Restart the computer to finish the change.");
    }
}

fn remove() -> io::Result<()> {
    let packages = packages()?;
    let devices = Devices::ours()?;
    for device in devices.each()? {
        let mut restart = BOOL::default();
        // SAFETY: the device belongs to the list, which is alive.
        unsafe {
            let restart = Some(&raw mut restart);
            DiUninstallDevice(
                HWND::default(),
                devices.0,
                &device,
                Default::default(),
                restart,
            )
        }?;
        say_restart(restart);
    }
    for package in packages {
        forget(&package)?;
    }
    Ok(())
}

/// Takes a package, such as "oem12.inf", out of the driver store.
fn forget(package: &str) -> io::Result<()> {
    // SAFETY: plain call with valid arguments.
    unsafe { SetupUninstallOEMInfW(&HSTRING::from(package), SUOI_FORCEDELETE, None) }.ok()?;
    Ok(())
}

fn create() -> io::Result<()> {
    // SAFETY: the device belongs to the list, which lives until the end; the text ends with the
    // two zeros of a list.
    unsafe {
        let devices = Devices(SetupDiCreateDeviceInfoList(
            Some(&GUID_DEVCLASS_MEDIA),
            None,
        )?);
        let mut device = no_device();
        SetupDiCreateDeviceInfoW(
            devices.0,
            w!("DeckStudioMicrophone"),
            &GUID_DEVCLASS_MEDIA,
            None,
            None,
            DICD_GENERATE_ID,
            Some(&mut device),
        )?;
        let id: Vec<u8> = HARDWARE
            .encode_utf16()
            .chain([0, 0])
            .flat_map(u16::to_le_bytes)
            .collect();
        SetupDiSetDeviceRegistryPropertyW(devices.0, &mut device, SPDRP_HARDWAREID, Some(&id))?;
        SetupDiCallClassInstaller(DIF_REGISTERDEVICE, devices.0, Some(&device))?;
    }
    Ok(())
}

/// The packages in the driver store that our devices use.
fn packages() -> io::Result<Vec<String>> {
    let devices = Devices::ours()?;
    let mut packages = Vec::new();
    for device in devices.each()? {
        let mut kind = DEVPROPTYPE::default();
        let mut name = [0_u8; 512];
        // SAFETY: the device belongs to the list, which is alive.
        let read = unsafe {
            SetupDiGetDevicePropertyW(
                devices.0,
                &device,
                &DEVPKEY_Device_DriverInfPath,
                &mut kind,
                Some(&mut name),
                None,
                0,
            )
        };
        let name = text(&name);
        // One that is not installed has none.
        if read.is_ok() && name.starts_with("oem") && !packages.contains(&name) {
            packages.push(name);
        }
    }
    Ok(packages)
}

/// A list of devices.
struct Devices(HDEVINFO);

impl Drop for Devices {
    fn drop(&mut self) {
        // SAFETY: made by this module and closed once.
        let _ = unsafe { SetupDiDestroyDeviceInfoList(self.0) };
    }
}

impl Devices {
    /// Those of the class of our device, also without a driver.
    fn ours() -> io::Result<Self> {
        // SAFETY: plain call with valid arguments.
        let devices = unsafe { SetupDiGetClassDevsW(None, w!("ROOT"), None, DIGCF_ALLCLASSES) }?;
        Ok(Self(devices))
    }

    /// The devices of the list that are ours.
    fn each(&self) -> io::Result<Vec<SP_DEVINFO_DATA>> {
        let mut ours = Vec::new();
        for index in 0.. {
            let mut device = no_device();
            // SAFETY: the list is alive. It ends with an error.
            if unsafe { SetupDiEnumDeviceInfo(self.0, index, &mut device) }.is_err() {
                break;
            }
            let mut id = [0_u8; 512];
            // SAFETY: the device belongs to the list.
            let read = unsafe {
                SetupDiGetDeviceRegistryPropertyW(
                    self.0,
                    &device,
                    SPDRP_HARDWAREID,
                    None,
                    Some(&mut id),
                    None,
                )
            };
            if read.is_ok() && text(&id).eq_ignore_ascii_case(HARDWARE) {
                ours.push(device);
            }
        }
        Ok(ours)
    }
}

fn no_device() -> SP_DEVINFO_DATA {
    SP_DEVINFO_DATA {
        cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
        ..Default::default()
    }
}

/// The first text in what Windows wrote.
fn text(bytes: &[u8]) -> String {
    let (chars, _) = bytes.as_chunks();
    let chars: Vec<u16> = chars.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let end = chars.iter().position(|c| *c == 0).unwrap_or(chars.len());
    String::from_utf16_lossy(&chars[..end])
}

/// Changes the default device. Windows has no documented way; its own settings use this.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn get_mix_format(&self) -> HRESULT;
    fn get_device_format(&self) -> HRESULT;
    fn reset_device_format(&self) -> HRESULT;
    fn set_device_format(&self) -> HRESULT;
    fn get_processing_period(&self) -> HRESULT;
    fn set_processing_period(&self) -> HRESULT;
    fn get_share_mode(&self) -> HRESULT;
    fn set_share_mode(&self) -> HRESULT;
    fn get_property_value(&self) -> HRESULT;
    fn set_property_value(&self) -> HRESULT;
    fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}
const POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// The default microphones by role.
struct Defaults(Vec<(ERole, String)>);

fn defaults() -> Defaults {
    let of = |role: ERole| -> windows::core::Result<String> {
        // SAFETY: plain COM calls; the text is freed once. COM stays on until the program ends.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let id = devices.GetDefaultAudioEndpoint(eCapture, role)?.GetId()?;
            let text = id.to_string();
            CoTaskMemFree(Some(id.as_ptr().cast::<c_void>()));
            Ok(text?)
        }
    };
    let roles = [eConsole, eMultimedia, eCommunications];
    // There is none without a microphone.
    Defaults(
        roles
            .into_iter()
            .filter_map(|role| Some((role, of(role).ok()?)))
            .collect(),
    )
}

impl Defaults {
    fn restore(&self) -> windows::core::Result<()> {
        let now = defaults();
        for (role, id) in &self.0 {
            if now.0.contains(&(*role, id.clone())) {
                continue;
            }
            // SAFETY: `defaults` has turned COM on; the text lives through the call.
            unsafe {
                let config: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
                let id = HSTRING::from(id);
                config
                    .set_default_endpoint(PCWSTR(id.as_ptr()), *role)
                    .ok()?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_the_driver_nothing_changes() {
        // Beside the tests there is none, and no computer that builds this has the device.
        let devices = || Devices::ours().unwrap().each().unwrap().len();
        let before = devices();
        assert_eq!(install(), Ok(()));
        assert_eq!(devices(), before);
        if before == 0 {
            assert_eq!(uninstall(), Ok(()));
        }
    }

    #[test]
    fn reads_the_first_text() {
        let bytes: Vec<u8> = "ab\0c\0\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(text(&bytes), "ab");
        assert_eq!(text(&[]), "");
    }

    #[test]
    fn the_inf_has_the_same_hardware() {
        let inf = include_str!("../../../drivers/microphone/deckstudio-microphone.inx");
        assert!(inf.contains(HARDWARE));
    }
}
