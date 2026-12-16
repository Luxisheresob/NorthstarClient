//! Restore points, Safe Mode, moving profiles between computers, and the cheat client check.
#[allow(dead_code)]
mod common;
use common::*;
use northstar_core::content::{self, ContentKind};
use northstar_core::jobs::{Cancel, JobCtx};
use northstar_core::launch::Exit;
use northstar_core::loaders::{Loader, LoaderKind};
use northstar_core::pack::{self, ExportOptions, ImportOptions, State};
use northstar_core::paths::{Paths, write_json};
use northstar_core::profile::{self, NewProfile, Profile};
use northstar_core::{Error, guard, options, pending, rescue, restore};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

const GAME: &str = "1.21.4";
fn make(p: &Paths, name: &str) -> Profile {
    profile::create(p, &profile::load_all(p).0, NewProfile { name: name.into(), game_version: GAME.into(), snapshot: false, loader: Loader { kind: LoaderKind::Fabric, version: "0.16.9".into() }, custom_dir: None, memory_mb: 3072, jvm_args: String::new(), window: (1280, 720), fullscreen: false }).unwrap()
}
fn jar_with(id: &str, version: &str, more: &[(&str, &[u8])]) -> Vec<u8> {
    let f = std::env::temp_dir().join(format!("northstar-{}.jar", uuid::Uuid::new_v4()));
    let meta = json!({"schemaVersion": 1, "id": id, "version": version, "name": id}).to_string();
    let mut v: Vec<(&str, &[u8])> = vec![("fabric.mod.json", meta.as_bytes())];
    v.extend(more);
    zip(&f, &v);
    let b = fs::read(&f).unwrap();
    fs::remove_file(f).unwrap();
    b
}
fn jar(id: &str, version: &str) -> Vec<u8> { jar_with(id, version, &[("a/B.class", b"x")]) }
/// A class file whose constant pool holds these texts.
fn class(texts: &[&str]) -> Vec<u8> {
    let mut b = vec![0xCA, 0xFE, 0xBA, 0xBE, 0, 0, 0, 65];
    // A long takes two places in the pool, which is easy to get wrong.
    b.extend((texts.len() as u16 + 3).to_be_bytes());
    b.push(5);
    b.extend([0; 8]);
    for t in texts { b.push(1); b.extend((t.len() as u16).to_be_bytes()); b.extend(t.as_bytes()); }
    b
}
fn files(d: &Path) -> Vec<String> { let mut v: Vec<_> = fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(); v.sort(); v }
fn exit(code: i32, seconds: u64) -> Exit { Exit { code, seconds, crash_report: None } }

