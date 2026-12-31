//! OptiScaler, fetched when the player says Yes: its maker's own release, checked by its fingerprint. Mars carries none of it.

use std::{fs, os::windows::process::CommandExt, path::Path, process::Command};

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

const URL: &str = "https://github.com/optiscaler/OptiScaler/releases/download/v0.9.5/Optiscaler_0.9.5-final.20261116.7z";
const SHA: &str = "77e3ed76bed04e1fb32bacb5a72799ff172f3da22ed5231c0cf3e84fe6761662";
const LIMIT: u64 = 100_000_000;
const DLL: &str = "OptiScaler.dll";

/// Unpacks the release into `folder` with Windows' own tar (it reads .7z). [`DLL`] comes last: one cut short is not taken for a whole one.
fn unpack(archive: &Path, sha: &str, folder: &Path) -> Result<()> {
    ensure!(format!("{:x}", Sha256::digest(fs::read(archive)?)) == sha, "the download is not the release it should be");
    let tar = std::env::var_os("SystemRoot").context("no SystemRoot")?;
    let tar = Path::new(&tar).join("System32").join("tar.exe");
    let stage = tempfile::Builder::new().prefix(".unpack-").tempdir_in(folder)?;
    let run = |to: &Path, what: [&str; 2]| -> Result<()> {
        // (0x0800_0000: no console window of its own.)
        let out = Command::new(&tar).arg("-xf").arg(archive).arg("-C").arg(to).args(what.iter().filter(|a| !a.is_empty())).creation_flags(0x0800_0000).output();
        let out = out.context("starting Windows' tar")?;
        ensure!(out.status.success(), "it could not be unpacked: {}", String::from_utf8_lossy(&out.stderr).trim());
        Ok(())
    };
    run(folder, ["--exclude", DLL])?;
    run(stage.path(), [DLL, ""])?;
    fs::rename(stage.path().join(DLL), folder.join(DLL)).context("the release has no OptiScaler.dll")?;
    Ok(())
}

/// Downloads it and unpacks it into its folder.
pub(crate) fn get(home: &Path) -> Result<()> {
    let folder = home.join("optiscaler");
    fs::create_dir_all(&folder)?;
    let stage = tempfile::Builder::new().prefix(".get-").tempdir_in(&folder)?;
    let archive = stage.path().join("release.7z");
    crate::sdk_offer::download(&crate::sdk_offer::agent(), URL, &archive, LIMIT)?;
    unpack(&archive, SHA, &folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[test]
    fn the_right_archive_is_unpacked_whole_and_another_not_at_all() {
        let place = tempfile::tempdir().unwrap();
        let (zip, to) = (place.path().join("r.zip"), place.path().join("to"));
        std::fs::create_dir(&to).unwrap();
        let mut writer = zip::ZipWriter::new(fs::File::create(&zip).unwrap());
        for name in [DLL, "OptiScaler.ini", "plugins/x.dll"] {
            writer.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            writer.write_all(b"x").unwrap();
        }
        writer.finish().unwrap();
        assert!(unpack(&zip, "not its fingerprint", &to).is_err());
        assert_eq!(fs::read_dir(&to).unwrap().count(), 0);
        unpack(&zip, &format!("{:x}", Sha256::digest(fs::read(&zip).unwrap())), &to).unwrap();
        assert!(to.join(DLL).is_file() && to.join("OptiScaler.ini").is_file() && to.join("plugins/x.dll").is_file());
    }
}
