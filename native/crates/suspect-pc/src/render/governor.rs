//! Auto quality: while frames come slower than the player wants, [`super::ares`] goes a level down; with room to spare it comes back.
//! Ares alone: it can change from one frame to the next without the game starting again, and what the player chose stays as it is. (An upscaler's
//! render size and the shadows' quality change only by the title's frame reset, which makes its targets anew: not a thing to do by itself mid-game.)
use std::sync::Mutex;

use super::ares::Tier;
use super::frames;

/// So many of the last frames are averaged.
const RECENT: usize = 12;
/// So many frames in a row the average has to be too slow before a level goes. (One long frame is in it [`RECENT`] times, so alone it takes none.)
const SLOW: u32 = 2 * RECENT as u32;
/// And so many in a row with room before one comes back: longer, as one given back too soon only goes again.
const ROOM: u32 = 10 * RECENT as u32;
/// Levels there are to take away.
const MOST: u8 = 3;

#[derive(Default)]
struct State {
    /// The frames there had been when it last looked.
    seen: u64,
    /// Frames in a row that were too slow, and that had room to spare.
    slow: u32,
    room: u32,
    /// Levels taken away.
    down: u8,
}

impl State {
    /// `average`: milliseconds each of the last [`RECENT`] frames took.
    fn step(&mut self, target: f32, shown: u64, average: f32) {
        if shown == self.seen {
            return;
        }
        self.seen = shown;
        let fps = 1000.0 / average;
        // (The gap between the two lines is wider than a level costs, so it does not go back and forth.)
        self.slow = if fps < target * 0.95 { self.slow.saturating_add(1) } else { 0 };
        self.room = if fps > target * 1.15 { self.room.saturating_add(1) } else { 0 };
        if self.slow >= SLOW && self.down < MOST {
            self.down += 1;
        } else if self.room >= ROOM && self.down > 0 {
            self.down -= 1;
        } else {
            return;
        }
        // (The next one is judged by frames drawn at the new level.)
        (self.slow, self.room) = (0, 0);
        tracing::info!("PC renderer: auto quality: {average:.1} ms a frame lately, {target:.0} frames a second wanted: Ares {} levels under what was chosen", self.down);
    }
}

fn lower(chosen: Tier, down: u8) -> Tier {
    const ALL: [Tier; 5] = [Tier::Off, Tier::Performance, Tier::Balanced, Tier::Quality, Tier::Mock];
    let at = ALL.iter().position(|&t| t == chosen).unwrap_or(0);
    // (Never off: that is the player's to choose. Performance is the lowest.)
    ALL[at.saturating_sub(usize::from(down)).max(at.min(1))]
}

/// The tier to draw this frame with: `chosen`, or lower. `target`: frames a second wanted; 0: none. Called once a frame.
pub(super) fn tier(chosen: Tier, target: f32) -> Tier {
    static STATE: Mutex<State> = Mutex::new(State { seen: 0, slow: 0, room: 0, down: 0 });
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if target <= 0.0 || chosen == Tier::Off {
        *state = State::default();
        return chosen;
    }
    if let Some(average) = frames::average(RECENT) {
        state.step(target, frames::so_far(), average);
    }
    // (No further down than there is, or the way back would be long.)
    while state.down > 0 && lower(chosen, state.down - 1) == lower(chosen, state.down) {
        state.down -= 1;
    }
    lower(chosen, state.down)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// So many more frames, with that average; the levels taken away then.
    fn run(s: &mut State, frames: u32, average: f32) -> u8 {
        for _ in 0..frames {
            let next = s.seen + 1;
            s.step(60.0, next, average);
        }
        s.down
    }

    #[test]
    fn a_level_goes_when_frames_stay_slow_and_comes_back_with_room() {
        let mut s = State::default();
        // 40 a second.
        assert_eq!(run(&mut s, SLOW, 25.0), 1);
        // Just what is wanted: nothing moves.
        assert_eq!(run(&mut s, 200, 1000.0 / 60.0), 1);
        // 80 a second: not for long enough, then for long enough.
        assert_eq!(run(&mut s, ROOM - 1, 12.5), 1);
        assert_eq!(run(&mut s, 1, 12.5), 0);
    }

    #[test]
    fn one_long_frame_takes_no_level() {
        let mut s = State::default();
        // A frame of 200 ms is in the average for as many frames as that is of.
        assert_eq!(run(&mut s, RECENT as u32, (200.0 + 11.0 * 16.0) / 12.0), 0);
        assert_eq!(run(&mut s, 1, 16.0), 0);
        // And a frame looked at again is not another.
        for _ in 0..SLOW {
            s.step(60.0, 1000, 25.0);
        }
        assert_eq!(s.down, 0);
    }

    #[test]
    fn down_from_what_was_chosen() {
        assert_eq!([0, 1, 2, 9].map(|n| lower(Tier::Quality, n)), [Tier::Quality, Tier::Balanced, Tier::Performance, Tier::Performance]);
        assert_eq!(lower(Tier::Performance, 1), Tier::Performance);
        assert_eq!(lower(Tier::Off, 0), Tier::Off);
    }
}
