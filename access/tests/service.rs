//! The whole flow against a fake mailbox and a clock that the test moves.
use northstar_access::config::{Config, Delivery};
use northstar_access::mail::{Mail, Mailer};
use northstar_access::{APPROVAL_FOR, CODE_FOR, Request, Service, address};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

const ADMIN: &str = "admin@example.org";

#[derive(Clone, Default)]
struct Box_ { sent: Arc<Mutex<Vec<Mail>>>, broken: Arc<AtomicBool> }
impl Mailer for Box_ {
    fn kind(&self) -> &'static str { "smtp" }
    fn send(&self, m: &Mail) -> Result<(), String> { if self.broken.load(Ordering::SeqCst) { return Err("refused".into()); } self.sent.lock().unwrap().push(m.clone()); Ok(()) }
}
struct Rig { s: Service, mail: Box_, now: Arc<AtomicI64>, dir: PathBuf }
impl Drop for Rig { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }
fn config(dir: &std::path::Path) -> Config { Config { bind: "127.0.0.1:0".into(), public_url: "https://access.example.org".into(), data: dir.into(), from: "northstar@example.org".into(), admin: ADMIN.into(), delivery: Delivery::Preview, trust_proxy: false } }
impl Rig {
    fn new() -> Rig {
        let dir = std::env::temp_dir().join(format!("northstar-access-{}", uuid::Uuid::new_v4()));
        let (mail, now) = (Box_::default(), Arc::new(AtomicI64::new(1_800_000_000)));
        let n = now.clone();
        Rig { s: Service::new(config(&dir), Box::new(mail.clone()), Box::new(move || n.load(Ordering::SeqCst))).unwrap(), mail, now, dir }
    }
    fn call(&self, path: &str, body: Value) -> (u16, Value) { self.full(path, body, "192.0.2.1", None, None).0 }
    fn full(&self, path: &str, body: Value, ip: &str, cookie: Option<&str>, origin: Option<&str>) -> ((u16, Value), Option<String>) {
        let r = self.s.handle(&Request { method: "POST", path, body: body.to_string().as_bytes(), ip, cookie, origin });
        ((r.status, serde_json::from_slice(&r.body).unwrap()), r.cookie)
    }
    fn wait(&self, s: i64) { self.now.fetch_add(s, Ordering::SeqCst); }
    fn last(&self, to: &str) -> Mail { self.mail.sent.lock().unwrap().iter().rev().find(|m| m.to == to).cloned().unwrap_or_else(|| panic!("no mail to {to}")) }
    fn count(&self, to: &str) -> usize { self.mail.sent.lock().unwrap().iter().filter(|m| m.to == to).count() }
    fn code(&self, to: &str) -> String { self.last(to).text.split("Your code is ").nth(1).unwrap()[..6].to_owned() }
    fn ask(&self, email: &str) -> String { let (c, v) = self.call("/api/request", json!({ "email": email })); assert_eq!(c, 202, "{v}"); v["ticket"].as_str().unwrap().into() }
    /// Prove an address and return the session.
    fn join(&self, email: &str) -> String { self.wait(61); let t = self.ask(email); let (c, v) = self.call("/api/verify", json!({ "ticket": t, "code": self.code(&email.to_lowercase()) })); assert_eq!(c, 200, "{v}"); v["session"].as_str().unwrap().into() }
    fn link(&self) -> String { self.last(ADMIN).text.split("/review#").nth(1).unwrap().lines().next().unwrap().into() }
    fn status(&self, session: &str) -> String { self.call("/api/status", json!({ "session": session })).1["status"].as_str().unwrap_or("").into() }
    fn admin_ticket(&self, ip: &str) -> String { let (c, v) = self.full("/api/admin/code", json!({}), ip, None, None).0; assert_eq!(c, 202); v["ticket"].as_str().unwrap().into() }
    fn admin(&self) -> String { let t = self.admin_ticket("192.0.2.9"); self.full("/api/admin/login", json!({ "ticket": t, "code": self.code(ADMIN) }), "192.0.2.9", None, None).1.unwrap() }
}

