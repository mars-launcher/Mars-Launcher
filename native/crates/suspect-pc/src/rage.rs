//! Rage Mode ("Rage Mode" in docs/PC_SYSTEM.md): what may cost a hitch, be in another program's way or not work with every driver, for more speed or less
//! of the PC's memory. Nothing of it changes what is drawn. (What is safe is done without it.)
//!
//! The launcher says which of its parts are on, for one start ([`VARIABLE`], from its settings). After a start that did not get through, or lost the card,
//! the first of them is left out, after the next the second (`guard.rs`): what is most of an experiment stands first. Without the variable, and on a card
//! too small for it, whoever asks here is told to go on as usual.
use std::sync::OnceLock;

use windows_sys::Win32::System::Threading::{ABOVE_NORMAL_PRIORITY_CLASS, GetCurrentProcess, SetPriorityClass};

use crate::cores;
use crate::guard::Guard;
use crate::system::trim::{self, Mode};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(crate) struct Rage {
    /// What is streamed to the card leaves the PC's memory once it is there.
    pub(crate) copies: bool,
    /// Windows is asked for a part of the card that no other program gets.
    pub(crate) reserve: bool,
    /// Textures nobody shows leave the card sooner, and more goes back to Windows when the PC's memory is short.
    pub(crate) room: bool,
    /// The game goes before other programs.
    pub(crate) priority: bool,
    /// So many finished pictures may wait for the screen.
    pub(crate) queue: Option<u32>,
    /// The processor's cores it stays on, in the row's word.
    pub(crate) cores: Option<String>,
}

impl Rage {
    /// Of the variable, without the first `less` of its parts, and the words of those.
    pub(crate) fn of(text: &str, less: usize) -> (Rage, Vec<String>) {
        let mut parts: Vec<&str> = text.split(',').map(str::trim).filter(|word| does(word).is_some()).collect();
        let left_out = parts.drain(..less.min(parts.len())).map(str::to_owned).collect();
        let is = |word: &str| parts.contains(&word);
        let says = |word: &str| parts.iter().find_map(|part| part.strip_prefix(word)?.strip_prefix('='));
        let rage = Rage {
            copies: is("copies"),
            reserve: is("reserve"),
            room: is("room"),
            priority: is("priority"),
            queue: says("queue").and_then(|most| most.parse().ok()),
            cores: says("cores").map(str::to_owned),
        };
        (rage, left_out)
    }

    pub(crate) fn is_on(&self) -> bool {
        *self != Rage::default()
    }
}

/// What a part does, for the list of what is different now. `None`: no part's word.
pub(crate) fn does(word: &str) -> Option<String> {
    Some(match word {
        "copies" => "What the card has a copy of leaves the PC's memory after 10 seconds".into(),
        "reserve" => "Windows keeps a part of the card's memory for the game alone".into(),
        "room" => "Textures nobody shows leave the card at 85 % instead of 90 %, and more goes back to Windows when memory is short".into(),
        "priority" => "The game goes before other programs (Windows' \"above normal\")".into(),
        "queue=1" => "At most 1 finished picture waits for the screen".into(),
        "queue=2" | "queue=3" => format!("At most {} finished pictures wait for the screen", &word[6..]),
        "cores=cache" => "The game stays on the cores with the larger cache".into(),
        "cores=no-smt" => "The game uses one thread of each core".into(),
        "cores=cache-no-smt" => "The game stays on the cores with the larger cache, one thread of each".into(),
        _ => return None,
    })
}

// ---- This start ---------------------------------------------------------------------------------------------------------------------------

/// The launcher's word for it.
const VARIABLE: &str = "SUSPECT_NATIVE_RAGE";
/// Bytes a card has to have: one sold with 10 GB says it has a little less. (Below that the engine itself has to aim for less: `system/mod.rs`,
/// `small_card`.)
const LEAST: u64 = 19 << 29;

struct Now {
    rage: Rage,
    /// What a part did in the end, where that is not what its row says: which cores, or why not.
    said: Vec<(&'static str, String)>,
    left_out: Vec<String>,
    words: Vec<String>,
}

static NOW: OnceLock<Now> = OnceLock::new();

fn large(card: u64) -> bool {
    card >= LEAST
}

/// At the start, before anything asks. `card`: how many bytes the card has that will be taken (0: nobody knows), and its name with the driver's version.
/// `lower`: the last start did not get through, so one part more is left out from now on. What to tell the player, if that is so.
pub(crate) fn begins(card: impl FnOnce() -> (u64, String), guard: &Guard, lower: bool) -> Option<String> {
    let text = std::env::var(VARIABLE).ok()?;
    let (card, driver) = card();
    let before = guard.less(Some(&driver));
    let (all, _) = Rage::of(&text, before);
    if !all.is_on() && before == 0 {
        return None;
    }
    if !large(card) {
        tracing::warn!("Rage Mode stays off: it wants a card with 10 GB, and this one has {} MB. Everything is as without it", card >> 20);
        return None;
    }
    let less = before + usize::from(lower && all.is_on());
    if less != before
        && let Err(e) = guard.leaves_out(less, &driver)
    {
        tracing::warn!("Rage Mode: that it leaves out one part more is not kept: {e}");
    }
    let (rage, left_out) = Rage::of(&text, less);
    let mut said = Vec::new();
    if rage.priority {
        // SAFETY: a plain setting of this process, which ends with it.
        let done = unsafe { SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS) } != 0;
        if !done {
            said.push(("priority", "Windows did not let the game go before other programs".to_owned()));
        }
    }
    if let Some(want) = rage.cores.as_deref().and_then(cores::Cores::of) {
        said.push(("cores", cores::stays_on(want)));
    }
    let words = text.split(',').map(|word| word.trim().to_owned()).filter(|word| does(word).is_some()).collect();
    let now = Now { rage, said, left_out, words };
    tracing::info!("Rage Mode, on a card with {} MB:", card >> 20);
    now.list().iter().for_each(|(on, line)| tracing::info!("Rage Mode: [{}] {line}", if *on { "x" } else { " " }));
    let told = (less != before).then(|| now.left_out.last().and_then(|word| does(word))).flatten();
    let _ = NOW.set(now);
    told.map(|what| format!("Rage Mode leaves out one part, because the last start did not get through: \"{what}\""))
}

