//! Finds out which graphics cards offer Vulkan. Asking loads the graphics driver, so this runs in a short-lived
//! helper process: if a driver crashes or hangs, the launcher does not notice more than "unknown".
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::ffi::{CStr, c_char, c_void};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};

/// Argument that turns the launcher into the helper process.
pub const PROBE_ARG: &str = "--probe-graphics";
/// VulkanMod asks for a device with at least this Vulkan version.
pub const NEEDED: (u32, u32) = (1, 2);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device { pub name: String, pub api: (u32, u32), pub software: bool }
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Probe { /// Windows has a Vulkan loader installed.
    pub loader: bool, pub devices: Vec<Device> }

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Support { Ready(String), Missing(String), Unknown(String) }
impl Probe {
    pub fn support(&self) -> Support {
        if !self.loader { return Support::Missing("Windows has no Vulkan support installed. It comes with the graphics driver from the manufacturer.".into()); }
        let real: Vec<&Device> = self.devices.iter().filter(|d| !d.software).collect();
        match real.iter().filter(|d| d.api >= NEEDED).max_by_key(|d| d.api) {
            Some(d) => Support::Ready(format!("{} offers Vulkan {}.{}", d.name, d.api.0, d.api.1)),
            None => Support::Missing(match real.first() { Some(d) => format!("{} only offers Vulkan {}.{}, and {}.{} is needed. A newer driver may help.", d.name, d.api.0, d.api.1, NEEDED.0, NEEDED.1), None => "No graphics card with Vulkan was found.".into() }),
        }
    }
}

/// Run the helper and read its answer. Everything that goes wrong means "unknown", never "works".
pub fn probe(helper: &Path) -> Result<Probe> {
    use std::os::windows::process::CommandExt;
    let fail = |m: &str| Error::Invalid(format!("Vulkan support could not be detected: {m}"));
    // Overlays and recorders hook into Vulkan through implicit layers. They are not needed for this question.
    let mut c = Command::new(helper).arg(PROBE_ARG).env("VK_LOADER_LAYERS_DISABLE", "~implicit~").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000).spawn().map_err(|e| Error::io("The graphics check could not start", e))?;
    let end = Instant::now() + Duration::from_secs(12);
    loop {
        match c.try_wait() {
            Ok(Some(s)) if s.success() => break,
            Ok(Some(_)) => return Err(fail("the graphics driver stopped the check")),
            Ok(None) if Instant::now() > end => { let _ = c.kill(); let _ = c.wait(); return Err(fail("the graphics driver did not answer")); }
            Ok(None) => std::thread::sleep(Duration::from_millis(40)),
            Err(_) => return Err(fail("the check was interrupted")),
        }
    }
    let mut b = vec![];
    c.stdout.take().unwrap().take(64 << 10).read_to_end(&mut b).map_err(|e| Error::io("The graphics check gave no answer", e))?;
    serde_json::from_slice(&b).map_err(|_| fail("the answer was not understood"))
}

#[repr(C)]
struct AppInfo { s_type: i32, next: *const c_void, name: *const c_char, version: u32, engine: *const c_char, engine_version: u32, api: u32 }
#[repr(C)]
struct CreateInfo { s_type: i32, next: *const c_void, flags: u32, app: *const AppInfo, layers: u32, layer_names: *const *const c_char, extensions: u32, extension_names: *const *const c_char }
type Create = unsafe extern "system" fn(*const CreateInfo, *const c_void, *mut *mut c_void) -> i32;
type Enumerate = unsafe extern "system" fn(*mut c_void, *mut u32, *mut *mut c_void) -> i32;
type Properties = unsafe extern "system" fn(*mut c_void, *mut u8);
type Destroy = unsafe extern "system" fn(*mut c_void, *const c_void);

struct Library(HMODULE);
impl Drop for Library { fn drop(&mut self) { /* SAFETY: loaded once by probe_here. */ unsafe { FreeLibrary(self.0); } } }

/// Ask the driver directly. Only called inside the helper process.
pub fn probe_here() -> Probe {
    let name = crate::sys::wide("vulkan-1.dll");
    // SAFETY: NUL-terminated name; only the Windows system folder is searched.
    let lib = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if lib.is_null() { return Probe::default(); }
    let lib = Library(lib);
    let mut out = Probe { loader: true, devices: vec![] };
    // SAFETY: the function types and structures follow the Vulkan 1.0 specification. The instance is destroyed
    // before the library is unloaded, and the property buffer is larger than VkPhysicalDeviceProperties (824 bytes).
    unsafe {
        let get = |n: &CStr| GetProcAddress(lib.0, n.as_ptr().cast());
        let (Some(create), Some(list), Some(props), Some(destroy)) = (get(c"vkCreateInstance"), get(c"vkEnumeratePhysicalDevices"), get(c"vkGetPhysicalDeviceProperties"), get(c"vkDestroyInstance")) else { return out };
        let (create, list, props, destroy): (Create, Enumerate, Properties, Destroy) = {
            type Raw = unsafe extern "system" fn() -> isize;
            (std::mem::transmute::<Raw, Create>(create), std::mem::transmute::<Raw, Enumerate>(list), std::mem::transmute::<Raw, Properties>(props), std::mem::transmute::<Raw, Destroy>(destroy))
        };
        let app = AppInfo { s_type: 0, next: std::ptr::null(), name: c"NorthstarClient check".as_ptr(), version: 1, engine: std::ptr::null(), engine_version: 0, api: 1 << 22 };
        let info = CreateInfo { s_type: 1, next: std::ptr::null(), flags: 0, app: &app, layers: 0, layer_names: std::ptr::null(), extensions: 0, extension_names: std::ptr::null() };
        let mut inst = std::ptr::null_mut();
        if create(&info, std::ptr::null(), &mut inst) != 0 { return out; }
        let mut n = 16u32;
        let mut devs = [std::ptr::null_mut(); 16];
        if list(inst, &mut n, devs.as_mut_ptr()) >= 0 {
            for d in devs.iter().take(n.min(16) as usize) {
                let mut raw = [0u64; 160];
                props(*d, raw.as_mut_ptr().cast());
                let b = std::slice::from_raw_parts(raw.as_ptr().cast::<u8>(), 1280);
                let word = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
                let api = word(0);
                let name = CStr::from_bytes_until_nul(&b[20..276]).map(|c| c.to_string_lossy().into_owned()).unwrap_or_default();
                out.devices.push(Device { name: crate::archive::clean(&name), api: ((api >> 22) & 0x7f, (api >> 12) & 0x3ff), software: word(16) == 4 });
            }
        }
        destroy(inst, std::ptr::null());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn support_is_conservative() {
        let d = |n: &str, api, software| Device { name: n.into(), api, software };
        assert!(matches!(Probe::default().support(), Support::Missing(_)));
        assert!(matches!(Probe { loader: true, devices: vec![d("llvmpipe", (1, 3), true)] }.support(), Support::Missing(_)), "software rendering does not count");
        assert!(matches!(Probe { loader: true, devices: vec![d("Old", (1, 1), false)] }.support(), Support::Missing(m) if m.contains("1.1")));
        assert!(matches!(Probe { loader: true, devices: vec![d("Old", (1, 1), false), d("New", (1, 4), false)] }.support(), Support::Ready(m) if m.contains("New")));
        assert!(probe(Path::new("C:\\missing\\helper.exe")).is_err());
    }
}
