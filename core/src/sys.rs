//! Small, safe wrappers around the Windows calls the launcher needs.
use crate::error::{Error, Result};
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, GetLastError, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows_sys::Win32::Security::Credentials::*;
use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SetKernelObjectSecurity};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::SystemInformation::{GetSystemWindowsDirectoryW, GetVersionExW, GlobalMemoryStatusEx, MEMORYSTATUSEX, OSVERSIONINFOW};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GW_OWNER, GetClassNameW, GetWindow, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SystemParametersInfoW, WM_CLOSE};

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.as_ref().encode_wide().chain(Some(0)).collect()
}

/// (total, available) physical memory in MB.
pub fn memory_mb() -> (u64, u64) {
    // SAFETY: the structure is zeroed and its length is set as required.
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) == 0 { return (8192, 4096); }
        (m.ullTotalPhys >> 20, m.ullAvailPhys >> 20)
    }
}
pub fn total_memory_mb() -> u64 { memory_mb().0 }

/// e.g. `10.0.26100`. The value may be capped for unmanifested programs; the app ships a manifest.
pub fn os_version() -> String {
    // SAFETY: the structure is zeroed and its size is set as required.
    unsafe {
        let mut v: OSVERSIONINFOW = std::mem::zeroed();
        v.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
        if GetVersionExW(&mut v) == 0 || v.dwMajorVersion < 10 { return "10.0.19045".into(); }
        format!("{}.{}.{}", v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber)
    }
}

pub fn free_space(path: &Path) -> Option<u64> {
    let mut p = path;
    while !p.exists() { p = p.parent()?; }
    let w = wide(p);
    let mut free = 0u64;
    // SAFETY: `w` is NUL terminated and outlives the call; null is allowed for unused outputs.
    let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
    (ok != 0).then_some(free)
}

pub fn high_contrast() -> bool {
    // SAFETY: the structure is zeroed, sized, and passed with its own size.
    unsafe {
        let mut h: HIGHCONTRASTW = std::mem::zeroed();
        h.cbSize = size_of::<HIGHCONTRASTW>() as u32;
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, (&raw mut h).cast(), 0) != 0 && h.dwFlags & HCF_HIGHCONTRASTON != 0
    }
}
pub fn reduced_motion() -> bool {
    let mut on: i32 = 1;
    // SAFETY: the call writes one BOOL.
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) != 0 && on == 0 }
}

/// A program that belongs to Windows, by its full path. By name alone, Windows would first look next to the launcher,
/// where a download folder may hold a fake one.
pub fn windows_tool(name: &str) -> std::path::PathBuf {
    let mut b = [0u16; 260];
    // SAFETY: the buffer and its length belong together.
    let n = unsafe { GetSystemWindowsDirectoryW(b.as_mut_ptr(), b.len() as u32) } as usize;
    let root = if n == 0 || n >= b.len() { std::path::PathBuf::from(r"C:\Windows") } else { String::from_utf16_lossy(&b[..n]).into() };
    if name == "explorer.exe" { root.join(name) } else { root.join("System32").join(name) }
}

/// Move a file to the Windows recycle bin. It stays where it is when that is not possible.
pub fn recycle(p: &Path) -> Result<()> { trash::delete(p).map_err(|_| Error::Io("Windows could not move the file to the recycle bin".into())) }

