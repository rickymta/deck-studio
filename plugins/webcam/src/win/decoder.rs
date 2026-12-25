//! H.264 to NV12 with the decoder of Windows, on the graphics card when it can.

use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{E_FAIL, HMODULE};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION,
    D3D11CreateDevice, ID3D11Multithread,
};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{Interface, Result};

use crate::picture::{Area, Picture};

/// The largest picture that is accepted, in pixels: what level 5.1 of H.264 allows.
const MAX_PIXELS: usize = 4096 * 2304;
/// Pictures the decoder may take without giving any before it counts as stuck.
const MAX_SILENT: u32 = 30;

/// A graphics card that can decode. Slow to open, so it is kept for the next decoder.
#[derive(Clone)]
pub struct Graphics(IMFDXGIDeviceManager);

pub struct Decoder {
    transform: IMFTransform,
    size: Option<Size>,
    silent: u32,
}

#[derive(Clone, Copy)]
struct Size {
    width: usize,
    height: usize,
    visible: Area,
}

impl Decoder {
    /// On the processor without `graphics`.
    pub fn new(graphics: Option<&Graphics>) -> Result<Self> {
        // SAFETY: plain Media Foundation calls with valid arguments.
        unsafe {
            let transform: IMFTransform =
                CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
            // Give each picture at once instead of keeping some to put them in order.
            transform.GetAttributes()?.SetUINT32(&MF_LOW_LATENCY, 1)?;
            if let Some(Graphics(manager)) = graphics {
                // The transform holds a reference for as long as it uses it.
                let manager = manager.as_raw() as usize;
                transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager)?;
            }
            let input = MFCreateMediaType()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            transform.SetInputType(0, &input, 0)?;
            let mut decoder = Self {
                transform,
                size: None,
                silent: 0,
            };
            decoder.choose_output()?;
            for message in [
                MFT_MESSAGE_NOTIFY_BEGIN_STREAMING,
                MFT_MESSAGE_NOTIFY_START_OF_STREAM,
            ] {
                decoder.transform.ProcessMessage(message, 0)?;
            }
            Ok(decoder)
        }
    }

    /// Takes one H.264 picture (Annex B) and gives the newest decoded one, if there is one. `spare`
    /// is memory to use for it. After an error the decoder is of no use any more.
    pub fn decode(&mut self, h264: &[u8], spare: Vec<u8>) -> Result<Option<Picture>> {
        // SAFETY: plain Media Foundation calls with valid arguments.
        unsafe {
            let sample = sample_with(h264)?;
            self.transform.ProcessInput(0, &sample, 0)?;
        }
        self.silent += 1;
        let mut newest = None;
        let mut spare = Some(spare);
        while let Some(sample) = self.next_sample()? {
            let memory = newest
                .take()
                .map(|p: Picture| p.nv12)
                .or_else(|| spare.take())
                .unwrap_or_default();
            newest = Some(self.copy(&sample, memory)?);
            self.silent = 0;
        }
        if self.silent > MAX_SILENT {
            return Err(MF_E_INVALID_STREAM_DATA.into());
        }
        Ok(newest)
    }

    fn next_sample(&mut self) -> Result<Option<IMFSample>> {
        // A changed size is reported instead of a picture. Not without end.
        for _ in 0..4 {
            // SAFETY: plain Media Foundation calls; the sample and the events in `out` are taken
            // out of it exactly once.
            unsafe {
                let info = self.transform.GetOutputStreamInfo(0)?;
                let own = (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0
                    | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32;
                let sample = if info.dwFlags & own != 0 {
                    None
                } else {
                    if info.cbSize as usize > MAX_PIXELS * 2 {
                        return Err(MF_E_INVALID_STREAM_DATA.into());
                    }
                    let sample = MFCreateSample()?;
                    sample.AddBuffer(&MFCreateMemoryBuffer(info.cbSize)?)?;
                    Some(sample)
                };
                let mut out = [MFT_OUTPUT_DATA_BUFFER {
                    pSample: ManuallyDrop::new(sample),
                    ..Default::default()
                }];
                let mut status = 0;
                let result = self.transform.ProcessOutput(0, &mut out, &mut status);
                let [mut out] = out;
                let sample = ManuallyDrop::take(&mut out.pSample);
                drop(ManuallyDrop::take(&mut out.pEvents));
                match result {
                    Ok(()) => return Ok(sample),
                    Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(None),
                    Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => self.choose_output()?,
                    Err(e) => return Err(e),
                }
            }
        }
        Err(MF_E_INVALID_STREAM_DATA.into())
    }

    fn choose_output(&mut self) -> Result<()> {
        for at in 0.. {
            // SAFETY: plain Media Foundation calls with valid arguments.
            unsafe {
                // Ends with an error after the last one.
                let format = self.transform.GetOutputAvailableType(0, at)?;
                if format.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_NV12 {
                    // Unknown until the first picture was read.
                    self.size = size_of(&format);
                    return self.transform.SetOutputType(0, &format, 0);
                }
            }
        }
        Err(E_FAIL.into())
    }

    fn copy(&self, sample: &IMFSample, mut nv12: Vec<u8>) -> Result<Picture> {
        let size = self.size.ok_or(MF_E_INVALID_STREAM_DATA)?;
        nv12.resize(size.width * size.height * 3 / 2, 0);
        // SAFETY: `ContiguousCopyTo` checks the length; for `Lock` see `copy_flat`.
        unsafe {
            let buffer = sample.GetBufferByIndex(0)?;
            match buffer.cast::<IMF2DBuffer>() {
                Ok(rows) if rows.GetContiguousLength()? as usize == nv12.len() => {
                    rows.ContiguousCopyTo(&mut nv12)?;
                }
                _ => copy_flat(&buffer, &mut nv12)?,
            }
        }
        Ok(Picture {
            nv12,
            width: size.width,
            height: size.height,
            visible: size.visible,
            rotation: 0,
        })
    }
}

