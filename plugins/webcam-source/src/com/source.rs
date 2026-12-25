//! The media source: one live camera with one stream.

use std::ffi::c_void;
use std::sync::Mutex;

use windows::Win32::Foundation::{E_INVALIDARG, E_POINTER, ERROR_SET_NOT_FOUND, S_OK};
use windows::Win32::Media::KernelStreaming::{
    IKsControl, IKsControl_Impl, KSCAMERAPROFILE_Legacy, KSIDENTIFIER,
};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::core::{
    ComObject, GUID, HRESULT, IUnknown, Interface, PCWSTR, PWSTR, Ref, Result, implement, w,
};

use super::stream::{STREAM_ID, Stream};
use super::{Alive, lock};
use crate::link::{KEY_ATTRIBUTE, Key};

#[implement(IMFMediaSource2, IMFGetService, IKsControl, IMFSampleAllocatorControl)]
pub struct Source {
    attributes: IMFAttributes,
    /// `None` once shut down.
    parts: Mutex<Option<Parts>>,
    _alive: Alive,
}

// SAFETY: the objects of Media Foundation in it are free-threaded, the rest is behind a mutex.
unsafe impl Send for Source {}
unsafe impl Sync for Source {}

#[derive(Clone)]
struct Parts {
    events: IMFMediaEventQueue,
    presentation: IMFPresentationDescriptor,
    stream: ComObject<Stream>,
    /// The stream was announced to the reader before.
    announced: bool,
}

impl Source {
    /// `given` is what the virtual camera was created with.
    pub fn create(given: &IMFAttributes) -> Result<ComObject<Self>> {
        let key = string_attribute(given, &GUID::from_u128(KEY_ATTRIBUTE))
            .as_deref()
            .and_then(Key::parse);
        let stream = ComObject::new(Stream::new(key)?);
        let descriptor = stream.descriptor()?;
        let mut attributes = None;
        // SAFETY: plain Media Foundation calls with valid arguments.
        let (attributes, events, presentation) = unsafe {
            MFCreateAttributes(&mut attributes, 8)?;
            let attributes = attributes.ok_or(E_POINTER)?;
            given.CopyAllItems(&attributes)?;
            // Every camera must have this profile: any size, up to 30 pictures per second.
            let profiles = MFCreateSensorProfileCollection()?;
            let legacy = MFCreateSensorProfile(&KSCAMERAPROFILE_Legacy, 0, PCWSTR::null())?;
            legacy.AddProfileFilter(STREAM_ID, w!("((RES==;FRT<=30,1;SUT==))"))?;
            profiles.AddProfile(&legacy)?;
            attributes.SetUnknown(&MF_DEVICEMFT_SENSORPROFILE_COLLECTION, &profiles)?;
            let presentation = MFCreatePresentationDescriptor(Some(&[Some(descriptor)]))?;
            presentation.SelectStream(0)?;
            (attributes, MFCreateEventQueue()?, presentation)
        };
        let source = ComObject::new(Self {
            attributes,
            parts: Mutex::new(Some(Parts {
                events,
                presentation,
                stream: stream.clone(),
                announced: false,
            })),
            _alive: Alive::new(),
        });
        // A cycle, until `Shutdown`.
        stream.set_source(source.to_interface::<IMFMediaSource2>().into());
        Ok(source)
    }

    pub fn is_shut_down(&self) -> bool {
        lock(&self.parts).is_none()
    }

    fn parts(&self) -> Result<Parts> {
        lock(&self.parts)
            .clone()
            .ok_or_else(|| MF_E_SHUTDOWN.into())
    }

    fn events(&self) -> Result<IMFMediaEventQueue> {
        Ok(self.parts()?.events)
    }

    fn stream(&self, id: u32) -> Result<ComObject<Stream>> {
        if id != STREAM_ID {
            return Err(MF_E_INVALIDSTREAMNUMBER.into());
        }
        Ok(self.parts()?.stream)
    }
}

fn string_attribute(from: &IMFAttributes, key: &GUID) -> Option<String> {
    let mut text = PWSTR::null();
    let mut len = 0;
    // SAFETY: on success `text` is a string of COM's allocator that is freed once.
    unsafe {
        from.GetAllocatedString(key, &mut text, &mut len).ok()?;
        let value = text.to_string().ok();
        CoTaskMemFree(Some(text.as_ptr().cast()));
        value
    }
}

