//! Mars, the launcher: what a start without arguments shows. A page of ours (`page/`: its look, its words and every setting it has, with the file and the
//! words each is kept in) in a window ([`window`]). Play starts the game in a process of its own (`run <game>`), and this one ends, so that nothing of the
//! page takes memory or time from the game.
//!
//! The page asks in lines of text and is answered by scripts (`MARS.…` in `app.js`):
//! - `set` and a line for each change ([`files::change`]); `play`; `shaders`, `wipe`, `unused`, `tidy` ([`cache`]); `look`, `copy` and a number, `folder` ([`saves`]);
//! - `check` and `get` and a mode of drawing ([`compat`]): whether this PC can do it, and its files.

pub(crate) mod noexcuse;
mod optiscaler_get;
mod cache;
mod files;
mod saves;
mod turn;
mod window;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock, PoisonError};

use anyhow::{Context, Result};
use suspect_hle::{profiles, save_share};

use crate::native::compat::{self, Mode};
use window::Pen;

struct Mars {
    game: PathBuf,
    /// The game's Windows program and its shaders.
    native: PathBuf,
    /// The folders of pipelines: the cache's, and the one the settings name.
    pipelines: Vec<PathBuf>,
    /// The folder of the Vulkan mode's shaders.
    vulkan: PathBuf,
    /// Mars' own folder.
    home: PathBuf,
    files: files::Files,
    /// The saves the page shows, by their place here.
    found: Mutex<Vec<saves::Found>>,
}

static MARS: OnceLock<Mars> = OnceLock::new();
/// Settings on their way to the disk, and a start of the game behind them.
static WORKS: turn::InTurn = turn::InTurn::new();
/// The title's data folder, for the backup of a save that another replaces (`save_share`'s own place for it).
const BACKUPS: &str = "save-backups";
const RUNS: &str = "The game is running. Close it first.";

/// Shows the launcher until it is closed, or has started the game. `Err`: it cannot be shown here.
pub(crate) fn show(game: &Path) -> Result<()> {
    let config = suspect_core::Config::load()?;
    let home = suspect_core::folders::home().context("no folder for Mars")?;
    let beside = std::env::current_exe()?.parent().context("this program's folder")?.to_owned();
    let native = beside.join("native");
    let data = config.data_dir.join(saves::TITLE);
    let mut pipelines = vec![config.cache_dir.join("pipelines")];
    pipelines.extend(crate::title::pipelines_for(Some(game)).ok().filter(|named| !pipelines.contains(named)));
    // (Where the game looks for it, in its order: `native/`'s `controls_ini.rs`.)
    let named = std::env::var_os("SUSPECT_NATIVE_CONTROLS_INI").filter(|path| !path.is_empty()).map(PathBuf::from);
    let near = [Some(native.as_path()), Some(beside.as_path()), beside.parent()].into_iter().flatten().map(|folder| folder.join("controls.ini"));
    let controls = named.into_iter().chain(near).find(|file| file.is_file()).unwrap_or_else(|| data.join("controls.ini"));
    let files = files::Files { data, controls, truekeys: home.join("truekeys.ini") };
    let own = home.join("launcher");
    let vulkan = compat::shaders(&config.cache_dir);
    let mars = MARS.get_or_init(|| Mars { game: game.to_owned(), native, pipelines, vulkan, home, files, found: Mutex::new(Vec::new()) });

    std::fs::create_dir_all(&own)?;
    if let Some(desktop) = desktop()
        && let Err(why) = shortcut(&std::env::current_exe()?, &desktop, &own.join("shortcut-made"))
    {
        eprintln!("no desktop shortcut: {why:#}");
    }
    let page = own.join("mars.html");
    std::fs::write(&page, whole(&mars.host())).with_context(|| page.display().to_string())?;
    let shown = window::open("Mars", &page, &own.join("web"), hear);
    WORKS.finish();
    shown
}

/// The player's desktop, wherever Windows has it (OneDrive moves it).
fn desktop() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    // SAFETY: a plain query; the path is ours to free.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let folder = path.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(path.0.cast_const().cast()));
        folder
    }
}