struct Process(HANDLE);
impl Process {
    fn open(pid: u32) -> Option<Self> {
        // SAFETY: plain call; a null handle means failure.
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        (!h.is_null()).then_some(Process(h))
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: the handle came from OpenProcess and is closed once.
        unsafe { CloseHandle(self.0); }
    }
}
fn ft(f: FILETIME) -> u64 { (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64 }

#[derive(Clone, Copy, Debug, Default)]
pub struct ProcessSample { pub memory_mb: u64, pub cpu_100ns: u64, pub created: u64 }

/// Read-only usage figures for a game process that NorthstarClient started.
pub fn sample_process(pid: u32) -> Option<ProcessSample> {
    let p = Process::open(pid)?;
    // SAFETY: valid handle; output structures are zeroed and sized.
    unsafe {
        let mut code = 0u32;
        if GetExitCodeProcess(p.0, &mut code) == 0 || code != 259 { return None; }
        let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        m.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        GetProcessMemoryInfo(p.0, &mut m, m.cb);
        let mut t: [FILETIME; 4] = std::mem::zeroed();
        let [c, e, k, u] = &mut t;
        GetProcessTimes(p.0, c, e, k, u);
        Some(ProcessSample { memory_mb: (m.WorkingSetSize >> 20) as u64, cpu_100ns: ft(t[2]) + ft(t[3]), created: ft(t[0]) })
    }
}
/// Close a process that NorthstarClient has just started to other programs: they can see it, measure it and end it, but not
/// read or write its memory or start code in it. Windows itself keeps full access. Programs with administrator rights can
/// still get around this.
pub fn keep_out(child: &std::process::Child) -> Result<()> {
    use std::os::windows::io::AsRawHandle;
    // Terminate, query and synchronise. "OW" also takes away the owner's right to change this list again.
    let rights = "0x121401";
    let list = wide(format!("D:P(A;;GA;;;SY)(A;;{rights};;;OW)(A;;{rights};;;BA)(A;;{rights};;;IU)"));
    let fail = |what: &str| Error::Io(format!("The game could not be closed to other programs ({what})"));
    let mut d: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: NUL-terminated text, a live handle with full access, and a descriptor that is freed once.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(list.as_ptr(), SDDL_REVISION_1, &mut d, std::ptr::null_mut()) == 0 { return Err(fail("access list")); }
        let ok = SetKernelObjectSecurity(child.as_raw_handle(), DACL_SECURITY_INFORMATION, d);
        let code = GetLastError();
        LocalFree(d.cast());
        if ok == 0 { return Err(fail(&format!("code {code}"))); }
    }
    Ok(())
}
pub fn process_is_java(pid: u32) -> bool {
    let Some(p) = Process::open(pid) else { return false };
    let mut buf = [0u16; 1024];
    let mut n = buf.len() as u32;
    // SAFETY: `n` holds the buffer length on input.
    if unsafe { QueryFullProcessImageNameW(p.0, 0, buf.as_mut_ptr(), &mut n) } == 0 { return false; }
    let s = String::from_utf16_lossy(&buf[..n as usize]).to_ascii_lowercase();
    s.ends_with("javaw.exe") || s.ends_with("java.exe")
}

/// Encrypt with a key that Windows keeps for the signed-in user, so other users and a copied disk can't read it.
/// Programs that run as the same user still can; no launcher can prevent that.
pub fn seal(plain: &[u8]) -> Result<Vec<u8>> { protect(plain, true).ok_or_else(|| Error::Io("Windows could not encrypt the file".into())) }
pub fn unseal(sealed: &[u8]) -> Result<Vec<u8>> { protect(sealed, false).ok_or_else(|| Error::Invalid("Windows could not decrypt the file. It belongs to another user or computer, or it was changed".into())) }
fn protect(data: &[u8], lock: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData};
    let purpose = b"NorthstarClient private file";
    let blob = |b: &[u8]| CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr().cast_mut() };
    let (input, extra) = (blob(data), blob(purpose));
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    // SAFETY: the inputs outlive the call and are only read; the output is copied, wiped and freed once.
    unsafe {
        let ok = if lock { CryptProtectData(&input, std::ptr::null(), &extra, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) } else { CryptUnprotectData(&input, std::ptr::null_mut(), &extra, std::ptr::null(), std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out) };
        if ok == 0 || out.pbData.is_null() { return None; }
        let s = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let v = s.to_vec();
        s.fill(0);
        LocalFree(out.pbData.cast());
        Some(v)
    }
}

/// Where sign-in secrets live. The real one is Windows Credential Manager; tests use memory.
pub trait SecretStore: Send + Sync {
    fn set(&self, key: &str, secret: &str) -> Result<()>;
    fn get(&self, key: &str) -> Result<Option<String>>;
    fn delete(&self, key: &str) -> Result<()>;
}

pub struct WindowsCredentials;
const CHUNK: usize = 2400; // Credential Manager allows 2560 bytes per entry.
fn target(key: &str, part: usize) -> Vec<u16> { wide(format!("NorthstarLauncher/{key}/{part}")) }

