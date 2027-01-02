//! How the game's program gets Direct3D 12, as the launcher's settings say (`mars.ini`, `graphics_mode`): Windows' own (the default), Vulkan (VKD3D-Proton
//! and DXVK in its place) or Microsoft's WARP, which draws on the processor. It is one setting with one value, so two modes are never on at once.
//!
//! Windows looks for a library beside the program first, and the game's program lies in `native\`: that is where a mode's files go, and never into the
//! folder of the game itself. Before every start [`prepare`] takes away what an earlier mode left there and puts down what this one needs. A file under one
//! of these names that is not ours (ReShade's `dxgi.dll`, say) is set aside while a mode needs its place, and comes back after it.
//!
//! WARP needs no library that catches calls: the renderer is ours too, and is told to take that adapter (`native/`'s `render/card.rs`).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

pub(crate) mod get;
pub(crate) mod vulkan;

/// What is kept in `mars.ini`.
const MODE: &str = "graphics_mode";
const VENDOR: &str = "vulkan_vendor";
const DEVICE: &str = "vulkan_device";
/// The maker DXVK names where nobody asks for another: none there is, so that nothing made for one maker's cards is tried.
const NOBODY: &str = "ffff";

/// What the renderer knows WARP by, in the place of a card's number (`native/`'s `render/card.rs`).
const WARP_ADAPTER: &str = "warp";

const CONFIG: &str = "dxvk.conf";
/// Beside the game's program: what we put there (a name and its BLAKE3 a line), and the folder of what had those places before.
const NOTE: &str = "mars-graphics.txt";
const ASIDE: &str = "mars-set-aside";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    #[default]
    Native,
    Vulkan,
    Warp,
}

impl Mode {
    pub(crate) const ALL: [Mode; 3] = [Mode::Native, Mode::Vulkan, Mode::Warp];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Mode::Native => "native",
            Mode::Vulkan => "vulkan",
            Mode::Warp => "warp",
        }
    }

    pub(crate) fn of(name: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|mode| mode.name().eq_ignore_ascii_case(name.trim()))
    }

    /// The libraries it needs beside the game's program.
    pub(crate) fn libraries(self) -> &'static [&'static str] {
        match self {
            Mode::Native => &[],
            Mode::Vulkan => &["d3d12.dll", "d3d12core.dll", "dxgi.dll"],
            Mode::Warp => &["d3d10warp.dll"],
        }
    }
}

/// The mode, and what DXVK is to say of the card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Chosen {
    pub(crate) mode: Mode,
    /// Four hexadecimal digits each.
    vendor: Option<String>,
    device: Option<String>,
}

impl Chosen {
    /// `kept`: what `mars.ini` has for a key.
    pub(crate) fn read(kept: impl Fn(&str) -> Option<String>) -> Chosen {
        let number = |key: &str| kept(key).map(|n| n.trim().to_ascii_lowercase()).filter(|n| n.len() == 4 && n.bytes().all(|c| c.is_ascii_hexdigit()));
        Chosen { mode: kept(MODE).and_then(|name| Mode::of(&name)).unwrap_or_default(), vendor: number(VENDOR), device: number(DEVICE) }
    }

    fn config(&self) -> String {
        let vendor = self.vendor.as_deref().unwrap_or(NOBODY);
        let device = self.device.as_ref().map(|device| format!("dxgi.customDeviceId = {device}\n")).unwrap_or_default();
        format!("# Written by Mars before every start in Vulkan mode, and taken away after it.\ndxgi.customVendorId = {vendor}\n{device}")
    }

    /// What the game's program and those that ask or compile for it are told besides. `shaders`: [`shaders`].
    pub(crate) fn environment(&self, native: &Path, shaders: &Path) -> Vec<(&'static str, OsString)> {
        match self.mode {
            Mode::Native => Vec::new(),
            // (NVIDIA's own interface knows only devices of Windows' Direct3D.)
            Mode::Vulkan => {
                vec![("VKD3D_SHADER_CACHE_PATH", shaders.into()), ("DXVK_CONFIG_FILE", native.join(CONFIG).into()), ("SUSPECT_NATIVE_CVV", "0".into())]
            }
            Mode::Warp => vec![("SUSPECT_NATIVE_ADAPTER", WARP_ADAPTER.into())],
        }
    }
}

