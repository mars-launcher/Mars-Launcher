//! The frame rate on a small slab of glass, while no panel says it (F4, the menu's "FPS at the top"): what Darner's says (its
//! `overlay/display.rs`), in the one look, with a line of ember along its top and a mark down its left side that says how smooth it is.
use std::sync::Arc;

use super::super::Pane;
use super::super::words::say;
use super::draw::{COVERS, Face, Sheet, layout_scale, s, scale_for, text_px, theme};
use super::look;
use crate::settings;

/// As it was painted last: from which text, for which picture, in which corner.
#[derive(Default)]
pub(in super::super) struct Line {
    before: Option<(String, [u32; 2], [bool; 2], Option<u32>, Arc<Pane>)>,
}

/// What it says, each number with its name before it: the frame rate, how long a frame takes if more than how fast it is (`detail`), and the
/// pictures a second with generated ones, if any are. `frame`: milliseconds; `shown`: pictures a second, if some are generated.
fn words(frame: f32, shown: Option<u32>, detail: bool) -> Vec<(String, String)> {
    let text = suspect_core::i18n::text;
    let label = |name: &str| name.trim_end_matches(':').trim().to_uppercase();
    let mut words = vec![(label(text("hud.fps")), format!("{:.0}", 1000.0 / frame.max(0.001)))];
    if detail {
        words.push((say("Frame").to_uppercase(), format!("{frame:.1} ms")));
    }
    words.extend(shown.map(|n| (label(text("hud.frame_generation")), n.to_string())));
    words
}

/// ... as one line.
fn said(frame: f32, shown: Option<u32>, detail: bool) -> String {
    words(frame, shown, detail).iter().map(|(name, number)| format!("{name} {number}")).collect::<Vec<_>>().join("  ")
}

pub(super) fn paint(words: &[(String, String)], pct: u32) -> Result<([u32; 2], Vec<u32>), String> {
    let of = |base| s(base, layout_scale(pct));
    let (room, high, pad, gap, mark) = (of(460), of(34), of(12), of(5), of(3).max(2));
    let (label, big, small, unit) =
        (Face::title(text_px(9, pct)), Face::strong(text_px(20, pct)).figures(), Face::strong(text_px(13, pct)).figures(), Face::plain(text_px(9, pct)));
    let begins = mark + pad;
    // (It is drawn on a sheet with all the room, of which as much is taken as it needs. A number has the room of its longest, in cells as
    // wide as each other: the pill is as wide for 59 as for 144.)
    let mut c = Sheet::new([room, high], 0)?;
    // What a word says: its number, and what it is counted in ("16.7 ms").
    fn split(value: &str) -> (&str, &str) {
        match value.split_once(' ') {
            Some((number, unit)) if value.starts_with(|c: char| c.is_ascii_digit()) => (number, unit.trim_start()),
            _ => (value, ""),
        }
    }
    let (mut x, line) = (begins as i32, (high / 2) as i32 + big.middle());
    for (i, (name, value)) in words.iter().enumerate() {
        let (number, counted_in) = split(value);
        let face = if i == 0 { big } else { small };
        let number_room = c.width(number, face).max(c.width(if counted_in.is_empty() { "000" } else { "00.0" }, face));
        // A hairline between two of them, from a fifth of the way down to a fifth from the bottom.
        if i > 0 {
            let at = (x + of(9) as i32) as u32;
            c.fill([at, (high as f32 * 0.22).round() as u32], [at + 1, (high as f32 * 0.78).round() as u32], theme::SEPARATOR);
            x += 2 * of(9) as i32 + 1;
        }
        // What the engine draws is white; what is generated on top of that is ember orange.
        let (quiet, loud) = if i == 0 { (theme::TEXT_THIRD, theme::TEXT_MAIN) } else { (theme::ACCENT, theme::ACCENT) };
        x += c.text([x, line], name, label, quiet, false) + gap as i32 + number_room;
        c.text([x, line], number, face, loud, true);
        if !counted_in.is_empty() {
            x += of(4) as i32;
            x += c.text([x, line], counted_in, unit, theme::TEXT_THIRD, false);
        }
    }
    let wide = (x + pad as i32).min(room as i32) as u32;
    // The mark down the left side: ember while the game is smooth, amber below 50 a second and red below 30, as the engine draws them.
    let rate = words.first().and_then(|(_, value)| value.parse::<u32>().ok()).unwrap_or(u32::MAX);
    let mood = if rate < 30 { theme::ERROR } else if rate < 50 { theme::WARNING } else { theme::ACCENT };
    c.round([0.0, 0.0], [mark as f32, high as f32], 0.0, mood);
    Ok(([wide, high], c.texels_of(wide, COVERS, of(6) as f32)))
}

