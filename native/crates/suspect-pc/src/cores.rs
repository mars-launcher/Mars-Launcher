//! Which of the processor's cores the game stays on, where Rage Mode is asked to choose (`rage_cores`): on a processor of two halves of which one has the
//! larger cache, those of that half; and of each core one thread only, if that is wanted.
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use windows_sys::Win32::System::SystemInformation::{GetLogicalProcessorInformation, RelationCache, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION};
use windows_sys::Win32::System::Threading::{GetActiveProcessorGroupCount, GetCurrentProcess, GetProcessAffinityMask, SetProcessAffinityMask};

/// Threads the game has since it chose (nought: all).
static LEFT: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cores {
    pub(crate) cache: bool,
    pub(crate) one_thread: bool,
}

impl Cores {
    pub(crate) fn of(text: &str) -> Option<Cores> {
        let (cache, one_thread) = match text {
            "cache" => (true, false),
            "no-smt" => (false, true),
            "cache-no-smt" => (true, true),
            _ => return None,
        };
        Some(Cores { cache, one_thread })
    }
}

/// The game has more than so many threads that are busy at once.
const FEWEST: u32 = 6;

/// The threads the game may run on, a bit for each. `may`: those it may now; `caches`: the threads that share a cache of the last level, and its bytes;
/// `cores`: the threads of each core. `None`: all of them, for there is nothing to choose, or too few would be left.
pub(crate) fn chosen(want: Cores, may: u64, caches: &[(u64, u32)], cores: &[u64]) -> Option<u64> {
    let mut takes = may;
    if want.cache
        && let (Some(most), Some(least)) = (caches.iter().map(|c| c.1).max(), caches.iter().map(|c| c.1).min())
        && most > least
    {
        takes &= caches.iter().filter(|c| c.1 == most).fold(0, |all, c| all | c.0);
    }
    if want.one_thread {
        // (The first of each core that is left.)
        takes = cores.iter().map(|threads| threads & takes).fold(0, |all, threads| all | threads & threads.wrapping_neg());
    }
    (takes != may && takes.count_ones() >= FEWEST).then_some(takes)
}

/// The game stays on the threads `want` chooses, until it ends. What came of it, for the player and the log.
pub(crate) fn stays_on(want: Cores) -> String {
    let all = "The game uses all of the processor's cores";
    let Some((may, caches, cores)) = asked() else { return format!("{all}: Windows does not say enough about them") };
    let Some(takes) = chosen(want, may, &caches, &cores) else { return format!("{all}: there is nothing to choose on this processor") };
    // SAFETY: a plain setting of this process, which ends with it.
    if unsafe { SetProcessAffinityMask(GetCurrentProcess(), takes as usize) } == 0 {
        return format!("{all}: Windows did not let it choose");
    }
    LEFT.store(takes.count_ones() as usize, Relaxed);
    format!("The game stays on {} of the processor's {} threads (mask {takes:#x})", takes.count_ones(), may.count_ones())
}

/// How many threads of the processor's the game has, of so many.
pub(crate) fn left(of: usize) -> usize {
    match LEFT.load(Relaxed) {
        0 => of,
        left => left.min(of),
    }
}