/// A shortcut to this program on the desktop, made once: one that was deleted stays deleted, and one of the same
/// name is left as it is. `made`: the file that says it was done.
fn shortcut(exe: &Path, desktop: &Path, made: &Path) -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows_core::{Interface, PCWSTR};
    if made.exists() {
        return Ok(());
    }
    let link = desktop.join("Mars.lnk");
    if !link.exists() {
        let wide = |path: &Path| path.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
        let (target, folder, file) = (wide(exe), wide(exe.parent().context("this program's folder")?), wide(&link));
        // SAFETY: plain COM calls, with texts that end in zero and outlive them.
        unsafe {
            // (The window does this too, later: a second time is no error.)
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            shell.SetPath(PCWSTR(target.as_ptr()))?;
            shell.SetWorkingDirectory(PCWSTR(folder.as_ptr()))?;
            shell.cast::<IPersistFile>()?.Save(PCWSTR(file.as_ptr()), true)?;
        }
    }
    std::fs::write(made, "")?;
    Ok(())
}

/// What the launcher keeps for itself under a key (`mars.ini`). `data`: the title's folder.
pub(crate) fn kept(data: &Path, key: &str) -> Option<String> {
    files::own(data, key)
}

/// The page in one file. `host`: what `app.js` begins with.
fn whole(host: &str) -> String {
    let face = |weight: u32, font: &[u8]| format!("@font-face{{font-family:Mars;font-weight:{weight};src:url(data:font/ttf;base64,{})}}", base64(font));
    let fonts = face(400, include_bytes!("../../../../assets/fonts/Inter-Regular.ttf")) + &face(600, include_bytes!("../../../../assets/fonts/Inter-SemiBold.ttf"));
    include_str!("page/page.html")
        .replace("/*FONT*/", &fonts)
        .replace("/*HOST*/", &format!("window.HOST={host};"))
        .replace("/*GL*/", include_str!("page/gl.js"))
        .replace("/*DATA*/", include_str!("page/data.json"))
        .replace("/*APP*/", include_str!("page/app.js"))
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let n = three.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - three.len()));
        for at in 0..4 {
            out.push(if at > three.len() { '=' } else { char::from(LETTERS[(n >> (18 - 6 * at) & 63) as usize]) });
        }
    }
    out
}

/// A text as a script has it, that cannot end the script it stands in.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '<' | '\u{2028}' | '\u{2029}' => out += &format!("\\u{:04x}", c as u32),
            c if c.is_control() => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}

impl Mars {
    /// What the page begins with. What takes a look at many files, the saves and the shaders, it asks for once it is there.
    fn host(&self) -> String {
        let kept: Vec<String> = self.files.all().iter().map(|(name, value)| format!("{}:{}", quoted(name), quoted(value))).collect();
        let card = card().map_or("null".to_owned(), |(name, maker, mb)| {
            // (`small`: which console "Auto" is on it.)
            format!("{{name:{},maker:{},mb:{mb},small:{}}}", quoted(&name), quoted(maker), crate::profile::small_by_card(mb << 20))
        });
        let players = profiles::load(&self.files.data).len();
        let player = if players > 1 { format!("{players} players") } else { "Main save".to_owned() };
        format!(
            "{{v:{{{}}},card:{card},found:null,cache:null,warm:null,save:{},mouse:{},player:{},modes:{},rage:{{rows:[{}],less:{}}},addons:{{noexcuse:{},optiscaler:{}}},home:{}}}",
            kept.join(","),
            saves::has(&self.files.data),
            self.files.truekeys.is_file(),
            quoted(&player),
            self.modes(),
            crate::native::rage::rows().map(quoted).collect::<Vec<_>>().join(","),
            self.guard().less(None),
            // (Whether the player has put each add-on into its folder.)
            noexcuse::ready(&self.home).is_some(),
            self.home.join("optiscaler").join("OptiScaler.dll").is_file(),
            quoted(&self.home.display().to_string()),
        )
    }

    /// Of each mode that needs files, how many bytes a download of them is; nought: they are there.
    fn modes(&self) -> String {
        let bytes = |mode| if compat::missing(&self.home, mode).is_empty() { 0 } else { compat::get::bytes(mode) };
        format!("{{vulkan:{},warp:{}}}", bytes(Mode::Vulkan), bytes(Mode::Warp))
    }

    fn mode(&self) -> Mode {
        compat::Chosen::read(|key| kept(&self.files.data, key)).mode
    }

    fn shaders(&self) -> u64 {
        cache::size(&self.native, &self.pipelines, &self.vulkan)
    }

