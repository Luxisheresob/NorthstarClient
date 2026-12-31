//! Changes that are chosen while Minecraft runs and applied between two sessions.
#[allow(dead_code)]
mod common;
use common::*;
use northstar_core::content::{self, ContentKind};
use northstar_core::companion::{Desk, Host};
use northstar_core::jobs::{Cancel, JobCtx, Jobs};
use northstar_core::launch::Place;
use northstar_core::loaders::{Loader, LoaderKind};
use northstar_core::modrinth::{self, Choice, Modrinth, Plan, Target};
use northstar_core::net::Http;
use northstar_core::paths::{Paths, write_json};
use northstar_core::pending;
use northstar_core::profile::{self, NewProfile, Profile};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const GAME: &str = "26.3";

fn make(p: &Paths) -> Profile {
    profile::create(p, &[], NewProfile { name: "Live".into(), game_version: GAME.into(), snapshot: false, loader: Loader { kind: LoaderKind::Fabric, version: "0.20.1".into() }, custom_dir: None, memory_mb: 2048, jvm_args: String::new(), window: (1280, 720), fullscreen: false }).unwrap()
}
fn jar(meta: Value) -> Vec<u8> {
    let f = std::env::temp_dir().join(format!("northstar-{}.jar", uuid::Uuid::new_v4()));
    zip(&f, &[("fabric.mod.json", meta.to_string().as_bytes()), ("a/B.class", b"x")]);
    let b = fs::read(&f).unwrap();
    fs::remove_file(f).unwrap();
    b
}
fn meta(id: &str, version: &str, depends: Value) -> Vec<u8> { jar(json!({"schemaVersion": 1, "id": id, "version": version, "name": id, "depends": depends})) }
fn offer(m: &Mock, id: &str, name: &str, version: &str, deps: Value) {
    let (slug, b) = (name.to_lowercase(), meta(&name.to_lowercase(), version, json!({})));
    let file = format!("{slug}-{version}.jar");
    m.on(&format!("api.modrinth.com/v2/project/{id}"), Canned::ok(json!({"id": id, "slug": slug, "title": name, "description": "", "project_type": "mod", "game_versions": [GAME], "loaders": ["fabric"], "license": {"id": "MIT", "name": "MIT", "url": null}}).to_string()));
    m.on(&format!("api.modrinth.com/v2/project/{id}/version"), Canned::ok(json!([{"id": format!("V{id}{version}"), "project_id": id, "name": name, "version_number": version, "version_type": "release", "game_versions": [GAME], "loaders": ["fabric"], "date_published": "2026-12-01T00:00:00Z", "dependencies": deps, "files": [{"hashes": {"sha1": sha1(&b), "sha512": sha512(&b)}, "url": format!("https://cdn.modrinth.com/data/{id}/{file}"), "filename": file, "primary": true, "size": b.len()}]}]).to_string()));
    m.on(&format!("cdn.modrinth.com/data/{id}/{file}"), Canned::ok(b));
}
fn dep(id: &str, kind: &str) -> Value { json!({"project_id": id, "version_id": null, "file_name": null, "dependency_type": kind}) }

