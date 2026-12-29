//! Talks to DeckStudio's microphone driver.
#![allow(unsafe_code)] // device calls

use std::fs::{File, OpenOptions};
use std::os::windows::io::AsRawHandle;

use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_ListW, CR_SUCCESS,
};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::{GUID, PCWSTR};

use crate::driver::{Device, Status, VERSION};

/// `KSPROPSETID_DeckStudioMicrophone`
const PROPERTIES: GUID = GUID::from_u128(0x58ec2e6e_6983_4d9a_ab86_59c891f64854);
const STATUS: u32 = 0;
const WRITE: u32 = 1;
/// `KSPROPERTY_TYPE_GET` and `KSPROPERTY_TYPE_SET`
const GET: u32 = 1;
const SET: u32 = 2;
const IOCTL_KS_PROPERTY: u32 = 0x002f_0003;
const KSCATEGORY_CAPTURE: GUID = GUID::from_u128(0x65e8773d_8f56_11d0_a3b9_00a0c9223196);
/// Begins the path of the device that `setup.rs` makes.
const PATH: &str = r"\\?\root#deckstudiomicrophone#";

/// `KSPROPERTY`
#[repr(C)]
struct Property {
    set: GUID,
    id: u32,
    flags: u32,
}

pub struct Driver(File);

impl Driver {
    /// The driver, if it is installed and speaks the language of this plugin.
    pub fn find() -> Option<Result<Self, String>> {
        let path = paths().into_iter().find(|path| {
            let path = path.to_lowercase();
            path.starts_with(PATH)
        })?;
        let open = || {
            let file = OpenOptions::new().read(true).write(true).open(path);
            let file = file.map_err(|e| format!("The DeckStudio microphone does not work: {e}"))?;
            let driver = Self(file);
            match driver.status()?.version {
                VERSION => Ok(driver),
                _ => Err(crate::driver::OTHER_VERSION.to_owned()),
            }
        };
        Some(open())
    }

    /// # Safety
    /// `value` must be valid for `size` bytes, and for writing them with `GET`.
    unsafe fn property(
        &self,
        id: u32,
        flags: u32,
        value: *mut u8,
        size: usize,
    ) -> Result<u32, String> {
        let property = Property {
            set: PROPERTIES,
            id,
            flags,
        };
        let mut returned = 0;
        // SAFETY: the property lives until the call returns; the rest is up to the caller.
        unsafe {
            DeviceIoControl(
                HANDLE(self.0.as_raw_handle()),
                IOCTL_KS_PROPERTY,
                Some((&raw const property).cast()),
                size_of::<Property>() as u32,
                Some(value.cast()),
                size as u32,
                Some(&mut returned),
                None,
            )
        }
        .map_err(|e| format!("The DeckStudio microphone does not work: {e}"))?;
        Ok(returned)
    }
}

impl Device for Driver {
    fn status(&self) -> Result<Status, String> {
        let mut status = Status::default();
        let size = size_of::<Status>();
        // SAFETY: a plain structure of numbers, of this size.
        let got = unsafe { self.property(STATUS, GET, (&raw mut status).cast(), size) }?;
        if got as usize == size {
            Ok(status)
        } else {
            Err(crate::driver::OTHER_VERSION.to_owned())
        }
    }

    fn write(&self, samples: &[i16]) -> Result<(), String> {
        let value = samples.as_ptr().cast_mut().cast();
        // SAFETY: with `SET` the samples are only read.
        unsafe { self.property(WRITE, SET, value, size_of_val(samples)) }?;
        Ok(())
    }
}

/// The devices that record.
fn paths() -> Vec<String> {
    let mut size = 0;
    let present = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
    // SAFETY: plain calls; the list has the length that is passed on.
    let list = unsafe {
        let category: *const GUID = &KSCATEGORY_CAPTURE;
        let done = CM_Get_Device_Interface_List_SizeW(&mut size, category, PCWSTR::null(), present);
        if done != CR_SUCCESS {
            return Vec::new();
        }
        let mut list = vec![0; size as usize];
        let done = CM_Get_Device_Interface_ListW(category, PCWSTR::null(), &mut list, present);
        if done != CR_SUCCESS {
            // One came or went in between: the next look finds it.
            return Vec::new();
        }
        list
    };
    list.split(|c| *c == 0)
        .filter(|path| !path.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_the_same_numbers_as_the_driver() {
        let header = include_str!("../../../drivers/microphone/src/interface.h");
        for line in [
            format!("\"{PROPERTIES:?}\""),
            format!("DSMIC_INTERFACE_VERSION {VERSION}"),
            format!("DSMIC_PROPERTY_STATUS = {STATUS},"),
            format!("DSMIC_PROPERTY_WRITE = {WRITE},"),
        ] {
            assert!(header.contains(&line), "{line}");
        }
        assert_eq!(size_of::<Status>(), 24);
    }

    #[test]
    fn the_list_of_devices_can_be_read() {
        // Whatever there is on this computer.
        assert!(paths().iter().all(|path| path.starts_with(r"\\?\")));
    }
}
