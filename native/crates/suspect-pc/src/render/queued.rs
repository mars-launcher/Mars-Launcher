//! How many finished pictures may wait for the screen, and which ticks of the game wait for that.
//!
//! Windows keeps up to three pictures that are done, and with the card as the slower part they are always there: what the player does is seen that much
//! later, and a frame that took long is followed by some that come too soon. With `SUSPECT_NATIVE_QUEUED_FRAMES` the window's buffers say when one was
//! taken, and a tick of the game begins only then. With Reflex, or while pictures are generated, others see to that and nothing here waits.
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Graphics::Dxgi::IDXGISwapChain3;
use windows::Win32::System::Threading::WaitForSingleObject;

use crate::d3d::err;

/// Pictures that wait at the most: 1 to 3. `None`: as many as Windows likes, and no tick waits.
pub(super) fn most(said: Option<&str>) -> Option<u32> {
    said?.trim().parse().ok().filter(|n| (1..=3).contains(n))
}

/// Whether a tick that begins has something to wait for. Windows' object counts one up for each picture that went to the screen, and a wait takes one:
/// so there is one wait for each present, and never one that nothing answers.
#[derive(Default)]
pub(super) struct Turns {
    /// There was a present that no tick has waited for yet. (How many, nobody needs to know: Windows' own count ends at the most there may be.)
    owed: bool,
    /// Waits in a row that took too long.
    late: u32,
    over: bool,
}

/// After so many it is left alone: somebody else has taken what was counted.
const LATE: u32 = 3;

impl Turns {
    pub(super) fn presented(&mut self) {
        self.owed = true;
    }

    /// Whether the tick that begins now is to wait.
    pub(super) fn waits(&mut self) -> bool {
        std::mem::take(&mut self.owed) && !self.over
    }

    /// A wait ended, `came`: in time. Whether that was the last one there is.
    pub(super) fn ended(&mut self, came: bool) -> bool {
        self.late = if came { 0 } else { self.late + 1 };
        self.over = self.late >= LATE;
        self.over
    }
}

/// What `SUSPECT_NATIVE_QUEUED_FRAMES` says, else Rage Mode.
pub(super) fn wanted() -> Option<u32> {
    static SAID: OnceLock<Option<u32>> = OnceLock::new();
    *SAID.get_or_init(|| most(std::env::var("SUSPECT_NATIVE_QUEUED_FRAMES").ok().as_deref()).or_else(crate::rage::queue))
}

/// Windows' object that counts. A tick that waits for it keeps it.
struct Object(HANDLE);
// SAFETY: a handle of this process's, which any thread may wait for.
unsafe impl Send for Object {}
// SAFETY: as above.
unsafe impl Sync for Object {}

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: ours, and nobody has it any more.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// That of the window's buffers as they are now.
static NOW: Mutex<Option<(Arc<Object>, Turns)>> = Mutex::new(None);
/// Since the last line: waits, their microseconds, the longest; those that took too long.
static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
/// No tick waits longer for the screen, whatever happens there.
const LONGEST: u32 = 100;

fn now() -> MutexGuard<'static, Option<(Arc<Object>, Turns)>> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The window's buffers, made with [`DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT`]: ticks wait for them until this goes.
pub(super) struct Holds(());

impl Holds {
    pub(super) fn new(swap: &IDXGISwapChain3, most: u32) -> Result<Holds, String> {
        // SAFETY: plain calls on live buffers; the handle is ours to close.
        let object = unsafe {
            swap.SetMaximumFrameLatency(most).map_err(err("how many pictures may wait"))?;
            swap.GetFrameLatencyWaitableObject()
        };
        if object.is_invalid() {
            return Err("nothing to wait for".into());
        }
        *now() = Some((Arc::new(Object(object)), Turns::default()));
        tracing::info!("PC renderer: at most {most} finished pictures wait for the screen, and a tick of the game begins when there is room for its own");
        Ok(Holds(()))
    }

    /// A picture went to the screen.
    pub(super) fn presented(&self) {
        if let Some((_, turns)) = &mut *now() {
            turns.presented();
        }
    }
}

impl Drop for Holds {
    fn drop(&mut self) {
        *now() = None;
    }
}

/// A tick of the game begins, on its thread, before it reads what the player does.
pub(super) fn tick() {
    let Some(object) = now().as_mut().and_then(|(object, turns)| turns.waits().then(|| object.clone())) else { return };
    let began = Instant::now();
    // SAFETY: the object lives as long as we have it.
    let came = unsafe { WaitForSingleObject(object.0, LONGEST) } == WAIT_OBJECT_0;
    let took = began.elapsed().as_micros() as u64;
    COUNTS[0].fetch_add(1, Relaxed);
    COUNTS[1].fetch_add(took, Relaxed);
    COUNTS[2].fetch_max(took, Relaxed);
    COUNTS[3].fetch_add((!came).into(), Relaxed);
    // (The window may have other buffers by now.)
    if let Some((_, turns)) = now().as_mut().filter(|(at, _)| Arc::ptr_eq(at, &object))
        && turns.ended(came)
    {
        tracing::warn!("PC renderer: the screen does not say when it took a picture: ticks no longer wait for it");
    }
}

/// What was counted since the last line.
pub(super) fn line() -> Option<String> {
    let [waits, took, longest, late] = COUNTS.each_ref().map(|c| c.swap(0, Relaxed));
    (waits > 0).then(|| {
        let ms = |us: u64| us as f64 / 1000.0;
        format!("waiting for the screen: {waits} ticks, {:.2} ms each, the longest {:.1} ms; {late} took too long", ms(took) / waits as f64, ms(longest))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_to_three_may_wait_and_anything_else_leaves_it_to_windows() {
        assert_eq!(["1", " 2 ", "3"].map(|s| most(Some(s))), [Some(1), Some(2), Some(3)]);
        assert_eq!(["0", "off", "4", "", "two"].map(|s| most(Some(s))), [None; 5]);
        assert_eq!(most(None), None);
    }

    #[test]
    fn a_tick_waits_once_for_each_present_and_not_before_the_first() {
        let mut t = Turns::default();
        assert!(!t.waits() && !t.waits(), "nothing was presented");
        t.presented();
        assert!(t.waits());
        assert!(!t.waits(), "a second tick for the same picture");
        t.presented();
        assert!(t.waits());
    }

    /// The loading screen presents and has no ticks. The first tick of the game is not to wait for all of those.
    #[test]
    fn presents_without_ticks_do_not_add_up() {
        let mut t = Turns::default();
        (0..500).for_each(|_| t.presented());
        assert_eq!((0..10).filter(|_| t.waits()).count(), 1);
    }

    #[test]
    fn three_late_waits_in_a_row_are_the_last_and_one_in_time_forgives() {
        let mut t = Turns::default();
        let mut wait = |came| {
            t.presented();
            assert!(t.waits());
            t.ended(came)
        };
        assert_eq!([false, false, true, false, false].map(&mut wait), [false; 5]);
        assert!(wait(false), "the third in a row");
        t.presented();
        assert!(!t.waits(), "it is over");
    }
}
