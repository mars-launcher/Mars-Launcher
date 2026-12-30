//! What the renderer knows of itself that the player's panel of figures shows (`crate::panels`, "overlay"). Asked twice a second while that is open.
use std::sync::OnceLock;
use std::sync::atomic::Ordering::Relaxed;

use windows::Win32::Graphics::Dxgi::*;

use super::slow::{self, KINDS};
use super::{card, frames, handles, hdr, hooks, reflex, rr, upscaler};

/// Counted since the start.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Counted {
    pub(crate) frames: u64,
    pub(crate) draws: u64,
    /// Draws left out because their pipeline was not made yet.
    pub(crate) late: u64,
    pub(crate) pipelines: u64,
    /// What may have held a frame up ([`slow::On`]), in nanoseconds of all threads.
    pub(crate) held: [u64; KINDS],
}

pub(crate) fn counted() -> Counted {
    let [draws, late, pipelines] = hooks::drawn().unwrap_or_default();
    Counted { frames: frames::so_far(), draws, late, pipelines, held: slow::sums() }
}

/// What the picture is made with.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Made {
    /// How large the engine's picture is, whatever the window's size.
    pub(crate) output: [u32; 2],
    /// The upscaler in the place of the engine's own and the size the engine draws in for it.
    pub(crate) upscaler: Option<(&'static str, [u32; 2])>,
    pub(crate) hdr: bool,
    /// 0: off, 1: on, 2: with the card at its highest clock.
    pub(crate) reflex: u8,
    pub(crate) rays: bool,
    pub(crate) reconstruction: rr::State,
}

/// The size of the engine's picture shown last (0: none yet).
static OUTPUT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The engine's picture that is about to be shown is so large.
pub(super) fn shows([width, height]: [u32; 2]) {
    OUTPUT.store(u64::from(width) << 32 | u64::from(height), std::sync::atomic::Ordering::Relaxed);
}

/// Of the engine's picture; `window`: how large it is shown, which counts for it until there is one. (A picture of 2560x1440 on a screen of 1920x1080 is
/// made at its own size and brought down.)
pub(crate) fn made(window: [u32; 2]) -> Made {
    let output = match OUTPUT.load(std::sync::atomic::Ordering::Relaxed) {
        0 => window,
        size => [(size >> 32) as u32, size as u32],
    };
    Made { output, upscaler: upscaler::draws_for(output), hdr: hdr::on(), reflex: reflex::now(), rays: hooks::rays(), reconstruction: rr::state() }
}

/// Bytes of the card's memory by what they are for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Kept {
    /// Textures of the game's files that something has; those nothing has any more, which make room for whatever needs it; and what is free in the
    /// heaps they lie in.
    pub(crate) files: u64,
    pub(crate) later: u64,
    pub(crate) free: u64,
    /// Textures the engine makes itself, most of them to draw into.
    pub(crate) drawn: u64,
    /// The title's memory that the card reads: buffers, and the frames' data.
    pub(crate) buffers: u64,
}

pub(crate) fn kept() -> Kept {
    let ((all, free), later) = handles::files().map_or(((0, 0), 0), |files| (files.memory(), files.kept_for_later()));
    let later = later.min(all - free);
    let [drawn, buffers] = hooks::kept().unwrap_or_default();
    Kept { files: all - free - later, later, free, drawn, buffers }
}

/// The draws of a frame, over the frames since this was asked last (as soon as there are some). None: it is asked for the first time.
pub(crate) fn draws_of_a_frame() -> Option<u64> {
    static LAST: std::sync::Mutex<Option<Drawn>> = std::sync::Mutex::new(None);
    let [draws, ..] = hooks::drawn()?;
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let now = Drawn::after(last.take(), frames::so_far(), draws);
    last.insert(now).each
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Drawn {
    frames: u64,
    draws: u64,
    each: Option<u64>,
}

impl Drawn {
    fn after(before: Option<Drawn>, frames: u64, draws: u64) -> Drawn {
        match before {
            Some(b) if frames.saturating_sub(b.frames) < 10 => b,
            Some(b) => Drawn { frames, draws, each: Some(draws.saturating_sub(b.draws) / (frames - b.frames)) },
            None => Drawn { frames, draws, each: None },
        }
    }
}

/// Bytes of the files' textures that something has, and how many there may be before the card's limit is reached.
pub(crate) fn textures() -> Option<[u64; 2]> {
    let [used, room] = card::memory_used()?;
    let kept = kept();
    (kept.files > 0).then(|| [kept.files, kept.files + (kept.later + kept.free + room.saturating_sub(used))])
}

/// Whether Ares is on, and its time on the card a frame in milliseconds, once that is known.
pub(crate) fn ares() -> Option<(bool, Option<f32>)> {
    hooks::ares()
}

/// How the engine's pictures get to the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Shown {
    /// Refreshes of the screen a picture stays for at least; 0: it is not waited for.
    pub(crate) interval: u32,
    /// It may be shown in the middle of one.
    pub(crate) tears: bool,
    /// The desktop puts it on the screen, not the display's own hardware. None: Windows has not said.
    pub(crate) composed: Option<bool>,
}