struct Home { t: Temp, paths: Paths, p: Profile }
impl Home {
    fn new() -> Self {
        let t = Temp::new();
        let paths = t.paths();
        let p = make(&paths, "Valley");
        for d in ["mods", "config/deep", "resourcepacks/Open pack/assets", "shaderpacks", "saves/World"] { fs::create_dir_all(p.game_dir(&paths).join(d)).unwrap(); }
        let h = Home { t, paths, p };
        h.put("mods/lantern-1.jar", &jar("lantern", "1"));
        h.put("mods/calm-1.jar", &jar("calm", "1"));
        h.put("config/deep/a.json", b"{\"a\":1}");
        h.put("resourcepacks/Open pack/pack.mcmeta", br#"{"pack":{"pack_format":46,"description":"x"}}"#);
        h.put("resourcepacks/Open pack/assets/a.txt", b"one");
        h.put("options.txt", b"version:4189\nfov:0.5\nkey_key.jump:key.keyboard.space\nresourcePacks:[\"vanilla\",\"file/Open pack\"]\n");
        h.put("saves/World/level.dat", b"world");
        h
    }
    fn at(&self, f: &str) -> PathBuf { self.p.game_dir(&self.paths).join(f) }
    fn put(&self, f: &str, b: &[u8]) { fs::write(self.at(f), b).unwrap(); }
    fn read(&self, f: &str) -> String { fs::read_to_string(self.at(f)).unwrap() }
    fn items(&self) -> Vec<content::ContentItem> { content::list(&self.paths, &self.p).unwrap() }
    fn id(&self, title: &str) -> uuid::Uuid { self.items().into_iter().find(|i| i.title == title).unwrap().id }
    fn view(&self) -> rescue::View { rescue::view(&self.paths, &self.p, &self.items()) }
    /// What an update does to the files: the old one goes, a new name appears.
    fn update(&self) { fs::remove_file(self.at("mods/lantern-1.jar")).unwrap(); self.put("mods/lantern-2.jar", &jar("lantern", "2")); }
}

#[test]
fn going_back_restores_files_settings_and_order_but_not_worlds() {
    let mut h = Home::new();
    let before = h.items();
    restore::create(&h.paths, &h.p, "Update 1 mod").unwrap();
    h.update();
    content::set_enabled(&h.paths, &mut h.p, before.iter().find(|i| i.title == "calm").unwrap().id, false).unwrap();
    h.put("mods/extra.jar", &jar("extra", "5"));
    h.put("config/deep/a.json", b"{\"a\":2}");
    fs::remove_dir_all(h.at("resourcepacks/Open pack")).unwrap();
    options::set_active_packs(&h.paths, &mut h.p, &[], &[]).unwrap();
    let mut o = h.read("options.txt");
    o = o.replace("fov:0.5", "fov:0.9");
    h.put("options.txt", o.as_bytes());
    h.put("saves/World/level.dat", b"played on");
    h.p.loader.version = "0.17.0".into();
    profile::save(&h.paths, &h.p).unwrap();

    restore::after_exit(&h.paths, &h.p, &exit(1, 5), false).unwrap();
    let v = h.view();
    let (pt, diff) = v.undo().expect("the failed start has a way back").clone();
    assert_eq!(diff.len(), 5, "{diff:?}");
    for l in ["lantern: 2 back to 1", "Switch on calm 1", "Take out extra 5", "Put back Open pack", "Use Minecraft 1.21.4 with Fabric 0.16.9 again"] { assert!(diff.iter().any(|d| d.starts_with(l)), "{l}: {diff:?}"); }
    // The mods that changed are the first suspects.
    assert!(v.mods[0].why[0].contains("since") && v.mods.len() == 2);

    restore::roll_back(&h.paths, &mut h.p, &pt.id, true).unwrap();
    assert_eq!(files(&h.at("mods")), ["calm-1.jar", "lantern-1.jar"]);
    assert_eq!((h.read("config/deep/a.json"), h.read("resourcepacks/Open pack/assets/a.txt")), ("{\"a\":1}".into(), "one".into()));
    assert_eq!((h.read("saves/World/level.dat"), h.p.loader.version.as_str()), ("played on".into(), "0.16.9"));
    assert!(h.read("options.txt").contains("fov:0.9") && h.read("options.txt").contains("file/Open pack"), "only the pack order goes back");
    assert_eq!(h.items().iter().map(|i| i.id).collect::<std::collections::HashSet<_>>(), before.iter().map(|i| i.id).collect());
    assert!(files(&h.p.game_dir(&h.paths)).iter().all(|f| !f.starts_with(".northstar")));
    let s = restore::state(&h.paths, &h.p);
    assert!(!s.failed && s.untested.is_none());

    // Going back can itself be undone.
    let last = restore::list(&h.paths, &h.p)[0].clone();
    assert!(last.reason.contains("Return"));
    restore::roll_back(&h.paths, &mut h.p, &last.id, false).unwrap();
    assert_eq!(files(&h.at("mods")), ["calm-1.jar.disabled", "extra.jar", "lantern-2.jar"]);
    assert_eq!(h.read("config/deep/a.json"), "{\"a\":1}", "configs stayed because they were not asked for");
}

#[test]
fn a_rollback_that_was_cut_off_is_finished_and_a_blocked_one_changes_nothing() {
    let mut h = Home::new();
    let pt = restore::create(&h.paths, &h.p, "Change").unwrap();
    h.update();
    // A program that has a mod open: the folder can't be moved, and everything stays.
    use std::os::windows::fs::OpenOptionsExt;
    let open = fs::OpenOptions::new().read(true).share_mode(1).open(h.at("mods/lantern-2.jar")).unwrap();
    let r = restore::roll_back(&h.paths, &mut h.p, &pt.id, true);
    drop(open);
    assert!(r.is_err(), "{r:?}");
    assert_eq!(files(&h.at("mods")), ["calm-1.jar", "lantern-2.jar"]);
    assert_eq!(h.read("resourcepacks/Open pack/assets/a.txt"), "one");
    assert!(!restore::interrupted(&h.paths, &h.p));

    // Power failure after the mods folder was moved away.
    let f = h.p.dir(&h.paths).join("rescue.json");
    let mut s: serde_json::Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
    s["restoring"] = json!([pt.id, true]);
    write_json(&f, &s).unwrap();
    fs::rename(h.at("mods"), h.at(".northstar-old-mods")).unwrap();
    assert!(restore::interrupted(&h.paths, &h.p));
    restore::recover(&h.paths, &mut h.p).unwrap();
    assert_eq!(files(&h.at("mods")), ["calm-1.jar", "lantern-1.jar"]);
    assert!(!restore::interrupted(&h.paths, &h.p) && !h.at(".northstar-old-mods").exists());

    // A kept file that was changed is noticed before anything moves.
    h.update();
    fs::write(h.p.backups(&h.paths).join(&pt.id).join("mods/calm-1.jar"), b"other").unwrap();
    assert!(matches!(restore::roll_back(&h.paths, &mut h.p, &pt.id, true), Err(Error::Integrity(_))));
    assert!(h.at("mods/lantern-2.jar").is_file());
}

#[test]
fn old_points_are_cleared_but_never_the_one_in_use() {
    let h = Home::new();
    let first = restore::create(&h.paths, &h.p, "First").unwrap();
    for i in 0..restore::KEEP + 3 { restore::create(&h.paths, &h.p, &format!("{i}")).unwrap(); }
    let l = restore::list(&h.paths, &h.p);
    assert_eq!((l.len(), l.last().unwrap().id.as_str()), (restore::KEEP + 1, first.id.as_str()));
    // A start that works proves all changes, so the first one is no longer held.
    restore::after_exit(&h.paths, &h.p, &exit(0, 20), false).unwrap();
    restore::create(&h.paths, &h.p, "Next").unwrap();
    let l = restore::list(&h.paths, &h.p);
    assert!(l.len() == restore::KEEP && l.iter().all(|p| p.id != first.id));
    // Force-closing says nothing. A crash after a long session does not blame the last change.
    restore::after_exit(&h.paths, &h.p, &exit(1, 5), true).unwrap();
    assert!(!restore::state(&h.paths, &h.p).failed && restore::state(&h.paths, &h.p).untested.is_some());
    // The window in which the loader explains missing mods can be open for that long, too.
    fs::create_dir_all(h.at("logs")).unwrap();
    h.put("logs/latest.log", b"[main/ERROR]: Incompatible mods found!\n");
    restore::after_exit(&h.paths, &h.p, &exit(1, 600), false).unwrap();
    assert!(restore::state(&h.paths, &h.p).failed && restore::state(&h.paths, &h.p).untested.is_some());
    h.put("logs/latest.log", b"[Render thread/INFO]: Sound engine started\n");
    restore::after_exit(&h.paths, &h.p, &exit(1, 600), false).unwrap();
    assert!(!restore::state(&h.paths, &h.p).failed && restore::state(&h.paths, &h.p).untested.is_none());
}

#[test]
fn safe_mode_leaves_mods_alone_and_gives_the_options_back() {
    let h = Home::new();
    let (mods, o) = (files(&h.at("mods")), h.read("options.txt"));
    let q = rescue::safe(&h.p);
    assert!(q.loader == Loader::default() && !q.companion && q.id == h.p.id && q.game_version == GAME);
    rescue::begin(&h.paths, &q).unwrap();
    // The plain game rewrites the file without what it does not know.
    h.put("options.txt", b"version:4189\nfov:0.1\n");
    assert!(rescue::in_safe_mode(&h.paths, &h.p));
    rescue::end(&h.paths, &h.p).unwrap();
    assert_eq!((h.read("options.txt"), files(&h.at("mods"))), (o.clone(), mods));
    rescue::end(&h.paths, &h.p).unwrap();
    assert!(!rescue::in_safe_mode(&h.paths, &h.p) && h.read("options.txt") == o);
    // Nothing was there before: the file that Safe Mode wrote goes again.
    fs::remove_file(h.at("options.txt")).unwrap();
    rescue::begin(&h.paths, &q).unwrap();
    h.put("options.txt", b"fov:0.1\n");
    rescue::end(&h.paths, &h.p).unwrap();
    assert!(!h.at("options.txt").exists());
}

#[test]
fn suspects_are_switched_off_and_the_original_list_stays_until_the_player_decides() {
    let mut h = Home::new();
    restore::after_exit(&h.paths, &h.p, &exit(0, 60), false).unwrap();
    h.put("mods/fresh.jar", &jar("fresh", "1"));
    fs::create_dir_all(h.at("logs")).unwrap();
    h.put("logs/latest.log", b"[main/INFO]: Loading 3 mods:\n\t- calm 1\n\t- fresh 1\n\t- lantern 1\n[main/ERROR]: Mixin apply for mod lantern failed lantern.mixins.json:X from mod lantern\n");
    assert!(h.view().mods.iter().all(|m| !m.why.iter().any(|w| w.contains("error"))), "a log only counts after a failed start");
    restore::after_exit(&h.paths, &h.p, &exit(1, 4), false).unwrap();
    let v = h.view();
    assert_eq!(v.mods.iter().map(|m| (m.title.as_str(), m.why.len())).collect::<Vec<_>>(), [("lantern", 1), ("fresh", 1), ("calm", 0)]);
    assert!(v.mods[0].why[0].contains("error") && v.mods[1].why[0].contains("Added"));

    let ids = [h.id("lantern")];
    restore::switch_off(&h.paths, &mut h.p, &ids).unwrap();
    let ids = [h.id("fresh")];
    restore::switch_off(&h.paths, &mut h.p, &ids).unwrap();
    assert_eq!(files(&h.at("mods")), ["calm-1.jar", "fresh.jar.disabled", "lantern-1.jar.disabled"]);
    // A start that works does not decide for the player.
    restore::after_exit(&h.paths, &h.p, &exit(0, 300), false).unwrap();
    let (pt, diff) = h.view().review().expect("still undecided").clone();
    assert_eq!(diff, ["Switch on fresh 1", "Switch on lantern 1"]);
    restore::roll_back(&h.paths, &mut h.p, &pt.id, false).unwrap();
    assert_eq!(files(&h.at("mods")), ["calm-1.jar", "fresh.jar", "lantern-1.jar"]);
    assert!(h.view().review().is_none());

    let ids = [h.id("fresh")];
    restore::switch_off(&h.paths, &mut h.p, &ids).unwrap();
    restore::keep(&h.paths, &h.p).unwrap();
    assert!(h.view().review().is_none() && h.at("mods/fresh.jar.disabled").is_file());
}

#[test]
fn cheat_clients_are_recognised_and_ordinary_mods_are_not() {
    let mut h = Home::new();
    let put = |f: &str, b: Vec<u8>| { let d = h.t.0.join(f); fs::write(&d, b).unwrap(); d };
    let known = |f: &Path| guard::scan(f).map(|x| (x.level, x.name));
    let hit = |n: &str| Some((guard::Level::Known, n.to_owned()));
    // By its code, whatever it calls itself; also when it is hidden inside another mod.
    let prestige = jar_with("fabric-api", "1", &[("dev/zprestige/prestige/client/Prestige.class", b"x")]);
    assert_eq!(known(&put("api.jar", prestige.clone())), hit("Prestige Client"));
    assert_eq!(known(&put("outer.jar", jar_with("nice", "1", &[("META-INF/jars/inner.jar", &prestige)]))), hit("Prestige Client"));
    assert_eq!(known(&put("m.jar", jar("meteor-client", "1"))), hit("Meteor Client"));
    let addon = h.t.0.join("addon.jar");
    zip(&addon, &[("fabric.mod.json", br#"{"id":"x","version":"1","depends":{"meteor-client":"*"}}"#)]);
    assert_eq!(known(&addon), hit("Meteor Client"));
    // Harmless mods that share a name with a client.
    for id in ["prestige", "krypton", "wurstmod"] { assert_eq!(known(&put(&format!("{id}.jar"), jar(id, "1"))), None, "{id}"); }
    // Some words are normal, for example in a mod that warns about cheats. Many together are not.
    let few = class(&["Auto Totem", "Trigger Bot", "Kill Aura", "hello"]);
    assert_eq!(known(&put("few.jar", jar_with("few", "1", &[("a/A.class", &few)]))), None);
    let many = class(&["Auto Crystal", "TRIGGER BOT", "Ａｉｍ Ａｓｓｉｓｔ", "Auto\u{200b} Totem", "Anchor-Macro"]);
    let odd = jar_with("odd", "1", &[("a/A.class", &many)]);
    let odd_file = put("odd.jar", odd.clone());
    let f = guard::scan(&odd_file).unwrap();
    assert!(f.level == guard::Level::Suspicious && f.name == "odd" && f.why.contains("Aim Assist"), "{f:?}");
    // Broken files are nobody's client and never a crash.
    for b in [&b"PK\x03\x04junk"[..], &[], &class(&["x"])[..11]] { assert_eq!(known(&put("broken.jar", b.into())), None); }

    // A known client can't be added or allowed. A suspicious one is shown first.
    assert!(matches!(content::inspect_local(&h.paths, &h.p, &h.t.0.join("api.jar"), ContentKind::Mod), Err(Error::Blocked(m)) if m.contains("Prestige")));
    assert!(content::inspect_local(&h.paths, &h.p, &odd_file, ContentKind::Mod).unwrap().warnings.iter().any(|w| w.contains("cheat client")));
    h.put("mods/api.jar", &prestige);
    h.put("mods/odd.jar", &odd);
    h.put("mods/off.jar.disabled", &prestige);
    let v = guard::check(&h.paths, &h.p);
    assert_eq!(v.iter().map(|f| f.file_name()).collect::<Vec<_>>(), ["api.jar", "odd.jar"]);
    assert!(guard::allow(&h.paths, &v[0]).is_err());
    guard::allow(&h.paths, &v[1]).unwrap();
    assert_eq!(guard::check(&h.paths, &h.p).len(), 1);
    // The permission is for this exact file only.
    h.put("mods/odd.jar", &jar_with("odd", "2", &[("a/A.class", &many)]));
    assert_eq!(guard::check(&h.paths, &h.p).len(), 2);
    let all: Vec<_> = guard::check(&h.paths, &h.p).into_iter().map(|f| f.file).collect();
    guard::switch_off(&h.paths, &mut h.p, &all).unwrap();
    assert!(guard::check(&h.paths, &h.p).is_empty() && h.at("mods/api.jar.disabled").is_file());
    guard::forget(&h.paths, &guard::allowed(&h.paths)[0].sha512).unwrap();
    assert!(guard::allowed(&h.paths).is_empty());
}

#[test]
fn a_profile_moves_to_another_computer_with_everything_explained() {
    let (mut h, m) = (Home::new(), Mock::start());
    (h.p.memory_mb, h.p.window, h.p.jvm_args) = (2560, (1600, 900), "-XX:+UseZGC".into());
    profile::save(&h.paths, &h.p).unwrap();
    // Three mods from Modrinth: one still fits, one is only for another version, one was taken down.
    let (list, mut items, mut known) = (h.p.dir(&h.paths).join("content.json"), vec![], serde_json::Map::new());
    for (id, game, gone) in [("good", GAME, false), ("older", "1.20.1", false), ("gone", GAME, true)] {
        let b = jar(id, "3");
        h.put(&format!("mods/{id}.jar"), &b);
        items.push(json!({"id": uuid::Uuid::new_v4(), "kind": "mod", "file_name": format!("{id}.jar"), "title": id, "version": "3", "sha512": sha512(&b), "size": b.len(), "source": {"provider": "modrinth", "project_id": id, "version_id": format!("V{id}"), "file_url": format!("https://cdn.modrinth.com/data/{id}/versions/V{id}/{id}.jar"), "page": ""}}));
        write_json(&list, &json!({"schema": 1, "items": items})).unwrap();
        let url = format!("cdn.modrinth.com/data/{id}/versions/V{id}/{id}.jar");
        if !gone { known.insert(sha512(&b), json!({"id": format!("V{id}"), "project_id": id, "name": id, "version_number": "3", "version_type": "release", "game_versions": [game], "loaders": ["fabric"], "date_published": "2026-01-01T00:00:00Z", "dependencies": [], "files": []})); m.on(&url, Canned::ok(b)); }
    }
    m.on("api.modrinth.com/v2/version_files", Canned::ok(serde_json::Value::Object(known).to_string()));
    // Things that must stay here, and one file that the pack may carry.
    h.put("servers.dat", b"secret server");
    fs::write(h.paths.root.join("accounts.json"), b"{\"marker\":\"ACCOUNT\"}").unwrap();
    let out = h.t.0.join("out.mrpack");
    pack::export(&h.paths, &h.p, &out, ExportOptions::default(), &JobCtx::default()).unwrap();
    let names: Vec<String> = { let mut z = zip::ZipArchive::new(fs::File::open(&out).unwrap()).unwrap(); (0..z.len()).map(|i| z.by_index(i).unwrap().name().unwrap().into_owned()).collect() };
    assert!(names.iter().any(|n| n == "overrides/mods/calm-1.jar") && names.iter().any(|n| n == "overrides/resourcepacks/Open pack/assets/a.txt"), "{names:?}");
    assert!(!names.iter().any(|n| n.contains("saves") || n.contains("servers") || n.contains("accounts") || n.contains("options.txt")), "{names:?}");
    let own = northstar_core::archive::read_text(&out, "northstar.profile.json", 1 << 20).unwrap();
    assert!(!own.contains("ACCOUNT") && !own.to_lowercase().contains(&std::env::var("USERNAME").unwrap().to_lowercase()), "{own}");

    // The other computer.
    let t2 = Temp::new();
    let there = t2.paths();
    let v = pack::inspect(&out).unwrap();
    let found = pack::check(&m.http(), &there, &v, &Cancel::default()).unwrap();
    let state = |f: &str| found.iter().find(|c| c.path.ends_with(f)).unwrap_or_else(|| panic!("{f}: {found:?}")).state.clone();
    assert_eq!(state("good.jar"), State::Ready);
    assert_eq!(state("calm-1.jar"), State::Bundled);
    assert!(matches!(state("older.jar"), State::Incompatible(w) if w.contains("1.20.1")));
    assert!(matches!(state("gone.jar"), State::Unavailable(w) if w.contains("any more")));
    assert!(profile::load_all(&there).0.is_empty(), "checking changes nothing");
    let o = ImportOptions { memory_mb: 4096, settings: true, skip: found.iter().filter(|c| matches!(c.state, State::Incompatible(_) | State::Unavailable(_))).map(|c| c.path.clone()).collect() };
    let q = pack::import(&m.http(), &there, &[], &v, &o, 2, &JobCtx::default()).unwrap();
    assert_eq!((q.memory_mb, q.window, q.jvm_args.as_str(), q.game_version.as_str(), q.loader.clone()), (2560, (1600, 900), "-XX:+UseZGC", GAME, h.p.loader.clone()));
    assert_eq!(files(&q.game_dir(&there).join("mods")), ["calm-1.jar", "good.jar", "lantern-1.jar"]);
    assert_eq!(options::active_packs(&there, &q), ["Open pack"]);
    assert!(!q.game_dir(&there).join("saves").exists());
    let plain = pack::import(&m.http(), &there, std::slice::from_ref(&q), &v, &ImportOptions { settings: false, ..o.clone() }, 2, &JobCtx::default()).unwrap();
    assert!(plain.memory_mb == 4096 && plain.jvm_args.is_empty() && plain.name != q.name);

    // Worlds only when asked for. Files that are left out are still listed.
    pack::export(&h.paths, &h.p, &out, ExportOptions { worlds: true, local_files: false, ..Default::default() }, &JobCtx::default()).unwrap();
    let v = pack::inspect(&out).unwrap();
    let found = pack::check(&m.http(), &there, &v, &Cancel::default()).unwrap();
    assert!(found.iter().any(|c| c.path == "mods/calm-1.jar" && matches!(&c.state, State::Unavailable(w) if w.contains("left out of the pack"))));
    let q = pack::import(&m.http(), &there, &[], &v, &ImportOptions { skip: found.iter().filter(|c| c.state != State::Ready).map(|c| c.path.clone()).collect(), ..o }, 2, &JobCtx::default()).unwrap();
    assert_eq!(fs::read_to_string(q.game_dir(&there).join("saves/World/level.dat")).unwrap(), "world");
}

#[test]
fn packs_with_foreign_hosts_or_cheat_clients_are_explained_and_never_installed() {
    let (h, m) = (Home::new(), Mock::start());
    let bad = jar_with("helper", "1", &[("dev/zprestige/Main.class", b"x")]);
    let idx = json!({"formatVersion": 1, "game": "minecraft", "versionId": "1", "name": "Odd", "dependencies": {"minecraft": GAME, "fabric-loader": "0.16.9"}, "files": [
        {"path": "mods/far.jar", "hashes": {"sha512": "a".repeat(128)}, "downloads": ["https://files.example/far.jar"], "fileSize": 1},
        {"path": "mods/blind.jar", "hashes": {}, "downloads": ["https://cdn.modrinth.com/data/a/versions/b/blind.jar"], "fileSize": 1}]}).to_string();
    // A pack can claim anything about itself.
    let own = json!({"format": 1, "settings": {"memory_mb": 9999999, "window": [1, 1], "fullscreen": false, "jvm_args": "-javaagent:x.jar"}, "items": [{"kind": "mod", "title": "X", "path": "../../x.jar", "missing": true}], "active_packs": ["../../x"], "shader": "..\\x"}).to_string();
    let f = h.t.0.join("odd.mrpack");
    zip(&f, &[("modrinth.index.json", idx.as_bytes()), ("northstar.profile.json", own.as_bytes()), ("overrides/mods/helper.jar", &bad), ("overrides/config/a.json", b"{}")]);
    let v = pack::inspect(&f).unwrap();
    let s = v.own.as_ref().unwrap().settings.as_ref().unwrap();
    assert!(s.jvm_args.is_empty() && s.window == (640, 480) && s.memory_mb < 9_999_999);
    let found = pack::check(&m.http(), &h.paths, &v, &Cancel::default()).unwrap();
    let state = |f: &str| found.iter().find(|c| c.path.ends_with(f)).unwrap().state.clone();
    assert!(matches!(state("far.jar"), State::Unavailable(w) if w.contains("outside Modrinth")));
    assert!(matches!(state("blind.jar"), State::Unavailable(w) if w.contains("checksum")));
    assert!(matches!(state("helper.jar"), State::Refused(w) if w.contains("Prestige")));
    assert_eq!(m.hits(""), 0, "nothing was asked for files that can't be had");
    let none = ImportOptions { memory_mb: 2048, settings: true, ..Default::default() };
    assert!(matches!(pack::import(&m.http(), &h.paths, &[], &v, &none, 2, &JobCtx::default()), Err(Error::Blocked(_))));
    let mut o = none;
    o.skip = ["mods/far.jar", "mods/blind.jar"].map(String::from).into();
    assert!(matches!(pack::import(&m.http(), &h.paths, &[], &v, &o, 2, &JobCtx::default()), Err(Error::Blocked(w)) if w.contains("Prestige")), "even when the check is skipped");
    assert_eq!(profile::load_all(&h.paths).0.len(), 1);
    o.skip = found.iter().map(|c| c.path.clone()).collect();
    let p = pack::import(&m.http(), &h.paths, &[], &v, &o, 2, &JobCtx::default()).unwrap();
    assert!(files(&p.game_dir(&h.paths).join("mods")).is_empty() && p.game_dir(&h.paths).join("config/a.json").is_file());
}

#[test]
fn applying_pending_changes_makes_a_restore_point_first() {
    let mut h = Home::new();
    let r = pending::plan_removal(&h.paths, &h.p, &[h.id("calm")]).unwrap();
    pending::queue_removal(&h.paths, &h.p, &r.items).unwrap();
    assert!(pending::apply(&h.paths, &mut h.p).unwrap().unwrap().error.is_none());
    assert_eq!(files(&h.at("mods")), ["lantern-1.jar"]);
    let l = restore::list(&h.paths, &h.p);
    assert_eq!((l.len(), l[0].reason.as_str()), (1, "Apply 1 pending change"));
    restore::roll_back(&h.paths, &mut h.p, &l[0].id, true).unwrap();
    assert_eq!(files(&h.at("mods")), ["calm-1.jar", "lantern-1.jar"]);
}
