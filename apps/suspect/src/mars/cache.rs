//! The shaders made here, for the button that deletes them: the game's programs translated for this card (`native\render.pack`) and what the card's
//! driver made of them (`pipelines\pc` in the cache). The next start makes both again.
//!
//! What stays: the lists of which pipelines the game uses (`created.bin`, `drawn.bin`, `render.pipelines`), without which the next session would stutter
//! while it finds them again, and everything that is no shader.

use std::io;
use std::path::{Path, PathBuf};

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
