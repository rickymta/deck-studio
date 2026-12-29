//! The output devices, and which of them is a virtual cable.

use serde::Serialize;

/// The id of [`Output::driver`]. No device of Windows has one like it.
pub const DRIVER: &str = "deckstudio-microphone";

/// What programs call the end they record of a cable that is only there for the phone.
pub const MICROPHONE: &str = "DeckStudio Microphone";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Output {
    pub id: String,
    pub name: String,
    /// Other programs can record what is played there, and nobody hears it.
    #[serde(rename = "virtual")]
    pub cable: bool,
    /// What programs call the end of the cable they record, if it was found.
    pub recording: Option<String>,
    /// The ordinary VB-CABLE, through which SoundStudio sends all sound of the computer. That app
    /// renames both of its ends.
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

    /// The microphone of DeckStudio's own driver.
    pub fn driver() -> Self {
        Self {
            id: DRIVER.to_owned(),
            name: MICROPHONE.to_owned(),
            cable: true,
            recording: Some(MICROPHONE.to_owned()),
            ordinary: false,
        }
    }

    /// Whether the phone has this cable for itself, so that it can be named after it.
    pub fn own(&self) -> bool {
        self.cable && !self.ordinary
    }
}

/// Whether a recording end still has the name its maker gave it, such as "CABLE-A Output".
pub fn factory_name(name: &str) -> bool {
    let name = name.to_lowercase();
    name.contains("cable") && name.contains("output")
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
        // The driver is made for this. Not the end with 16 channels if there is another, and
        // VB-CABLE itself before the cables that are sold.
        None => outputs.iter().filter(|o| o.cable).min_by_key(|o| {
            let name = o.name.to_lowercase();
            let many = name.replace(' ', "").contains("16ch");
            (o.id != DRIVER, many, !o.ordinary, name, &o.id)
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
    fn knows_the_cable_that_soundstudio_uses() {
        for (name, driver, own) in [
            ("CABLE Input (VB-Audio Virtual Cable)", "", false),
            ("SoundStudio", "VB-Audio Virtual Cable", false),
            ("CABLE In 16ch", "2- VB-Audio Virtual Cable", false),
            ("CABLE-A Input", "VB-Audio Cable A", true),
            ("Hi-Fi Cable Input", "VB-Audio Hi-Fi Cable", true),
            ("Speakers", "Realtek", false),
        ] {
            assert_eq!(output(name, driver).own(), own, "{name}");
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
    fn a_name_that_the_user_chose_stays() {
        assert!(factory_name("CABLE-A Output"));
        assert!(factory_name("Hi-Fi Cable Output"));
        assert!(!factory_name(MICROPHONE));
        assert!(!factory_name("My phone"));
    }

    #[test]
    fn only_the_driver_is_cut_from_a_name() {
        const DRIVER: &str = "VB-Audio Virtual Cable";
        for (name, short) in [
            ("CABLE Output (VB-Audio Virtual Cable)", "CABLE Output"),
            (
                "SoundStudio (không phải micro) (VB-Audio Virtual Cable)",
                "SoundStudio (không phải micro)",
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
        let with_driver = [cable.clone(), speakers.clone(), Output::driver()];
        assert_eq!(choose(&with_driver, None), Some(&Output::driver()));
        assert_eq!(choose(&with_driver, Some(&cable.id)), Some(&cable));
        assert!(Output::driver().own());
        // The chosen one is gone: silence, not another one.
        assert_eq!(choose(&all, Some("gone")), None);
        assert_eq!(choose(&[many.clone(), speakers], None), Some(&many));
    }
}
