//! The shadow maps' draws, which a player can leave out while the game runs (`docs/PC_RENDER.md`, "Light the player leaves out").
//!
//! A shadow map is a depth texture like the picture's own depth, and its draws look like those. The engine says which are which: it records a frame
//! in numbered phases, each by one thread from its first call to its last, and shadows have phases of their own ([`order::phase`]).
//!
//! Only the draw itself is left out. Targets, barriers and arguments are recorded as ever, so what comes behind it finds the list and the textures as
//! it expects them; clears, copies and dispatches stay. A map that was cleared and not drawn into holds nothing that stands in the light.
//!
//! What stays drawn, because more than the map would miss it: a draw that does not ask what depth is there (it may be the first to write a map that
//! nobody clears), one with a stencil, and one that writes memory besides.
//!
//! The engine may keep a map of a lamp that does not move and draw it once only. Such a map would stay empty after the switch is on again. So a draw is
//! left out only where one was in each of some frames before ([`Places`]); what is drawn once is drawn, and keeps its shadows.
use std::sync::PoisonError;

use super::*;
use crate::engine::order;

/// The phases that draw shadow maps ([`suspect_game::hooks::RenderPhases::names`]): of lamps, of the sun (all and each of its four), of hair.
fn casts(phase: u32) -> bool {
    matches!(phase, 21..=26 | 48)
}

/// A map, or a lamp's part of one: the texture, the part of it that is bound, the viewport.
type Place = (u32, [[u32; 2]; 3], [u32; 6]);

/// Where shadows were drawn lately, or would have been.
#[derive(Default)]
struct Places(Map<Place, Lately>);

#[derive(Clone, Copy)]
struct Lately {
    frame: u64,
    /// In how many frames so far, none of them further than [`Places::APART`] from the one before.
    frames: u32,
}

impl Places {
    /// A map drawn anew at least every so many frames is one the engine draws all the time (far parts of the sun's are not drawn in each).
    const APART: u64 = 8;
    /// The frame's number may change while a map is drawn, so what is drawn once can seem to be in two.
    const OFTEN: u32 = 3;
    /// More places than a frame has; those of maps that are gone make room.
    const MOST: usize = 4096;

    /// A draw goes to `place` in this frame. Whether it can be left out: the next frames draw there again.
    fn again(&mut self, place: Place, frame: u64) -> bool {
        if self.0.len() >= Self::MOST && !self.0.contains_key(&place) {
            self.0.retain(|_, l| frame.saturating_sub(l.frame) <= Self::APART);
            if self.0.len() >= Self::MOST {
                return false;
            }
        }
        let l = self.0.entry(place).or_insert(Lately { frame, frames: 1 });
        if frame > l.frame {
            l.frames = if frame - l.frame <= Self::APART { l.frames.saturating_add(1) } else { 1 };
            l.frame = frame;
        }
        l.frames > Self::OFTEN
    }
}

/// Of all recorders: a map's draws may be spread over several. Used only while the switch is off.
static PLACES: Mutex<Option<Places>> = Mutex::new(None);

impl Recorder {
    /// Whether the draw that is about to be recorded is one of a shadow map's and can be left out. Asked only while the player wants none.
    ///
    /// # Safety
    /// As [`Self::draw`], behind [`Self::arguments`] for it.
    pub(super) unsafe fn casts_nothing(&mut self, plan: &Plan) -> bool {
        // (A query that counts what is drawn has to count it.)
        if !casts(order::phase()) || !self.asking.is_empty() || self.bound.iter().any(|b| !b.tex.depth()) {
            return false;
        }
        let Some(first) = self.bound.first() else { return false };
        let place = (first.tex.id, [first.range.mips, first.range.slices, first.range.planes], ctx!(self, at::VIEWPORT));
        if !self.program.as_ref().is_some_and(|(_, p)| p.asks_depth()) || plan.stages.iter().any(|s| !(s.uavs.is_empty() && s.root_uavs.is_empty())) {
            return false;
        }
        // (What a program takes by its number alone it may write, if the view is one for that.)
        for &(slot, entry) in &plan.slot_entries {
            // SAFETY: the caller's.
            if matches!(unsafe { self.says(Pipe::Graphics, slot, entry) }, Some(Says::Unordered { .. } | Says::Placed { unordered: true, .. })) {
                return false;
            }
        }
        let frame = self.r.space.frames();
        PLACES.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default().again(place, frame)
    }
}

/// Whether a pipeline's draws only add to the depth that is there.
pub(crate) fn asks(depth: &D3D12_DEPTH_STENCIL_DESC1) -> bool {
    depth.DepthEnable.as_bool() && depth.DepthFunc != D3D12_COMPARISON_FUNC_ALWAYS && !depth.StencilEnable.as_bool()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(tex: u32) -> Place {
        (tex, [[0, 1]; 3], [0; 6])
    }

    #[test]
    fn a_map_drawn_all_the_time_is_left_out_and_one_drawn_once_is_not() {
        let mut p = Places::default();
        // Many draws a frame, each frame; the far part of the sun's every fourth.
        let now: Vec<_> = (10..16).map(|f| [p.again(place(1), f), p.again(place(1), f)]).collect();
        assert_eq!(now, [[false; 2], [false; 2], [false; 2], [true; 2], [true; 2], [true; 2]]);
        let far: Vec<_> = (0..5).map(|f| p.again(place(2), 20 + 4 * f)).collect();
        assert_eq!(far, [false, false, false, true, true]);
        // Once, while the frame's number changes; and again much later.
        assert!(!p.again(place(3), 50) && !p.again(place(3), 51) && !p.again(place(3), 90) && !p.again(place(3), 91));
        // The first one's draws stopped for a while (the switch was on).
        assert!(!p.again(place(1), 1000));
    }

    #[test]
    fn places_do_not_pile_up() {
        let mut p = Places::default();
        (0..3 * Places::MOST as u32).for_each(|n| {
            p.again(place(n), u64::from(n));
        });
        assert!(p.0.len() <= Places::MOST);
    }

    #[test]
    fn only_shadows_phases_cast() {
        let all: Vec<_> = (0..256).filter(|&n| casts(n)).collect();
        assert_eq!(all, [21, 22, 23, 24, 25, 26, 48]);
    }

    #[test]
    fn a_draw_that_does_not_ask_the_depth_stays() {
        let of = |on: bool, func, stencil: bool| D3D12_DEPTH_STENCIL_DESC1 { DepthEnable: on.into(), DepthFunc: func, StencilEnable: stencil.into(), ..Default::default() };
        assert!(asks(&of(true, D3D12_COMPARISON_FUNC_GREATER_EQUAL, false)));
        assert!(!asks(&of(true, D3D12_COMPARISON_FUNC_ALWAYS, false)));
        assert!(!asks(&of(false, D3D12_COMPARISON_FUNC_LESS, false)));
        assert!(!asks(&of(true, D3D12_COMPARISON_FUNC_LESS, true)));
    }
}