struct Bench { m: Mock, http: Http, paths: Paths, p: Profile, _t: Temp }
impl Bench {
    fn new() -> Self {
        let (m, t) = (Mock::start(), Temp::new());
        offer(&m, "LANTERNN", "Lantern", "1.0", json!([dep("GLOWLIBB", "required")]));
        offer(&m, "GLOWLIBB", "Glowlib", "1.0", json!([]));
        offer(&m, "CALMCALM", "Calm", "1.0", json!([]));
        offer(&m, "LOUDLOUD", "Loud", "1.0", json!([dep("CALMCALM", "incompatible")]));
        let paths = t.paths();
        Bench { http: m.http(), p: make(&paths), m, paths, _t: t }
    }
    fn plan(&self, ids: &[&str]) -> Plan {
        let c = Cancel::default();
        let picks: Vec<_> = ids.iter().map(|i| Choice { title: (*i).into(), project: Some((*i).into()) }).collect();
        modrinth::resolve_many(&Modrinth { http: &self.http, cancel: &c }, &Target { kind: ContentKind::Mod, game: GAME.into(), loader: LoaderKind::Fabric }, &pending::after(&self.paths, &self.p).unwrap(), &picks, &[], &c).unwrap()
    }
    fn queue(&self, ids: &[&str]) -> northstar_core::Result<()> { pending::queue_install(&self.http, &self.paths, &self.p, &self.plan(ids), 2, &JobCtx::default()) }
    fn mods(&self) -> Vec<String> { let mut v: Vec<_> = fs::read_dir(self.p.game_dir(&self.paths).join("mods")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(); v.sort(); v }
    fn put(&self, file: &str, b: &[u8]) { fs::write(self.p.game_dir(&self.paths).join("mods").join(file), b).unwrap(); }
    fn id(&self, title: &str) -> uuid::Uuid { content::list(&self.paths, &self.p).unwrap().into_iter().find(|i| i.title == title).unwrap().id }
    fn queued(&self) -> pending::Queue { pending::load(&self.paths, &self.p).unwrap() }
    fn dir(&self) -> PathBuf { self.p.dir(&self.paths).join("pending") }
    fn apply(&mut self) -> Option<pending::Outcome> { pending::apply(&self.paths, &mut self.p).unwrap() }
    fn remove(&self, titles: &[&str]) { let r = pending::plan_removal(&self.paths, &self.p, &titles.iter().map(|t| self.id(t)).collect::<Vec<_>>()).unwrap(); pending::queue_removal(&self.paths, &self.p, &r.items).unwrap(); }
}

#[test]
fn nothing_changes_until_the_queue_is_applied() {
    let mut b = Bench::new();
    b.put("old.jar", &meta("old", "1", json!({})));
    b.queue(&["LANTERNN"]).unwrap();
    b.remove(&["old"]);
    let q = b.queued();
    assert_eq!((q.add.len(), q.remove.len(), b.mods()), (2, 1, vec!["old.jar".to_string()]));
    assert_eq!(q.add.iter().map(|a| a.why.as_str()).collect::<Vec<_>>(), ["You chose it", "Lantern needs it"]);
    // A second look knows what is already waiting.
    assert!(b.plan(&["LANTERNN"]).attention[0].1.contains("Already"));
    let o = b.apply().unwrap();
    assert_eq!((o.error.clone(), o.removed.clone(), o.added.len()), (None, vec!["old".to_string()], 2));
    assert_eq!(b.mods(), ["glowlib-1.0.jar", "lantern-1.0.jar"]);
    assert!(b.p.backups(&b.paths).join(o.backup.clone().unwrap()).join("mods").join("old.jar").is_file());
    assert!(b.queued().is_empty() && b.apply().is_none() && pending::last(&b.paths, &b.p) == Some(o));
    assert!(content::list(&b.paths, &b.p).unwrap().iter().all(|i| i.source.label() == "Modrinth" && i.enabled));
}

#[test]
fn a_running_game_blocks_applying() {
    let mut b = Bench::new();
    b.queue(&["CALMCALM"]).unwrap();
    // The test program is not Java, so a real Java process stands in for the game where there is one.
    let java = [r"C:\Program Files\Java\jdk-25.0.4\bin\java.exe"].iter().map(PathBuf::from).find(|f| f.is_file());
    let Some(java) = java else { eprintln!("skipped: no Java here"); return };
    let f = b.paths.root.join("Wait.java");
    fs::write(&f, "public class Wait { public static void main(String[] a) throws Exception { Thread.sleep(60000); } }").unwrap();
    let mut c = std::process::Command::new(java).arg(&f).spawn().unwrap();
    let s = northstar_core::sys::sample_process(c.id()).unwrap();
    write_json(&b.paths.profile(b.p.id).join("running.json"), &json!({"pid": c.id(), "created": s.created})).unwrap();
    let r = pending::apply(&b.paths, &mut b.p);
    c.kill().unwrap();
    c.wait().unwrap();
    assert!(r.unwrap_err().to_string().contains("Close Minecraft first") && b.mods().is_empty() && b.queued().len() == 1);
    assert!(b.apply().unwrap().error.is_none());
}

#[test]
fn a_failure_puts_everything_back_and_waits_for_the_player() {
    let mut b = Bench::new();
    b.put("old.jar", &meta("old", "1", json!({})));
    b.put("glowlib-own.jar", &meta("extra", "1", json!({})));
    b.queue(&["LANTERNN", "CALMCALM"]).unwrap();
    b.remove(&["old"]);
    // Somebody changes a waiting file.
    let f = fs::read_dir(b.dir().join("files")).unwrap().flatten().next().unwrap().path();
    let good = fs::read(&f).unwrap();
    fs::write(&f, b"tampered").unwrap();
    let before = b.mods();
    let o = b.apply().unwrap();
    assert!(o.error.unwrap().contains("missing or was changed") && b.mods() == before && b.queued().len() == 4);
    assert!(b.apply().is_none(), "it must not be tried again by itself");
    fs::write(&f, good).unwrap();
    // A file with that name turned up in the folder in the meantime.
    b.put("calm-1.0.jar", &meta("other", "1", json!({})));
    pending::retry(&b.paths, &b.p).unwrap();
    let o = b.apply().unwrap();
    assert!(o.error.unwrap().contains("same file name") && b.mods().contains(&"old.jar".to_string()));
    fs::remove_file(b.p.game_dir(&b.paths).join("mods").join("calm-1.0.jar")).unwrap();
    pending::retry(&b.paths, &b.p).unwrap();
    assert!(b.apply().unwrap().error.is_none());
    assert_eq!(b.mods(), ["calm-1.0.jar", "glowlib-1.0.jar", "glowlib-own.jar", "lantern-1.0.jar"]);
}

#[test]
fn a_locked_file_rolls_back_half_done_work() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut b = Bench::new();
    for n in ["aaa", "zzz"] { b.put(&format!("{n}.jar"), &meta(n, "1", json!({}))); }
    b.queue(&["CALMCALM"]).unwrap();
    b.remove(&["aaa", "zzz"]);
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(b.p.game_dir(&b.paths).join("mods").join("zzz.jar")).unwrap();
    let o = b.apply().unwrap();
    assert!(o.error.unwrap().contains("zzz.jar"));
    assert_eq!(b.mods(), ["aaa.jar", "zzz.jar"]);
    drop(held);
    pending::retry(&b.paths, &b.p).unwrap();
    assert!(b.apply().unwrap().error.is_none() && b.mods() == ["calm-1.0.jar"]);
}

