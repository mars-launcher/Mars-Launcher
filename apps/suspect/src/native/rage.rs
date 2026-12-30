//! Rage Mode, as the launcher's settings have it (`mars.ini`): what it does is the game's program's (`native/`'s `rage.rs`); here is how it is told.
//!
//! It is told by one variable, given to the programs of this one start and to nobody else. Nothing is written anywhere for it: once it is off, a start is as
//! it was before. After a start with it that did not get through, or lost the card, the game leaves out one part more (`native/`'s `guard.rs`), in the
//! order told, until the player changes one of its rows.

const MODE: &str = "rage_mode";
/// Its parts: the key in `mars.ini`, what the variable calls it, and whether it is on by itself. What goes first after a failure stands first.
const PARTS: [(&str, &str, bool); 6] = [
    ("rage_cores", "cores", false),
    ("rage_queue", "queue", false),
    ("rage_copies", "copies", true),
    ("rage_reserve", "reserve", true),
    ("rage_room", "room", true),
    ("rage_priority", "priority", true),
];

pub(super) const VARIABLE: &str = "SUSPECT_NATIVE_RAGE";

/// The rows of its parts, in the order they are left out.
pub(crate) fn rows() -> impl Iterator<Item = &'static str> {
    PARTS.into_iter().map(|(key, ..)| key)
}

/// The parts the player has on, as the variable has them; none: it is off. `kept`: what `mars.ini` has for a key.
fn parts(kept: &impl Fn(&str) -> Option<String>) -> Vec<String> {
    let said = |key: &str| kept(key).map(|its| its.trim().to_ascii_lowercase()).filter(|its| !its.is_empty());
    if said(MODE).as_deref() != Some("1") {
        return Vec::new();
    }
    let one = |(key, word, by_itself): (&str, &str, bool)| match said(key) {
        // (`keep` and `no`: how the first two rows said it.)
        Some(its) if ["0", "off", "no", "keep"].contains(&its.as_str()) => None,
        Some(its) if !by_itself => Some(format!("{word}={its}")),
        None if !by_itself => None,
        _ => Some(word.to_owned()),
    };
    PARTS.into_iter().filter_map(one).collect()
}

/// What the variable says, if it is on.
pub(super) fn told(kept: impl Fn(&str) -> Option<String>) -> Option<String> {
    let on = parts(&kept);
    (!on.is_empty()).then(|| on.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ini(ini: &'static [(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        |key| ini.iter().find(|(name, _)| *name == key).map(|(_, value)| (*value).to_owned())
    }

    fn of(all: &'static [(&str, &str)]) -> Option<String> {
        told(ini(all))
    }

    #[test]
    fn nothing_is_told_unless_it_is_on() {
        assert_eq!(of(&[]), None);
        // (What was chosen of its parts stays in the file, and means nothing alone.)
        assert_eq!(of(&[("rage_copies", "1"), ("rage_cores", "cache")]), None);
        assert_eq!([of(&[("rage_mode", "0")]), of(&[("rage_mode", "")]), of(&[("rage_mode", "what")])], [None, None, None]);
    }

    #[test]
    fn it_is_told_with_the_parts_that_are_on() {
        assert_eq!(of(&[("rage_mode", " 1 ")]).as_deref(), Some("copies,reserve,room,priority"));
        // (The words the rows had before there were more than two.)
        assert_eq!(of(&[("rage_mode", "1"), ("rage_copies", "KEEP"), ("rage_reserve", "no")]).as_deref(), Some("room,priority"));
        assert_eq!(of(&[("rage_mode", "1"), ("rage_cores", "cache-no-smt"), ("rage_queue", "2")]).as_deref(), Some("cores=cache-no-smt,queue=2,copies,reserve,room,priority"));
        assert_eq!(of(&[("rage_mode", "1"), ("rage_cores", "0"), ("rage_priority", "0"), ("rage_room", "off")]).as_deref(), Some("copies,reserve"));
    }
}
