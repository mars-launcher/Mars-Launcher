//! The launcher's window: a page of ours in WebView2, the web view that comes with Windows 11 (and with Edge on Windows 10).
//!
//! Its runtime is started through its own library (`EmbeddedBrowserWebView.dll`), as Microsoft's small loader does, so that no loader has to be
//! handed out. Of its interfaces only what is called here has its real name; the others hold their place in the table (`WebView2.h`, whose order never
//! changes).

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use windows::core::{BOOL, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, PWSTR, implement, interface};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, UpdateWindow};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LOAD_WITH_ALTERED_SEARCH_PATH, LoadLibraryExW};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetDpiForWindow, SetThreadDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::*;

#[interface("b96d755e-0319-4e92-a296-23436f46a1fc")]
unsafe trait Environment: IUnknown {
    unsafe fn make(&self, window: HWND, done: *mut c_void) -> HRESULT;
}

#[interface("4d00c0d1-9434-4eb6-8078-8697a560334f")]
unsafe trait Controller: IUnknown {
    unsafe fn _3(&self) -> HRESULT;
    unsafe fn show(&self, on: BOOL) -> HRESULT;
    unsafe fn _5(&self) -> HRESULT;
    unsafe fn place(&self, at: RECT) -> HRESULT;
    unsafe fn _7(&self) -> HRESULT;
    unsafe fn _8(&self) -> HRESULT;
    unsafe fn _9(&self) -> HRESULT;
    unsafe fn _10(&self) -> HRESULT;
    unsafe fn _11(&self) -> HRESULT;
    unsafe fn focus(&self, why: i32) -> HRESULT;
    unsafe fn _13(&self) -> HRESULT;
    unsafe fn _14(&self) -> HRESULT;
    unsafe fn _15(&self) -> HRESULT;
    unsafe fn _16(&self) -> HRESULT;
    unsafe fn _17(&self) -> HRESULT;
    unsafe fn _18(&self) -> HRESULT;
    unsafe fn _19(&self) -> HRESULT;
    unsafe fn _20(&self) -> HRESULT;
    unsafe fn _21(&self) -> HRESULT;
    unsafe fn _22(&self) -> HRESULT;
    unsafe fn moved(&self) -> HRESULT;
    unsafe fn close(&self) -> HRESULT;
    unsafe fn view(&self, view: *mut *mut c_void) -> HRESULT;
}

#[interface("76eceacb-0462-4d94-ac83-423a6793775e")]
unsafe trait View: IUnknown {
    unsafe fn settings(&self, settings: *mut *mut c_void) -> HRESULT;
    unsafe fn _4(&self) -> HRESULT;
    unsafe fn go(&self, to: PCWSTR) -> HRESULT;
    unsafe fn _6(&self) -> HRESULT;
    unsafe fn _7(&self) -> HRESULT;
    unsafe fn _8(&self) -> HRESULT;
    unsafe fn _9(&self) -> HRESULT;
    unsafe fn _10(&self) -> HRESULT;
    unsafe fn _11(&self) -> HRESULT;
    unsafe fn _12(&self) -> HRESULT;
    unsafe fn _13(&self) -> HRESULT;
    unsafe fn _14(&self) -> HRESULT;
    unsafe fn _15(&self) -> HRESULT;
    unsafe fn _16(&self) -> HRESULT;
    unsafe fn _17(&self) -> HRESULT;
    unsafe fn _18(&self) -> HRESULT;
    unsafe fn _19(&self) -> HRESULT;
    unsafe fn _20(&self) -> HRESULT;
    unsafe fn _21(&self) -> HRESULT;
    unsafe fn _22(&self) -> HRESULT;
    unsafe fn _23(&self) -> HRESULT;
    unsafe fn _24(&self) -> HRESULT;
    unsafe fn _25(&self) -> HRESULT;
    unsafe fn _26(&self) -> HRESULT;
    unsafe fn _27(&self) -> HRESULT;
    unsafe fn _28(&self) -> HRESULT;
    unsafe fn run(&self, script: PCWSTR, done: *mut c_void) -> HRESULT;
    unsafe fn _30(&self) -> HRESULT;
    unsafe fn _31(&self) -> HRESULT;
    unsafe fn _32(&self) -> HRESULT;
    unsafe fn _33(&self) -> HRESULT;
    unsafe fn hear(&self, handler: *mut c_void, token: *mut i64) -> HRESULT;
}

