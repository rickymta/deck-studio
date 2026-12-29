//! DeckStudio plugin: a phone is the microphone of the computer. What the phone hears is played
//! into a virtual cable, where other programs record it, or straight into SoundStudio. See "Microphone" in `protocol/PLUGINS.md`.

pub mod app;
pub mod buffer;
pub mod driver;
pub mod link;
#[cfg(windows)]
pub mod names;
pub mod outputs;
pub mod phone;
pub mod playback;
pub mod player;
pub mod resample;
pub mod run;
pub mod settings;
#[cfg(windows)]
pub mod setup;
pub mod voice;
#[cfg(windows)]
pub mod win;
#[cfg(windows)]
pub mod win_driver;

/// Makes this thread one that handles sound: other programs that are busy do not hold it up.
pub fn hurry() {
    #[cfg(windows)]
    win::hurry();
}

/// Samples per second from the phone; one channel.
pub const RATE: u32 = 48_000;
/// Samples in a millisecond.
const MS: usize = RATE as usize / 1000;
