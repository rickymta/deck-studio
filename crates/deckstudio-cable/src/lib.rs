//! VB-CABLE, the virtual audio cable of VB-Audio (www.vb-cable.com). The Windows installer of
//! DeckStudio brings its original package, unchanged, in the folder `vb-cable` next to the app.
//! VB-CABLE is a donationware, all participations are welcome.
//! Terms: <https://vb-audio.com/Services/licensing.htm>

#[cfg(windows)]
mod package;
#[cfg(windows)]
mod win;

/// Every file of the package, in the format of `sha256sum`. `scripts/bundle-cable.mjs` checks
/// what it unpacks against the same list.
pub const FILES: &str = include_str!("../vb-cable.sha256");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cable {
    /// It is not installed, and this copy of the app does not bring it.
    Missing,
    /// It is not installed, but [`install`] can do it.
    Bundled,
    /// It was installed since the computer started. Programs may see it already, but VB-Audio asks
    /// for a restart.
    Restart,
    Installed,
}

impl Cable {
    pub fn is_installed(self) -> bool {
        matches!(self, Self::Restart | Self::Installed)
    }
}

pub fn cable() -> Cable {
    #[cfg(windows)]
    {
        if let Some(when) = win::installed() {
            return if when > win::started() {
                Cable::Restart
            } else {
                Cable::Installed
            };
        }
        if package::folder().is_some_and(|f| f.join(package::SETUP).is_file()) {
            return Cable::Bundled;
        }
    }
    Cable::Missing
}

/// Runs the setup of VB-Audio that came with the app and waits for it; Windows asks the user
/// for administrator rights first. Does nothing when the cable is there. The error is a sentence
/// for the user.
pub fn install() -> Result<(), String> {
    #[cfg(windows)]
    {
        match cable() {
            Cable::Restart | Cable::Installed => return Ok(()),
            Cable::Missing => return Err(NOT_BUNDLED.to_owned()),
            Cable::Bundled => {}
        }
        let package = package::folder()
            .ok_or(NOT_BUNDLED.to_owned())
            .and_then(|folder| package::Package::open(&folder, FILES))?;
        win::run_as_administrator(&package.setup())?;
        drop(package);
        if cable().is_installed() {
            Ok(())
        } else {
            Err("VB-CABLE was not installed. Try again, or get it from VB-Audio.".to_owned())
        }
    }
    #[cfg(not(windows))]
    Err(NOT_BUNDLED.to_owned())
}

const NOT_BUNDLED: &str = "VB-CABLE did not come with this copy of DeckStudio.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_names_every_file_once() {
        let mut names = Vec::new();
        for line in FILES.lines() {
            let (sum, name) = line.split_once("  ").unwrap();
            assert!(sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(!name.contains(['/', '\\', ':']), "{name}");
            names.push(name);
        }
        names.dedup();
        assert_eq!(names.len(), 31);
        assert!(names.contains(&"VBCABLE_Setup_x64.exe"));
        assert!(names.contains(&"vbaudio_cable64_win10.cat"));
    }
}
