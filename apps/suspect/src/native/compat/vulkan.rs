//! Whether a card of this PC can do what the Vulkan mode asks of it, by Vulkan's own word: version 1.3, what VKD3D-Proton cannot do without (its README,
//! "Drivers"), and mesh shaders, without which this game draws nothing. Asked in a process of its own (`native-vulkan`): a driver may fail here.

use std::ffi::{CStr, c_char, c_void};
use std::io::Read;
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

const NEEDED: (u32, u32) = (1, 3);

/// A Vulkan extension the mode asks for: any of `names` will do, `words` says it in the log, and `waived_by_emulation` drops it when mesh shaders
/// are emulated (the Polaris path: vkd3d-proton reports no VK_EXT_mesh_shader there, and the renderer's compute + draw form takes its place).
struct Extension {
    names: &'static [&'static str],
    words: &'static str,
    waived_by_emulation: bool,
}

const EXTENSIONS: [Extension; 4] = [
    Extension { names: &["VK_KHR_swapchain"], words: "VK_KHR_swapchain (a window to draw in)", waived_by_emulation: false },
    Extension { names: &["VK_EXT_robustness2", "VK_KHR_robustness2"], words: "VK_EXT_robustness2", waived_by_emulation: false },
    Extension { names: &["VK_KHR_push_descriptor"], words: "VK_KHR_push_descriptor", waived_by_emulation: false },
    Extension { names: &["VK_EXT_mesh_shader"], words: "VK_EXT_mesh_shader (mesh shaders, which this game needs)", waived_by_emulation: true },
];
const CAN: &str = "vulkan: ";
const CANNOT: &str = "no vulkan: ";
const PATIENCE: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Default)]
struct Device {
    name: String,
    version: (u32, u32),
    /// It draws on the processor.
    soft: bool,
    extensions: Vec<String>,
    vendor: u32,
    device: u32,
    /// The Vulkan limit `maxPushConstantsSize`: Polaris advertises 128 and refuses ranges over 64 bytes (research A5); the log says what it reports.
    push_constants: u32,
}

impl Device {
    fn has(&self, names: &[&str]) -> bool {
        names.iter().any(|name| self.extensions.iter().any(|e| e == name))
    }

    /// What it lacks for `emulate_mesh`: with mesh shaders emulated, `VK_EXT_mesh_shader` is not required.
    fn lacks(&self, emulate_mesh: bool) -> Vec<String> {
        let old = (self.version < NEEDED).then(|| format!("Vulkan {}.{} (it has {}.{})", NEEDED.0, NEEDED.1, self.version.0, self.version.1));
        old.into_iter()
            .chain(EXTENSIONS.iter().filter(|ext| !(emulate_mesh && ext.waived_by_emulation) && !self.has(ext.names)).map(|ext| ext.words.to_owned()))
            .collect()
    }

    /// The result of each extension and the card's push-constant quota, for the log.
    fn report(&self, emulate_mesh: bool) -> String {
        let mut all: Vec<String> = EXTENSIONS
            .iter()
            .map(|ext| {
                let has = self.has(ext.names);
                let note = match (ext.waived_by_emulation, emulate_mesh, has) {
                    (true, true, true) => "yes (mesh emulation active, not required)",
                    (true, true, false) => "no (emulated: not required)",
                    (true, false, true) => "yes (required)",
                    (true, false, false) => "no (required)",
                    (false, _, true) => "yes (required)",
                    (false, _, false) => "no (required)",
                };
                format!("{}={note}", ext.names[0])
            })
            .collect();
        all.push(format!("maxPushConstantsSize={}", self.push_constants));
        all.join(", ")
    }
}

/// The first card that will do. `emulate_mesh`: mesh shaders are emulated (the renderer's compute + draw form), so `VK_EXT_mesh_shader` is not
/// needed; the integration point with thread fps-finder/mesh-emu is [`mesh_emulation_active`]. `Err`: what each lacks, with every extension's result.
fn judge(all: &[Device], emulate_mesh: bool) -> Result<String, String> {
    let real: Vec<_> = all.iter().filter(|d| !d.soft).collect();
    if let Some(good) = real.iter().find(|d| d.lacks(emulate_mesh).is_empty()) {
        return Ok(format!(
            "{}, Vulkan {}.{}, vendor {:#06x} device {:#06x}; {}",
            good.name,
            good.version.0,
            good.version.1,
            good.vendor,
            good.device,
            good.report(emulate_mesh)
        ));
    }
    let each: Vec<_> = real.iter().map(|d| format!("{} lacks {}; {}", d.name, d.lacks(emulate_mesh).join(", "), d.report(emulate_mesh))).collect();
    Err(if each.is_empty() { "no graphics card on this PC has a Vulkan driver".into() } else { each.join("; ") })
}

