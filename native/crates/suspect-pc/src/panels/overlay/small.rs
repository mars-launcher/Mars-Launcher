//! The small panel, the FPS counter in a corner: a slab of dark glass with a line of ember along its top and a mark down its left side, the frames
//! a second large, the small capitals of what it is stacked beside it with what is generated on top of it in ember, and after a hairline, one
//! under the other, how long a frame takes and the slowest hundredth of the last minute's. The mark is ember while the game is smooth and turns
//! amber or red when it is not. A number that changes moves nothing: each has the room of its longest.
use windows_sys::Win32::Graphics::Gdi::*;

use super::super::f1::overlay::dfont;
use super::super::page::Colour;
use super::super::paint::Canvas;
use super::draw::{theme, wide};
use crate::panels::theme as look;

/// It is laid out for a screen so many lines high.
const LINES: f32 = 941.0;
const HIGH: f32 = 44.0;
/// The mark down the left side, how wide; the room at the two ends; how round the corners are.
const MARK: f32 = 3.0;
const PAD: f32 = 12.0;
const ROUND: f32 = 8.0;
/// How high the frame rate is, the small capitals beside it, and the two small lines after the hairline.
const FIGURE: f32 = 27.0;
const LABEL: f32 = 9.5;
const SMALL: f32 = 12.5;
/// How strong the shade is if the player says nothing (`panel_opacity`, as [`super::Overlay`] hands it on), and how much of the game the
/// border covers then and above that. A weaker shade has a weaker border.
const USUAL: f32 = 0.72;
const BORDER: f32 = look::part(look::GLASS_BORDER_COVERS);

/// What it says.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Said {
    rate: String,
    /// Pictures a second with generated ones, if any are.
    shown: Option<String>,
    /// How long a frame takes, and the rate of the slowest hundredth.
    time: Option<String>,
    low: Option<String>,
    /// How smooth it is, as the mark shows it.
    mood: Mood,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mood {
    Smooth,
    Slow,
    VerySlow,
}

impl Mood {
    /// `ms`: how long a frame takes. Below 50 a second is slow, below 30 very slow.
    fn of(ms: Option<f32>) -> Mood {
        match ms {
            Some(ms) if ms > 1000.0 / 29.5 => Mood::VerySlow,
            Some(ms) if ms > 1000.0 / 49.5 => Mood::Slow,
            _ => Mood::Smooth,
        }
    }
}

impl Said {
    /// `frame`, `slow`: milliseconds; `shown`: pictures a second, if some are generated; `detail`: more than how fast it is.
    pub(super) fn of(frame: Option<f32>, slow: Option<f32>, shown: Option<u32>, detail: bool) -> Said {
        let rate = |ms: f32| format!("{:.0}", 1000.0 / ms.max(0.001));
        Said {
            rate: frame.map_or("-".into(), rate),
            shown: shown.map(|n| n.to_string()),
            time: frame.filter(|_| detail).map(|ms| format!("{ms:.1}")),
            low: slow.filter(|_| detail).map(rate),
            mood: Mood::of(frame),
        }
    }