static SHOWN: std::sync::Mutex<Option<Shown>> = std::sync::Mutex::new(None);

/// The window's pictures are presented so from now on.
pub(super) fn presents(interval: u32, tears: bool, composed: Option<bool>) {
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = Some(Shown { interval, tears, composed });
}

pub(crate) fn shown() -> Option<Shown> {
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// What the start made of pipelines, before a draw wanted them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Warm {
    pub(crate) over: bool,
    pub(crate) made: u64,
    /// Of them, those the driver had only to be given back.
    pub(crate) from_disk: u64,
    pub(crate) seconds: f32,
}

static WARM: std::sync::Mutex<Option<Warm>> = std::sync::Mutex::new(None);

pub(super) fn warms(warm: Warm) {
    *WARM.lock().unwrap_or_else(|e| e.into_inner()) = Some(warm);
}

pub(crate) fn warm() -> Option<Warm> {
    *WARM.lock().unwrap_or_else(|e| e.into_inner())
}

fn adapter() -> Option<&'static IDXGIAdapter3> {
    static ADAPTER: OnceLock<Option<IDXGIAdapter3>> = OnceLock::new();
    let device = &card::get()?.device;
    let find = || {
        // SAFETY: plain creations and questions.
        unsafe { CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?.EnumAdapterByLuid(device.GetAdapterLuid()).ok() }
    };
    ADAPTER.get_or_init(find).as_ref()
}

/// What the game has, and what Windows gives it: of the card's own memory, and of the PC's that the card reads.
pub(crate) fn memory() -> Option<[[u64; 2]; 2]> {
    let of = |kind| {
        let mut said = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        // SAFETY: a plain question, with room for the answer.
        unsafe { adapter()?.QueryVideoMemoryInfo(0, kind, &mut said) }.ok()?;
        Some([said.CurrentUsage, said.Budget])
    };
    Some([of(DXGI_MEMORY_SEGMENT_GROUP_LOCAL)?, of(DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL)?])
}

/// The card's name as Windows has it.
pub(crate) fn card_name() -> Option<String> {
    // SAFETY: a plain question.
    let said = unsafe { adapter()?.GetDesc1() }.ok()?;
    Some(String::from_utf16_lossy(said.Description.split(|&c| c == 0).next()?))
}

/// The card's maker, its number and its board's.
pub(crate) fn card_ids() -> Option<(u32, u32, u32)> {
    // SAFETY: a plain question.
    let said = unsafe { adapter()?.GetDesc1() }.ok()?;
    Some((said.VendorId, said.DeviceId, said.SubSysId))
}

/// [`hooks::kept`] and [`hooks::drawn`] of a renderer.
impl super::recorder::Renderer {
    pub(super) fn drawn(&self) -> [u64; 3] {
        [self.counts.draws.load(Relaxed), self.programs.late(), self.programs.made()]
    }

    pub(super) fn bytes_kept(&self) -> [u64; 2] {
        [self.textures.bytes_there(), self.space.bytes_on_card()]
    }
}

#[cfg(test)]
mod tests {
    use super::Drawn;

    #[test]
    fn draws_are_counted_over_some_frames_and_stay_until_there_are_more() {
        let first = Drawn::after(None, 100, 50_000);
        assert_eq!(first.each, None);
        let then = Drawn::after(Some(first), 160, 50_000 + 60 * 4812);
        assert_eq!(then.each, Some(4812));
        // Two frames later the figure is the same: so few say nothing.
        assert_eq!(Drawn::after(Some(then), 162, 900_000), then);
    }
}
