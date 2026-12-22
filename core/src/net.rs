//! All network traffic goes through here. Each request names the service it is for, which decides
//! (a) which HTTPS hosts are allowed, also after redirects, and (b) whether the player has it switched on.
use crate::error::{Error, Result};
use crate::jobs::{Cancel, JobCtx};
use crate::settings::Privacy;
use serde::de::DeserializeOwned;
use sha1::{Digest, Sha1};
use sha2::{Sha256, Sha512};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use url::Url;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Service { Mojang, Loaders, Modrinth, ModrinthImages, CuratedList, Microsoft, LauncherUpdates, Access, Badges }

impl Service {
    pub const ALL: [Service; 9] = [Service::Mojang, Service::Loaders, Service::Modrinth, Service::ModrinthImages, Service::CuratedList, Service::Microsoft, Service::LauncherUpdates, Service::Access, Service::Badges];
    pub fn name(self) -> &'static str {
        match self {
            Service::Mojang => "Mojang game files",
            Service::Loaders => "Fabric and Quilt",
            Service::Modrinth => "Modrinth catalogue",
            Service::ModrinthImages => "Modrinth project images",
            Service::CuratedList => "OneClient curated list",
            Service::Microsoft => "Microsoft sign-in",
            Service::LauncherUpdates => "NorthstarClient updates",
            Service::Access => "Launcher access requests",
            Service::Badges => "Player badge",
        }
    }
    pub fn hosts(self) -> &'static [&'static str] {
        match self {
            Service::Mojang => &["piston-meta.mojang.com", "launchermeta.mojang.com", "piston-data.mojang.com", "launcher.mojang.com", "libraries.minecraft.net", "resources.download.minecraft.net"],
            Service::Loaders => &["meta.fabricmc.net", "maven.fabricmc.net", "meta.quiltmc.org", "maven.quiltmc.org"],
            Service::Modrinth => &["api.modrinth.com", "cdn.modrinth.com"],
            Service::ModrinthImages => &["cdn.modrinth.com"],
            Service::CuratedList => &["raw.githubusercontent.com", "api.github.com"],
            Service::Microsoft => &["login.microsoftonline.com", "user.auth.xboxlive.com", "xsts.auth.xboxlive.com", "api.minecraftservices.com"],
            Service::LauncherUpdates => crate::updates::RELEASE_HOSTS,
            // One address, fixed when the program is built. `Http::check` compares it.
            Service::Access | Service::Badges => &[],
        }
    }
    /// `None` means the service is only contacted as part of something the player starts and has no switch.
    pub fn enabled(self, p: &Privacy) -> bool {
        match self {
            Service::Modrinth => p.modrinth,
            Service::ModrinthImages => p.modrinth && p.images,
            Service::CuratedList => p.curated,
            Service::LauncherUpdates => p.update_checks,
            Service::Access => p.access,
            Service::Badges => p.badges,
            _ => true,
        }
    }
}

/// HTTPS only, default port, no embedded credentials, exact host match.
pub fn check_url(service: Service, raw: &str) -> Result<Url> {
    let url = Url::parse(raw).map_err(|_| Error::Blocked("a download address is malformed".into()))?;
    let host = url.host_str().unwrap_or("");
    if url.scheme() != "https" || url.port().is_some() || !url.username().is_empty() || url.password().is_some() {
        return Err(Error::Blocked(format!("{host} must be reached over plain HTTPS")));
    }
    if !service.hosts().contains(&host) {
        return Err(Error::Blocked(format!("{host} is not an approved server for {}", service.name())));
    }
    Ok(url)
}