fn now() -> PROPVARIANT {
    // SAFETY: only reads the clock.
    PROPVARIANT::from(unsafe { MFGetSystemTime() })
}

/// `IMFMediaEventGenerator` on top of an `events()` method.
macro_rules! event_generator {
    ($object:ty) => {
        impl IMFMediaEventGenerator_Impl for $object {
            // The queue is thread-safe and no lock is held: `GetEvent` may wait for long.
            // SAFETY of all: the arguments are passed on as they came from the COM caller.
            fn GetEvent(
                &self,
                flags: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS,
            ) -> Result<IMFMediaEvent> {
                unsafe { self.events()?.GetEvent(flags.0) }
            }
            fn BeginGetEvent(
                &self,
                callback: Ref<IMFAsyncCallback>,
                state: Ref<IUnknown>,
            ) -> Result<()> {
                unsafe {
                    self.events()?
                        .BeginGetEvent(callback.as_ref(), state.as_ref())
                }
            }
            fn EndGetEvent(&self, result: Ref<IMFAsyncResult>) -> Result<IMFMediaEvent> {
                unsafe { self.events()?.EndGetEvent(result.as_ref()) }
            }
            fn QueueEvent(
                &self,
                event: u32,
                extended: *const GUID,
                status: HRESULT,
                value: *const PROPVARIANT,
            ) -> Result<()> {
                unsafe {
                    self.events()?
                        .QueueEventParamVar(event, extended, status, value)
                }
            }
        }
    };
}
pub(super) use event_generator;

/// `IKsControl` of a camera without any control, such as zoom or exposure.
macro_rules! no_controls {
    ($object:ty) => {
        impl IKsControl_Impl for $object {
            fn KsProperty(
                &self,
                _: *const KSIDENTIFIER,
                _: u32,
                _: *mut c_void,
                _: u32,
                _: *mut u32,
            ) -> Result<()> {
                Err(ERROR_SET_NOT_FOUND.to_hresult().into())
            }
            fn KsMethod(
                &self,
                _: *const KSIDENTIFIER,
                _: u32,
                _: *mut c_void,
                _: u32,
                _: *mut u32,
            ) -> Result<()> {
                Err(ERROR_SET_NOT_FOUND.to_hresult().into())
            }
            fn KsEvent(
                &self,
                _: *const KSIDENTIFIER,
                _: u32,
                _: *mut c_void,
                _: u32,
                _: *mut u32,
            ) -> Result<()> {
                Err(ERROR_SET_NOT_FOUND.to_hresult().into())
            }
        }
    };
}
pub(super) use no_controls;

event_generator!(Source_Impl);
no_controls!(Source_Impl);

impl IMFMediaSource_Impl for Source_Impl {
    fn GetCharacteristics(&self) -> Result<u32> {
        self.parts()?;
        Ok(MFMEDIASOURCE_IS_LIVE.0 as u32)
    }

    fn CreatePresentationDescriptor(&self) -> Result<IMFPresentationDescriptor> {
        // SAFETY: a plain call.
        unsafe { self.parts()?.presentation.Clone() }
    }

