//! The private line between the launcher and the game it started.
//!
//! A Windows named pipe, not a network port: only the signed-in Windows user may open it, connections from other
//! computers are refused by Windows, the other end has to be the very process that NorthstarClient started, and it has to
//! know a random key that was handed to that process. Nothing a multiplayer server sends can reach it.
use crate::error::{Error, Result};
use crate::paths::{Paths, read_private, write_private};
use crate::sys::wide;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use uuid::Uuid;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows_sys::Win32::Security::{GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::IO::CancelIoEx;
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub const PROTOCOL: u32 = 1;
/// Environment variables that only the started game receives.
pub const ENV_PIPE: &str = "NORTHSTAR_PIPE";
pub const ENV_KEY: &str = "NORTHSTAR_KEY";
/// One for the screen, one for icons, one for badges, and spares while a closed connection is still being cleaned up.
const LINES: u32 = 5;
const MAX_REQUEST: u64 = 256 << 10;

/// Kept in the profile folder while the game runs, so that a reopened launcher can answer again.
#[derive(Clone, Serialize, Deserialize)]
pub struct Address { pub pipe: String, pub key: String }
impl Address {
    pub fn new() -> Self { let r = || Uuid::new_v4().simple().to_string(); Address { pipe: format!("northstar-{}", r()), key: format!("{}{}", r(), r()) } }
    pub fn env(&self) -> Vec<(String, String)> { vec![(ENV_PIPE.into(), self.pipe.clone()), (ENV_KEY.into(), self.key.clone())] }
    fn file(paths: &Paths, id: Uuid) -> PathBuf { paths.profile(id).join("line.json") }
    pub fn keep(&self, paths: &Paths, id: Uuid) -> Result<()> { write_private(&Self::file(paths, id), self) }
    pub fn kept(paths: &Paths, id: Uuid) -> Option<Self> { read_private::<Address>(&Self::file(paths, id)).ok().filter(|a| a.valid()) }
    pub fn forget(paths: &Paths, id: Uuid) { let _ = std::fs::remove_file(Self::file(paths, id)); }
    fn valid(&self) -> bool { let hex = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit()); self.pipe.strip_prefix("northstar-").is_some_and(|r| hex(r, 32)) && hex(&self.key, 64) }
}
impl Default for Address { fn default() -> Self { Self::new() } }

/// Answers one request. Runs on a background thread.
pub type Handler = Arc<dyn Fn(&Value) -> Value + Send + Sync>;