fn copy_flat(buffer: &IMFMediaBuffer, to: &mut [u8]) -> Result<()> {
    let mut start = std::ptr::null_mut();
    let mut len = 0;
    // SAFETY: between `Lock` and `Unlock`, `start` points to `len` readable bytes.
    unsafe {
        buffer.Lock(&mut start, None, Some(&mut len))?;
        let fits = !start.is_null() && len as usize >= to.len();
        if fits {
            std::ptr::copy_nonoverlapping(start, to.as_mut_ptr(), to.len());
        }
        buffer.Unlock()?;
        if fits {
            Ok(())
        } else {
            Err(MF_E_INVALID_STREAM_DATA.into())
        }
    }
}

pub(super) fn sample_with(bytes: &[u8]) -> Result<IMFSample> {
    // SAFETY: between `Lock` and `Unlock`, `start` points to as many writable bytes as asked for.
    unsafe {
        let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
        let mut start = std::ptr::null_mut();
        buffer.Lock(&mut start, None, None)?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
        buffer.Unlock()?;
        buffer.SetCurrentLength(bytes.len() as u32)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        Ok(sample)
    }
}

fn size_of(format: &IMFMediaType) -> Option<Size> {
    // SAFETY: plain calls; `area` has the size that is given.
    let (size, area) = unsafe {
        let size = format.GetUINT64(&MF_MT_FRAME_SIZE).ok()?;
        let mut area = MFVideoArea::default();
        let bytes = std::slice::from_raw_parts_mut(
            (&raw mut area).cast::<u8>(),
            std::mem::size_of::<MFVideoArea>(),
        );
        let given = format.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None);
        (size, given.ok().map(|()| area))
    };
    let (width, height) = ((size >> 32) as usize, size as u32 as usize);
    let all = Area {
        left: 0,
        top: 0,
        width,
        height,
    };
    if width * height > MAX_PIXELS || !all.fits(width, height) {
        return None;
    }
    let visible = area.and_then(|area| {
        Some(Area {
            left: usize::try_from(area.OffsetX.value).ok()? & !1,
            top: usize::try_from(area.OffsetY.value).ok()? & !1,
            width: usize::try_from(area.Area.cx).ok()? & !1,
            height: usize::try_from(area.Area.cy).ok()? & !1,
        })
    });
    Some(Size {
        width,
        height,
        visible: visible.filter(|v| v.fits(width, height)).unwrap_or(all),
    })
}

impl Graphics {
    pub fn open() -> Result<Self> {
        // SAFETY: plain calls with valid arguments.
        unsafe {
            let mut device = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            let device = device.ok_or(E_FAIL)?;
            let _ = device
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.ok_or(E_FAIL)?;
            manager.ResetDevice(&device, token)?;
            Ok(Self(manager))
        }
    }
}
