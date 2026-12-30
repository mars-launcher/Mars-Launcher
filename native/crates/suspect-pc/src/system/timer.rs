//! Windows' timer at one millisecond, while the game needs it. It is the whole PC's: whoever asks for it says when it is done with.
use std::sync::{Mutex, PoisonError};

use windows_sys::Win32::Media::{timeBeginPeriod, timeEndPeriod};

/// Asks Windows for it and gives it back. Both answer nought when it was done.
pub(super) struct Fine {
    ask: fn(u32) -> u32,
    give: fn(u32) -> u32,
    has: Mutex<bool>,
}

/// Milliseconds.
const STEP: u32 = 1;

impl Fine {
    pub(super) const fn new(ask: fn(u32) -> u32, give: fn(u32) -> u32) -> Fine {
        Fine { ask, give, has: Mutex::new(false) }
    }

    /// From now on (`true`), or no longer. Whether anything changed.
    pub(super) fn set(&self, on: bool) -> bool {
        // (Who ends the game waits for nobody: with the process Windows takes it back by itself.)
        let has = if on { Ok(self.has.lock().unwrap_or_else(PoisonError::into_inner)) } else { self.has.try_lock().map_err(|_| ()) };
        let Ok(mut has) = has else { return false };
        let changes = *has != on && (if on { self.ask } else { self.give })(STEP) == 0;
        if changes {
            *has = on;
        }
        changes
    }
}

// SAFETY: plain requests of this process.
static TIMER: Fine = Fine::new(|ms| unsafe { timeBeginPeriod(ms) }, |ms| unsafe { timeEndPeriod(ms) });

/// The game runs (`true`); or it rests, ends or has crashed.
pub(crate) fn fine(on: bool) {
    if TIMER.set(on) {
        tracing::info!("Windows' timer: {}", if on { "one millisecond, while the game runs" } else { "given back" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

    #[test]
    fn it_is_given_back_exactly_as_often_as_it_was_asked_for() {
        static OPEN: AtomicI32 = AtomicI32::new(0);
        static CALLS: AtomicI32 = AtomicI32::new(0);
        fn count(by: i32, step: u32) -> u32 {
            assert_eq!(step, 1);
            CALLS.fetch_add(1, Relaxed);
            OPEN.fetch_add(by, Relaxed);
            0
        }
        let fine = Fine::new(|n| count(1, n), |n| count(-1, n));
        // The game ends before it began: nothing to give back.
        assert!(!fine.set(false));
        assert!(fine.set(true) && !fine.set(true));
        assert_eq!(OPEN.load(Relaxed), 1);
        // It rests, goes on, crashes, and what ends it says so again.
        assert!(fine.set(false) && fine.set(true) && fine.set(false) && !fine.set(false));
        assert_eq!((OPEN.load(Relaxed), CALLS.load(Relaxed)), (0, 4));
    }

    #[test]
    fn what_windows_refused_is_not_given_back() {
        static GIVEN: AtomicI32 = AtomicI32::new(0);
        let fine = Fine::new(|_| 97, |_| GIVEN.fetch_add(1, Relaxed) as u32);
        assert!(!fine.set(true) && !fine.set(false));
        assert_eq!(GIVEN.load(Relaxed), 0);
    }

    /// Whoever crashed may hold the lock: the end does not wait for it.
    #[test]
    fn a_crash_in_the_middle_does_not_hold_the_end_up() {
        let fine = Fine::new(|_| 0, |_| 0);
        let _held = fine.has.lock().unwrap();
        assert!(!fine.set(false));
    }
}