#[test]
fn an_interrupted_change_is_undone_first() {
    let mut b = Bench::new();
    b.put("old.jar", &meta("old", "1", json!({})));
    b.remove(&["old"]);
    // As if the power went out after the first step.
    let back = b.p.backups(&b.paths).join("pending-1").join("mods");
    fs::create_dir_all(&back).unwrap();
    let mods = b.p.game_dir(&b.paths).join("mods");
    fs::rename(mods.join("old.jar"), back.join("old.jar")).unwrap();
    b.put("half.jar", b"half");
    write_json(&b.dir().join("applying.json"), &json!({"backup": "pending-1", "done": false, "moved": [["mod", "old.jar"]], "added": [["mod", "half.jar"]], "enabled": []})).unwrap();
    pending::cancel_all(&b.paths, &b.p).unwrap();
    assert!(b.apply().is_none());
    assert_eq!(b.mods(), ["old.jar"]);
    assert!(!b.dir().join("applying.json").exists());
    // A journal can't be used to reach other folders.
    write_json(&b.dir().join("applying.json"), &json!({"backup": "..", "done": false, "moved": [], "added": [], "enabled": []})).unwrap();
    assert!(pending::apply(&b.paths, &mut b.p).is_err());
}

#[test]
fn cancelling_keeps_the_queue_consistent() {
    let b = Bench::new();
    b.queue(&["LANTERNN", "CALMCALM"]).unwrap();
    let id = |n: &str| b.queued().add.iter().find(|a| a.item.title == n).unwrap().item.id;
    // Without Lantern nobody needs its library.
    let mut gone = pending::cancel(&b.paths, &b.p, &[id("Lantern")]).unwrap();
    gone.sort();
    assert_eq!((gone, b.queued().len()), (vec!["Glowlib".to_string(), "Lantern".into()], 1));
    b.queue(&["LANTERNN"]).unwrap();
    assert_eq!(pending::cancel(&b.paths, &b.p, &[id("Glowlib")]).unwrap().len(), 2);
    assert_eq!(fs::read_dir(b.dir().join("files")).unwrap().count(), 1);
    // A mod that can't run next to a queued one is refused before anything is downloaded.
    let n = b.m.hits("cdn.modrinth.com");
    let p = b.plan(&["LOUDLOUD"]);
    assert!(p.install.is_empty() && p.attention[0].1.contains("does not work together with Calm") && b.m.hits("cdn.modrinth.com") == n);
    pending::cancel_all(&b.paths, &b.p).unwrap();
    assert!(b.queued().is_empty() && !b.dir().join("files").exists());
}