impl WindowsCredentials {
    fn read_part(key: &str, part: usize) -> Result<Option<Vec<u8>>> {
        let t = target(key, part);
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: on success `p` points to a credential that we copy from and free with CredFree.
        unsafe {
            if CredReadW(t.as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) == 0 {
                return match GetLastError() { 1168 => Ok(None), c => Err(Error::Auth(format!("Windows Credential Manager could not be read (code {c})"))) };
            }
            let c = &*p;
            let v = if c.CredentialBlob.is_null() { vec![] } else { std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec() };
            CredFree(p.cast());
            Ok(Some(v))
        }
    }
}
impl SecretStore for WindowsCredentials {
    fn set(&self, key: &str, secret: &str) -> Result<()> {
        self.delete(key)?;
        for (i, part) in secret.as_bytes().chunks(CHUNK).enumerate() {
            let mut t = target(key, i);
            let mut user = wide("Northstar");
            let mut blob = part.to_vec();
            // SAFETY: all pointers refer to live buffers for the duration of the call.
            let ok = unsafe {
                let mut c: CREDENTIALW = std::mem::zeroed();
                c.Type = CRED_TYPE_GENERIC;
                c.TargetName = t.as_mut_ptr();
                c.UserName = user.as_mut_ptr();
                c.CredentialBlob = blob.as_mut_ptr();
                c.CredentialBlobSize = blob.len() as u32;
                c.Persist = CRED_PERSIST_LOCAL_MACHINE;
                CredWriteW(&c, 0)
            };
            blob.fill(0);
            if ok == 0 {
                let code = unsafe { GetLastError() };
                let _ = self.delete(key);
                return Err(Error::Auth(format!("Windows Credential Manager refused to store the sign-in (code {code})")));
            }
        }
        Ok(())
    }
    fn get(&self, key: &str) -> Result<Option<String>> {
        let mut all = Vec::new();
        for i in 0..16 {
            match Self::read_part(key, i)? { Some(p) => all.extend(p), None => break }
        }
        if all.is_empty() { return Ok(None); }
        String::from_utf8(all).map(Some).map_err(|_| Error::Auth("The stored sign-in is damaged".into()))
    }
    fn delete(&self, key: &str) -> Result<()> {
        for i in 0..16 {
            // SAFETY: NUL-terminated target name.
            if unsafe { CredDeleteW(target(key, i).as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
                match unsafe { GetLastError() } { 1168 => break, c => return Err(Error::Auth(format!("Windows Credential Manager could not remove the sign-in (code {c})"))) }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct MemorySecrets(std::sync::Mutex<std::collections::HashMap<String, String>>);
impl SecretStore for MemorySecrets {
    fn set(&self, k: &str, s: &str) -> Result<()> { self.0.lock().unwrap().insert(k.into(), s.into()); Ok(()) }
    fn get(&self, k: &str) -> Result<Option<String>> { Ok(self.0.lock().unwrap().get(k).cloned()) }
    fn delete(&self, k: &str) -> Result<()> { self.0.lock().unwrap().remove(k); Ok(()) }
}

/// The top windows of a process on this desktop: handle, class, and whether it is one the player sees.
fn windows_of(pid: u32) -> Vec<(isize, String, bool)> {
    struct Search { pid: u32, found: Vec<(isize, String, bool)> }
    unsafe extern "system" fn each(h: windows_sys::Win32::Foundation::HWND, s: isize) -> i32 {
        // SAFETY: Windows passes on the pointer given to EnumWindows below, which lives until that call returns.
        let s = unsafe { &mut *(s as *mut Search) };
        let (mut pid, mut class) = (0, [0u16; 64]);
        // SAFETY: the handle comes from Windows, and both buffers are ours and have the length that is passed.
        unsafe {
            GetWindowThreadProcessId(h, &mut pid);
            if pid == s.pid {
                let n = GetClassNameW(h, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
                s.found.push((h as isize, String::from_utf16_lossy(&class[..n]), IsWindowVisible(h) != 0 && GetWindow(h, GW_OWNER).is_null()));
            }
        }
        1
    }
    let mut s = Search { pid, found: vec![] };
    // SAFETY: the callback matches the expected signature and only uses the pointer during this call.
    unsafe { EnumWindows(Some(each), (&raw mut s) as isize); }
    s.found
}
/// The same as a click on the close button of each window of a process. Returns how many windows were asked.
/// Not done with taskkill: Windows puts small indicator windows of its own ("UACâ€¦") into a game, and taskkill asks only those.
pub fn close_windows(pid: u32) -> usize {
    // SAFETY: a message without pointers. If the window is gone by now, the call fails and nothing else happens.
    windows_of(pid).into_iter().filter(|w| w.2 && !w.1.starts_with("UAC")).filter(|w| unsafe { PostMessageW(w.0 as _, WM_CLOSE, 0, 0) } != 0).count()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn credential_manager_round_trip() {
        let key = format!("test-{}", uuid::Uuid::new_v4());
        let secret = "x".repeat(6000);
        WindowsCredentials.set(&key, &secret).unwrap();
        assert_eq!(WindowsCredentials.get(&key).unwrap().as_deref(), Some(secret.as_str()));
        WindowsCredentials.set(&key, "short").unwrap();
        assert_eq!(WindowsCredentials.get(&key).unwrap().as_deref(), Some("short"));
        WindowsCredentials.delete(&key).unwrap();
        assert_eq!(WindowsCredentials.get(&key).unwrap(), None);
    }
    /// With this right an administrator gets past every access list, as `keep_out` says. Ordinary programs don't have it,
    /// so the test gives it up for its own process.
    fn give_up_debugging() {
        use windows_sys::Win32::Security::{AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY};
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
        // SAFETY: live buffers, one entry as announced, and a token that is closed once.
        unsafe {
            let mut token: HANDLE = std::ptr::null_mut();
            assert!(OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) != 0);
            let mut t = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: std::mem::zeroed(), Attributes: 0 }] };
            assert!(LookupPrivilegeValueW(std::ptr::null(), wide("SeDebugPrivilege").as_ptr(), &mut t.Privileges[0].Luid) != 0);
            assert!(AdjustTokenPrivileges(token, 0, &t, 0, std::ptr::null_mut(), std::ptr::null_mut()) != 0);
            CloseHandle(token);
        }
    }
    #[test]
    fn a_closed_process_can_be_watched_but_not_changed() {
        use std::os::windows::process::CommandExt;
        give_up_debugging();
        let ping = || std::process::Command::new(Path::new(&std::env::var("SystemRoot").unwrap()).join("System32/ping.exe")).args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).creation_flags(0x0800_0000).spawn().unwrap();
        let open = |c: &std::process::Child, rights: u32| { let h = unsafe { OpenProcess(rights, 0, c.id()) }; let ok = !h.is_null(); if ok { unsafe { CloseHandle(h); } } ok };
        // What injectors ask for: new thread, memory operation, read and write memory, copy handles, change this list, everything.
        let wanted = [0x2, 0x8, 0x10, 0x20, 0x40, 0x40000, 0x1FFFFF];
        let (mut a, mut b) = (ping(), ping());
        keep_out(&b).unwrap();
        let before: Vec<bool> = wanted.iter().map(|r| open(&a, *r)).collect();
        let after: Vec<bool> = wanted.iter().map(|r| open(&b, *r)).collect();
        let seen = sample_process(b.id()).is_some();
        let ended = std::process::Command::new("taskkill").args(["/PID", &b.id().to_string(), "/F"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).creation_flags(0x0800_0000).status().unwrap().success();
        let _ = (a.kill(), b.kill(), a.wait(), b.wait());
        assert!(before.iter().all(|x| *x), "an ordinary process is open: {before:?}");
        assert!(after.iter().all(|x| !*x), "the closed one is not: {after:?}");
        assert!(seen && ended);
    }
    #[test]
    fn sealed_data_is_unreadable_and_notices_changes() {
        let secret = b"Wren_Ashby 0123456789";
        let mut s = seal(secret).unwrap();
        assert!(!s.windows(10).any(|w| w == &secret[..10]));
        assert_eq!(unseal(&s).unwrap(), secret);
        let n = s.len() / 2;
        s[n] ^= 1;
        assert!(unseal(&s).is_err() && unseal(b"").is_err() && unseal(secret).is_err());
    }
    #[test]
    fn system_queries_answer() {
        assert!(memory_mb().0 > 512);
        assert!(free_space(Path::new("C:\\definitely\\missing")).unwrap() > 0);
        assert!(sample_process(std::process::id()).unwrap().memory_mb > 0);
        assert!(os_version().starts_with("10.0."));
        for t in ["explorer.exe", "notepad.exe", "taskkill.exe"] { assert!(windows_tool(t).is_absolute() && windows_tool(t).is_file(), "{t}"); }
    }
}
