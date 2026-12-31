//! Providers, renderer changes, shaders, backups, cache and benchmark. Everything runs against a local mock
//! server and temporary folders.
#[allow(dead_code)]
mod common;
use common::*;
use northstar_core::content::{self, ContentKind, Fit, Provider, Source};
use northstar_core::gpu::Support;
use northstar_core::jobs::{Cancel, JobCtx, JobKind, JobStatus, Jobs, Part};
use northstar_core::loaders::{Loader, LoaderKind};
use northstar_core::modrinth::{self, Choice, Env, Modrinth, Query, Request, Sort, Target};
use northstar_core::net::{Http, Service};
use northstar_core::paths::Paths;
use northstar_core::profile::{self, NewProfile, Profile};
use northstar_core::renderer::{self, GraphicsApi};
use northstar_core::{Error, backup, bench, cache, curated, shaders};
use serde_json::{Value, json};
use std::fs;
use std::sync::{Arc, RwLock};

const GAME: &str = "26.1.2";

fn make(p: &Paths, name: &str, game: &str, kind: LoaderKind) -> Profile {
    profile::create(p, &profile::load_all(p).0, NewProfile { name: name.into(), game_version: game.into(), snapshot: false, loader: Loader { kind, version: if kind == LoaderKind::Vanilla { String::new() } else { "0.20.1".into() } }, custom_dir: None, memory_mb: 2048, jvm_args: String::new(), window: (1280, 720), fullscreen: false }).unwrap()
}
fn jar(meta: Value) -> Vec<u8> {
    let f = std::env::temp_dir().join(format!("northstar-{}.jar", uuid::Uuid::new_v4()));
    zip(&f, &[("fabric.mod.json", meta.to_string().as_bytes()), ("a/B.class", b"x")]);
    let b = fs::read(&f).unwrap();
    fs::remove_file(f).unwrap();
    b
}
fn simple(id: &str, name: &str) -> Vec<u8> { jar(json!({"schemaVersion": 1, "id": id, "version": "1.0.0", "name": name})) }
fn put(paths: &Paths, p: &Profile, file: &str, b: &[u8]) { fs::write(p.game_dir(paths).join("mods").join(file), b).unwrap(); }
fn mods(p: &Paths, x: &Profile) -> Vec<String> { let mut v: Vec<_> = fs::read_dir(x.game_dir(p).join("mods")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(); v.sort(); v }
fn target(kind: ContentKind) -> Target { Target { kind, game: GAME.into(), loader: LoaderKind::Fabric } }
fn query(from: Provider, kind: ContentKind) -> Query { Query { from, env: Env::Any, text: "light & map".into(), target: target(kind), category: None, sort: Sort::Downloads, only_compatible: true, offset: 20 } }

/// A mod on the mock Modrinth.
fn offer(m: &Mock, id: &str, name: &str, game: &str, deps: Value) -> Vec<u8> {
    let (slug, b) = (name.to_lowercase(), simple(&name.to_lowercase(), name));
    m.on(&format!("api.modrinth.com/v2/project/{id}"), Canned::ok(json!({"id": id, "slug": slug, "title": name, "description": "", "project_type": "mod", "game_versions": [game], "loaders": ["fabric"], "license": {"id": "MIT", "name": "MIT", "url": null}}).to_string()));
    m.on(&format!("api.modrinth.com/v2/project/{id}/version"), Canned::ok(json!([{"id": format!("V{id}"), "project_id": id, "name": name, "version_number": "1.0.0", "version_type": "release", "game_versions": [game], "loaders": ["fabric"], "date_published": "2026-12-01T00:00:00Z", "dependencies": deps, "files": [{"hashes": {"sha1": sha1(&b), "sha512": sha512(&b)}, "url": format!("https://cdn.modrinth.com/data/{id}/{slug}.jar"), "filename": format!("{slug}.jar"), "primary": true, "size": b.len()}]}]).to_string()));
    m.on(&format!("cdn.modrinth.com/data/{id}/{slug}.jar"), Canned::ok(b.clone()));
    b
}
fn dep(id: &str, kind: &str) -> Value { json!({"project_id": id, "version_id": null, "file_name": null, "dependency_type": kind}) }
fn shop() -> Mock {
    let m = Mock::start();
    offer(&m, "LANTERNN", "Lantern", GAME, json!([dep("GLOWLIBB", "required")]));
    offer(&m, "GLOWLIBB", "Glowlib", GAME, json!([]));
    offer(&m, "CALMCALM", "Calm", GAME, json!([]));
    offer(&m, "LOUDLOUD", "Loud", GAME, json!([dep("CALMCALM", "incompatible")]));
    offer(&m, "OLDOLDOL", "Old", "1.20.1", json!([]));
    m
}
fn choice(t: &str, id: &str) -> Choice { Choice { title: t.into(), project: (!id.is_empty()).then(|| id.into()) } }

// ---------- Batches ----------

#[test]
fn a_batch_installs_what_fits_and_explains_the_rest() {
    let (m, t) = (shop(), Temp::new());
    let (http, paths, c) = (m.http(), t.paths(), Cancel::default());
    let mut p = make(&paths, "Batch", GAME, LoaderKind::Fabric);
    let cat = Modrinth { http: &http, cancel: &c };
    let picks = [choice("Lantern", "LANTERNN"), choice("Old", "OLDOLDOL"), choice("Calm", "CALMCALM"), choice("Loud", "LOUDLOUD"), choice("Side Notes", "")];
    let plan = modrinth::resolve_many(&cat, &target(ContentKind::Mod), &[], &picks, &[], &c).unwrap();
    assert_eq!(plan.install.iter().map(|i| i.project.title.as_str()).collect::<Vec<_>>(), ["Lantern", "Calm", "Glowlib"]);
    assert!(plan.problems.is_empty());
    let why = |n: &str| plan.attention.iter().find(|a| a.0 == n).unwrap().1.clone();
    assert_eq!(plan.attention.len(), 3);
    assert!(why("Old").contains("no version for") && why("Loud").contains("does not work together with Calm") && why("Side Notes").contains("official source"));
    assert_eq!(m.hits("cdn.modrinth.com"), 0);

    // One damaged file: nothing at all is installed, and the item is named.
    m.on("cdn.modrinth.com/data/CALMCALM/calm.jar", Canned::ok("damaged"));
    let ctx = Arc::new(JobCtx::default());
    assert!(content::apply_plan(&http, &paths, &mut p, &plan, 2, &ctx).is_err());
    assert!(mods(&paths, &p).is_empty() && content::list(&paths, &p).unwrap().is_empty());
    offer(&m, "CALMCALM", "Calm", GAME, json!([]));
    let jobs = Jobs::default();
    let (h2, p2, pl2, q) = (http.clone(), t.paths(), plan.clone(), p.clone());
    jobs.spawn(JobKind::Content, None, "batch", false, move |ctx| content::apply_plan(&h2, &p2, &mut q.clone(), &pl2, 2, ctx));
    while jobs.snapshot()[0].running() { std::thread::sleep(std::time::Duration::from_millis(10)); }
    let v = jobs.snapshot().remove(0);
    assert_eq!(v.status, JobStatus::Done);
    assert!(v.parts.len() == 3 && v.parts.iter().all(|x| x.1 == Part::Installed));
    assert_eq!(mods(&paths, &p), ["calm.jar", "glowlib.jar", "lantern.jar"]);

    let have = content::list(&paths, &p).unwrap();
    let again = modrinth::resolve_many(&cat, &target(ContentKind::Mod), &have, &[choice("Calm", "CALMCALM")], &[], &c).unwrap();
    assert!(again.install.is_empty() && again.attention[0].1.contains("Already in this profile"));
}

#[test]
fn removing_several_leaves_everything_else() {
    let t = Temp::new();
    let paths = t.paths();
    let mut p = make(&paths, "Tidy", GAME, LoaderKind::Fabric);
    for n in ["one", "two", "three"] { put(&paths, &p, &format!("{n}.jar"), &simple(n, n)); }
    let cfg = p.game_dir(&paths).join("config");
    fs::create_dir_all(&cfg).unwrap();
    fs::write(cfg.join("one.toml"), "a = 1").unwrap();
    let ids: Vec<_> = content::list(&paths, &p).unwrap().iter().filter(|i| i.title != "two").map(|i| i.id).collect();
    assert!(content::remove_many(&paths, &mut p, &ids, &JobCtx::default()).unwrap().is_empty());
    assert_eq!(mods(&paths, &p), ["two.jar"]);
    assert!(cfg.join("one.toml").is_file());
}

#[test]
fn mods_once_installed_from_curseforge_are_local_files() {
    let (m, t) = (Mock::start(), Temp::new());
    let (http, paths) = (m.http(), t.paths());
    let p = make(&paths, "Earlier", GAME, LoaderKind::Fabric);
    let b = simple("lantern", "Lantern");
    put(&paths, &p, "lantern.jar", &b);
    let old = json!({"schema": 1, "items": [{"id": uuid::Uuid::new_v4(), "kind": "mod", "file_name": "lantern.jar", "title": "Lantern", "version": "1.0", "source": {"provider": "curseforge", "project_id": "100", "file_id": "1000", "file_url": "https://edge.forgecdn.net/files/1/0/lantern.jar", "page": "https://www.curseforge.com/minecraft/mc-mods/lantern", "sha1": sha1(&b)}, "sha512": sha512(&b), "size": b.len()}]});
    fs::write(p.dir(&paths).join("content.json"), old.to_string()).unwrap();
    let l = content::list(&paths, &p).unwrap();
    assert!(l.len() == 1 && l[0].enabled && l[0].title == "Lantern");
    assert!(matches!(l[0].source, Source::Local { .. }) && l[0].source.page().is_none() && l[0].project_id().is_none());
    assert!(http.get_bytes(Service::Modrinth, "https://api.curseforge.com/v1/mods/100", 100, &Cancel::default()).is_err());
    assert_eq!(m.hits(""), 0);
    let s: northstar_core::settings::Settings = serde_json::from_value(json!({"privacy": {"curseforge": true, "modrinth": false}})).unwrap();
    assert!(!s.privacy.modrinth, "settings of 0.2.0 still load");
}
// ---------- Modrinth ----------

#[test]
fn searches_filter_by_environment_and_kind() {
    let u = |env, kind| { let u = modrinth::search_url(&Query { env, ..query(Provider::Modrinth, kind) }); url::Url::parse(&u).unwrap().query_pairs().find(|q| q.0 == "facets").unwrap().1.into_owned() };
    assert!(u(Env::Client, ContentKind::Mod).contains(r#"["client_side:required","client_side:optional"],["server_side:optional","server_side:unsupported"]"#));
    assert!(u(Env::Both, ContentKind::Mod).contains(r#"["client_side:required"],["server_side:required"]"#));
    let s = u(Env::Any, ContentKind::Shader);
    assert!(s.contains("project_type:shader") && s.contains("categories:iris") && !s.contains("_side"));
    assert!(u(Env::Any, ContentKind::Modpack).contains("project_type:modpack"));
    assert_eq!((modrinth::side_label("required", "unsupported"), modrinth::side_label("optional", "required"), modrinth::side_label("", "unknown")), ("Client only", "Client and server", "Side not stated"));
}

#[test]
fn removed_files_are_reported_and_twins_are_refused() {
    let m = Mock::start();
    m.on("api.modrinth.com/v2/version_files", Canned::ok("{}"));
    m.on("api.modrinth.com/v2/version_files/update", Canned::ok("{}"));
    let (http, c) = (m.http(), Cancel::default());
    let u = Modrinth { http: &http, cancel: &c }.updates(&["a".repeat(128)], &target(ContentKind::Mod)).unwrap();
    assert_eq!((u.new.len(), u.gone.len()), (0, 1));

    // The same mod from a second source would stop the game from starting.
    let cm = shop();
    let http = cm.http();
    let t = Temp::new();
    let paths = t.paths();
    let mut p = make(&paths, "Twins", GAME, LoaderKind::Fabric);
    put(&paths, &p, "mine.jar", &simple("lantern", "Lantern"));
    put(&paths, &p, "lib.jar", &simple("glowlib", "Glowlib"));
    let cat = Modrinth { http: &http, cancel: &c };
    let have = content::list(&paths, &p).unwrap();
    let plan = modrinth::resolve(&cat, &target(ContentKind::Mod), &have, &[Request { project: "LANTERNN".into(), version: None }], &c).unwrap();
    assert_eq!(plan.install.len(), 1, "the library that is already there is kept");
    let e = content::apply_plan(&http, &paths, &mut p, &plan, 2, &JobCtx::default()).unwrap_err();
    assert!(e.to_string().contains("already in this profile"), "{e}");
    assert_eq!(mods(&paths, &p), ["lib.jar", "mine.jar"], "nothing changed");
}

#[test]
fn compatibility_and_declared_conflicts() {
    let t = Temp::new();
    let paths = t.paths();
    let p = make(&paths, "Judge", "1.21.1", LoaderKind::Fabric);
    put(&paths, &p, "old.jar", &jar(json!({"schemaVersion": 1, "id": "old", "version": "1.0", "name": "Old", "depends": {"minecraft": "1.20.x"}})));
    put(&paths, &p, "loud.jar", &jar(json!({"schemaVersion": 1, "id": "loud", "version": "1.0", "name": "Loud", "breaks": {"calm": "<2.0"}})));
    put(&paths, &p, "calm.jar", &jar(json!({"schemaVersion": 1, "id": "calm", "version": "1.5.0+mc1.21.1", "name": "Calm"})));
    put(&paths, &p, "bad.jar", b"not a zip");
    let l = content::list(&paths, &p).unwrap();
    let get = |n: &str| l.iter().find(|i| i.file_name == n).unwrap();
    assert!(matches!(&get("old.jar").fit, Fit::No(w) if w.contains("1.20.x")));
    assert_eq!(get("calm.jar").fit, Fit::Unverified, "an unknown mod is never called compatible");
    assert!(get("calm.jar").conflicts[0].contains("Loud does not run with Calm 1.5.0"));
    assert_eq!(get("loud.jar").conflicts.len(), 1);
    assert!(get("bad.jar").conflicts.is_empty() && get("bad.jar").present);
}

// ---------- OneClient curated list ----------

fn git_sha(b: &[u8]) -> String { let mut v = format!("blob {}\0", b.len()).into_bytes(); v.extend(b); sha1(&v) }
const BASE: &str = "data/oneclient/bundles/.mrpacks";
fn curated_mock(files: &[(&str, &str)], commit: &str) -> Mock {
    let m = Mock::start();
    publish(&m, files, commit);
    m
}
fn publish(m: &Mock, files: &[(&str, &str)], commit: &str) {
    m.on("api.github.com/repos/Polyfrost/DataStorageV2/commits", Canned::ok(json!([{"sha": commit, "commit": {"committer": {"date": "2026-12-15T16:32:05Z"}}}]).to_string()));
    let mut tree: Vec<_> = files.iter().map(|(p, t)| json!({"path": format!("{BASE}/{p}"), "type": "blob", "sha": git_sha(t.as_bytes())})).collect();
    tree.push(json!({"path": "src/private.kt", "type": "blob", "sha": "a".repeat(40)}));
    m.on(&format!("api.github.com/repos/Polyfrost/DataStorageV2/git/trees/{commit}"), Canned::ok(json!({"tree": tree, "truncated": false}).to_string()));
    for (p, t) in files { m.on(&format!("raw.githubusercontent.com/Polyfrost/DataStorageV2/{commit}/{BASE}/{p}"), Canned::ok(*t)); }
}

#[test]
fn curated_list_is_read_cached_and_optional() {
    let zoom = "name=\"Zoomer\"\nside=\"client\"\nhidden=false\n[update.modrinth]\nmod-id=\"ZZZZZZZZ\"";
    let files = [("26.1.2-fabric/Utility/mods/zoom.pw.toml", zoom), ("26.1.2-fabric/QoL/mods/zoom.pw.toml", zoom), ("26.1.2-fabric/HUD/mods/hud.pw.toml", "name=\"Hud only on GitHub\"\n[update.github]\nslug=\"a/b\"\ntag=\"1\""), ("26.1.2-fabric/HUD/mods/lib.pw.toml", "name=\"Lib\"\nhidden=true"), ("1.21.1-fabric/HUD/mods/hud.pw.toml", "name=\"Older\""), ("1.8.9-ornithe/HUD/mods/hud.pw.toml", "name=\"Other loader\"")];
    let c1 = "1".repeat(40);
    let m = curated_mock(&files, &c1);
    let t = Temp::new();
    let (paths, ctx, http) = (t.paths(), JobCtx::default(), m.http());
    let l = curated::load(&http, &paths, GAME, false, &ctx).unwrap();
    assert_eq!(l.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Hud only on GitHub", "Lib", "Zoomer"]);
    assert_eq!(l.entries[2].categories, ["QoL", "Utility"], "one project in two categories is one entry");
    assert!(l.entries[1].hidden && l.entries[0].modrinth.is_none() && l.entries[0].page().unwrap().starts_with("https://github.com/a/b/"));
    assert_eq!((l.games.clone(), l.changed.as_str(), l.stale.is_none()), (vec!["26.1.2".to_owned(), "1.21.1".into()], "2026-12-15", true));
    let n = m.hits("");
    curated::load(&http, &paths, GAME, false, &ctx).unwrap();
    assert_eq!(m.hits(""), n, "a fresh copy on disk needs no request");
    curated::load(&http, &paths, GAME, true, &ctx).unwrap();
    assert_eq!(m.hits(""), n + 1, "an unchanged list needs one request");

    // A changed file is fetched again; one that does not match its checksum is not used.
    let c2 = "2".repeat(40);
    let mut f2 = files;
    f2[2].1 = "name=\"New name\"\n[update.github]\nslug=\"a/b\"\ntag=\"2\"";
    publish(&m, &f2, &c2);
    let l = curated::load(&http, &paths, GAME, true, &ctx).unwrap();
    assert!(l.entries.iter().any(|e| e.name == "New name") && m.hits("zoom.pw.toml") == 1);
    publish(&m, &[("26.1.2-fabric/HUD/mods/x.pw.toml", "name=\"Real\""), files[0]], &"3".repeat(40));
    m.on(&format!("raw.githubusercontent.com/Polyfrost/DataStorageV2/{}/{BASE}/26.1.2-fabric/HUD/mods/x.pw.toml", "3".repeat(40)), Canned::ok("name=\"Forged\""));
    let l = curated::load(&http, &paths, GAME, true, &ctx).unwrap();
    assert!(l.stale.is_some() && l.entries.iter().all(|e| e.name != "Forged"));

    // No network: the old copy with its date. Switched off: no contact at all.
    m.on("api.github.com/repos/Polyfrost/DataStorageV2/commits", Canned::status(404, ""));
    assert!(curated::load(&http, &paths, GAME, true, &ctx).unwrap().stale.unwrap().contains("404"));
    let off = Http::with_mock(Arc::new(RwLock::new(northstar_core::settings::Privacy::all_off())), m.base.clone());
    let n = m.hits("");
    assert!(matches!(curated::load(&off, &paths, GAME, false, &ctx), Err(Error::Setup(_))));
    assert_eq!(m.hits(""), n);
}

#[test]
fn curated_list_leaves_out_oneclient_itself_and_marks_its_menu() {
    let files = [
        ("26.1.2-fabric/HUD/mods/plus.pw.toml", "name=\"PolyPlus\"\n[update.modrinth]\nmod-id=\"Iw9mZi4a\"\nversion=\"PPPPPPPP\""),
        ("26.1.2-fabric/HUD/mods/client.pw.toml", "name=\"OneClient\"\n[update.modrinth]\nmod-id=\"tk06RdIN\"\nversion=\"CCCCCCCC\""),
        ("26.1.2-fabric/HUD/mods/config.pw.toml", "name=\"OneConfig\"\nhidden=true\n[update.modrinth]\nmod-id=\"AibBIVmj\"\nversion=\"OOOOOOOO\""),
        ("26.1.2-fabric/QoL/mods/blur.pw.toml", "name=\"Blur\"\n[update.modrinth]\nmod-id=\"BBBBBBBB\"\nversion=\"VVVVVVVB\""),
        ("26.1.2-fabric/QoL/mods/zoom.pw.toml", "name=\"Zoomer\"\n[update.modrinth]\nmod-id=\"ZZZZZZZZ\"\nversion=\"VVVVVVVZ\""),
    ];
    let m = curated_mock(&files, &"1".repeat(40));
    let v = |id: &str, p: &str, deps: serde_json::Value| json!({"id": id, "project_id": p, "name": "", "version_number": "1", "date_published": "2026-12-01T00:00:00Z", "files": [], "dependencies": deps});
    let dep = |kind: &str| json!([{"project_id": "AibBIVmj", "version_id": null, "file_name": null, "dependency_type": kind}]);
    m.on("api.modrinth.com/v2/projects", Canned::ok("[]"));
    m.on("api.modrinth.com/v2/versions", Canned::ok(json!([v("VVVVVVVB", "BBBBBBBB", dep("required")), v("VVVVVVVZ", "ZZZZZZZZ", dep("optional"))]).to_string()));
    let t = Temp::new();
    let (paths, ctx, http) = (t.paths(), JobCtx::default(), m.http());
    // A copy from an older NorthstarClient lacks the versions, so its entries are read again.
    curated::load(&http, &paths, GAME, false, &ctx).unwrap();
    let file = curated::cache_file(&paths);
    let mut old: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("format");
    for e in old["entries"].as_object_mut().unwrap().values_mut() { e.as_object_mut().unwrap().remove("version"); }
    std::fs::write(&file, old.to_string()).unwrap();
    let (l, _, note) = curated::load_with_projects(&http, &paths, GAME, false, &ctx).unwrap();
    assert_eq!(l.entries.iter().map(|e| (e.name.as_str(), e.hidden, e.menu)).collect::<Vec<_>>(), [("Blur", false, true), ("OneConfig", true, false), ("Zoomer", false, false)]);
    assert!(note.is_none());
    // Without an answer nothing is marked, and the player is told.
    m.on("api.modrinth.com/v2/versions", Canned::status(500, ""));
    let (l, _, note) = curated::load_with_projects(&http, &paths, GAME, false, &ctx).unwrap();
    assert!(l.entries.iter().all(|e| !e.menu) && note.is_some());
}

// ---------- VulkanMod ----------

fn vulkan_mock(broken: bool) -> (Mock, Vec<u8>) {
    let m = Mock::start();
    let b = jar(json!({"schemaVersion": 1, "id": "vulkanmod", "version": "0.6.8+26.1.2", "name": "VulkanMod", "custom": {"fabric-renderer-api-v1:contains_renderer": true}}));
    let id = renderer::VULKANMOD;
    m.on(&format!("api.modrinth.com/v2/project/{id}"), Canned::ok(json!({"id": id, "slug": "vulkanmod", "title": "VulkanMod", "description": "", "project_type": "mod", "game_versions": [GAME], "loaders": ["fabric"], "license": {"id": "LGPL-3.0-only", "name": "", "url": null}}).to_string()));
    let v = json!({"id": "VKVKVKVK", "project_id": id, "name": "0.6.8", "version_number": "0.6.8+26.1.2", "version_type": "release", "game_versions": ["26.1", GAME], "loaders": ["fabric"], "date_published": "2026-06-14T00:00:00Z", "dependencies": [], "files": [{"hashes": {"sha1": sha1(&b), "sha512": sha512(&b)}, "url": "https://cdn.modrinth.com/data/vk/v.jar", "filename": "vulkanmod.jar", "primary": true, "size": b.len()}]});
    m.on(&format!("api.modrinth.com/v2/project/{id}/version"), Canned::ok(json!([v]).to_string()));
    m.on("api.modrinth.com/v2/version/VKVKVKVK", Canned::ok(v.to_string()));
    m.on("cdn.modrinth.com/data/vk/v.jar", if broken { Canned::ok(vec![0; b.len()]) } else { Canned::ok(b.clone()) });
    (m, b)
}
fn crowd(paths: &Paths, p: &Profile) {
    put(paths, p, "sodium.jar", &jar(json!({"schemaVersion": 1, "id": "sodium", "version": "0.9.0", "name": "Sodium", "custom": {"fabric-renderer-api-v1:contains_renderer": true}})));
    put(paths, p, "extra.jar", &jar(json!({"schemaVersion": 1, "id": "sodium-extra", "version": "1.0", "name": "Sodium Extra", "depends": {"sodium": "*"}})));
    put(paths, p, "against.jar", &jar(json!({"schemaVersion": 1, "id": "against", "version": "1.0", "name": "Against", "breaks": {"vulkanmod": "*"}})));
    put(paths, p, "map.jar", &simple("map", "Map"));
}

#[test]
fn vulkan_checks_are_strict() {
    let (m, _) = vulkan_mock(false);
    let (http, c, t) = (m.http(), Cancel::default(), Temp::new());
    let (paths, cat) = (t.paths(), Modrinth { http: &http, cancel: &c });
    let ready = || Support::Ready("Test card".into());
    let p = make(&paths, "Fits", GAME, LoaderKind::Fabric);
    crowd(&paths, &p);
    let k = renderer::check(&cat, &paths, &p, ready()).unwrap();
    assert!(k.possible());
    let mut off: Vec<_> = k.conflicts.iter().map(|x| x.1.as_str()).collect();
    off.sort();
    assert_eq!(off, ["Against", "Sodium", "Sodium Extra"]);
    assert_eq!(k.unverified, ["Map"], "nothing is called compatible without evidence");
    // A different Minecraft version, no loader, or no Vulkan: never offered.
    let newer = make(&paths, "Newer", "26.4", LoaderKind::Fabric);
    let k = renderer::check(&cat, &paths, &newer, ready()).unwrap();
    assert!(!k.possible() && k.version.is_none() && k.blockers[0].contains("no release for Fabric on Minecraft 26.4"));
    assert!(!renderer::check(&cat, &paths, &make(&paths, "Plain", GAME, LoaderKind::Vanilla), ready()).unwrap().possible());
    assert!(!renderer::check(&cat, &paths, &p, Support::Missing("No Vulkan".into())).unwrap().possible());
    assert!(renderer::check(&cat, &paths, &p, Support::Unknown("No answer".into())).unwrap().possible(), "the player may still decide when detection fails");
    assert!(renderer::has_graphics_api("26.2") && renderer::has_graphics_api("26.4") && !renderer::has_graphics_api("26.1.2") && !renderer::has_graphics_api("1.21.11"));
}

#[test]
fn vulkan_is_installed_undone_and_kept_to_one_profile() {
    let (m, _) = vulkan_mock(false);
    let (http, c, t) = (m.http(), Cancel::default(), Temp::new());
    let (paths, cat, ctx) = (t.paths(), Modrinth { http: &http, cancel: &c }, JobCtx::default());
    let (mut p, other) = (make(&paths, "Vulkan", GAME, LoaderKind::Fabric), make(&paths, "Untouched", GAME, LoaderKind::Fabric));
    for x in [&p, &other] { crowd(&paths, x); }
    let (before, beside) = (mods(&paths, &p), mods(&paths, &other));
    let k = renderer::check(&cat, &paths, &p, Support::Ready("Test card".into())).unwrap();
    renderer::enable(&http, &cat, &paths, &mut p, &k, 2, &ctx).unwrap();
    assert_eq!(mods(&paths, &p), ["against.jar.disabled", "extra.jar.disabled", "map.jar", "sodium.jar.disabled", "vulkanmod.jar"]);
    assert_eq!(renderer::describe(&paths, &p, &content::list(&paths, &p).unwrap()), "VulkanMod 0.6.8+26.1.2");
    assert_eq!(mods(&paths, &other), beside);

    // The first start crashes: the summary names the renderer and offers the way back.
    let saved = profile::load_all(&paths).0.into_iter().find(|x| x.id == p.id).unwrap();
    fs::write(p.game_dir(&paths).join("logs/latest.log"), "[12:00:00] Error\njava.lang.RuntimeException: Failed to create instance: VK_ERROR_INCOMPATIBLE_DRIVER\n\tat net.vulkanmod.vulkan.Vulkan.createInstance(Vulkan.java:1) user a.b@example.com\n").unwrap();
    let d = northstar_core::crash::diagnose(&paths, &saved, 1, None);
    assert!(d.can_undo && d.title.contains("Vulkan") && d.renderer.as_deref() == Some("VulkanMod 0.6.8+26.1.2") && d.summary.contains("VulkanMod 0.6.8"));
    let r = d.report(Some(&saved));
    assert!(r.contains("Renderer: VulkanMod") && r.contains("VK_ERROR") && !r.contains("example.com"));

    let trial = saved.renderer_trial.clone().unwrap();
    renderer::restore(&paths, &mut p, &trial.snapshot).unwrap();
    assert_eq!(mods(&paths, &p), before);
    assert!(p.renderer_trial.is_none() && renderer::vulkanmod(&content::list(&paths, &p).unwrap()).is_none());
    assert!(p.backups(&paths).read_dir().unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("before-undo")));

    let mut q = saved;
    let exit = |code, seconds| northstar_core::launch::Exit { code, seconds, crash_report: None };
    renderer::after_exit(&mut q, &exit(1, 20));
    assert!(!q.renderer_trial.as_ref().unwrap().proven);
    renderer::after_exit(&mut q, &exit(0, 20));
    assert!(q.renderer_trial.unwrap().proven);
}

#[test]
fn a_failed_vulkan_install_puts_everything_back() {
    let (m, _) = vulkan_mock(true);
    let (http, c, t) = (m.http(), Cancel::default(), Temp::new());
    let (paths, cat) = (t.paths(), Modrinth { http: &http, cancel: &c });
    let mut p = make(&paths, "Broken", GAME, LoaderKind::Fabric);
    crowd(&paths, &p);
    let before = mods(&paths, &p);
    let k = renderer::check(&cat, &paths, &p, Support::Ready("Test card".into())).unwrap();
    assert!(matches!(renderer::enable(&http, &cat, &paths, &mut p, &k, 2, &JobCtx::default()), Err(Error::Integrity(_))));
    assert_eq!(mods(&paths, &p), before);
    assert!(p.renderer_trial.is_none());
}

#[test]
fn the_games_own_graphics_api_can_be_undone() {
    let t = Temp::new();
    let paths = t.paths();
    let mut p = make(&paths, "Own", "26.4", LoaderKind::Vanilla);
    assert_eq!(renderer::graphics_api(&paths, &p), GraphicsApi::Default);
    renderer::set_graphics_api(&paths, &mut p, GraphicsApi::Vulkan).unwrap();
    assert_eq!(renderer::graphics_api(&paths, &p), GraphicsApi::Vulkan);
    assert!(renderer::describe(&paths, &p, &[]).contains("Vulkan"));
    let s = p.renderer_trial.clone().unwrap().snapshot;
    renderer::restore(&paths, &mut p, &s).unwrap();
    assert_eq!(renderer::graphics_api(&paths, &p), GraphicsApi::Default);
    let mut old = make(&paths, "Old", "1.21.1", LoaderKind::Vanilla);
    assert!(renderer::set_graphics_api(&paths, &mut old, GraphicsApi::Vulkan).is_err());
}

// ---------- shaders, backups, cache, benchmark ----------

#[test]
fn one_shader_pack_at_a_time() {
    let t = Temp::new();
    let paths = t.paths();
    let mut p = make(&paths, "Shiny", GAME, LoaderKind::Fabric);
    let d = p.game_dir(&paths).join("shaderpacks");
    fs::create_dir_all(&d).unwrap();
    for n in ["Dusk.zip", "Dawn.zip"] { zip(&d.join(n), &[("shaders/final.fsh", b"void main(){}")]); }
    let f = t.0.join("code.zip");
    zip(&f, &[("shaders/a.fsh", b"x"), ("run.bat", b"x")]);
    assert!(matches!(content::inspect_local(&paths, &p, &f, ContentKind::Shader), Err(Error::Blocked(_))));
    let id = |n: &str| content::list(&paths, &p).unwrap().iter().find(|i| i.file_name == n).unwrap().id;
    let (dusk, dawn) = (id("Dusk.zip"), id("Dawn.zip"));
    let on = |p: &Profile| content::list(&paths, p).unwrap().into_iter().filter(|i| i.enabled).map(|i| i.file_name).collect::<Vec<_>>();
    content::set_enabled(&paths, &mut p, dusk, true).unwrap();
    content::set_enabled(&paths, &mut p, dawn, true).unwrap();
    assert_eq!((on(&p), shaders::active(&paths, &p).as_deref()), (vec!["Dawn.zip".to_owned()], Some("Dawn.zip")));
    content::remove(&paths, &mut p, dawn).unwrap();
    assert!(on(&p).is_empty());
}

#[test]
fn backups_restore_into_a_new_profile() {
    let t = Temp::new();
    let paths = t.paths();
    let mut p = make(&paths, "Precious: one", GAME, LoaderKind::Fabric);
    put(&paths, &p, "map.jar", &simple("map", "Map"));
    let g = p.game_dir(&paths);
    fs::create_dir_all(g.join("saves/World/region")).unwrap();
    fs::write(g.join("saves/World/level.dat"), b"level").unwrap();
    fs::write(g.join("options.txt"), b"renderDistance:9\n").unwrap();
    fs::write(g.join("config/evil.bat"), b"echo").unwrap();
    p.memory_mb = 3072;
    profile::save(&paths, &p).unwrap();
    let ctx = JobCtx::default();
    let f = backup::create(&paths, &p, true, &ctx).unwrap();
    let small = backup::create(&paths, &p, false, &ctx).unwrap();
    assert_eq!(backup::list(&paths).len(), 2);
    let all = profile::load_all(&paths).0;
    let r = backup::restore(&paths, &all, &f, &ctx).unwrap();
    assert!(r.id != p.id && r.name == "Precious: one (2)" && r.memory_mb == 3072);
    let ng = r.game_dir(&paths);
    assert_eq!((fs::read(ng.join("saves/World/level.dat")).unwrap(), mods(&paths, &r)), (b"level".to_vec(), vec!["map.jar".to_owned()]));
    assert!(!ng.join("config/evil.bat").exists(), "programs are not unpacked");
    let r2 = backup::restore(&paths, &all, &small, &ctx).unwrap();
    assert!(!r2.game_dir(&paths).join("saves/World").exists());
    // Broken or hostile files create nothing.
    let n = profile::load_all(&paths).0.len();
    let bad = t.0.join("bad.zip");
    let info = br#"{"format":1,"profile":"00000000-0000-0000-0000-000000000000","name":"x","game_version":"1","loader":"","created":0,"worlds":false}"#;
    zip(&bad, &[("northstar-backup.json", info), ("profile.json", b"{}"), ("game/mods/../../../../x.jar", b"x")]);
    assert!(backup::restore(&paths, &all, &bad, &ctx).is_err());
    let c = JobCtx::default();
    c.cancel.cancel();
    assert!(backup::create(&paths, &p, false, &c).is_err() && backup::restore(&paths, &all, &f, &c).is_err());
    assert_eq!((profile::load_all(&paths).0.len(), backup::list(&paths).len()), (n, 2));
}

#[test]
fn clearing_the_cache_leaves_everything_else() {
    let t = Temp::new();
    let (paths, m) = (t.paths(), Mock::start());
    let http = m.http();
    let p = make(&paths, "Stays", GAME, LoaderKind::Fabric);
    put(&paths, &p, "map.jar", &simple("map", "Map"));
    fs::write(paths.versions().join("v.jar"), b"1234").unwrap();
    cache::keep_image(&paths, "https://cdn.modrinth.com/a.png", &[7; 5000]);
    assert_eq!(cache::image(&paths, "https://cdn.modrinth.com/a.png").unwrap().len(), 5000);
    let u = cache::usage(&paths, &http);
    assert!(u.cache >= 5000 && u.game_files == 4 && u.profiles > 0);
    cache::clear(&paths, &http).unwrap();
    let v = cache::usage(&paths, &http);
    assert_eq!((v.cache, v.profiles, v.game_files), (0, u.profiles, 4));
    assert_eq!(mods(&paths, &p), ["map.jar"]);
}

#[test]
fn benchmark_setup_is_temporary() {
    let t = Temp::new();
    let paths = t.paths();
    let p = make(&paths, "Bench", "26.4", LoaderKind::Vanilla);
    let g = p.game_dir(&paths);
    fs::create_dir_all(g.join("saves/World")).unwrap();
    fs::write(g.join("saves/World/level.dat"), b"level").unwrap();
    fs::write(g.join("options.txt"), b"renderDistance:9\nmaxFps:60\nfov:0.5\n").unwrap();
    assert_eq!(bench::worlds(&paths, &p), ["World"]);
    let s = bench::Setup { world: "World".into(), render_distance: 12, window: (1280, 720), seconds: 60 };
    let (prep, extra) = bench::prepare(&paths, &p, &s, None).unwrap();
    let o = fs::read_to_string(g.join("options.txt")).unwrap();
    assert!(o.contains("renderDistance:12") && o.contains("maxFps:260") && o.contains("fov:0.5"));
    assert!(extra.jvm[0].starts_with("-XX:StartFlightRecording=") && matches!(extra.enter, Some(northstar_core::launch::Place::World(_))));
    assert_eq!(bench::worlds(&paths, &p), ["World"], "the copy is not offered as a world");
    drop(prep);
    assert_eq!(fs::read_to_string(g.join("options.txt")).unwrap(), "renderDistance:9\nmaxFps:60\nfov:0.5\n");
    assert_eq!(g.join("saves").read_dir().unwrap().count(), 1);
    assert!(bench::prepare(&paths, &p, &bench::Setup { world: "..".into(), ..s }, None).is_err());
}

#[test]
fn the_access_service_is_one_fixed_address() {
    let m = Mock::start();
    let secrets = northstar_core::sys::MemorySecrets::default();
    let none = northstar_core::access::request(&m.http(), "a@example.org", None).map(drop).unwrap_err();
    assert!(none.to_string().contains("no access service"), "{none}");
    let http = m.http().with_access("https://access.example.org");
    for other in ["https://access.example.org.evil.example/api/request", "http://access.example.org/api/request", "https://access.example.org:444/api/request"] { assert!(http.post(Service::Access, other, "application/json", b"{}").is_err(), "{other}"); }
    assert_eq!(m.hits(""), 0);
    // Text from the service is shown as short, plain text.
    m.on("access.example.org/api/request", Canned::status(400, json!({"error": format!("No\u{1b}[31m\n{}", "x".repeat(5000))}).to_string()));
    let e = northstar_core::access::request(&http, "a@example.org", None).map(drop).unwrap_err().to_string();
    assert!(e.len() < 400 && !e.contains('\u{1b}'));
    m.on("access.example.org/api/request", Canned::ok(json!({"ticket": "t1", "delivery": "preview"}).to_string()));
    m.on("access.example.org/api/verify", Canned::ok(json!({"session": "s1", "status": "owner", "email": "a@example.org"}).to_string()));
    let t = northstar_core::access::request(&http, " a@example.org ", None).unwrap();
    assert!(t.preview && t.email == "a@example.org");
    assert!(northstar_core::access::verify(&http, &secrets, &t, "123456").is_err(), "an unknown status is no approval");
    assert!(northstar_core::access::load(&secrets).is_none());
}

// ---------- Other launchers ----------

/// The Modrinth App's folder with one instance, as the app of December 2026 writes it.
fn modrinth_app(home: &std::path::Path) -> std::path::PathBuf {
    let app = home.join("ModrinthApp");
    let dir = app.join("profiles").join("Valley");
    for d in ["mods", "config/lantern", "saves/Home", "screenshots", ".voxy/a", "logs", "resourcepacks", "essential"] { fs::create_dir_all(dir.join(d)).unwrap(); }
    for (f, b) in [("mods/lantern.jar", simple("lantern", "Lantern")), ("mods/own.jar.disabled", simple("own", "Own mod")), ("mods/broken.jar", b"no zip".to_vec())] { fs::write(dir.join(f), b).unwrap(); }
    zip(&dir.join("mods/helper.jar"), &[("fabric.mod.json", br#"{"schemaVersion":1,"id":"helper","version":"1","name":"Helper"}"#), ("dev/zprestige/prestige/Main.class", b"x")]);
    zip(&dir.join("mods/tricks.jar"), &[("fabric.mod.json", br#"{"schemaVersion":1,"id":"tricks","version":"1","name":"Tricks"}"#), ("a/KillAura.class", b"x"), ("a/AimAssist.class", b"x"), ("a/AutoTotem.class", b"x"), ("a/TriggerBot.class", b"x")]);
    for f in ["config/lantern/a.toml", "saves/Home/level.dat", "saves/Home/session.lock", "screenshots/1.png", ".voxy/a/b", "logs/latest.log", "options.txt", "servers.dat", "essential/microsoft_accounts.json"] { fs::write(dir.join(f), f).unwrap(); }
    northstar_core::sqlite::write_for_tests(&app.join("app.db"), &[
        "create table settings (mc_memory_max integer, custom_dir text)", "insert into settings values (3072, null)",
        "create table instances (id text, path text, name text, applied_content_set_id text, last_played integer)", "insert into instances values ('i', 'Valley', 'My valley', 's', 2), ('j', '..\\..\\elsewhere', 'Bad', 's', 1), ('k', 'Forged', 'Forged', 't', 0)",
        "create table instance_content_sets (id text, game_version text, loader text, loader_version text)", "insert into instance_content_sets values ('s', '26.1.2', 'fabric', '0.20.1'), ('t', '1.20.1', 'neoforge', '47.1.106')",
        "create table instance_launch_overrides (instance_id text, overrides text)", "insert into instance_launch_overrides values ('i', '{\"memory\":{\"maximum\":2560},\"game_resolution\":[1600,900],\"extra_launch_args\":[\"-XX:+UseZGC\"]}')",
    ]);
    fs::create_dir_all(app.join("profiles/Forged/mods")).unwrap();
    fs::write(app.join("profiles/Forged/options.txt"), "a").unwrap();
    dir
}

#[test]
fn an_instance_of_the_modrinth_app_comes_over_with_everything() {
    use northstar_core::migrate::{self, Bring};
    let (m, t) = (shop(), Temp::new());
    let (paths, lantern) = (t.paths(), simple("lantern", "Lantern"));
    let dir = modrinth_app(&t.0);
    let on_disk = fs::read(dir.join("mods/lantern.jar")).unwrap();
    let _ = lantern;
    m.on("api.modrinth.com/v2/version_files", Canned::ok(json!({sha512(&on_disk): {"id": "V1", "project_id": "LANTERNN", "name": "Lantern", "version_number": "1.0.0", "version_type": "release", "game_versions": [GAME], "loaders": ["fabric"], "date_published": "2026-12-01T00:00:00Z", "dependencies": [], "files": [{"hashes": {"sha1": sha1(&on_disk), "sha512": sha512(&on_disk)}, "url": "https://cdn.modrinth.com/data/LANTERNN/lantern.jar", "filename": "lantern.jar", "primary": true, "size": on_disk.len()}]}}).to_string()));
    let v = migrate::find(&t.0);
    assert_eq!(v.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["My valley", "Forged"], "an instance outside the app's folder is not taken");
    assert!(v[1].problem.as_ref().unwrap().contains("NeoForge"));
    assert_eq!((v[0].mods, v[0].memory_mb, v[0].window, v[0].jvm_args.as_str(), v[0].from.as_str()), (4, Some(2560), Some((1600, 900)), "-XX:+UseZGC", "Modrinth App"));
    assert!(migrate::bring(&m.http(), &paths, &[], &v[1], Bring::default(), 2048, &JobCtx::default()).is_err());

    let (p, notes) = migrate::bring(&m.http(), &paths, &[], &v[0], Bring { land: false, ..Default::default() }, 2048, &JobCtx::default()).unwrap();
    assert_eq!((p.name.as_str(), p.game_version.as_str(), p.loader.version.as_str(), p.memory_mb, p.window, p.jvm_args.as_str()), ("My valley", GAME, "0.20.1", 2560, (1600, 900), "-XX:+UseZGC"));
    assert_eq!(mods(&paths, &p), ["broken.jar", "lantern.jar", "own.jar.disabled", "tricks.jar.disabled"]);
    let g = p.game_dir(&paths);
    for f in ["config/lantern/a.toml", "saves/Home/level.dat", "screenshots/1.png", "options.txt", "servers.dat"] { assert_eq!(fs::read_to_string(g.join(f)).unwrap(), f); }
    for f in ["saves/Home/session.lock", ".voxy", "logs/latest.log", "essential/microsoft_accounts.json"] { assert!(!g.join(f).exists(), "{f}"); }
    assert_eq!(notes.len(), 3, "{notes:?}");
    assert!(notes.iter().any(|n| n.contains("helper.jar") && n.contains("Prestige Client")) && notes.iter().any(|n| n.contains("tricks.jar")) && notes.iter().any(|n| n.contains("broken.jar")));
    let l = content::list(&paths, &p).unwrap();
    let of = |n: &str| l.iter().find(|i| i.file_name == n).unwrap();
    assert_eq!((of("lantern.jar").project_id(), of("lantern.jar").enabled, of("own.jar").enabled), (Some("LANTERNN"), true, false));
    assert!(matches!(of("own.jar").source, Source::Local { .. }) && matches!(of("broken.jar").source, Source::Untracked));
    // The other launcher keeps everything, and a second import gets its own name.
    assert!(dir.join("mods/helper.jar").is_file() && dir.join("saves/Home/session.lock").is_file());
    let all = profile::load_all(&paths).0;
    assert_eq!(migrate::bring(&m.http(), &paths, &all, &v[0], Bring::default(), 2048, &JobCtx::default()).unwrap().0.name, "My valley (2)");
}

#[test]
fn nothing_is_left_of_a_cancelled_import_or_of_one_from_a_running_game() {
    use northstar_core::migrate::{self, Bring};
    use std::os::windows::fs::OpenOptionsExt;
    let (m, t) = (shop(), Temp::new());
    let paths = t.paths();
    let dir = modrinth_app(&t.0);
    let f = migrate::find(&t.0).remove(0);
    let c = Cancel::default();
    c.cancel();
    assert_eq!(migrate::bring(&m.http(), &paths, &[], &f, Bring::default(), 2048, &JobCtx::with_cancel(&c)).unwrap_err(), Error::Cancelled);
    let open = fs::OpenOptions::new().read(true).share_mode(0).open(dir.join("saves/Home/session.lock")).unwrap();
    assert!(migrate::bring(&m.http(), &paths, &[], &f, Bring::default(), 2048, &JobCtx::default()).unwrap_err().to_string().contains("Close Minecraft"));
    drop(open);
    assert!(profile::load_all(&paths).0.is_empty() && fs::read_dir(paths.staging()).unwrap().next().is_none());
    // Without an answer from Modrinth, the files still come over.
    m.on("api.modrinth.com/v2/version_files", Canned::status(500, "{}"));
    let (p, notes) = migrate::bring(&m.http(), &paths, &[], &f, Bring::default(), 2048, &JobCtx::default()).unwrap();
    assert!(notes.iter().any(|n| n.contains("can't update")) && p.game_dir(&paths).join("mods/lantern.jar").is_file());
}

#[test]
fn lunar_profiles_come_over_with_the_mods_of_their_version() {
    use northstar_core::migrate::{self, Bring};
    let (m, t) = (shop(), Temp::new());
    let (paths, home) = (t.paths(), t.0.join("AppData/Roaming"));
    let w = |f: &str| { let f = t.0.join(f); fs::create_dir_all(f.parent().unwrap()).unwrap(); fs::write(&f, f.file_name().unwrap().to_str().unwrap()).unwrap(); };
    for f in ["1.21/mods/fabric-1.21.11/a.jar", "1.21/mods/fabric-1.21.4/old.jar", "pack/mods/b.jar", "pack/mods/c.jar.disabled", "pack/mods/dependencies/lib.jar", "pack/options.txt", "pack/optionsLC.txt", "pack/.ichor/genesis.log", "pack/default/cookie.jar.db", "pack/saves/Home/level.dat", "forged/mods/d.jar", "plain/options.txt", "elsewhere/options.txt", "temp/options.txt"] { w(&format!(".lunarclient/profiles/{f}")); }
    for f in ["options.txt", "servers.dat", "config/a.toml", "mods/not-lunars.jar", "versions/x/x.json", "libraries/x.jar", "saves/Base/level.dat"] { w(&format!("AppData/Roaming/.minecraft/{f}")); }
    w("my mods/e.jar");
    fs::create_dir_all(t.0.join(".lunarclient/db")).unwrap();
    let db = t.0.join(".lunarclient/db/profiles.db");
    let mc = home.join(".minecraft").display().to_string();
    let row = |path: &str, name: &str, kind: &str, loaders: &str, rest: &str| format!("insert into profiles values ('{path}', '{name}', '{kind}', '1.21.11', '{loaders}', {rest})");
    northstar_core::sqlite::write_for_tests(&db, &[
        "create table profiles (path text, name text, type text, game_version text, loaders text, loader_version text, allocated_memory integer, game_resolution text, game_directory text, mods_directory text, jvm_arguments text, temporary_of text, last_played_at integer, created_at integer)",
        &row("1.21", "Minecraft 1.21", "lunar", r#"["ichor","fabric"]"#, &format!("null, null, null, '{mc}', '{}', null, null, null, 1", t.0.join(".lunarclient/profiles/1.21/mods").display())),
        &row("pack", "My pack", "user-modpack", r#"["fabric"]"#, r#"'0.20.1', 5237, '{"width":1600,"height":900}', null, null, '-XX:+UseZGC', null, 9, 2"#),
        &row("forged", "Forged", "user-modpack", r#"["forge"]"#, "null, null, null, null, null, null, null, null, 3"),
        &row("plain", "Plain", "vanilla", r#"["ichor"]"#, "null, null, null, null, null, '-Xmx3G', null, 8, 4"),
        &row("elsewhere", "Mods elsewhere", "user-modpack", r#"["fabric"]"#, &format!("'0.20.1', null, null, null, '{}', null, null, 7, 5", t.0.join("my mods").display())),
        &row("temp", "Temporary", "user-modpack", "[]", "null, null, null, null, null, null, 'pack', null, 6"),
        &row("../../secret", "Outside", "user-modpack", "[]", "null, null, null, null, null, null, null, null, 7"),
    ]);
    let v = migrate::find(&home);
    let got: Vec<_> = v.iter().map(|f| (f.name.as_str(), f.game.as_str(), f.loader.label(), f.memory_mb, f.window, f.mods, f.problem.is_some())).collect();
    assert_eq!(got, [("My pack", "1.21.11", "Fabric 0.20.1".into(), Some(5237), Some((1600, 900)), 1, false), ("Plain", "1.21.11", "Vanilla".into(), Some(3072), None, 0, false), ("Mods elsewhere", "1.21.11", "Fabric 0.20.1".into(), None, None, 1, false), ("Minecraft 1.21", "1.21.11", v[3].loader.label(), None, None, 1, false), ("Forged", "1.21.11", v[4].loader.label(), None, None, 1, true)]);
    assert!(v.iter().all(|f| f.from == "Lunar Client") && v[3].loader.kind == LoaderKind::Fabric);

    let (p, notes) = migrate::bring(&m.http(), &paths, &[], &v[0], Bring::default(), 2048, &JobCtx::default()).unwrap();
    let g = p.game_dir(&paths);
    assert_eq!((mods(&paths, &p), p.jvm_args.as_str()), (vec!["b.jar".to_owned(), "c.jar.disabled".into()], "-XX:+UseZGC"));
    assert!(g.join("saves/Home/level.dat").is_file() && g.join("options.txt").is_file() && notes[0].contains("part of Lunar Client"));
    for f in ["mods/dependencies", "optionsLC.txt", ".ichor", "default/cookie.jar.db"] { assert!(!g.join(f).exists(), "{f}"); }
    // Lunar's own profile: its mods, and the rest from Minecraft's folder without the game itself.
    let mut own = v[3].clone();
    own.loader.version = "0.20.1".into();
    let (p, _) = migrate::bring(&m.http(), &paths, &[], &own, Bring::default(), 2048, &JobCtx::default()).unwrap();
    let g = p.game_dir(&paths);
    assert_eq!(mods(&paths, &p), ["a.jar"]);
    for f in ["options.txt", "servers.dat", "config/a.toml", "saves/Base/level.dat"] { assert!(g.join(f).is_file(), "{f}"); }
    assert!(!g.join("versions").exists() && !g.join("libraries").exists());
    // The same profiles, when the player picks a folder.
    let look = |d: &str| migrate::look(&paths, &t.0.join(d)).unwrap().iter().map(|f| f.name.clone()).collect::<Vec<_>>();
    assert_eq!((look(".lunarclient/profiles/pack"), look(".lunarclient").len()), (vec!["My pack".to_owned()], 5));
}

#[test]
fn other_launchers_and_plain_folders_are_understood() {
    use northstar_core::migrate;
    let t = Temp::new();
    let w = |f: &str, s: &str| { let f = t.0.join(f); fs::create_dir_all(f.parent().unwrap()).unwrap(); fs::write(f, s).unwrap(); };
    w("PrismLauncher/prismlauncher.cfg", "[General]\nMaxMemAlloc=4096\n");
    w("PrismLauncher/instances/a/instance.cfg", "[General]\nname=Prism one\nOverrideJavaArgs=true\nJvmArgs=-Xmx3G -XX:+UseG1GC\n");
    w("PrismLauncher/instances/a/mmc-pack.json", r#"{"components":[{"uid":"net.minecraft","version":"1.21.4"},{"uid":"org.quiltmc.quilt-loader","version":"0.27.0"}]}"#);
    w("PrismLauncher/instances/a/minecraft/options.txt", "x");
    w("ATLauncher/instances/b/instance.json", r#"{"id":"1.21.1","launcher":{"name":"AT one","maximumMemory":5120,"loaderVersion":{"type":"Fabric","version":"0.16.9"}}}"#);
    w("ATLauncher/instances/b/options.txt", "x");
    w("Polyfrost/OneClient/.minecraft/options.txt", "shared");
    w("Polyfrost/OneClient/.minecraft/mods/other.jar", "x");
    w("Polyfrost/OneClient/clusters/c/.instance.json", r#"{"name":"One one","mc_version":"1.21.11","mc_loader":"Fabric","mc_loader_version":"0.20.1"}"#);
    w("Polyfrost/OneClient/clusters/c/mods/a.jar", "x");
    w("Polyfrost/OneClient/clusters/empty/.instance.json", r#"{"name":"Empty","mc_version":"26.3","mc_loader":"Fabric","mc_loader_version":null}"#);
    w(".minecraft/launcher_profiles.json", r#"{"profiles":{"a":{"name":"Main","lastVersionId":"fabric-loader-0.20.1-26.4","lastUsed":"2026-12-02","javaArgs":"-Xmx6G"},"b":{"name":"Old","lastVersionId":"1.8.9","lastUsed":"2020-01-01"}}}"#);
    w(".minecraft/versions/x/x.json", "{}"); w(".minecraft/libraries/a.jar", "x"); w(".minecraft/options.txt", "x"); w(".minecraft/launcher_accounts.json", "secret");
    let v = migrate::find(&t.0);
    let got: Vec<_> = v.iter().map(|f| (f.name.as_str(), f.game.as_str(), f.loader.label(), f.memory_mb, f.mods)).collect();
    assert_eq!(got, [("Prism one", "1.21.4", "Quilt 0.27.0".into(), Some(3072), 0), ("One one", "1.21.11", "Fabric 0.20.1".into(), None, 1), ("AT one", "1.21.1", "Fabric 0.16.9".into(), Some(5120), 0), ("Main", "26.4", "Fabric 0.20.1".into(), Some(6144), 0)]);
    assert_eq!(v[3].sizes.main, 1, "only the options, neither the game nor the accounts");

    w("Loose/logs/latest.log", "[1] [main/INFO]: Loading Minecraft 1.21.11 with Fabric Loader 0.19.5\n");
    w("Loose/mods/a.jar", "x");
    w("Forge/logs/latest.log", "[main/INFO]: ModLauncher running: args [--version, forge-47.4.28]\n");
    w("Forge/mods/a.jar", "x");
    w("Mute/mods/a.jar", "x");
    let look = |d: &str| migrate::look(&t.paths(), &t.0.join(d)).unwrap().remove(0);
    assert_eq!((look("Loose").game.as_str(), look("Loose").loader.label()), ("1.21.11", "Fabric 0.19.5".into()));
    assert!(look("Forge").problem.unwrap().contains("Forge") && look("Mute").problem.unwrap().contains("Start it once"));
    assert!(migrate::look(&t.paths(), &t.0.join("Loose/logs")).is_err() && migrate::look(&t.paths(), &t.paths().root).is_err());
}