#[test]
fn updates_and_removals_explain_themselves() {
    let mut b = Bench::new();
    b.queue(&["LANTERNN"]).unwrap();
    b.apply().unwrap();
    let r = pending::plan_removal(&b.paths, &b.p, &[b.id("Glowlib")]).unwrap();
    assert!(r.warnings[0].contains("Lantern needs Glowlib") && r.unused.is_empty());
    let r = pending::plan_removal(&b.paths, &b.p, &[b.id("Lantern")]).unwrap();
    assert!(r.warnings.is_empty() && r.unused[0].title == "Glowlib");
    // A newer version names the file it replaces, and the old one goes to the backup.
    offer(&b.m, "GLOWLIBB", "Glowlib", "2.0", json!([]));
    let c = Cancel::default();
    let plan = modrinth::resolve(&Modrinth { http: &b.http, cancel: &c }, &Target { kind: ContentKind::Mod, game: GAME.into(), loader: LoaderKind::Fabric }, &pending::after(&b.paths, &b.p).unwrap(), &[modrinth::Request { project: "GLOWLIBB".into(), version: None }], &c).unwrap();
    pending::queue_install(&b.http, &b.paths, &b.p, &plan, 1, &JobCtx::default()).unwrap();
    assert_eq!(b.queued().add[0].replaces.as_ref().unwrap().version, "1.0");
    assert!(pending::plan_removal(&b.paths, &b.p, &[b.id("Glowlib")]).unwrap_err().to_string().contains("about to be replaced"));
    // A profile that moved to another version is left alone.
    b.p.game_version = "26.4".into();
    assert!(b.apply().unwrap().error.unwrap().contains("the profile has changed"));
    b.p.game_version = GAME.into();
    pending::retry(&b.paths, &b.p).unwrap();
    assert!(b.apply().unwrap().error.is_none());
    assert_eq!(b.mods(), ["glowlib-2.0.jar", "lantern-1.0.jar"]);
}

#[test]
fn only_packs_can_be_applied_at_once() {
    let b = Bench::new();
    b.queue(&["CALMCALM"]).unwrap();
    let id = b.queued().add[0].item.id;
    assert!(pending::apply_now(&b.paths, &b.p, id).unwrap_err().to_string().contains("needs a restart") && b.mods().is_empty());
}
// ---------- The desk that answers the in-game screen ----------

struct Lobby { jobs: Jobs, changes: AtomicUsize, looks: AtomicUsize, at: std::sync::Mutex<Option<Place>>, restarts: AtomicUsize }
impl Host for Lobby {
    fn jobs(&self) -> &Jobs { &self.jobs }
    fn icon(&self, _: &str) -> Option<(u32, u32, Vec<u8>)> { Some((1, 1, vec![1, 2, 3, 255])) }
    fn changed(&self, _: uuid::Uuid) { self.changes.fetch_add(1, Ordering::SeqCst); }
    fn look(&self, _: &profile::Profile) { self.looks.fetch_add(1, Ordering::SeqCst); }
    fn place(&self, _: uuid::Uuid, at: Option<Place>) { *self.at.lock().unwrap() = at; }
    fn restart(&self, _: uuid::Uuid) -> northstar_core::Result<()> { self.restarts.fetch_add(1, Ordering::SeqCst); Ok(()) }
}
fn desk(b: &Bench) -> (Arc<Desk>, Arc<Lobby>) { let l = Arc::new(Lobby { jobs: Jobs::default(), changes: 0.into(), looks: 0.into(), at: Default::default(), restarts: 0.into() }); (Desk::new(b.paths.clone(), b.http.clone(), b.p.id, 2, l.clone()), l) }
fn settle(d: &Arc<Desk>) -> Value { for _ in 0..500 { let s = d.answer(&json!({"op": "state"})); if s["job"]["status"] != "running" { return s; } std::thread::sleep(std::time::Duration::from_millis(10)); } panic!("the download never ended") }

