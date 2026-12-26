//! Pictures on their way to the decoder. Each one builds on those before it, so none can be left out
//! alone: when too many wait, all go, up to the next key frame.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

/// 200 ms at 30 pictures per second.
const MAX_PICTURES: usize = 6;

#[derive(Debug, PartialEq, Eq)]
pub enum Job {
    /// Another phone, or none: forget what was shown.
    Reset,
    /// How far the next pictures are turned.
    Rotation(u32),
    /// A message of the phone with a picture in it.
    Picture(Vec<u8>),
}

#[derive(Default)]
struct Waiting {
    jobs: VecDeque<Job>,
    pictures: usize,
    has_key_frame: bool,
    in_use: bool,
}

#[derive(Default)]
pub struct Backlog {
    waiting: Mutex<Waiting>,
    changed: Condvar,
}

impl Backlog {
    fn lock(&self) -> MutexGuard<'_, Waiting> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn reset(&self) {
        let mut waiting = self.lock();
        waiting.drop_pictures();
        waiting.jobs.clear();
        waiting.jobs.push_back(Job::Reset);
        self.changed.notify_all();
    }

    pub fn rotation(&self, rotation: u32) {
        let mut waiting = self.lock();
        // The decoder may be behind with pictures, never with these alone.
        if waiting
            .jobs
            .back()
            .is_some_and(|j| matches!(j, Job::Rotation(_)))
        {
            waiting.jobs.pop_back();
        }
        waiting.jobs.push_back(Job::Rotation(rotation));
        self.changed.notify_all();
    }

    /// Whether a key frame is needed to go on.
    pub fn picture(&self, key: bool, message: Vec<u8>) -> bool {
        let mut waiting = self.lock();
        // Nobody looks: do not spend time on decoding.
        if !waiting.in_use {
            return false;
        }
        if waiting.pictures >= MAX_PICTURES {
            waiting.drop_pictures();
        }
        if !key && !waiting.has_key_frame {
            return true;
        }
        waiting.has_key_frame = true;
        waiting.pictures += 1;
        waiting.jobs.push_back(Job::Picture(message));
        self.changed.notify_all();
        false
    }

    /// The decoder lost its way.
    pub fn restart(&self) {
        self.lock().drop_pictures();
    }

    /// Whether somebody looks: a program or the preview.
    pub fn set_in_use(&self, in_use: bool) {
        let mut waiting = self.lock();
        waiting.in_use = in_use;
        if !in_use {
            waiting.drop_pictures();
        }
    }

    /// Whether nothing waits.
    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.lock().jobs.is_empty()
    }

    /// Waits for the next one.
    pub fn next(&self) -> Job {
        let mut waiting = self.lock();
        loop {
            if let Some(job) = waiting.jobs.pop_front() {
                if matches!(job, Job::Picture(_)) {
                    waiting.pictures -= 1;
                }
                return job;
            }
            waiting = self
                .changed
                .wait(waiting)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl Waiting {
    fn drop_pictures(&mut self) {
        self.jobs.retain(|job| !matches!(job, Job::Picture(_)));
        self.pictures = 0;
        self.has_key_frame = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_use() -> Backlog {
        let backlog = Backlog::default();
        backlog.set_in_use(true);
        backlog
    }

    #[test]
    fn starts_at_a_key_frame() {
        let backlog = in_use();
        assert!(backlog.picture(false, vec![1]));
        assert!(!backlog.picture(true, vec![2]));
        assert!(!backlog.picture(false, vec![3]));
        assert_eq!(backlog.next(), Job::Picture(vec![2]));
        assert_eq!(backlog.next(), Job::Picture(vec![3]));
        backlog.restart();
        assert!(backlog.picture(false, vec![4]));
    }

    #[test]
    fn never_piles_up() {
        let backlog = in_use();
        backlog.rotation(90);
        backlog.picture(true, vec![0]);
        let needed = (0..1000)
            .filter(|_| backlog.picture(false, vec![1]))
            .count();
        assert_eq!(needed, 1000 - (MAX_PICTURES - 1));
        assert!(!backlog.picture(true, vec![9]));
        // The turn is kept, the pictures before the key frame are not.
        assert_eq!(backlog.next(), Job::Rotation(90));
        assert_eq!(backlog.next(), Job::Picture(vec![9]));
        for turn in 0..1000 {
            backlog.rotation(turn);
        }
        assert_eq!(backlog.next(), Job::Rotation(999));
        assert!(backlog.lock().jobs.is_empty());
    }

    #[test]
    fn idle_without_a_program() {
        let backlog = in_use();
        backlog.picture(true, vec![1]);
        backlog.set_in_use(false);
        assert!(!backlog.picture(true, vec![2]));
        backlog.set_in_use(true);
        assert!(backlog.picture(false, vec![3]));
        backlog.reset();
        assert_eq!(backlog.next(), Job::Reset);
        assert!(backlog.lock().jobs.is_empty());
    }
}
