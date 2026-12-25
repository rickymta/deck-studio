//! A phone made of nothing: numbered pictures and an H.264 encoder.
#![allow(dead_code, unsafe_code)]

use std::mem::ManuallyDrop;

use deckstudio_webcam::win::start_media_foundation;
use serde_json::json;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::Interface;

const BITS: usize = 32;

/// A picture that carries `number` as a row of black and white blocks at its top. Below, a bright
/// field at the left and a dark one at the right, and something that moves.
pub fn picture(width: usize, height: usize, number: u32) -> Vec<u8> {
    let mut nv12 = vec![128; width * height * 3 / 2];
    for y in 0..height {
        for x in 0..width {
            nv12[y * width + x] = if y < height / 8 {
                let bit = number >> (x * BITS / width) & 1;
                if bit == 1 { 235 } else { 16 }
            } else if y < height / 2 {
                if x < width / 2 { 200 } else { 60 }
            } else {
                (64 + (x + y + number as usize * 4) % 128) as u8
            };
        }
    }
    nv12
}

/// The number of a picture made by [`picture`]; `None` when it is something else.
pub fn number(nv12: &[u8], width: usize, height: usize) -> Option<u32> {
    let row = &nv12[height / 16 * width..][..width];
    let mut number = 0;
    for bit in 0..BITS {
        match row[(2 * bit + 1) * width / (2 * BITS)] {
            0..=60 => {}
            190.. => number |= 1 << bit,
            _ => return None,
        }
    }
    Some(number)
}

pub struct Encoder {
    transform: IMFTransform,
    header: Vec<u8>,
    fps: i64,
    count: i64,
}

impl Encoder {
    /// The software encoder of Windows, so that every computer gives the same.
    pub fn new(width: u32, height: u32, fps: u32, bitrate: u32) -> Self {
        let pair = |a: u32, b: u32| (u64::from(a) << 32) | u64::from(b);
        let format = |kind| unsafe {
            let format = MFCreateMediaType().unwrap();
            format
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .unwrap();
            format.SetGUID(&MF_MT_SUBTYPE, kind).unwrap();
            format
                .SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))
                .unwrap();
            format.SetUINT64(&MF_MT_FRAME_RATE, pair(fps, 1)).unwrap();
            format
                .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))
                .unwrap();
            let progressive = MFVideoInterlace_Progressive.0 as u32;
            format
                .SetUINT32(&MF_MT_INTERLACE_MODE, progressive)
                .unwrap();
            format
        };
        start_media_foundation().unwrap();
        unsafe {
            let transform: IMFTransform =
                CoCreateInstance(&CLSID_MSH264EncoderMFT, None, CLSCTX_INPROC_SERVER).unwrap();
            // Before the formats, or it is ignored.
            let options: ICodecAPI = transform.cast().unwrap();
            options
                .SetValue(&CODECAPI_AVLowLatencyMode, &true.into())
                .unwrap();
            let output = format(&MFVideoFormat_H264);
            output.SetUINT32(&MF_MT_AVG_BITRATE, bitrate).unwrap();
            let baseline = eAVEncH264VProfile_Base.0 as u32;
            output.SetUINT32(&MF_MT_MPEG2_PROFILE, baseline).unwrap();
            output.SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, fps).unwrap();
            transform.SetOutputType(0, &output, 0).unwrap();
            transform
                .SetInputType(0, &format(&MFVideoFormat_NV12), 0)
                .unwrap();
            let current = transform.GetOutputCurrentType(0).unwrap();
            let len = current
                .GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER)
                .unwrap_or(0);
            let mut header = vec![0; len as usize];
            if len > 0 {
                current
                    .GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut header, None)
                    .unwrap();
            }
            transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
                .unwrap();
            Self {
                transform,
                header,
                fps: fps.into(),
                count: 0,
            }
        }
    }

    pub fn force_key_frame(&self) {
        let options: ICodecAPI = self.transform.cast().unwrap();
        unsafe { options.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &1_u32.into()) }.unwrap();
    }

    /// What a phone sends for this picture on `/plugin/webcam`.
    pub fn message(&mut self, nv12: &[u8]) -> Vec<u8> {
        let (key, h264) = self.encode(nv12);
        let mut message = vec![1, u8::from(key)];
        message.extend_from_slice(&(self.count as u64 * 1_000_000 / self.fps as u64).to_be_bytes());
        message.extend_from_slice(&h264);
        message
    }

    fn encode(&mut self, nv12: &[u8]) -> (bool, Vec<u8>) {
        let time = 10_000_000 / self.fps;
        unsafe {
            let sample = sample(nv12);
            sample.SetSampleTime(self.count * time).unwrap();
            sample.SetSampleDuration(time).unwrap();
            self.count += 1;
            self.transform.ProcessInput(0, &sample, 0).unwrap();
            let info = self.transform.GetOutputStreamInfo(0).unwrap();
            let empty = MFCreateSample().unwrap();
            empty
                .AddBuffer(&MFCreateMemoryBuffer(info.cbSize).unwrap())
                .unwrap();
            let mut out = [MFT_OUTPUT_DATA_BUFFER {
                pSample: ManuallyDrop::new(Some(empty)),
                ..Default::default()
            }];
            self.transform.ProcessOutput(0, &mut out, &mut 0).unwrap();
            let sample = ManuallyDrop::take(&mut out[0].pSample).unwrap();
            drop(ManuallyDrop::take(&mut out[0].pEvents));
            let key = sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
            let buffer = sample.ConvertToContiguousBuffer().unwrap();
            let (mut start, mut len) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut start, None, Some(&mut len)).unwrap();
            let mut h264 = std::slice::from_raw_parts(start, len as usize).to_vec();
            buffer.Unlock().unwrap();
            // 7: SPS. Every key frame of a phone starts with one.
            if key
                && !h264
                    .windows(4)
                    .any(|w| w[..3] == [0, 0, 1] && w[3] & 31 == 7)
            {
                h264.splice(..0, self.header.iter().copied());
            }
            (key, h264)
        }
    }
}

