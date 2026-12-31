//! OptiScaler, the player's own copy in `home\optiscaler` (none of it is part of Mars), beside the game's program while its switch is on: under the
//! name `dxgi.dll`, or `winmm.dll` where Vulkan's `dxgi.dll` is. [`remove`] takes away before every start what [`start`] put there.
//!
//! Where the player chose NoExcuse-FG's frame generation, its files from `home\noexcuse-fg` go in the place of OptiScaler's of the same name.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

const NOTE: &str = "optiscaler-files.txt";
const DLL: &str = "OptiScaler.dll";
/// Stays when the switch goes off, with what the player saved in OptiScaler's menu.
const INI: &str = "OptiScaler.ini";
const FRAMES: &str = "amd_fidelityfx_framegeneration_dx12.dll";

const README: &str = "PUT FILES HERE.txt";
const OPTISCALER_SAYS: &str = "OptiScaler is not part of Mars. Get it from https://github.com/optiscaler/OptiScaler\r\n\r\n\
1. Copy all the files of a release into this folder (the .dll and .ini files are the ones used).\r\n\
2. In the Mars launcher, turn OptiScaler on.\r\n\
3. In the game, Insert opens OptiScaler's menu.\r\n";
const NOEXCUSE_SAYS: &str = "NoExcuse-FG is not part of Mars. Get it from https://github.com/versodv/noexcuse-fg and read its licence.\r\n\r\n\
1. Run its setup_shaders.bat once. If it stops with 'Cannot find drive', name AMD's file yourself:\r\n\
   setup_shaders.bat -OrigDll \"...\\amd_fidelityfx_framegeneration_dx12.dll\"\r\n\
   That is AMD's own file, version 4.0.2, from AMD's FidelityFX SDK 2.4.0 (folder Kits\\FidelityFX\\signedbin).\r\n\
2. Copy NoExcuse-FG's amd_fidelityfx_framegeneration_dx12.dll (the small one, about 9 MB) and rdna3_mlfg.ini into this folder.\r\n\
3. In the game's F1 menu: frame generation made by FSR, FSR frame generation model NoExcuse FSR 4. Then restart the game.\r\n";

/// The two folders the player fills, each saying what goes into it.
pub(super) fn folders(home: &Path) {
    for (folder, says) in [("optiscaler", OPTISCALER_SAYS), ("noexcuse-fg", NOEXCUSE_SAYS)] {
        let folder = home.join(folder);
        let readme = folder.join(README);
        if !readme.exists() {
            let _ = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&readme, says));
        }
    }
}

/// Takes away what was put there for the last start.
pub(super) fn remove(native: &Path) -> Result<()> {
    let note = native.join(NOTE);
    let Ok(text) = std::fs::read_to_string(&note) else { return Ok(()) };
    // (Plain names only: no way out of the folder, whoever wrote in the note.)
    for name in text.lines().filter(|name| Path::new(name).file_name() == Some(OsStr::new(name))) {
        match std::fs::remove_file(native.join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e).with_context(|| format!("taking {name} away")),
            _ => {}
        }
    }
    std::fs::remove_file(&note).with_context(|| format!("deleting {}", note.display()))
}

/// NoExcuse-FG's files, if `settings` (the game's `settings.ini`) asks for it and it is there.
fn noexcuse(home: &Path, settings: Option<&Path>) -> Vec<PathBuf> {
    let asked = settings.and_then(|file| suspect_hle::settings::layer_value(file, "fsr_fg_model")).as_deref() == Some("noexcuse");
    let folder = home.join("noexcuse-fg");
    if !asked || !folder.join(FRAMES).is_file() {
        return Vec::new();
    }
    [FRAMES, "rdna3_mlfg.ini", "fsr402_core.dll"].iter().map(|name| folder.join(name)).filter(|path| path.is_file()).collect()
}

/// Puts OptiScaler there. What goes wrong is said and leaves the game without it.
pub(super) fn start(native: &Path, home: &Path, settings: Option<&Path>, vulkan: bool) {
    let proxy = if vulkan { "winmm.dll" } else { "dxgi.dll" };
    match put(native, &home.join("optiscaler"), proxy, &noexcuse(home, settings)) {
        Ok(()) => println!("native         OptiScaler: beside the game's program as {proxy}"),
        Err(why) => println!("native         OptiScaler is not used: {why:#}"),
    }
}