/// Whether emulated mesh shaders are active, so that the Vulkan mode no longer requires `VK_EXT_mesh_shader`.
///
/// Integration point with thread `fps-finder/mesh-emu`: when its emulation flag exists (automatic on Polaris plus its test override), return it here;
/// until then emulation is never active, and the judge's `emulate_mesh` input is exercised by the unit tests with synthetic cards. Do not return true
/// on Polaris before the emulation actually draws: the launcher would then let the game start in a mode that cannot draw.
pub(crate) fn mesh_emulation_active() -> bool {
    false
}

/// What the process of [`ask`] prints.
pub(crate) fn look(emulate_mesh: bool) -> String {
    match devices().and_then(|all| judge(&all, emulate_mesh)) {
        Ok(card) => format!("{CAN}{card}"),
        Err(why) => format!("{CANNOT}{why}"),
    }
}

fn read(said: &str) -> Option<Result<String, String>> {
    said.lines().find_map(|line| {
        let can = line.strip_prefix(CAN).map(|card| Ok(card.trim().to_owned()));
        can.or_else(|| line.strip_prefix(CANNOT).map(|why| Err(why.trim().to_owned())))
    })
}

/// The card the Vulkan mode can use, or why there is none, with [`mesh_emulation_active`] deciding whether mesh shaders are required.
pub(crate) fn ask() -> Result<String, String> {
    ask_with(mesh_emulation_active())
}

