//! Optional: "Playing NorthstarClient" in the player's Discord profile while a game runs.
//!
//! The launcher tells the Discord app on this computer through the Windows channel that Discord offers for this. There is
//! no sign-in and no request to a server. Discord answers with the name of its user, which is neither kept nor logged.
//! It hears the Minecraft version, the loader and the start time. It never hears the profile, the world or the server.
//! Everything runs on a thread of its own and never waits without an end, so that Discord can't hold up the game.
use crate::loaders::LoaderKind;
use crate::net::Http;
use serde_json::{Value, json};
use std::fs::{File, OpenOptions};
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows_sys::Win32::Storage::FileSystem::SECURITY_IDENTIFICATION;
use windows_sys::Win32::System::Pipes::PeekNamedPipe;

/// The application of this release at Discord. It is a public number, not a secret. Without one, the launcher does not
/// offer the status at all.
const APP_ID: Option<&str> = Some("1584541988810792972");
const SITE: &str = "https://northstarclient.web.app";
const STEP: Duration = Duration::from_millis(200);
const PATIENCE: Duration = Duration::from_secs(10);
/// Discord may be started later than the game.
const AGAIN: Duration = Duration::from_secs(15);
const MOST: usize = 256 << 10;
// Kinds of messages.
const HELLO: u32 = 0;
const MESSAGE: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

/// Which application speaks, and the name of Discord's channel without its number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link { app: String, pipe: String }
impl Link {
    pub fn new(app: &str, pipe: &str) -> Option<Self> { ((15..=20).contains(&app.len()) && app.bytes().all(|b| b.is_ascii_digit())).then(|| Link { app: app.into(), pipe: pipe.into() }) }
    /// The one of this build.
    pub fn own() -> Option<Self> { APP_ID.and_then(|a| Self::new(a, "discord-ipc-")) }
}

/// What others see. `started` is in seconds since 1970.
pub fn activity(game: &str, loader: LoaderKind, started: i64) -> Value {
    let mut v = json!({ "details": format!("Minecraft {game}"), "timestamps": { "start": started }, "buttons": [{ "label": "Get NorthstarClient", "url": SITE }], "instance": false });
    if loader != LoaderKind::Vanilla { v["state"] = json!(format!("With {}", loader.name())); }
    v
}

/// The status stays until this is dropped.
pub struct Shown(Arc<AtomicBool>);
impl Drop for Shown { fn drop(&mut self) { self.0.store(true, Ordering::Relaxed); } }

/// Show the status for a running game whenever the player has it switched on. None if this build has no application.
pub fn show(http: &Http, pid: u32, activity: Value) -> Option<Shown> {
    let (link, http, over) = (http.discord()?.clone(), http.clone(), Arc::new(AtomicBool::new(false)));
    let shown = Shown(over.clone());
    std::thread::spawn(move || {
        let over = || over.load(Ordering::Relaxed);
        let wanted = || !over() && http.privacy().discord;
        while !over() {
            if !wanted() { std::thread::sleep(STEP); continue; }
            // Not running, closed or not willing: try again later. There is nothing the player has to do about it.
            let _ = talk(&link, pid, &activity, &wanted);
            let t = Instant::now();
            while wanted() && t.elapsed() < AGAIN { std::thread::sleep(STEP); }
        }
    });
    Some(shown)
}

/// Returns when the status is no longer wanted. Closing the channel removes it.
fn talk(link: &Link, pid: u32, activity: &Value, wanted: &dyn Fn() -> bool) -> Result<()> {
    let mut c = Channel::open(&link.pipe)?;
    c.say(HELLO, json!({ "v": 1, "client_id": link.app }).to_string().as_bytes())?;
    let (t, mut ready) = (Instant::now(), false);
    while wanted() {
        while let Some((kind, text)) = c.hear()? {
            match kind {
                PING => c.say(PONG, &text)?,
                CLOSE => return Err(ErrorKind::ConnectionRefused.into()),
                MESSAGE if !ready && serde_json::from_slice::<Value>(&text).is_ok_and(|v| v["evt"] == "READY") => {
                    ready = true;
                    c.say(MESSAGE, json!({ "cmd": "SET_ACTIVITY", "args": { "pid": pid, "activity": activity }, "nonce": uuid::Uuid::new_v4().to_string() }).to_string().as_bytes())?;
                }
                _ => {}
            }
        }
        if !ready && t.elapsed() > PATIENCE { return Err(ErrorKind::TimedOut.into()); }
        std::thread::sleep(STEP);
    }
    Ok(())
}