    /// Why a mode cannot be played in as this PC is.
    fn check(&self, mode: Mode) -> Result<(), String> {
        let missing = compat::missing(&self.home, mode);
        if !missing.is_empty() {
            return Err(format!("These files are not there yet: {}. Get them in Settings.", missing.join(", ")));
        }
        if mode == Mode::Vulkan { compat::vulkan::ask().map(|_| ()).map_err(|why| format!("{}.", why.trim_end_matches('.'))) } else { Ok(()) }
    }

    /// Downloads a mode's files.
    fn get(&self, mode: Mode) -> Result<(), String> {
        static BUSY: Mutex<()> = Mutex::new(());
        let _one = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
        compat::get::fetch(&self.home, mode).map_err(|e| format!("The files could not be downloaded: {e:#}"))
    }

    /// The other launchers' saves, for the page.
    fn look(&self) -> String {
        *self.found() = saves::find(&saves::places(), &self.files.data);
        self.list()
    }

    fn list(&self) -> String {
        let one = |(id, f): (usize, &saves::Found)| {
            format!("{{id:{id},n:{},p:{},files:{},bytes:{},at:{}}}", quoted(&f.name), quoted(&f.home.display().to_string()), f.files, f.bytes, f.at)
        };
        format!("[{}]", self.found().iter().enumerate().map(one).collect::<Vec<_>>().join(","))
    }

    fn found(&self) -> std::sync::MutexGuard<'_, Vec<saves::Found>> {
        self.found.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn runs(&self) -> bool {
        crate::native::plays(&self.native)
    }

    fn set<'a>(&self, lines: impl Iterator<Item = &'a str>) -> Result<(), String> {
        let changes: Option<Vec<_>> = lines.map(files::change).collect();
        let changes = changes.ok_or("Mars does not know one of these settings.")?;
        if self.runs() {
            // (It writes the same files.)
            return Err(RUNS.into());
        }
        self.files.set(&changes)?;
        if changes.iter().any(files::Change::is_rage) {
            // (All of it is tried again, also what was left out since a start with it failed.)
            self.guard().tries_all().map_err(|e| format!("What Rage Mode leaves out could not be taken back: {e}"))?;
        }
        Ok(())
    }

    fn guard(&self) -> crate::guard::Guard {
        crate::guard::Guard::of(&self.files.data)
    }

    /// Deletes the shaders: how much was freed, or why not.
    fn wipe(&self) -> Result<u64, String> {
        if self.runs() {
            return Err(RUNS.into());
        }
        // (It may be making them behind the last game.)
        crate::native::stop_making(&self.native);
        let freed = cache::delete(&self.native, &self.pipelines, &self.vulkan).map_err(|e| format!("Not everything could be deleted: {e}"))?;
        // (Starts that failed may have done so over these: they are counted anew.)
        self.guard().ended().map_err(|e| format!("The count of failed starts could not be cleared: {e}"))?;
        Ok(freed)
    }

    /// Has `what` look at the shader files nothing uses any more.
    fn with_unused<T>(&self, what: impl FnOnce(&cache::Places) -> T) -> T {
        let windows = std::env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join("D3DSCache"));
        let now = std::time::SystemTime::now();
        what(&cache::Places { native: &self.native, pipelines: &self.pipelines, home: &self.home, windows: windows.as_deref(), now })
    }

    fn unused(&self) -> u64 {
        self.with_unused(|places| cache::unused(places).iter().map(|(_, bytes)| bytes).sum())
    }

    /// Deletes those: how much was freed, or why not.
    fn tidy(&self) -> Result<u64, String> {
        if self.runs() {
            return Err(RUNS.into());
        }
        crate::native::stop_making(&self.native);
        self.with_unused(cache::tidy).map_err(|e| format!("Not everything could be deleted: {e}"))
    }

    /// Takes over a save; ours, if there is one, is zipped first. The other's files stay as they are.
    fn copy(&self, id: usize) -> Result<(), String> {
        if self.runs() {
            return Err(RUNS.into());
        }
        let (from, home) = self.found().get(id).map(|f| (f.data.clone(), f.home.clone())).ok_or("That save is gone.")?;
        let (share, name) = from.parent().zip(from.file_name().and_then(|n| n.to_str())).ok_or("That is no folder of saves.")?;
        let own = &self.files.data;
        save_share::stage(own, share, name)
            .and_then(|()| save_share::apply(own, &own.join(BACKUPS), &save_share::stamp()))
            .map_err(|e| format!("Not copied: {e}"))?;
        // (Without the shaders the first start makes them itself, which only takes longer.)
        if let Some(pipelines) = self.pipelines.first()
            && let Err(e) = cache::take_over(&home, pipelines)
        {
            eprintln!("the shaders of {} were not taken over: {e}", home.display());
        }
        Ok(())
    }

    fn play(&self) -> Result<(), String> {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        if self.runs() {
            return Err("The game is running already.".into());
        }
        let start = || {
            let mut game = std::process::Command::new(std::env::current_exe()?);
            // (It has nobody to read from or write to: its words go to the play log.)
            game.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            game.arg("run").arg(&self.game).arg("--execute").creation_flags(CREATE_NO_WINDOW).spawn()
        };
        start().map(|_| ()).map_err(|e| format!("The game could not be started: {e}"))
    }
}