    /// Its size and texels for a picture so many lines high, `scale` times as large as usual. The shade: how strong it is, and its colours at the
    /// corners (top left, top right, bottom left, bottom right).
    pub(super) fn paint(&self, pen: &mut Pen, height: u32, scale: f32, strength: f32, colours: &[Colour; 4]) -> ([u32; 2], Vec<u32>) {
        let (k, strength) = ((height as f32 / LINES).max(0.5) * scale, strength.clamp(0.0, 1.0));
        let high = (HIGH * k).ceil() as u32;
        let middle = high as f32 / 2.0;
        // Where the large figure stands, and the two lines of what is stacked beside it and of what stands after the hairline.
        let base = (middle + FIGURE * k * 0.3635).round() as i32;
        let [upper, lower] = [-4.0, 12.0].map(|by| (middle + by * k).round() as i32);
        let mut drawn = Vec::new();
        let mut x = (MARK + PAD) * k;
        // One word with its left edge at `x`, on the line `line`; the room it has is that of `room`, if that is longer.
        let mut word = |drawn: &mut Vec<_>, x: f32, line: i32, text: &str, size: f32, figure: bool, room: &str, colour: Colour| -> f32 {
            let mask: Mask = pen.write(text, size * k, figure, room);
            let wide = mask.wide;
            drawn.push(([x.round() as i32 - mask.left, line - mask.line], mask, colour, size));
            wide
        };
        // The frame rate, large; beside it, in small capitals, what it is, and under that what is generated on top of it, in ember.
        x += word(&mut drawn, x, base, &self.rate, FIGURE, true, "000", theme::TEXT_MAIN) + 6.0 * k;
        let beside = x;
        let mut column = word(&mut drawn, beside, upper, "FPS", LABEL, false, "", theme::TEXT_THIRD);
        if let Some(shown) = &self.shown {
            let wide = word(&mut drawn, beside, lower, shown, SMALL, true, "000", theme::ACCENT) + 4.0 * k;
            column = column.max(wide + word(&mut drawn, beside + wide, lower, "FG", LABEL, false, "", theme::ACCENT));
        }
        x = beside + column;
        let mut rule = None;
        if self.time.is_some() || self.low.is_some() {
            x += 10.0 * k;
            rule = Some(x.round() as u32);
            x += 1.0 + 10.0 * k;
            let mut widest = 0.0f32;
            if let Some(time) = &self.time {
                let wide = word(&mut drawn, x, upper, time, SMALL, true, "00.0", theme::TEXT_MAIN) + 4.0 * k;
                widest = wide + word(&mut drawn, x + wide, upper, "ms", LABEL, false, "", theme::TEXT_THIRD);
            }
            if let Some(low) = &self.low {
                let wide = word(&mut drawn, x, lower, low, SMALL, true, "000", theme::TEXT_SECOND) + 4.0 * k;
                widest = widest.max(wide + word(&mut drawn, x + wide, lower, "1% low", LABEL, false, "", theme::TEXT_THIRD));
            }
            x += widest;
        }
        let size = [(x + PAD * k).ceil() as u32, high];
        let mut laid = Laid { size, texels: vec![[0; 4]; (size[0] * size[1]) as usize] };
        if let Some(rule) = rule {
            laid.fill([rule, (high as f32 * 0.22).round() as u32], [rule + 1, (high as f32 * 0.78).round() as u32], theme::TEXT_MAIN, 0.20);
        }
        let mark = match self.mood {
            Mood::Smooth => theme::ACCENT,
            Mood::Slow => theme::WARNING,
            Mood::VerySlow => theme::ERROR,
        };
        laid.fill([0, 0], [(MARK * k).round().max(2.0) as u32, high], mark, 1.0);
        // (A dark halo, so that it can be read over a bright picture too; the stronger the shade, the less of it.)
        let halo = 1.0 - 0.6 * strength;
        for (at, mask, colour, size) in &drawn {
            const DARK: Colour = look::rgb(look::TEXT_SHADOW);
            let off = ((size * k) / 14.0).round().max(1.0) as i32;
            for (by, colour, covers) in [
                ([off, off], DARK, 0.7 * halo),
                ([off, 0], DARK, 0.45 * halo),
                ([0, off], DARK, 0.5 * halo),
                ([-off, 0], DARK, 0.3 * halo),
                ([0, -off], DARK, 0.25 * halo),
                ([0, 0], *colour, 1.0),
            ] {
                laid.put([at[0] + by[0], at[1] + by[1]], mask, colour, covers);
            }
        }
        laid.glass(strength, colours, ROUND * k);
        (size, laid.texels.iter().map(|&[r, g, b, a]| u32::from_be_bytes([a, r, g, b])).collect())
    }
}

/// Texels: red, green, blue, all multiplied by the fourth, how much they cover.
struct Laid {
    size: [u32; 2],
    texels: Vec<[u8; 4]>,
}

