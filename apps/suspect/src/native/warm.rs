//! How far the shaders are made for the card that is in this PC, for the launcher's page: a start with cold ones takes minutes, one with warm ones does not.

/// What is known of them without starting the game.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Seen {
    /// The game's programs are translated (`render.pack`).
    pub translated: bool,
    /// Bytes of the list of what the card's driver compiled (`pipelines.list`).
    pub compiled: u64,
    /// All that is listed was made for this card, driver and program (`prepare::Job::is_done`). `None`: the card could not be asked.
    pub done: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Warm {
    Cold,
    Partly,
    Fully,
}

impl Warm {
    /// `None`: it is not known, and nothing is claimed.
    pub(crate) fn of(seen: Seen) -> Option<Warm> {
        if seen.compiled == 0 {
            return Some(Warm::Cold);
        }
        Some(if seen.done? && seen.translated { Warm::Fully } else { Warm::Partly })
    }

    /// As the page knows it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Warm::Cold => "cold",
            Warm::Partly => "partly",
            Warm::Fully => "fully",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Seen = Seen { translated: true, compiled: 5 << 20, done: Some(true) };

    #[test]
    fn nothing_made_is_cold_whatever_a_note_says() {
        assert_eq!(Warm::of(Seen::default()), Some(Warm::Cold));
        assert_eq!(Warm::of(Seen { compiled: 0, ..ALL }), Some(Warm::Cold));
        assert_eq!(Warm::of(Seen { compiled: 0, done: None, ..ALL }), Some(Warm::Cold));
    }

    #[test]
    fn all_made_for_this_card_is_fully_warmed() {
        assert_eq!(Warm::of(ALL), Some(Warm::Fully));
    }

    #[test]
    fn made_for_another_driver_or_not_to_the_end_is_partly_warmed() {
        assert_eq!(Warm::of(Seen { done: Some(false), ..ALL }), Some(Warm::Partly));
        assert_eq!(Warm::of(Seen { translated: false, ..ALL }), Some(Warm::Partly));
    }

    #[test]
    fn what_cannot_be_known_is_not_claimed() {
        assert_eq!(Warm::of(Seen { done: None, ..ALL }), None);
    }

    #[test]
    fn each_has_a_word_of_its_own() {
        assert_eq!([Warm::Cold, Warm::Partly, Warm::Fully].map(Warm::name), ["cold", "partly", "fully"]);
    }
}