impl Now {
    fn list(&self) -> Vec<(bool, String)> {
        let one = |word: &String| {
            let said = self.said.iter().find(|(part, _)| word.split('=').next() == Some(*part)).map(|(_, said)| said.clone());
            Some((!self.left_out.contains(word), said.or_else(|| does(word))?))
        };
        self.words.iter().filter_map(one).collect()
    }
}

/// What is different now, for the player: each part that is on in the launcher, and whether it is done (`false`: left out since a start with it failed).
pub(crate) fn list() -> Vec<(bool, String)> {
    NOW.get().map(Now::list).unwrap_or_default()
}

fn now(which: impl Fn(&Rage) -> bool) -> bool {
    NOW.get().is_some_and(|now| which(&now.rage))
}

pub(crate) fn copies_go() -> bool {
    now(|rage| rage.copies)
}

pub(crate) fn reserves() -> bool {
    now(|rage| rage.reserve)
}

/// So much of the card's memory is free, of `room`, when textures nobody shows begin to go. (Nought: as without it.)
pub(crate) fn leaves(room: u64) -> u64 {
    if now(|rage| rage.room) { room / 100 * 15 } else { 0 }
}

pub(crate) fn queue() -> Option<u32> {
    NOW.get()?.rage.queue
}

/// What goes back to Windows when memory is short, where the player's row says `mode`: other files too, not the driver's alone. (Who wants nothing or
/// everything to go gets that.)
pub(crate) fn trims(mode: Mode) -> Mode {
    if now(|rage| rage.room) && mode == Mode::Driver { Mode::Files } else { mode }
}

/// For the log.
pub(crate) fn line() -> Option<String> {
    copies_go().then(|| format!("Rage Mode: {} MB of what the card has a copy of left the PC's memory since the start", trim::copies_gone() >> 20))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &str = "cores=cache,queue=2,copies,reserve,room,priority";

    #[test]
    fn it_does_what_it_is_told_and_nothing_else() {
        for nothing in ["", "0", "off", "what,1"] {
            let (rage, without) = Rage::of(nothing, 0);
            assert!(!rage.is_on() && without.is_empty(), "{nothing}");
        }
        let (rage, without) = Rage::of(ALL, 0);
        assert_eq!(rage, Rage { copies: true, reserve: true, room: true, priority: true, queue: Some(2), cores: Some("cache".into()) });
        assert!(rage.is_on() && without.is_empty());
        assert_eq!(Rage::of(" copies , room", 0).0, Rage { copies: true, room: true, ..Rage::default() });
        // No row has such a choice: it is as if that part was off.
        assert_eq!(Rage::of("queue=9,priority", 0).0, Rage { priority: true, ..Rage::default() });
    }

    #[test]
    fn what_failed_is_left_out_from_the_front() {
        let left: Vec<_> = (0..8).map(|less| Rage::of(ALL, less)).collect();
        assert_eq!(left[1].0, Rage { cores: None, ..left[0].0.clone() });
        assert_eq!(left[2].0, Rage { queue: None, ..left[1].0.clone() });
        assert_eq!(left[5].0, Rage { priority: true, ..Rage::default() });
        assert_eq!(left[2].1, ["cores=cache", "queue=2"]);
        assert!([6, 7].iter().all(|&less| !left[less].0.is_on() && left[less].1.len() == 6));
    }

    #[test]
    fn every_part_says_what_it_does_and_nothing_else_has_words() {
        let all: Vec<_> = ALL.split(',').map(|word| does(word).unwrap()).collect();
        assert_eq!(all[1], "At most 2 finished pictures wait for the screen");
        assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), 6);
        assert_eq!(does("queue=1").unwrap(), "At most 1 finished picture waits for the screen");
        assert_eq!(["", "what", "queue=9", "cores=all"].map(does), [None, None, None, None]);
    }

    #[test]
    fn a_card_sold_with_ten_gigabytes_is_large_enough() {
        // (An RTX 3080 of 10 GB says 10053 MB.)
        assert_eq!([10_053 << 20, 16_368 << 20, 8 << 30, 0].map(large), [true, true, false, false]);
    }

    /// (No test turns it on: the others run in the same process.)
    #[test]
    fn without_it_everybody_goes_on_as_usual() {
        assert!(!copies_go() && !reserves() && queue().is_none() && leaves(1 << 34) == 0 && line().is_none() && list().is_empty());
        assert_eq!([Mode::Off, Mode::Driver, Mode::Files, Mode::Whole].map(trims), [Mode::Off, Mode::Driver, Mode::Files, Mode::Whole]);
    }

    #[test]
    fn the_list_has_what_is_done_and_what_was_left_out() {
        let words = |text: &str| text.split(',').map(str::to_owned).collect::<Vec<_>>();
        let (rage, left_out) = Rage::of("cores=cache,queue=2,priority", 1);
        let now = Now { rage, said: vec![("priority", "Windows did not".to_owned())], left_out, words: words("cores=cache,queue=2,priority") };
        let all = now.list();
        assert_eq!(all.iter().map(|(on, _)| *on).collect::<Vec<_>>(), [false, true, true]);
        assert_eq!([&*all[0].1, &*all[2].1], ["The game stays on the cores with the larger cache", "Windows did not"]);
    }
}