fn put(native: &Path, from: &Path, proxy: &str, instead: &[PathBuf]) -> Result<()> {
    if !from.join(DLL).is_file() {
        bail!("{} is not there", from.join(DLL).display());
    }
    if native.join(proxy).exists() {
        bail!("there is another {proxy} beside the game's program (ReShade's?)");
    }
    let mut files = Vec::new();
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let Ok(name) = entry.file_name().into_string() else { continue };
        let lower = name.to_ascii_lowercase();
        if entry.file_type()?.is_file() && (lower.ends_with(".dll") || lower.ends_with(".ini")) {
            files.push((if name.eq_ignore_ascii_case(DLL) { proxy.to_owned() } else { name }, entry.path()));
        }
    }
    for path in instead {
        let Some(name) = path.file_name().and_then(OsStr::to_str) else { continue };
        files.retain(|(other, _)| !other.eq_ignore_ascii_case(name));
        files.push((name.to_owned(), path.clone()));
    }
    // What is there already is not ours, and stays.
    files.retain(|(name, _)| !native.join(name).exists());
    // The note first: whatever ends this half way, the next start knows what was ours by it.
    let note: String = files.iter().filter(|(name, _)| !name.eq_ignore_ascii_case(INI)).map(|(name, _)| format!("{name}\n")).collect();
    std::fs::write(native.join(NOTE), note).context("writing down what goes beside the game's program")?;
    for (name, path) in &files {
        let to = native.join(name);
        // A link costs no time and no room. The settings file is a copy, which OptiScaler writes to.
        if name.eq_ignore_ascii_case(INI) || std::fs::hard_link(path, &to).is_err() {
            std::fs::copy(path, &to).with_context(|| format!("writing {}", to.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_and_goes_and_leaves_what_is_not_its() {
        let place = tempfile::tempdir().unwrap();
        let (home, native) = (place.path().join("home"), place.path().join("native"));
        std::fs::create_dir_all(home.join("optiscaler")).unwrap();
        std::fs::create_dir_all(home.join("noexcuse-fg")).unwrap();
        std::fs::create_dir_all(&native).unwrap();
        for name in [DLL, INI, FRAMES, "libxess.dll", "setup_windows.bat"] {
            std::fs::write(home.join("optiscaler").join(name), "opti").unwrap();
        }
        std::fs::write(home.join("noexcuse-fg").join(FRAMES), "noexcuse").unwrap();
        std::fs::write(home.join("settings.ini"), "fsr_fg_model = noexcuse\r\n").unwrap();
        std::fs::write(native.join("libxess.dll"), "another's").unwrap();
        folders(&home);
        assert!(home.join("noexcuse-fg").join(README).is_file() && home.join("optiscaler").join(README).is_file());
        let says = |name: &str| std::fs::read_to_string(native.join(name)).ok();

        start(&native, &home, Some(&home.join("settings.ini")), false);
        assert_eq!([says("dxgi.dll"), says(FRAMES), says("libxess.dll")], ["opti", "noexcuse", "another's"].map(|s| Some(s.to_owned())));
        assert_eq!(says("setup_windows.bat"), None);
        // (The instructions stay in their folder.)
        assert_eq!(says(README), None);
        remove(&native).unwrap();
        assert_eq!([says("dxgi.dll"), says(FRAMES), says(NOTE)], [None, None, None]);
        assert_eq!([says(INI), says("libxess.dll")], ["opti", "another's"].map(|s| Some(s.to_owned())));

        // Without the setting it is OptiScaler's own, and ReShade's dxgi.dll keeps its place.
        start(&native, &home, None, false);
        assert_eq!(says(FRAMES).as_deref(), Some("opti"));
        remove(&native).unwrap();
        std::fs::write(native.join("dxgi.dll"), "ReShade").unwrap();
        start(&native, &home, None, false);
        assert_eq!([says("dxgi.dll"), says(FRAMES)], [Some("ReShade".to_owned()), None]);
    }
}
