//! The shaders made here, for the button that deletes them: the game's programs translated for this card (`native\render.pack`) and what the card's
//! driver made of them (`pipelines\pc` in the cache). The next start makes both again.
//!
//! What stays: the lists of which pipelines the game uses (`created.bin`, `drawn.bin`, `render.pipelines`), without which the next session would stutter
//! while it finds them again, and everything that is no shader.
//!
//! The other button deletes only what nothing uses any more ([`unused`]) and leaves what the next start needs.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Beside the game's program, with the notes that say what they were made for.
const TRANSLATED: [&str; 8] = [
    "render.pack",
    "render.pack.from",
    "render.pack.damaged",
    "render.pack.missing.txt",
    "render.raw.pack",
    "render.raw.pack.from",
    "render.raw.pack.damaged",
    "prepared.txt",
];

/// The driver's, as `native/`'s `render/prepare.rs` clears them for another card.
fn is_compiled(name: &str) -> bool {
    let numbered = |of: &str| name.strip_prefix(of).and_then(|rest| rest.strip_suffix(".bin")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_hexdigit()));
    ["pipelines.bin", "pipelines.list", "broken.txt"].contains(&name) || numbered("ready-") || numbered("finished-")
}

/// VKD3D-Proton's: the file it keeps and those it writes it through.
fn is_vulkans(name: &str) -> bool {
    name.starts_with("vkd3d-proton.cache")
}

/// Their files, of those that are there. `pipelines`: the folders of pipelines (`<cache>\pipelines`); `vulkan`: that of the Vulkan mode's.
fn files(native: &Path, pipelines: &[PathBuf], vulkan: &Path) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = TRANSLATED.iter().map(|name| native.join(name)).filter(|file| file.is_file()).collect();
    let compiled = pipelines.iter().map(|folder| (folder.join("pc"), is_compiled as fn(&str) -> bool));
    for (folder, is_one) in compiled.chain([(vulkan.to_owned(), is_vulkans as fn(&str) -> bool)]) {
        let here = std::fs::read_dir(folder).into_iter().flatten().flatten().filter(|e| is_one(&e.file_name().to_string_lossy()));
        all.extend(here.map(|e| e.path()).filter(|file| file.is_file()));
    }
    all.sort();
    all.dedup();
    all
}

pub(super) fn size(native: &Path, pipelines: &[PathBuf], vulkan: &Path) -> u64 {
    files(native, pipelines, vulkan).iter().filter_map(|file| file.metadata().ok()).map(|m| m.len()).sum()
}

/// Deletes them: how many bytes they had. An error leaves the rest; pressing the button again goes on.
pub(super) fn delete(native: &Path, pipelines: &[PathBuf], vulkan: &Path) -> io::Result<u64> {
    let mut freed = 0;
    for file in files(native, pipelines, vulkan) {
        let bytes = file.metadata().map_or(0, |m| m.len());
        std::fs::remove_file(&file)?;
        freed += bytes;
    }
    Ok(freed)
}

/// Where [`unused`] looks.
pub(super) struct Places<'a> {
    pub(super) native: &'a Path,
    /// The cache's in use comes first.
    pub(super) pipelines: &'a [PathBuf],
    /// Mars' own folder. Whole folders go only from in there.
    pub(super) home: &'a Path,
    /// Where Windows keeps its half of the driver's work, a folder for each program and card (`D3DSCache`).
    pub(super) windows: Option<&'a Path>,
    pub(super) now: SystemTime,
}