struct Channel { file: File, got: Vec<u8> }
impl Channel {
    /// Whoever is on the other end may ask who we are, but can't act in our name.
    fn open(name: &str) -> Result<Self> {
        for n in 0..10 { if let Ok(file) = OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION).open(format!(r"\\.\pipe\{name}{n}")) { return Ok(Channel { file, got: vec![] }); } }
        Err(ErrorKind::NotFound.into())
    }
    fn say(&mut self, kind: u32, text: &[u8]) -> Result<()> {
        let mut m = Vec::with_capacity(8 + text.len());
        m.extend(kind.to_le_bytes());
        m.extend((text.len() as u32).to_le_bytes());
        m.extend(text);
        self.file.write_all(&m)
    }
    /// The next whole message, if it is already here. Reads only what has arrived, because a read can't be given up.
    fn hear(&mut self) -> Result<Option<(u32, Vec<u8>)>> {
        let mut n = 0;
        // SAFETY: the handle is open for as long as `self.file`, and `n` outlives the call. All other results are declined.
        if unsafe { PeekNamedPipe(self.file.as_raw_handle(), std::ptr::null_mut(), 0, std::ptr::null_mut(), &mut n, std::ptr::null_mut()) } == 0 { return Err(Error::last_os_error()); }
        if n > 0 {
            let mut b = vec![0; (n as usize).min(MOST)];
            let k = self.file.read(&mut b)?;
            self.got.extend(&b[..k]);
        }
        let word = |i: usize| self.got.get(i..i + 4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes);
        let (Some(kind), Some(len)) = (word(0), word(4)) else { return Ok(None) };
        let len = len as usize;
        if len > MOST { return Err(ErrorKind::InvalidData.into()); }
        if self.got.len() < 8 + len { return Ok(None); }
        let text = self.got[8..8 + len].to_vec();
        self.got.drain(..8 + len);
        Ok(Some((kind, text)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Privacy;
    use std::os::windows::io::FromRawHandle;
    use std::sync::RwLock;
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
    use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW};

    const APP: &str = "123456789012345678";
    /// A pretend Discord with a channel of its own, so that a real one on this computer hears nothing.
    fn discord(name: &str) -> Channel {
        let w = crate::sys::wide(format!(r"\\.\pipe\{name}0"));
        // SAFETY: `w` ends with a zero and outlives the call.
        let h = unsafe { CreateNamedPipeW(w.as_ptr(), PIPE_ACCESS_DUPLEX, 0, 4, 4096, 4096, 0, std::ptr::null()) };
        assert_ne!(h, INVALID_HANDLE_VALUE);
        // SAFETY: the handle is new and belongs to nobody else.
        Channel { file: unsafe { File::from_raw_handle(h) }, got: vec![] }
    }
    fn accept(c: &Channel) { unsafe { ConnectNamedPipe(c.file.as_raw_handle(), std::ptr::null_mut()) }; }
    fn hear(c: &mut Channel) -> (u32, Value) {
        let t = Instant::now();
        loop {
            if let Some((k, b)) = c.hear().unwrap() { return (k, serde_json::from_slice(&b).unwrap()); }
            assert!(t.elapsed() < Duration::from_secs(10), "nothing was said");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn hung_up(c: &mut Channel) { let t = Instant::now(); while c.hear().is_ok() { assert!(t.elapsed() < Duration::from_secs(5), "the channel stayed open"); std::thread::sleep(Duration::from_millis(10)); } }
    fn setup(on: bool) -> (String, Arc<RwLock<Privacy>>, Http) {
        let (name, p) = (format!("northstar-test-{}-", uuid::Uuid::new_v4().simple()), Arc::new(RwLock::new(Privacy { discord: on, ..Default::default() })));
        let http = Http::with_mock(p.clone(), "http://127.0.0.1:1".into()).with_discord(APP, &name);
        (name, p, http)
    }

    #[test]
    fn the_status_is_shown_and_goes_away_with_the_game() {
        let (name, _, http) = setup(true);
        let mut d = discord(&name);
        let shown = show(&http, 4321, activity("1.21.11", LoaderKind::Fabric, 1_700_000_000)).unwrap();
        accept(&d);
        assert_eq!(hear(&mut d), (HELLO, json!({ "v": 1, "client_id": APP })));
        // In two parts, as it can arrive.
        let ready = json!({ "cmd": "DISPATCH", "evt": "READY", "data": { "user": { "username": "someone" } } }).to_string();
        let mut m = [MESSAGE.to_le_bytes(), (ready.len() as u32).to_le_bytes()].concat();
        m.extend(ready.as_bytes());
        d.file.write_all(&m[..20]).unwrap();
        std::thread::sleep(STEP * 2);
        d.file.write_all(&m[20..]).unwrap();
        let (kind, v) = hear(&mut d);
        assert_eq!((kind, &v["cmd"], &v["args"]["pid"]), (MESSAGE, &json!("SET_ACTIVITY"), &json!(4321)));
        assert_eq!(v["args"]["activity"], json!({ "details": "Minecraft 1.21.11", "timestamps": { "start": 1_700_000_000 }, "buttons": [{ "label": "Get NorthstarClient", "url": SITE }], "instance": false, "state": "With Fabric" }));
        d.say(PING, b"{\"a\":1}").unwrap();
        assert_eq!(hear(&mut d), (PONG, json!({ "a": 1 })));
        drop(shown);
        hung_up(&mut d);
    }
    #[test]
    fn the_switch_works_while_the_game_runs() {
        let (name, p, http) = setup(false);
        let mut d = discord(&name);
        let _shown = show(&http, 1, activity("26.4", LoaderKind::Vanilla, 1)).unwrap();
        std::thread::sleep(STEP * 4);
        // Nobody has connected yet, or this would fail with "the other end is gone" or bring a message.
        assert!(d.hear().is_err() && d.got.is_empty(), "nothing is said while it is off");
        p.write().unwrap().discord = true;
        accept(&d);
        assert_eq!(hear(&mut d).0, HELLO);
        p.write().unwrap().discord = false;
        hung_up(&mut d);
    }
    #[test]
    fn nonsense_from_the_other_end_ends_the_talk() {
        for bad in [[MESSAGE.to_le_bytes(), u32::MAX.to_le_bytes()].concat(), [CLOSE.to_le_bytes(), 2u32.to_le_bytes(), *b"{}\0\0"].concat()] {
            let (name, _, http) = setup(true);
            let mut d = discord(&name);
            let _shown = show(&http, 1, activity("26.4", LoaderKind::Quilt, 1)).unwrap();
            accept(&d);
            hear(&mut d);
            d.file.write_all(&bad).unwrap();
            hung_up(&mut d);
        }
    }
    #[test]
    fn without_an_application_nothing_is_offered() {
        let http = Http::with_mock(Arc::default(), "http://127.0.0.1:1".into());
        assert!(http.discord().is_none() && show(&http, 1, Value::Null).is_none());
        assert!(Privacy::default().discord && !Privacy::all_off().discord);
        for bad in ["", "12345", "12345678901234567a", "123456789012345678901"] { assert!(Link::new(bad, "x").is_none()); }
        // A release with a mistyped number would silently show nothing.
        assert_eq!(Link::own().is_some(), APP_ID.is_some());
    }
}
