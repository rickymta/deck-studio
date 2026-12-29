//! The output devices, and which of them is a virtual cable.

use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Output {
    pub id: String,
    pub name: String,
    /// Other programs can record what is played there, and nobody hears it.
    #[serde(rename = "virtual")]
    pub cable: bool,
    /// What programs call the end of the cable they record, if it was found.
    pub recording: Option<String>,
    /// The ordinary VB-CABLE, whatever its ends are called: SoundStudio renames them.
    #[serde(skip)]
    pub ordinary: bool,
}

impl Output {
    /// `driver` is the name of the device behind the output.
    pub fn new(id: String, name: String, driver: &str) -> Self {
        // Only the cables of VB-Audio. Others that are not real, such as the ones of sound
        // enhancers and mixers, may well be heard in the end.
        let vb_cable = |s: &str| {
            let s = s.to_lowercase();
            s.contains("vb-audio") && s.contains("cable")
        };
        let cable = vb_cable(driver) || vb_cable(&name);
        let ordinary = |s: &str| s.to_lowercase().contains("vb-audio virtual cable");
        let ordinary = ordinary(driver) || ordinary(&name);
        Self {
            id,
            name,
            cable,
            recording: None,
            ordinary,
        }
    }
}

/// The name of a device without the name of its driver, which Windows adds in brackets.
pub fn short_name<'a>(name: &'a str, driver: &str) -> &'a str {
    name.strip_suffix(&format!(" ({driver})")).unwrap_or(name)
}

/// The output to play to: the chosen one, if it is there, or else a virtual cable. Never an
/// ordinary speaker that nobody chose: the phone would hear itself.
pub fn choose<'a>(outputs: &'a [Output], chosen: Option<&str>) -> Option<&'a Output> {
    match chosen {
        Some(id) => outputs.iter().find(|o| o.id == id),
        // Not the end with 16 channels if there is another, and VB-CABLE itself before the
        // cables that are sold.
        None => outputs.iter().filter(|o| o.cable).min_by_key(|o| {
            let name = o.name.to_lowercase();
            let many = name.replace(' ', "").contains("16ch");
            (many, !o.ordinary, name, &o.id)
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(name: &str, driver: &str) -> Output {
        Output::new(format!("id of {name}"), name.to_owned(), driver)
    }

    #[test]
    fn knows_the_cables() {
        for (name, driver, cable) in [
            (
                "CABLE Input (VB-Audio Virtual Cable)",
                "VB-Audio Virtual Cable",
                true,
            ),
            // Renamed by the user, and installed twice.
            ("Phone", "2- VB-Audio Virtual Cable", true),
            ("CABLE-A Input (VB-Audio Cable A)", "VB-Audio Cable A", true),
            (
                "Voicemeeter Input (VB-Audio Voicemeeter VAIO)",
                "VB-Audio Voicemeeter VAIO",
                false,
            ),
            (
                "FxSound Speakers (FxSound Audio Enhancer)",
                "FxSound Audio Enhancer",
                false,
            ),
            (
                "Speakers (High Definition Audio Device)",
                "High Definition Audio Device",
                false,
            ),
        ] {
            assert_eq!(output(name, driver).cable, cable, "{name}");
        }
    }

    #[test]
    fn finds_vb_cable_under_the_names_soundstudio_gives_it() {
        const DRIVER: &str = "VB-Audio Virtual Cable";
        let many = output("CABLE In 16 Ch (VB-Audio Virtual Cable)", DRIVER);
        let a = output("CABLE-A Input (VB-Audio Cable A)", "VB-Audio Cable A");
        for name in ["SoundStudio (VB-Audio Virtual Cable)", "Zz"] {
            let cable = output(name, DRIVER);
            let all = [many.clone(), a.clone(), cable.clone()];
            assert_eq!(choose(&all, None), Some(&cable), "{name}");
        }
    }

    #[test]
    fn only_the_driver_is_cut_from_a_name() {
        const DRIVER: &str = "VB-Audio Virtual Cable";
        for (name, short) in [
            ("CABLE Output (VB-Audio Virtual Cable)", "CABLE Output"),
            (
                "SoundStudio Nhạc (không phải micro) (VB-Audio Virtual Cable)",
                "SoundStudio Nhạc (không phải micro)",
            ),
            ("Phone (mine)", "Phone (mine)"),
        ] {
            assert_eq!(short_name(name, DRIVER), short);
        }
    }

    #[test]
    fn never_picks_a_speaker_by_itself() {
        let speakers = output("Speakers", "Realtek");
        let many = output("CABLE In 16ch (VB-Audio Virtual Cable)", "");
        let a = output("CABLE-A Input (VB-Audio Cable A)", "");
        let cable = output("CABLE Input (VB-Audio Virtual Cable)", "");
        let all = [speakers.clone(), many.clone(), a, cable.clone()];
        assert_eq!(choose(&all, None), Some(&cable));
        assert_eq!(choose(&all[..1], None), None);
        assert_eq!(choose(&all, Some(&speakers.id)), Some(&speakers));
        // The chosen one is gone: silence, not another one.
        assert_eq!(choose(&all, Some("gone")), None);
        assert_eq!(choose(&[many.clone(), speakers], None), Some(&many));
    }
}
