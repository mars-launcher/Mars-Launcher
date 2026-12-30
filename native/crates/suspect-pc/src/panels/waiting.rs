//! What the player sees while something takes minutes before the game's own window is there (docs/PC_RENDER.md, "Pipelines before play"): what is being
//! done, how far it is, how long that takes, and a button to go on without waiting.
//!
//! It is a small window of its own, painted like a panel and with a thread of its own, so that it answers while the rest works. It stays until the
//! game's window is in front. If it went before that, Windows would hand the foreground to another program, and the game would begin behind that one.
use std::ptr::{null, null_mut};
use std::sync::atomic::Ordering::{Acquire, Release};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8};
use std::sync::mpsc::channel;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, ScreenToClient,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_RETURN, VK_SPACE};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::f1::i18n;
use super::page::{ACCENT, FAINT, How, INK, Page, QUIET, Shape, Side, TEXT};
use super::paint::{Canvas, paint};

/// What the player wants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum Wish {
    Wait,
    /// To play now.
    GoOn,
    /// Not to play at all: the window was closed.
    End,
}

/// How far it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Work {
    /// So many were looked at, to find out which are missing; so many are, and so many of those are made.
    pub looked: u32,
    pub missing: u32,
    pub made: u32,
    /// The same by how long they take: all of it is one.
    pub part: f32,
    pub left: Option<Duration>,
}

impl Work {
    const NONE: Work = Work { looked: 0, missing: 0, made: 0, part: 0.0, left: None };

    /// Those that were there already.
    fn kept(&self) -> u32 {
        self.looked.saturating_sub(self.missing)
    }

    fn stage(&self) -> Stage {
        match self.missing {
            0 => Stage::Looks,
            // (Fewer than one in twenty: what the game brings along or made by the way.)
            _ if self.kept() < self.looked / 20 => Stage::First,
            _ => Stage::Rest,
        }
    }
}

/// What is being done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// It is looked at what is kept from before.
    Looks,
    /// There is next to nothing: all of it is made.
    First,
    /// What is missing is made.
    Rest,
}

/// What stands in the window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Now {
    work: Work,
    /// It is over, and the game is starting.
    begins: bool,
}

/// What the pointer can be over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
enum Spot {
    None,
    Button,
    Close,
}

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static WISH: AtomicU8 = AtomicU8::new(Wish::Wait as u8);
/// What stands there, and since when it says how long it takes.
static NOW: Mutex<(Now, Option<Instant>)> = Mutex::new((Now { work: Work::NONE, begins: false }, None));
static OVER: AtomicU8 = AtomicU8::new(Spot::None as u8);
static DOWN: AtomicU8 = AtomicU8::new(Spot::None as u8);
/// It is to be painted anew, and has been told so.
static STALE: AtomicBool = AtomicBool::new(false);

/// Messages of ours: something in it is new; it is not needed any more.
const NEW: u32 = WM_APP + 1;
const GOES: u32 = WM_APP + 2;
/// Windows': the pointer went.
const WM_MOUSELEAVE: u32 = 0x02A3;

fn now() -> MutexGuard<'static, (Now, Option<Instant>)> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---- What others say to it ---------------------------------------------------------------------------------------------------------------

