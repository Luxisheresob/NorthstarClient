//! A tiny HTTP server on 127.0.0.1 so tests never touch the internet.
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

#[derive(Clone)]
pub struct Canned { pub status: u16, pub body: Vec<u8>, pub location: Option<String>, pub slow: bool, pub truncate: bool }
impl Canned {
    pub fn ok(b: impl Into<Vec<u8>>) -> Self { Canned { status: 200, body: b.into(), location: None, slow: false, truncate: false } }
    pub fn status(s: u16, b: impl Into<Vec<u8>>) -> Self { Canned { status: s, ..Self::ok(b) } }
}
type Handler = Box<dyn FnMut(&str) -> Canned + Send>;
#[derive(Default)]
pub struct Routes { fixed: HashMap<String, Canned>, dynamic: HashMap<String, Handler>, /// Answers that depend on the query string.
    asked: HashMap<String, Handler>, pub log: Vec<(String, String)>, /// Request headers, in step with `log`.
    pub headers: Vec<String>, /// Below this path, what was written can be read and removed again.
    pub store: Option<String>, pub stored: HashMap<String, String> }
#[derive(Clone)]
pub struct Mock { pub base: String, pub routes: Arc<Mutex<Routes>> }

impl Mock {
    pub fn start() -> Self {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let routes = Arc::new(Mutex::new(Routes::default()));
        let r2 = routes.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let r = r2.clone();
                std::thread::spawn(move || {
                    let mut s = s;
                    let mut rd = BufReader::new(s.try_clone().unwrap());
                    let mut first = String::new();
                    if rd.read_line(&mut first).unwrap_or(0) == 0 { return; }
                    let (method, path) = (first.split(' ').next().unwrap_or("").to_owned(), first.split(' ').nth(1).unwrap_or("").to_owned());
                    let (mut len, mut heads) = (0usize, String::new());
                    loop {
                        let mut h = String::new();
                        if rd.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() { break; }
                        heads.push_str(&h);
                        if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") { len = v.trim().parse().unwrap(); }
                    }
                    let mut body = vec![0; len];
                    let _ = rd.read_exact(&mut body);
                    let body = String::from_utf8_lossy(&body).into_owned();
                    let key = path.split('?').next().unwrap().to_owned();
                    let c = {
                        let mut g = r.lock().unwrap();
                        g.log.push((path.clone(), body.clone()));
                        g.headers.push(heads);
                        if g.store.as_ref().is_some_and(|s| key.starts_with(s)) { match method.as_str() {
                            "PUT" => { g.stored.insert(key, body); Canned::status(204, "") }
                            "DELETE" => { g.stored.remove(&key); Canned::ok("null") }
                            _ => Canned::ok(g.stored.get(&key).cloned().unwrap_or("null".into())),
                        } } else if let Some(h) = g.asked.get_mut(&key) { h(&path) } else { match g.dynamic.get_mut(&key) { Some(h) => h(&body), None => g.fixed.get(&key).cloned().unwrap_or(Canned::status(404, "")) } }
                    };
                    let loc = c.location.map(|l| format!("Location: {l}\r\n")).unwrap_or_default();
                    let _ = write!(s, "HTTP/1.1 {} X\r\nContent-Length: {}\r\n{loc}Connection: close\r\n\r\n", c.status, c.body.len());
                    if c.slow {
                        for b in c.body.chunks(1024) { if s.write_all(b).is_err() { break; } std::thread::sleep(Duration::from_millis(20)); }
                    } else { let n = if c.truncate { c.body.len() / 2 } else { c.body.len() }; let _ = s.write_all(&c.body[..n]); }
                });
            }
        });
        Mock { base, routes }
    }
    /// `url` without the scheme, e.g. `cdn.modrinth.com/a.jar`.
    pub fn on(&self, url: &str, c: Canned) { self.routes.lock().unwrap().fixed.insert(format!("/{url}"), c); }
    #[allow(dead_code)]
    pub fn on_fn(&self, url: &str, f: impl FnMut(&str) -> Canned + Send + 'static) { self.routes.lock().unwrap().dynamic.insert(format!("/{url}"), Box::new(f)); }
    #[allow(dead_code)]
    pub fn on_query(&self, url: &str, f: impl FnMut(&str) -> Canned + Send + 'static) { self.routes.lock().unwrap().asked.insert(format!("/{url}"), Box::new(f)); }
    /// A badge list at `badges.example.test`, with the switch on.
    #[allow(dead_code)]
    pub fn badges(&self) -> northstar_core::net::Http {
        self.routes.lock().unwrap().store = Some("/badges.example.test/v1/".into());
        let p = northstar_core::settings::Privacy { badges: true, ..Default::default() };
        northstar_core::net::Http::with_mock(Arc::new(RwLock::new(p)), self.base.clone()).with_badges("https://badges.example.test")
    }
    #[allow(dead_code)]
    pub fn hits(&self, part: &str) -> usize { self.routes.lock().unwrap().log.iter().filter(|l| l.0.contains(part)).count() }
    pub fn http(&self) -> northstar_core::net::Http { northstar_core::net::Http::with_mock(Arc::new(RwLock::new(Default::default())), self.base.clone()) }
}

pub struct Temp(pub PathBuf);
impl Temp {
    #[allow(dead_code, clippy::new_without_default)]
    pub fn new() -> Self { let p = std::env::temp_dir().join(format!("northstar-test-{}", uuid::Uuid::new_v4())); std::fs::create_dir_all(&p).unwrap(); Temp(p) }
    #[allow(dead_code)]
    pub fn paths(&self) -> northstar_core::paths::Paths { northstar_core::paths::Paths::at(self.0.join("data")).unwrap() }
}
impl Drop for Temp { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

#[allow(dead_code)]
pub fn zip(path: &std::path::Path, files: &[(&str, &[u8])]) {
    let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for (n, b) in files { z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(b).unwrap(); }
    z.finish().unwrap();
}
#[allow(dead_code)]
pub fn sha1(b: &[u8]) -> String { northstar_core::net::hash_reader(b, |_| Ok(())).unwrap().1.sha1 }
#[allow(dead_code)]
pub fn sha512(b: &[u8]) -> String { northstar_core::net::hash_reader(b, |_| Ok(())).unwrap().1.sha512 }
