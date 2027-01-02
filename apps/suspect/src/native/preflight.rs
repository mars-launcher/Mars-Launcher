//! The honest report printed before a native start: the card's memory and shared memory, the PC's RAM, Windows' commit limit and headroom, the page
//! file's setting, the shader cache sizes and the wrapper version. What cannot be read is left out, not guessed.

use std::path::{Path, PathBuf};

use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_MULTI_SZ, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use super::compat::{self, Mode};
use super::driver_cache;

const GIB: u64 = 1 << 30;
/// What the game is said to need of Windows' commit (RAM and page file): 18 GiB.
const GAME_COMMIT: u64 = 18 * GIB;
/// Below this much commit left, other programs should be closed.
const COMMIT_HEADROOM: u64 = 4 * GIB;

/// The PC's memory as Windows reports it. Bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Memory {
    pub(super) total_phys: u64,
    pub(super) avail_phys: u64,
    pub(super) commit_limit: u64,
    pub(super) commit_avail: u64,
}

fn memory() -> Option<Memory> {
    // SAFETY: a plain question with a structure that says how large it is.
    unsafe {
        let mut all: MEMORYSTATUSEX = std::mem::zeroed();
        all.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut all) != 0).then_some(Memory {
            total_phys: all.ullTotalPhys,
            avail_phys: all.ullAvailPhys,
            commit_limit: all.ullTotalPageFile,
            commit_avail: all.ullAvailPageFile,
        })
    }
}