/// The file VKD3D-Proton is pointed at for its shader quirks on an RX 400 or 500 card, in the Vulkan mode's cache folder.
pub(crate) const QUIRKS: &str = "vkd3d-polaris-quirks.txt";

/// What goes into that file. VKD3D-Proton 3.2 reads `VKD3D_SHADER_QUIRKS` as a *path* (a 128-byte buffer in
/// `vkd3d_shader_init_quirk_table`, `libs/vkd3d-shader/vkd3d_shader_main.c`), one `<lo> <hi> <name>` line each, not as a list in the variable itself.
/// `CLAMP_WAVE_SIZE_TO_THREAD_GROUP32` is the wave32-in-a-32-thread-group clamp for 64-lane AMD cards (vkd3d #3561).
pub(crate) fn polaris_quirks() -> &'static str {
    "0000000000000000 ffffffffffffffff CLAMP_WAVE_SIZE_TO_THREAD_GROUP32\n"
}

/// What VKD3D-Proton is told besides on an RX 400 or 500 card: no ray tracing, errors in its log, three Vulkan extensions left alone that a
/// research note names as trouble on such cards (the layer does not require them; leaving them out may cost speed), and the shader quirks file.
/// None of this is tried on such a card. `set`: what the player says already, which stays.
///
/// Checked against the pinned vkd3d-proton 3.2 source: `VKD3D_CONFIG` (`nodxr` in `config_flag_decl.h`), `VKD3D_DEBUG` (`err` in
/// `libs/vkd3d-common/debug.c`), `VKD3D_DISABLE_EXTENSIONS` (`libs/vkd3d/device.c:205`) and `VKD3D_SHADER_QUIRKS` (a path under 128 bytes; left out
/// when the path is longer or not ASCII).
///
/// Not here, because the pinned 3.2 does not read them: `VKD3D_SHADER_CACHE_PSO_BLOB`, `VKD3D_DGC_EMULATE_MAX_COMMANDS`,
/// `VKD3D_DGC_MULTI_DRAW_BLOCKS`. `VKD3D_FEATURE_LEVEL` exists (`device.c:10089`) but only raises what the card is said to do
/// (`d3d12_device_caps_override`), and `VKD3D_SHADER_MODEL` would forge a shader model; neither is set. `VK_EXT_descriptor_buffer` is left for a
/// separate trial because disabling it invalidates the pipeline cache (slow first launch).
pub(crate) fn for_polaris(set: impl Fn(&str) -> bool, quirks: &Path) -> Vec<(&'static str, OsString)> {
    let mut all: Vec<(&'static str, OsString)> = [
        ("VKD3D_CONFIG", "nodxr"),
        ("VKD3D_DEBUG", "err"),
        ("VKD3D_DISABLE_EXTENSIONS", "VK_EXT_mutable_descriptor_type,VK_VALVE_mutable_descriptor_type,VK_EXT_shader_module_identifier"),
    ]
    .into_iter()
    .filter(|(name, _)| !set(name))
    .map(|(name, value)| (name, OsString::from(value)))
    .collect();
    let path = quirks.to_string_lossy();
    if !set("VKD3D_SHADER_QUIRKS") && path.is_ascii() && path.len() < 128 {
        all.push(("VKD3D_SHADER_QUIRKS", quirks.as_os_str().to_owned()));
    }
    all
}

