//! The newest decoded picture, for whoever wants to show it.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::picture::Picture;

#[derive(Default)]
struct Shown {
    picture: Option<Arc<Picture>>,
    /// Grows with every change.
    number: u64,
    mirror: bool,
    since: Option<Instant>,
}

#[derive(Default)]
pub struct Screen {
    shown: Mutex<Shown>,
    changed: Condvar,
}

pub enum Next {
    Unchanged,
    Nothing,
    Picture { picture: Arc<Picture>, mirror: bool },
}

impl Screen {
    fn lock(&self) -> MutexGuard<'_, Shown> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns the one it replaces, so that its memory can be used again.
    pub fn show(&self, picture: Picture) -> Option<Arc<Picture>> {
        let mut shown = self.lock();
        shown.number += 1;
        shown.since = Some(Instant::now());
        self.changed.notify_all();
        shown.picture.replace(Arc::new(picture))
    }

    pub fn clear(&self) {
        let mut shown = self.lock();
        if shown.picture.take().is_some() {
            shown.number += 1;
            self.changed.notify_all();
        }
    }

    /// Clears it when the last picture is older than this: better none than a frozen one.
    pub fn clear_after(&self, age: Duration) {
        let old = self.lock().since.is_some_and(|since| since.elapsed() > age);
        if old {
            self.clear();
        }
    }

    pub fn set_mirror(&self, mirror: bool) {
        self.lock().mirror = mirror;
    }

    /// What is there when it is not number `seen` any more, waiting for that for up to `time`.
    pub fn next(&self, seen: &mut Option<u64>, time: Duration) -> Next {
        let unchanged = |shown: &mut Shown| Some(shown.number) == *seen;
        let (shown, _) = self
            .changed
            .wait_timeout_while(self.lock(), time, unchanged)
            .unwrap_or_else(PoisonError::into_inner);
        if Some(shown.number) == *seen {
            return Next::Unchanged;
        }
        *seen = Some(shown.number);
        match &shown.picture {
            None => Next::Nothing,
            Some(picture) => Next::Picture {
                picture: picture.clone(),
                mirror: shown.mirror,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gives_each_picture_once() {
        let screen = Screen::default();
        let mut seen = None;
        let mut next = || screen.next(&mut seen, Duration::from_millis(5));
        assert!(matches!(next(), Next::Nothing));
        assert!(matches!(next(), Next::Unchanged));
        assert!(screen.show(Picture::gray(16, 16)).is_none());
        assert!(screen.show(Picture::gray(32, 16)).is_some());
        let Next::Picture { picture, .. } = next() else {
            panic!("no picture");
        };
        assert_eq!(picture.width, 32);
        assert!(matches!(next(), Next::Unchanged));
        screen.clear_after(Duration::from_secs(60));
        assert!(matches!(next(), Next::Unchanged));
        screen.clear_after(Duration::ZERO);
        assert!(matches!(next(), Next::Nothing));
    }
}
