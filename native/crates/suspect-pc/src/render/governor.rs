//! Auto quality: while frames come slower than the player wants, [`super::ares`] goes a level down, and when it has none left (or does not run),
//! the edge shading ([`super::recorder::vrs`]) goes a level up, to the highest. With room to spare they come back the other way round: the edge
//! shading first, never lower than what the player chose.
//! These two alone: they can change from one frame to the next without the game starting again, and what the player chose stays as it is. (An
//! upscaler's render size and the shadows' quality change only by the title's frame reset, which makes its targets anew: not a thing to do by
//! itself mid-game.)
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::ares::Tier;
use super::frames;
use super::recorder::vrs;

/// So many of the last frames are averaged.
const RECENT: usize = 12;
/// So many frames in a row the average has to be too slow before a level goes. (One long frame is in it [`RECENT`] times, so alone it takes none.)
const SLOW: u32 = 2 * RECENT as u32;
/// And so many in a row with room before one comes back: longer, as one given back too soon only goes again.
const ROOM: u32 = 10 * RECENT as u32;
/// Ares not asked for so many frames does not run.
const LATELY: u64 = 30;

#[derive(Default)]
struct State {
    /// The frames there had been when it last looked.
    seen: u64,
    /// Frames in a row that were too slow, and that had room to spare.
    slow: u32,
    room: u32,
    /// Levels taken from Ares, and levels added to the edge shading.
    ares: u8,
    edges: u8,
    /// The levels there are under the tier of Ares that was chosen, and the frames there had been when it was last asked.
    under: u8,
    asked: u64,
}

impl State {
    const NEW: State = State { seen: 0, slow: 0, room: 0, ares: 0, edges: 0, under: 0, asked: 0 };

    /// `average`: milliseconds each of the last [`RECENT`] frames took. `most`: the levels there are, of Ares and of the edge shading.
    fn step(&mut self, target: f32, shown: u64, average: f32, [ares, edges]: [u8; 2]) {
        if shown == self.seen {
            return;
        }
        self.seen = shown;
        // (The player may have chosen coarser shading meanwhile.)
        self.edges = self.edges.min(edges);
        let fps = 1000.0 / average;
        // (The gap between the two lines is wider than a level costs, so it does not go back and forth.)
        self.slow = if fps < target * 0.95 { self.slow.saturating_add(1) } else { 0 };
        self.room = if fps > target * 1.15 { self.room.saturating_add(1) } else { 0 };
        if self.slow >= SLOW && self.ares < ares {
            self.ares += 1;
        } else if self.slow >= SLOW && self.edges < edges {
            self.edges += 1;
        } else if self.room >= ROOM && self.edges > 0 {
            self.edges -= 1;
        } else if self.room >= ROOM && self.ares > 0 {
            self.ares -= 1;
        } else {
            return;
        }
        // (The next one is judged by frames drawn at the new level.)
        (self.slow, self.room) = (0, 0);
        tracing::info!(
            "PC renderer: auto quality: {average:.1} ms a frame lately, {target:.0} frames a second wanted: Ares {} levels under what was chosen, edge shading {} over",
            self.ares,
            self.edges
        );
    }
}

/// The tiers of [`Tier`], from the least.
const TIERS: [Tier; 5] = [Tier::Off, Tier::Performance, Tier::Balanced, Tier::Quality, Tier::Mock];

/// The levels there are under `chosen`. (Never off: that is the player's to choose. Performance is the lowest.)
fn under(chosen: Tier) -> u8 {
    TIERS.iter().position(|&t| t == chosen).unwrap_or(0).saturating_sub(1) as u8
}

fn lower(chosen: Tier, down: u8) -> Tier {
    let at = TIERS.iter().position(|&t| t == chosen).unwrap_or(0);
    TIERS[at - usize::from(down.min(under(chosen)))]
}