/// The card the Vulkan mode can use, or why there is none. `emulate_mesh`: see [`judge`].
pub(crate) fn ask_with(emulate_mesh: bool) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let failed = |e: std::io::Error| format!("Vulkan could not be asked: {e}");
    let mut other = Command::new(std::env::current_exe().map_err(failed)?);
    other.arg("native-vulkan");
    if emulate_mesh {
        other.arg("emulate-mesh");
    }
    other.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
    let mut other = other.spawn().map_err(failed)?;
    let began = Instant::now();
    while other.try_wait().map_err(failed)?.is_none() {
        if began.elapsed() > PATIENCE {
            let _ = other.kill();
            let _ = other.wait();
            return Err("the graphics driver did not answer when asked about Vulkan".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut said = String::new();
    other.stdout.take().map(|mut out| out.read_to_string(&mut said)).transpose().map_err(failed)?;
    read(&said).unwrap_or_else(|| Err("the graphics driver failed when it was asked about Vulkan".into()))
}

/// `VkApplicationInfo` and `VkInstanceCreateInfo`.
#[repr(C)]
struct Application {
    kind: i32,
    next: *const c_void,
    name: *const c_char,
    version: u32,
    engine: *const c_char,
    engine_version: u32,
    api: u32,
}

#[repr(C)]
struct Instance {
    kind: i32,
    next: *const c_void,
    flags: u32,
    application: *const Application,
    layers: u32,
    layer_names: *const *const c_char,
    extensions: u32,
    extension_names: *const *const c_char,
}

/// `VkExtensionProperties`.
#[repr(C)]
#[derive(Clone, Copy)]
struct RawExtension {
    name: [c_char; 256],
    version: u32,
}

type Handle = *mut c_void;
type CreateInstance = unsafe extern "system" fn(*const Instance, *const c_void, *mut Handle) -> i32;
type DestroyInstance = unsafe extern "system" fn(Handle, *const c_void);
type EnumerateDevices = unsafe extern "system" fn(Handle, *mut u32, *mut Handle) -> i32;
type Properties = unsafe extern "system" fn(Handle, *mut c_void);
type EnumerateExtensions = unsafe extern "system" fn(Handle, *const c_char, *mut u32, *mut RawExtension) -> i32;

/// `VkPhysicalDeviceProperties` begins with five numbers (Vulkan's version, the driver's, maker, card, kind), the name (256 bytes) and a 16-byte
/// uuid; `VkPhysicalDeviceLimits` starts at word 73, and `maxPushConstantsSize` is its ninth field (word 81). The structure is 824 bytes long.
const PROPERTIES: usize = 1024 / 4;
const KIND_CPU: u32 = 4;
const PUSH_CONSTANTS: usize = 73 + 8;

/// A card out of the words `vkGetPhysicalDeviceProperties` wrote and its extension names.
fn device_of(said: &[u32; PROPERTIES], extensions: Vec<String>) -> Device {
    let name: Vec<c_char> = said[5..5 + 64].iter().flat_map(|four| four.to_ne_bytes()).map(|c| c as c_char).collect();
    Device {
        name: text(&name),
        version: (said[0] >> 22 & 0x7f, said[0] >> 12 & 0x3ff),
        soft: said[4] == KIND_CPU,
        vendor: said[2],
        device: said[3],
        push_constants: said[PUSH_CONSTANTS],
        extensions,
    }
}

fn text(chars: &[c_char]) -> String {
    let bytes: Vec<u8> = chars.iter().map(|c| *c as u8).take_while(|c| *c != 0).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn devices() -> Result<Vec<Device>, String> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    const NONE: &str = "this PC has no Vulkan: a driver from the maker of its graphics card brings it";
    let name: Vec<u16> = "vulkan-1.dll".encode_utf16().chain([0]).collect();
    // SAFETY: a name with its end; Windows' own folder alone is looked in, and the library stays until this process ends.
    let library = unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if library.is_null() {
        return Err(NONE.into());
    }
    let find = |name: &CStr| {
        // SAFETY: a live library and a name with its end.
        unsafe { GetProcAddress(library, name.as_ptr().cast()) }.ok_or(NONE)
    };
    // SAFETY: Vulkan's functions by their names, each with the type its specification gives it. Every structure and list lives for the call that reads or
    // fills it, and no list is longer than Vulkan was told.
    unsafe {
        let create: CreateInstance = std::mem::transmute(find(c"vkCreateInstance")?);
        let destroy: DestroyInstance = std::mem::transmute(find(c"vkDestroyInstance")?);
        let list: EnumerateDevices = std::mem::transmute(find(c"vkEnumeratePhysicalDevices")?);
        let properties: Properties = std::mem::transmute(find(c"vkGetPhysicalDeviceProperties")?);
        let extensions: EnumerateExtensions = std::mem::transmute(find(c"vkEnumerateDeviceExtensionProperties")?);
        let application = Application { kind: 0, next: null(), name: c"Mars".as_ptr(), version: 1, engine: null(), engine_version: 0, api: NEEDED.0 << 22 | NEEDED.1 << 12 };
        let how = Instance { kind: 1, next: null(), flags: 0, application: &application, layers: 0, layer_names: null(), extensions: 0, extension_names: null() };
        let mut instance = null_mut();
        let came = create(&how, null(), &mut instance);
        if came != 0 {
            return Err(format!("Vulkan does not start on this PC (error {came})"));
        }
        let mut count = 0;
        list(instance, &mut count, null_mut());
        let mut cards = vec![null_mut(); count as usize];
        list(instance, &mut count, cards.as_mut_ptr());
        cards.truncate(count as usize);
        let mut all = Vec::new();
        for card in cards {
            let mut said = [0u32; PROPERTIES];
            properties(card, said.as_mut_ptr().cast());
            let mut count = 0;
            extensions(card, null(), &mut count, null_mut());
            let mut its = vec![RawExtension { name: [0; 256], version: 0 }; count as usize];
            extensions(card, null(), &mut count, its.as_mut_ptr());
            its.truncate(count as usize);
            all.push(device_of(&said, its.iter().map(|e| text(&e.name)).collect()));
        }
        destroy(instance, null());
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, version: (u32, u32), extensions: &[&str], vendor: u32, device: u32, push_constants: u32) -> Device {
        Device {
            name: name.into(),
            version,
            soft: false,
            extensions: extensions.iter().map(|e| (*e).to_owned()).collect(),
            vendor,
            device,
            push_constants,
        }
    }

    const ALL: [&str; 4] = ["VK_KHR_swapchain", "VK_KHR_robustness2", "VK_KHR_push_descriptor", "VK_EXT_mesh_shader"];
    const WITHOUT_MESH: [&str; 3] = ["VK_KHR_swapchain", "VK_KHR_robustness2", "VK_KHR_push_descriptor"];

    #[test]
    fn a_card_is_told_all_it_lacks() {
        let new = card("New", (1, 4), &ALL, 0x1002, 0x73bf, 128);
        // (As a card of the RX 500 series says it.)
        let old = card("Old", (1, 3), &WITHOUT_MESH, 0x1002, 0x67df, 64);
        let oldest = Device { name: "Oldest".into(), version: (1, 2), ..Device::default() };
        assert_eq!(judge(&[old.clone(), new.clone()], false).unwrap(), "New, Vulkan 1.4, vendor 0x1002 device 0x73bf; VK_KHR_swapchain=yes (required), VK_EXT_robustness2=yes (required), VK_KHR_push_descriptor=yes (required), VK_EXT_mesh_shader=yes (required), maxPushConstantsSize=128");
        let why = judge(std::slice::from_ref(&old), false).unwrap_err();
        let lacks = why.split("; ").next().unwrap();
        assert!(lacks.starts_with("Old lacks VK_EXT_mesh_shader") && !lacks.contains("robustness2"), "{why}");
        assert!(why.contains("VK_EXT_mesh_shader=no (required)") && why.contains("maxPushConstantsSize=64"), "{why}");
        assert!(judge(&[oldest], false).unwrap_err().starts_with("Oldest lacks Vulkan 1.3 (it has 1.2), "));
        // One that draws on the processor is no card.
        assert!(judge(&[Device { soft: true, ..new }], false).unwrap_err().contains("no graphics card"));
        assert_eq!(read("x\nvulkan: New, Vulkan 1.4\r\n"), Some(Ok("New, Vulkan 1.4".into())));
        assert_eq!((read("no vulkan: Old lacks it\n"), read("")), (Some(Err("Old lacks it".into())), None));
        // (Whatever this PC has: an answer, not a crash.)
        assert!(read(&look(false)).is_some() && read(&look(true)).is_some());
    }

    #[test]
    fn polaris_with_mesh_emulation_needs_no_mesh_shader_extension() {
        let polaris = card("AMD Radeon RX 580 Series", (1, 3), &WITHOUT_MESH, 0x1002, 0x67df, 64);
        // Without emulation it is refused for the missing mesh shaders, with the per-extension report.
        let why = judge(std::slice::from_ref(&polaris), false).unwrap_err();
        assert!(why.starts_with("AMD Radeon RX 580 Series lacks VK_EXT_mesh_shader"), "{why}");
        // With emulation the same card is accepted; every extension's result and the push-constant quota are reported.
        let said = judge(std::slice::from_ref(&polaris), true).unwrap();
        assert!(said.starts_with("AMD Radeon RX 580 Series, Vulkan 1.3, vendor 0x1002 device 0x67df; "), "{said}");
        assert!(said.contains("VK_KHR_swapchain=yes (required)"), "{said}");
        assert!(said.contains("VK_EXT_robustness2=yes (required)"), "{said}");
        assert!(said.contains("VK_KHR_push_descriptor=yes (required)"), "{said}");
        assert!(said.contains("VK_EXT_mesh_shader=no (emulated: not required)"), "{said}");
        assert!(said.contains("maxPushConstantsSize=64"), "{said}");
        // A card that has mesh shaders needs no emulation, and says it is required there.
        let good = card("AMD Radeon RX 6900 XT", (1, 4), &ALL, 0x1002, 0x73bf, 128);
        let said = judge(std::slice::from_ref(&good), false).unwrap();
        assert!(said.contains("VK_EXT_mesh_shader=yes (required)") && said.contains("maxPushConstantsSize=128"), "{said}");
        let said = judge(std::slice::from_ref(&good), true).unwrap();
        assert!(said.contains("VK_EXT_mesh_shader=yes (mesh emulation active, not required)"), "{said}");
        // Emulation waives only mesh shaders: a card lacking another needed extension is still refused.
        let lacking = Device { extensions: vec!["VK_KHR_swapchain".into()], ..polaris.clone() };
        let why = judge(std::slice::from_ref(&lacking), true).unwrap_err();
        assert!(why.starts_with("AMD Radeon RX 580 Series lacks VK_EXT_robustness2, VK_KHR_push_descriptor; "), "{why}");
        assert!(why.contains("VK_KHR_swapchain=yes (required)") && why.contains("VK_EXT_mesh_shader=no (emulated: not required)"), "{why}");
        // An old Vulkan is refused with emulation too.
        let old = Device { version: (1, 2), ..polaris.clone() };
        assert!(judge(&[old], true).unwrap_err().starts_with("AMD Radeon RX 580 Series lacks Vulkan 1.3 (it has 1.2); "));
    }

    #[test]
    fn device_properties_are_read_at_their_vulkan_offsets() {
        let mut said = [0u32; PROPERTIES];
        said[0] = (1 << 22) | (3 << 12);
        said[2] = 0x1002;
        said[3] = 0x67df;
        let name: Vec<u8> = b"AMD Radeon RX 580 Series\0".to_vec();
        for (i, four) in name.chunks(4).enumerate() {
            let mut word = [0u8; 4];
            word[..four.len()].copy_from_slice(four);
            said[5 + i] = u32::from_ne_bytes(word);
        }
        said[PUSH_CONSTANTS] = 64;
        let d = device_of(&said, Vec::new());
        assert_eq!((d.name.as_str(), d.version, d.vendor, d.device, d.push_constants, d.soft), ("AMD Radeon RX 580 Series", (1, 3), 0x1002, 0x67df, 64, false));
        said[4] = KIND_CPU;
        assert!(device_of(&said, Vec::new()).soft);
    }
}