/// What a finished download must look like.
#[derive(Clone, Debug, Default)]
pub struct Expect {
    pub size: Option<u64>,
    pub sha1: Option<String>,
    pub sha256: Option<String>,
    pub sha512: Option<String>,
}
impl Expect {
    pub fn sha1(hash: &str, size: Option<u64>) -> Self { Expect { size, sha1: Some(hash.to_ascii_lowercase()), ..Default::default() } }
    pub fn has_hash(&self) -> bool { self.sha1.is_some() || self.sha256.is_some() || self.sha512.is_some() }
    pub fn verify(&self, size: u64, h: &Hashes) -> Result<()> {
        if self.size.is_some_and(|s| s != size) {
            return Err(Error::Integrity(format!("expected {} bytes, got {size}", self.size.unwrap())));
        }
        for (want, got, name) in [(&self.sha1, &h.sha1, "SHA-1"), (&self.sha256, &h.sha256, "SHA-256"), (&self.sha512, &h.sha512, "SHA-512")] {
            if want.as_ref().is_some_and(|w| !w.eq_ignore_ascii_case(got)) {
                return Err(Error::Integrity(format!("the {name} checksum does not match the published one")));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hashes { pub sha1: String, pub sha256: String, pub sha512: String }

pub fn hash_reader(mut r: impl Read, mut on: impl FnMut(&[u8]) -> Result<()>) -> Result<(u64, Hashes)> {
    let (mut a, mut b, mut c) = (Sha1::new(), Sha256::new(), Sha512::new());
    let mut buf = vec![0u8; 64 * 1024];
    let mut n = 0u64;
    loop {
        let k = r.read(&mut buf).map_err(|e| match e.raw_os_error() {
            Some(_) => Error::io("Could not read data", e),
            None => Error::Network(e.to_string()),
        })?;
        if k == 0 { break; }
        a.update(&buf[..k]); b.update(&buf[..k]); c.update(&buf[..k]);
        n += k as u64;
        on(&buf[..k])?;
    }
    Ok((n, Hashes { sha1: hex::encode(a.finalize()), sha256: hex::encode(b.finalize()), sha512: hex::encode(c.finalize()) }))
}
pub fn hash_file(p: &Path) -> Result<(u64, Hashes)> {
    let f = fs::File::open(p).map_err(|e| Error::io(format!("Could not open {}", p.display()), e))?;
    hash_reader(f, |_| Ok(()))
}
fn sha1_file(p: &Path) -> std::io::Result<String> {
    let mut f = fs::File::open(p)?;
    let mut h = Sha1::new();
    std::io::copy(&mut f, &mut h)?;
    Ok(hex::encode(h.finalize()))
}
/// Does the file on disk already satisfy `e`? `full` also recomputes the checksum.
pub fn already_valid(p: &Path, e: &Expect, full: bool) -> bool {
    let Ok(m) = fs::metadata(p) else { return false };
    if !m.is_file() || e.size.is_some_and(|s| s != m.len()) { return false; }
    if !full && e.size.is_some() { return true; }
    match (&e.sha1, e.has_hash()) {
        (Some(s), _) => sha1_file(p).is_ok_and(|h| h.eq_ignore_ascii_case(s)),
        (None, true) => hash_file(p).is_ok_and(|(n, h)| e.verify(n, &h).is_ok()),
        _ => true,
    }
}

const MAX_JSON: u64 = 48 * 1024 * 1024;
const MAX_FILE: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Clone)]
pub struct Http {
    agent: ureq::Agent,
    privacy: Arc<RwLock<Privacy>>,
    /// Modrinth answers of the last few minutes, so going back to a page does not ask again.
    recent: Option<Arc<Mutex<Recent>>>,
    /// Tests send every (already validated) request to a local mock server instead.
    reroute: Option<String>,
    /// The access service of this build, if there is one.
    access: Option<Url>,
    /// The list of players with a badge, if this build has one.
    badges: Option<Url>,
    /// This build's application at Discord, if it has one. Nothing is sent to it from here: see `discord`.
    discord: Option<crate::discord::Link>,
    /// Launcher updates have to be signed with this key. Without one, this build does not look for any.
    release_key: Option<String>,
}
#[derive(Default)]
struct Recent { map: std::collections::HashMap<String, (Instant, Vec<u8>)>, bytes: usize }
const RECENT_FOR: Duration = Duration::from_secs(300);

pub struct Reply { pub status: u16, pub body: Vec<u8> }

impl Http {
    pub fn new(privacy: Arc<RwLock<Privacy>>) -> Self {
        let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let agent = ureq::Agent::config_builder()
            .user_agent(format!("NorthstarClient/{} (Windows; unofficial)", crate::VERSION))
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .max_idle_connections_per_host(12)
            .tls_config(tls)
            .build()
            .new_agent();
        Http { agent, privacy, recent: Some(Arc::default()), reroute: None, access: crate::access::address(), badges: crate::badges::address(), discord: crate::discord::Link::own(), release_key: crate::updates::PUBLIC_KEY.map(str::to_owned) }
    }
    /// For tests: `https://host/path` becomes `{base}/host/path` after all policy checks.
    pub fn with_mock(privacy: Arc<RwLock<Privacy>>, base: String) -> Self {
        Http { reroute: Some(base), recent: None, access: None, badges: None, discord: None, release_key: None, ..Self::new(privacy) }
    }
    /// For tests: pretend that the build has this access service.
    pub fn with_access(self, url: &str) -> Self { Http { access: crate::access::parse(url), ..self } }
    pub fn access(&self) -> Option<&Url> { self.access.as_ref() }
    /// For tests: pretend that the build has this badge list.
    pub fn with_badges(self, url: &str) -> Self { Http { badges: crate::access::parse(url), ..self } }
    pub fn badges(&self) -> Option<&Url> { self.badges.as_ref() }
    /// For tests: pretend that the build has this application, and that Discord's channel has this name.
    pub fn with_discord(self, app: &str, pipe: &str) -> Self { Http { discord: crate::discord::Link::new(app, pipe), ..self } }
    pub fn discord(&self) -> Option<&crate::discord::Link> { self.discord.as_ref() }
    /// For tests: pretend that the build accepts updates signed with this key.
    pub fn with_release_key(self, key: &str) -> Self { Http { release_key: Some(key.into()), ..self } }
    pub fn release_key(&self) -> Option<&str> { self.release_key.as_deref() }
    fn check(&self, s: Service, raw: &str) -> Result<Url> {
        let own = match s { Service::Access => &self.access, Service::Badges => &self.badges, _ => return check_url(s, raw) };
        Url::parse(raw).ok().filter(|u| own.as_ref().is_some_and(|a| a.origin() == u.origin()) && u.username().is_empty() && u.password().is_none()).ok_or_else(|| Error::Blocked(format!("that is not an address of this build for: {}", s.name())))
    }
    pub fn privacy(&self) -> Privacy { self.privacy.read().unwrap_or_else(|e| e.into_inner()).clone() }
    /// Forget remembered catalogue answers.
    pub fn forget_recent(&self) { if let Some(r) = &self.recent { *r.lock().unwrap_or_else(|e| e.into_inner()) = Recent::default(); } }
    pub fn recent_bytes(&self) -> u64 { self.recent.as_ref().map(|r| r.lock().unwrap_or_else(|e| e.into_inner()).bytes as u64).unwrap_or(0) }

    fn gate(&self, s: Service) -> Result<()> {
        if s.enabled(&self.privacy.read().unwrap_or_else(|e| e.into_inner())) { Ok(()) } else {
            Err(Error::Setup(format!("{} is switched off in Settings › Privacy", s.name())))
        }
    }
    fn target(&self, u: &Url) -> String {
        match &self.reroute {
            Some(b) => format!("{b}/{}{}{}", u.host_str().unwrap_or(""), u.path(), u.query().map(|q| format!("?{q}")).unwrap_or_default()),
            None => u.to_string(),
        }
    }
    fn net_err(u: &Url, e: ureq::Error) -> Error { Error::Network(format!("{}: {e}", u.host_str().unwrap_or("server"))) }

    /// GET following at most five redirects, re-checking the host each time.
    fn open(&self, s: Service, raw: &str, body_secs: u64) -> Result<(Url, ureq::http::Response<ureq::Body>)> {
        self.gate(s)?;
        let mut url = check_url(s, raw)?;
        for _ in 0..5 {
            let res = self.agent.get(self.target(&url)).config().timeout_recv_body(Some(Duration::from_secs(body_secs))).build().call().map_err(|e| Self::net_err(&url, e))?;
            let code = res.status().as_u16();
            if matches!(code, 301 | 302 | 303 | 307 | 308) {
                let loc = res.headers().get("location").and_then(|v| v.to_str().ok()).ok_or_else(|| Error::invalid("The server sent an empty redirect"))?;
                url = check_url(s, url.join(loc).map_err(|_| Error::Blocked("a redirect address is malformed".into()))?.as_str())?;
                continue;
            }
            if !(200..300).contains(&code) {
                return Err(Error::Http { status: code, host: url.host_str().unwrap_or("").into() });
            }
            return Ok((url, res));
        }
        Err(Error::Network("too many redirects".into()))
    }

    fn retrying<T>(&self, cancel: &Cancel, f: impl Fn() -> Result<T>) -> Result<T> {
        let mut delay = 400;
        for attempt in 0.. {
            cancel.check()?;
            match f() {
                Err(e) if e.is_transient() && attempt < 3 => {
                    let wait = if matches!(e, Error::Http { status: 429, .. }) { 5000 } else { delay };
                    cancel.sleep(Duration::from_millis(wait))?;
                    delay *= 3;
                }
                r => return r,
            }
        }
        unreachable!()
    }

    pub fn get_bytes(&self, s: Service, url: &str, max: u64, cancel: &Cancel) -> Result<Vec<u8>> {
        self.retrying(cancel, || {
            let (u, res) = self.open(s, url, 60)?;
            let mut v = Vec::new();
            res.into_body().into_reader().take(max + 1).read_to_end(&mut v).map_err(|e| Error::Network(format!("{}: {e}", u.host_str().unwrap_or(""))))?;
            if v.len() as u64 > max { return Err(Error::Blocked("the server sent far more data than expected".into())); }
            Ok(v)
        })
    }
    pub fn get_json<T: DeserializeOwned>(&self, s: Service, url: &str, cancel: &Cancel) -> Result<T> {
        let memo = self.recent.as_ref().filter(|_| s == Service::Modrinth);
        if let Some(m) = memo {
            self.gate(s)?;
            if let Some((t, b)) = m.lock().unwrap_or_else(|e| e.into_inner()).map.get(url) { if t.elapsed() < RECENT_FOR { return Ok(serde_json::from_slice(b)?); } }
        }
        let b = self.get_bytes(s, url, MAX_JSON, cancel)?;
        let v = serde_json::from_slice(&b)?;
        if let Some(m) = memo {
            let mut r = m.lock().unwrap_or_else(|e| e.into_inner());
            r.map.retain(|_, (t, _)| t.elapsed() < RECENT_FOR);
            if r.map.len() > 150 || r.map.values().map(|x| x.1.len()).sum::<usize>() > 24 << 20 { r.map.clear(); }
            r.map.insert(url.into(), (Instant::now(), b));
            r.bytes = r.map.values().map(|x| x.1.len()).sum();
        }
        Ok(v)
    }

    /// POST without automatic retries or redirects. Returns the reply whatever its status.
    pub fn post(&self, s: Service, url: &str, content_type: &str, body: &[u8]) -> Result<Reply> {
        self.gate(s)?;
        let u = self.check(s, url)?;
        let res = self.agent.post(self.target(&u)).header("Content-Type", content_type).header("Accept", "application/json").send(body).map_err(|e| Self::net_err(&u, e))?;
        Self::reply(&u, res)
    }
    pub fn get_authorized(&self, s: Service, url: &str, bearer: &str) -> Result<Reply> {
        self.gate(s)?;
        let u = check_url(s, url)?;
        let res = self.agent.get(self.target(&u)).header("Authorization", format!("Bearer {bearer}")).call().map_err(|e| Self::net_err(&u, e))?;
        Self::reply(&u, res)
    }
    /// One try, without redirects. Returns the reply whatever its status.
    pub fn get(&self, s: Service, url: &str) -> Result<Reply> {
        self.gate(s)?;
        let u = self.check(s, url)?;
        let res = self.agent.get(self.target(&u)).call().map_err(|e| Self::net_err(&u, e))?;
        Self::reply(&u, res)
    }
    pub fn put(&self, s: Service, url: &str, body: &[u8]) -> Result<Reply> {
        self.gate(s)?;
        let u = self.check(s, url)?;
        let res = self.agent.put(self.target(&u)).header("Content-Type", "application/json").send(body).map_err(|e| Self::net_err(&u, e))?;
        Self::reply(&u, res)
    }
    /// Not stopped by the switch: what was shared has to go when the player switches a service off.
    pub fn delete(&self, s: Service, url: &str) -> Result<Reply> {
        let u = self.check(s, url)?;
        let res = self.agent.delete(self.target(&u)).call().map_err(|e| Self::net_err(&u, e))?;
        Self::reply(&u, res)
    }
    fn reply(u: &Url, res: ureq::http::Response<ureq::Body>) -> Result<Reply> {
        let status = res.status().as_u16();
        let mut body = Vec::new();
        res.into_body().into_reader().take(MAX_JSON).read_to_end(&mut body).map_err(|e| Error::Network(format!("{}: {e}", u.host_str().unwrap_or(""))))?;
        Ok(Reply { status, body })
    }

    /// Download to a temporary file in `staging`, verify it, then move it to `dest` in one step.
    /// `dest` is never touched unless the whole file arrived and matched `expect`.
    pub fn download(&self, s: Service, url: &str, dest: &Path, staging: &Path, expect: &Expect, ctx: &JobCtx) -> Result<Hashes> {
        self.retrying(&ctx.cancel, || {
            let mut counted = 0u64;
            let tmp = staging.join(format!("{}.part", uuid::Uuid::new_v4().simple()));
            let res = (|| {
                // Allow at least 20 KB/s before giving up on a stalled transfer.
                let secs = 60 + expect.size.unwrap_or(200 * 1024 * 1024) / 20_000;
                let (_, res) = self.open(s, url, secs)?;
                let limit = expect.size.unwrap_or(MAX_FILE);
                fs::create_dir_all(staging).map_err(|e| Error::io("Could not create the staging folder", e))?;
                let mut f = fs::File::create(&tmp).map_err(|e| Error::io("Could not create a temporary file", e))?;
                let (n, h) = hash_reader(res.into_body().into_reader(), |chunk| {
                    ctx.check()?;
                    counted += chunk.len() as u64;
                    ctx.add_bytes(chunk.len() as u64);
                    if counted > limit { return Err(Error::Integrity("the server sent more data than expected".into())); }
                    f.write_all(chunk).map_err(|e| Error::io("Could not write the download", e))
                })?;
                expect.verify(n, &h)?;
                f.sync_data().map_err(|e| Error::io("Could not finish the download", e))?;
                drop(f);
                if let Some(p) = dest.parent() { fs::create_dir_all(p).map_err(|e| Error::io("Could not create a folder", e))?; }
                // Another worker may have produced the identical file in the meantime.
                fs::rename(&tmp, dest).or_else(|e| if already_valid(dest, expect, true) && expect.has_hash() { Ok(()) } else { Err(e) })
                    .map_err(|e| Error::io(format!("Could not save {}", dest.display()), e))?;
                Ok(h)
            })();
            if res.is_err() {
                ctx.sub_bytes(counted);
            }
            let _ = fs::remove_file(&tmp);
            res
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_expected_https_hosts() {
        assert!(check_url(Service::Modrinth, "https://cdn.modrinth.com/data/a/b.jar").is_ok());
        for bad in [
            "http://cdn.modrinth.com/a", "https://cdn.modrinth.com.evil.example/a", "https://evil.example/cdn.modrinth.com",
            "https://user:pw@cdn.modrinth.com/a", "https://cdn.modrinth.com:8443/a", "file:///C:/x", "https://libraries.minecraft.net/a", "nonsense",
        ] {
            assert!(check_url(Service::Modrinth, bad).is_err(), "{bad}");
        }
    }
}
