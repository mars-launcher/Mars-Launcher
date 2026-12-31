//! What each stage of a frame takes on the processor, for each frame the window showed, over all threads: recording the engine's draws and
//! dispatches, and what [`super::slow`] notes of the others. (So the stages lie side by side on many threads and do not add up to a frame's time; a
//! draw's wait for its shader is in the recording too.) The averages of the last looks go to the log and the panel of figures.
//! `SUSPECT_NATIVE_FRAME_TIMERS=0`: none of it.
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Acquire, Ordering::Relaxed, Ordering::Release};
use std::time::{Duration, Instant};

use super::frames;
use super::slow::{self, On};

pub(crate) const STAGES: usize = 6;
/// As the panel names them.
pub(crate) const NAMES: [&str; STAGES] =
    ["CPU recording", "CPU sending lists", "CPU waits for GPU", "CPU present", "CPU waits for shaders", "CPU compiling"];
/// All but the first, the recording.
const NOTED: [On; STAGES - 1] = [On::Lists, On::Card, On::Screen, On::Programs, On::Compiled];
/// So many looks, one a second, make the average.
const WINDOW: usize = 8;
/// A line in the log so often.
const SAY: Duration = Duration::from_secs(5);

static ON: AtomicBool = AtomicBool::new(false);
/// Ticks of the processor's counter spent recording since the start, all threads.
static RECORDING: AtomicU64 = AtomicU64::new(0);
/// The averages (milliseconds a frame, as bits of an `f32`), and whether there are any.
static AVERAGE: [AtomicU32; STAGES] = [const { AtomicU32::new(0) }; STAGES];
static KNOWN: AtomicBool = AtomicBool::new(false);

/// The processor's counter: cheaper to ask than the clock, which counts for a draw.
fn ticks() -> u64 {
    // SAFETY: a counter every x64 processor has.
    unsafe { std::arch::x86_64::_rdtsc() }
}

/// A draw or a dispatch is being recorded for as long as this lives.
pub(super) struct Recording(u64);

pub(super) fn recording() -> Recording {
    Recording(if ON.load(Relaxed) { ticks() } else { 0 })
}

impl Drop for Recording {
    fn drop(&mut self) {
        if self.0 != 0 {
            RECORDING.fetch_add(ticks().saturating_sub(self.0), Relaxed);
        }
    }
}

/// The averages for the panel; `None`: none yet, or none are taken.
pub(crate) fn now() -> Option<[f32; STAGES]> {
    KNOWN.load(Acquire).then(|| AVERAGE.each_ref().map(|ms| f32::from_bits(ms.load(Relaxed))))
}

/// The last [`WINDOW`] samples.
#[derive(Default)]
struct Rolling {
    last: [[f32; STAGES]; WINDOW],
    count: usize,
}

impl Rolling {
    /// One more: the average of those there are.
    fn add(&mut self, sample: [f32; STAGES]) -> [f32; STAGES] {
        self.last[self.count % WINDOW] = sample;
        self.count += 1;
        let have = &self.last[..self.count.min(WINDOW)];
        std::array::from_fn(|i| have.iter().map(|s| s[i]).sum::<f32>() / have.len() as f32)
    }
}

pub(super) struct Timers {
    /// The clock and the counter at the start: how long a tick is.
    began: (Instant, u64),
    /// Frames and sums at the last sample.
    frames: u64,
    sums: [u64; STAGES],
    rolling: Rolling,
    said: Instant,
}

/// Since the start: recording in ticks, the others in nanoseconds.
fn sums() -> [u64; STAGES] {
    let noted = slow::sums();
    std::array::from_fn(|i| if i == 0 { RECORDING.load(Relaxed) } else { noted[NOTED[i - 1] as usize] })
}

impl Timers {
    /// From now on draws are timed, unless the player says not.
    pub(super) fn from_env() -> Option<Timers> {
        if std::env::var("SUSPECT_NATIVE_FRAME_TIMERS").is_ok_and(|v| v.trim() == "0") {
            return None;
        }
        ON.store(true, Relaxed);
        let now = Instant::now();
        Some(Timers { began: (now, ticks()), frames: frames::so_far(), sums: sums(), rolling: Rolling::default(), said: now })
    }

    /// One look.
    pub(super) fn look(&mut self) {
        let shown = frames::so_far();
        let frames = shown.saturating_sub(self.frames);
        // (With no frame since, what was spent counts for the next one.)
        if frames == 0 {
            return;
        }
        let now = sums();
        let tick = self.began.0.elapsed().as_nanos() as f64 / ticks().saturating_sub(self.began.1).max(1) as f64;
        let sample = std::array::from_fn(|i| {
            let spent = now[i].saturating_sub(self.sums[i]) as f64 * if i == 0 { tick } else { 1.0 };
            (spent / frames as f64 / 1e6) as f32
        });
        (self.frames, self.sums) = (shown, now);
        let average = self.rolling.add(sample);
        for (to, ms) in AVERAGE.iter().zip(average) {
            to.store(ms.to_bits(), Relaxed);
        }
        KNOWN.store(true, Release);
        if self.said.elapsed() >= SAY {
            self.said = Instant::now();
            let all: Vec<String> = NAMES.iter().zip(average).map(|(name, ms)| format!("{name} {ms:.2}")).collect();
            tracing::info!("PC renderer: stages, ms a frame over all threads: {}", all.join(", "));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_average_is_of_the_last_samples_only() {
        let all = |ms: f32| [ms; STAGES];
        let mut rolling = Rolling::default();
        assert_eq!(rolling.add(all(2.0)), all(2.0));
        assert_eq!(rolling.add(all(4.0)), all(3.0));
        for _ in 0..WINDOW {
            rolling.add(all(8.0));
        }
        assert_eq!(rolling.add(all(8.0)), all(8.0));
    }
}