impl Laid {
    fn put(&mut self, at: [i32; 2], mask: &Mask, [r, g, b]: Colour, covers: f32) {
        for (i, &m) in mask.covers.iter().enumerate().filter(|(_, m)| **m > 0) {
            let [x, y] = [at[0] + (i as u32 % mask.size[0]) as i32, at[1] + (i as u32 / mask.size[0]) as i32];
            if x < 0 || y < 0 || x >= self.size[0] as i32 || y >= self.size[1] as i32 {
                continue;
            }
            let a = covers * f32::from(m) / 255.0;
            let texel = &mut self.texels[y as usize * self.size[0] as usize + x as usize];
            for (old, new) in texel.iter_mut().zip([r, g, b, 255]) {
                *old = (f32::from(new) * a + f32::from(*old) * (1.0 - a)).round() as u8;
            }
        }
    }

    /// A box from one corner to before the other, in a colour that covers so much.
    fn fill(&mut self, [x0, y0]: [u32; 2], [x1, y1]: [u32; 2], [r, g, b]: Colour, covers: f32) {
        let [w, h] = self.size;
        for y in y0.min(h)..y1.min(h) {
            for x in x0.min(w)..x1.min(w) {
                self.texels[(y * w + x) as usize] = [r, g, b, 255].map(|part| (f32::from(part) * covers).round() as u8);
            }
        }
    }

    /// A colour laid over what is already there, by so much of all: what was under it stays by the rest. (For the line of ember along the top.)
    fn over(&mut self, [x0, y0]: [u32; 2], [x1, y1]: [u32; 2], [r, g, b]: Colour, covers: f32) {
        let [w, h] = self.size;
        for y in y0.min(h)..y1.min(h) {
            for x in x0.min(w)..x1.min(w) {
                let texel = &mut self.texels[(y * w + x) as usize];
                for (old, new) in texel.iter_mut().zip([r, g, b, 255]) {
                    *old = (f32::from(new) * covers + f32::from(*old) * (1.0 - covers)).round() as u8;
                }
            }
        }
    }

    /// Lays the glass under it all: a slab with round corners, filled with the shade in the colours of its corners, a faint border along its
    /// edge and a line of ember just inside its top. Outside of it there is nothing.
    fn glass(&mut self, strength: f32, colours: &[Colour; 4], round: f32) {
        let [w, h] = self.size;
        let (across, down) = (w as f32, h as f32);
        let round = round.min(down / 2.0);
        let edge = (strength / USUAL).min(1.0);
        // What lies under a texel, by so much: it shows where the texel does not cover yet.
        let under = |texel: &mut [u8; 4], colour: [f32; 3], covers: f32| {
            let add = covers * (1.0 - f32::from(texel[3]) / 255.0);
            for (part, colour) in texel.iter_mut().zip(colour) {
                *part = (f32::from(*part) + add * colour).round().min(255.0) as u8;
            }
            texel[3] = (f32::from(texel[3]) + add * 255.0).round().min(255.0) as u8;
        };
        let line = look::rgb(look::GLASS_BORDER).map(f32::from);
        for (i, texel) in self.texels.iter_mut().enumerate() {
            let [x, y] = [(i as u32 % w) as f32 + 0.5, (i as u32 / w) as f32 + 0.5];
            // How far outside of the slab the texel is.
            let q = [(x - across / 2.0).abs() - (across / 2.0 - round), (y - down / 2.0).abs() - (down / 2.0 - round)];
            let outside = q[0].max(0.0).hypot(q[1].max(0.0)) + q[0].max(q[1]).min(0.0) - round;
            let inside = (0.5 - outside).clamp(0.0, 1.0);
            // (The mark and the letters are cut by the corners too.)
            for part in texel.iter_mut() {
                *part = (f32::from(*part) * inside).round() as u8;
            }
            if inside <= 0.0 {
                continue;
            }
            under(texel, line, inside * (1.5 + outside).clamp(0.0, 1.0) * BORDER * edge);
            let [fx, fy] = [x / across, y / down];
            let shade = [0, 1, 2].map(|c| {
                let [a, b, d, e] = colours.map(|colour| f32::from(colour[c]));
                let (top, bottom) = (a + (b - a) * fx, d + (e - d) * fx);
                top + (bottom - top) * fy
            });
            under(texel, shade, strength * inside);
        }
        // (The horizon: a line of ember along the top, just inside the border, between the two corners.)
        let corner = round.ceil() as u32;
        if strength > 0.0 && h > 2 && w > corner * 2 {
            self.over([corner, 1], [w - corner, 2], look::rgb(look::GLASS_BORDER_LIGHT), look::part(look::GLASS_BORDER_LIGHT_COVERS) * edge);
        }
    }
}

