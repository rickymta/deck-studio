//! What the class factory makes. The Frame Server copies the attributes of the virtual camera onto it,
//! ours included, and then asks it for the media source.

use std::ffi::c_void;
use std::sync::Mutex;

use windows::Win32::Foundation::E_POINTER;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::core::{
    BOOL, ComObject, GUID, IUnknown, Interface, PCWSTR, PWSTR, Ref, Result, implement,
};

use super::source::Source;
use super::{Alive, lock};

#[implement(IMFActivate)]
pub struct Activate {
    attributes: IMFAttributes,
    source: Mutex<Option<ComObject<Source>>>,
    _alive: Alive,
}

// SAFETY: the objects of Media Foundation in it are free-threaded, the rest is behind a mutex.
unsafe impl Send for Activate {}
unsafe impl Sync for Activate {}

impl Activate {
    pub fn new() -> Result<Self> {
        let mut attributes = None;
        // SAFETY: the out pointer is valid.
        unsafe { MFCreateAttributes(&mut attributes, 4)? };
        Ok(Self {
            attributes: attributes.ok_or(E_POINTER)?,
            source: Mutex::new(None),
            _alive: Alive::new(),
        })
    }
}

impl IMFActivate_Impl for Activate_Impl {
    fn ActivateObject(&self, iid: *const GUID, object: *mut *mut c_void) -> Result<()> {
        if iid.is_null() || object.is_null() {
            return Err(E_POINTER.into());
        }
        let mut source = lock(&self.source);
        let current = match source.take().filter(|s| !s.is_shut_down()) {
            Some(current) => current,
            None => Source::create(&self.attributes)?,
        };
        let unknown: IUnknown = current.to_interface();
        *source = Some(current);
        // SAFETY: both pointers were checked and come from a COM caller.
        unsafe { unknown.query(iid, object) }.ok()
    }

    fn ShutdownObject(&self) -> Result<()> {
        Ok(())
    }

    fn DetachObject(&self) -> Result<()> {
        lock(&self.source).take();
        Ok(())
    }
}

/// Hands every call on to the attribute store that Media Foundation provides.
///
/// SAFETY of all of them: the arguments are passed on as they came from the COM caller.
impl IMFAttributes_Impl for Activate_Impl {
    fn GetItem(&self, key: *const GUID, value: *mut PROPVARIANT) -> Result<()> {
        unsafe { self.attributes.GetItem(key, Some(value)) }
    }
    fn GetItemType(&self, key: *const GUID) -> Result<MF_ATTRIBUTE_TYPE> {
        unsafe { self.attributes.GetItemType(key) }
    }
    fn CompareItem(&self, key: *const GUID, value: *const PROPVARIANT) -> Result<BOOL> {
        unsafe { self.attributes.CompareItem(key, value) }
    }
    fn Compare(&self, other: Ref<IMFAttributes>, how: MF_ATTRIBUTES_MATCH_TYPE) -> Result<BOOL> {
        unsafe { self.attributes.Compare(other.as_ref(), how) }
    }
    fn GetUINT32(&self, key: *const GUID) -> Result<u32> {
        unsafe { self.attributes.GetUINT32(key) }
    }
    fn GetUINT64(&self, key: *const GUID) -> Result<u64> {
        unsafe { self.attributes.GetUINT64(key) }
    }
    fn GetDouble(&self, key: *const GUID) -> Result<f64> {
        unsafe { self.attributes.GetDouble(key) }
    }
    fn GetGUID(&self, key: *const GUID) -> Result<GUID> {
        unsafe { self.attributes.GetGUID(key) }
    }
    fn GetStringLength(&self, key: *const GUID) -> Result<u32> {
        unsafe { self.attributes.GetStringLength(key) }
    }
    fn GetString(&self, key: *const GUID, value: PWSTR, size: u32, len: *mut u32) -> Result<()> {
        let this = &self.attributes;
        unsafe { (this.vtable().GetString)(this.as_raw(), key, value, size, len).ok() }
    }
    fn GetAllocatedString(&self, key: *const GUID, value: *mut PWSTR, len: *mut u32) -> Result<()> {
        unsafe { self.attributes.GetAllocatedString(key, value, len) }
    }
    fn GetBlobSize(&self, key: *const GUID) -> Result<u32> {
        unsafe { self.attributes.GetBlobSize(key) }
    }
    fn GetBlob(&self, key: *const GUID, value: *mut u8, size: u32, len: *mut u32) -> Result<()> {
        let this = &self.attributes;
        unsafe { (this.vtable().GetBlob)(this.as_raw(), key, value, size, len).ok() }
    }
    fn GetAllocatedBlob(&self, key: *const GUID, value: *mut *mut u8, len: *mut u32) -> Result<()> {
        unsafe { self.attributes.GetAllocatedBlob(key, value, len) }
    }
    fn GetUnknown(&self, key: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        let this = &self.attributes;
        unsafe { (this.vtable().GetUnknown)(this.as_raw(), key, iid, out).ok() }
    }
    fn SetItem(&self, key: *const GUID, value: *const PROPVARIANT) -> Result<()> {
        unsafe { self.attributes.SetItem(key, value) }
    }
    fn DeleteItem(&self, key: *const GUID) -> Result<()> {
        unsafe { self.attributes.DeleteItem(key) }
    }
    fn DeleteAllItems(&self) -> Result<()> {
        unsafe { self.attributes.DeleteAllItems() }
    }
    fn SetUINT32(&self, key: *const GUID, value: u32) -> Result<()> {
        unsafe { self.attributes.SetUINT32(key, value) }
    }
    fn SetUINT64(&self, key: *const GUID, value: u64) -> Result<()> {
        unsafe { self.attributes.SetUINT64(key, value) }
    }
    fn SetDouble(&self, key: *const GUID, value: f64) -> Result<()> {
        unsafe { self.attributes.SetDouble(key, value) }
    }
    fn SetGUID(&self, key: *const GUID, value: *const GUID) -> Result<()> {
        unsafe { self.attributes.SetGUID(key, value) }
    }
    fn SetString(&self, key: *const GUID, value: &PCWSTR) -> Result<()> {
        unsafe { self.attributes.SetString(key, *value) }
    }
    fn SetBlob(&self, key: *const GUID, value: *const u8, len: u32) -> Result<()> {
        let this = &self.attributes;
        unsafe { (this.vtable().SetBlob)(this.as_raw(), key, value, len).ok() }
    }
    fn SetUnknown(&self, key: *const GUID, value: Ref<IUnknown>) -> Result<()> {
        unsafe { self.attributes.SetUnknown(key, value.as_ref()) }
    }
    fn LockStore(&self) -> Result<()> {
        unsafe { self.attributes.LockStore() }
    }
    fn UnlockStore(&self) -> Result<()> {
        unsafe { self.attributes.UnlockStore() }
    }
    fn GetCount(&self) -> Result<u32> {
        unsafe { self.attributes.GetCount() }
    }
    fn GetItemByIndex(&self, index: u32, key: *mut GUID, value: *mut PROPVARIANT) -> Result<()> {
        unsafe { self.attributes.GetItemByIndex(index, key, Some(value)) }
    }
    fn CopyAllItems(&self, to: Ref<IMFAttributes>) -> Result<()> {
        unsafe { self.attributes.CopyAllItems(to.as_ref()) }
    }
}
