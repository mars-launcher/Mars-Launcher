//! Work beside the window, one after the other, in the order it was asked for: a setting is on the disk before the game that reads it starts, and before
//! Mars closes.
use std::sync::mpsc::{Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::thread::JoinHandle;

type Work = Box<dyn FnOnce() + Send>;

/// The thread that does it, once there was something to do.
#[derive(Default)]
pub(super) struct InTurn(Mutex<Option<(Sender<Work>, JoinHandle<()>)>>);

impl InTurn {
    pub(super) const fn new() -> InTurn {
        InTurn(Mutex::new(None))
    }

    pub(super) fn then(&self, work: impl FnOnce() + Send + 'static) {
        let mut by = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (to, _) = by.get_or_insert_with(|| {
            let (to, from) = channel::<Work>();
            // (What fails has said why, and the rest is done all the same.)
            let does = move || from.into_iter().for_each(|work| drop(std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))));
            (to, std::thread::spawn(does))
        });
        let _ = to.send(Box::new(work));
    }

    /// Waits until all of it is done.
    pub(super) fn finish(&self) {
        let by = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some((to, thread)) = by {
            drop(to);
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    fn slowly(all: &InTurn, done: &Arc<Mutex<Vec<u32>>>) {
        for n in 0..6 {
            let done = done.clone();
            all.then(move || {
                // (The first takes longest.)
                std::thread::sleep(Duration::from_millis(30 - 5 * u64::from(n)));
                done.lock().unwrap().push(n);
            });
        }
    }

    #[test]
    fn all_is_done_in_its_order_before_the_end_and_nobody_waits_until_then() {
        let (all, done) = (InTurn::new(), Arc::default());
        let began = Instant::now();
        slowly(&all, &done);
        assert!(began.elapsed() < Duration::from_millis(25), "who asks does not wait");
        all.finish();
        assert_eq!(*done.lock().unwrap(), [0, 1, 2, 3, 4, 5]);
        // The window may be opened again.
        slowly(&all, &done);
        all.finish();
        all.finish();
        assert_eq!(done.lock().unwrap().len(), 12);
    }

    #[test]
    fn work_that_fails_takes_nothing_else_with_it() {
        let (all, done) = (InTurn::new(), Arc::new(Mutex::new(false)));
        all.then(|| std::panic::resume_unwind(Box::new("on purpose")));
        let to = done.clone();
        all.then(move || *to.lock().unwrap() = true);
        all.finish();
        assert!(*done.lock().unwrap());
    }
}