/// What the page says, on the window's thread.
fn hear(text: &str) {
    let (Some(mars), pen) = (MARS.get(), Pen::here()) else { return };
    let mut lines = text.lines();
    let what = lines.next().unwrap_or_default();
    // What takes time is done beside the window.
    let beside = |work: Box<dyn FnOnce() -> String + Send>| drop(std::thread::spawn(move || pen.run(work())));
    match what {
        "set" => {
            let lines: Vec<String> = lines.map(str::to_owned).collect();
            WORKS.then(move || {
                if let Err(why) = mars.set(lines.iter().map(String::as_str)) {
                    pen.run(format!("MARS.saved({})", quoted(&why)));
                }
            });
        }
        "play" => WORKS.then(move || {
            let mode = mars.mode();
            // (What the start would stop at is said here, where it can be changed.)
            match mars.check(mode).map_err(|why| (mode, why)).and_then(|()| mars.play().map_err(|why| (Mode::Native, why))) {
                Ok(()) => pen.close(),
                Err((mode, why)) => pen.run(format!("MARS.play({},{})", quoted(&why), quoted(mode.name()))),
            }
        }),
        "shaders" => beside(Box::new(|| {
            let warm = crate::native::warm(&mars.game, &mars.native).map_or("null".to_owned(), |warm| quoted(warm.name()));
            format!("MARS.shaders({},{warm})", mars.shaders())
        })),
        "card" => beside(Box::new(|| format!("MARS.card({})", crate::native::no_card(&mars.native).map_or("null".into(), |why| quoted(&why))))),
        "check" | "get" => {
            let Some(mode) = lines.next().and_then(Mode::of).filter(|mode| *mode != Mode::Native) else { return };
            let get = what == "get";
            beside(Box::new(move || {
                let why = if get { mars.get(mode) } else { mars.check(mode) }.map_or_else(|why| quoted(&why), |()| "null".into());
                format!("MARS.{}({},{why},{})", if get { "got" } else { "checked" }, quoted(mode.name()), mars.modes())
            }));
        }
        "wipe" => beside(Box::new(|| {
            let (freed, why) = mars.wipe().map_or_else(|why| (0, quoted(&why)), |freed| (freed, "null".into()));
            format!("MARS.wiped({freed},{},{why})", mars.shaders())
        })),
        "unused" => beside(Box::new(|| format!("MARS.unused({})", mars.unused()))),
        "tidy" => beside(Box::new(|| {
            let (freed, why) = mars.tidy().map_or_else(|why| (0, quoted(&why)), |freed| (freed, "null".into()));
            format!("MARS.tidied({freed},{},{why})", mars.unused())
        })),
        "look" => beside(Box::new(|| format!("MARS.found({})", mars.look()))),
        // Their licences do not let Mars carry them: the person says Yes and gets them from their makers. The addresses are fixed, not the page's.
        "addon" => match lines.next() {
            Some("noexcuse") => beside(Box::new(move || match noexcuse::get(&mars.home) {
                Ok(()) => format!("MARS.added({},null)", quoted("noexcuse")),
                Err(e) => format!("MARS.added({},{})", quoted("noexcuse"), quoted(&format!("NoExcuse-FG was not set up: {e:#}"))),
            })),
            Some("optiscaler") => beside(Box::new(move || match optiscaler_get::get(&mars.home) {
                Ok(()) => format!("MARS.added({},null)", quoted("optiscaler")),
                Err(e) => format!("MARS.added({},{})", quoted("optiscaler"), quoted(&format!("OptiScaler was not set up: {e:#}"))),
            })),
            _ => {}
        },
        "copy" => {
            let Some(id) = lines.next().and_then(|id| id.parse::<usize>().ok()) else { return };
            beside(Box::new(move || format!("MARS.copied({id},{})", mars.copy(id).map_or_else(|why| quoted(&why), |()| "null".into()))));
        }
        "folder" => {
            let Some(folder) = pick(pen) else { return };
            pen.run(match saves::picked(&folder) {
                Some(found) => {
                    let mut all = mars.found();
                    all.retain(|f| f.data != found.data);
                    all.insert(0, found);
                    drop(all);
                    format!("MARS.found({})", mars.list())
                }
                None => format!("MARS.say({})", quoted("There are no saves in that folder")),
            });
        }
        _ => {}
    }
}

