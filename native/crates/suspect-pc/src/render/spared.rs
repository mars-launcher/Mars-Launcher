//! Draws at which players' Radeons stopped, and what may be done about each: `SUSPECT_NATIVE_RADEON_SPARE`, a list of words for AMD's cards alone and
//! nothing unless it is set (none of us has such a card). Only `wait` leaves the picture whole: the other three take something out of it, and are there to
//! find out where a card stops, not to play with.
//!
//! * `wait` (`wait=<n>`): the draws of the power lines wait for each other behind every eighth (`n`th) of them, and those of the plants a car throws up
//!   behind each. The picture stays as it is.
//! * `thin`: the power lines are drawn as all else is. They are the engine's one pipeline that touches every pixel its triangles reach (conservative
//!   rasterization); far away they get thinner without, or have gaps.
//! * `seats`: the stadium's seats are left out, and poles, bins and other small things their program draws.
//! * `explosions`: the mesh program of explosions that Suspect's other engine leaves out on these cards is left out.
//!
//! From Hustler-AMD's `created.rs` by notpyrodonkey, after Sauce's and RYUKI's `meshdrain.rs`, larp-amd's BoogieWoogie23, Triv89, Lgrme and
//! xSimple-Jack, and Victory Bogdy (GPL-3.0-or-later). By them the RX 7000 stop without the wait and the RX 6000 without the thin lines; a wait behind
//! each draw cost 7 % of the frames on an RX 7900 XT, behind every eighth less than 1 %.
use std::cell::Cell;
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;

use super::card;
use super::desc::Pipeline;

/// The mesh programs of the power lines, in the picture and in the shadows of lamps.
const LINES: [u64; 2] = [0x38ad_582f_523f_d7cf, 0x32c5_e0e6_2380_b489];
/// The mesh program of the plants a car throws up in the crop fields.
const PLANTS: u64 = 0xb092_3317_5cb8_6373;
const EXPLOSIONS: u64 = 0x06a8_af4c_9121_76a2;
/// A pixel program.
const SEATS: u64 = 0xb564_0b10_7548_3a54;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Spared {
    /// Behind how many draws of the power lines one waits; 0: none does.
    every: u32,
    thin: bool,
    seats: bool,
    explosions: bool,
}

impl Spared {
    fn of(asked: &str) -> Spared {
        let mut out = Spared::default();
        for word in asked.split(',').map(str::trim) {
            match word {
                "wait" => out.every = 8,
                "thin" => out.thin = true,
                "seats" => out.seats = true,
                "explosions" => out.explosions = true,
                _ => out.every = word.strip_prefix("wait=").and_then(|n| n.parse().ok()).unwrap_or(out.every),
            }
        }
        out
    }

    /// Whether the draw with this mesh program waits, of which `drawn` went before.
    fn waits(self, mesh: u64, drawn: u32) -> bool {
        self.every != 0 && (mesh == PLANTS || LINES.contains(&mesh) && drawn.is_multiple_of(self.every))
    }

    fn leaves_out(self, mesh: Option<u64>, pixel: Option<u64>) -> bool {
        self.seats && pixel == Some(SEATS) || self.explosions && mesh == Some(EXPLOSIONS)
    }
}

fn spared() -> Spared {
    static ASKED: OnceLock<Spared> = OnceLock::new();
    if card::radeon().is_none() {
        return Spared::default();
    }
    *ASKED.get_or_init(|| {
        let out = Spared::of(&std::env::var("SUSPECT_NATIVE_RADEON_SPARE").unwrap_or_default());
        if out != Spared::default() {
            tracing::info!("PC renderer: SUSPECT_NATIVE_RADEON_SPARE: {out:?}");
        }
        out
    })
}

/// A pipeline as it is to be made.
pub(super) fn seen_to(pipeline: &mut Pipeline) {
    if let (Some(mesh), Some(g)) = (pipeline.mesh, &mut pipeline.graphics)
        && LINES.contains(&mesh)
        && spared().thin
    {
        g.rasterizer.ConservativeRaster = D3D12_CONSERVATIVE_RASTERIZATION_MODE_OFF;
    }
}

/// Whether a pipeline with these programs is not made.
pub(super) fn left_out(mesh: Option<u64>, pixel: Option<u64>) -> bool {
    spared().leaves_out(mesh, pixel)
}

thread_local! {
    /// Draws of the power lines this thread has recorded.
    static DRAWN: Cell<u32> = const { Cell::new(0) };
}

/// Whether [`before_the_draw`] would put a barrier into the list.
pub(super) fn waits(mesh: Option<u64>) -> bool {
    mesh.is_some_and(|m| spared().waits(m, DRAWN.get()))
}

/// Right before a draw with the mesh program `mesh`: what comes behind waits for the shaders of the draws before it, if it is one that has to. No
/// texture changes its layout. (Unordered access on both sides: a write behind a write, which waits whatever a driver makes of reads, and no target's
/// access, whose caches would be written back each time.)
///
/// # Safety
/// An open list.
pub(super) unsafe fn before_the_draw(list: &ID3D12GraphicsCommandList7, mesh: Option<u64>) {
    let Some(mesh) = mesh.filter(|m| *m == PLANTS || LINES.contains(m)) else { return };
    if !spared().waits(mesh, DRAWN.get()) {
        DRAWN.set(DRAWN.get().wrapping_add(1));
        return;
    }
    DRAWN.set(1);
    let shaders = D3D12_BARRIER_SYNC_VERTEX_SHADING | D3D12_BARRIER_SYNC_PIXEL_SHADING;
    let all = D3D12_GLOBAL_BARRIER {
        SyncBefore: shaders,
        SyncAfter: shaders,
        AccessBefore: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
        AccessAfter: D3D12_BARRIER_ACCESS_UNORDERED_ACCESS,
    };
    let group = [D3D12_BARRIER_GROUP { Type: D3D12_BARRIER_TYPE_GLOBAL, NumBarriers: 1, Anonymous: D3D12_BARRIER_GROUP_0 { pGlobalBarriers: &all } }];
    // SAFETY: the caller's, and a barrier that is there for the call.
    unsafe { list.Barrier(&group) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_asked_for_is_spared() {
        let nothing = Spared::default();
        assert_eq!(["", "1", "waits", "wait=x"].map(Spared::of), [nothing; 4]);
        assert_eq!(Spared::of("wait"), Spared { every: 8, ..nothing });
        assert_eq!(Spared::of("wait=1, thin,seats,explosions"), Spared { every: 1, thin: true, seats: true, explosions: true });
        assert!(!nothing.waits(PLANTS, 0) && !nothing.leaves_out(Some(EXPLOSIONS), Some(SEATS)));
        let of = Spared::of("wait=3,seats");
        assert_eq!([0, 1, 2, 3].map(|drawn| of.waits(LINES[1], drawn)), [true, false, false, true]);
        assert!(of.waits(PLANTS, 1) && !of.waits(SEATS, 0));
        assert!(of.leaves_out(None, Some(SEATS)) && !of.leaves_out(Some(EXPLOSIONS), None));
    }
}