#[interface("e562e4f0-d7fa-43ac-8d71-c05150499f00")]
unsafe trait Settings: IUnknown {
    unsafe fn _3(&self) -> HRESULT;
    unsafe fn _4(&self) -> HRESULT;
    unsafe fn _5(&self) -> HRESULT;
    unsafe fn _6(&self) -> HRESULT;
    unsafe fn _7(&self) -> HRESULT;
    unsafe fn _8(&self) -> HRESULT;
    unsafe fn _9(&self) -> HRESULT;
    unsafe fn status_bar(&self, on: BOOL) -> HRESULT;
    unsafe fn _11(&self) -> HRESULT;
    unsafe fn tools(&self, on: BOOL) -> HRESULT;
    unsafe fn _13(&self) -> HRESULT;
    unsafe fn menus(&self, on: BOOL) -> HRESULT;
    unsafe fn _15(&self) -> HRESULT;
    unsafe fn _16(&self) -> HRESULT;
    unsafe fn _17(&self) -> HRESULT;
    unsafe fn zoom(&self, on: BOOL) -> HRESULT;
}

#[interface("0f99a40c-e962-4207-9e92-e3d542eff849")]
unsafe trait Message: IUnknown {
    unsafe fn from(&self, page: *mut PWSTR) -> HRESULT;
    unsafe fn _4(&self) -> HRESULT;
    unsafe fn text(&self, text: *mut PWSTR) -> HRESULT;
}

#[interface("4e8a3389-c9d8-4bd2-b6b5-124fee6cc14d")]
unsafe trait HasEnvironment: IUnknown {
    unsafe fn came(&self, code: HRESULT, it: *mut c_void) -> HRESULT;
}

#[interface("6c4819f3-c9b7-4260-8127-c9f5bde7f68c")]
unsafe trait HasController: IUnknown {
    unsafe fn came(&self, code: HRESULT, it: *mut c_void) -> HRESULT;
}

#[interface("57213f19-00e6-49fa-8e07-898ea01ecbd2")]
unsafe trait Heard: IUnknown {
    unsafe fn heard(&self, view: *mut c_void, message: *mut c_void) -> HRESULT;
}

/// What the web view says, one after the other, until the page is there.
#[implement(HasEnvironment, HasController, Heard)]
struct Listener;

impl HasEnvironment_Impl for Listener_Impl {
    unsafe fn came(&self, code: HRESULT, it: *mut c_void) -> HRESULT {
        // SAFETY: an environment, if there is one, that lives through this call.
        step((|| unsafe {
            code.ok()?;
            let environment = Environment::from_raw_borrowed(&it).context("no environment")?;
            let done: HasController = Listener.into();
            environment.make(window(), done.as_raw()).ok().context("making the web view")
        })())
    }
}

impl HasController_Impl for Listener_Impl {
    unsafe fn came(&self, code: HRESULT, it: *mut c_void) -> HRESULT {
        // SAFETY: a controller, if there is one, that lives through this call; its view and settings are given to us with a count of their own.
        step((|| unsafe {
            code.ok()?;
            let controller = Controller::from_raw_borrowed(&it).context("no controller")?.clone();
            let mut view = std::ptr::null_mut();
            controller.view(&mut view).ok()?;
            let view = View::from_raw(view);
            let mut settings = std::ptr::null_mut();
            view.settings(&mut settings).ok()?;
            let settings = Settings::from_raw(settings);
            for turned_off in [settings.status_bar(false.into()), settings.tools(false.into()), settings.menus(false.into()), settings.zoom(false.into())] {
                turned_off.ok()?;
            }
            // (Until the page is there: it would be white.)
            controller.show(false.into()).ok()?;
            controller.place(inside(window())).ok()?;
            let ears: Heard = Listener.into();
            view.hear(ears.as_raw(), &mut 0).ok()?;
            let to = STATE.with_borrow_mut(|state| {
                let state = state.as_mut().expect("a window");
                (state.controller, state.view) = (Some(controller), Some(view.clone()));
                HSTRING::from(&state.address)
            });
            view.go(PCWSTR(to.as_ptr())).ok().context("opening the page")
        })())
    }
}