#[test]
fn the_menu_background_is_kept_and_opens_nothing_else() {
    let b = Bench::new();
    let (_, l) = desk(&b);
    let d = Desk::menu_only(b.paths.clone(), b.http.clone(), b.p.id, l.clone());
    let now = || profile::load_all(&b.paths).0.into_iter().find(|p| p.id == b.p.id).unwrap();
    assert!(now().menu && !now().menu_plain, "a new profile shows it");
    for (plain, looks) in [(true, 1), (true, 1), (false, 2)] {
        assert_eq!(d.answer(&json!({"op": "menu", "plain": plain}))["ok"], true);
        assert_eq!((now().menu_plain, l.looks.load(Ordering::SeqCst)), (plain, looks));
    }
    assert_eq!(d.answer(&json!({"op": "menu", "plain": "yes"}))["ok"], false);
    // The far view can be switched in the game in the same way.
    assert!(!now().stars, "it costs speed and memory, so the player decides");
    for (on, looks) in [(true, 3), (true, 3), (false, 4)] {
        assert_eq!(d.answer(&json!({"op": "stars", "on": on}))["ok"], true);
        assert_eq!((now().stars, l.looks.load(Ordering::SeqCst)), (on, looks));
    }
    assert_eq!(d.answer(&json!({"op": "stars", "on": 64}))["ok"], false);
    assert!(!now().keep_land, "some servers may not allow it, so the player decides");
    for (on, looks) in [(true, 5), (true, 5), (false, 6)] {
        assert_eq!(d.answer(&json!({"op": "land", "on": on}))["ok"], true);
        assert_eq!((now().keep_land, now().stars, l.looks.load(Ordering::SeqCst)), (on, false, looks));
    }
    assert_eq!(d.answer(&json!({"op": "land"}))["ok"], false);
    // The mod screen is switched off for this profile, so nobody in the game may use what belongs to it.
    for op in ["state", "search", "check_install", "check_remove", "queue", "cancel_all", "retry", "icon", "open"] { assert_eq!(d.answer(&json!({"op": op}))["ok"], false, "{op}"); }
}
#[test]
fn a_restart_leads_back_to_the_same_place() {
    let b = Bench::new();
    let (d, l) = desk(&b);
    let at = || l.at.lock().unwrap().clone();
    // Nothing is waiting, so there is no reason to close the game.
    let restart = json!({"op": "restart", "server": "play.example.org:25570"});
    assert!(d.answer(&restart)["ok"] == false && l.restarts.load(Ordering::SeqCst) == 0);
    b.put("old.jar", &meta("old", "1", json!({})));
    let id = d.answer(&json!({"op": "state"}))["installed"][0]["id"].clone();
    let plan = d.answer(&json!({"op": "check_remove", "ids": [id]}))["plan"].clone();
    assert_eq!(d.answer(&json!({"op": "queue", "plan": plan}))["ok"], true);
    assert_eq!(d.answer(&restart)["ok"], true);
    assert_eq!((at(), l.restarts.load(Ordering::SeqCst)), (Some(Place::Server("play.example.org:25570".into())), 1));

    // The game without the screen says where it is too, but can't ask for a restart.
    let quiet = Desk::menu_only(b.paths.clone(), b.http.clone(), b.p.id, l.clone());
    quiet.answer(&json!({"op": "place", "world": "New World (2)"}));
    assert_eq!(at(), Some(Place::World("New World (2)".into())));
    assert!(quiet.answer(&restart)["ok"] == false && l.restarts.load(Ordering::SeqCst) == 1);
    quiet.answer(&json!({"op": "place"}));
    assert_eq!(at(), None);
    // This becomes part of a command line, so nothing that could be read as another option or folder gets through.
    for (k, bad) in [("server", "--demo"), ("server", "a b"), ("server", "a;b"), ("server", "\u{fc}.example"), ("server", ""), ("world", ".."), ("world", "a/b"), ("world", "a\\b"), ("world", "C:x"), ("world", "-x"), ("world", "a\nb")] { assert_eq!(Place::read(&json!({k: bad})), None, "{bad}"); }
    for good in ["192.168.1.20", "[2001:db8::1]:25565", "mc.example.org"] { assert_eq!(Place::read(&json!({"server": good})), Some(Place::Server(good.into()))); }
}
#[test]
fn the_badge_is_shared_looked_up_and_taken_back() {
    let b = Bench::new();
    let (_, l) = desk(&b);
    let (me, other) = ("0123456789abcdef0123456789abcdef", "ffffffffffff4fffafffffffffffffff");
    let share = json!({"op": "badge_share", "id": me, "e": 1_900_000_000_000i64, "k": "QUJD", "m": "REVG", "s": "R0g=", "token": "secret"});
    let http = b.m.badges();
    // Nothing leaves this computer before the player has switched it on.
    let no = std::sync::Arc::new(std::sync::RwLock::new(northstar_core::settings::Privacy { badges: false, ..Default::default() }));
    let off = Desk::menu_only(b.paths.clone(), northstar_core::net::Http::with_mock(no, b.m.base.clone()).with_badges("https://badges.example.test"), b.p.id, l.clone());
    assert!(off.answer(&share)["ok"] == false && off.answer(&json!({"op": "badge_look", "ids": [other]}))["ok"] == false);
    assert_eq!(b.m.hits("badges.example.test"), 0);
    // A build without a list offers nothing, whatever the setting says.
    assert!(northstar_core::badges::on(&http) && !northstar_core::badges::on(&b.m.http()));

    let d = Desk::menu_only(b.paths.clone(), http, b.p.id, l.clone());
    assert_eq!(d.answer(&share)["ok"], true);
    let kept = || b.m.routes.lock().unwrap().stored.clone();
    let v: Value = serde_json::from_str(kept().values().next().unwrap()).unwrap();
    assert_eq!(v, json!({"e": 1_900_000_000_000i64, "k": "QUJD", "m": "REVG", "s": "R0g=", "t": {".sv": "timestamp"}}), "only the proof is sent");
    let a = d.answer(&json!({"op": "badge_look", "ids": [me, other]}));
    assert_eq!(a["found"], json!({me: {"e": 1_900_000_000_000i64, "k": "QUJD", "m": "REVG", "s": "R0g="}}));
    // Odd input is refused before anything is asked, and a long list is cut.
    let before = b.m.hits("badges.example.test");
    for id in ["", "v1/x", "0123456789ABCDEF0123456789ABCDEF", "0123456789abcdef0123456789abcde"] { assert_eq!(d.answer(&json!({"op": "badge_look", "ids": [id]}))["ok"], false, "{id}"); }
    let mut bad = share.clone();
    bad["k"] = "x\"}".into();
    assert!(d.answer(&bad)["ok"] == false && b.m.hits("badges.example.test") == before);
    d.answer(&json!({"op": "badge_look", "ids": vec![other; 50]}));
    assert_eq!(b.m.hits("badges.example.test"), before + northstar_core::badges::AT_ONCE);

    // Leaving the server takes it back, and so does closing the game.
    assert!(d.answer(&json!({"op": "badge_leave"}))["ok"] == true && kept().is_empty());
    assert_eq!(d.answer(&json!({"op": "badge_leave"}))["ok"], true, "twice is fine");
    d.answer(&share);
    assert_eq!(kept().len(), 1);
    drop(d);
    for _ in 0..200 { if kept().is_empty() { break; } std::thread::sleep(std::time::Duration::from_millis(10)); }
    assert!(kept().is_empty());
}
#[test]
fn switching_the_badge_off_while_playing_removes_it() {
    let b = Bench::new();
    let (_, l) = desk(&b);
    b.m.badges();
    let mut p = northstar_core::settings::Privacy { badges: true, ..Default::default() };
    let privacy = Arc::new(std::sync::RwLock::new(p.clone()));
    let d = Desk::menu_only(b.paths.clone(), northstar_core::net::Http::with_mock(privacy.clone(), b.m.base.clone()).with_badges("https://badges.example.test"), b.p.id, l);
    assert_eq!(d.answer(&json!({"op": "badge_share", "id": "0123456789abcdef0123456789abcdef", "e": 1, "k": "QUJD", "m": "REVG", "s": "R0g="}))["ok"], true);
    assert_eq!(b.m.routes.lock().unwrap().stored.len(), 1);
    p.badges = false;
    *privacy.write().unwrap() = p;
    // The game does not know yet and asks again.
    let look = json!({"op": "badge_look", "ids": ["ffffffffffff4fffafffffffffffffff"]});
    d.answer(&look);
    assert!(b.m.routes.lock().unwrap().stored.is_empty());
    let n = b.m.hits("badges.example.test");
    assert!(d.answer(&look)["ok"] == false && b.m.hits("badges.example.test") == n, "nothing is asked any more");
}
#[test]
fn the_in_game_screen_can_search_check_queue_and_cancel() {
    let mut b = Bench::new();
    b.put("old.jar", &meta("old", "1", json!({})));
    let icon = "https://cdn.modrinth.com/data/LANTERNN/icon.png";
    b.m.on("api.modrinth.com/v2/search", Canned::ok(json!({"hits": [{"project_id": "LANTERNN", "slug": "lantern", "title": "Lantern", "description": "Light\u{0}s", "author": "someone", "versions": [GAME], "downloads": 5, "icon_url": icon, "client_side": "required", "server_side": "unsupported"}], "offset": 0, "total_hits": 41}).to_string()));
    let (d, l) = desk(&b);
    assert!(d.answer(&json!({"op": "icon", "url": icon}))["ok"] == false, "a picture nobody listed");
    let s = d.answer(&json!({"op": "search", "source": "modrinth", "kind": "mod", "text": "light", "page": 0}));
    assert_eq!((&s["pages"], &s["hits"][0]["title"], &s["hits"][0]["status"], &s["hits"][0]["side"]), (&json!(3), &json!("Lantern"), &json!(""), &json!("Client only")));
    // Only what fits the profile is asked for.
    let asked = b.m.routes.lock().unwrap().log.iter().find(|x| x.0.contains("/search")).unwrap().0.clone();
    assert!(asked.contains("versions%3A26.3") && asked.contains("categories%3Afabric"), "{asked}");
    assert_eq!(d.answer(&json!({"op": "icon", "url": icon}))["rgba"], "AQID/w==");

    let c = d.answer(&json!({"op": "check_install", "kind": "mod", "picks": [{"title": "Lantern", "project": "LANTERNN"}, {"title": "Notes", "project": null}]}));
    assert_eq!((c["install"].as_array().unwrap().len(), &c["install"][1]["why"], &c["attention"][0]["title"], &c["restart"]), (2, &json!("Lantern needs it"), &json!("Notes"), &json!(true)));
    assert_eq!(b.m.hits("cdn.modrinth.com/data"), 0, "checking downloads nothing");
    assert!(d.answer(&json!({"op": "queue", "plan": 99}))["ok"] == false);
    assert_eq!(d.answer(&json!({"op": "queue", "plan": c["plan"]}))["started"], true);
    let s = settle(&d);
    assert_eq!((&s["job"]["status"], s["pending"]["add"].as_array().unwrap().len(), &s["pending"]["add"][0]["now"], b.mods()), (&json!("done"), 2, &json!(false), vec!["old.jar".to_string()]));
    assert!(s["job"]["parts"].as_array().unwrap().iter().all(|p| p["state"] == "queued"));
    assert!(d.answer(&json!({"op": "queue", "plan": c["plan"]}))["ok"] == false, "a list is used once");

    let id = s["installed"][0]["id"].clone();
    let c = d.answer(&json!({"op": "check_remove", "ids": [id]}));
    assert_eq!(c["remove"][0]["file"], "old.jar");
    assert_eq!(d.answer(&json!({"op": "queue", "plan": c["plan"]}))["queued"], 1);
    let s = d.answer(&json!({"op": "state"}));
    assert_eq!(s["installed"][0]["queued"], "remove");
    let x = s["pending"]["add"][0]["id"].clone();
    assert!(d.answer(&json!({"op": "apply_now", "id": x}))["error"].as_str().unwrap().contains("needs a restart"));
    assert_eq!(d.answer(&json!({"op": "cancel", "ids": [x]}))["cancelled"].as_array().unwrap().len(), 2);
    assert!(l.changes.load(Ordering::SeqCst) >= 3);
    let o = b.apply().unwrap();
    assert!(o.error.is_none() && b.mods().is_empty());
    assert_eq!(d.answer(&json!({"op": "state"}))["last"]["removed"][0], "old");
}

