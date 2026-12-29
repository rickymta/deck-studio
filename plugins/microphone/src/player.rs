//! Watches the output devices and keeps the wanted one open. It has a thread of its own: Windows
//! may take its time for both.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use crate::outputs::Output;
use crate::playback::Playback;

/// How often the open output is looked after.
const CHECK: Duration = Duration::from_millis(500);
/// How often the outputs are listed.
const LIST: Duration = Duration::from_secs(2);

/// The output devices of the computer.
pub trait Outputs {
    /// Plays for as long as it exists.
    type Stream: Stream;

    fn list(&mut self) -> Result<Vec<Output>, String>;
    fn open(&mut self, id: &str, playback: Arc<Playback>) -> Result<Self::Stream, String>;

    /// Why the microphone of DeckStudio's own driver is not in the list although it should be.
    fn problem(&mut self) -> Option<String> {
        None
    }
}

pub trait Stream {
    /// Why it does not play any more, if so.
    fn failure(&self) -> Option<String>;
}

pub enum News {
    Outputs(Result<Vec<Output>, String>),
    /// See [`Outputs::problem`].
    Problem(Option<String>),
    /// Whether the output with this id plays.
    Playing(String, Result<(), String>),
}

/// Plays to the output that was last asked for, until the sender of `wanted` is dropped.
pub fn run<O: Outputs>(
    mut outputs: O,
    playback: &Arc<Playback>,
    wanted: &Receiver<Option<String>>,
    tell: impl Fn(News),
) {
    let mut open: Option<(String, Option<O::Stream>)> = None;
    let mut listed = None;
    let mut problem = None;
    let mut list_at = Instant::now();
    loop {
        if Instant::now() >= list_at {
            let list = outputs.list();
            if listed.as_ref() != Some(&list) {
                listed = Some(list.clone());
                tell(News::Outputs(list));
            }
            let now = outputs.problem();
            if now != problem {
                problem.clone_from(&now);
                tell(News::Problem(now));
            }
            list_at = Instant::now() + LIST;
        }
        if let Some((id, stream)) = &mut open {
            let failure = stream.as_ref().map(Stream::failure);
            if let Some(Some(failure)) = &failure {
                eprintln!("the output stopped: {failure}");
            }
            if failure != Some(None) {
                // The old one must be gone first.
                *stream = None;
                let opened = outputs.open(id, playback.clone());
                tell(News::Playing(
                    id.clone(),
                    opened.as_ref().map(|_| ()).map_err(Clone::clone),
                ));
                *stream = opened.ok();
            }
        }
        match wanted.recv_timeout(CHECK) {
            Ok(mut id) => {
                id = wanted.try_iter().last().unwrap_or(id);
                if open.as_ref().map(|(id, _)| id) != id.as_ref() {
                    open = id.map(|id| (id, None));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}