/// Windows' own window for a folder. `None`: none was picked.
fn pick(pen: Pen) -> Option<PathBuf> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
    use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
    // SAFETY: calls on the window's thread, which has COM; the path is ours to free.
    unsafe {
        let ask: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        ask.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        ask.Show(Some(pen.window())).ok()?;
        let path = ask.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let folder = path.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(path.0.cast_const().cast()));
        folder
    }
}

/// The card games get: its name, whose it is, and its memory in MB.
fn card() -> Option<(String, &'static str, u64)> {
    use windows::Win32::Graphics::Dxgi::*;
    // SAFETY: plain creations and queries.
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
        let all = (0..).map_while(|i| factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(i, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE).ok());
        let real = |said: &DXGI_ADAPTER_DESC1| said.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0;
        let said = all.filter_map(|card| card.GetDesc1().ok()).find(real)?;
        let maker = match said.VendorId {
            0x1002 => "AMD",
            0x10de => "NVIDIA",
            0x8086 => "Intel",
            _ => "",
        };
        let name = String::from_utf16_lossy(&said.Description).trim_end_matches('\0').trim().to_owned();
        Some((name, maker, said.DedicatedVideoMemory as u64 >> 20))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_stays_a_text_in_the_page() {
        assert_eq!(quoted("a\"b\\c\n</script>"), r#""a\"b\\c\u000a\u003c/script>""#);
        assert_eq!(["", "f", "fo", "foo", "foob"].map(|t| base64(t.as_bytes())), ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]);
    }

    #[test]
    fn the_page_is_whole() {
        let page = whole("{v:{}}");
        for left in ["/*FONT*/", "/*HOST*/", "/*GL*/", "/*DATA*/", "/*APP*/"] {
            assert!(!page.contains(left), "{left}");
        }
        assert!(page.contains("window.HOST={v:{}};") && page.trim_end().ends_with("</html>"));
    }

    /// Looking for saves and adding up thousands of shaders held the window back for as long as the disk took.
    #[test]
    fn the_page_is_there_before_the_disk_is_searched_and_asks_for_the_rest() {
        let root = std::env::temp_dir().join(format!("mars-page-{}", std::process::id()));
        let (native, data) = (root.join("native"), root.join("data"));
        std::fs::create_dir_all(&native).unwrap();
        std::fs::write(native.join("render.pack"), b"123").unwrap();
        let files = files::Files { data: data.clone(), controls: data.join("controls.ini"), truekeys: root.join("truekeys.ini") };
        let mars = Mars { game: root.join("game"), native, pipelines: vec![root.join("pipelines")], vulkan: root.join("vulkan"), home: root.clone(), files, found: Mutex::default() };
        let host = mars.host();
        let bytes = mars.shaders();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(host.contains("found:null,cache:null,warm:null,save:false"), "{host}");
        assert_eq!(bytes, 3);
        for asked in ["tell('look')", "tell('shaders')", "tell('unused')", "tell('card')"] {
            assert!(include_str!("page/app.js").contains(asked), "{asked}");
        }
    }

    /// What failed starts were counted for may have been in the shaders: without them it is counted anew.
    #[test]
    fn deleted_shaders_take_the_count_of_failed_starts_with_them() {
        let root = std::env::temp_dir().join(format!("mars-wipe-{}", std::process::id()));
        let data = root.join("data");
        let files = files::Files { data: data.clone(), controls: data.join("controls.ini"), truekeys: root.join("truekeys.ini") };
        let mars = Mars { game: root.join("game"), native: root.join("native"), pipelines: Vec::new(), vulkan: root.join("vulkan"), home: root.clone(), files, found: Mutex::default() };
        std::fs::create_dir_all(&data).unwrap();
        mars.guard().begins().unwrap();
        mars.guard().begins().unwrap();
        let before = mars.guard().failed();
        let wiped = mars.wipe();
        let after = mars.guard().failed();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!((before, wiped, after), (2, Ok(0), 0));
    }

    #[test]
    fn a_changed_row_of_rage_mode_has_all_of_it_tried_again() {
        let root = std::env::temp_dir().join(format!("mars-rage-{}", std::process::id()));
        let data = root.join("data");
        let files = files::Files { data: data.clone(), controls: data.join("controls.ini"), truekeys: root.join("truekeys.ini") };
        let mars = Mars { game: root.join("game"), native: root.join("native"), pipelines: Vec::new(), vulkan: root.join("vulkan"), home: root.clone(), files, found: Mutex::default() };
        mars.guard().leaves_out(2, "a card 1.2").unwrap();
        let host = mars.host();
        mars.set(["p:rage_mode=1", "m:card_budget=8192"].into_iter().skip(1)).unwrap();
        let after_another = mars.guard().less(None);
        mars.set(["p:rage_queue=2"].into_iter()).unwrap();
        let after_its_own = mars.guard().less(None);
        std::fs::remove_dir_all(&root).unwrap();
        assert!(host.contains(r#"rage:{rows:["rage_cores","rage_queue","rage_copies","rage_reserve","rage_room","rage_priority"],less:2}"#), "{host}");
        assert_eq!([after_another, after_its_own], [2, 0]);
        // Each part has its row in the page, and the page knows no other.
        let data = include_str!("page/data.json");
        assert!(crate::native::rage::rows().all(|row| data.contains(&format!("\"k\":\"{row}\""))));
        assert_eq!(data.matches("\"on\":\"rage_mode\"").count(), crate::native::rage::rows().count());
    }

    /// Every file and word the page can write is one [`files::change`] takes, and those of `settings.ini` are in the game's own table.
    #[test]
    fn what_the_page_can_write_is_taken() {
        let games = include_str!("../../../../native/crates/suspect-game/src/settings.rs");
        let text = |line: &'static str, name: &str| line.split_once(&format!("\"{name}\":")).map(|(_, rest)| rest);
        let mut seen = 0;
        for line in include_str!("page/data.json").lines() {
            let Some((name, words)) = text(line, "s").zip(text(line, "v")) else { continue };
            let name = name.trim_start_matches('"').split('"').next().unwrap();
            let words = words.trim_start_matches('[').split(']').next().unwrap().trim_matches('"').split("\",\"");
            // (What the table says of the key, if it lists its choices there.)
            let key = &name[2..];
            let entry = games.split_once(&format!("key: \"{key}\",")).or_else(|| games.split_once(&format!("\"{key}\"")));
            let its = entry.map(|(_, rest)| rest.split("When::").next().unwrap());
            assert!(its.is_some() || !name.starts_with(['s', 'u']), "{name}");
            let listed = its.filter(|its| name.starts_with(['s', 'u']) && its.contains("choices: &["));
            for word in words {
                assert!(files::change(&format!("{name}={word}")).is_some(), "{name}={word}");
                assert!(word == "default" || listed.is_none_or(|its| its.contains(&format!("\"{word}\""))), "{name}={word}");
            }
            seen += 1;
        }
        assert!(seen > 150, "{seen}");
    }
}

#[cfg(test)]
mod shortcut_tests {
    #[test]
    fn a_desktop_shortcut_is_made_once() {
        let folder = std::env::temp_dir().join(format!("mars-shortcut-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (exe, made, link) = (std::env::current_exe().unwrap(), folder.join("made"), folder.join("Mars.lnk"));
        super::shortcut(&exe, &folder, &made).unwrap();
        assert!(link.is_file() && made.is_file());
        std::fs::remove_file(&link).unwrap();
        super::shortcut(&exe, &folder, &made).unwrap();
        assert!(!link.exists(), "one that was deleted stays deleted");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