/// How much a text covers of each texel (0 to 255).
struct Mask {
    size: [u32; 2],
    covers: Vec<u8>,
    /// How far from its left edge the text begins, and how far below its top edge the line is that it stands on.
    left: i32,
    line: i32,
    /// How much room it takes.
    wide: f32,
}

/// Draws words larger than they are wanted and makes them smaller: Windows fits small letters to the texels, which leaves holes in words.
pub(super) struct Pen {
    canvas: Canvas,
    /// The letters made so far: how high, and whether they are the figures'.
    fonts: Vec<(u32, bool, HFONT)>,
}

impl Pen {
    const ROOM: [u32; 2] = [4096, 512];

    pub(super) fn new() -> Result<Pen, String> {
        Ok(Pen { canvas: Canvas::new(Self::ROOM.map(|n| n as usize))?, fonts: Vec::new() })
    }

    /// The letters so high, in Inter as the menu has it: the heavier cut for figures. Where Windows did not take Inter, those this panel had.
    fn letters(&mut self, high: u32, figure: bool) -> HFONT {
        if let Some(found) = self.fonts.iter().find(|f| (f.0, f.1) == (high, figure)) {
            return found.2;
        }
        let before = wide(if figure { "Bahnschrift SemiBold Condensed\0" } else { "Verdana\0" });
        let (name, weight) = dfont::ui_family(figure).unwrap_or((before.as_slice(), if figure { FW_SEMIBOLD } else { FW_NORMAL } as i32));
        // SAFETY: a plain creation; the name ends with a nought.
        let font = unsafe {
            let (set, precision, clip) = (DEFAULT_CHARSET as u32, OUT_TT_PRECIS as u32, CLIP_DEFAULT_PRECIS as u32);
            let family = u32::from(VARIABLE_PITCH | FF_SWISS);
            CreateFontW(-(high as i32), 0, 0, 0, weight, 0, 0, 0, set, precision, clip, ANTIALIASED_QUALITY as u32, family, name.as_ptr())
        };
        // (A panel has a handful of sizes; one that is made larger and smaller all the time does not keep them all.)
        if self.fonts.len() >= 12 {
            // SAFETY: made here, once each, and not chosen now.
            self.fonts.drain(..).for_each(|(.., font)| _ = unsafe { DeleteObject(font) });
        }
        self.fonts.push((high, figure, font));
        font
    }

