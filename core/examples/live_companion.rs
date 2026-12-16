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
use northstar_core::launch::{self, Extra, Session};
use northstar_core::loaders::{self, Loader, LoaderKind};
use northstar_core::net::Http;
use northstar_core::paths::{Paths, now_unix, write_json};
use northstar_core::profile::{self, Profile};
use northstar_core::{install, java, options, pending};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

struct Lobby(Jobs);
impl Host for Lobby {
    fn jobs(&self) -> &Jobs { &self.0 }
    fn icon(&self, url: &str) -> Option<(u32, u32, Vec<u8>)> {
        let n = url.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
        Some((32, 32, (0..32 * 32).flat_map(|i| { let (x, y) = (i % 32, i / 32); let edge = (x - 16i32).abs() + (y - 16i32).abs() < 12; if edge { [255, 235, 190, 255] } else { [(n >> 16 & 127) as u8 + 60, (n >> 8 & 127) as u8 + 50, (n & 127) as u8 + 70, 255] } }).collect()))
    }
    fn changed(&self, _: uuid::Uuid) {}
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
    write_json(&northstar_core::curated::cache_file(paths), &json!({"refreshed": now_unix(), "commit": "0".repeat(40), "changed": "2026-12-01T00:00:00Z", "tree": tree, "entries": entries})).unwrap();
}

struct Live { paths: Paths, game: Http, shop: Http, driver: PathBuf }
impl Live {
    fn line(&self, p: &Profile, a: &Address) -> Line { Line::open(a, Desk::new(self.paths.clone(), self.shop.clone(), p.id, 4, Arc::new(Lobby(Jobs::default()))).handler()).unwrap() }
    fn play(&self, p: &mut Profile, inst: &install::Installed, j: &java::JavaInstall, turn: &str) -> northstar_core::Result<launch::Exit> {
        let mut extra = Extra { jvm: companion::install(&self.paths, &p.game_version)?, keep_out: true, ..Default::default() };
        extra.jvm[0].push_str(&format!(";{}", self.driver.display()));
        let a = Address::new();
        let mut line = Some(self.line(p, &a));
        let mut spec = launch::build_spec_with(&self.paths, p, inst, &j.exe(), &Session::demo_for_smoke_test(), "", &extra)?;
        spec.env = a.env();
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
    let l = Live { shop: m.http(), game, driver: PathBuf::from(&a[3]).canonicalize().map(|p| PathBuf::from(p.to_string_lossy().trim_start_matches(r"\\?\"))).unwrap(), paths };
    let v = loaders::versions(&l.game, LoaderKind::Fabric, &a[2], &ctx.cancel)?;
    let loader = Loader { kind: LoaderKind::Fabric, version: loaders::recommended(&v).unwrap().version.clone() };
    let mut p = profile::create(&l.paths, &profile::load_all(&l.paths).0, profile::NewProfile { name: "Evening world".into(), game_version: a[2].clone(), snapshot: false, loader, custom_dir: None, memory_mb: 3072, jvm_args: String::new(), window: std::env::var("NORTHSTAR_SIZE").ok().and_then(|s| { let (a, b) = s.split_once('x')?; Some((a.parse().ok()?, b.parse().ok()?)) }).unwrap_or((1280, 720)), fullscreen: false })?;
    let g = p.game_dir(&l.paths);
    for (id, n) in [("oldie", "Old Lamp"), ("keeper", "Keeper")] { std::fs::write(g.join("mods").join(format!("{id}.jar")), jar(id, n)).unwrap(); }
    options::change(&l.paths, &mut p, &[("soundCategory_master".into(), Some("0.0".into())), ("onboardAccessibility".into(), Some("false".into())), ("renderDistance".into(), Some("4".into())), ("guiScale".into(), Some(std::env::var("NORTHSTAR_SCALE").unwrap_or("2".into())))])?;
    let inst = install::install(&l.game, &l.paths, &p.game_version, &p.loader, 12, false, &ctx)?;
    let req = inst.version.java();
    let j = match java::pick(&p.java, &req, &java::detect(&l.paths)) { java::Pick::Ready(j, _) => j, // For this check only: a newer Java that is already here, instead of downloading the right one.
        java::Pick::Missing(m) => { println!("{m} Using the newest one."); java::detect(&l.paths).into_iter().max_by_key(|j| j.major).unwrap() } };
    options::seed(&l.paths, &mut p, install::jar_info(&inst.client_jar).map(|i| i.0))?;
    println!("java {}; game folder {}", j.version, g.display());
    let before = mods(&g);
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