/// How Windows looks after a page file: itself, or up to a fixed size in MiB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PageFileKind {
    SystemManaged,
    Fixed(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PageFile {
    pub(super) root: String,
    pub(super) kind: PageFileKind,
}

/// One `PagingFiles` entry: `<path> [<initial MB> <max MB>]`. No sizes, or a maximum of 0: system-managed; `?:\pagefile.sys` lies where Windows
/// does. (The same reading as `native/`'s `render/promise.rs` and `crates/suspect-gpu/src/memguard.rs`.)
fn parse_pagefile(entry: &str, system_drive: &str) -> Option<PageFile> {
    let mut parts = entry.split_whitespace();
    let drive = parts.next()?.get(..2).filter(|d| d.ends_with(':'))?;
    let drive = if drive.starts_with('?') { system_drive.get(..2)? } else { drive };
    let _least = parts.next();
    let most = parts.next().and_then(|n| n.parse::<u64>().ok());
    let kind = match most {
        Some(max) if max > 0 => PageFileKind::Fixed(max),
        _ => PageFileKind::SystemManaged,
    };
    Some(PageFile { root: format!(r"{}\", drive.to_ascii_uppercase()), kind })
}

fn pagefiles() -> Vec<PageFile> {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, name) = (wide(r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management"), wide("PagingFiles"));
    let mut buffer = vec![0u16; 4096];
    let mut bytes = (2 * buffer.len()) as u32;
    // SAFETY: two texts with an end, and room for as many bytes as is said.
    let said = unsafe {
        let kinds = RRF_RT_REG_MULTI_SZ | RRF_RT_REG_SZ;
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), kinds, std::ptr::null_mut(), buffer.as_mut_ptr().cast(), &mut bytes)
    };
    if said != 0 {
        return Vec::new();
    }
    let windows = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let text = String::from_utf16_lossy(&buffer[..(bytes as usize / 2).min(buffer.len())]);
    text.split('\0').filter_map(|entry| parse_pagefile(entry, &windows)).collect()
}

fn pagefile_line(files: &[PageFile]) -> String {
    if files.is_empty() {
        return "none found".into();
    }
    files
        .iter()
        .map(|file| match file.kind {
            PageFileKind::SystemManaged => format!("{} system-managed", file.root),
            PageFileKind::Fixed(mb) => format!("{} fixed max {} MB", file.root, mb),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// What to warn of at the start: a commit limit under what the game is said to need, little commit left, little RAM free, no page file.
fn warnings(m: &Memory, files: &[PageFile]) -> Vec<String> {
    let mut out = Vec::new();
    if files.is_empty() {
        out.push("no page file was found: keep a system-managed page file on an SSD".into());
    }
    if m.commit_limit < GAME_COMMIT {
        out.push(format!(
            "the commit limit is {:.1} GB, under the 18 GB the game is said to need: keep a system-managed page file on an SSD, or make it larger",
            m.commit_limit as f64 / GIB as f64
        ));
    } else if m.commit_avail < COMMIT_HEADROOM {
        out.push(format!(
            "commit headroom is {:.1} GB: close other programs, or keep a system-managed page file on an SSD",
            m.commit_avail as f64 / GIB as f64
        ));
    }
    if m.avail_phys < 2 * GIB {
        out.push(format!("free RAM is {:.1} GB: close other programs", m.avail_phys as f64 / GIB as f64));
    }
    out
}

#[derive(Clone, Debug, Default)]
struct Graphics {
    name: String,
    vendor: u32,
    device: u32,
    dedicated: u64,
    shared: u64,
    local_used: u64,
    local_budget: u64,
    nonlocal_used: u64,
    nonlocal_budget: u64,
}

fn graphics() -> Option<Graphics> {
    // SAFETY: plain creations and queries.
    unsafe {
        let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
        let cards = (0..).map_while(|i| factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(i, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE).ok());
        let card = cards.filter_map(|card| card.GetDesc1().ok().map(|said| (card, said))).find(|(_, said)| said.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)?;
        let (card, said) = card;
        let mut local = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        let mut nonlocal = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        let adapter = card.cast::<IDXGIAdapter3>().ok();
        if let Some(adapter) = &adapter {
            let _ = adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut local);
            let _ = adapter.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_NON_LOCAL, &mut nonlocal);
        }
        Some(Graphics {
            name: String::from_utf16_lossy(&said.Description).trim_end_matches('\0').trim().to_owned(),
            vendor: said.VendorId,
            device: said.DeviceId,
            dedicated: said.DedicatedVideoMemory as u64,
            shared: said.SharedSystemMemory as u64,
            local_used: local.CurrentUsage,
            local_budget: local.Budget,
            nonlocal_used: nonlocal.CurrentUsage,
            nonlocal_budget: nonlocal.Budget,
        })
    }
}

fn wrapper(mode: Mode) -> String {
    match mode {
        Mode::Vulkan => format!("{} (pinned)", compat::get::versions(Mode::Vulkan)),
        Mode::Native => "Windows Direct3D 12".into(),
        Mode::Warp => compat::get::versions(Mode::Warp),
    }
}

/// Bytes of the files directly in `folder` (VKD3D-Proton's cache), links not followed.
fn folder_bytes(folder: &Path) -> u64 {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| entry.metadata().ok())
        .map(|said| said.len())
        .sum()
}

/// Prints the preflight report and its warnings. Called before a start (never while the game runs).
pub(super) fn report(cache: &Path, mode: Mode, polaris: bool) {
    let local = std::env::var_os("LOCALAPPDATA").filter(|path| !path.is_empty()).map(PathBuf::from);
    let amd = local.as_deref().map(|local| local.join("AMD"));
    let dxc = amd.as_deref().map_or(0, |amd| driver_cache::bytes_in(&amd.join("DxcCache")));
    let vk = amd.as_deref().map_or(0, |amd| driver_cache::bytes_in(&amd.join("VkCache")));
    let vkd3d = folder_bytes(&compat::shaders(cache));
    let mem = memory();
    let files = pagefiles();
    let mut parts: Vec<String> = Vec::new();
    if let Some(g) = graphics() {
        parts.push(format!(
            "card {} ({:#06x}:{:#06x}), VRAM {} MiB dedicated (used {} / budget {} MiB), shared {} MiB (used {} / budget {} MiB)",
            g.name,
            g.vendor,
            g.device,
            g.dedicated >> 20,
            g.local_used >> 20,
            g.local_budget >> 20,
            g.shared >> 20,
            g.nonlocal_used >> 20,
            g.nonlocal_budget >> 20
        ));
    }
    if let Some(m) = mem {
        parts.push(format!("RAM {} MiB total / {} MiB free", m.total_phys >> 20, m.avail_phys >> 20));
        parts.push(format!("commit {} MiB limit / {} MiB free", m.commit_limit >> 20, m.commit_avail >> 20));
    }
    parts.push(format!("pagefile {}", pagefile_line(&files)));
    parts.push(format!("caches DxcCache {} MiB, VkCache {} MiB, vkd3d {} MiB", dxc >> 20, vk >> 20, vkd3d >> 20));
    parts.push(format!("wrapper {}", wrapper(mode)));
    if polaris {
        parts.push("profile 8 GB (RX 400/500) automatic".into());
    }
    println!("native         preflight: {}", parts.join("; "));
    if let Some(m) = mem {
        for warning in warnings(&m, &files) {
            println!("native         preflight warning: {warning}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagefile_entries_say_whether_windows_or_a_size_looks_after_them() {
        let of = |entry: &str| parse_pagefile(entry, "C:").unwrap();
        assert_eq!(of(r"?:\pagefile.sys"), PageFile { root: r"C:\".into(), kind: PageFileKind::SystemManaged });
        assert_eq!(of(r"d:\pagefile.sys 0 0"), PageFile { root: r"D:\".into(), kind: PageFileKind::SystemManaged });
        assert_eq!(of(r"C:\pagefile.sys 16384 49152"), PageFile { root: r"C:\".into(), kind: PageFileKind::Fixed(49152) });
        assert_eq!(page_file_none(""), None);
        assert_eq!(pagefile_line(&[of(r"C:\pagefile.sys")]), r"C:\ system-managed");
        assert_eq!(pagefile_line(&[of(r"C:\pagefile.sys 16384 49152")]), r"C:\ fixed max 49152 MB");
        assert_eq!(pagefile_line(&[]), "none found");
    }

    fn page_file_none(entry: &str) -> Option<PageFile> {
        parse_pagefile(entry, "C:")
    }

    #[test]
    fn warnings_speak_only_when_commit_or_ram_is_short() {
        let plenty = Memory { total_phys: 32 * GIB, avail_phys: 20 * GIB, commit_limit: 48 * GIB, commit_avail: 30 * GIB };
        let files = [PageFile { root: r"C:\".into(), kind: PageFileKind::SystemManaged }];
        assert!(warnings(&plenty, &files).is_empty());
        let low_limit = Memory { commit_limit: 17 * GIB, ..plenty };
        assert!(warnings(&low_limit, &files)[0].contains("under the 18 GB"));
        let low_headroom = Memory { commit_avail: 3 * GIB, ..plenty };
        assert!(warnings(&low_headroom, &files)[0].contains("headroom is 3.0 GB"));
        let low_ram = Memory { avail_phys: GIB, ..plenty };
        assert!(warnings(&low_ram, &files)[0].contains("free RAM"));
        assert!(warnings(&plenty, &[])[0].contains("no page file"));
        // 16 GB with a fixed 4 GB page file: both short commit and a fixed size the player should raise.
        let small = Memory { total_phys: 16 * GIB, avail_phys: 8 * GIB, commit_limit: 20 * GIB, commit_avail: 2 * GIB };
        let fixed = [PageFile { root: r"C:\".into(), kind: PageFileKind::Fixed(4096) }];
        assert!(warnings(&small, &fixed)[0].contains("system-managed page file"));
    }

    #[test]
    fn the_report_names_the_pinned_wrapper_and_reads_this_pc() {
        assert_eq!(wrapper(Mode::Vulkan), "VKD3D-Proton 3.2 + DXVK 3.2.1 (pinned)");
        assert_eq!(wrapper(Mode::Native), "Windows Direct3D 12");
        let place = std::env::temp_dir().join(format!("mars-preflight-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&place);
        std::fs::create_dir_all(&place).unwrap();
        std::fs::write(place.join("a"), vec![0; 7]).unwrap();
        std::fs::create_dir_all(place.join("sub")).unwrap();
        std::fs::write(place.join("sub").join("b"), vec![0; 9]).unwrap();
        assert_eq!(folder_bytes(&place), 7);
        std::fs::remove_dir_all(&place).unwrap();
        // Whatever this PC has: an answer, not a crash.
        assert!(memory().is_some());
        let _ = graphics();
        let _ = pagefiles();
    }
}
