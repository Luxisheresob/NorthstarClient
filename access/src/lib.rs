//! Optional email access approval. A person proves that an address is theirs, an administrator approves or
//! rejects the request, and the person is told the outcome. This has nothing to do with Minecraft accounts:
//! it neither replaces the Microsoft sign-in nor the ownership check.
//!
//! Every secret (code, ticket, session, approval token) is random, expires, and is stored only as a SHA-256
//! hash. Answers never reveal whether an address is already known.
pub mod config;
pub mod mail;

use config::Config;
use mail::{Mail, Mailer};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

const MIN: i64 = 60;
const DAY: i64 = 24 * 3600;
/// How long things stay valid.
pub const CODE_FOR: i64 = 15 * MIN;
pub const APPROVAL_FOR: i64 = 3 * DAY;
pub const ADMIN_FOR: i64 = 8 * 3600;
const SESSION_FOR: i64 = 180 * DAY;
/// Rejected addresses are forgotten after this time.
const REJECTED_FOR: i64 = 90 * DAY;
const TRIES: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status { Pending, Approved, Rejected }
impl Status { fn word(self) -> &'static str { match self { Status::Pending => "pending", Status::Approved => "approved", Status::Rejected => "rejected" } } }

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Person { id: String, email: String, status: Status, requested: i64, #[serde(default)] decided: Option<i64>,
    /// Whether the last message about this request reached the mail server.
    #[serde(default)] told: bool }
#[derive(Clone, Serialize, Deserialize)]
struct Secret { hash: String, until: i64, /// The person it belongs to.
    id: String }
/// An address that still has to be proven.
#[derive(Clone, Serialize, Deserialize)]
struct Proof { ticket: String, code: String, email: String, until: i64, tries: u32 }
#[derive(Default, Serialize, Deserialize)]
struct Store { #[serde(default)] people: Vec<Person>, #[serde(default)] sessions: Vec<Secret>, #[serde(default)] approvals: Vec<Secret>, #[serde(default)] proofs: Vec<Proof> }

#[derive(Default)]
struct Admin { codes: Vec<Proof>, sessions: Vec<(String, i64)> }

pub struct Request<'a> { pub method: &'a str, pub path: &'a str, pub body: &'a [u8], pub ip: &'a str, pub cookie: Option<&'a str>, pub origin: Option<&'a str> }
pub struct Reply { pub status: u16, pub kind: &'static str, pub body: Vec<u8>, pub cookie: Option<String> }
impl Reply {
    fn json(status: u16, v: Value) -> Reply { Reply { status, kind: "application/json", body: v.to_string().into_bytes(), cookie: None } }
    fn no(status: u16, why: &str) -> Reply { Reply::json(status, json!({ "error": why })) }
    fn file(kind: &'static str, b: &[u8]) -> Reply { Reply { status: 200, kind, body: b.to_vec(), cookie: None } }
}

/// A usable address in lower case, or nothing. Display names and line breaks are refused.
pub fn address(s: &str) -> Option<String> {
    let s = s.trim();
    if s.len() > 254 || !s.is_ascii() || s.bytes().any(|b| b.is_ascii_control() || b" <>,;:\"()[]\\".contains(&b)) { return None; }
    let (user, host) = s.rsplit_once('@')?;
    if user.is_empty() || user.len() > 64 || !host.contains('.') { return None; }
    s.parse::<lettre::Address>().ok().map(|a| a.to_string().to_lowercase())
}
fn hash(s: &str) -> String { hex::encode(Sha256::digest(s.as_bytes())) }
/// 244 random bits from the operating system.
fn token() -> String { format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple()) }
fn six() -> String { format!("{:06}", (uuid::Uuid::new_v4().as_u128() & 0x3fff_ffff_ffff_ffff) % 1_000_000) }
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

pub struct Service {
    cfg: Config,
    mailer: Box<dyn Mailer>,
    store: Mutex<Store>,
    admin: Mutex<Admin>,
    /// Times of recent attempts by key. Addresses appear only as hashes.
    recent: Mutex<HashMap<String, Vec<i64>>>,
    clock: Box<dyn Fn() -> i64 + Send + Sync>,
}

impl Service {
    pub fn new(cfg: Config, mailer: Box<dyn Mailer>, clock: Box<dyn Fn() -> i64 + Send + Sync>) -> Result<Service, String> {
        std::fs::create_dir_all(&cfg.data).map_err(|_| "The data folder can't be created")?;
        let f = cfg.data.join("access.json");
        let store = match std::fs::read(&f) { Ok(b) => serde_json::from_slice(&b).map_err(|_| "access.json is damaged. Restore it from a backup, or move it away to start empty.")?, Err(e) if e.kind() == std::io::ErrorKind::NotFound => Store::default(), Err(_) => return Err("access.json can't be read".into()) };
        Ok(Service { cfg, mailer, store: Mutex::new(store), admin: Mutex::default(), recent: Mutex::default(), clock })
    }
    fn now(&self) -> i64 { (self.clock)() }

    /// Forget what has expired, then write everything in one step.
    fn save(&self, s: &mut Store) -> Result<(), Reply> {
        let now = self.now();
        s.proofs.retain(|x| x.until > now);
        s.approvals.retain(|x| x.until > now);
        s.people.retain(|p| p.status != Status::Rejected || p.decided.unwrap_or(p.requested) + REJECTED_FOR > now);
        let known: std::collections::HashSet<&String> = s.people.iter().map(|p| &p.id).collect();
        s.sessions.retain(|x| x.until > now && known.contains(&x.id));
        s.approvals.retain(|x| known.contains(&x.id));
        let write = |f: &Path| -> std::io::Result<()> { let t = f.with_extension("tmp"); std::fs::write(&t, serde_json::to_vec_pretty(s)?)?; std::fs::rename(&t, f) };
        write(&self.cfg.data.join("access.json")).map_err(|e| { eprintln!("access.json could not be written: {}", e.kind()); Reply::no(500, "The service could not save this. Try again later.") })
    }
    /// One line for each change of status: when, which request, and how. No address, token or message.
    fn audit(&self, id: &str, what: &str, by: &str) {
        let t = time::OffsetDateTime::from_unix_timestamp(self.now()).ok().and_then(|t| t.format(&time::format_description::well_known::Rfc3339).ok()).unwrap_or_default();
        let line = format!("{t} request {id}: {what} ({by})\n");
        let r = std::fs::OpenOptions::new().create(true).append(true).open(self.cfg.data.join("audit.log")).and_then(|mut f| f.write_all(line.as_bytes()));
        if r.is_err() { eprintln!("audit.log could not be written"); }
        eprint!("{line}");
    }
    /// Count an attempt unless one of the limits `(how many, in which time)` is reached.
    fn allow(&self, key: &str, limits: &[(usize, i64)]) -> bool {
        let now = self.now();
        let mut r = lock(&self.recent);
        if r.len() > 20_000 { r.retain(|_, v| v.last().is_some_and(|t| now - t < DAY)); }
        let v = r.entry(key.into()).or_default();
        v.retain(|t| now - t < DAY);
        if limits.iter().any(|(n, span)| v.iter().filter(|t| now - **t < *span).count() >= *n) { return false; }
        v.push(now);
        true
    }
    fn mail(&self, to: &str, subject: &str, text: String) -> bool {
        match self.mailer.send(&Mail { to: to.into(), subject: subject.into(), text }) { Ok(()) => true, Err(e) => { eprintln!("A message could not be sent: {e}"); false } }
    }

    pub fn handle(&self, q: &Request) -> Reply {
        match self.route(q) { Ok(r) | Err(r) => r }
    }
    fn route(&self, q: &Request) -> Result<Reply, Reply> {
        match (q.method, q.path) {
            ("GET", "/") | ("GET", "/admin") | ("GET", "/review") => return Ok(Reply::file("text/html; charset=utf-8", include_bytes!("../web/admin.html"))),
            ("GET", "/admin.js") => return Ok(Reply::file("text/javascript; charset=utf-8", include_bytes!("../web/admin.js"))),
            ("GET", "/admin.css") => return Ok(Reply::file("text/css; charset=utf-8", include_bytes!("../web/admin.css"))),
            ("GET", "/api/info") => return Ok(Reply::json(200, json!({ "service": "northstar-access", "delivery": self.mailer.kind() }))),
            ("POST", _) => {}
            _ => return Err(Reply::no(404, "Not found")),
        }
        // A browser names the page that a request comes from. Other websites may not use this service.
        if q.origin.is_some_and(|o| o != self.cfg.public_url) { return Err(Reply::no(403, &format!("This page only works at its own address: {}", self.cfg.public_url))); }
        let body: Value = if q.body.is_empty() { json!({}) } else { serde_json::from_slice(q.body).map_err(|_| Reply::no(400, "The request is malformed."))? };
        let text = |k: &str| body[k].as_str().unwrap_or("").trim().to_owned();
        match q.path {
            "/api/request" => self.request(q, &text("email"), &text("replace")),
            "/api/verify" => self.verify(q, &text("ticket"), &text("code")),
            "/api/status" => { let p = self.by_session(&text("session"))?; Ok(Reply::json(200, json!({ "status": p.status, "email": p.email }))) }
            "/api/forget" => self.forget(&text("session")),
            "/api/review" => { if !self.allow(&format!("review:{}", q.ip), &[(60, 15 * MIN)]) { return Err(slow()); } let p = self.by_approval(&lock(&self.store), &text("token"))?; Ok(Reply::json(200, json!({ "email": p.email, "requested": p.requested }))) }
            "/api/decide" => {
                if !self.allow(&format!("review:{}", q.ip), &[(60, 15 * MIN)]) { return Err(slow()); }
                let yes = body["approve"].as_bool().ok_or_else(|| Reply::no(400, "Choose to approve or reject."))?;
                let mut s = lock(&self.store);
                let p = self.by_approval(&s, &text("token"))?;
                self.decide(&mut s, &p.id, yes, "approval link")?;
                drop(s);
                Ok(self.tell(&p.id))
            }
            "/api/admin/code" => self.admin_code(q),
            "/api/admin/login" => self.admin_login(q, &text("ticket"), &text("code")),
            p if p.starts_with("/api/admin/") => {
                self.is_admin(q)?;
                match p {
                    "/api/admin/list" => Ok(Reply::json(200, json!({ "delivery": self.mailer.kind(), "requests": lock(&self.store).people.iter().rev().map(|p| json!({ "id": p.id, "email": p.email, "status": p.status, "requested": p.requested, "decided": p.decided, "told": p.told })).collect::<Vec<_>>() }))),
                    "/api/admin/decide" => { let yes = body["approve"].as_bool().ok_or_else(|| Reply::no(400, "Choose to approve or reject."))?; let id = text("id"); self.decide(&mut lock(&self.store), &id, yes, "admin page")?; Ok(self.tell(&id)) }
                    "/api/admin/tell" => Ok(self.tell(&text("id"))),
                    "/api/admin/logout" => { let h = hash(q.cookie.unwrap_or("")); lock(&self.admin).sessions.retain(|s| s.0 != h); Ok(Reply { cookie: Some(String::new()), ..Reply::json(200, json!({})) }) }
                    _ => Err(Reply::no(404, "Not found")),
                }
            }
            _ => Err(Reply::no(404, "Not found")),
        }
    }

    /// Send a code. The answer is the same for new, known, approved and rejected addresses.
    fn request(&self, q: &Request, email: &str, replace: &str) -> Result<Reply, Reply> {
        if self.mailer.kind() == "unavailable" { return Err(Reply::no(503, "Email delivery is not set up on this service, so no code can be sent.")); }
        let Some(email) = address(email) else { return Err(Reply::no(400, "That is not a complete email address.")) };
        if !self.allow(&format!("ip:{}", q.ip), &[(10, 3600), (30, DAY)]) || !self.allow("all", &[(300, 3600)]) { return Err(slow()); }
        let (ticket, code, now) = (token(), six(), self.now());
        // Too many messages to one address: nothing more is sent, and the answer does not say so, because it
        // would tell a stranger that somebody else used this address.
        let send = self.allow(&format!("mail:{}", hash(&email)), &[(1, 50), (3, 15 * MIN), (10, DAY)]);
        {
            let mut s = lock(&self.store);
            let old = hash(replace);
            // A new request makes the previous code of the same person useless, also after a typing mistake.
            let before = s.proofs.iter().position(|p| !replace.is_empty() && p.ticket == old).map(|i| s.proofs.remove(i));
            match before { Some(p) if !send && p.email == email => s.proofs.push(Proof { ticket: hash(&ticket), ..p }), _ if send => s.proofs.push(Proof { ticket: hash(&ticket), code: hash(&format!("{ticket}{code}")), email: email.clone(), until: now + CODE_FOR, tries: 0 }), _ => {} }
            self.save(&mut s)?;
        }
        if send && !self.mail(&email, "Your NorthstarClient verification code", format!("Your code is {code}\n\nEnter it in NorthstarClient within 15 minutes. It works once.\n\nThis only confirms your email address for the launcher's access request. It is not a Minecraft or Microsoft sign-in, and nobody from NorthstarClient will ever ask you for this code.\n\nIf you did not ask for it, you can ignore this message.\n")) {
            return Err(Reply::no(502, "The message could not be sent. Check the address, or try again later."));
        }
        Ok(Reply::json(202, json!({ "ticket": ticket, "valid_for": CODE_FOR, "delivery": self.mailer.kind() })))
    }

    fn verify(&self, q: &Request, ticket: &str, code: &str) -> Result<Reply, Reply> {
        if !self.allow(&format!("verify:{}", q.ip), &[(40, 15 * MIN)]) { return Err(slow()); }
        // One answer for a wrong, used and expired code.
        let bad = || Reply::no(400, "This code is not right, was already used, or has expired. You can ask for a new one.");
        let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        let mut s = lock(&self.store);
        let (t, now) = (hash(ticket), self.now());
        let i = s.proofs.iter().position(|p| p.ticket == t && p.until > now).ok_or_else(bad)?;
        if s.proofs[i].code != hash(&format!("{ticket}{code}")) {
            s.proofs[i].tries += 1;
            if s.proofs[i].tries >= TRIES { s.proofs.remove(i); }
            self.save(&mut s)?;
            return Err(bad());
        }
        let email = s.proofs.remove(i).email;
        let mut approval = None;
        let p = match s.people.iter().find(|p| p.email == email) {
            Some(p) => p.clone(),
            None => {
                let p = Person { id: uuid::Uuid::new_v4().simple().to_string(), email, status: Status::Pending, requested: now, decided: None, told: false };
                let t = token();
                s.approvals.push(Secret { hash: hash(&t), until: now + APPROVAL_FOR, id: p.id.clone() });
                s.people.push(p.clone());
                approval = Some(t);
                p
            }
        };
        let session = token();
        s.sessions.push(Secret { hash: hash(&session), until: now + SESSION_FOR, id: p.id.clone() });
        self.save(&mut s)?;
        drop(s);
        if let Some(t) = approval {
            self.audit(&p.id, "pending", "address verified");
            // The secret is behind a #, so browsers don't send it to servers and it stays out of access logs.
            let sent = self.mail(&self.cfg.admin, "NorthstarClient: an access request is waiting", format!("{} confirmed their address and asks for access to NorthstarClient.\n\nReview it here. The link works for one decision and expires in 3 days:\n{}/review#{t}\n\nAll requests: {}/admin\n", p.email, self.cfg.public_url, self.cfg.public_url));
            if !sent { eprintln!("The administrator was not notified. The request is on the admin page."); }
        }
        Ok(Reply::json(200, json!({ "session": session, "status": p.status, "email": p.email })))
    }
    fn by_session(&self, session: &str) -> Result<Person, Reply> {
        let (s, h, now) = (lock(&self.store), hash(session), self.now());
        s.sessions.iter().find(|x| x.hash == h && x.until > now).and_then(|x| s.people.iter().find(|p| p.id == x.id)).cloned().ok_or_else(|| Reply::no(401, "This confirmation is no longer valid. Confirm your address again."))
    }
    /// The person deletes everything the service knows about them.
    fn forget(&self, session: &str) -> Result<Reply, Reply> {
        let p = self.by_session(session)?;
        let mut s = lock(&self.store);
        s.people.retain(|x| x.id != p.id);
        self.save(&mut s)?;
        self.audit(&p.id, "deleted", "by the person");
        Ok(Reply::json(200, json!({})))
    }
    fn by_approval(&self, s: &Store, token: &str) -> Result<Person, Reply> {
        let (h, now) = (hash(token), self.now());
        s.approvals.iter().find(|x| x.hash == h && x.until > now).and_then(|x| s.people.iter().find(|p| p.id == x.id && p.status == Status::Pending)).cloned().ok_or_else(|| Reply::no(410, "This link was already used or has expired. Open requests are on the admin page."))
    }
    /// Only an open request can be decided, and only once. Every link for it stops working.
    fn decide(&self, s: &mut Store, id: &str, approve: bool, by: &str) -> Result<(), Reply> {
        let p = s.people.iter_mut().find(|p| p.id == id).ok_or_else(|| Reply::no(404, "This request no longer exists."))?;
        if p.status != Status::Pending { return Err(Reply::no(409, "This request was already decided.")); }
        (p.status, p.decided, p.told) = (if approve { Status::Approved } else { Status::Rejected }, Some(self.now()), false);
        let word = p.status.word();
        s.approvals.retain(|x| x.id != id);
        self.save(s)?;
        self.audit(id, &format!("pending to {word}"), by);
        Ok(())
    }
    /// Tell the person the outcome. The decision stands even if the message can't be sent.
    fn tell(&self, id: &str) -> Reply {
        let Some(p) = lock(&self.store).people.iter().find(|p| p.id == id && p.status != Status::Pending).cloned() else { return Reply::no(404, "This request has not been decided.") };
        if p.told { return Reply::json(200, json!({ "status": p.status, "told": true })); }
        let text = if p.status == Status::Approved { "Your access request for NorthstarClient was approved.\n\nOpen Settings > Accounts in NorthstarClient and check the status there. To play, you still sign in with your own Microsoft account that owns Minecraft: Java Edition.\n" } else { "Your access request for NorthstarClient was not approved.\n\nYour address is deleted from this service after 90 days. You can also delete it now in NorthstarClient, under Settings > Accounts.\n" };
        let sent = self.mail(&p.email, "Your NorthstarClient access request", text.into());
        if sent { let mut s = lock(&self.store); if let Some(x) = s.people.iter_mut().find(|x| x.id == id) { x.told = true; } if let Err(r) = self.save(&mut s) { return r; } }
        Reply::json(200, json!({ "status": p.status, "told": sent }))
    }

    /// Somebody is guessing. It goes into the log, and the administrator gets at most one message an hour.
    fn alarm(&self, what: &str) {
        if !self.allow("alarm", &[(1, 3600)]) { return; }
        self.audit("-", "warning", what);
        self.mail(&self.cfg.admin, "NorthstarClient: suspicious sign-in attempts", format!("The access service blocked repeated attempts: {what}.\n\nNobody got in this way, and nothing has to be done if it stays at one message. If it continues, restrict the admin page to your own network.\n"));
    }

    // ---- administrator ----
    /// The administrator signs in with a code sent to the address in the configuration. The code only works
    /// together with the ticket of the browser that asked for it.
    fn admin_code(&self, q: &Request) -> Result<Reply, Reply> {
        if self.mailer.kind() == "unavailable" { return Err(Reply::no(503, "Email delivery is not set up on this service, so no code can be sent.")); }
        if !self.allow(&format!("admin:{}", q.ip), &[(3, 15 * MIN)]) || !self.allow("admin", &[(30, 3600)]) { return Err(slow()); }
        let (ticket, code, now) = (token(), six(), self.now());
        {
            let mut a = lock(&self.admin);
            a.codes.retain(|c| c.until > now);
            a.codes.push(Proof { ticket: hash(&ticket), code: hash(&format!("{ticket}{code}")), email: String::new(), until: now + CODE_FOR, tries: 0 });
        }
        if !self.mail(&self.cfg.admin, "NorthstarClient: your admin sign-in code", format!("Your code is {code}\n\nIt opens the list of access requests and works once within 15 minutes. If you did not ask for it, ignore this message.\n")) { return Err(Reply::no(502, "The message could not be sent.")); }
        Ok(Reply::json(202, json!({ "ticket": ticket, "delivery": self.mailer.kind() })))
    }
    fn admin_login(&self, q: &Request, ticket: &str, code: &str) -> Result<Reply, Reply> {
        if !self.allow(&format!("login:{}", q.ip), &[(20, 15 * MIN)]) { self.alarm("too many administrator sign-ins from one address"); return Err(slow()); }
        let mut a = lock(&self.admin);
        let now = self.now();
        let bad = || Reply::no(400, "This code is not right, was already used, or has expired.");
        let t = hash(ticket);
        let i = a.codes.iter().position(|c| c.ticket == t && c.until > now && c.tries < TRIES).ok_or_else(bad)?;
        a.codes[i].tries += 1;
        if a.codes[i].code != hash(&format!("{ticket}{code}")) {
            let last = a.codes[i].tries >= TRIES;
            drop(a);
            if last { self.alarm("an administrator code was guessed wrong five times"); }
            return Err(bad());
        }
        a.codes.remove(i);
        let t = token();
        a.sessions.retain(|s| s.1 > now);
        a.sessions.push((hash(&t), now + ADMIN_FOR));
        Ok(Reply { cookie: Some(t), ..Reply::json(200, json!({})) })
    }
    fn is_admin(&self, q: &Request) -> Result<(), Reply> {
        let (h, now) = (hash(q.cookie.unwrap_or("")), self.now());
        if lock(&self.admin).sessions.iter().any(|s| s.0 == h && s.1 > now) { Ok(()) } else { Err(Reply::no(401, "Sign in first.")) }
    }
    /// Whether visitors reach the service over HTTPS only.
    pub fn https(&self) -> bool { self.cfg.public_url.starts_with("https://") }
    /// `Set-Cookie` for an administrator session; an empty value signs out.
    pub fn set_cookie(&self, v: &str) -> String {
        format!("ns_admin={v}; Path=/; HttpOnly; SameSite=Strict; Max-Age={}{}", if v.is_empty() { 0 } else { ADMIN_FOR }, if self.cfg.public_url.starts_with("https://") { "; Secure" } else { "" })
    }
}
fn slow() -> Reply { Reply::no(429, "Too many attempts. Wait a while, then try again.") }
