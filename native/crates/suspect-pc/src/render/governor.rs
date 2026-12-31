//! Auto quality: while frames come slower than the player wants, [`super::ares`] goes a level down; with room to spare it comes back.
//! Ares alone: it can change from one frame to the next without the game starting again, and what the player chose stays as it is.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::ares::Tier;
use super::frames;

/// So long frames are counted before a level goes or comes.
const LOOK: Duration = Duration::from_secs(2);
/// A look this long was a load or a wait, and says nothing.
const STALE: Duration = Duration::from_secs(10);
/// Levels there are to take away.
const MOST: u8 = 3;

#[derive(Default)]
struct State {
    /// When the count began, and the frames then.
    since: Option<(Instant, u64)>,
    /// Levels taken away.
    down: u8,
}

impl State {
    fn step(&mut self, target: f32, shown: u64, now: Instant) {
        let Some((at, frames)) = self.since else {
            self.since = Some((now, shown));
            return;
        };
        let took = now.saturating_duration_since(at);
        if took < LOOK {
            return;
        }
        self.since = Some((now, shown));
        if took >= STALE {
            return;
        }
        let fps = shown.saturating_sub(frames) as f32 / took.as_secs_f32();
        // (The gap between the two lines is wider than a level costs, so it does not go back and forth.)
        if fps < target * 0.95 && self.down < MOST {
            self.down += 1;
        } else if fps > target * 1.15 && self.down > 0 {
            self.down -= 1;
        } else {
            return;
        }
        tracing::info!("PC renderer: auto quality: {fps:.0} frames a second, {target:.0} wanted: Ares {} levels under what was chosen", self.down);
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
    static STATE: Mutex<State> = Mutex::new(State { since: None, down: 0 });
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if target <= 0.0 || chosen == Tier::Off {
        *state = State::default();
        return chosen;
    }
    state.step(target, frames::so_far(), Instant::now());
    // (No further down than there is, or the way back would be long.)
    while state.down > 0 && lower(chosen, state.down - 1) == lower(chosen, state.down) {
        state.down -= 1;
    }
    lower(chosen, state.down)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_goes_when_frames_are_slow_and_comes_back_with_room() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let mut s = State::default();
        s.step(60.0, 0, after(0));
        // 40 a second.
        s.step(60.0, 80, after(2));
        assert_eq!(s.down, 1);
        // Just what is wanted: nothing moves.
        s.step(60.0, 200, after(4));
        assert_eq!(s.down, 1);
        // 80 a second.
        s.step(60.0, 360, after(6));
        assert_eq!(s.down, 0);
        // A load is not slowness.
        s.step(60.0, 361, after(30));
        assert_eq!(s.down, 0);
    }

    #[test]
    fn down_from_what_was_chosen() {
        assert_eq!([0, 1, 2, 9].map(|n| lower(Tier::Quality, n)), [Tier::Quality, Tier::Balanced, Tier::Performance, Tier::Performance]);
        assert_eq!(lower(Tier::Performance, 1), Tier::Performance);
        assert_eq!(lower(Tier::Off, 0), Tier::Off);
    }
}
