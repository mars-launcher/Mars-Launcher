//! Saves of other launchers of the same game: each keeps them in `data\<title id>\saves` of a folder of its own, in one of a few places.
//! They are read, never written.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The title's id, as the folders have it.
pub(super) const TITLE: &str = "7952987A";
/// Where such a folder lies in the launcher's.
const IN_IT: [&str; 4] = ["", "home", "native/home", "native"];

pub(super) struct Found {
    /// `...\data\7952987A`.
    pub(super) data: PathBuf,
    /// Whose, and where that keeps its things.
    pub(super) name: String,
    pub(super) home: PathBuf,
    pub(super) files: u64,
    pub(super) bytes: u64,
    /// When the last of them was written, in seconds since 1970.
    pub(super) at: u64,
}

/// Files, bytes and the last time of what is in a folder. The game's own settings are none of a save's.
fn count(folder: &Path, all: &mut (u64, u64, u64)) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let Ok(is) = entry.metadata() else { continue };
        if is.is_dir() {
            if !entry.file_name().to_string_lossy().starts_with("SettingsProfileSettings") {
                count(&entry.path(), all);
            }
        } else {
            let at = is.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |t| t.as_secs());
            *all = (all.0 + 1, all.1 + is.len(), all.2.max(at));
        }
    }
}

/// The save in a title's data folder, if there is one.
fn look(data: &Path, name: &str) -> Option<Found> {
    let mut all = (0, 0, 0);
    count(&data.join("saves"), &mut all);
    let home = data.parent().and_then(Path::parent).unwrap_or(data).components().collect();
    (all.0 > 0).then(|| Found { data: data.to_owned(), name: name.to_owned(), home, files: all.0, bytes: all.1, at: all.2 })
}

pub(super) fn has(data: &Path) -> bool {
    look(data, "").is_some()
}

/// Those in the folders of `places`, newest first, without our own (`own`).
pub(super) fn find(places: &[PathBuf], own: &Path) -> Vec<Found> {
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let own = real(own);
    let mut found: Vec<Found> = Vec::new();
    for launcher in places.iter().flat_map(|place| std::fs::read_dir(place).into_iter().flatten().flatten()) {
        for inner in IN_IT {
            let data = launcher.path().join(inner).join("data").join(TITLE);
            if data.join("saves").is_dir() && real(&data) != own && !found.iter().any(|f| real(&f.data) == real(&data)) {
                found.extend(look(&data, &launcher.file_name().to_string_lossy()));
            }
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.at));
    found
}

/// The save in a folder the player picked: the launcher's, or any on the way to the saves.
pub(super) fn picked(folder: &Path) -> Option<Found> {
    let name = folder.file_name().map_or_else(|| folder.display().to_string(), |n| n.to_string_lossy().into_owned());
    let inside = IN_IT.iter().map(|inner| folder.join(inner).join("data").join(TITLE));
    let mut all = inside.chain([folder.join(TITLE), folder.to_owned()]).chain(folder.parent().filter(|_| name.eq_ignore_ascii_case("saves")).map(Path::to_owned));
    all.find_map(|data| look(&data, &name))
}

/// Where launchers keep their folders: the user's two for programs, and the roots of the disks.
pub(super) fn places() -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    const FIXED: u32 = 3;
    // SAFETY: plain queries.
    let disks = unsafe { GetLogicalDrives() };
    let disks = (b'A'..=b'Z').filter(move |letter| disks >> (letter - b'A') & 1 != 0).map(|letter| format!("{}:\\", char::from(letter)));
    let fixed = disks.filter(|root| {
        let root: Vec<u16> = root.encode_utf16().chain([0]).collect();
        // SAFETY: a text that ends in nought.
        unsafe { GetDriveTypeW(root.as_ptr()) == FIXED }
    });
    ["LOCALAPPDATA", "APPDATA"].iter().filter_map(std::env::var_os).map(PathBuf::from).chain(fixed.map(PathBuf::from)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_are_found_where_launchers_keep_them_and_ours_are_not_among_them() {
        let root = std::env::temp_dir().join(format!("mars-saves-{}", std::process::id()));
        let put = |at: &str| {
            let file = root.join(at);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"1234").unwrap();
        };
        put("One/native/home/data/7952987A/saves/1/2/SARC0015~f3ad35e1a05a7da0/a");
        put("Two/data/7952987A/saves/1/2/Player~333dc56ddffd8ea0/a");
        put("Mars/home/data/7952987A/saves/1/2/Player~333dc56ddffd8ea0/a");
        // (No more than the game's settings.)
        put("Three/data/7952987A/saves/1/2/SettingsProfileSettings~0b4e25fca06268d0/a");
        let own = root.join("Mars/home/data/7952987A");
        let mut names: Vec<_> = find(std::slice::from_ref(&root), &own).into_iter().map(|f| (f.name, f.files, f.bytes)).collect();
        names.sort();
        assert_eq!(names, [("One".to_owned(), 1, 4), ("Two".to_owned(), 1, 4)]);
        for folder in ["One", "One/native/home", "One/native/home/data", "One/native/home/data/7952987A", "One/native/home/data/7952987A/saves"] {
            assert_eq!(picked(&root.join(folder)).expect(folder).data, root.join("One/native/home/data/7952987A"), "{folder}");
        }
        assert!(picked(&root.join("Three")).is_none() && has(&own));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