/// Listens until it is dropped.
pub struct Line { path: String, stop: Arc<AtomicBool>, pid: Arc<AtomicU32>, open: Open, threads: Vec<std::thread::JoinHandle<()>> }
/// Handles of the connections that are being served. A handle leaves the list before it is closed.
type Open = Arc<Mutex<Vec<isize>>>;
impl Line {
    pub fn open(a: &Address, handler: Handler) -> Result<Line> {
        if !a.valid() { return Err(Error::invalid("The address of the private channel is malformed")); }
        let mut l = Line { path: format!(r"\\.\pipe\{}", a.pipe), stop: Arc::default(), pid: Arc::default(), open: Arc::default(), threads: vec![] };
        let sec = Arc::new(Security::current_user()?);
        // The first one fails if another program already uses the name.
        let mut first = Some(create(&l.path, &sec, true)?);
        for n in 0..LINES {
            let (path, sec, stop, pid, key, h, open) = (l.path.clone(), sec.clone(), l.stop.clone(), l.pid.clone(), a.key.clone(), handler.clone(), l.open.clone());
            let mut pipe = first.take().or_else(|| create(&path, &sec, false).ok());
            let name = format!("game-line-{n}");
            let t = std::thread::Builder::new().name(name).spawn(move || {
                while !stop.load(Ordering::SeqCst) {
                    let Some(p) = pipe.take().or_else(|| create(&path, &sec, false).ok()) else { std::thread::sleep(std::time::Duration::from_millis(500)); continue };
                    // SAFETY: `p` is a pipe handle this thread owns; no overlapped structure is used.
                    let ok = unsafe { ConnectNamedPipe(p.0, std::ptr::null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED };
                    if ok && !stop.load(Ordering::SeqCst) { serve(p, &pid, &key, &h, &open); }
                }
            });
            l.threads.extend(t.ok());
        }
        Ok(l)
    }
    /// Only this process is answered. Until it is known, nobody is.
    pub fn allow(&self, pid: u32) { self.pid.store(pid, Ordering::SeqCst); }
}
impl Drop for Line {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.pid.store(0, Ordering::SeqCst);
        // The name is free only after every thread has closed its end, so wait for that. Both steps are repeated,
        // because a thread may be just between two connections. One that is still answering ends by itself later.
        let end = std::time::Instant::now() + std::time::Duration::from_secs(1);
        while self.threads.iter().any(|t| !t.is_finished()) && std::time::Instant::now() < end {
            {
                let o = self.open.lock().unwrap_or_else(|e| e.into_inner());
                // SAFETY: handles in the list are open, because they leave it under the same lock before they are closed.
                for h in o.iter() { unsafe { CancelIoEx(*h as HANDLE, std::ptr::null()); } }
            }
            // Wake the threads that wait for a connection.
            for _ in 0..LINES { if std::fs::OpenOptions::new().read(true).write(true).open(&self.path).is_err() { break; } }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

struct Pipe(HANDLE);
// SAFETY: a pipe handle may be used from any thread; each one is owned by a single thread at a time.
unsafe impl Send for Pipe {}
impl Drop for Pipe { fn drop(&mut self) { /* SAFETY: the handle is valid and owned by this value. */ unsafe { CloseHandle(self.0); } } }

fn create(path: &str, sec: &Security, first: bool) -> Result<Pipe> {
    let a = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sec.0, bInheritHandle: 0 };
    let w = wide(path);
    // SAFETY: the name is NUL terminated, and the descriptor lives as long as `sec`.
    let h = unsafe { CreateNamedPipeW(w.as_ptr(), PIPE_ACCESS_DUPLEX | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 }, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, LINES, 64 << 10, 64 << 10, 0, &a) };
    if h == INVALID_HANDLE_VALUE { return Err(Error::io("Could not open the private channel to the game", std::io::Error::last_os_error())); }
    Ok(Pipe(h))
}

/// One connection: a greeting with the key, then one JSON line per request and one per answer.
fn serve(p: Pipe, allowed: &AtomicU32, key: &str, h: &Handler, open: &Open) {
    let mut pid = 0;
    // SAFETY: the handle is a connected pipe and `pid` is a valid output.
    let known = unsafe { GetNamedPipeClientProcessId(p.0, &mut pid) } != 0;
    let want = allowed.load(Ordering::SeqCst);
    if !known || want == 0 || pid != want { return; }
    // SAFETY: ownership of the handle moves into the file, which closes it.
    let f = unsafe { std::fs::File::from_raw_handle(p.0 as _) };
    std::mem::forget(p);
    let Ok(mut out) = f.try_clone() else { return };
    let id = f.as_raw_handle() as isize;
    let mut rd = BufReader::new(f);
    struct Listed<'a>(&'a Open, isize);
    impl Drop for Listed<'_> { fn drop(&mut self) { self.0.lock().unwrap_or_else(|e| e.into_inner()).retain(|h| *h != self.1); } }
    open.lock().unwrap_or_else(|e| e.into_inner()).push(id);
    // Declared last, so it is dropped first.
    let _listed = Listed(open, id);
    let mut greeted = false;
    loop {
        if allowed.load(Ordering::SeqCst) != want { return; }
        let mut line = Vec::new();
        match (&mut rd).take(MAX_REQUEST).read_until(b'\n', &mut line) { Ok(n) if n > 0 && line.ends_with(b"\n") => {} _ => return }
        // The launcher stopped listening, or another game took over: this connection ends too.
        if allowed.load(Ordering::SeqCst) != want { return; }
        let Ok(req) = serde_json::from_slice::<Value>(&line) else { return };
        let answer = if greeted { h(&req) } else {
            if req["op"] != "hello" || !same(req["key"].as_str().unwrap_or(""), key) { return; }
            greeted = true;
            json!({ "ok": req["protocol"] == PROTOCOL, "protocol": PROTOCOL, "launcher": crate::VERSION, "error": if req["protocol"] == PROTOCOL { Value::Null } else { "The launcher and the in-game screen have different versions. Restart Minecraft from NorthstarClient.".into() } })
        };
        // Anything that ends up in the answer stays on one line, because JSON escapes line breaks.
        let mut b = answer.to_string().into_bytes();
        b.push(b'\n');
        if out.write_all(&b).is_err() { return; }
    }
}
/// Compares in the same time no matter where the first difference is.
fn same(a: &str, b: &str) -> bool { a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0 }