    /// A text so high. `figure`: a number, every figure of it in a cell as wide as the widest, at the right end of the room that `room` would
    /// take (if that is more than its own).
    fn write(&mut self, text: &str, size: f32, figure: bool, room: &str) -> Mask {
        let size = size.round().max(1.0) as u32;
        let times = (Self::ROOM[1] / (size * 2)).clamp(1, 4);
        let font = self.letters(size * times, figure);
        let (text, room, dc) = (wide(text), wide(room), self.canvas.dc());
        // SAFETY: the canvas's own; the letters live as long as the pen, and are not chosen any more after this.
        let (own, all, rise, down) = unsafe {
            let before = SelectObject(dc, font);
            let mut said = TEXTMETRICW::default();
            GetTextMetricsW(dc, &mut said);
            let own = if figure { dfont::figures_width(dc, &text) } else { super::draw::width_of(dc, &text) };
            let all = if figure { own.max(dfont::figures_width(dc, &room)) } else { own };
            SelectObject(dc, before);
            (own.max(1) as u32, all.max(1) as u32, said.tmAscent.max(0) as u32, said.tmHeight.max(1) as u32)
        };
        // (The line the text stands on falls between two of the smaller texels, so that all words stand on the same.)
        let lead = (times - rise % times) % times;
        // A texel of room on the left and three on the right, for what reaches beyond the text's own.
        let [w, h] = [(all.div_ceil(times) + 4).min(Self::ROOM[0] / times), (lead + down).div_ceil(times).min(Self::ROOM[1] / times)];
        // (Only what is drawn on is wiped: the canvas is large.)
        self.canvas.texels().chunks_exact_mut(Self::ROOM[0] as usize).take((h * times) as usize).for_each(|row| row[..(w * times) as usize].fill(0));
        // SAFETY: as above; texts are as long as is said.
        unsafe {
            let before = SelectObject(dc, font);
            SetTextColor(dc, 0xff_ffff);
            let x = (times + all - own) as i32;
            if figure {
                dfont::figures_out(dc, x, lead as i32, &text);
            } else {
                TextOutW(dc, x, lead as i32, text.as_ptr(), text.len() as i32);
            }
            SelectObject(dc, before);
        }
        let mut sums = vec![0u32; (w * h) as usize];
        for (y, row) in self.canvas.texels().chunks_exact(Self::ROOM[0] as usize).take((h * times) as usize).enumerate() {
            for (x, &t) in row[..(w * times) as usize].iter().enumerate() {
                let covers = (t & 255).max(t >> 8 & 255).max(t >> 16 & 255);
                sums[y / times as usize * w as usize + x / times as usize] += covers;
            }
        }
        // (Thin strokes made smaller look faint: they are lifted a little.)
        let lifted = |sum: u32| ((sum as f32 / (times * times * 255) as f32).powf(0.8) * 255.0).round() as u8;
        Mask { size: [w, h], covers: sums.into_iter().map(lifted).collect(), left: 1, line: ((lead + rise) / times) as i32, wide: all as f32 / times as f32 }
    }
}

