//! For PCs with little memory: about once a second a look at how much of the PC's RAM and of the card's budget is in use. Past the line, what can go
//! without anybody waiting for it goes: the textures of the files that nobody shows, and the buffers for rows that nobody has. Textures in use stay.
//! `SUSPECT_NATIVE_MEMORY_GUARD`: the line in percent; `0` or `off`: no looks.
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use super::card;
use super::files::Files;

const USUAL: u32 = 85;
/// The card's own line is no lower: the game fills its budget with textures on purpose, and to let them go early only has them read again.
const CARD: u32 = 95;
/// The least between two times it lets things go.
const AGAIN: Duration = Duration::from_secs(30);
/// So many percent below the line it counts as crossed anew the next time.
const BELOW: u32 = 5;

/// When something last went, and how many bytes of textures and buffers.
static LAST: Mutex<Option<(Instant, u64)>> = Mutex::new(None);

/// The last time the guard let something go: how long ago, and how many bytes. `None`: not yet (or there is no guard).
pub(crate) fn last() -> Option<(Duration, u64)> {
    LAST.lock().unwrap_or_else(PoisonError::into_inner).map(|(at, bytes)| (at.elapsed(), bytes))
}

/// The line the player's words ask for; `None`: none.
fn line(said: Option<&str>) -> Option<u32> {
    let Some(said) = said.map(str::trim) else { return Some(USUAL) };
    if said.eq_ignore_ascii_case("off") {
        return None;
    }
    match said.parse::<u32>() {
        Ok(0) => None,
        Ok(percent @ 1..=100) => Some(percent),
        _ => Some(USUAL),
    }
}

fn percent(used: u64, all: u64) -> u32 {
    used.saturating_mul(100).checked_div(all).unwrap_or(0) as u32
}

/// All of the PC's RAM and what is free of it, in bytes.
fn ram() -> Option<[u64; 2]> {
    // SAFETY: a structure that says how large it is.
    unsafe {
        let mut all: MEMORYSTATUSEX = std::mem::zeroed();
        all.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut all) != 0).then_some([all.ullTotalPhys, all.ullAvailPhys])
    }
}

pub(super) struct Guard {
    line: u32,
    /// It was over the line and has not been well below it since.
    over: bool,
    acted: Option<Instant>,
}

impl Guard {
    pub(super) fn from_env() -> Option<Guard> {
        line(std::env::var("SUSPECT_NATIVE_MEMORY_GUARD").ok().as_deref()).map(Guard::at)
    }

    fn at(line: u32) -> Guard {
        Guard { line, over: false, acted: None }
    }

    /// Whether to let things go now, with so much in use; if so, whether the line was crossed anew.
    fn due(&mut self, used: u32, now: Instant) -> Option<bool> {
        if used < self.line {
            if used + BELOW <= self.line {
                self.over = false;
            }
            return None;
        }
        if self.acted.is_some_and(|at| now.saturating_duration_since(at) < AGAIN) {
            return None;
        }
        self.acted = Some(now);
        Some(!std::mem::replace(&mut self.over, true))
    }

    /// One look.
    pub(super) fn look(&mut self, files: &Files) {
        let (ram, vram) = (ram(), card::memory_used());
        let ram_used = ram.map_or(0, |[all, free]| percent(all.saturating_sub(free), all));
        let vram_used = vram.map_or(0, |[used, room]| percent(used, room));
        let used = if vram_used >= CARD { ram_used.max(vram_used) } else { ram_used };
        let Some(anew) = self.due(used, Instant::now()) else { return };
        let (textures, bytes, rows) = files.let_go();
        if textures > 0 || rows > 0 {
            *LAST.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), bytes + rows));
        }
        // (Where there was nothing to let go, that is said once.)
        if anew || textures > 0 || rows > 0 {
            let ram_free = ram.map_or(0, |[_, free]| free >> 20);
            let vram_free = vram.map_or(0, |[used, room]| room.saturating_sub(used) >> 20);
            tracing::warn!(
                "PC renderer: memory guard: {ram_used}% of the PC's RAM is in use ({ram_free} MiB free) and {vram_used}% of the card's budget ({vram_free} \
                 MiB free), the line is {}% (at least 95% for the card): {textures} textures nobody shows went ({} MiB) and {} MiB of buffers for rows",
                self.line,
                bytes >> 20,
                rows >> 20
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_is_what_is_said() {
        assert_eq!([None, Some(" 70 "), Some("100"), Some("x"), Some("101")].map(line), [Some(85), Some(70), Some(100), Some(85), Some(85)]);
        assert_eq!([Some("0"), Some("off"), Some("OFF")].map(line), [None, None, None]);
    }

    #[test]
    fn things_go_past_the_line_and_not_all_the_time() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut guard = Guard::at(85);
        assert_eq!(guard.due(84, after(0)), None);
        assert_eq!(guard.due(85, after(1)), Some(true));
        assert_eq!(guard.due(99, after(2)), None, "too soon");
        assert_eq!(guard.due(90, after(31)), Some(false));
        // Just below the line is not yet below.
        assert_eq!(guard.due(83, after(62)), None);
        assert_eq!(guard.due(90, after(63)), Some(false));
        assert_eq!(guard.due(80, after(94)), None);
        assert_eq!(guard.due(90, after(95)), Some(true));
    }

    #[test]
    fn a_part_of_nothing_is_nothing() {
        assert_eq!([percent(17, 20), percent(1, 0)], [85, 0]);
    }
}