#[test]
fn a_failed_download_is_reported_and_changes_nothing() {
    let b = Bench::new();
    b.m.on("cdn.modrinth.com/data/CALMCALM/calm-1.0.jar", Canned::ok("damaged"));
    let (d, _) = desk(&b);
    let c = d.answer(&json!({"op": "check_install", "kind": "mod", "picks": [{"title": "Calm", "project": "CALMCALM"}]}));
    d.answer(&json!({"op": "queue", "plan": c["plan"]}));
    let s = settle(&d);
    assert_eq!((&s["job"]["status"], &s["job"]["parts"][0]["state"]), (&json!("failed"), &json!("failed")));
    assert!(!s["job"]["error"].as_str().unwrap().is_empty() && b.queued().is_empty() && b.mods().is_empty());
    for odd in [json!(null), json!({"op": "run"}), json!({"op": "check_remove", "ids": "x"}), json!({"op": "check_install", "kind": "modpack"}), json!({"op": "details", "kind": "mod", "project": "../../x"}), json!({"op": "apply_now", "id": "..\\..\\x"})] { let a = d.answer(&odd); assert!(a["ok"] == false && a["error"].is_string(), "{odd}"); }
}

#[test]
fn a_pack_can_be_used_without_a_restart() {
    let b = Bench::new();
    let f = b.paths.root.join("p.zip");
    zip(&f, &[("pack.mcmeta", br#"{"pack":{"description":"x","min_format":1,"max_format":999}}"#), ("assets/minecraft/lang/en_us.json", b"{}")]);
    let z = fs::read(&f).unwrap();
    b.m.on("api.modrinth.com/v2/project/PACKPACK", Canned::ok(json!({"id": "PACKPACK", "slug": "soft", "title": "Soft", "description": "", "project_type": "resourcepack", "game_versions": [GAME], "loaders": ["minecraft"]}).to_string()));
    b.m.on("api.modrinth.com/v2/project/PACKPACK/version", Canned::ok(json!([{"id": "VP", "project_id": "PACKPACK", "name": "Soft", "version_number": "3", "version_type": "release", "game_versions": [GAME], "loaders": ["minecraft"], "date_published": "2026-12-01T00:00:00Z", "dependencies": [], "files": [{"hashes": {"sha1": sha1(&z), "sha512": sha512(&z)}, "url": "https://cdn.modrinth.com/data/PACKPACK/soft.zip", "filename": "soft.zip", "primary": true, "size": z.len()}]}]).to_string()));
    b.m.on("cdn.modrinth.com/data/PACKPACK/soft.zip", Canned::ok(z));
    let (d, _) = desk(&b);
    let c = d.answer(&json!({"op": "check_install", "kind": "resource_pack", "picks": [{"title": "Soft", "project": "PACKPACK"}]}));
    assert_eq!(c["restart"], false, "{c}");
    d.answer(&json!({"op": "queue", "plan": c["plan"]}));
    let s = settle(&d);
    assert_eq!(s["pending"]["add"][0]["now"], true, "{s}");
    let a = d.answer(&json!({"op": "apply_now", "id": s["pending"]["add"][0]["id"]}));
    assert_eq!((&a["file"], &a["kind"]), (&json!("soft.zip"), &json!("resource_pack")));
    assert!(b.p.game_dir(&b.paths).join("resourcepacks").join("soft.zip").is_file() && b.queued().is_empty());
    assert!(content::list(&b.paths, &b.p).unwrap().iter().any(|i| i.kind == ContentKind::ResourcePack && i.source.label() == "Modrinth"));
}

#[test]
fn what_authors_declare_is_checked_before_queuing() {
    let b = Bench::new();
    b.put("picky.jar", &jar(json!({"schemaVersion": 1, "id": "picky", "version": "1.0", "name": "Picky", "breaks": {"calm": "*"}})));
    let e = b.queue(&["CALMCALM"]).unwrap_err().to_string();
    assert!(e.contains("Picky does not run with calm") && b.queued().is_empty(), "{e}");
}