//! AMD's driver keeps what it compiled in `%LOCALAPPDATA%\AMD\DxcCache` and `VkCache`, and neither has a limit: grown to some gigabytes they have
//! filled the memory of a PC with 16 GB, and the compiling ended without a word. Before a start on an RX 400 or 500 card the oldest files go until a
//! folder is under its limit. Those two folders only, by name; never `DxCache`, which AMD's service holds open. What is in use stays.
//!
//! `SUSPECT_NATIVE_CACHE_GUARD`: `0` never, `1` on every card. `SUSPECT_NATIVE_DXC_CACHE_MB` (1500), `SUSPECT_NATIVE_VK_CACHE_MB` (512): the limits.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The folders under `AMD` this may remove files from, with their limit in MiB and what says another.
const FOLDERS: [(&str, u64, &str); 2] = [("DxcCache", 1500, "SUSPECT_NATIVE_DXC_CACHE_MB"), ("VkCache", 512, "SUSPECT_NATIVE_VK_CACHE_MB")];

/// What a pass did, in bytes.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Pruned {
    pub(super) held: u64,
    pub(super) removed: u64,
}

/// Whether to guard: as asked, or else on the cards it is for.
pub(super) fn wanted(asked: Option<&str>, polaris: bool) -> bool {
    match asked.map(str::trim) {
        Some("0") => false,
        Some("1") => true,
        _ => polaris,
    }
}

/// One of the two folders, by its last two names.
fn ours(folder: &Path) -> bool {
    let is = |part: Option<&std::ffi::OsStr>, name: &str| part.is_some_and(|part| part.eq_ignore_ascii_case(name));
    FOLDERS.iter().any(|(name, ..)| is(folder.file_name(), name)) && is(folder.parent().and_then(Path::file_name), "AMD")
}

/// The files below `folder`: when each was written, how large it is, where it lies. What a link points at is not gone into.
fn files(folder: &Path, found: &mut Vec<(SystemTime, u64, PathBuf)>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            files(&entry.path(), found);
        } else if kind.is_file()
            && let Ok(said) = entry.metadata()
        {
            found.push((said.modified().unwrap_or(SystemTime::UNIX_EPOCH), said.len(), entry.path()));
        }
    }
}

/// Removes the oldest files of one of the two folders until it holds no more than `limit` bytes. Any other folder, and a link in place of one, is
/// left as it is.
pub(super) fn prune(folder: &Path, limit: u64) -> Pruned {
    let mut done = Pruned::default();
    if !ours(folder) || !std::fs::symlink_metadata(folder).is_ok_and(|said| said.is_dir()) {
        return done;
    }
    let mut found = Vec::new();
    files(folder, &mut found);
    found.sort_by_key(|file| file.0);
    done.held = found.iter().map(|file| file.1).sum();
    for (_, size, path) in found {
        if done.held - done.removed <= limit {
            break;
        }
        // (A file the driver holds open stays.)
        if std::fs::remove_file(path).is_ok() {
            done.removed += size;
        }
    }
    done
}

/// Whether this PC's first graphics card is one of AMD's RX 400 or 500.
pub(super) fn polaris() -> bool {
    use windows::Win32::Graphics::Dxgi::*;
    // SAFETY: plain creations and queries.
    unsafe {
        let factory: Result<IDXGIFactory6, _> = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0));
        let Ok(factory) = factory else { return false };
        let all = (0..).map_while(|i| factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(i, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE).ok());
        let first = all.filter_map(|card| card.GetDesc1().ok()).find(|said| said.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0);
        first.is_some_and(|said| said.VendorId == 0x1002 && suspect_pack::is_polaris(said.DeviceId))
    }
}

/// Before a start: both folders under their limits, if this is wanted for the card.
pub(super) fn before_start(polaris: bool) {
    if !wanted(std::env::var("SUSPECT_NATIVE_CACHE_GUARD").ok().as_deref(), polaris) {
        return;
    }
    let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|path| !path.is_empty()) else { return };
    for (name, usual, limit) in FOLDERS {
        let mb = std::env::var(limit).ok().and_then(|value| value.trim().parse().ok()).unwrap_or(usual);
        let done = prune(&Path::new(&local).join("AMD").join(name), mb << 20);
        println!("native         AMD {name}: {} MB, {} MB removed (limit {mb} MB)", done.held >> 20, done.removed >> 20);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for a test, empty.
    fn place(name: &str) -> PathBuf {
        let place = std::env::temp_dir().join(format!("mars-driver-cache-{name}-{}", std::process::id()));
        _ = std::fs::remove_dir_all(&place);
        place
    }

    fn write(path: &Path, bytes: usize, age: u64) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![0; bytes]).unwrap();
        let at = SystemTime::now() - std::time::Duration::from_secs(age);
        std::fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap();
    }

    #[test]
    fn the_oldest_go_until_it_is_under_the_limit_and_the_folders_stay() {
        let place = place("oldest");
        let cache = place.join("AMD").join("DxcCache");
        let [old, middle, new] = [cache.join("a").join("old"), cache.join("middle"), cache.join("new")];
        write(&old, 40, 300);
        write(&middle, 40, 200);
        write(&new, 40, 100);
        assert_eq!(prune(&cache, 120), Pruned { held: 120, removed: 0 });
        assert_eq!(prune(&cache, 50), Pruned { held: 120, removed: 80 });
        assert_eq!([old.exists(), middle.exists(), new.exists()], [false, false, true]);
        assert!(cache.join("a").is_dir());
        std::fs::remove_dir_all(place).unwrap();
    }

    #[test]
    fn no_other_folder_is_touched() {
        let place = place("other");
        for folder in [place.join("AMD").join("DxCache"), place.join("AMD"), place.join("Other").join("DxcCache")] {
            let file = folder.join("kept");
            write(&file, 40, 100);
            assert_eq!(prune(&folder, 0), Pruned::default(), "{}", folder.display());
            assert!(file.exists());
        }
        std::fs::remove_dir_all(place).unwrap();
    }

    #[test]
    fn it_guards_the_cards_it_is_for_unless_told_otherwise() {
        assert_eq!([wanted(None, true), wanted(None, false), wanted(Some("0"), true), wanted(Some("1"), false)], [true, false, false, true]);
    }
}
