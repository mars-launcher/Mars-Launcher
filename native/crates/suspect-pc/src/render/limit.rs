//! How much of the card's memory the game may take, and what goes beside it when that is not enough (`docs/PC_RENDER.md`, "A limit for the card's
//! memory").
//!
//! Windows says what it gives us of the card. The player may want the game to stay under less ([`set_most`]). And with [`set_beside`] the textures of the
//! files go into ordinary memory where the card would come nearer than a tenth to that: the card reads them there over the bus, which is slow, but
//! what it draws into and its structures for rays keep their places. (Without it Windows chooses what goes, and brings it back late.)
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::{D3D12_CPU_PAGE_PROPERTY_NOT_AVAILABLE, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_CUSTOM, D3D12_MEMORY_POOL_L0};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

/// Bytes the player lets the game have (0: what Windows gives).
static MOST: AtomicU64 = AtomicU64::new(0);
static BESIDE: AtomicBool = AtomicBool::new(false);
/// So much stays free under the limit at the least.
const FREE: u64 = 512 << 20;
/// So much of the PC's memory, and of what Windows can promise of it, is left to others.
const OTHERS: u64 = 2 << 30;

/// The game is to stay under so many MiB of the card's memory; none: under what Windows gives it. Counts at once.
pub(crate) fn set_most(mib: Option<u64>) {
    let bytes = mib.unwrap_or(0) << 20;
    if MOST.swap(bytes, Relaxed) != bytes {
        tracing::info!("PC renderer: the card's memory: {}", mib.map_or("as much as Windows gives".into(), |mib| format!("{mib} MiB at the most")));
    }
}

/// Textures of the files go into ordinary memory when the card's comes near its limit. Counts at once.
pub(crate) fn set_beside(on: bool) {
    if BESIDE.swap(on, Relaxed) != on {
        tracing::info!("PC renderer: textures go beside the card when its memory comes near the limit: {}", if on { "yes" } else { "no" });
    }
}

pub(crate) fn beside() -> bool {
    BESIDE.load(Relaxed)
}

/// Of so many bytes that there are, those the game may have.
pub(crate) fn of(bytes: u64) -> u64 {
    match MOST.load(Relaxed) {
        0 => bytes,
        most => bytes.min(most),
    }
}

/// What is left until textures go beside the card (below nought: what is over), with `used` bytes of a limit of `room`.
pub(super) fn left([used, room]: [u64; 2]) -> i64 {
    let line = room.saturating_sub((room / 10).max(FREE));
    line as i64 - used as i64
}

// Three lines more: from the first on, textures nobody shows go, down to the second; and no new texture goes past the last.

/// What is to be free of the `room` when that begins, given that a profile or a small card already leaves `reserve` free.
pub(super) fn leaves(room: u64, reserve: u64) -> [u64; 2] {
    let first = reserve.max(room / 10);
    [first, first + room / 20]
}

/// Bytes of textures nobody shows that may stay. `others`: what lies there besides them.
pub(super) fn idle(room: u64, reserve: u64, others: u64, kept: u64) -> u64 {
    let [begins, stops] = leaves(room, reserve).map(|free| room.saturating_sub(free).saturating_sub(others));
    if kept <= begins { kept } else { stops }
}

/// What is left until the last line (below nought: what is over). A texture that would go past it is put beside the card.
pub(super) fn ceiling([used, room]: [u64; 2]) -> i64 {
    (room / 100 * 97) as i64 - used as i64
}

/// Memory of the PC's own that only the card uses.
pub(super) fn ordinary() -> D3D12_HEAP_PROPERTIES {
    D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_CUSTOM,
        CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_NOT_AVAILABLE,
        MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
        ..Default::default()
    }
}

/// Whether the PC has so many bytes of its memory for the card, with enough left for everybody else.
pub(super) fn ordinary_has(bytes: u64) -> bool {
    // SAFETY: a plain question with a structure that says how large it is.
    let said = unsafe {
        let mut all: MEMORYSTATUSEX = std::mem::zeroed();
        all.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut all) != 0).then_some(all)
    };
    said.is_some_and(|all| all.ullAvailPhys.min(all.ullAvailPageFile) >= bytes + OTHERS)
}

#[cfg(test)]
mod tests {
    use super::*;
    const MIB: u64 = 1 << 20;
    const GIB: u64 = 1 << 30;

    #[test]
    fn a_tenth_stays_free_and_half_a_gigabyte_at_the_least() {
        assert_eq!(left([4 * GIB, 10 * GIB]), 5 * GIB as i64);
        assert_eq!(left([4 * GIB, 4 * GIB]), -(FREE as i64));
        assert_eq!(left([GIB, 0]), -(GIB as i64));
    }

    #[test]
    fn it_begins_at_nine_tenths_and_stops_a_twentieth_lower() {
        assert_eq!(leaves(20_000, 0), [2_000, 3_000]);
        // A reserve that is larger moves both.
        assert_eq!(leaves(20_000, 4_000), [4_000, 5_000]);
    }

    #[test]
    fn a_made_up_budget_gives_back_at_ninety_and_stops_at_eighty_five() {
        let room = 20 * GIB;
        let others = 10 * GIB;
        let used = |hundredths: u64| room / 100 * hundredths - others;
        // Under the line nothing goes, also between the two.
        for part in [55, 85, 88, 90] {
            assert_eq!(idle(room, 0, others, used(part)), used(part), "{part}");
        }
        // Over it, down to the second.
        for part in [91, 95, 99] {
            let stay = idle(room, 0, others, used(part));
            assert!(stay.abs_diff(used(85)) < MIB, "{part}: {stay}");
        }
    }

    /// Without two lines, each new texture threw one other out as soon as the card was full.
    #[test]
    fn after_it_gave_back_there_is_peace_for_a_while() {
        let (room, others) = (20 * GIB, 10 * GIB);
        let mut kept = 9 * GIB;
        let mut went = 0;
        for _ in 0..100 {
            kept += 10 * MIB;
            let stay = idle(room, 0, others, kept);
            went += u32::from(stay < kept);
            kept = stay;
        }
        assert_eq!(went, 1);
    }

    #[test]
    fn when_others_need_all_of_it_nothing_idle_stays() {
        assert_eq!(idle(8 * GIB, GIB, 8 * GIB, GIB), 0);
        assert_eq!(idle(0, GIB, GIB, GIB), 0);
    }

    #[test]
    fn no_new_texture_goes_past_ninety_seven_hundredths() {
        let room = 100 * GIB;
        assert_eq!(ceiling([96 * GIB, room]), GIB as i64);
        assert_eq!(ceiling([99 * GIB, room]), -2 * GIB as i64);
    }
}