/// The VKD3D_ and DXVK_ environment a start has, for the log: what the environment holds, overlaid with what this start adds. Sorted by name.
pub(crate) fn environment_line(ours: &[(&'static str, OsString)], inherited: impl Iterator<Item = (OsString, OsString)>) -> String {
    let mut all = std::collections::BTreeMap::new();
    for (name, value) in inherited {
        let name = name.to_string_lossy().into_owned();
        let upper = name.to_ascii_uppercase();
        if upper.starts_with("VKD3D_") || upper.starts_with("DXVK_") {
            all.insert(upper, value.to_string_lossy().into_owned());
        }
    }
    for (name, value) in ours {
        all.insert(name.to_string(), value.to_string_lossy().into_owned());
    }
    all.into_iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>().join(", ")
}

/// Where a mode's libraries are kept once they were downloaded (or put there by hand). `home`: Mars' own folder.
pub(crate) fn store(home: &Path, mode: Mode) -> PathBuf {
    home.join("graphics").join(mode.name())
}

/// Those a mode needs that are not there.
pub(crate) fn missing(home: &Path, mode: Mode) -> Vec<&'static str> {
    let folder = store(home, mode);
    mode.libraries().iter().copied().filter(|name| !folder.join(name).is_file()).collect()
}

/// Where the Vulkan mode keeps the shaders it compiled, from one session to the next.
pub(crate) fn shaders(cache: &Path) -> PathBuf {
    cache.join("vulkan")
}

/// Has the mode's files beside the game's program, and no other's. Before every start; the game must not run.
/// The Vulkan mode falls back to Windows' own Direct3D 12 when this PC cannot play in it; the answer is why it did.
/// (The card or why not is `ask`'s; it is asked only when the mode's files are all there.)
pub(crate) fn or_native(chosen: &mut Chosen, home: &Path, ask: impl FnOnce() -> Result<(), String>) -> Option<String> {
    if chosen.mode != Mode::Vulkan {
        return None;
    }
    let missing = missing(home, chosen.mode);
    let why = if missing.is_empty() { ask().err()? } else { format!("its files are not there: {}", missing.join(", ")) };
    chosen.mode = Mode::Native;
    Some(why)
}

pub(crate) fn prepare(native: &Path, home: &Path, cache: &Path, chosen: &Chosen) -> Result<()> {
    restore(native)?;
    let mode = chosen.mode;
    if mode == Mode::Native {
        return Ok(());
    }
    let missing = missing(home, mode);
    if !missing.is_empty() {
        bail!("the {} mode needs {}: get its files in the launcher's settings, or turn the mode off", mode.name(), missing.join(", "));
    }
    let from = store(home, mode);
    let mut files = Vec::new();
    for name in mode.libraries() {
        files.push((*name, std::fs::read(from.join(name)).with_context(|| format!("reading {name}"))?));
    }
    if mode == Mode::Vulkan {
        files.push((CONFIG, chosen.config().into_bytes()));
        let folder = shaders(cache);
        std::fs::create_dir_all(&folder).context("making the folder of Vulkan's shaders")?;
        super::put(&folder.join(QUIRKS), polaris_quirks().as_bytes()).context("writing VKD3D-Proton's shader quirks")?;
    }
    // The note first: whatever ends this half way, the next start knows what was ours by it.
    let note: String = files.iter().map(|(name, bytes)| format!("{name} {}\n", blake3::hash(bytes).to_hex())).collect();
    super::put(&native.join(NOTE), note.as_bytes()).context("writing down what goes beside the game's program")?;
    for (name, bytes) in files {
        let to = native.join(name);
        if to.is_file() {
            std::fs::create_dir_all(native.join(ASIDE))?;
            std::fs::rename(&to, native.join(ASIDE).join(name)).with_context(|| format!("setting {name} aside"))?;
        }
        super::put(&to, &bytes).with_context(|| format!("writing {}", to.display()))?;
    }
    println!("native         {} mode: {} beside the game's program", mode.name(), mode.libraries().join(", "));
    Ok(())
}

/// Takes away what a mode put beside the game's program and brings back what had its place. What is not as we wrote it is somebody else's by now, and stays.
pub(crate) fn restore(native: &Path) -> Result<()> {
    let note = native.join(NOTE);
    let text = match std::fs::read_to_string(&note) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| format!("reading {}", note.display())),
    };
    for (name, hash) in text.lines().filter_map(|line| line.split_once(' ')) {
        // (A name of ours, and no way out of the folder, whoever wrote in the note.)
        if name != CONFIG && !Mode::ALL.iter().any(|mode| mode.libraries().contains(&name)) {
            continue;
        }
        let file = native.join(name);
        // (The settings file is written anew each time, so one that somebody changed goes too.)
        if name == CONFIG || std::fs::read(&file).is_ok_and(|bytes| blake3::hash(&bytes).to_hex().as_str() == hash) {
            gone(&file).with_context(|| format!("taking {name} away from beside the game's program"))?;
        }
    }
    let aside = native.join(ASIDE);
    for kept in std::fs::read_dir(&aside).into_iter().flatten().flatten() {
        let back = native.join(kept.file_name());
        if !back.exists() {
            std::fs::rename(kept.path(), &back).with_context(|| format!("bringing {} back", back.display()))?;
        }
    }
    // (Only if it is empty.)
    let _ = std::fs::remove_dir(&aside);
    gone(&note).with_context(|| format!("deleting {}", note.display()))
}