/// What nothing uses any more, with its bytes: what a stopped download, copy or making left, the records of other cards, drivers and removed programs, and
/// the caches of versions before. A file goes only if it is known to be one of these; what cannot be told stays.
pub(super) fn unused(places: &Places) -> Vec<(PathBuf, u64)> {
    let Places { native, pipelines, home, windows, now } = *places;
    let mut all = Vec::new();
    let temporary = |name: &str, begins: &[&str]| begins.iter().any(|b| name.starts_with(b)) && [".part", ".tmp", ".coming"].iter().any(|e| name.ends_with(e));
    all.extend(files_in(native).filter(|f| temporary(&f.name, &["render.", "prepared.txt."]) && f.rests(now)).map(File::with_size));
    for folder in pipelines {
        let carried = |name: &str| name.rsplit_once(".carry-").is_some_and(|(_, id)| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()));
        all.extend(files_in(folder).filter(|f| carried(&f.name) && f.rests(now)).map(File::with_size));
        let pc = folder.join("pc");
        let list = begin(&pc.join("pipelines.list"), HEAD);
        let long = std::fs::metadata(pc.join("pipelines.list")).map_or(0, |m| m.len());
        let old = |f: &File| {
            let numbered = is_compiled(&f.name) && f.name.starts_with(['r', 'f']);
            temporary(&f.name, &["pipelines.", "created.bin.", "drawn.bin."]) && f.rests(now) || numbered && is_old_record(f, &list, long, windows)
        };
        all.extend(files_in(&pc).filter(old).map(File::with_size));
    }
    // (Whole folders: none that a setting names somewhere else on this PC, where another program may use it.)
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    if let (Some(home), Some(used)) = (real(home), pipelines.first().and_then(|p| real(p)))
        && let Some(cache) = used.parent().filter(|cache| cache.parent() == Some(&*home))
    {
        all.extend(crate::left_over::unused(cache));
        // (Without a list here, an earlier version's is still of use.)
        let replaced = std::fs::metadata(used.join("pc/pipelines.list")).is_ok_and(|list| list.len() > HEAD as u64);
        let in_use: Vec<PathBuf> = pipelines.iter().filter_map(|p| real(p)).collect();
        let before = std::fs::read_dir(&home).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()));
        let before = before.filter(|e| ["cache", "cache-f3"].iter().any(|name| e.file_name() == *name)).map(|e| e.path());
        for before in before.filter(|before| before != cache && !in_use.iter().any(|used| used.starts_with(before))) {
            all.extend(crate::left_over::unused(&before));
            if replaced {
                all.extend(files_in(&before.join("pipelines/pc")).filter(|f| is_compiled(&f.name)).map(File::with_size));
            }
        }
    }
    all.sort();
    all.dedup_by(|a, b| a.0 == b.0);
    all
}

/// Deletes that: how many bytes it had. An error leaves the rest.
pub(super) fn tidy(places: &Places) -> io::Result<u64> {
    let mut freed = 0;
    for (path, bytes) in unused(places) {
        // (Neither follows a link.)
        if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) }?;
        freed += bytes;
    }
    Ok(freed)
}

/// What the driver's files begin with: their card, driver and Direct3D (`native/`'s `render/compiled.rs`).
const HEAD: usize = 64;

/// Whether a record of finished work (`native/`'s `render/finished.rs` and `Ready` in `render/prepare.rs`) can never count again. `list`: how the list of what
/// is kept begins, `long`: its length. One in a form this does not know is a newer version's, and stays.
fn is_old_record(file: &File, list: &[u8], long: u64, windows: Option<&Path>) -> bool {
    // (Windows' folder is gone: the program was removed or moved, or somebody emptied it. Nothing is said if there is no such place at all.)
    let gone = |name: &str| !name.is_empty() && name.bytes().all(|b| b.is_ascii_hexdigit()) && windows.is_some_and(|w| w.is_dir() && std::fs::symlink_metadata(w.join(name)).is_err_and(|e| e.kind() == io::ErrorKind::NotFound));
    let have = begin(&file.path, 256);
    if let Some(name) = file.name.strip_prefix("finished-").and_then(|n| n.strip_suffix(".bin")) {
        let known = have.starts_with(b"HPCDONE1") || have.starts_with(b"HPCDONE2");
        let other_card = list.len() == HEAD && list.starts_with(b"HPCPIPE1") && have.get(8..8 + HEAD).is_some_and(|head| head.starts_with(b"HPCPIPE1") && head != list);
        return known && (other_card || gone(name));
    }
    // (The tag, what it was made for in 16 bytes, how long the list was, two more numbers, and the name of Windows' folder.)
    match have.split_first_chunk::<8>() {
        Some((b"HPCDONE1" | b"HPCDONE2" | b"HPCDONE3" | b"HPCDONE4", _)) => true,
        Some((b"HPCDONE5", rest)) => {
            let was = rest.get(16..24).map(|n| u64::from_le_bytes(n.try_into().expect("eight bytes")));
            was.is_some_and(|was| was > long) || rest.get(40..).is_some_and(|name| gone(&String::from_utf8_lossy(name)))
        }
        _ => false,
    }
}

/// The first bytes of a file, `n` at the most.
fn begin(file: &Path, n: usize) -> Vec<u8> {
    use std::io::Read;
    let mut have = Vec::new();
    let read = std::fs::File::open(file).and_then(|file| file.take(n as u64).read_to_end(&mut have));
    read.map_or_else(|_| Vec::new(), |_| have)
}