impl Heard_Impl for Listener_Impl {
    unsafe fn heard(&self, _: *mut c_void, message: *mut c_void) -> HRESULT {
        // SAFETY: a message that lives through this call; its texts are ours to free.
        let said = unsafe {
            Message::from_raw_borrowed(&message).and_then(|message| {
                let (mut from, mut text) = (PWSTR::null(), PWSTR::null());
                let _ = message.from(&mut from);
                let _ = message.text(&mut text);
                Some((taken(from)?, taken(text)?))
            })
        };
        let Some((from, text)) = said else { return HRESULT(0) };
        // (Another page, should one ever come here, has nothing to say.)
        if !STATE.with_borrow(|state| state.as_ref().is_some_and(|state| from.split('#').next().is_some_and(|from| from.eq_ignore_ascii_case(&state.address)))) {
            return HRESULT(0);
        }
        if text == "ready" {
            show(true);
        } else if let Some(hear) = STATE.with_borrow(|state| state.as_ref().map(|state| state.hear)) {
            hear(&text);
        }
        HRESULT(0)
    }
}

struct State {
    window: HWND,
    address: String,
    hear: fn(&str),
    controller: Option<Controller>,
    view: Option<View>,
    /// Why it did not come to a page.
    failed: Option<anyhow::Error>,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// A script for the page, from any thread.
const SAY: u32 = WM_APP + 1;

/// The window, for [`Pen`].
#[derive(Clone, Copy)]
pub(super) struct Pen(isize);

impl Pen {
    pub(super) fn here() -> Pen {
        Pen(window().0 as isize)
    }

    pub(super) fn window(self) -> HWND {
        HWND(self.0 as *mut c_void)
    }

    /// Runs a script in the page.
    pub(super) fn run(self, script: String) {
        let script = Box::into_raw(Box::new(script));
        // SAFETY: the window's procedure takes the box; without the window it is taken back here.
        unsafe {
            if PostMessageW(Some(self.window()), SAY, WPARAM(0), LPARAM(script as isize)).is_err() {
                drop(Box::from_raw(script));
            }
        }
    }