/// The threads the game may run on now, those that share each cache of the last level with its bytes, and those of each core. `None`: more than 64
/// threads, for which Windows has other questions.
fn asked() -> Option<(u64, Vec<(u64, u32)>, Vec<u64>)> {
    let (mut own, mut all) = (0, 0);
    // SAFETY: plain questions into our own places.
    if unsafe { GetActiveProcessorGroupCount() != 1 || GetProcessAffinityMask(GetCurrentProcess(), &mut own, &mut all) == 0 } {
        return None;
    }
    let mut bytes = 0;
    // SAFETY: the first question is for how long the answer is.
    unsafe { GetLogicalProcessorInformation(std::ptr::null_mut(), &mut bytes) };
    let one = size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
    // SAFETY: plain data, which may be all noughts.
    let mut said: Vec<SYSTEM_LOGICAL_PROCESSOR_INFORMATION> = vec![unsafe { std::mem::zeroed() }; bytes as usize / one];
    // SAFETY: room for as many bytes as it asked for.
    if said.is_empty() || unsafe { GetLogicalProcessorInformation(said.as_mut_ptr(), &mut bytes) } == 0 {
        return None;
    }
    let (mut caches, mut cores) = (Vec::new(), Vec::new());
    for its in &said {
        match its.Relationship {
            RelationProcessorCore => cores.push(its.ProcessorMask as u64),
            // SAFETY: Windows fills in this one for a cache.
            RelationCache => caches.push(unsafe { (its.ProcessorMask as u64, its.Anonymous.Cache) }),
            _ => {}
        }
    }
    let last = caches.iter().map(|(_, cache)| cache.Level).max()?;
    let caches = caches.into_iter().filter(|(_, cache)| cache.Level == last).map(|(threads, cache)| (threads, cache.Size)).collect();
    Some((own as u64, caches, cores))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CACHE: Cores = Cores { cache: true, one_thread: false };
    const ONE: Cores = Cores { cache: false, one_thread: true };
    const BOTH: Cores = Cores { cache: true, one_thread: true };
    const MIB: u32 = 1 << 20;

    /// So many cores of two threads each.
    fn pairs(n: u32) -> Vec<u64> {
        (0..n).map(|core| 0b11 << (2 * core)).collect()
    }

    #[test]
    fn the_words_are_those_of_the_row() {
        assert_eq!(["cache", "no-smt", "cache-no-smt"].map(Cores::of), [Some(CACHE), Some(ONE), Some(BOTH)]);
        assert_eq!(["", "0", "off", "all"].map(Cores::of), [None; 4]);
    }

    /// A 7950X3D: 96 MB in the first half, 32 in the second.
    #[test]
    fn the_half_with_the_larger_cache_is_taken() {
        let caches = [(0xffff, 96 * MIB), (0xffff_0000, 32 * MIB)];
        assert_eq!(chosen(CACHE, 0xffff_ffff, &caches, &pairs(16)), Some(0xffff));
        assert_eq!(chosen(BOTH, 0xffff_ffff, &caches, &pairs(16)), Some(0x5555));
        assert_eq!(chosen(ONE, 0xffff_ffff, &caches, &pairs(16)), Some(0x5555_5555));
    }

    /// A 5800X has one half, and the two of a 5950X are the same: neither is better.
    #[test]
    fn where_no_half_is_better_there_is_nothing_to_choose() {
        assert_eq!(chosen(CACHE, 0xffff, &[(0xffff, 32 * MIB)], &pairs(8)), None);
        assert_eq!(chosen(CACHE, 0xffff_ffff, &[(0xffff, 32 * MIB), (0xffff_0000, 32 * MIB)], &pairs(16)), None);
        assert_eq!(chosen(BOTH, 0xffff, &[(0xffff, 32 * MIB)], &pairs(8)), Some(0x5555));
        assert_eq!(chosen(CACHE, 0xffff, &[], &[]), None);
    }

    /// Fewer than six threads, or fewer than somebody left the game already.
    #[test]
    fn never_too_few_and_never_one_it_may_not_have() {
        assert_eq!(chosen(ONE, 0xff, &[(0xff, 8 * MIB)], &pairs(4)), None);
        assert_eq!(chosen(ONE, 0xfffc, &[(0xffff, 32 * MIB)], &pairs(8)), Some(0x5554));
        assert_eq!(chosen(CACHE, 0xffff_0000, &[(0xffff, 96 * MIB), (0xffff_0000, 32 * MIB)], &pairs(16)), None, "the better half is not ours");
        // Without two threads a core there is nothing to leave out.
        assert_eq!(chosen(ONE, 0xff, &[(0xff, 12 * MIB)], &[1, 2, 4, 8, 16, 32, 64, 128]), None);
    }

    /// What Windows says of this PC's processor makes sense, whatever it is.
    #[test]
    fn this_processor_is_understood() {
        let Some((may, caches, cores)) = asked() else { return };
        let all = |of: &mut dyn Iterator<Item = u64>| of.fold(0, |all, threads| all | threads);
        assert!(may != 0 && !caches.is_empty() && caches.iter().all(|(_, bytes)| *bytes >= MIB), "{caches:?}");
        assert_eq!(all(&mut cores.iter().copied()) & may, may);
        assert_eq!(all(&mut caches.iter().map(|c| c.0)) & may, may);
        assert_eq!(cores.iter().map(|threads| threads.count_ones()).sum::<u32>(), all(&mut cores.iter().copied()).count_ones(), "no thread is in two cores");
        assert_eq!([left(16), left(4)], [16, 4], "nobody chose in this process");
    }
}
