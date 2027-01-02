//! Fetches a mode's libraries from those who make them, when the player presses the button for it: VKD3D-Proton and DXVK from their releases on GitHub,
//! WARP from Microsoft's package on NuGet. One version of each, held to the hash its publisher gives. Mars carries none of them.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256, Sha512};

use super::{Mode, store};

struct Package {
    name: &'static str,
    /// For the preflight report: what the pinned package is, in words.
    version: &'static str,
    url: &'static str,
    /// SHA-256 or SHA-512, by its length.
    hash: &'static str,
    /// The file's bytes.
    bytes: u64,
    /// The libraries, and where they lie in it.
    files: &'static [(&'static str, &'static str)],
    license: &'static str,
}

const VULKAN: [Package; 2] = [
    Package {
        name: "vkd3d-proton-3.2.tar.zst",
        version: "VKD3D-Proton 3.2",
        url: "https://github.com/HansKristian-Work/vkd3d-proton/releases/download/v3.2/vkd3d-proton-3.2.tar.zst",
        hash: "48c7bec7ce0846d045d97998a66a9d1a34bc7643ef6dae75a3cb81e810d08d9b",
        bytes: 5_739_576,
        files: &[("d3d12.dll", "vkd3d-proton-3.2/x64/d3d12.dll"), ("d3d12core.dll", "vkd3d-proton-3.2/x64/d3d12core.dll")],
        license: "LGPL-2.1, https://github.com/HansKristian-Work/vkd3d-proton",
    },
    Package {
        name: "dxvk-3.2.1.tar.gz",
        version: "DXVK 3.2.1",
        url: "https://github.com/doitsujin/dxvk/releases/download/v3.2.1/dxvk-3.2.1.tar.gz",
        hash: "18798917339c189a6b310f7f72a52fb85bbffc3b2c947b7934b5d271e522405c",
        bytes: 18_671_440,
        files: &[("dxgi.dll", "dxvk-3.2.1/x64/dxgi.dll")],
        license: "zlib, https://github.com/doitsujin/dxvk",
    },
];
const WARP: [Package; 1] = [Package {
    name: "microsoft.direct3d.warp.1.0.23.nupkg.zip",
    version: "WARP 1.0.23",
    url: "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.warp/1.0.23/microsoft.direct3d.warp.1.0.23.nupkg",
    hash: "ccafb567326670dabbd0e9108843bde3fd7457d85c35f808f9630adc2fa62a427b385045b6f624bea1d84653be5a1fe5f9303d431abe26cfdff547c8cef00cd6",
    bytes: 15_639_213,
    files: &[("d3d10warp.dll", "build/native/bin/x64/d3d10warp.dll")],
    license: "Microsoft's, https://www.nuget.org/packages/Microsoft.Direct3D.WARP/1.0.23/License",
}];
/// No library of these is as large.
const LARGEST: u64 = 64 << 20;
const FROM: &str = "where-from.txt";

fn packages(mode: Mode) -> &'static [Package] {
    match mode {
        Mode::Native => &[],
        Mode::Vulkan => &VULKAN,
        Mode::Warp => &WARP,
    }
}

/// How many bytes [`fetch`] loads.
pub(crate) fn bytes(mode: Mode) -> u64 {
    packages(mode).iter().map(|p| p.bytes).sum()
}

/// The pinned versions a mode uses, for the preflight report (e.g. `VKD3D-Proton 3.2 + DXVK 3.2.1`).
pub(crate) fn versions(mode: Mode) -> String {
    packages(mode).iter().map(|p| p.version).collect::<Vec<_>>().join(" + ")
}

/// Downloads the mode's libraries into their [`store`]: all of them or none.
pub(crate) fn fetch(home: &Path, mode: Mode) -> Result<()> {
    let agent = crate::sdk_offer::agent();
    fetch_with(home, mode, |package, to| crate::sdk_offer::download(&agent, package.url, to, package.bytes))
}