impl Drop for Pen {
    fn drop(&mut self) {
        // SAFETY: made here, once each, and not chosen any more.
        self.fonts.iter().for_each(|&(.., font)| _ = unsafe { DeleteObject(font) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_what_is_known() {
        let words = |said: Said| [Some(said.rate), said.shown, said.time, said.low].map(Option::unwrap_or_default);
        assert_eq!(words(Said::of(Some(16.7), Some(20.0), None, true)), ["60", "", "16.7", "50"]);
        assert_eq!(words(Said::of(Some(16.7), None, Some(118), true)), ["60", "118", "16.7", ""]);
        assert_eq!(words(Said::of(Some(16.7), Some(20.0), None, false)), ["60", "", "", ""]);
        assert_eq!(words(Said::of(None, None, None, true)), ["-", "", "", ""]);
    }

    #[test]
    fn the_mark_turns_when_the_game_is_not_smooth() {
        // (59, 40 and 25 pictures a second, and no number yet.)
        assert_eq!([Some(17.0), Some(25.0), Some(40.0), None].map(Mood::of), [Mood::Smooth, Mood::Slow, Mood::VerySlow, Mood::Smooth]);
        // The mark down the side is ember while it is smooth, amber below 50 a second and red below 30.
        let mut pen = Pen::new().unwrap();
        let mark = |frame: f32| {
            let (size, texels) = Said::of(Some(frame), None, None, true).paint(&mut pen, 1080, 1.0, 0.45, &[[0; 3]; 4]);
            texels[(size[1] / 2 * size[0] + 1) as usize] & 0x00ff_ffff
        };
        assert_eq!([17.0, 25.0, 40.0].map(mark), [theme::ACCENT, theme::WARNING, theme::ERROR].map(|c| u32::from_be_bytes([0, c[0], c[1], c[2]])));
    }

    #[test]
    fn its_shade_is_light_and_its_words_are_not() {
        let said = Said::of(Some(16.7), Some(20.0), None, true);
        let mut pen = Pen::new().unwrap();
        let ([w, h], texels) = said.paint(&mut pen, 1080, 1.0, 0.45, &[[0; 3]; 4]);
        assert_eq!((h, texels.len()), (51, (w * h) as usize));
        let at = |x: u32, y: u32| texels[(y * w + x) as usize];
        // It is a slab: nothing in its corners, the shade inside of it, and a border along its edge that covers more than the shade.
        assert_eq!([at(0, 0), at(w - 1, 0), at(0, h - 1), at(w - 1, h - 1)], [0; 4]);
        assert_eq!(at(6, h / 2), 115 << 24, "black, multiplied by how much it covers");
        assert!(at(w / 2, 0) >> 24 > 115 && at(w / 2, h - 1) >> 24 > 115, "{:08x}", at(w / 2, 0));
        // Just inside the top, a line of ember: redder than it is green, greener than it is blue, and brighter than the shade.
        let horizon = at(w / 2, 1);
        let [r, g, b, a] = [horizon >> 16 & 255, horizon >> 8 & 255, horizon & 255, horizon >> 24];
        assert!(a > 115 && r > g && g > b, "the horizon: {horizon:08x}");
        // The mark down the left side is ember while the game is smooth.
        let ember = 0xff00_0000 | u32::from_be_bytes([0, theme::ACCENT[0], theme::ACCENT[1], theme::ACCENT[2]]);
        assert_eq!(at(1, h / 2), ember, "the mark is ember while smooth");
        let white = 0xff00_0000 | u32::from_be_bytes([0, theme::TEXT_MAIN[0], theme::TEXT_MAIN[1], theme::TEXT_MAIN[2]]);
        assert!(texels.iter().filter(|&&t| t == white).count() > 50, "the figures are white");
        // Every colour is multiplied by how much its texel covers.
        assert!(texels.iter().all(|t| [16, 8, 0].iter().all(|shift| t >> shift & 255 <= t >> 24)));
        let (large, _) = said.paint(&mut pen, 1080, 2.0, 0.45, &[[0; 3]; 4]);
        assert_eq!(large[1], 101, "{large:?}");
        // Without a shade there is no border or horizon either: the words alone.
        let (_, bare) = said.paint(&mut pen, 1080, 1.0, 0.0, &[[0; 3]; 4]);
        assert_eq!((bare[(w / 2) as usize], bare[(w / 2 + w) as usize], bare[(h / 2 * w + 6) as usize]), (0, 0, 0));
    }

    #[test]
    fn a_number_that_changes_moves_nothing() {
        let mut pen = Pen::new().unwrap();
        let mut size = |frame: f32, slow: f32, shown| Said::of(Some(frame), Some(slow), shown, true).paint(&mut pen, 1080, 1.0, 0.45, &[[0; 3]; 4]).0;
        // (111 a second and 9.0 ms each, 71 and 14.1: other figures, and as many or fewer of them.)
        assert_eq!(size(9.0, 9.9, None), size(14.1, 25.0, None));
        assert_eq!(size(9.0, 9.9, Some(222)), size(14.1, 25.0, Some(71)));
        assert!(size(9.0, 9.9, Some(222))[0] > size(9.0, 9.9, None)[0]);
        // What is generated is told from what the engine draws by its colour. (The mark down the side is ember too, while smooth.)
        let accent = 0xff00_0000 | u32::from_be_bytes([0, theme::ACCENT[0], theme::ACCENT[1], theme::ACCENT[2]]);
        let mut count = |shown| {
            let (size, texels) = Said::of(Some(16.7), None, shown, true).paint(&mut pen, 1080, 1.0, 0.45, &[[0; 3]; 4]);
            let mark = (MARK * (1080.0 / LINES)).round().max(2.0) as u32 + 2;
            texels.iter().enumerate().filter(|&(i, &t)| i as u32 % size[0] >= mark && t == accent).count()
        };
        assert!(count(Some(118)) > 20 && count(None) == 0, "{} {}", count(Some(118)), count(None));
    }
}