#[test]
fn verify_then_approve_once_by_link() {
    let r = Rig::new();
    let s = r.join("Wren@Example.org");
    assert_eq!(r.status(&s), "pending");
    let link = r.link();
    assert_eq!(r.call("/api/review", json!({ "token": link })), (200, json!({ "email": "wren@example.org", "requested": r.now.load(Ordering::SeqCst) })));
    assert_eq!(r.status(&s), "pending", "opening the link decides nothing, so mail scanners can't approve");
    let (c, v) = r.call("/api/decide", json!({ "token": link, "approve": true }));
    assert_eq!((c, v["told"].as_bool()), (200, Some(true)));
    assert_eq!(r.status(&s), "approved");
    assert!(r.last("wren@example.org").text.contains("was approved"));
    for a in [true, false] { assert_eq!(r.call("/api/decide", json!({ "token": link, "approve": a })).0, 410, "the link works once"); }
    assert_eq!(r.status(&s), "approved");
}

#[test]
fn rejection_reaches_the_person_and_old_links_expire() {
    let r = Rig::new();
    let a = r.join("a@example.org");
    let old = r.link();
    r.wait(APPROVAL_FOR + 1);
    assert_eq!(r.call("/api/decide", json!({ "token": old, "approve": true })).0, 410);
    assert_eq!(r.status(&a), "pending");
    // The request is still on the admin page.
    let cookie = r.admin();
    let post = |p: &str, b: Value| r.full(p, b, "192.0.2.9", Some(&cookie), Some("https://access.example.org")).0;
    let (_, l) = post("/api/admin/list", json!({}));
    assert_eq!((l["requests"][0]["email"].as_str(), l["requests"][0]["status"].as_str()), (Some("a@example.org"), Some("pending")));
    let id = l["requests"][0]["id"].clone();
    r.mail.broken.store(true, Ordering::SeqCst);
    assert_eq!(post("/api/admin/decide", json!({ "id": id, "approve": false })), (200, json!({ "status": "rejected", "told": false })), "a mail problem is reported, not hidden");
    r.mail.broken.store(false, Ordering::SeqCst);
    assert_eq!(post("/api/admin/decide", json!({ "id": id, "approve": true })).0, 409, "decided once");
    assert_eq!(post("/api/admin/tell", json!({ "id": id })).1["told"], true);
    assert!(r.last("a@example.org").text.contains("not approved"));
    assert_eq!(r.status(&a), "rejected");
}

#[test]
fn codes_expire_work_once_and_can_not_be_guessed() {
    let r = Rig::new();
    let t = r.ask("b@example.org");
    let code = r.code("b@example.org");
    r.wait(CODE_FOR + 1);
    assert_eq!(r.call("/api/verify", json!({ "ticket": t, "code": code })).0, 400, "expired");
    let t = r.ask("b@example.org");
    let code = r.code("b@example.org");
    let wrong = if code == "000000" { "111111" } else { "000000" };
    for _ in 0..5 { assert_eq!(r.call("/api/verify", json!({ "ticket": t, "code": wrong })).0, 400); }
    assert_eq!(r.call("/api/verify", json!({ "ticket": t, "code": code })).0, 400, "five wrong tries end it");
    r.wait(61);
    let t = r.ask("b@example.org");
    let code = r.code("b@example.org");
    let other = r.ask("c@example.org");
    assert_eq!(r.call("/api/verify", json!({ "ticket": other, "code": code })).0, 400, "a code belongs to its request");
    assert_eq!(r.call("/api/verify", json!({ "ticket": t, "code": format!(" {} {} ", &code[..3], &code[3..]) })).0, 200);
    assert_eq!(r.call("/api/verify", json!({ "ticket": t, "code": code })).0, 400, "used");
}

#[test]
fn mistyped_addresses_and_second_codes() {
    let r = Rig::new();
    let t1 = r.ask("typo@example.org");
    let c1 = r.code("typo@example.org");
    let (_, v) = r.call("/api/request", json!({ "email": "right@example.org", "replace": t1 }));
    let t2 = v["ticket"].as_str().unwrap().to_owned();
    assert_eq!(r.call("/api/verify", json!({ "ticket": t1, "code": c1 })).0, 400, "the mistyped address is dropped");
    let c2 = r.code("right@example.org");
    // Asked again too soon: no second message, and the first code still works.
    let (c, v) = r.call("/api/request", json!({ "email": "right@example.org", "replace": t2 }));
    assert_eq!((c, r.count("right@example.org")), (202, 1));
    let t3 = v["ticket"].as_str().unwrap().to_owned();
    r.wait(61);
    let (_, v) = r.call("/api/request", json!({ "email": "right@example.org", "replace": t3 }));
    assert_eq!(r.count("right@example.org"), 2);
    let t4 = v["ticket"].as_str().unwrap();
    assert_eq!(r.call("/api/verify", json!({ "ticket": t3, "code": c2 })).0, 400, "replaced by the new code");
    assert_eq!(r.call("/api/verify", json!({ "ticket": t4, "code": r.code("right@example.org") })).0, 200);
    for bad in ["", "x", "x@y", "a b@example.org", "a@example.org\r\nBcc: b@example.org", "Name <a@example.org>", "a@example.org,b@example.org"] { assert!(address(bad).is_none(), "{bad:?}"); assert_eq!(r.call("/api/request", json!({ "email": bad })).0, 400); }
}

