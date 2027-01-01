//! Developer check, not part of the app. Starts a real Minecraft with the in-game mod screen and a test driver that
//! presses its buttons. Run it only through `tools/quiet-run.ps1`, which keeps the game off the screen.
//!   live_companion <data-dir> <version> <driver.jar>
//! Game files come from the usual places. Mods, packs and lists come from a fake Modrinth on this computer.
#[path = "../tests/common/mod.rs"]
mod common;
use common::*;
use northstar_core::companion::{self, Desk, Host};
use northstar_core::content::{self, ContentKind};
use northstar_core::ipc::{Address, Line};
use northstar_core::jobs::{JobCtx, Jobs};
use northstar_core::launch::{self, Extra, Place, Session};
use northstar_core::loaders::{self, Loader, LoaderKind};
use northstar_core::net::Http;
use northstar_core::paths::{Paths, now_unix, write_json};
use northstar_core::profile::{self, Profile};
use northstar_core::{install, java, options, pending};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

/// Where the player was last, and how often a restart was asked for.
type Last = Arc<Mutex<(Option<Place>, u32)>>;
struct Lobby(Jobs, Last);
impl Host for Lobby {
    fn jobs(&self) -> &Jobs { &self.0 }
    fn icon(&self, url: &str) -> Option<(u32, u32, Vec<u8>)> {
        let n = url.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
        Some((32, 32, (0..32 * 32).flat_map(|i| { let (x, y) = (i % 32, i / 32); let edge = (x - 16i32).abs() + (y - 16i32).abs() < 12; if edge { [255, 235, 190, 255] } else { [(n >> 16 & 127) as u8 + 60, (n >> 8 & 127) as u8 + 50, (n & 127) as u8 + 70, 255] } }).collect()))
    }
    fn changed(&self, _: uuid::Uuid) {}
    fn place(&self, _: uuid::Uuid, at: Option<Place>) { self.1.lock().unwrap().0 = at; }
    fn restart(&self, _: uuid::Uuid) -> northstar_core::Result<()> { self.1.lock().unwrap().1 += 1; Ok(()) }
}

fn jar(id: &str, name: &str) -> Vec<u8> {
    let f = std::env::temp_dir().join(format!("northstar-{}.jar", uuid::Uuid::new_v4()));
    let filler: Vec<u8> = (0..400_000).scan(0x9E3779B9u32 ^ id.len() as u32, |s, _| { *s ^= *s << 13; *s ^= *s >> 17; *s ^= *s << 5; Some(*s as u8) }).collect();
    zip(&f, &[("fabric.mod.json", json!({"schemaVersion": 1, "id": id, "version": "1.0.0", "name": name}).to_string().as_bytes()), ("filler.bin", &filler)]);
    let b = std::fs::read(&f).unwrap();
    std::fs::remove_file(f).unwrap();
    b
}
const NAMES: [(&str, &str); 26] = [("Lantern", "Soft light for things you hold, with settings for brightness and range."), ("Glowlib", "Library for mods that add light."), ("Calm", "Quieter menus and fewer sounds at night."), ("Cartographer", "Draws a map of the places you have visited."), ("Paperclip", "Keeps notes that belong to a world."), ("Quickstack", "Moves items into nearby chests."), ("Wayfarer", "Signs that show the way home."), ("Tidepool", "Small creatures for beaches and rivers."), ("Brickwork", "More shapes for walls, stairs and paths."), ("Hearth", "Fireplaces with chimneys that smoke."), ("Overlook", "A camera that frames screenshots."), ("Almanac", "Shows the date, the moon and the season."), ("Riverbend", "Bridges and boats."), ("Thimble", "Sewing for banners and tents."), ("Sundial", "Clocks that work outdoors."), ("Larkspur", "Flowers in many colours."), ("Cobbler", "Shoes for every path."), ("Postbox", "Letters between players of a world."), ("Kiln", "Pottery with your own patterns."), ("Tinderbox", "Campfires that keep burning."), ("Orchard", "Fruit trees and baskets."), ("Windowbox", "Plants for windowsills."), ("Ledger", "Lists what is in every chest."), ("Compass Rose", "Directions at the top of the screen."), ("Snowglobe", "Tiny worlds in glass."), ("Driftwood", "Furniture from the shore.")];