fn gone(file: &Path) -> std::io::Result<()> {
    std::fs::remove_file(file).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Place(tempfile::TempDir);

    impl Place {
        /// A home with both modes' files, and a folder of the game's program.
        fn new() -> Place {
            let place = Place(tempfile::tempdir().unwrap());
            for mode in [Mode::Vulkan, Mode::Warp] {
                std::fs::create_dir_all(store(&place.home(), mode)).unwrap();
                for name in mode.libraries() {
                    std::fs::write(store(&place.home(), mode).join(name), format!("{} {name}", mode.name())).unwrap();
                }
            }
            std::fs::create_dir_all(place.native()).unwrap();
            std::fs::write(place.native().join("Mars.exe"), "the game").unwrap();
            place
        }

        fn home(&self) -> PathBuf {
            self.0.path().join("home")
        }

        fn native(&self) -> PathBuf {
            self.0.path().join("native")
        }

        fn start(&self, mode: Mode) -> Result<()> {
            prepare(&self.native(), &self.home(), &self.0.path().join("cache"), &Chosen { mode, ..Chosen::default() })
        }

        fn has(&self) -> Vec<String> {
            let mut all: Vec<_> = std::fs::read_dir(self.native()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            all.sort();
            all
        }

        fn says(&self, name: &str) -> String {
            std::fs::read_to_string(self.native().join(name)).unwrap()
        }
    }

    #[test]
    fn vulkan_that_cannot_be_played_in_falls_back_to_direct3d() {
        let place = Place::new();
        let vulkan = || Chosen { mode: Mode::Vulkan, ..Chosen::default() };
        // All there and Vulkan answers: it stays.
        let mut chosen = vulkan();
        assert_eq!((or_native(&mut chosen, &place.home(), || Ok(())), chosen.mode), (None, Mode::Vulkan));
        // Vulkan does not answer.
        assert_eq!((or_native(&mut chosen, &place.home(), || Err("too old".into())), chosen.mode), (Some("too old".into()), Mode::Native));
        // No files: not even asked about.
        std::fs::remove_dir_all(store(&place.home(), Mode::Vulkan)).unwrap();
        let mut chosen = vulkan();
        let why = or_native(&mut chosen, &place.home(), || panic!("asked"));
        assert_eq!((chosen.mode, why.is_some()), (Mode::Native, true));
        // The default is left alone.
        assert_eq!(or_native(&mut chosen, &place.home(), || panic!("asked")), None);
    }

    #[test]
    fn a_mode_never_leaves_anything_to_the_next() {
        let place = Place::new();
        let vulkan = ["Mars.exe", "d3d12.dll", "d3d12core.dll", "dxgi.dll", CONFIG, NOTE];
        for _ in 0..2 {
            place.start(Mode::Vulkan).unwrap();
            assert_eq!(place.has(), vulkan);
            assert!(place.says(CONFIG).contains("\ndxgi.customVendorId = ffff\n") && place.0.path().join("cache/vulkan").is_dir());
            assert_eq!(std::fs::read_to_string(place.0.path().join("cache/vulkan").join(QUIRKS)).unwrap(), polaris_quirks());
            place.start(Mode::Warp).unwrap();
            assert_eq!(place.has(), ["Mars.exe", "d3d10warp.dll", NOTE]);
            // (Twice the same.)
            place.start(Mode::Warp).unwrap();
            assert_eq!(place.has(), ["Mars.exe", "d3d10warp.dll", NOTE]);
            place.start(Mode::Native).unwrap();
            assert_eq!(place.has(), ["Mars.exe"]);
            place.start(Mode::Native).unwrap();
        }
    }

    #[test]
    fn what_is_not_ours_comes_back() {
        let place = Place::new();
        std::fs::write(place.native().join("dxgi.dll"), "ReShade").unwrap();
        place.start(Mode::Native).unwrap();
        assert_eq!(place.says("dxgi.dll"), "ReShade");
        for _ in 0..2 {
            place.start(Mode::Vulkan).unwrap();
            assert_eq!(place.says("dxgi.dll"), "vulkan dxgi.dll");
        }
        place.start(Mode::Warp).unwrap();
        assert_eq!(place.says("dxgi.dll"), "ReShade");
        place.start(Mode::Native).unwrap();
        assert_eq!((place.says("dxgi.dll"), place.has()), ("ReShade".into(), vec!["Mars.exe".into(), "dxgi.dll".into()]));
        // One that somebody put in the place of ours stays too.
        place.start(Mode::Warp).unwrap();
        std::fs::write(place.native().join("d3d10warp.dll"), "another").unwrap();
        place.start(Mode::Native).unwrap();
        assert_eq!(place.says("d3d10warp.dll"), "another");
    }

    #[test]
    fn a_start_that_ended_half_way_is_put_right() {
        let place = Place::new();
        std::fs::write(place.native().join("d3d12.dll"), "a mod's").unwrap();
        place.start(Mode::Vulkan).unwrap();
        // (Ended after the note and the first file, before the others.)
        for name in ["d3d12core.dll", "dxgi.dll", CONFIG] {
            std::fs::remove_file(place.native().join(name)).unwrap();
        }
        place.start(Mode::Native).unwrap();
        assert_eq!((place.says("d3d12.dll"), place.has()), ("a mod's".into(), vec!["Mars.exe".into(), "d3d12.dll".into()]));
        // (Ended after the note, before anything: what is there is not ours.)
        std::fs::write(place.native().join(NOTE), format!("d3d12.dll {}\n../../x {}\n", "0".repeat(64), "0".repeat(64))).unwrap();
        place.start(Mode::Native).unwrap();
        assert_eq!(place.says("d3d12.dll"), "a mod's");
    }

    #[test]
    fn without_its_files_a_mode_says_so_and_nothing_is_left() {
        let place = Place::new();
        place.start(Mode::Warp).unwrap();
        std::fs::remove_file(store(&place.home(), Mode::Vulkan).join("dxgi.dll")).unwrap();
        assert!(place.start(Mode::Vulkan).unwrap_err().to_string().contains("dxgi.dll"));
        assert_eq!(place.has(), ["Mars.exe"]);
    }

    #[test]
    fn what_the_player_says_of_vkd3d_stays() {
        let quirks = Path::new(r"C:\cache\vulkan\vkd3d-polaris-quirks.txt");
        let all = for_polaris(|_| false, quirks);
        assert_eq!(all.iter().map(|(name, _)| *name).collect::<Vec<_>>(), ["VKD3D_CONFIG", "VKD3D_DEBUG", "VKD3D_DISABLE_EXTENSIONS", "VKD3D_SHADER_QUIRKS"]);
        assert_eq!(all.iter().find(|(name, _)| *name == "VKD3D_CONFIG").unwrap().1, "nodxr");
        assert_eq!(all.iter().find(|(name, _)| *name == "VKD3D_SHADER_QUIRKS").unwrap().1, quirks.as_os_str());
        let kept = for_polaris(|name| name == "VKD3D_CONFIG" || name == "VKD3D_SHADER_QUIRKS", quirks);
        assert!(kept.iter().all(|(name, _)| *name != "VKD3D_CONFIG" && *name != "VKD3D_SHADER_QUIRKS"));
        // (vkd3d-proton's buffer for the path is 128 bytes; a longer one, or one that is not ASCII, is not set.)
        let long = PathBuf::from(format!("C:\\{}\\quirks.txt", "a".repeat(140)));
        assert!(for_polaris(|_| false, &long).iter().all(|(name, _)| *name != "VKD3D_SHADER_QUIRKS"));
        assert!(for_polaris(|_| false, Path::new("C:\\caché\\quirks.txt")).iter().all(|(name, _)| *name != "VKD3D_SHADER_QUIRKS"));
        // None of the keys vkd3d-proton 3.2 does not read is invented.
        for absent in ["VKD3D_SHADER_CACHE_PSO_BLOB", "VKD3D_DGC_EMULATE_MAX_COMMANDS", "VKD3D_DGC_MULTI_DRAW_BLOCKS", "VKD3D_FEATURE_LEVEL", "VKD3D_SHADER_MODEL"] {
            assert!(all.iter().all(|(name, _)| *name != absent), "{absent}");
        }
    }

    #[test]
    fn the_log_names_the_vkd3d_and_dxvk_environment() {
        let inherited = [
            (OsString::from("VKD3D_CONFIG"), OsString::from("player")),
            (OsString::from("DXVK_HUD"), OsString::from("fps")),
            (OsString::from("PATH"), OsString::from("C:\\Windows")),
        ];
        let ours = [("VKD3D_CONFIG", OsString::from("nodxr")), ("VKD3D_DEBUG", OsString::from("err"))];
        assert_eq!(environment_line(&ours, inherited.into_iter()), "DXVK_HUD=fps, VKD3D_CONFIG=nodxr, VKD3D_DEBUG=err");
        assert_eq!(environment_line(&[], [(OsString::from("VKD3D_DEBUG"), OsString::from("info"))].into_iter()), "VKD3D_DEBUG=info");
    }

    #[test]
    fn what_is_kept_says_the_mode() {
        let of = |all: &'static [(&str, &str)]| Chosen::read(move |key| all.iter().find(|(k, _)| *k == key).map(|(_, v)| (*v).to_owned()));
        assert_eq!(of(&[]), Chosen::default());
        assert_eq!(of(&[(MODE, "something")]).mode, Mode::Native);
        let own = of(&[(MODE, "Vulkan"), (VENDOR, "1002"), (DEVICE, "73BF")]);
        assert_eq!(own.mode, Mode::Vulkan);
        assert!(own.config().ends_with("\ndxgi.customVendorId = 1002\ndxgi.customDeviceId = 73bf\n"));
        // (What is no such number is not written into the file.)
        let odd = of(&[(MODE, "vulkan"), (VENDOR, "10"), (DEVICE, "auto")]);
        assert!(odd.config().ends_with("\ndxgi.customVendorId = ffff\n"));
        let names = |chosen: &Chosen| chosen.environment(Path::new("n"), Path::new("s")).into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        assert_eq!(names(&own), ["VKD3D_SHADER_CACHE_PATH", "DXVK_CONFIG_FILE", "SUSPECT_NATIVE_CVV"]);
        assert_eq!((names(&of(&[(MODE, "warp")])), names(&of(&[]))), (vec!["SUSPECT_NATIVE_ADAPTER"], vec![]));
    }
}
