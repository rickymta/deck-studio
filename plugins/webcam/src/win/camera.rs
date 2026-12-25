//! The virtual camera of Windows 11. It exists while [`Camera`] does.

use deckstudio_webcam_source::com::CLASS;
use deckstudio_webcam_source::link::{KEY_ATTRIBUTE, Key};
use windows::Win32::Foundation::E_ACCESSDENIED;
use windows::Win32::Media::MediaFoundation::{
    IMFVirtualCamera, MFCreateVirtualCamera, MFVirtualCameraAccess_CurrentUser,
    MFVirtualCameraLifetime_Session, MFVirtualCameraType_SoftwareCameraSource,
};
use windows::core::{Error, GUID, HSTRING, Result, w};

use super::setup;

pub struct Camera(IMFVirtualCamera);

impl Camera {
    /// The error is a sentence for the user.
    pub fn new(key: &Key) -> std::result::Result<Self, String> {
        setup::check()?;
        Self::start(key).map_err(|e| explain(&e))
    }

    fn start(key: &Key) -> Result<Self> {
        // SAFETY: plain calls with valid arguments.
        unsafe {
            // For this user, until this process ends.
            let camera = Self(MFCreateVirtualCamera(
                MFVirtualCameraType_SoftwareCameraSource,
                MFVirtualCameraLifetime_Session,
                MFVirtualCameraAccess_CurrentUser,
                w!("DeckStudio Webcam"),
                &HSTRING::from(format!("{{{CLASS:?}}}")),
                None,
            )?);
            // The Frame Server hands it to our media source.
            let name = GUID::from_u128(KEY_ATTRIBUTE);
            camera.0.SetString(&name, &HSTRING::from(key.as_str()))?;
            camera.0.Start(None)?;
            Ok(camera)
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // SAFETY: plain calls. Nothing can be done when they fail.
        unsafe {
            let _ = self.0.Remove();
            let _ = self.0.Shutdown();
        }
    }
}

fn explain(error: &Error) -> String {
    if error.code() == E_ACCESSDENIED {
        return "Windows does not let programs use the camera. Turn on “Camera access” and “Let \
                desktop apps access your camera” in Settings → Privacy & security → Camera."
            .to_owned();
    }
    format!("Windows could not make the camera: {error}")
}
