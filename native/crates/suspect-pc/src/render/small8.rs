//! The 8 GB profile for AMD's RX 400 and 500 cards (Polaris, 8 GB class): automatic, unless the player set the row that says otherwise.
//!
//! Applied once at the start, before the settings are read (`start.rs`), so the default texture detail is in the engine's first settings:
//! - card memory limited under 8 GB with margin: seven eighths of the card's own memory, at most 7 GiB (7,168 MiB on an RX 580 8 GB), through
//!   `limit::set_most` (`SUSPECT_NATIVE_CARD_BUDGET_MB` wins);
//! - textures beside the card when it is full and RAM has room (`limit::set_beside(true)`, the Reverse ReBAR path; `SUSPECT_NATIVE_RRB` wins): its own
//!   guards put textures beside the card only past the card's line or 97 % ceiling and only while the PC has 2 GiB to spare (`limit::ordinary_has`);
//! - texture detail one level down by default (`SUSPECT_NATIVE_TEXTURE_DETAIL` and `settings.ini` win);
//! - ray tracing is off by itself on a card without DXR 1.1 (`render/light.rs`) and Ares is on by default (`render/estimate.rs`, balanced);
//! - the console is Series S by the card's memory (up to 12 GB, `profile.rs`), which bounds streaming: the engine aims at a third of the capped card
//!   (~2,389 MiB) and grows only while the capped card has room, staged reads wait at most 128 MiB and kept textures leave at an eighth free;
//! - the launcher's cache guard and the Vulkan mode's Polaris settings are automatic for Polaris (`apps/suspect/src/native/driver_cache.rs`, `compat.rs`).
use std::sync::OnceLock;

use super::card::Radeon;
use super::limit;

/// What the profile decides for a card. MiB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Profile {
    /// The card's memory budget, before a player's `SUSPECT_NATIVE_CARD_BUDGET_MB` wins.
    pub(crate) card_limit_mb: u64,
    /// Textures beside the card when it is full and RAM has room (`SUSPECT_NATIVE_RRB`).
    pub(crate) beside: bool,
    /// Levels down for streamed textures by default (`SUSPECT_NATIVE_TEXTURE_DETAIL`).
    pub(crate) texture_detail: u32,
    /// Ray tracing stays off; Ares lights the scene.
    pub(crate) no_rays: bool,
}

/// The most of an 8 GB card the profile leaves the game: 7 GiB, an eighth (1 GiB) under 8.
const CAP_MIB: u64 = 7 * 1024;

/// The budget for a card of `memory` bytes: seven eighths of it, at most 7 GiB, in whole MiB.
fn card_limit_mb(memory: u64) -> u64 {
    ((memory / 8 * 7).min(CAP_MIB << 20) >> 20).max(1024)
}

/// The profile for a card, or `None` when it is not one of AMD's RX 400/500 cards.
fn profile_for(radeon: Option<Radeon>, memory: u64) -> Option<Profile> {
    (radeon == Some(Radeon::Polaris)).then(|| Profile {
        card_limit_mb: card_limit_mb(memory),
        beside: true,
        texture_detail: 1,
        no_rays: true,
    })
}

static ACTIVE: OnceLock<Option<Profile>> = OnceLock::new();

/// The profile applied at this start, if any.
pub(crate) fn active() -> Option<Profile> {
    ACTIVE.get().copied().flatten()
}

/// Whether the player set `name` in the environment (their value, or the row's, stays).
fn asked(name: &str) -> bool {
    std::env::var_os(name).is_some()
}

/// Applies the 8 GB profile at the start, before the settings are read, for the card that will draw (`render/card.rs` `kind_to_be`).
pub(crate) fn begins() {
    let (radeon, memory) = super::card::kind_to_be();
    let profile = profile_for(radeon, memory);
    let _ = ACTIVE.set(profile);
    let Some(profile) = profile else { return };
    if !asked("SUSPECT_NATIVE_CARD_BUDGET_MB") {
        limit::set_most(Some(profile.card_limit_mb));
    }
    if !asked("SUSPECT_NATIVE_RRB") {
        limit::set_beside(profile.beside);
    }
    tracing::info!(
        "PC renderer: 8 GB profile (RX 400/500, {} MiB of its own): card memory at most {} MiB; textures beside the card when it is full and RAM has room: {}; \
         texture detail {} level(s) down unless chosen; ray tracing off, Ares on",
        memory >> 20,
        limit::of(memory) >> 20,
        if limit::beside() { "on" } else { "off" },
        profile.texture_detail
    );
    if profile.no_rays {
        tracing::debug!("PC renderer: 8 GB profile keeps ray tracing off; Ares lights the scene");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_rx_580_gets_seven_gigabytes_and_smaller_polaris_cards_seven_eighths() {
        // (An RX 580 8 GB, an RX 570 4 GB, an RX 550 2 GB, and a Polaris id that says 16 GB: never above the 7 GiB cap.)
        assert_eq!([8, 4, 2, 16].map(|gib| card_limit_mb(gib << 30)), [7168, 3584, 1792, 7168]);
        assert_eq!(card_limit_mb(0), 1024, "nobody says: the floor");
        assert_eq!(card_limit_mb((8 << 30) - (1 << 20)), 7167, "a little under 8 GiB stays under it");
    }

    #[test]
    fn only_radeons_rx_400_and_500_get_the_profile() {
        let polaris = Some(Profile { card_limit_mb: 7168, beside: true, texture_detail: 1, no_rays: true });
        assert_eq!(profile_for(Some(Radeon::Polaris), 8 << 30), polaris);
        assert_eq!([Some(Radeon::Rdna2), Some(Radeon::Rdna3), Some(Radeon::Later), None].map(|radeon| profile_for(radeon, 8 << 30)), [None; 4]);
        assert_eq!(active(), None, "no start ran in this test");
    }
}