fn fetch_with(home: &Path, mode: Mode, load: impl Fn(&Package, &Path) -> Result<()>) -> Result<()> {
    let to = store(home, mode);
    std::fs::create_dir_all(&to).with_context(|| format!("making {}", to.display()))?;
    let stage = tempfile::Builder::new().prefix(".loading-").tempdir_in(&to)?;
    let mut ready: Vec<(&str, Vec<u8>)> = Vec::new();
    let mut from = String::new();
    for package in packages(mode) {
        let archive = stage.path().join(package.name);
        load(package, &archive).with_context(|| format!("downloading {}", package.name))?;
        ensure!(is_whole(&archive, package.hash)?, "{} is not the file its makers published, so it was not used", package.name);
        for (name, inside) in package.files {
            ready.push((name, unpack(&archive, inside, stage.path())?));
        }
        from += &format!("{}\n  {}\n  license: {}\n", package.name, package.url, package.license);
    }
    for (name, bytes) in ready {
        super::super::put(&to.join(name), &bytes).with_context(|| format!("writing {name}"))?;
    }
    std::fs::write(to.join(FROM), from)?;
    Ok(())
}

fn is_whole(file: &Path, hash: &str) -> Result<bool> {
    let mut file = File::open(file)?;
    Ok(if hash.len() == 64 {
        let mut all = Sha256::new();
        std::io::copy(&mut file, &mut all)?;
        format!("{:x}", all.finalize()) == hash
    } else {
        let mut all = Sha512::new();
        std::io::copy(&mut file, &mut all)?;
        format!("{:x}", all.finalize()) == hash
    })
}

/// One library out of an archive, by Windows' own `tar.exe` (which also reads zip, and from Windows 11 on zstd).
fn unpack(archive: &Path, inside: &str, stage: &Path) -> Result<Vec<u8>> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join(r"System32\tar.exe");
    let mut other = Command::new(&tar);
    // (To its output, so that no name in the archive says where anything is written.)
    let out = stage.join("unpacked");
    other.arg("-xOf").arg(archive).arg(inside).stdin(Stdio::null()).stdout(File::create(&out)?).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW);
    let ended = other.spawn().and_then(|other| other.wait_with_output()).with_context(|| format!("starting {}", tar.display()))?;
    if !ended.status.success() {
        bail!("Windows' tar.exe could not unpack {inside} (it takes Windows 11): {}", String::from_utf8_lossy(&ended.stderr).trim());
    }
    ensure!(out.metadata()?.len() <= LARGEST, "{inside} is larger than such a library is");
    let bytes = std::fs::read(&out)?;
    ensure!(bytes.starts_with(b"MZ"), "{inside} is no library");
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_gets_all_it_needs() {
        for mode in Mode::ALL {
            let all: Vec<_> = packages(mode).iter().flat_map(|p| p.files).map(|(name, _)| *name).collect();
            assert_eq!(all, mode.libraries());
            assert!(packages(mode).iter().all(|p| p.url.starts_with("https://") && [64, 128].contains(&p.hash.len())));
        }
        assert_eq!(versions(Mode::Vulkan), "VKD3D-Proton 3.2 + DXVK 3.2.1");
        assert_eq!((versions(Mode::Warp), versions(Mode::Native)), ("WARP 1.0.23".to_owned(), String::new()));
    }

    #[test]
    fn another_file_than_the_published_one_is_not_used() {
        let home = tempfile::tempdir().unwrap();
        let came = fetch_with(home.path(), Mode::Vulkan, |_, to| Ok(std::fs::write(to, "something else")?));
        assert!(came.unwrap_err().to_string().contains("not the file"));
        assert_eq!(std::fs::read_dir(store(home.path(), Mode::Vulkan)).unwrap().count(), 0);
    }

    #[test]
    fn a_library_comes_out_of_an_archive() {
        use std::io::Write as _;
        let place = tempfile::tempdir().unwrap();
        let archive = place.path().join("a.zip");
        let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
        for (name, text) in [("x64/a.dll", "MZ one"), ("x64/b.dll", "text")] {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        assert_eq!(unpack(&archive, "x64/a.dll", place.path()).unwrap(), b"MZ one");
        assert!(unpack(&archive, "x64/b.dll", place.path()).is_err() && unpack(&archive, "x64/c.dll", place.path()).is_err());
    }
}
