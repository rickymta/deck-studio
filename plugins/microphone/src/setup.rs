//! `--install` and `--uninstall`: DeckStudio's own microphone in Windows. A release without the
//! driver files beside the program installs nothing, and the phone needs a virtual cable.
#![allow(unsafe_code)] // device installation and COM

use std::ffi::{OsString, c_void};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use deckstudio_plugin::win_setup::{elevated, exit_code_as_administrator};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    DICD_GENERATE_ID, DIF_REGISTERDEVICE, DIGCF_ALLCLASSES, DiUninstallDevice, GUID_DEVCLASS_MEDIA,
    HDEVINFO, INSTALLFLAG_FORCE, SP_DEVINFO_DATA, SPDRP_HARDWAREID, SUOI_FORCEDELETE,
    SetupDiCallClassInstaller, SetupDiCreateDeviceInfoList, SetupDiCreateDeviceInfoW,
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDevicePropertyW, SetupDiGetDeviceRegistryPropertyW,
    SetupDiSetDeviceRegistryPropertyW, SetupGetInfDriverStoreLocationW, SetupUninstallOEMInfW,
    UpdateDriverForPlugAndPlayDevicesW,
};
use windows::Win32::Devices::FunctionDiscovery::PKEY_DeviceInterface_FriendlyName;
use windows::Win32::Devices::Properties::{DEVPKEY_Device_DriverInfPath, DEVPROPTYPE};
use windows::Win32::Foundation::{ERROR_NOT_FOUND, HWND};
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, ERole, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
    eCommunications, eConsole, eMultimedia,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, STGM_READ,
};
use windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
use windows::core::{BOOL, GUID, HRESULT, HSTRING, IUnknown, PCWSTR, interface, w};

use crate::win_driver::Driver;

/// What the administrator part is started with; its exit code is [`DONE`], [`RESTART`] or an error.
const ADD: &str = "--add-driver";
const REMOVE: &str = "--remove-driver";
const DONE: u32 = 0;
/// `ERROR_SUCCESS_REBOOT_REQUIRED`
const RESTART: u32 = 3010;

const INF: &str = "deckstudio-microphone.inf";
const SYS: &str = "deckstudio-microphone.sys";
/// What the INF calls the device.
const DEVICE: &str = "DeckStudio";
/// Every version of our package names it, and no other package does.
const CATALOG: &str = "deckstudio-microphone.cat";
const HARDWARE: &str = r"ROOT\DeckStudioMicrophone";
/// How long Windows gets to show the new microphone.
const APPEARS: Duration = Duration::from_secs(10);

/// The plugin works without the driver, so this never fails: DeckStudio would remove the plugin.
pub fn install() -> Result<(), String> {
    // Windows gives the microphone a new id with every installation, and programs that had chosen
    // it would not find it again.
    if !comes_with_driver() || is_current().unwrap_or(false) {
        return Ok(());
    }
    // Windows likes to make a new microphone the default one. The user did not ask for that.
    let before = defaults();
    let result = change(ADD).and_then(|()| wait_for_driver());
    // The default changes a moment after the device is there.
    std::thread::sleep(Duration::from_secs(1));
    // After a change of version it may be our own one, which is gone for a moment.
    let until = Instant::now() + APPEARS;
    while let Err(e) = before.restore() {
        if Instant::now() >= until {
            eprintln!("The default microphone could not be put back: {e}");
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if let Err(e) = result {
        eprintln!("The DeckStudio microphone could not be installed: {e}");
    }
    Ok(())
}

/// Fails when the driver stays. DeckStudio then keeps the plugin, and the user can try again.
pub fn uninstall() -> Result<(), String> {
    let removed =
        nothing_installed().and_then(|nothing| if nothing { Ok(()) } else { change(REMOVE) });
    removed.map_err(|e| format!("The DeckStudio microphone could not be removed: {e}"))
}

/// Whether this is the administrator part. It does its work and never returns.
pub fn administrator(argument: &str) {
    let work = match argument {
        ADD => add,
        REMOVE => remove,
        _ => return,
    };
    std::process::exit(exit_code(&work()) as i32);
}

fn exit_code(result: &io::Result<bool>) -> u32 {
    match result {
        Ok(false) => DONE,
        Ok(true) => RESTART,
        Err(e) => e.raw_os_error().map_or(1, |code| code as u32).max(1),
    }
}

/// Whether the driver is beside the program: this plugin could install it.
pub fn comes_with_driver() -> bool {
    own_inf().is_ok_and(|inf| inf.exists())
}

fn own_inf() -> io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(INF))
}