impl Line {
    /// The box for a picture of this size. None: there is no frame yet, or it cannot be painted.
    pub(in super::super) fn pane(&mut self, frame: Option<f32>, shown: Option<u32>, picture: [u32; 2]) -> Option<Arc<Pane>> {
        let (frame, look) = (frame?, look::now());
        let text = said(frame, shown, look.detail);
        let corner = look.corner.unwrap_or([!settings::panel_left(), false]);
        if let Some((said, over, at, large, pane)) = &self.before
            && (said, over, at, large) == (&text, &picture, &corner, &look.percent)
        {
            return Some(pane.clone());
        }
        let pct = look.percent.unwrap_or_else(|| scale_for(picture[1]));
        let (size, texels) = match paint(&words(frame, shown, look.detail), pct) {
            Ok(painted) => painted,
            Err(why) => {
                tracing::debug!("panels: the frame rate: {why}");
                return None;
            }
        };
        let margin = s(10, layout_scale(pct));
        let at = std::array::from_fn(|i| {
            let free = picture[i].saturating_sub(size[i]);
            if corner[i] { free.saturating_sub(margin) } else { margin.min(free) }
        });
        let pane = Arc::new(Pane { at, size, texels });
        self.before = Some((text, picture, corner, look.percent, pane.clone()));
        Some(pane)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_the_shown_pictures_with_frame_generation() {
        let plain = said(16.9, None, false);
        assert!(plain.ends_with(" 59"), "{plain}");
        let more = said(16.9, Some(118), false);
        assert!(more.starts_with(&plain) && more.ends_with(" 118"), "{more}");
        // (More than how fast it is: how long a frame takes, between the two.)
        let detail = said(16.9, None, true);
        assert!(detail.starts_with(&plain) && detail.ends_with(" 16.9 ms"), "{detail}");
    }

    #[test]
    fn it_is_a_pill_of_glass_that_a_changing_number_does_not_move() {
        let (size, texels) = paint(&words(16.9, Some(118), false), 117).unwrap();
        assert_eq!(size[1], s(34, 117));
        let at = |x: u32, y: u32| texels[(y * size[0] + x) as usize];
        assert_eq!([at(0, 0), at(size[0] - 1, size[1] - 1)], [0; 2], "nothing in its corners");
        let glass = (COVERS * 255.0).round() as u32;
        assert!(at(size[0] / 2, 0) >> 24 >= glass && at(3, size[1] / 2) >> 24 == glass, "{:08x} {:08x}", at(size[0] / 2, 0), at(3, size[1] / 2));
        // What the engine draws is white, what is generated ember orange. (The mark down the side is ember too, while smooth.)
        let part = |t: u32| [t >> 16 & 255, t >> 8 & 255, t & 255].map(|c| c as u8);
        assert!([theme::TEXT_MAIN, theme::ACCENT].iter().all(|colour| texels.iter().any(|&t| part(t) == *colour)));
        let mark = s(3, 117).max(2);
        let ember = |size: [u32; 2], texels: &[u32]| texels.iter().enumerate().filter(|&(i, &t)| i as u32 % size[0] >= mark + 2 && part(t) == theme::ACCENT).count();
        let (plain, plain_texels) = paint(&words(16.9, None, false), 117).unwrap();
        assert!(ember(size, &texels) > 20 && ember(plain, &plain_texels) == 0);
        // (The mark says how smooth it is: ember, amber below 50 a second, red below 30.)
        let mood = |frame: f32| {
            let (size, texels) = paint(&words(frame, None, false), 117).unwrap();
            part(texels[(size[1] / 2 * size[0] + 1) as usize])
        };
        assert_eq!([16.9, 25.0, 40.0].map(mood), [theme::ACCENT, theme::WARNING, theme::ERROR]);
        // (59 a second and 111: other figures, and more of them. The frame's time is there only when asked for.)
        assert_eq!(paint(&words(16.9, None, false), 117).unwrap().0, paint(&words(9.0, None, false), 117).unwrap().0);
        assert!(paint(&words(16.9, None, true), 117).unwrap().0[0] > paint(&words(16.9, None, false), 117).unwrap().0[0]);
    }
}