    fn Start(
        &self,
        wanted: Ref<IMFPresentationDescriptor>,
        time_format: *const GUID,
        _position: *const PROPVARIANT,
    ) -> Result<()> {
        let wanted = wanted.ok()?;
        // SAFETY: null or valid, as COM guarantees.
        if unsafe { time_format.as_ref() }.is_some_and(|format| *format != GUID::zeroed()) {
            return Err(MF_E_UNSUPPORTED_TIME_FORMAT.into());
        }
        let mut guard = lock(&self.parts);
        let parts = guard.as_mut().ok_or(MF_E_SHUTDOWN)?;
        // SAFETY: plain Media Foundation calls with valid arguments.
        unsafe {
            if wanted.GetStreamDescriptorCount()? != 1 {
                return Err(E_INVALIDARG.into());
            }
            let mut selected = Default::default();
            let mut descriptor = None;
            wanted.GetStreamDescriptorByIndex(0, &mut selected, &mut descriptor)?;
            let descriptor: IMFStreamDescriptor = descriptor.ok_or(E_INVALIDARG)?;
            if descriptor.GetStreamIdentifier()? != STREAM_ID {
                return Err(MF_E_INVALIDSTREAMNUMBER.into());
            }
            if selected.as_bool() {
                parts.presentation.SelectStream(0)?;
                // Before it is announced: a reader may ask for pictures at once.
                let format = descriptor.GetMediaTypeHandler()?.GetCurrentMediaType()?;
                parts.stream.start(&format)?;
                let event = if parts.announced {
                    MEUpdatedStream
                } else {
                    MENewStream
                };
                parts.announced = true;
                let stream: IMFMediaStream2 = parts.stream.to_interface();
                parts
                    .events
                    .QueueEventParamUnk(event.0 as u32, &GUID::zeroed(), S_OK, &stream)?;
            } else {
                parts.presentation.DeselectStream(0)?;
                parts.stream.stop()?;
            }
            let started = MESourceStarted.0 as u32;
            parts
                .events
                .QueueEventParamVar(started, &GUID::zeroed(), S_OK, &now())
        }
    }

    fn Stop(&self) -> Result<()> {
        let parts = self.parts()?;
        parts.stream.stop()?;
        // SAFETY: plain Media Foundation calls with valid arguments.
        unsafe {
            parts.presentation.DeselectStream(0)?;
            let stopped = MESourceStopped.0 as u32;
            parts
                .events
                .QueueEventParamVar(stopped, &GUID::zeroed(), S_OK, &now())
        }
    }

    /// A live camera cannot pause.
    fn Pause(&self) -> Result<()> {
        self.parts()?;
        Err(MF_E_INVALID_STATE_TRANSITION.into())
    }

    fn Shutdown(&self) -> Result<()> {
        let parts = lock(&self.parts).take().ok_or(MF_E_SHUTDOWN)?;
        parts.stream.shut_down();
        // SAFETY: a plain call.
        unsafe { parts.events.Shutdown() }
    }
}

impl IMFMediaSourceEx_Impl for Source_Impl {
    fn GetSourceAttributes(&self) -> Result<IMFAttributes> {
        self.parts()?;
        Ok(self.attributes.clone())
    }

    fn GetStreamAttributes(&self, id: u32) -> Result<IMFAttributes> {
        Ok(self.stream(id)?.attributes())
    }

    /// Pictures come from another process and go to others: there is nothing to do on the GPU.
    fn SetD3DManager(&self, _: Ref<IUnknown>) -> Result<()> {
        self.parts().map(drop)
    }
}

impl IMFMediaSource2_Impl for Source_Impl {
    /// The type that counts is the one given to `Start`.
    fn SetMediaType(&self, id: u32, _: Ref<IMFMediaType>) -> Result<()> {
        self.stream(id).map(drop)
    }
}

impl IMFGetService_Impl for Source_Impl {
    fn GetService(&self, _: *const GUID, _: *const GUID, object: *mut *mut c_void) -> Result<()> {
        // SAFETY: null or valid, as COM guarantees.
        if let Some(object) = unsafe { object.as_mut() } {
            *object = std::ptr::null_mut();
        }
        Err(MF_E_UNSUPPORTED_SERVICE.into())
    }
}

impl IMFSampleAllocatorControl_Impl for Source_Impl {
    fn SetDefaultAllocator(&self, id: u32, allocator: Ref<IUnknown>) -> Result<()> {
        let allocator: IMFVideoSampleAllocator = allocator.ok()?.cast()?;
        self.stream(id)?.set_allocator(allocator);
        Ok(())
    }

    fn GetAllocatorUsage(
        &self,
        output: u32,
        input: *mut u32,
        usage: *mut MFSampleAllocatorUsage,
    ) -> Result<()> {
        self.stream(output)?;
        // SAFETY: null or valid, as COM guarantees.
        let (input, usage) = unsafe { (input.as_mut(), usage.as_mut()) };
        *input.ok_or(E_POINTER)? = output;
        *usage.ok_or(E_POINTER)? = MFSampleAllocatorUsage_UsesProvidedAllocator;
        Ok(())
    }
}
