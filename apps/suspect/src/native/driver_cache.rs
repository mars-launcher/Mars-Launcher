//! AMD's driver keeps what it compiled in `%LOCALAPPDATA%\AMD\DxcCache` and `VkCache`, and neither has a limit: grown to some gigabytes they have
//! filled the memory of a PC with 16 GB, and the compiling ended without a word. Before a start on an RX 400 or 500 card the oldest files go until a
//! folder is under its limit. Those two folders only, by name; never `DxCache`, which AMD's service holds open. What is in use stays.
//!
//! `SUSPECT_NATIVE_CACHE_GUARD`: `0` never, `1` on every card. `SUSPECT_NATIVE_DXC_CACHE_MB` (1500), `SUSPECT_NATIVE_VK_CACHE_MB` (512): the limits.
//! The sizes and Windows' commit headroom are logged. When the Vulkan mode's disabled-extension list changes, VKD3D-Proton's own
//! `vkd3d-proton.cache*` in its cache folder goes (its compiled shaders were made with the old list).

use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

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

/// One of the two folders, by its last two names: an absolute path whose last two parts are `AMD` and `DxcCache` or `VkCache`, with no `..`
/// or `.` anywhere. Never `DxCache`; never a folder called so under another name.
fn ours(folder: &Path) -> bool {
    let text = folder.to_string_lossy();
    let dotted = text.split(['\\', '/']).any(|part| part == "." || part == "..");
    if !folder.is_absolute() || dotted || folder.components().any(|part| matches!(part, Component::ParentDir | Component::CurDir)) {
        return false;
    }
    let mut parts = folder.components().rev();
    let (Some(Component::Normal(name)), Some(Component::Normal(amd))) = (parts.next(), parts.next()) else { return false };
    amd.to_str().is_some_and(|amd| amd.eq_ignore_ascii_case("AMD"))
        && name.to_str().is_some_and(|name| FOLDERS.iter().any(|(known, ..)| name.eq_ignore_ascii_case(known)))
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

/// How many bytes are in one of the two folders; nought for any other folder, and for a link in place of one.
pub(super) fn bytes_in(folder: &Path) -> u64 {
    if !ours(folder) || !std::fs::symlink_metadata(folder).is_ok_and(|said| said.is_dir()) {
        return 0;
    }
    let mut found = Vec::new();
    files(folder, &mut found);
    found.iter().map(|file| file.1).sum()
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

/// Windows' commit (RAM and the page file): what can still be promised, and the limit.
pub(super) fn commit() -> Option<(u64, u64)> {
    // SAFETY: a plain question with a structure that says how large it is.
    unsafe {
        let mut all: MEMORYSTATUSEX = std::mem::zeroed();
        all.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut all) != 0).then_some((all.ullAvailPageFile, all.ullTotalPageFile))
    }
}

/// A warning for the log when commit is short of what the game is said to need (18 GiB) or has under 4 GiB left.
fn commit_warning(avail: u64, limit: u64) -> Option<&'static str> {
    if limit < 18 << 30 {
        Some("the commit limit is under 18 GB: keep a system-managed page file on an SSD, or make it larger")
    } else if avail < 4 << 30 {
        Some("commit headroom is under 4 GB: close other programs, or keep a system-managed page file on an SSD")
    } else {
        None
    }
}

/// The file in the Vulkan cache folder that says which disabled-extension list made the cache there.
const MARKER: &str = "mars-vkd3d-extensions.txt";

/// When the disabled-extension list `extensions` differs from the one the Vulkan cache folder `folder` was last used with, removes VKD3D-Proton's
/// `vkd3d-proton.cache*` files in that folder (nothing in a subfolder, nothing that is not a plain file) and writes the marker. Returns the bytes
/// removed, or `None` if `folder` is not there or is not a folder. The folder itself stays.
pub(super) fn note_extensions(folder: &Path, extensions: &str) -> Option<u64> {
    if !std::fs::symlink_metadata(folder).is_ok_and(|said| said.is_dir()) {
        return None;
    }
    let marker = folder.join(MARKER);
    if std::fs::read_to_string(&marker).ok().as_deref() == Some(extensions) {
        return Some(0);
    }
    let mut removed = 0u64;
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if !entry.file_name().to_string_lossy().starts_with("vkd3d-proton.cache") {
            continue;
        }
        if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
            continue;
        }
        let size = entry.metadata().map_or(0, |said| said.len());
        if std::fs::remove_file(entry.path()).is_ok() {
            removed += size;
        }
    }
    let _ = super::put(&marker, extensions.as_bytes());
    Some(removed)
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