fn version(id: &str, name: &str, file: &str, b: &[u8], loader: &str, game: &str, deps: Value) -> Value {
    json!([{"id": format!("V{id}"), "project_id": id, "name": name, "version_number": "1.0.0", "version_type": "release", "game_versions": [game], "loaders": [loader], "date_published": "2026-12-01T00:00:00Z", "dependencies": deps, "files": [{"hashes": {"sha1": sha1(b), "sha512": sha512(b)}, "url": format!("https://cdn.modrinth.com/data/{id}/{file}"), "filename": file, "primary": true, "size": b.len()}]}])
}
fn shop(game: &str) -> Mock {
    let m = Mock::start();
    let mut hits = vec![];
    let mut projects = vec![];
    for (n, (name, text)) in NAMES.iter().enumerate() {
        let (id, slug) = (format!("MOD{n:05}"), name.to_lowercase().replace(' ', "-"));
        let (b, file, icon) = (jar(&slug, name), format!("{slug}-1.0.0.jar"), format!("https://cdn.modrinth.com/data/{id}/icon.png"));
        let p = json!({"id": id, "slug": slug, "title": name, "description": text, "project_type": "mod", "game_versions": [game], "loaders": ["fabric"], "license": {"id": "MIT", "name": "MIT License", "url": null}, "icon_url": icon, "downloads": 1_950_000 / (n as u64 + 1), "client_side": "required", "server_side": if n % 3 == 0 { "unsupported" } else { "optional" }, "team": "TEAM0001"});
        m.on(&format!("api.modrinth.com/v2/project/{id}"), Canned::ok(p.to_string()));
        let deps = match n { 0 => json!([{"project_id": "MOD00001", "version_id": null, "file_name": null, "dependency_type": "required"}, {"project_id": "MOD00004", "version_id": null, "file_name": null, "dependency_type": "optional"}]), _ => json!([]) };
        m.on(&format!("api.modrinth.com/v2/project/{id}/version"), Canned::ok(version(&id, name, &file, &b, "fabric", game, deps).to_string()));
        m.on(&format!("cdn.modrinth.com/data/{id}/{file}"), Canned { slow: true, ..Canned::ok(b) });
        hits.push(json!({"project_id": id, "slug": slug, "title": name, "description": text, "author": "Example author", "versions": [game], "downloads": p["downloads"], "icon_url": icon, "client_side": "required", "server_side": p["server_side"]}));
        projects.push(p);
    }
    let f = std::env::temp_dir().join(format!("northstar-{}.zip", uuid::Uuid::new_v4()));
    zip(&f, &[("pack.mcmeta", br#"{"pack":{"description":"Test","min_format":1,"max_format":999}}"#), ("assets/minecraft/lang/en_us.json", br#"{"menu.options":"Options (pack on)"}"#)]);
    let z = std::fs::read(&f).unwrap();
    std::fs::remove_file(f).unwrap();
    m.on("api.modrinth.com/v2/project/PACKPACK", Canned::ok(json!({"id": "PACKPACK", "slug": "soft", "title": "Soft", "description": "Calmer colours.", "project_type": "resourcepack", "game_versions": [game], "loaders": ["minecraft"]}).to_string()));
    m.on("api.modrinth.com/v2/project/PACKPACK/version", Canned::ok(version("PACKPACK", "Soft", "soft.zip", &z, "minecraft", game, json!([])).to_string()));
    m.on("cdn.modrinth.com/data/PACKPACK/soft.zip", Canned::ok(z));
    m.on("api.modrinth.com/v2/teams", Canned::ok("[]"));
    m.on("api.modrinth.com/v2/projects", Canned::ok(json!(projects).to_string()));
    m.on_query("api.modrinth.com/v2/search", move |path| {
        let u = format!("http://x{path}").parse::<url::Url>().unwrap();
        let get = |k: &str| u.query_pairs().find(|q| q.0 == k).map(|q| q.1.into_owned()).unwrap_or_default();
        let (q, at) = (get("query").to_lowercase(), get("offset").parse::<usize>().unwrap_or(0));
        let found: Vec<Value> = if get("facets").contains("resourcepack") { vec![json!({"project_id": "PACKPACK", "slug": "soft", "title": "Soft", "description": "Calmer colours for grass, leaves and water.", "author": "Example author", "versions": [], "downloads": 5400})] } else if get("facets").contains("shader") { vec![] } else { hits.iter().filter(|h| h["title"].as_str().unwrap().to_lowercase().contains(&q)).cloned().collect() };
        Canned::ok(json!({"total_hits": found.len(), "offset": at, "hits": found.into_iter().skip(at).take(20).collect::<Vec<_>>()}).to_string())
    });
    m
}
/// A saved copy of a curated list, so that nothing is asked from GitHub.
fn curated(paths: &Paths, game: &str) {
    let (mut tree, mut entries) = (vec![], serde_json::Map::new());
    for (n, (name, text)) in NAMES.iter().enumerate().take(9) {
        let sha = format!("{n:040x}");
        tree.push(json!([format!("data/oneclient/bundles/.mrpacks/{game}-fabric/{}/mods/{n}.pw.toml", if n % 2 == 0 { "Utility" } else { "World" }), sha]));
        entries.insert(sha, json!({"name": name, "categories": [], "kind": "mod", "side": "client", "hidden": false, "modrinth": if n == 8 { Value::Null } else { json!(format!("MOD{n:05}")) }, "github": if n == 8 { json!(["someone/brickwork", "1.0"]) } else { Value::Null }, "description": text, "authors": "Example author", "file_name": format!("{name}.jar")}));
    }
    write_json(&northstar_core::curated::cache_file(paths), &json!({"format": 2, "refreshed": now_unix(), "commit": "0".repeat(40), "changed": "2026-12-01T00:00:00Z", "tree": tree, "entries": entries})).unwrap();
}

struct Live { paths: Paths, game: Http, shop: Http, driver: PathBuf, last: Last, enter: std::cell::RefCell<Option<Place>> }
impl Live {
    fn line(&self, p: &Profile, a: &Address) -> Line {
        let (paths, shop, host) = (self.paths.clone(), self.shop.clone(), Arc::new(Lobby(Jobs::default(), self.last.clone())));
        Line::open(a, if p.companion { Desk::new(paths, shop, p.id, 4, host) } else { Desk::menu_only(paths, shop, p.id, host) }.handler()).unwrap()
    }
    fn play(&self, p: &mut Profile, inst: &install::Installed, j: &java::JavaInstall, turn: &str) -> northstar_core::Result<launch::Exit> {
        let mut extra = Extra { jvm: companion::install(&self.paths, &p.game_version)?, keep_out: true, enter: self.enter.borrow().clone(), ..Default::default() };
        extra.jvm[0].push_str(&format!(";{}", self.driver.display()));
        let a = Address::new();
        let mut line = Some(self.line(p, &a));
        let mut who = Session::demo_for_smoke_test();
        if turn == "guest" { who.name = "Guest".into(); }
        let mut spec = launch::build_spec_with(&self.paths, p, inst, &j.exe(), &who, "", &extra)?;
        spec.env = a.env();
        spec.env.extend(companion::env(p, northstar_core::badges::shown(&self.shop)));
        assert!(!spec.display().contains(&a.key), "the key must not be in the command line");
        spec.env.push(("NORTHSTAR_DRIVER".into(), turn.into()));
        launch::prepare(&self.paths, inst, &spec)?;
        let run = launch::start(&self.paths, p, &spec)?;
        let (pid, pp, g) = (run.pid, self.paths.clone(), p.game_dir(&self.paths));
        line.as_ref().unwrap().allow(pid);
        a.keep(&self.paths, p.id)?;
        let w = { let g = g.clone(); std::thread::spawn(move || run.wait(&pp, &g)) };
        let t = Instant::now();
        while !w.is_finished() {
            std::thread::sleep(Duration::from_millis(200));
            if g.join("close-me").exists() {
                std::fs::remove_file(g.join("close-me")).unwrap();
                println!("asked to close: {:?}", launch::Running::ask_to_close(&self.paths, p.id));
            }
            if g.join("close-launcher").exists() && line.is_some() && !g.join("open-launcher").exists() { line = None; println!("line closed"); }
            if g.join("open-launcher").exists() && line.is_none() { let a = Address::kept(&self.paths, p.id).unwrap(); let l = self.line(p, &a); l.allow(pid); line = Some(l); println!("line open again"); }
            if t.elapsed() > Duration::from_secs(600) { println!("took too long"); launch::Running::kill_pid(&self.paths, p.id)?; }
        }
        Ok(w.join().unwrap())
    }
}
fn mods(g: &Path) -> Vec<String> { let mut v: Vec<_> = std::fs::read_dir(g.join("mods")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(); v.sort(); v }

fn main() -> northstar_core::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let paths = Paths::at(a[1].clone().into())?;
    let (ctx, game) = (JobCtx::default(), Http::new(Arc::new(RwLock::new(Default::default()))));
    let m = shop(&a[2]);
    curated(&paths, &a[2]);
    // "online": through the real list of this release, with made-up players only.
    let (badge, online) = (std::env::var("NORTHSTAR_BADGES").is_ok(), std::env::var("NORTHSTAR_BADGES").is_ok_and(|v| v == "online"));
    let l = Live { shop: if online { Http::new(Arc::new(RwLock::new(northstar_core::settings::Privacy { badges: true, ..Default::default() }))) } else if badge { m.badges() } else { m.http() }, game, driver: PathBuf::from(&a[3]).canonicalize().map(|p| PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap(), paths, last: Default::default(), enter: Default::default() };
    let v = loaders::versions(&l.game, LoaderKind::Fabric, &a[2], &ctx.cancel)?;
    let loader = Loader { kind: LoaderKind::Fabric, version: loaders::recommended(&v).unwrap().version.clone() };
    let mut p = profile::create(&l.paths, &profile::load_all(&l.paths).0, profile::NewProfile { name: "Evening world".into(), game_version: a[2].clone(), snapshot: false, loader, custom_dir: None, memory_mb: std::env::var("NORTHSTAR_MEMORY").ok().and_then(|m| m.parse().ok()).unwrap_or(3072), jvm_args: String::new(), window: std::env::var("NORTHSTAR_SIZE").ok().and_then(|s| { let (a, b) = s.split_once('x')?; Some((a.parse().ok()?, b.parse().ok()?)) }).unwrap_or((1280, 720)), fullscreen: false })?;
    let g = p.game_dir(&l.paths);
    for (id, n) in [("oldie", "Old Lamp"), ("keeper", "Keeper")] { std::fs::write(g.join("mods").join(format!("{id}.jar")), jar(id, n)).unwrap(); }
    options::change(&l.paths, &mut p, &[("soundCategory_master".into(), Some("0.0".into())), ("onboardAccessibility".into(), Some("false".into())), ("tutorialStep".into(), Some("none".into())), ("renderDistance".into(), Some("4".into())), ("guiScale".into(), Some(std::env::var("NORTHSTAR_SCALE").unwrap_or("2".into())))])?;
    let inst = install::install(&l.game, &l.paths, &p.game_version, &p.loader, 12, false, &ctx)?;
    let req = inst.version.java();
    let j = match java::pick(&p.java, &req, &java::detect(&l.paths)) { java::Pick::Ready(j, _) => j, // For this check only: a newer Java that is already here, instead of downloading the right one.
        java::Pick::Missing(m) => { println!("{m} Using the newest one."); java::detect(&l.paths).into_iter().max_by_key(|j| j.major).unwrap() } };
    options::seed(&l.paths, &mut p, install::jar_info(&inst.client_jar).map(|i| i.0))?;
    println!("java {}; game folder {}", j.version, g.display());
    let before = mods(&g);
    // Visited land on a server: one game opens its world to another one on this computer only. "host" or "guest".
    if let Ok(side) = std::env::var("NORTHSTAR_PAIR") {
        (p.stars, p.keep_land) = (side == "guest", side == "guest");
        p.jvm_args = std::env::var("NORTHSTAR_JVM").unwrap_or_default();
        profile::save(&l.paths, &p)?;
        if let Ok(d) = std::env::var("NORTHSTAR_EXTRA") { for f in std::fs::read_dir(d).unwrap().flatten() { std::fs::copy(f.path(), g.join("mods").join(f.file_name())).unwrap(); } }
        options::change(&l.paths, &mut p, &[("renderDistance".into(), Some("8".into())), ("simulationDistance".into(), Some("5".into())), ("maxFps".into(), Some("60".into())), ("inactivityFpsLimit".into(), Some("\"minimized\"".into()))])?;
        println!("exit: {:?}\n{}", l.play(&mut p, &inst, &j, &side)?, std::fs::read_to_string(g.join("driver.log")).unwrap_or_default());
        println!("saved switches: {:?}", { let p = profile::load_all(&l.paths).0.remove(0); (p.stars, p.keep_land) });
        return Ok(());
    }
    // The far view: how many chunks arrive, and what that costs.
    if let Ok(s) = std::env::var("NORTHSTAR_FAR") {
        p.stars = s == "on";
        p.jvm_args = std::env::var("NORTHSTAR_JVM").unwrap_or_default();
        profile::save(&l.paths, &p)?;
        if let Ok(d) = std::env::var("NORTHSTAR_EXTRA") { for f in std::fs::read_dir(d).unwrap().flatten() { std::fs::copy(f.path(), g.join("mods").join(f.file_name())).unwrap(); } }
        let own = std::env::var("NORTHSTAR_OWN").unwrap_or("12".into());
        options::change(&l.paths, &mut p, &[("renderDistance".into(), Some(own.clone())), ("simulationDistance".into(), Some(std::env::var("NORTHSTAR_SIM").unwrap_or("8".into()))), ("maxFps".into(), Some("260".into())), ("enableVsync".into(), Some("false".into())), ("inactivityFpsLimit".into(), Some("\"minimized\"".into()))])?;
        println!("exit: {:?}\n{}", l.play(&mut p, &inst, &j, "stars")?, std::fs::read_to_string(g.join("driver.log")).unwrap_or_default());
        let kept = std::fs::read_to_string(p.options_file(&l.paths)).unwrap_or_default();
        println!("own setting kept: {}; saved switch: {}", kept.lines().any(|x| x == format!("renderDistance:{own}")), profile::load_all(&l.paths).0[0].stars);
        return Ok(());
    }
    // Only the menu background, as for a new profile: swapped in the game, remembered, swapped back.
    if std::env::var("NORTHSTAR_LOOK").is_ok() {
        for (turn, plain) in [(1, true), (2, false)] {
            println!("start {turn}: {:?}", l.play(&mut p, &inst, &j, "menu")?);
            p = profile::load_all(&l.paths).0.remove(0);
            assert_eq!(p.menu_plain, plain, "the choice was not saved");
        }
        println!("{}", std::fs::read_to_string(g.join("driver.log")).unwrap_or_default());
        assert_eq!(mods(&g), before);
        return Ok(());
    }
    // Practice times: carts, crits and stun slams, done with real items. Some earlier times are there already.
    if std::env::var("NORTHSTAR_PRACTISE").is_ok() {
        p.practice = true;
        profile::save(&l.paths, &p)?;
        if let Ok(d) = std::env::var("NORTHSTAR_EXTRA") { for f in std::fs::read_dir(d).unwrap().flatten() { std::fs::copy(f.path(), g.join("mods").join(f.file_name())).unwrap(); } }
        let f = g.join("northstar").join("practice.json");
        let day = now_unix() as i64 * 1000 - 90_000_000;
        let tries = |from: i64, note: &str| (0..26i64).map(|i| json!([day + i * 400_000, from + (i * 37 % 23) * 9 - i * 5, i % 5 != 2, note])).collect::<Vec<_>>();
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, json!({"format": 1, "place": 0, "moves": {"bow": {"best": 262, "tries": tries(420, "Bow, rail +140, cart +120")}, "crossbow": {"best": 505, "tries": tries(640, "Rail, cart +160, fire +150, crossbow +190")}, "crit": {"best": 12, "tries": tries(140, "Weapon 100% ready")}, "slam": {"best": 40, "tries": tries(170, "Fell 6.4 blocks")}}}).to_string()).unwrap();
        println!("practice: {:?}\n{}", l.play(&mut p, &inst, &j, "practice")?, std::fs::read_to_string(g.join("driver.log")).unwrap_or_default());
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        println!("saved: place {}, tries {:?}", v["place"], ["bow", "crossbow", "crit", "slam", "hit", "combo", "wtap", "break", "wind", "glide", "swap", "crystal", "obsidian", "anchor", "totem", "rod", "bucket", "clutch", "draw", "potion", "pearl"].map(|m| (v["moves"][m]["tries"].as_array().unwrap().len(), v["moves"][m]["best"].as_i64())));
        println!("key kept: {}", std::fs::read_to_string(p.options_file(&l.paths)).unwrap_or_default().contains("key_Practice (NorthstarClient):key.keyboard.y"));
        return Ok(());
    }
    // Badges next to made-up players, with real, forged and borrowed proofs.
    if std::env::var("NORTHSTAR_OWN_BADGE").is_ok() {
        println!("own badge: {:?}\n{}", l.play(&mut p, &inst, &j, "badge")?, std::fs::read_to_string(g.join("driver.log")).unwrap_or_default());
        return Ok(());
    }
    if badge {
        println!("badge start: {:?}\n{}", l.play(&mut p, &inst, &j, "badge")?, std::fs::read_to_string(g.join("driver.log")).unwrap_or_default());
        if online {
            let log = std::fs::read_to_string(g.join("driver.log")).unwrap_or_default();
            let made: Vec<&str> = log.lines().filter_map(|x| x.strip_prefix("entry ")).collect();
            for id in &made { northstar_core::badges::withdraw(&l.shop, id)?; }
            println!("made-up entries: {}, left in the list: {}", made.len(), northstar_core::badges::look(&l.shop, made.iter().copied())?.len());
            return Ok(());
        }
        for _ in 0..100 { if m.routes.lock().unwrap().stored.len() < 5 { break; } std::thread::sleep(Duration::from_millis(50)); }
        println!("entries left after the game has closed: {}", m.routes.lock().unwrap().stored.len());
        return Ok(());
    }
    p.companion = true;
    profile::save(&l.paths, &p)?;
    // Mods chosen inside a world, the restart button, and back in the same world with them. Then a server.
    if std::env::var("NORTHSTAR_AGAIN").is_ok() {
        let log = || { let s = std::fs::read_to_string(g.join("driver.log")).unwrap_or_default(); let _ = std::fs::remove_file(g.join("driver.log")); s };
        if let Ok(w) = std::env::var("NORTHSTAR_WORLD") {
            *l.enter.borrow_mut() = Some(Place::World("Demo_World".into()));
            std::fs::create_dir_all(g.join("saves")).unwrap();
            std::fs::rename(w, g.join("saves").join("Demo_World")).unwrap();
            println!("second: {:?}\n{}", l.play(&mut p, &inst, &j, "back")?, log());
            return Ok(());
        }
        let e = l.play(&mut p, &inst, &j, "again")?;
        let (at, asked) = l.last.lock().unwrap().clone();
        println!("first: {e:?}\n{}restart asked {asked} times, at {at:?}", log());
        assert!(e.code == 0 && asked == 1 && matches!(at, Some(Place::World(_))) && mods(&g) == before);
        println!("applied: {:?}", pending::apply(&l.paths, &mut p)?);
        *l.enter.borrow_mut() = at;
        println!("second: {:?}\n{}", l.play(&mut p, &inst, &j, "back")?, log());
        let s = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        *l.enter.borrow_mut() = Place::read(&json!({"server": s.local_addr().unwrap().to_string()}));
        let f = g.join("reached");
        std::thread::spawn(move || { use std::io::Read; let (mut c, _) = s.accept().unwrap(); let mut b = [0u8; 64]; let n = c.read(&mut b).unwrap(); println!("the server was called: {}", String::from_utf8_lossy(&b[..n]).contains("127.0.0.1")); std::fs::write(f, "x").unwrap(); std::thread::sleep(Duration::from_secs(5)); });
        println!("third: {:?}\n{}", l.play(&mut p, &inst, &j, "server")?, log());
        return Ok(());
    }
    if std::env::var("NORTHSTAR_SIZE").is_ok() { println!("{:?}\n{}", l.play(&mut p, &inst, &j, "small")?, std::fs::read_to_string(g.join("driver.log")).unwrap_or_default()); return Ok(()); }
    let e = l.play(&mut p, &inst, &j, "first")?;
    println!("first exit: {e:?}");
    println!("{}", std::fs::read_to_string(g.join("driver.log")).unwrap_or_default());
    assert_eq!(mods(&g), before, "the mods folder must not change while the game runs");
    let q = pending::load(&l.paths, &p)?;
    println!("waiting: add {:?}, remove {:?}", q.add.iter().map(|a| &a.item.file_name).collect::<Vec<_>>(), q.remove.iter().map(|r| &r.file_name).collect::<Vec<_>>());
    println!("applied: {:?}", pending::apply(&l.paths, &mut p)?);
    println!("mods now: {:?}", mods(&g));
    println!("packs: {:?}", content::list(&l.paths, &p)?.iter().filter(|i| i.kind == ContentKind::ResourcePack).map(|i| (&i.file_name, i.enabled)).collect::<Vec<_>>());
    let _ = std::fs::rename(g.join("driver.log"), g.join("driver-1.log"));
    for f in ["close-launcher", "open-launcher"] { let _ = std::fs::remove_file(g.join(f)); }
    let e = l.play(&mut p, &inst, &j, "second")?;
    println!("second exit: {e:?}\n{}", std::fs::read_to_string(g.join("driver.log")).unwrap_or_default());
    Ok(())
}