    /// Ends the window, and with it [`open`].
    pub(super) fn close(self) {
        // SAFETY: a message.
        let _ = unsafe { PostMessageW(Some(self.window()), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

fn window() -> HWND {
    STATE.with_borrow(|state| state.as_ref().map_or(HWND::default(), |state| state.window))
}

/// # Safety
/// A text the web view gave us to free, or nothing.
unsafe fn taken(text: PWSTR) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // SAFETY: the caller's.
    unsafe {
        let said = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast_const().cast()));
        said
    }
}

/// A step towards the page that failed ends the window.
fn step(came: Result<()>) -> HRESULT {
    if let Err(why) = came {
        STATE.with_borrow_mut(|state| state.as_mut().expect("a window").failed = Some(why));
        Pen::here().close();
    }
    HRESULT(0)
}

fn show(on: bool) {
    let Some(controller) = STATE.with_borrow(|state| state.as_ref()?.controller.clone()) else { return };
    // SAFETY: calls on the thread the controller belongs to.
    unsafe {
        let _ = controller.show(on.into());
        if on {
            let _ = controller.focus(0);
        }
    }
}

fn inside(window: HWND) -> RECT {
    let mut at = RECT::default();
    // SAFETY: a structure to fill.
    let _ = unsafe { GetClientRect(window, &mut at) };
    at
}

unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let controller = || STATE.with_borrow(|state| state.as_ref()?.controller.clone());
    // SAFETY: what Windows gives with each message.
    unsafe {
        match message {
            SAY => {
                let script = HSTRING::from(*Box::from_raw(l.0 as *mut String));
                if let Some(view) = STATE.with_borrow(|state| state.as_ref()?.view.clone()) {
                    let _ = view.run(PCWSTR(script.as_ptr()), std::ptr::null_mut());
                }
            }
            WM_SIZE => {
                if let Some(controller) = controller() {
                    // (Nothing is drawn while nobody can see it.)
                    let _ = controller.show((w.0 as u32 != SIZE_MINIMIZED).into());
                    let _ = controller.place(inside(window));
                }
            }
            WM_MOVE => {
                if let Some(controller) = controller() {
                    let _ = controller.moved();
                }
            }
            WM_SETFOCUS => {
                if let Some(controller) = controller() {
                    let _ = controller.focus(0);
                }
            }
            WM_GETMINMAXINFO => {
                let dpi = GetDpiForWindow(window).max(96) as i32;
                (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 660 * dpi / 96, y: 560 * dpi / 96 };
            }
            WM_DPICHANGED => {
                let to = *(l.0 as *const RECT);
                let _ = SetWindowPos(window, None, to.left, to.top, to.right - to.left, to.bottom - to.top, SWP_NOZORDER | SWP_NOACTIVATE);
            }
            WM_DESTROY => {
                if let Some(controller) = STATE.with_borrow_mut(|state| state.as_mut().and_then(|state| (state.controller.take(), state.view.take()).0)) {
                    let _ = controller.close();
                }
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(window, message, w, l),
        }
    }
    LRESULT(0)
}

/// The newest runtime's library: WebView2's own, for all users or this one.
fn runtime() -> Option<PathBuf> {
    let number = |name: &str| name.split('.').map(|n| n.parse::<u32>().ok()).collect::<Option<Vec<_>>>().filter(|n| n.len() == 4);
    let mut all: Vec<(Vec<u32>, PathBuf)> = ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .flat_map(|base| std::fs::read_dir(Path::new(&base).join(r"Microsoft\EdgeWebView\Application")).into_iter().flatten().flatten())
        .filter_map(|e| Some((number(&e.file_name().to_string_lossy())?, e.path().join(r"EBWebView\x64\EmbeddedBrowserWebView.dll"))))
        .filter(|(_, library)| library.is_file())
        .collect();
    all.sort();
    all.pop().map(|(_, library)| library)
}

/// Opens the page `page` (a file) in a window of its own and stays until that is closed. `kept`: a folder for the web view's own files. `hear` gets what the
/// page says. `Err`: there is no web view, or the page did not come.
pub(super) fn open(title: &str, page: &Path, kept: &Path, hear: fn(&str)) -> Result<()> {
    type Begin = unsafe extern "system" fn(bool, i32, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;
    let library = runtime().context("Windows has no WebView2 on this PC")?;
    let address = format!("file:///{}", page.display().to_string().replace('\\', "/").replace('%', "%25").replace(' ', "%20").replace('#', "%23"));
    // SAFETY: a window of this thread's, whose procedure is above, and the web view's one function, as its loader calls it.
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let library = LoadLibraryExW(&HSTRING::from(library.as_path()), None, LOAD_WITH_ALTERED_SEARCH_PATH).context("WebView2's library")?;
        let begin = GetProcAddress(library, windows::core::s!("CreateWebViewEnvironmentWithOptionsInternal")).context("WebView2 begins another way")?;
        let begin: Begin = std::mem::transmute(begin);

        let own: HINSTANCE = GetModuleHandleW(None)?.into();
        let night = COLORREF(0x000B_090B);
        let edge = COLORREF(0x0028_2628);
        let name = windows::core::w!("Mars");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: own,
            // (The program's first icon.)
            hIcon: LoadIconW(Some(own), PCWSTR(1 as *const u16)).unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: CreateSolidBrush(COLORREF(0x0008_0607)),
            lpszClassName: name,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            bail!("no class for a window");
        }
        let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), &mut monitor);
        let (room, dpi) = (monitor.rcWork, GetDpiForSystem().max(96) as i32);
        let (wide, high) = ((1280 * dpi / 96).min(room.right - room.left), (860 * dpi / 96).min(room.bottom - room.top));
        let (left, top) = ((room.left + room.right - wide) / 2, (room.top + room.bottom - high) / 2);
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), name, &HSTRING::from(title), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, left, top, wide, high, None, None, Some(own), None)?;
        for (what, value) in [(DWMWA_USE_IMMERSIVE_DARK_MODE, 1u32), (DWMWA_CAPTION_COLOR, night.0), (DWMWA_BORDER_COLOR, edge.0)] {
            // (An older Windows has its usual bar.)
            let _ = DwmSetWindowAttribute(window, what, (&raw const value).cast(), 4);
        }
        // (Windows 11 rounds the corners; an older Windows squares them.)
        let round = DWMWCP_ROUND.0 as u32;
        let _ = DwmSetWindowAttribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const round).cast(), 4);
        STATE.set(Some(State { window, address, hear, controller: None, view: None, failed: None }));
        let _ = ShowWindow(window, SW_SHOWNORMAL);
        let _ = UpdateWindow(window);

        let kept = HSTRING::from(kept);
        let done: HasEnvironment = Listener.into();
        if let Err(why) = begin(true, 0, PCWSTR(kept.as_ptr()), std::ptr::null_mut(), done.as_raw()).ok() {
            STATE.with_borrow_mut(|state| state.as_mut().expect("a window").failed = Some(anyhow::Error::new(why).context("starting WebView2")));
            Pen::here().close();
        }
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    STATE.take().and_then(|state| state.failed).map_or(Ok(()), Err)
}
