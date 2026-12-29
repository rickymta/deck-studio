//! What other programs call the microphone. Windows lets every user rename a sound device, so a
//! cable that is only there for the phone gets a name that says so.
#![allow(unsafe_code)] // COM

use windows::Win32::Devices::FunctionDiscovery::{
    PKEY_Device_DeviceDesc, PKEY_DeviceInterface_FriendlyName,
};
use windows::Win32::Media::Audio::{
    DEVICE_STATE_ACTIVE, IMMDeviceEnumerator, MMDeviceEnumerator, eCapture,
};
use windows::Win32::System::Com::StructuredStorage::{
    PROPVAR_CHANGE_FLAGS, PROPVARIANT, PropVariantChangeType,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, STGM_READ,
    STGM_READWRITE,
};
use windows::Win32::System::Variant::VT_LPWSTR;
use windows::core::Result;

use crate::outputs::{MICROPHONE, factory_name};

/// Names the end that programs record of the cable with this driver, unless the user did.
pub fn name_microphone(driver: &str) -> Result<()> {
    // SAFETY: undone below if it worked. It fails when the thread already has COM in another
    // mode, which does as well.
    let ours = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let result = rename(driver);
    if ours {
        // SAFETY: every COM object of this module is gone.
        unsafe { CoUninitialize() };
    }
    result
}

fn rename(driver: &str) -> Result<()> {
    // SAFETY: plain COM calls on objects that are alive; the values free themselves.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let list = devices.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
        for index in 0..list.GetCount()? {
            let device = list.Item(index)?;
            let store = device.OpenPropertyStore(STGM_READ)?;
            let of = store.GetValue(&PKEY_DeviceInterface_FriendlyName)?;
            let now = store.GetValue(&PKEY_Device_DeviceDesc)?;
            if of.to_string() != driver || !factory_name(&now.to_string()) {
                continue;
            }
            let mut name = PROPVARIANT::default();
            PropVariantChangeType(
                &mut name,
                &PROPVARIANT::from(MICROPHONE),
                PROPVAR_CHANGE_FLAGS(0),
                VT_LPWSTR,
            )?;
            let store = device.OpenPropertyStore(STGM_READWRITE)?;
            store.SetValue(&PKEY_Device_DeviceDesc, &name)?;
            store.Commit()?;
        }
        Ok(())
    }
}
