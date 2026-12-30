//! The two console profiles, and which of them a start is. The game brings its settings for both consoles and sizes its pools by them (of what is
//! streamed 3,977 MiB on Series S and 6,236 on Series X). What this program adds of its own for each is in [`Limits`].
//!
//! `auto` (also `default`, and no word at all) goes by the card's memory: Series S up to 12 GB, Series X with more. A choice of the player's stays.
use std::sync::OnceLock;

/// The most memory of its own a card has that is a Series S by itself: a card "of 12 GB" (12,288 MiB, some say a little less), and nothing of 16.
const SERIES_S_MOST: u64 = (12 * 1024 + 512) << 20;

/// Whether `auto` is the smaller console on a card with so many bytes of its own. (0: nobody knows, and it is the larger one, as ever.)
pub(crate) fn small_by_card(memory: u64) -> bool {
    (1..=SERIES_S_MOST).contains(&memory)
}

/// What a start, the menu or its file says.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Choice {
    #[default]
    Auto,
    SeriesX,
    SeriesS,
}

impl Choice {
    /// In the order of the menu's row.
    pub(crate) const ALL: [Choice; 3] = [Choice::Auto, Choice::SeriesX, Choice::SeriesS];

    /// `None`: not a word of ours.
    pub(crate) fn said(text: &str) -> Option<Choice> {
        let is = |name: &str| text.trim().eq_ignore_ascii_case(name);
        if is("auto") || is("default") {
            return Some(Choice::Auto);
        }
        Choice::ALL.into_iter().find(|choice| is(choice.name()))
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Choice::Auto => "auto",
            Choice::SeriesX => "series-x",
            Choice::SeriesS => "series-s",
        }
    }

    /// The one after it in the menu's row, or before it, around the end.
    pub(crate) fn beside(self, back: bool) -> Choice {
        let n = Choice::ALL.len();
        Choice::ALL[(self as usize + if back { n - 1 } else { 1 }) % n]
    }

    /// Whether it comes to the smaller console, on a card with so many bytes.
    pub(crate) fn small(self, memory: u64) -> bool {
        match self {
            Choice::Auto => small_by_card(memory),
            other => other == Choice::SeriesS,
        }
    }
}

/// What this program holds back for a profile, beside what the game does by itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Limits {
    /// Bytes of textures read from the files that wait in the PC's memory for their way to the card. Past it whoever brings one lays it out himself.
    pub(crate) waiting: usize,
    /// Of the card's memory, textures nobody shows leave one part in so many free (and 1 GiB at the least, see `render/files.rs`). None: only that.
    pub(crate) idle_leaves: Option<u64>,
}

impl Limits {
    const fn of(small: bool) -> Limits {
        if small { Limits { waiting: 128 << 20, idle_leaves: Some(8) } } else { Limits { waiting: 256 << 20, idle_leaves: None } }
    }
}

/// Those of the console this start is.
pub(crate) fn limits() -> Limits {
    static NOW: OnceLock<Limits> = OnceLock::new();
    *NOW.get_or_init(|| Limits::of(std::env::var("SUSPECT_NATIVE_CONSOLE").is_ok_and(|said| Choice::said(&said) == Some(Choice::SeriesS))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_is_the_smaller_console_up_to_12_gb() {
        // (As Windows says it: cards of 4, 6, 8, 10 and 12 GB, and two that say a little less.)
        for mib in [4096, 6144, 8192, 7957, 10_240, 12_288, 12_011] {
            assert!(small_by_card(mib << 20), "{mib}");
        }
        for mib in [16_384, 16_368, 15_964, 20_464, 24_564, 0] {
            assert!(!small_by_card(mib << 20), "{mib}");
        }
    }

    #[test]
    fn a_choice_goes_before_the_card() {
        const SMALL: u64 = 8 << 30;
        const LARGE: u64 = 16 << 30;
        assert_eq!([Choice::Auto, Choice::SeriesX, Choice::SeriesS].map(|c| [c.small(SMALL), c.small(LARGE)]), [[true, false], [false, false], [true, true]]);
    }

    #[test]
    fn every_name_is_read_back_and_default_is_auto() {
        for choice in Choice::ALL {
            assert_eq!(Choice::said(choice.name()), Some(choice));
        }
        assert_eq!([" Default ", "SERIES-S", "series-y", ""].map(Choice::said), [Some(Choice::Auto), Some(Choice::SeriesS), None, None]);
        assert_eq!(Choice::default(), Choice::Auto);
    }

    #[test]
    fn the_row_goes_around_both_ways() {
        let around = |back| std::iter::successors(Some(Choice::Auto), |c| Some(c.beside(back))).take(4).collect::<Vec<_>>();
        assert_eq!(around(false), [Choice::Auto, Choice::SeriesX, Choice::SeriesS, Choice::Auto]);
        assert_eq!(around(true), [Choice::Auto, Choice::SeriesS, Choice::SeriesX, Choice::Auto]);
        // (A choice is known by its place there.)
        assert!(Choice::ALL.iter().enumerate().all(|(i, &c)| c as usize == i));
    }

    #[test]
    fn the_smaller_console_holds_back_more() {
        let [large, small] = [false, true].map(Limits::of);
        assert!(small.waiting < large.waiting && small.idle_leaves.is_some() && large.idle_leaves.is_none());
    }
}
