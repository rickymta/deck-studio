//! The direct way to SoundStudio, an app that mixes the sound of the computer. It uses the same
//! virtual cable for music, where the phone would be mixed in with it. While it wants the phone,
//! it has a named pipe open: whether that is there is the question whether it wants it.

use std::io::{self, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::RATE;
use crate::playback::{Feed, Playback};

pub const PIPE: &str = r"\\.\pipe\SoundStudio-phone";
/// First of all, and then 16-bit samples, little-endian: one channel at 48 kHz.
pub const HELLO: [u8; 8] = *b"DSMIC1\0\0";

/// How often to look whether SoundStudio wants the phone.
const LOOK: Duration = Duration::from_millis(500);
const BLOCK: Duration = Duration::from_millis(10);
const SAMPLES: usize = RATE as usize / 100;
/// After a longer stop of the computer, what was missed is not made up for.
const LATE: Duration = Duration::from_millis(100);

/// Opens the pipe. Whoever made it cannot act as this user.
#[cfg(windows)]
pub fn connect() -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const SECURITY_IDENTIFICATION: u32 = 0x0001_0000;
    std::fs::OpenOptions::new()
        .write(true)
        .security_qos_flags(SECURITY_IDENTIFICATION)
        .open(PIPE)
        .ok()
}

/// Sends the phone there whenever `sending` and `connect` succeeds. `tell` says whether it does,
/// and returns false when nobody listens any more.
pub fn run<W: Write>(
    playback: &Playback,
    sending: &Arc<AtomicBool>,
    mut connect: impl FnMut() -> Option<W>,
    tell: impl Fn(bool) -> bool,
) {
    // The plugin ends with its process, or in a test when nobody holds the other `sending`.
    while Arc::strong_count(sending) > 1 {
        if sending.load(Ordering::Relaxed)
            && let Some(mut to) = connect()
        {
            if !tell(true) {
                return;
            }
            if let Err(e) = send(playback, sending, &mut to) {
                eprintln!("SoundStudio does not take the phone any more: {e}");
            }
            drop(to);
            if !tell(false) {
                return;
            }
        }
        thread::sleep(LOOK);
    }
}

/// Until the phone stops or the other end is gone.
fn send(playback: &Playback, sending: &AtomicBool, to: &mut impl Write) -> io::Result<()> {
    to.write_all(&HELLO)?;
    let mut feed = Feed::new(RATE, 1);
    let mut block = [0.0; SAMPLES];
    let mut bytes = [0; SAMPLES * 2];
    let mut next = Instant::now();
    while sending.load(Ordering::Relaxed) {
        feed.fill(playback, &mut block);
        for (to, x) in bytes.as_chunks_mut().0.iter_mut().zip(block) {
            *to = ((x * 32_767.0) as i16).to_le_bytes();
        }
        to.write_all(&bytes)?;
        next += BLOCK;
        let now = Instant::now();
        if now > next + LATE {
            next = now;
        }
        thread::sleep(next.saturating_duration_since(now));
    }
    Ok(())
}