/// Shows it. Whether it is there: without it all goes on the same, only nobody sees it.
pub(crate) fn open() -> bool {
    *now() = Default::default();
    WISH.store(Wish::Wait as u8, Release);
    let (tell, there) = channel();
    let lives = move || {
        let window = make();
        let _ = tell.send(window.is_some());
        if window.is_some() {
            // SAFETY: messages for this thread's window, with room for one.
            unsafe {
                let mut message: MSG = std::mem::zeroed();
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    };
    std::thread::Builder::new().name("pc-waiting".into()).spawn(lives).is_ok() && there.recv() == Ok(true)
}

/// It is so far.
pub(crate) fn at(work: Work) {
    /// (Or it would jump to and fro between two numbers.)
    const STAYS: Duration = Duration::from_secs(3);
    let mut n = now();
    let (was, since) = *n;
    let left = if was.work.left.is_none() || since.is_none_or(|s| s.elapsed() >= STAYS) { work.left } else { was.work.left };
    let is = Now { work: Work { part: work.part.clamp(0.0, 1.0), left, ..work }, ..was };
    if is != was {
        *n = (is, if left == was.work.left { since } else { Some(Instant::now()) });
        drop(n);
        anew();
    }
}

pub(crate) fn wish() -> Wish {
    match WISH.load(Acquire) {
        1 => Wish::GoOn,
        2 => Wish::End,
        _ => Wish::Wait,
    }
}

/// There is nothing to wait for any more but the game's own window.
pub(crate) fn begins() {
    now().0.begins = true;
    anew();
}

/// The game's window is in front.
pub(crate) fn over() {
    post(GOES);
}

fn post(message: u32) {
    let window = WINDOW.load(Acquire);
    if window != 0 {
        // SAFETY: a message with nothing in it, for a window of ours. (If that has gone, Windows says no.)
        unsafe { PostMessageW(window as HWND, message, 0, 0) };
    }
}

fn anew() {
    if !STALE.swap(true, Release) {
        post(NEW);
    }
}

// ---- What stands in it -------------------------------------------------------------------------------------------------------------------

/// Its size, in the height of its text; how far everything is from its edges; and where one can press.
const SIZE_OF: [f32; 2] = [42.0, 21.0];
const MARGIN: f32 = 2.4;
/// What is written stands left of this.
const ROOM: f32 = 23.0;
/// The planet: its middle and how wide it is. It hangs over the right edge.
const PLANET: ([f32; 2], f32) = ([36.6, 11.2], 17.0);
/// (The first button: 38 lines of 1080 high.)
const BUTTON: [[f32; 2]; 2] = [[MARGIN, 16.4], [10.5, 2.4]];
const CLOSE: [[f32; 2]; 2] = [[SIZE_OF[0] - 3.6, 0.9], [2.4, 2.4]];

/// The height of its text on a screen that shows everything as large as it is.
const EM: f32 = 16.0;

/// Mars, on which it becomes day as far as the work is done. Beside it how far that is, whether what is there is only looked at or something is made
/// (and whether that is all of it or the rest), how many and how long, and the first button to go on without waiting.
fn page(now: &Now, over: Spot) -> Page {
    let work = &now.work;
    let looks = work.stage() == Stage::Looks && !now.begins;
    let part = if now.begins { 1.0 } else { work.part };
    let mut page = Page::window(SIZE_OF);
    let ([x, y], wide) = PLANET;
    page.shape([x - wide / 2.0, y - wide / 2.0], [wide; 2], Shape::Planet(if looks { 0.0 } else { part }));
    page.signed([MARGIN, 1.7]);
    if over == Spot::Close {
        page.shape(CLOSE[0], CLOSE[1], Shape::Round(9.0, TEXT, 0.15));
    }
    page.words(CLOSE[0], CLOSE[1], "\u{d7}", How::of(TEXT).em(1.35).at(Side::Middle));
    // (In a language in which it is long it is written smaller, not cut off.)
    fn line(page: &mut Page, y: f32, high: f32, text: &str, em: f32, how: How) {
        let em = (ROOM / super::paint::width(text, how.bold)).clamp(0.7 * em, em);
        page.words([MARGIN, y], [ROOM, high], text, how.em(em));
    }
    let [title, about, count] = if now.begins {
        [i18n::text("profiles.launching").to_owned(), String::new(), String::new()]
    } else {
        let count = i18n::format("waiting.count", &[&grouped(work.made), &grouped(work.missing)]);
        match work.stage() {
            Stage::Looks => [i18n::text("waiting.looks.title").into(), i18n::text("waiting.looks.about").into(), i18n::text("waiting.looks.count").into()],
            Stage::First => [i18n::text("waiting.first.title").into(), i18n::text("waiting.first.about").into(), count],
            Stage::Rest => [i18n::text("waiting.rest.title").into(), i18n::format("waiting.rest.about", &[&grouped(work.kept())]), count],
        }
    };
    if now.begins {
        line(&mut page, 8.2, 2.6, &title, 1.9, How::of(TEXT).bold());
        page.shape([MARGIN, 11.6], [ROOM, 0.6], Shape::Progress(1.0));
        return page;
    }
    let figure = if looks { grouped(work.looked) } else { format!("{} %", (part * 100.0) as u32) };
    line(&mut page, 4.1, 3.4, &figure, 2.9, How::of(TEXT).bold());
    line(&mut page, 7.7, 1.9, &title, 1.3, How::of(TEXT).bold());
    page.words([MARGIN, 9.7], [ROOM, 2.7], about, How::of(QUIET).em(0.92).wrap());
    if looks {
        // (Beside the number, on the same line.)
        let x = MARGIN + 2.9 * super::paint::width(&figure, true) + 0.4;
        page.words([x, 5.6], [MARGIN + ROOM - x, 1.5], count, How::of(QUIET));
    } else {
        page.shape([MARGIN, 12.85], [ROOM, 0.6], Shape::Progress(part));
        page.words([MARGIN, 13.75], [ROOM * 0.6, 1.4], count, How::of(TEXT).em(0.92));
        page.words([MARGIN + ROOM * 0.4, 13.75], [ROOM * 0.6, 1.4], how_long(work.left), How::of(QUIET).em(0.92).at(Side::Right));
    }
    let [[x, y], [w, h]] = BUTTON;
    if over == Spot::Button {
        // (The pointer is over it: a ring of the accent around it.)
        page.shape([x - 0.19, y - 0.19], [w + 0.38, h + 0.38], Shape::Round(0.8, ACCENT, 1.0));
    }
    page.shape(BUTTON[0], BUTTON[1], Shape::First);
    page.words([x + 0.6, y], [w - 1.2, h], i18n::text("preload.play_now"), How::of(INK).bold().at(Side::Middle));
    page.words([x + w + 1.1, y - 0.35], [ROOM - w - 1.1, 3.3], i18n::text("preload.play_now_description"), How::of(FAINT).em(0.8).wrap());
    page
}

/// A number with a comma before each three figures.
fn grouped(n: u32) -> String {
    super::f1::grouped(n.into())
}

/// How long the rest takes, as it was worked out; nothing while that is not known.
fn how_long(left: Option<Duration>) -> String {
    match left.map(|l| l.as_secs().div_ceil(60)) {
        None => String::new(),
        Some(0 | 1) => i18n::text("preload.progress.minute_left").into(),
        Some(minutes) => i18n::format("preload.progress.minutes_left", &[&minutes]),
    }
}

/// What of it a place in the window belongs to.
fn spot(at: [f32; 2], em: f32, begins: bool) -> Spot {
    let on = |[[x, y], [w, h]]: [[f32; 2]; 2]| at[0] >= x * em && at[0] < (x + w) * em && at[1] >= y * em && at[1] < (y + h) * em;
    if on(CLOSE) {
        Spot::Close
    } else if on(BUTTON) && !begins {
        Spot::Button
    } else {
        Spot::None
    }
}

// ---- The window --------------------------------------------------------------------------------------------------------------------------

pub(super) fn em(window: HWND) -> f32 {
    // SAFETY: a plain question.
    EM * unsafe { GetDpiForWindow(window) }.max(96) as f32 / 96.0
}

fn make() -> Option<HWND> {
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    // (Nothing looks for the window by its class. Its name is the game's own window's, which comes after it.)
    let (class, name) = (wide("mars-waiting"), wide("Mars"));
    // SAFETY: plain creations, with texts that have an end; the window belongs to this thread.
    unsafe {
        let module = GetModuleHandleW(null());
        let of = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: module,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        // (It may be there from the last time.)
        RegisterClassExW(&of);
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut screen: MONITORINFO = std::mem::zeroed();
        screen.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(monitor, &mut screen);
        let r = screen.rcWork;
        let (more, style) = (WS_EX_LAYERED | WS_EX_APPWINDOW, WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX);
        // (How large everything is shown is the screen's: the window is there first, and then as large as that makes it.)
        let window = CreateWindowExW(more, class.as_ptr(), name.as_ptr(), style, r.left, r.top, 1, 1, null_mut(), null_mut(), module, null());
        if window.is_null() {
            return None;
        }
        let size = SIZE_OF.map(|n| (n * em(window)).ceil() as i32);
        let at = [(r.left + r.right - size[0]) / 2, (r.top + r.bottom - size[1]) / 2];
        // (A test's window keeps out of the way of whoever works at this PC: left of the first screen, and not in front.)
        let at = if cfg!(test) { [-960 - size[0] / 2, at[1]] } else { at };
        SetWindowPos(window, null_mut(), at[0], at[1], 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        WINDOW.store(window as isize, Release);
        crate::system::iconed(window);
        show(window);
        ShowWindow(window, if cfg!(test) { SW_SHOWNOACTIVATE } else { SW_SHOW });
        if !cfg!(test) {
            SetForegroundWindow(window);
        }
        Some(window)
    }
}

/// Paints it, and makes it as large as that is.
fn show(window: HWND) {
    STALE.store(false, Release);
    let is = now().0;
    let over = [Spot::None, Spot::Button, Spot::Close][usize::from(OVER.load(Acquire).min(2))];
    put(window, &page(&is, over), em(window));
}

/// Paints a page into a layered window of this thread.
pub(super) fn put(window: HWND, page: &Page, em: f32) {
    let painted = paint(page, em);
    let there = painted.and_then(|(size, texels)| {
        let mut canvas = Canvas::new(size.map(|n| n as usize))?;
        canvas.texels().copy_from_slice(&texels);
        Ok((size, canvas))
    });
    let Ok((size, canvas)) = there else { return };
    let size = SIZE { cx: size[0] as i32, cy: size[1] as i32 };
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    // SAFETY: a window of this thread and a picture as large as is said.
    unsafe { UpdateLayeredWindow(window, null_mut(), null(), &size, canvas.dc(), &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA) };
}

/// The pointer is over something else.
fn over_is(window: HWND, spot: Spot) {
    if OVER.swap(spot as u8, Release) != spot as u8 {
        show(window);
    }
}

fn wants(what: Wish) {
    WISH.store(what as u8, Release);
}

extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    const STILL_DOWN: isize = 1 << 30;
    let place = |lparam: LPARAM| POINT { x: i32::from(lparam as i16), y: i32::from((lparam >> 16) as i16) };
    let on = |at: POINT| spot([at.x as f32, at.y as f32], em(window), now().0.begins);
    match message {
        NEW => show(window),
        // SAFETY: this thread's window.
        GOES => _ = unsafe { DestroyWindow(window) },
        WM_DESTROY => {
            WINDOW.store(0, Release);
            // SAFETY: a plain call: this thread is done.
            unsafe { PostQuitMessage(0) };
        }
        WM_CLOSE => {
            wants(Wish::End);
            // (What is begun comes to its end first; nobody has to look at that.)
            // SAFETY: this thread's window.
            unsafe { ShowWindow(window, SW_HIDE) };
        }
        // Everywhere but where one can press it is held like by its title.
        WM_NCHITTEST => {
            let mut at = place(lparam);
            // SAFETY: a plain conversion.
            unsafe { ScreenToClient(window, &mut at) };
            return if on(at) == Spot::None { HTCAPTION } else { HTCLIENT } as LRESULT;
        }
        WM_MOUSEMOVE => {
            let mut leaves = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: window, dwHoverTime: 0 };
            // SAFETY: a plain request.
            unsafe { TrackMouseEvent(&mut leaves) };
            over_is(window, on(place(lparam)));
        }
        WM_MOUSELEAVE => over_is(window, Spot::None),
        WM_LBUTTONDOWN => DOWN.store(on(place(lparam)) as u8, Release),
        WM_LBUTTONUP => {
            let was = DOWN.swap(Spot::None as u8, Release);
            match on(place(lparam)) {
                Spot::Button if was == Spot::Button as u8 => wants(Wish::GoOn),
                // SAFETY: a message for this thread's window.
                Spot::Close if was == Spot::Close as u8 => _ = unsafe { PostMessageW(window, WM_CLOSE, 0, 0) },
                _ => {}
            }
        }
        WM_KEYDOWN if lparam & STILL_DOWN == 0 && [VK_RETURN, VK_SPACE].contains(&(wparam as u16)) && !now().0.begins => wants(Wish::GoOn),
        WM_DPICHANGED if lparam != 0 => {
            // SAFETY: Windows sends the place it proposes along.
            let r = unsafe { *(lparam as *const RECT) };
            // SAFETY: this thread's window.
            unsafe { SetWindowPos(window, null_mut(), r.left, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
            show(window);
        }
        // SAFETY: as Windows gave them.
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_how_far_it_is_and_how_long_it_takes() {
        // (The words are the languages' files': read here as English has them, whatever this PC speaks.)
        let words = |now: &Now| i18n::in_english(|| page(now, Spot::None).text().join("|"));
        let half = Work { looked: 83_559, missing: 83_100, made: 41_200, part: 0.439, left: Some(Duration::from_secs(341)) };
        let is = Now { work: half, begins: false };
        let text = words(&is);
        // Nothing worth mentioning is there from before.
        for part in ["MARS", "43 %", "Building shaders for the first time", "41,200 of 83,100", "about 6 min left", "Play now"] {
            assert!(text.contains(part), "{part}: {text}");
        }
        assert!(!text.contains("preload."), "{text}");
        let long = |s| i18n::in_english(|| how_long(Some(Duration::from_secs(s))));
        assert_eq!([long(0), long(59), long(60), long(61)], ["about a minute left", "about a minute left", "about a minute left", "about 2 min left"]);
        assert_eq!(how_long(None), "", "nothing is said of it before it is known");
        // Most of them are there: it says how many stay, and that the rest is made.
        let text = words(&Now { work: Work { missing: 3_559, made: 12, ..half }, begins: false });
        assert!(text.contains("Building the missing shaders") && text.contains("80,000") && text.contains("12 of 3,559") && !text.contains("first time"), "{text}");
        // It is not known yet whether any is missing: nothing is said of making, or of a part of it.
        let looks = Work { looked: 8_123, ..Work::NONE };
        let text = words(&Now { work: looks, begins: false });
        assert!(text.contains("Checking saved shaders") && text.contains("8,123") && !text.contains('%') && !text.contains("Building"), "{text}");
        assert_eq!([looks, half, Work { missing: 3_559, ..half }].map(|w| w.stage()), [Stage::Looks, Stage::First, Stage::Rest]);
        // Nothing to press when the game starts, and everything is done.
        let text = words(&Now { begins: true, ..is });
        assert!(text.contains("Launching game") && !text.contains("Play now") && !text.contains('%'), "{text}");
        // The bar and the planet are as far as the work is, and full once the game starts.
        let lit = |now: &Now| page(now, Spot::None).marks.iter().find_map(|m| if let super::super::page::Mark::Shape { shape: Shape::Planet(part), .. } = m { Some(*part) } else { None });
        assert_eq!((lit(&is), lit(&Now { begins: true, ..is })), (Some(0.439), Some(1.0)));
        let bar = |now: &Now| page(now, Spot::None).marks.iter().find_map(|m| if let super::super::page::Mark::Shape { shape: Shape::Progress(part), .. } = m { Some(*part) } else { None });
        assert_eq!((bar(&is), bar(&Now { begins: true, ..is })), (Some(0.439), Some(1.0)));
    }

    /// Every language's words have room where they stand: a line, or so many (broken between words, a line is seldom full).
    #[test]
    fn nothing_is_cut_in_any_language() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../locales");
        let (button, mut cut, mut n) = (BUTTON[1][0], Vec::new(), 0);
        for file in std::fs::read_dir(folder).unwrap().map(|file| file.unwrap().path()) {
            let words = std::fs::read_to_string(&file).unwrap();
            let said = |key: &str| {
                let after = words.split_once(&format!("\"{key}\": \"")).unwrap_or_else(|| panic!("{}: no {key}", file.display())).1;
                after.split_once("\"").unwrap().0.replace("{0}", "888,888").replace("{1}", "888,888")
            };
            let beside = MARGIN + ROOM - (MARGIN + 2.9 * super::super::paint::width("888,888", true) + 0.4);
            for (key, bold, em, room, lines) in [
                ("waiting.looks.title", true, 0.91, ROOM, 1.0),
                ("waiting.first.title", true, 0.91, ROOM, 1.0),
                ("waiting.rest.title", true, 0.91, ROOM, 1.0),
                ("profiles.launching", true, 1.33, ROOM, 1.0),
                ("waiting.looks.about", false, 0.92, ROOM, 2.0),
                ("waiting.first.about", false, 0.92, ROOM, 2.0),
                ("waiting.rest.about", false, 0.92, ROOM, 2.0),
                ("waiting.looks.count", false, 1.0, beside, 1.0),
                ("waiting.count", false, 0.92, ROOM * 0.6, 1.0),
                ("preload.play_now", true, 1.0, button - 1.2, 1.0),
                ("preload.play_now_description", false, 0.8, ROOM - button - 1.1, 3.0),
            ] {
                let (wide, full) = (super::super::paint::width(&said(key), bold) * em, if lines > 1.0 { 0.9 } else { 1.0 });
                if wide > room * lines * full {
                    cut.push(format!("{} {key}: {wide:.1} in {:.1}", file.file_stem().unwrap().display(), room * lines * full));
                }
                n += 1;
            }
        }
        assert!(cut.is_empty() && n == 12 * 11, "{n}\n{}", cut.join("\n"));
    }

    #[test]
    fn one_can_press_the_button_and_the_cross() {
        let at = |x: f32, y: f32| spot([x * 20.0, y * 20.0], 20.0, false);
        let middle = |[[x, y], [w, h]]: [[f32; 2]; 2]| [x + w / 2.0, y + h / 2.0];
        let ([bx, by], [cx, cy]) = (middle(BUTTON), middle(CLOSE));
        assert_eq!((at(bx, by), at(bx, by - 2.0), at(bx + 9.0, by), at(cx, cy), at(20.0, 3.0)), (Spot::Button, Spot::None, Spot::None, Spot::Close, Spot::None));
        assert_eq!(spot([bx * 20.0, by * 20.0], 20.0, true), Spot::None);
    }

    /// (With `SUSPECT_NATIVE_TEST_PICTURES` the window's picture is written there, to be looked at: half done and once the game starts, with the
    /// pointer over nothing and over the button, as on a screen that shows everything as large as it is and on one that shows it twice as
    /// large.)
    #[test]
    fn it_is_painted_in_the_look() {
        let work = Work { looked: 83_559, missing: 83_100, made: 41_200, part: 0.439, left: Some(Duration::from_secs(341)) };
        let half = Now { work, begins: false };
        let ([w, h], texels) = paint(&page(&half, Spot::None), EM).unwrap();
        let at = |x: f32, y: f32| texels[((y * EM) as u32 * w + (x * EM) as u32) as usize];
        assert_eq!([w, h], SIZE_OF.map(|n| (n * EM).ceil() as u32));
        assert!(texels[0] == 0 && at(18.0, 9.0) >> 24 == 255, "it covers what is under it, but for its round corners");
        // The first button is ember with dark words; under the pointer nothing of it moves.
        let [[x, y], [bw, bh]] = BUTTON;
        assert!(at(x + 0.6, y + bh / 2.0) >> 16 & 255 > 190 && at(x + 0.6, y + bh / 2.0) >> 8 & 255 > 100, "{:08x}", at(x + 0.6, y + bh / 2.0));
        let over = paint(&page(&half, Spot::Button), EM).unwrap().1;
        assert_eq!(over[((y + bh / 2.0) * EM) as usize * w as usize + ((x + bw / 2.0) * EM) as usize], at(x + bw / 2.0, y + bh / 2.0));
        assert_ne!(over, texels);
        // It is painted before anything is known too (how long it takes is not said then), and stays as large when the game starts.
        let first = paint(&page(&Now::default(), Spot::None), EM).unwrap().0;
        let last = paint(&page(&Now { begins: true, ..half }, Spot::None), EM).unwrap().0;
        assert!(first == [w, h] && last == [w, h]);
        super::super::paint::tests::pictured(|language, lines, em| {
            let em = em * EM / 16.875;
            let starts = Now { begins: true, ..half };
            let looks = Now { work: Work { looked: 8_123, ..Work::NONE }, begins: false };
            let rest = Now { work: Work { missing: 3_559, made: 2_712, part: 0.781, ..work }, begins: false };
            for (name, now, over) in [("mira", looks, Spot::None), ("falta", rest, Spot::None), ("mitad", half, Spot::None), ("mitad-sobre", half, Spot::Button), ("empieza", starts, Spot::None), ("empieza-cerrar", starts, Spot::Close)] {
                let (size, texels) = paint(&page(&now, over), em).unwrap();
                super::super::paint::tests::picture(&format!("waiting-{name}-{language}-{lines}"), size, &texels, 24);
            }
        });
    }

    /// The window itself, as Windows has it: what is pressed on it is heard, and it goes when it is told to. (It keeps out of the way:
    /// see [`make`].)
    #[test]
    fn the_window_hears_what_is_pressed_and_goes_when_it_is_told_to() {
        assert!(open());
        let window = WINDOW.load(Acquire) as HWND;
        assert!(!window.is_null() && wish() == Wish::Wait);
        at(Work { looked: 100, missing: 100, made: 43, part: 0.43, left: Some(Duration::from_secs(341)) });
        let em = em(window);
        let middle = |[[x, y], [w, h]]: [[f32; 2]; 2]| (((y + h / 2.0) * em) as isize) << 16 | ((x + w / 2.0) * em) as isize;
        // SAFETY: messages for a window of this process; they are answered before this goes on.
        let send = |message, wparam, lparam| unsafe { SendMessageW(window, message, wparam, lparam) };
        // Pressed beside the button and let go on it: that is nothing.
        send(WM_LBUTTONDOWN, 0, 0);
        send(WM_LBUTTONUP, 0, middle(BUTTON));
        assert_eq!(wish(), Wish::Wait);
        send(WM_LBUTTONDOWN, 0, middle(BUTTON));
        send(WM_LBUTTONUP, 0, middle(BUTTON));
        assert_eq!(wish(), Wish::GoOn);
        wants(Wish::Wait);
        // A key that was down before the window came is not for it.
        send(WM_KEYDOWN, usize::from(VK_RETURN), 1 << 30);
        assert_eq!(wish(), Wish::Wait);
        send(WM_CLOSE, 0, 0);
        assert_eq!(wish(), Wish::End);
        // SAFETY: plain questions.
        let there = || unsafe { IsWindow(window) } != 0;
        assert!(there());
        begins();
        over();
        let began = Instant::now();
        while there() && began.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!there() && WINDOW.load(Acquire) == 0);
        // (Nobody is there to hear it.)
        at(Work { part: 0.5, ..Work::NONE });
        over();
    }
}
