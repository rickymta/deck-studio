//! The only stream of the camera: NV12 pictures.

use std::ffi::c_void;
use std::sync::Mutex;

use windows::Win32::Foundation::{E_POINTER, ERROR_SET_NOT_FOUND, S_OK};
use windows::Win32::Media::KernelStreaming::{
    IKsControl, IKsControl_Impl, KSIDENTIFIER, PINNAME_VIDEO_CAPTURE,
};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::core::{GUID, HRESULT, IUnknown, Interface, Ref, Result, implement};

use super::source::{event_generator, no_controls};
use super::worker::Worker;
use super::{Alive, lock};
use crate::link::{FPS, Key, Request, SIZES, picture_len};

pub const STREAM_ID: u32 = 0;
/// Pictures the reader may hold at the same time.
const SAMPLES: u32 = 10;

#[implement(IMFMediaStream2, IKsControl)]
pub struct Stream {
    attributes: IMFAttributes,
    key: Option<Key>,
    /// `None` once shut down.
    parts: Mutex<Option<Parts>>,
    _alive: Alive,
}

// SAFETY: the objects of Media Foundation in it are free-threaded, the rest is behind a mutex.
unsafe impl Send for Stream {}
unsafe impl Sync for Stream {}

struct Parts {
    events: IMFMediaEventQueue,
    descriptor: IMFStreamDescriptor,
    source: Option<IMFMediaSource>,
    allocator: Option<IMFVideoSampleAllocator>,
    /// What it was last started with.
    format: Option<IMFMediaType>,
    /// Runs while the stream does; kept, but idle, while it is paused.
    worker: Option<Worker>,
    paused: bool,
}

impl Stream {
    pub fn new(key: Option<Key>) -> Result<Self> {
        let formats = SIZES
            .iter()
            .map(|(width, height)| media_type(*width, *height).map(Some))
            .collect::<Result<Vec<_>>>()?;
        let mut attributes = None;
        // SAFETY: plain Media Foundation calls with valid arguments.
        let (attributes, events, descriptor) = unsafe {
            MFCreateAttributes(&mut attributes, 4)?;
            let attributes = attributes.ok_or(E_POINTER)?;
            let descriptor = MFCreateStreamDescriptor(STREAM_ID, &formats)?;
            let first = formats.first().and_then(Option::as_ref);
            descriptor
                .GetMediaTypeHandler()?
                .SetCurrentMediaType(first)?;
            describe(&attributes)?;
            describe(&descriptor.cast()?)?;
            (attributes, MFCreateEventQueue()?, descriptor)
        };
        Ok(Self {
            attributes,
            key,
            parts: Mutex::new(Some(Parts {
                events,
                descriptor,
                source: None,
                allocator: None,
                format: None,
                worker: None,
                paused: false,
            })),
            _alive: Alive::new(),
        })
    }

    pub fn attributes(&self) -> IMFAttributes {
        self.attributes.clone()
    }

    pub fn descriptor(&self) -> Result<IMFStreamDescriptor> {
        self.with(|parts| Ok(parts.descriptor.clone()))
    }

    pub fn set_source(&self, source: IMFMediaSource) {
        if let Some(parts) = lock(&self.parts).as_mut() {
            parts.source = Some(source);
        }
    }

    pub fn set_allocator(&self, allocator: IMFVideoSampleAllocator) {
        if let Some(parts) = lock(&self.parts).as_mut() {
            parts.allocator = Some(allocator);
        }
    }

    pub fn start(&self, format: &IMFMediaType) -> Result<()> {
        self.with(|parts| parts.start(format, self.key.clone()))
    }

    pub fn stop(&self) -> Result<()> {
        self.with(Parts::stop)
    }

    pub fn shut_down(&self) {
        let parts = lock(&self.parts).take();
        if let Some(mut parts) = parts {
            let _ = parts.stop();
            // SAFETY: a plain call.
            let _ = unsafe { parts.events.Shutdown() };
        }
    }

    fn with<T>(&self, run: impl FnOnce(&mut Parts) -> Result<T>) -> Result<T> {
        match lock(&self.parts).as_mut() {
            Some(parts) => run(parts),
            None => Err(MF_E_SHUTDOWN.into()),
        }
    }

    fn events(&self) -> Result<IMFMediaEventQueue> {
        self.with(|parts| Ok(parts.events.clone()))
    }
}