/// Full access for the current Windows user, and for nobody else.
struct Security(PSECURITY_DESCRIPTOR);
// SAFETY: the descriptor is never changed after it was created.
unsafe impl Send for Security {}
unsafe impl Sync for Security {}
impl Security {
    fn current_user() -> Result<Self> {
        let fail = |w: &str| Error::io(format!("Could not secure the private channel ({w})"), std::io::Error::last_os_error());
        // SAFETY: every buffer is sized as the calls ask, and everything that was opened or allocated is released.
        unsafe {
            let mut t: HANDLE = std::ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t) == 0 { return Err(fail("token")); }
            let mut n = 0;
            GetTokenInformation(t, TokenUser, std::ptr::null_mut(), 0, &mut n);
            let mut buf = vec![0u64; (n as usize).div_ceil(8).max(8)];
            let ok = GetTokenInformation(t, TokenUser, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, &mut n);
            CloseHandle(t);
            if ok == 0 { return Err(fail("user")); }
            let mut s = std::ptr::null_mut();
            if ConvertSidToStringSidW((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut s) == 0 { return Err(fail("user name")); }
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(s, (0..).take_while(|i| *s.add(*i) != 0).count()));
            LocalFree(s.cast());
            let mut d: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(format!("D:P(A;;GA;;;{sid})")).as_ptr(), SDDL_REVISION_1, &mut d, std::ptr::null_mut()) == 0 { return Err(fail("access list")); }
            Ok(Security(d))
        }
    }
}
impl Drop for Security { fn drop(&mut self) { /* SAFETY: allocated by Windows with LocalAlloc. */ unsafe { LocalFree(self.0.cast()); } } }

#[cfg(test)]
mod tests {
    use super::*;
    fn dial(a: &Address) -> std::io::Result<std::fs::File> {
        let path = format!(r"\\.\pipe\{}", a.pipe);
        for _ in 0..50 { match std::fs::OpenOptions::new().read(true).write(true).open(&path) { Err(e) if e.raw_os_error() == Some(231) => std::thread::sleep(std::time::Duration::from_millis(20)), r => return r } }
        Err(std::io::Error::other("busy"))
    }
    fn ask(f: &mut std::fs::File, v: Value) -> Option<Value> {
        f.write_all(format!("{v}\n").as_bytes()).ok()?;
        let mut l = String::new();
        BufReader::new(f).read_line(&mut l).ok()?;
        serde_json::from_str(&l).ok()
    }
    fn open() -> (Address, Line) { let a = Address::new(); let l = Line::open(&a, Arc::new(|r| json!({ "ok": true, "echo": r["op"] }))).unwrap(); (a, l) }