#[test]
fn nothing_reveals_known_addresses_and_requests_are_limited() {
    let r = Rig::new();
    r.join("known@example.org");
    r.call("/api/decide", json!({ "token": r.link(), "approve": false }));
    r.wait(61);
    let shape = |e: &str| { let (c, v) = r.call("/api/request", json!({ "email": e })); (c, v.as_object().unwrap().iter().map(|(k, v)| (k.clone(), if k == "ticket" { Value::from(v.as_str().unwrap().len()) } else { v.clone() })).collect::<Vec<_>>()) };
    let (a, b) = (shape("known@example.org"), shape("unknown@example.org"));
    assert_eq!(a, b);
    assert_eq!(r.last("known@example.org").subject, r.last("unknown@example.org").subject);
    // Past the limit for one address the answer stays the same, but nothing is sent.
    r.wait(86_401);
    for i in 0..6 { r.wait(61); let (c, _) = r.full("/api/request", json!({ "email": "flood@example.org" }), &format!("198.51.100.{i}"), None, None).0; assert_eq!(c, 202); }
    assert_eq!(r.count("flood@example.org"), 3);
    // One visitor can't send to many addresses.
    let codes: Vec<u16> = (0..12).map(|i| r.full("/api/request", json!({ "email": format!("p{i}@example.org") }), "203.0.113.5", None, None).0.0).collect();
    assert_eq!((codes.iter().filter(|c| **c == 202).count(), codes[11]), (10, 429));
}

#[test]
fn the_admin_page_is_closed_to_others() {
    let r = Rig::new();
    r.join("d@example.org");
    for p in ["list", "decide", "tell"] { assert_eq!(r.call(&format!("/api/admin/{p}"), json!({ "id": "x", "approve": true })).0, 401); }
    // Somebody else asking for a code neither sees it nor cancels the one of the administrator.
    let t = r.admin_ticket("192.0.2.9");
    let code = r.code(ADMIN);
    let stranger = r.admin_ticket("203.0.113.7");
    assert_eq!(r.call("/api/admin/login", json!({ "ticket": stranger, "code": code })).0, 400);
    let cookie = r.full("/api/admin/login", json!({ "ticket": t, "code": code }), "192.0.2.9", None, None).1.unwrap();
    assert_eq!(r.call("/api/admin/login", json!({ "ticket": t, "code": code })).0, 400, "the sign-in code works once");
    assert_eq!(r.full("/api/admin/list", json!({}), "", Some(&cookie), Some("https://evil.example")).0.0, 403);
    assert_eq!(r.full("/api/admin/list", json!({}), "", Some(&cookie), None).0.0, 200);
    assert!(r.s.set_cookie(&cookie).contains("HttpOnly; SameSite=Strict") && r.s.set_cookie(&cookie).ends_with("Secure"));
    r.full("/api/admin/logout", json!({}), "", Some(&cookie), None);
    assert_eq!(r.full("/api/admin/list", json!({}), "", Some(&cookie), None).0.0, 401);
    let again = { r.wait(16 * 60); r.admin() };
    r.wait(9 * 3600);
    assert_eq!(r.full("/api/admin/list", json!({}), "", Some(&again), None).0.0, 401, "sessions end");
}

