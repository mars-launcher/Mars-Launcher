//! NoExcuse-FG, fetched when the player says Yes: its maker's own release, checked by its fingerprint and set up by its own script.
//! Mars carries none of it. Its licence allows personal use only.

use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};

const URL: &str = "https://github.com/versodv/noexcuse-fg/releases/download/v1.8.0-preview.1/noexcuse-fg-v1.8.0-preview.1-release.zip";
const SHA: &str = "0b354600c2c6c51fbad40137920553410279e2d2dc36d73292e37a86103344dd";
const LIMIT: u64 = 40_000_000;
const FRAMES: &str = "amd_fidelityfx_framegeneration_dx12.dll";
/// What is taken out of the release, by name.
const TAKE: [&str; 5] = [FRAMES, "rdna3_mlfg.ini", "setup_shaders.bat", "setup_shaders.ps1", "LICENSE"];
/// AMD's parts that go beside it as they are.
const AMD: [&str; 2] = ["amd_fidelityfx_loader_dx12.dll", "amd_fidelityfx_upscaler_dx12.dll"];
/// AMD's own frame generation, under the name NoExcuse-FG looks for.
const CORE: &str = "fsr402_core.dll";
/// The folder, if it has all the game needs: it is then the game's FSR folder. Files put there by hand (Help says which) count too.
pub(crate) fn ready(home: &Path) -> Option<PathBuf> {
    let folder = home.join("noexcuse-fg");
    // (AMD's own file under the add-on's name is over 15 MB: the add-on would be missing.)
    let added = fs::metadata(folder.join(FRAMES)).is_ok_and(|m| m.len() < 15_000_000);
    (added && [CORE, AMD[0], AMD[1]].iter().all(|name| folder.join(name).is_file())).then_some(folder)
}

/// A folder with AMD's own files: the one the game is told to use, the one `get-fsr` fills, or fetched from AMD now.
fn amd(home: &Path) -> Result<PathBuf> {
    // (NoExcuse-FG's own file of the same name is under 15 MB.)
    let has = |folder: &PathBuf| AMD.iter().all(|name| folder.join(name).is_file()) && fs::metadata(folder.join(FRAMES)).is_ok_and(|m| m.len() > 15_000_000);
    let named = std::env::var_os("SUSPECT_NATIVE_FSR_PATH").map(PathBuf::from);
    match named.into_iter().chain([home.join("amd-fidelityfx")]).find(has) {
        Some(folder) => Ok(folder),
        None => crate::sdk_offer::amd_into(&home.join("amd-fidelityfx")),
    }
}

/// Takes [`TAKE`] and the setup's own programs (`tools_bin/*.exe`) out of the release, wherever it lies in it. Nothing else is written.
fn unpack(zip: &Path, sha: &str, to: &Path) -> Result<()> {
    ensure!(format!("{:x}", Sha256::digest(fs::read(zip)?)) == sha, "the download is not the release it should be");
    let mut archive = zip::ZipArchive::new(fs::File::open(zip)?)?;
    for want in TAKE {
        let found = archive.file_names().filter(|name| name.rsplit(['/', '\\']).next() == Some(want)).min_by_key(|name| name.len()).map(str::to_owned);
        let entry = archive.by_name(&found.with_context(|| format!("the release has no {want}"))?)?;
        ensure!(entry.size() <= LIMIT, "{want} is too big");
        io::copy(&mut entry.take(LIMIT), &mut fs::File::create(to.join(want))?)?;
    }
    let tool = |name: &str| {
        let mut parts = name.rsplit(['/', '\\']);
        parts.next().filter(|file| file.ends_with(".exe") && parts.next() == Some("tools_bin")).map(str::to_owned)
    };
    let tools: Vec<(String, String)> = archive.file_names().filter_map(|name| Some((name.to_owned(), tool(name)?))).collect();
    ensure!(!tools.is_empty(), "the release has no tools_bin");
    fs::create_dir_all(to.join("tools_bin"))?;
    for (name, file) in tools {
        let entry = archive.by_name(&name)?;
        ensure!(entry.size() <= LIMIT, "{file} is too big");
        io::copy(&mut entry.take(LIMIT), &mut fs::File::create(to.join("tools_bin").join(&file))?)?;
    }
    Ok(())
}

/// Downloads it, puts it and AMD's files into its folder, and runs its setup.
pub(crate) fn get(home: &Path) -> Result<()> {
    let folder = home.join("noexcuse-fg");
    fs::create_dir_all(&folder)?;
    let amd = amd(home).context("AMD's FSR files")?;
    let stage = tempfile::Builder::new().prefix(".get-").tempdir_in(&folder)?;
    let zip = stage.path().join("release.zip");
    crate::sdk_offer::download(&crate::sdk_offer::agent(), URL, &zip, LIMIT)?;
    unpack(&zip, SHA, &folder)?;
    // (Under another name until the setup is done: one cut short is not taken for a finished one.)
    let (frames, waiting) = (folder.join(FRAMES), folder.join("add-on.part"));
    fs::rename(&frames, &waiting)?;
    for (from, to) in [(AMD[0], AMD[0]), (AMD[1], AMD[1]), (FRAMES, CORE)] {
        fs::copy(amd.join(from), folder.join(to)).with_context(|| format!("copying AMD's {from}"))?;
    }
    // (Two jobs, not its eight: it takes longer and leaves the PC room. The nothing on stdin answers its "press a key".)
    let status = Command::new(folder.join("setup_shaders.bat"))
        .arg("-OrigDll")
        .arg(folder.join(CORE))
        .args(["-NoGui", "-Jobs", "2"])
        .current_dir(&folder)
        .stdin(Stdio::null())
        .status()
        .context("starting NoExcuse-FG's setup")?;
    ensure!(status.success(), "NoExcuse-FG's setup did not finish ({status})");
    fs::rename(&waiting, &frames)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[test]
    fn only_the_named_files_come_out_of_the_right_zip() {
        let place = tempfile::tempdir().unwrap();
        let (zip, to) = (place.path().join("r.zip"), place.path().join("to"));
        std::fs::create_dir(&to).unwrap();
        let mut writer = zip::ZipWriter::new(fs::File::create(&zip).unwrap());
        for name in TAKE.iter().map(|name| format!("release/{name}")).chain(["release/tools_bin/pack.exe".to_owned(), "../evil.dll".to_owned()]) {
            writer.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            writer.write_all(b"x").unwrap();
        }
        writer.finish().unwrap();
        assert!(unpack(&zip, "not its fingerprint", &to).is_err());
        assert_eq!(fs::read_dir(&to).unwrap().count(), 0);
        unpack(&zip, &format!("{:x}", Sha256::digest(fs::read(&zip).unwrap())), &to).unwrap();
        assert_eq!(fs::read_dir(&to).unwrap().count(), TAKE.len() + 1);
        assert!(to.join("tools_bin/pack.exe").is_file());
        assert!(!place.path().join("evil.dll").exists() && ready(place.path()).is_none());
    }

    #[test]
    fn files_put_there_by_hand_count_unless_amds_sits_where_the_add_ons_should() {
        let home = tempfile::tempdir().unwrap();
        let folder = home.path().join("noexcuse-fg");
        fs::create_dir(&folder).unwrap();
        for name in [FRAMES, CORE, AMD[0], AMD[1]] {
            fs::write(folder.join(name), b"x").unwrap();
        }
        assert!(ready(home.path()).is_some());
        fs::File::create(folder.join(FRAMES)).unwrap().set_len(16_000_000).unwrap();
        assert!(ready(home.path()).is_none());
    }
}