    #[test]
    fn only_the_started_process_with_the_key_is_answered() {
        let (a, l) = open();
        let hi = |k: &str| json!({ "op": "hello", "key": k, "protocol": PROTOCOL });
        // Before the game is known.
        assert!(dial(&a).map(|mut f| ask(&mut f, hi(&a.key))).ok().flatten().is_none());
        // Another process than the one that was started.
        l.allow(4);
        assert!(dial(&a).map(|mut f| ask(&mut f, hi(&a.key))).ok().flatten().is_none());
        l.allow(std::process::id());
        assert!(ask(&mut dial(&a).unwrap(), hi(&"0".repeat(64))).is_none());
        assert!(ask(&mut dial(&a).unwrap(), json!({ "op": "state" })).is_none(), "a request before the greeting");
        let mut f = dial(&a).unwrap();
        assert_eq!(ask(&mut f, hi(&a.key)).unwrap()["ok"], true);
        assert_eq!(ask(&mut f, json!({ "op": "state" })).unwrap()["echo"], "state");
        // Two lines at the same time.
        assert_eq!(ask(&mut dial(&a).unwrap(), hi(&a.key)).unwrap()["ok"], true);
        assert_eq!(ask(&mut dial(&a).unwrap(), json!({ "op": "hello", "key": a.key, "protocol": 99 })).unwrap()["ok"], false);
        // Closing the line also ends connections that are open.
        drop(l);
        assert!(ask(&mut f, json!({ "op": "state" })).is_none());
        // The same address can be opened again, although the other side still holds its end.
        let _again = Line::open(&a, Arc::new(|_| json!({ "ok": true }))).unwrap();
    }
    #[test]
    fn a_name_can_not_be_taken_twice_and_closing_frees_it() {
        let (a, l) = open();
        assert!(Line::open(&a, Arc::new(|_| Value::Null)).is_err());
        drop(l);
        let t = std::time::Instant::now();
        while dial(&a).is_ok() { assert!(t.elapsed().as_secs() < 5); std::thread::sleep(std::time::Duration::from_millis(20)); }
        assert!(!Address { pipe: r"x\..\evil".into(), key: a.key }.valid());
    }
    #[test]
    fn a_closed_line_is_free_at_once() {
        let (a, mut l) = open();
        for n in 0..300 {
            l.allow(std::process::id());
            let mut f = dial(&a).unwrap();
            if n % 2 == 0 { ask(&mut f, json!({ "op": "hello", "key": a.key, "protocol": PROTOCOL })).unwrap(); }
            drop(l);
            l = Line::open(&a, Arc::new(|_| Value::Null)).unwrap_or_else(|e| panic!("round {n}: {e}"));
        }
    }
    #[test]
    fn an_endless_request_is_cut_off() {
        let (a, l) = open();
        l.allow(std::process::id());
        let mut f = dial(&a).unwrap();
        ask(&mut f, json!({ "op": "hello", "key": a.key, "protocol": PROTOCOL })).unwrap();
        assert!(f.write_all(&vec![b'x'; 2 << 20]).is_err());
    }
    /// Windows' own view of who may open the pipe.
    #[test]
    fn the_access_list_names_one_user() {
        let s = Security::current_user().unwrap();
        // SAFETY: the descriptor is valid; the string is released by Windows when the test process ends.
        let t = unsafe {
            let mut w = std::ptr::null_mut();
            let mut n = 0;
            assert!(windows_sys::Win32::Security::Authorization::ConvertSecurityDescriptorToStringSecurityDescriptorW(s.0, SDDL_REVISION_1, windows_sys::Win32::Security::DACL_SECURITY_INFORMATION, &mut w, &mut n) != 0);
            String::from_utf16_lossy(std::slice::from_raw_parts(w, n as usize))
        };
        // Windows writes the built-in Administrator account as "LA" instead of its number. That is one user too.
        assert!(t.starts_with("D:P(A;;") && t.matches("(A;").count() == 1 && (t.contains(";S-1-5-21-") || t.contains(";S-1-12-1-") || t.contains(";LA)")), "{t}");
    }
}
