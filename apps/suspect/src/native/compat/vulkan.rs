//! Whether a card of this PC can do what the Vulkan mode asks of it, by Vulkan's own word: version 1.3, what VKD3D-Proton cannot do without (its README,
//! "Drivers"), and mesh shaders, without which this game draws nothing. Asked in a process of its own (`native-vulkan`): a driver may fail here.

use std::ffi::{CStr, c_char, c_void};
use std::io::Read;
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

const NEEDED: (u32, u32) = (1, 3);
/// Any of the names will do; then what it is in words.
const EXTENSIONS: [(&[&str], &str); 4] = [
    (&["VK_KHR_swapchain"], "VK_KHR_swapchain (a window to draw in)"),
    (&["VK_EXT_robustness2", "VK_KHR_robustness2"], "VK_EXT_robustness2"),
    (&["VK_KHR_push_descriptor"], "VK_KHR_push_descriptor"),
    (&["VK_EXT_mesh_shader"], "VK_EXT_mesh_shader (mesh shaders, which this game needs)"),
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
}

impl Device {
    fn lacks(&self) -> Vec<String> {
        let old = (self.version < NEEDED).then(|| format!("Vulkan {}.{} (it has {}.{})", NEEDED.0, NEEDED.1, self.version.0, self.version.1));
        let has = |names: &[&str]| names.iter().any(|name| self.extensions.iter().any(|e| e == name));
        old.into_iter().chain(EXTENSIONS.iter().filter(|(names, _)| !has(names)).map(|(_, words)| (*words).to_owned())).collect()
    }
}

/// The first card that will do. `Err`: what each lacks.
fn judge(all: &[Device]) -> Result<String, String> {
    let real: Vec<_> = all.iter().filter(|d| !d.soft).collect();
    if let Some(good) = real.iter().find(|d| d.lacks().is_empty()) {
        return Ok(format!("{}, Vulkan {}.{}", good.name, good.version.0, good.version.1));
    }
    let each: Vec<_> = real.iter().map(|d| format!("{} lacks {}", d.name, d.lacks().join(", "))).collect();
    Err(if each.is_empty() { "no graphics card on this PC has a Vulkan driver".into() } else { each.join("; ") })
}

/// What the process of [`ask`] prints.
pub(crate) fn look() -> String {
    match devices().and_then(|all| judge(&all)) {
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

/// The card the Vulkan mode can use, or why there is none.
pub(crate) fn ask() -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let failed = |e: std::io::Error| format!("Vulkan could not be asked: {e}");
    let mut other = Command::new(std::env::current_exe().map_err(failed)?);
    other.arg("native-vulkan").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW);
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
struct Extension {
    name: [c_char; 256],
    version: u32,
}

type Handle = *mut c_void;
type CreateInstance = unsafe extern "system" fn(*const Instance, *const c_void, *mut Handle) -> i32;
type DestroyInstance = unsafe extern "system" fn(Handle, *const c_void);
type EnumerateDevices = unsafe extern "system" fn(Handle, *mut u32, *mut Handle) -> i32;
type Properties = unsafe extern "system" fn(Handle, *mut c_void);
type EnumerateExtensions = unsafe extern "system" fn(Handle, *const c_char, *mut u32, *mut Extension) -> i32;

/// `VkPhysicalDeviceProperties` begins with five numbers (Vulkan's version, the driver's, maker, card, kind) and the name; it is 824 bytes long.
const PROPERTIES: usize = 1024 / 4;
const KIND_CPU: u32 = 4;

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
            let name: Vec<c_char> = said[5..5 + 64].iter().flat_map(|four| four.to_ne_bytes()).map(|c| c as c_char).collect();
            let mut count = 0;
            extensions(card, null(), &mut count, null_mut());
            let mut its = vec![Extension { name: [0; 256], version: 0 }; count as usize];
            extensions(card, null(), &mut count, its.as_mut_ptr());
            its.truncate(count as usize);
            all.push(Device {
                name: text(&name),
                version: (said[0] >> 22 & 0x7f, said[0] >> 12 & 0x3ff),
                soft: said[4] == KIND_CPU,
                extensions: its.iter().map(|e| text(&e.name)).collect(),
            });
        }
        destroy(instance, null());
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_is_told_all_it_lacks() {
        let all = ["VK_KHR_swapchain", "VK_KHR_robustness2", "VK_KHR_push_descriptor", "VK_EXT_mesh_shader"].map(str::to_owned).to_vec();
        let new = Device { name: "New".into(), version: (1, 4), soft: false, extensions: all.clone() };
        // (As a card of the RX 500 series says it.)
        let old = Device { name: "Old".into(), version: (1, 3), soft: false, extensions: all[..3].to_vec() };
        let oldest = Device { name: "Oldest".into(), version: (1, 2), ..Device::default() };
        assert_eq!(judge(&[old.clone(), new.clone()]).unwrap(), "New, Vulkan 1.4");
        let why = judge(&[old]).unwrap_err();
        assert!(why.starts_with("Old lacks VK_EXT_mesh_shader") && !why.contains("robustness2"), "{why}");
        assert!(judge(&[oldest]).unwrap_err().starts_with("Oldest lacks Vulkan 1.3 (it has 1.2), "));
        // One that draws on the processor is no card.
        assert!(judge(&[Device { soft: true, ..new }]).unwrap_err().contains("no graphics card"));
        assert_eq!(read("x\nvulkan: New, Vulkan 1.4\r\n"), Some(Ok("New, Vulkan 1.4".into())));
        assert_eq!((read("no vulkan: Old lacks it\n"), read("")), (Some(Err("Old lacks it".into())), None));
        // (Whatever this PC has: an answer, not a crash.)
        assert!(read(&look()).is_some());
    }
}