struct File {
    path: PathBuf,
    name: String,
    is: std::fs::Metadata,
}

impl File {
    /// Nobody has written it for an hour: it is not on its way any more.
    fn rests(&self, now: SystemTime) -> bool {
        self.is.modified().ok().and_then(|then| now.duration_since(then).ok()).is_some_and(|since| since >= Duration::from_secs(3600))
    }

    fn with_size(self) -> (PathBuf, u64) {
        (self.path, self.is.len())
    }
}

/// The files of a folder, without links.
fn files_in(folder: &Path) -> impl Iterator<Item = File> + use<> {
    let here = std::fs::read_dir(folder).into_iter().flatten().flatten();
    here.filter_map(|e| Some(File { path: e.path(), name: e.file_name().into_string().ok()?, is: e.metadata().ok()? })).filter(|f| f.is.is_file())
}

/// Brings what another launcher of the game (`home`: its folder) has of the driver's here, once: only as long as there is nothing of it. How many bytes.
pub(super) fn take_over(home: &Path, pipelines: &Path) -> io::Result<u64> {
    /// What the driver made, and which pipelines the game uses. The list comes last: it names what must be there before it.
    const THEIRS: [&str; 4] = ["pipelines.bin", "created.bin", "drawn.bin", "pipelines.list"];
    let ours = pipelines.join("pc");
    // (It has `cache` for a name in older ones.)
    let theirs = ["cache-next", "cache"].map(|cache| home.join(cache).join("pipelines").join("pc"));
    let whole = |folder: &&PathBuf| ["pipelines.bin", "pipelines.list"].iter().all(|name| folder.join(name).is_file());
    let Some(theirs) = theirs.iter().find(whole).filter(|_| !THEIRS.iter().any(|name| ours.join(name).exists())) else { return Ok(0) };
    std::fs::create_dir_all(&ours)?;
    let there: Vec<&str> = THEIRS.into_iter().filter(|name| theirs.join(name).is_file()).collect();
    let part = |name: &str| ours.join(format!("{name}.coming"));
    // (Broken off, it leaves nothing that anybody takes for the whole.)
    let copied = there.iter().try_fold(0, |all, name| Ok(all + std::fs::copy(theirs.join(name), part(name))?));
    let done = copied.and_then(|bytes| there.iter().try_for_each(|name| std::fs::rename(part(name), ours.join(name))).map(|()| bytes));
    if done.is_err() {
        there.iter().for_each(|name| drop(std::fs::remove_file(part(name))));
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shaders_go_and_the_lists_and_all_else_stay() {
        let root = std::env::temp_dir().join(format!("mars-cache-{}", std::process::id()));
        let (native, pipelines, vulkan) = (root.join("native"), root.join("cache/pipelines"), root.join("cache/vulkan"));
        let gone = ["render.pack", "render.pack.from", "prepared.txt"].map(|n| native.join(n)).into_iter();
        let gone = gone.chain(["pipelines.bin", "pipelines.list", "finished-ec54c29666c0f149.bin", "ready-1.bin", "broken.txt"].map(|n| pipelines.join("pc").join(n)));
        let gone: Vec<_> = gone.chain(["vkd3d-proton.cache", "vkd3d-proton.cache.write"].map(|n| vulkan.join(n))).collect();
        let stays = ["render.pipelines", "render.pipelines.from", "Mars.exe", "mars.dll"].map(|n| native.join(n)).into_iter();
        let stays: Vec<_> = stays
            .chain(["created.bin", "drawn.bin", "places.bin", "ready-notes.txt"].map(|n| pipelines.join("pc").join(n)))
            .chain([root.join("cache/dstorage/data.bin"), root.join("data/7952987A/saves/render.pack"), root.join("data/7952987A/settings.ini")])
            .collect();
        for file in gone.iter().chain(&stays) {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"12345").unwrap();
        }
        let folders = [pipelines.clone(), pipelines];
        assert_eq!(size(&native, &folders, &vulkan), 5 * gone.len() as u64);
        assert_eq!(delete(&native, &folders, &vulkan).unwrap(), 5 * gone.len() as u64);
        assert!(gone.iter().all(|file| !file.exists()) && stays.iter().all(|file| file.is_file()));
        assert_eq!((size(&native, &folders, &vulkan), delete(&native, &folders, &vulkan).unwrap()), (0, 0));
        std::fs::remove_dir_all(&root).unwrap();
    }

    const NOW: &str = "c19014357502c3e9";
    const GONE: &str = "ec54c29666c0f149";

    fn head(driver: u8) -> Vec<u8> {
        [&b"HPCPIPE1"[..], &[driver; HEAD - 8]].concat()
    }

    fn finished(driver: u8) -> Vec<u8> {
        [&b"HPCDONE2"[..], &head(driver), &[7; 8 + 32]].concat()
    }

    fn ready(tag: &[u8; 8], long: u64, place: &str) -> Vec<u8> {
        [&tag[..], &[9; 16], &long.to_le_bytes(), &[3; 16], place.as_bytes()].concat()
    }

    fn write(root: &Path, files: &[(&str, Vec<u8>)]) {
        for (name, bytes) in files {
            let file = root.join(name);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, bytes).unwrap();
        }
    }

    fn there(root: &Path, files: &[(&str, Vec<u8>)]) -> Vec<String> {
        files.iter().filter(|(name, _)| root.join(name).exists()).map(|(name, _)| (*name).to_owned()).collect()
    }

    /// Everything in use stays, byte for byte, beside one of each kind that goes.
    #[test]
    fn only_what_nothing_uses_is_tidied_away() {
        let root = std::env::temp_dir().join(format!("mars-tidy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (native, home, windows) = (root.join("native"), root.join("home"), root.join("D3DSCache"));
        let pipelines = [home.join("cache-next/pipelines")];
        std::fs::create_dir_all(windows.join(NOW)).unwrap();
        let list = [head(1), vec![5; 48]].concat();
        let pc = "home/cache-next/pipelines/pc";
        let at = |name: &str| format!("{pc}/{name}");
        let [now, by_now, newer, notes, compiled, list_at, created, drawn, places, broken, open] =
            [&*format!("finished-{NOW}.bin"), "ready-1.bin", "ready-2.bin", "ready-notes.txt", "pipelines.bin", "pipelines.list", "created.bin", "drawn.bin", "places.bin", "broken.txt", "ready-3.bin"].map(at);
        let [gone, other, first, longer, moved, coming] = [&*format!("finished-{GONE}.bin"), "finished-abc.bin", "ready-a.bin", "ready-b.bin", "ready-c.bin", "created.bin.coming"].map(at);
        std::fs::create_dir_all(windows.join("abc")).unwrap();
        let stays = [
            (&*now, finished(1)),
            (&*by_now, ready(b"HPCDONE5", 112, NOW)),
            // (A version to come may write it in another way.)
            (&*newer, ready(b"HPCDONE6", 999, GONE)),
            (&*open, ready(b"HPCDONE5", 100, "")),
            (&*notes, b"x".to_vec()),
            (&*compiled, head(1)),
            (&*list_at, list),
            (&*created, b"list".to_vec()),
            (&*drawn, b"list".to_vec()),
            (&*places, b"list".to_vec()),
            (&*broken, b"card".to_vec()),
            ("native/render.pack", b"HUSTLER2".to_vec()),
            ("native/render.pack.from", b"card".to_vec()),
            ("native/render.raw.pack", b"HUSTLER2".to_vec()),
            ("native/render.pipelines", b"list".to_vec()),
            ("native/prepared.txt", b"card".to_vec()),
            ("native/add-on.part", b"other".to_vec()),
            ("home/cache-next/pipelines/created-pipelines.bin", b"list".to_vec()),
            ("home/cache-next/pipelines/created-shaders.bin", b"list".to_vec()),
            ("home/cache-next/vulkan/vkd3d-proton.cache.write", b"now".to_vec()),
            ("home/cache/pipelines/pc/created.bin", b"list".to_vec()),
            ("home/cache-mine/shaders/a", b"mine".to_vec()),
            ("home/data/7952987A/saves/shaders/render.pack.part", b"save".to_vec()),
            ("elsewhere/cache/shaders/a", b"other".to_vec()),
        ];
        let goes = [
            (&*gone, finished(1)),
            (&*other, finished(2)),
            (&*first, ready(b"HPCDONE4", 1, NOW)),
            (&*longer, ready(b"HPCDONE5", 113, NOW)),
            (&*moved, ready(b"HPCDONE5", 1, GONE)),
            (&*coming, b"half".to_vec()),
            ("native/render.pack.part", b"half".to_vec()),
            ("native/render.pack.from.12.part", b"half".to_vec()),
            ("home/cache-next/pipelines/created-pipelines.bin.carry-12", b"half".to_vec()),
            ("home/cache-next/shaders/ab/cd.bin", b"classic".to_vec()),
            ("home/cache-next/pipelines/blobs-windows-v2-x/a", b"classic".to_vec()),
            ("home/cache/shaders/a", b"classic".to_vec()),
            ("home/cache/pipelines/pc/pipelines.bin", b"before".to_vec()),
        ];
        write(&root, &stays);
        write(&root, &goes);
        let mut places = Places { native: &native, pipelines: &pipelines, home: &home, windows: Some(&windows), now: SystemTime::now() + Duration::from_secs(7200) };
        let bytes: u64 = goes.iter().map(|(_, bytes)| bytes.len() as u64).sum();
        let found: u64 = unused(&places).iter().map(|(_, bytes)| bytes).sum();
        let freed = tidy(&places).unwrap();
        let (left, kept) = (there(&root, &goes), stays.iter().all(|(name, bytes)| std::fs::read(root.join(name)).is_ok_and(|now| now == *bytes)));
        let again = unused(&places);

        // What is being written now stays, and nothing is said of Windows' folders where they cannot be seen.
        write(&root, &goes[..1]);
        write(&root, &goes[5..8]);
        places.now = SystemTime::now();
        places.windows = Some(Path::new("no such folder"));
        let on_its_way = unused(&places);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!((found, freed), (bytes, bytes));
        assert_eq!((left, kept, again), (Vec::new(), true, Vec::new()));
        assert!(on_its_way.is_empty(), "{on_its_way:?}");
    }

    /// A cache the settings put somewhere else may be shared with another program, and a new one has not replaced anything yet.
    #[test]
    fn whole_folders_go_only_from_mars_own() {
        let root = std::env::temp_dir().join(format!("mars-tidy-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let files = [("else/cache/shaders/a", b"a".to_vec()), ("else/cache/pipelines/blobs/a", b"a".to_vec()), ("home/cache/shaders/a", b"a".to_vec()), ("home/cache/pipelines/pc/pipelines.bin", b"a".to_vec())];
        write(&root, &files);
        std::fs::create_dir_all(root.join("home/cache-next/pipelines")).unwrap();
        let (native, home) = (root.join("native"), root.join("home"));
        let find = |pipelines: PathBuf| unused(&Places { native: &native, pipelines: &[pipelines], home: &home, windows: None, now: SystemTime::now() }).len();
        let (elsewhere, new) = (find(root.join("else/cache/pipelines")), find(home.join("cache-next/pipelines")));
        std::fs::remove_dir_all(&root).unwrap();
        // (Of the new one: the old translated shaders, which no version reads, and not what the driver made.)
        assert_eq!((elsewhere, new), (0, 1));
    }

    /// The driver takes four times as long without them (`native/docs/PC_RENDER.md`), and they are of use to it in another folder.
    #[test]
    fn what_another_launcher_has_is_brought_here_once() {
        let root = std::env::temp_dir().join(format!("mars-shaders-{}", std::process::id()));
        let (other, ours) = (root.join("Other/home"), root.join("Mars/home/cache-next/pipelines"));
        let there = other.join("cache-next/pipelines/pc");
        std::fs::create_dir_all(&there).unwrap();
        let nothing = take_over(&other, &ours).unwrap();
        std::fs::write(there.join("pipelines.list"), b"list").unwrap();
        // (A list without what it names is of no use.)
        let half = take_over(&other, &ours).unwrap();
        for (name, bytes) in [("pipelines.bin", 5), ("created.bin", 6), ("drawn.bin", 7), ("ready-12ab.bin", 8), ("broken.txt", 9)] {
            std::fs::write(there.join(name), vec![1; bytes]).unwrap();
        }
        let all = take_over(&other, &ours).unwrap();
        let mut names: Vec<_> = std::fs::read_dir(ours.join("pc")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        // What came of it here since then stays.
        std::fs::write(ours.join("pc/pipelines.list"), b"longer list").unwrap();
        let again = take_over(&other, &ours).unwrap();
        let kept = std::fs::read(ours.join("pc/pipelines.list")).unwrap();
        let theirs = std::fs::read_dir(&there).unwrap().count();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!((nothing, half, all, again), (0, 0, 4 + 5 + 6 + 7, 0));
        assert_eq!(names, ["created.bin", "drawn.bin", "pipelines.bin", "pipelines.list"]);
        assert_eq!((kept.as_slice(), theirs), (&b"longer list"[..], 6));
    }
}