impl Parts {
    fn start(&mut self, format: &IMFMediaType, key: Option<Key>) -> Result<()> {
        self.end_worker();
        let size = size_of(format)?;
        // SAFETY: plain Media Foundation calls with valid arguments.
        unsafe {
            let allocator = match &self.allocator {
                Some(allocator) => allocator.clone(),
                // A reader that knows nothing of allocators.
                None => {
                    let mut own = std::ptr::null_mut();
                    MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocator::IID, &mut own)?;
                    let own = IMFVideoSampleAllocator::from_raw(own);
                    self.allocator.insert(own).clone()
                }
            };
            allocator.InitializeSampleAllocator(SAMPLES, format)?;
            self.worker = Some(Worker::start(key, size, self.events.clone(), allocator)?);
            self.format = Some(format.clone());
            let started = MEStreamStarted.0 as u32;
            self.events
                .QueueEventParamVar(started, &GUID::zeroed(), S_OK, std::ptr::null())
        }
    }

    fn stop(&mut self) -> Result<()> {
        if !self.end_worker() {
            return Ok(());
        }
        // SAFETY: a plain call; the parameter may be null.
        unsafe {
            let stopped = MEStreamStopped.0 as u32;
            self.events
                .QueueEventParamVar(stopped, &GUID::zeroed(), S_OK, std::ptr::null())
        }
    }

    /// Whether there was one.
    fn end_worker(&mut self) -> bool {
        self.paused = false;
        let Some(worker) = self.worker.take() else {
            return false;
        };
        // Waits for its threads: nothing uses the allocator any more.
        drop(worker);
        if let Some(allocator) = &self.allocator {
            // SAFETY: a plain call.
            let _ = unsafe { allocator.UninitializeSampleAllocator() };
        }
        true
    }
}

event_generator!(Stream_Impl);
no_controls!(Stream_Impl);

impl IMFMediaStream_Impl for Stream_Impl {
    fn GetMediaSource(&self) -> Result<IMFMediaSource> {
        self.with(|parts| parts.source.clone().ok_or_else(|| MF_E_SHUTDOWN.into()))
    }

    fn GetStreamDescriptor(&self) -> Result<IMFStreamDescriptor> {
        self.descriptor()
    }

    fn RequestSample(&self, token: Ref<IUnknown>) -> Result<()> {
        self.with(|parts| match &parts.worker {
            Some(worker) if !parts.paused => {
                worker.request(token.cloned());
                Ok(())
            }
            _ => Err(MF_E_INVALIDREQUEST.into()),
        })
    }
}

impl IMFMediaStream2_Impl for Stream_Impl {
    fn SetStreamState(&self, state: MF_STREAM_STATE) -> Result<()> {
        self.with(|parts| match state {
            MF_STREAM_STATE_RUNNING if parts.worker.is_some() => {
                parts.paused = false;
                Ok(())
            }
            MF_STREAM_STATE_RUNNING => {
                let format = parts.format.clone().ok_or(MF_E_INVALID_STATE_TRANSITION)?;
                parts.start(&format, self.key.clone())
            }
            MF_STREAM_STATE_PAUSED if parts.worker.is_some() => {
                parts.paused = true;
                Ok(())
            }
            MF_STREAM_STATE_STOPPED => parts.stop(),
            _ => Err(MF_E_INVALID_STATE_TRANSITION.into()),
        })
    }

    fn GetStreamState(&self) -> Result<MF_STREAM_STATE> {
        self.with(|parts| {
            Ok(match &parts.worker {
                None => MF_STREAM_STATE_STOPPED,
                Some(_) if parts.paused => MF_STREAM_STATE_PAUSED,
                Some(_) => MF_STREAM_STATE_RUNNING,
            })
        })
    }
}

/// What the Frame Server wants to know about the stream.
fn describe(attributes: &IMFAttributes) -> Result<()> {
    // SAFETY: plain calls with valid arguments.
    unsafe {
        attributes.SetGUID(&MF_DEVICESTREAM_STREAM_CATEGORY, &PINNAME_VIDEO_CAPTURE)?;
        attributes.SetUINT32(&MF_DEVICESTREAM_STREAM_ID, STREAM_ID)?;
        // Several programs may use the camera at the same time.
        attributes.SetUINT32(&MF_DEVICESTREAM_FRAMESERVER_SHARED, 1)?;
        attributes.SetUINT32(
            &MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES,
            MFFrameSourceTypes_Color.0 as u32,
        )
    }
}

fn media_type(width: u32, height: u32) -> Result<IMFMediaType> {
    let pair = |high: u32, low: u32| (u64::from(high) << 32) | u64::from(low);
    let len = picture_len(width, height) as u32;
    // SAFETY: plain calls with valid arguments.
    unsafe {
        let format = MFCreateMediaType()?;
        format.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        format.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        format.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        format.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        format.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
        format.SetUINT32(&MF_MT_SAMPLE_SIZE, len)?;
        format.SetUINT32(&MF_MT_DEFAULT_STRIDE, width)?;
        format.SetUINT32(&MF_MT_AVG_BITRATE, len.saturating_mul(8 * FPS))?;
        format.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
        format.SetUINT64(&MF_MT_FRAME_RATE, pair(FPS, 1))?;
        format.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        // What the decoder of the plugin gives: BT.709, or 601 for small pictures, 16 to 235.
        format.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        Ok(format)
    }
}

/// The size of a type that the camera offers.
fn size_of(format: &IMFMediaType) -> Result<Request> {
    // SAFETY: plain calls with valid arguments.
    let (kind, size) = unsafe {
        (
            format.GetGUID(&MF_MT_SUBTYPE)?,
            format.GetUINT64(&MF_MT_FRAME_SIZE)?,
        )
    };
    let (width, height) = ((size >> 32) as u32, size as u32);
    if kind != MFVideoFormat_NV12 || !SIZES.contains(&(width, height)) {
        return Err(MF_E_INVALIDMEDIATYPE.into());
    }
    Ok(Request { width, height })
}