/// Before a start: both folders under their limits, if this is wanted for the card. Logs each folder's size, what was removed, and Windows'
/// commit headroom.
pub(super) fn before_start(polaris: bool) {
    if !wanted(std::env::var("SUSPECT_NATIVE_CACHE_GUARD").ok().as_deref(), polaris) {
        return;
    }
    let Some(local) = std::env::var_os("LOCALAPPDATA").filter(|path| !path.is_empty()) else { return };
    if let Some((avail, limit)) = commit() {
        println!("native         Windows commit: {} MB free of {} MB (RAM and page file)", avail >> 20, limit >> 20);
        if let Some(warning) = commit_warning(avail, limit) {
            println!("native         {warning}");
        }
    }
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

    #[test]
    fn only_amd_dxcache_and_vkcache_are_ours() {
        let local = r"C:\Users\x\AppData\Local";
        let ours_path = |p: &str| ours(Path::new(p));
        assert!(ours_path(&format!("{local}\\AMD\\DxcCache")));
        assert!(ours_path(&format!("{local}\\AMD\\VkCache\\")));
        assert!(ours_path(&format!("{local}\\amd\\dxccache")));
        // Never DxCache (held open by AMD's service), another maker's folder, a subfolder, a relative path, or one with `..`.
        for bad in [
            format!("{local}\\AMD\\DxCache"),
            format!("{local}\\Other\\DxcCache"),
            format!("{local}\\AMD\\DxcCache\\sub"),
            "AMD\\DxcCache".to_owned(),
            format!("{local}\\AMD\\..\\AMD\\DxcCache"),
            format!("{local}\\AMD\\.\\DxcCache"),
        ] {
            assert!(!ours_path(&bad), "{bad}");
        }
    }

    #[test]
    fn the_commit_warning_speaks_only_when_it_is_short() {
        let gb = 1u64 << 30;
        assert_eq!(commit_warning(20 * gb, 45 * gb), None);
        assert!(commit_warning(3 * gb, 45 * gb).unwrap().contains("under 4 GB"));
        assert!(commit_warning(20 * gb, 17 * gb).unwrap().contains("under 18 GB"));
        assert!(commit_warning(0, 0).unwrap().contains("system-managed page file"));
    }

    #[test]
    fn vkd3d_cache_goes_when_the_extension_list_changes_and_nothing_else() {
        let place = place("vkd3d");
        let vulkan = place.join("cache").join("vulkan");
        std::fs::create_dir_all(vulkan.join("vkd3d-proton.cache.dir")).unwrap();
        let cache = ["vkd3d-proton.cache", "vkd3d-proton.cache.write"];
        let stays = ["other.txt", "mars-vkd3d-extensions.txt", "vkd3d-proton.cache.dir/inside"];
        let put = |name: &str, bytes: usize| {
            let path = vulkan.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, vec![0; bytes]).unwrap();
        };
        for name in cache {
            put(name, 10);
        }
        for name in stays {
            put(name, 5);
        }
        // First run (no marker): the old cache is from an unknown list, so it goes; the marker is written.
        assert_eq!(note_extensions(&vulkan, "A,B"), Some(20));
        assert!(cache.iter().all(|name| !vulkan.join(name).exists()));
        assert!(stays.iter().all(|name| vulkan.join(name).is_file()));
        assert_eq!(std::fs::read_to_string(vulkan.join(MARKER)).unwrap(), "A,B");
        // Same list: nothing goes, even a new cache.
        put(cache[0], 12);
        assert_eq!(note_extensions(&vulkan, "A,B"), Some(0));
        assert!(vulkan.join(cache[0]).is_file());
        // Changed list: only vkd3d-proton.cache* goes.
        assert_eq!(note_extensions(&vulkan, "A,B,C"), Some(12));
        assert!(!vulkan.join(cache[0]).exists());
        assert!(stays.iter().all(|name| vulkan.join(name).is_file()));
        assert_eq!(std::fs::read_to_string(vulkan.join(MARKER)).unwrap(), "A,B,C");
        // Nothing that is not a folder, and no folder that is not there.
        let file = place.join("file");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!((note_extensions(&file, "A"), note_extensions(&place.join("missing"), "A")), (None, None));
        std::fs::remove_dir_all(place).unwrap();
    }
}