unsafe fn sample(bytes: &[u8]) -> IMFSample {
    unsafe {
        let buffer = MFCreateMemoryBuffer(bytes.len() as u32).unwrap();
        let mut start = std::ptr::null_mut();
        buffer.Lock(&mut start, None, None).unwrap();
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
        buffer.Unlock().unwrap();
        buffer.SetCurrentLength(bytes.len() as u32).unwrap();
        let sample = MFCreateSample().unwrap();
        sample.AddBuffer(&buffer).unwrap();
        sample
    }
}

/// The message before the first picture.
pub fn format(width: u32, height: u32, fps: u32, rotation: u32) -> Vec<u8> {
    let format = json!({
        "type": "format", "codec": "h264", "width": width, "height": height,
        "fps": fps, "rotation": rotation, "facing": "back",
    });
    let mut message = vec![0];
    message.extend(format.to_string().bytes());
    message
}

/// Milliseconds, the same in every program. Never 0.
pub fn now() -> u32 {
    let since = std::time::UNIX_EPOCH.elapsed().unwrap();
    (since.as_millis() as u32).max(1)
}

/// What a running program has used so far.
pub fn cpu_time(program: &std::process::Child) -> std::time::Duration {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{FILETIME, HANDLE};
    use windows::Win32::System::Threading::GetProcessTimes;

    let mut times = [FILETIME::default(); 4];
    let [created, ended, system, user] = &mut times;
    unsafe {
        GetProcessTimes(
            HANDLE(program.as_raw_handle()),
            created,
            ended,
            system,
            user,
        )
        .unwrap();
    }
    let units = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    std::time::Duration::from_nanos((units(times[2]) + units(times[3])) * 100)
}