fn state() -> MutexGuard<'static, State> {
    static STATE: Mutex<State> = Mutex::new(State::NEW);
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The tier of Ares to draw this frame with: `chosen`, or lower. `target`: frames a second wanted; 0: none. Asked where Ares is about to draw.
pub(super) fn tier(chosen: Tier, target: f32) -> Tier {
    let mut state = state();
    (state.under, state.asked) = (under(chosen), frames::so_far());
    if target <= 0.0 {
        return chosen;
    }
    // (No further down than there is, or the way back would be long.)
    state.ares = state.ares.min(state.under);
    lower(chosen, state.ares)
}

/// Looks at how fast frames come lately, and moves a level if it is time. `target`: as for [`tier`]. Called once a frame.
pub(super) fn frame(target: f32) {
    let mut state = state();
    if target <= 0.0 {
        (state.slow, state.room, state.ares, state.edges) = (0, 0, 0, 0);
    } else if frames::world_drawn() && !super::idle::resting() {
        // (Menus and a resting game say nothing about what the card can do.)
        if let Some(average) = frames::average(RECENT) {
            let shown = frames::so_far();
            let ares = if shown.saturating_sub(state.asked) <= LATELY { state.under } else { 0 };
            state.step(target, shown, average, [ares, vrs::room()]);
        }
    }
    vrs::more(state.edges.into());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// So many more frames, with that average, two levels of each there; the levels taken from Ares and added to the edge shading then.
    fn run(s: &mut State, frames: u32, average: f32) -> [u8; 2] {
        for _ in 0..frames {
            let next = s.seen + 1;
            s.step(60.0, next, average, [2, 2]);
        }
        [s.ares, s.edges]
    }

    #[test]
    fn a_level_goes_when_frames_stay_slow_and_comes_back_with_room() {
        let mut s = State::default();
        // 40 a second.
        assert_eq!(run(&mut s, SLOW, 25.0), [1, 0]);
        // Just what is wanted: nothing moves.
        assert_eq!(run(&mut s, 200, 1000.0 / 60.0), [1, 0]);
        // 80 a second: not for long enough, then for long enough.
        assert_eq!(run(&mut s, ROOM - 1, 12.5), [1, 0]);
        assert_eq!(run(&mut s, 1, 12.5), [0, 0]);
    }

    #[test]
    fn ares_goes_first_then_the_edge_shading_and_they_come_back_the_other_way_round() {
        let mut s = State::default();
        let slower: [[u8; 2]; 5] = std::array::from_fn(|_| run(&mut s, SLOW, 25.0));
        assert_eq!(slower, [[1, 0], [2, 0], [2, 1], [2, 2], [2, 2]]);
        let faster: [[u8; 2]; 5] = std::array::from_fn(|_| run(&mut s, ROOM, 12.5));
        assert_eq!(faster, [[2, 1], [2, 0], [1, 0], [0, 0], [0, 0]]);
    }

    #[test]
    fn one_long_frame_takes_no_level() {
        let mut s = State::default();
        // A frame of 200 ms is in the average for as many frames as that is of.
        assert_eq!(run(&mut s, RECENT as u32, (200.0 + 11.0 * 16.0) / 12.0), [0, 0]);
        assert_eq!(run(&mut s, 1, 16.0), [0, 0]);
        // And a frame looked at again is not another.
        for _ in 0..SLOW {
            s.step(60.0, 1000, 25.0, [2, 2]);
        }
        assert_eq!([s.ares, s.edges], [0, 0]);
    }

    #[test]
    fn down_from_what_was_chosen() {
        assert_eq!([0, 1, 2, 9].map(|n| lower(Tier::Quality, n)), [Tier::Quality, Tier::Balanced, Tier::Performance, Tier::Performance]);
        assert_eq!(lower(Tier::Performance, 1), Tier::Performance);
        assert_eq!(lower(Tier::Off, 0), Tier::Off);
        assert_eq!([Tier::Off, Tier::Performance, Tier::Mock].map(under), [0, 0, 3]);
    }
}