/// Does the work here if this program may, or asks for permission.
fn change(argument: &str) -> io::Result<()> {
    let code = if elevated()? {
        exit_code(&if argument == ADD { add() } else { remove() })
    } else {
        exit_code_as_administrator(argument)?
    };
    match code {
        DONE => {}
        RESTART => eprintln!("The microphone is in use. Restart the computer to finish."),
        code => {
            let error = HRESULT(code as i32);
            return Err(io::Error::other(format!(
                "error {error:?} {}",
                error.message()
            )));
        }
    }
    Ok(())
}

fn wait_for_driver() -> io::Result<()> {
    let until = Instant::now() + APPEARS;
    while Driver::find().is_none() {
        if Instant::now() >= until {
            return Err(io::Error::other("Windows does not show it."));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// Whether the driver that is installed and works is the one beside the program.
fn is_current() -> io::Result<bool> {
    let used = used_packages()?;
    let ([package], true) = (&used[..], Driver::find().is_some_and(|d| d.is_ok())) else {
        return Ok(false);
    };
    let installed = store_folder(package)?;
    let own = own_inf()?;
    for file in [INF, SYS] {
        if std::fs::read(installed.join(file))? != std::fs::read(own.with_file_name(file))? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Where Windows keeps the files of a package.
fn store_folder(package: &str) -> io::Result<PathBuf> {
    let mut path = [0_u16; 1024];
    // SAFETY: plain call; Windows writes no more than fits.
    unsafe {
        SetupGetInfDriverStoreLocationW(&HSTRING::from(package), None, None, &mut path, None)
    }?;
    let len = path.iter().position(|c| *c == 0).unwrap_or(path.len());
    let mut folder = PathBuf::from(OsString::from_wide(&path[..len]));
    folder.pop();
    Ok(folder)
}

fn nothing_installed() -> io::Result<bool> {
    Ok(Devices::ours()?.each().is_empty() && packages()?.is_empty())
}

/// Installs the driver, or changes to this version of it, and says whether that needs a restart.
fn add() -> io::Result<bool> {
    let first = Devices::ours()?.each().is_empty();
    let mut restart = BOOL::default();
    let added = (|| {
        if first {
            create()?;
        }
        let inf = HSTRING::from(own_inf()?.as_os_str());
        let hardware = HSTRING::from(HARDWARE);
        // SAFETY: plain call with valid arguments. Without a place for the answer Windows asks the
        // user about the restart itself, and waits.
        unsafe {
            let restart = Some(&raw mut restart);
            UpdateDriverForPlugAndPlayDevicesW(None, &hardware, &inf, INSTALLFLAG_FORCE, restart)
        }?;
        Ok(())
    })();
    if added.is_err() && first {
        // A device without a driver is of no use.
        let _ = remove();
        return added.map(|()| false);
    }
    // Also after a failed change: the old one is in use then. What stays does no harm, and the next
    // change or removal tries again.
    if let Err(e) = forget_unused() {
        eprintln!("An older version of the driver could not be removed: {e}");
    }
    added.map(|()| restart.as_bool())
}

fn forget_unused() -> io::Result<()> {
    let used = used_packages()?;
    if !used.is_empty() {
        for package in packages()?.iter().filter(|p| !used.contains(p)) {
            forget(package)?;
        }
    }
    Ok(())
}

/// Removes the device and every version of the driver, and says whether that needs a restart.
fn remove() -> io::Result<bool> {
    let mut needed = false;
    let devices = Devices::ours()?;
    for device in devices.each() {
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
        needed |= restart.as_bool();
    }
    for package in packages()? {
        forget(&package)?;
    }
    Ok(needed)
}

/// Takes a package, such as "oem12.inf", out of the driver store.
fn forget(package: &str) -> io::Result<()> {
    // SAFETY: plain call with valid arguments.
    unsafe { SetupUninstallOEMInfW(&HSTRING::from(package), SUOI_FORCEDELETE, None) }.ok()?;
    Ok(())
}

/// Our packages in the driver store, also those that no device uses.
fn packages() -> io::Result<Vec<String>> {
    let mut path = [0_u16; 260];
    // Not from the environment, which belongs to the user.
    // SAFETY: Windows writes no more than fits.
    let len = unsafe { GetSystemWindowsDirectoryW(Some(&mut path)) } as usize;
    let windows = path.get(..len).filter(|p| !p.is_empty());
    let windows = OsString::from_wide(windows.ok_or_else(io::Error::last_os_error)?);
    let mut packages = Vec::new();
    for entry in std::fs::read_dir(Path::new(&windows).join("INF"))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.starts_with("oem")
            && name.ends_with(".inf")
            // One of somebody else that cannot be read must not keep the user from removing the plugin.
            && std::fs::read(entry.path()).is_ok_and(|inf| is_ours(&inf))
        {
            packages.push(name);
        }
    }
    Ok(packages)
}

/// Whether an INF, in UTF-16 or not, is for our device.
fn is_ours(inf: &[u8]) -> bool {
    let text: Vec<u8> = inf.iter().copied().filter(|b| *b != 0).collect();
    let text = String::from_utf8_lossy(&text).to_lowercase();
    text.contains(CATALOG) && text.contains(&HARDWARE.to_lowercase())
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

/// The packages that our devices use now.
fn used_packages() -> io::Result<Vec<String>> {
    let devices = Devices::ours()?;
    let mut packages = Vec::new();
    for device in devices.each() {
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
        let name = text(&name).to_lowercase();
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
    fn each(&self) -> Vec<SP_DEVINFO_DATA> {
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
        ours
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
struct Defaults(Vec<DefaultDevice>);

struct DefaultDevice {
    role: ERole,
    id: String,
    /// Our own one. Windows gives it another id with every installation.
    ours: bool,
}

/// COM stays on until the program ends.
fn devices() -> windows::core::Result<IMMDeviceEnumerator> {
    // SAFETY: plain COM calls.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
    }
}

fn id(device: &IMMDevice) -> windows::core::Result<String> {
    // SAFETY: the text is freed once.
    unsafe {
        let id = device.GetId()?;
        let text = id.to_string();
        CoTaskMemFree(Some(id.as_ptr().cast::<c_void>()));
        Ok(text?)
    }
}

/// By the name of the device; the user can change the one of the microphone.
fn is_our_microphone(device: &IMMDevice) -> windows::core::Result<bool> {
    // SAFETY: plain COM calls; the value frees itself.
    unsafe {
        let store = device.OpenPropertyStore(STGM_READ)?;
        let of = store.GetValue(&PKEY_DeviceInterface_FriendlyName)?;
        Ok(of.to_string() == DEVICE)
    }
}

fn our_microphone() -> windows::core::Result<Option<String>> {
    // SAFETY: plain COM calls.
    unsafe {
        let list = devices()?.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for index in 0..list.GetCount()? {
            let device = list.Item(index)?;
            if is_our_microphone(&device)? {
                return Ok(Some(id(&device)?));
            }
        }
    }
    Ok(None)
}

fn defaults() -> Defaults {
    let of = |role: ERole| -> windows::core::Result<DefaultDevice> {
        // SAFETY: plain COM call.
        let device = unsafe { devices()?.GetDefaultAudioEndpoint(eCapture, role) }?;
        Ok(DefaultDevice {
            role,
            id: id(&device)?,
            ours: is_our_microphone(&device)?,
        })
    };
    let roles = [eConsole, eMultimedia, eCommunications];
    // There is none without a microphone.
    Defaults(roles.into_iter().filter_map(|role| of(role).ok()).collect())
}

impl Defaults {
    fn restore(&self) -> windows::core::Result<()> {
        let now = defaults();
        for before in &self.0 {
            let wanted = if before.ours {
                our_microphone()?
            } else {
                Some(before.id.clone())
            };
            let Some(wanted) = wanted else {
                // Without the driver there is nothing to put back; with it, Windows needs a moment.
                if Driver::find().is_some() {
                    return Err(ERROR_NOT_FOUND.to_hresult().into());
                }
                continue;
            };
            if now
                .0
                .iter()
                .any(|d| d.role == before.role && d.id == wanted)
            {
                continue;
            }
            // SAFETY: `defaults` has turned COM on; the text lives through the call.
            unsafe {
                let config: IPolicyConfig = CoCreateInstance(&POLICY_CONFIG, None, CLSCTX_ALL)?;
                let id = HSTRING::from(wanted);
                config
                    .set_default_endpoint(PCWSTR(id.as_ptr()), before.role)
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
        let devices = || Devices::ours().unwrap().each().len();
        let before = devices();
        assert_eq!(install(), Ok(()));
        assert_eq!(devices(), before);
        if nothing_installed().unwrap() {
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
        assert!(is_ours(inf.as_bytes()));
        let wide: Vec<u8> = inf.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(is_ours(&wide));
        // Another driver of ours, or one that only mentions the device.
        assert!(!is_ours(b"CatalogFile=deckstudio-microphone.cat"));
        assert!(!is_ours(HARDWARE.as_bytes()));
    }

    #[test]
    fn the_exit_code_says_what_happened() {
        assert_eq!(exit_code(&Ok(false)), DONE);
        assert_eq!(exit_code(&Ok(true)), RESTART);
        // A failure is never taken for success.
        assert_eq!(exit_code(&Err(io::Error::from_raw_os_error(0))), 1);
        assert_eq!(exit_code(&Err(io::Error::other("no code"))), 1);
        assert_eq!(exit_code(&Err(io::Error::from_raw_os_error(5))), 5);
    }
}