#[test]
fn files_hold_no_secrets_and_people_can_leave() {
    let r = Rig::new();
    let s = r.join("e@example.org");
    let link = r.link();
    r.call("/api/decide", json!({ "token": link, "approve": true }));
    r.wait(61);
    let t = r.ask("f@example.org");
    let (data, log) = (std::fs::read_to_string(r.dir.join("access.json")).unwrap(), std::fs::read_to_string(r.dir.join("audit.log")).unwrap());
    for x in [&s, &link, &t, &r.code("f@example.org")] { assert!(!data.contains(x.as_str()) && !log.contains(x.as_str())); }
    assert!(log.contains("pending to approved (approval link)") && !log.contains('@'), "{log}");
    // Everything survives a restart.
    let n = r.now.clone();
    let again = Service::new(config(&r.dir), Box::new(r.mail.clone()), Box::new(move || n.load(Ordering::SeqCst))).unwrap();
    let body = json!({ "session": s }).to_string();
    assert_eq!(again.handle(&Request { method: "POST", path: "/api/status", body: body.as_bytes(), ip: "", cookie: None, origin: None }).status, 200);
    assert_eq!(r.call("/api/forget", json!({ "session": s })).0, 200);
    assert_eq!(r.call("/api/status", json!({ "session": s })).0, 401);
    assert!(!std::fs::read_to_string(r.dir.join("access.json")).unwrap().contains("e@example.org"));
}

#[test]
fn settings_are_checked_and_missing_mail_is_said_openly() {
    let read = |v: &[(&str, &str)]| { let v: Vec<(String, String)> = v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(); Config::read(move |k| v.iter().find(|x| x.0 == k).map(|x| x.1.clone())) };
    let c = read(&[("SMTP_HOST", "mail.example.org")]).unwrap();
    assert!(matches!(&c.delivery, Delivery::Unavailable(w) if w.contains("NORTHSTAR_ACCESS_SMTP_PASSWORD") && w.contains("NORTHSTAR_ACCESS_ADMIN")));
    let dir = std::env::temp_dir().join(format!("northstar-access-{}", uuid::Uuid::new_v4()));
    let m = northstar_access::mail::mailer(&c).unwrap();
    let s = Service::new(Config { data: dir.clone(), ..c }, m, Box::new(|| 0)).unwrap();
    for p in ["/api/request", "/api/admin/code"] { let r = s.handle(&Request { method: "POST", path: p, body: br#"{"email":"a@example.org"}"#, ip: "", cookie: None, origin: None }); assert_eq!(r.status, 503); assert!(String::from_utf8_lossy(&r.body).contains("not set up")); }
    std::fs::remove_dir_all(dir).unwrap();

    assert!(matches!(read(&[("DEV", "1")]).unwrap().delivery, Delivery::Preview));
    assert!(read(&[("DEV", "1"), ("BIND", "0.0.0.0:80")]).is_err(), "previews contain codes and stay on this computer");
    assert!(read(&[("PUBLIC_URL", "http://access.example.org")]).is_err());
    let full = [("PUBLIC_URL", "https://access.example.org/"), ("SMTP_HOST", "mail.example.org"), ("SMTP_USER", "u"), ("SMTP_PASSWORD", "hunter2hunter2"), ("FROM", "a@example.org"), ("ADMIN", "b@example.org")];
    let c = read(&full).unwrap();
    assert!(matches!(&c.delivery, Delivery::Smtp(s) if s.port == 587) && c.public_url == "https://access.example.org");
    assert!(!format!("{c:?}").contains("hunter2"), "the password is never printed");
}

#[test]
fn guessing_warns_the_administrator_once() {
    let r = Rig::new();
    let t = r.admin_ticket("192.0.2.50");
    let wrong = if r.code(ADMIN) == "000000" { "000001" } else { "000000" };
    let before = r.count(ADMIN);
    let guess = |t: &str, ip: &str| r.full("/api/admin/login", json!({ "ticket": t, "code": wrong }), ip, None, None).0.0;
    for n in 0..4 { assert_eq!(guess(&t, "192.0.2.50"), 400); assert_eq!(r.count(ADMIN), before, "no warning after {} mistakes", n + 1); }
    assert_eq!(guess(&t, "192.0.2.50"), 400);
    assert_eq!(r.count(ADMIN), before + 1);
    assert!(r.last(ADMIN).subject.contains("suspicious"));
    // Many more attempts are refused and cause no flood of messages.
    let last = (0..30).map(|_| guess(&t, "192.0.2.50")).last().unwrap();
    assert_eq!((last, r.count(ADMIN)), (429, before + 1));
    r.wait(3601);
    for _ in 0..21 { guess(&t, "192.0.2.51"); }
    assert_eq!(r.count(ADMIN), before + 2, "a new warning after an hour");
}
