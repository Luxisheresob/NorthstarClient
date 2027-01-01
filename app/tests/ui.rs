//! Drives the real interface without opening a window. The network is a local mock server.
//! Pictures of every screen are written to `target/ui`.
#[path = "../../core/tests/common/mod.rs"]
#[allow(dead_code)]
mod common;
use common::*;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use northstar_core::account::Account;
use northstar_core::content::ContentKind;
use northstar_core::loaders::{Loader, LoaderKind};
use northstar_core::net::Http;
use northstar_core::profile::{self, NewProfile};
use northstar_core::settings::{Contrast, Settings};
use northstar_core::sys::MemorySecrets;
use northstar_ui::{App, Monitor, Screen, Tab, backend::Backend};
use serde_json::json;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

const GAME: &str = "1.21.4";
type Ui = Harness<'static, App>;

fn jar(id: &str, name: &str, ver: &str) -> Vec<u8> {
    let f = std::env::temp_dir().join(format!("northstar-{}.jar", uuid::Uuid::new_v4()));
    zip(&f, &[("fabric.mod.json", json!({"schemaVersion": 1, "id": id, "version": ver, "name": name}).to_string().as_bytes()), ("a/B.class", b"x")]);
    let b = std::fs::read(&f).unwrap();
    std::fs::remove_file(f).unwrap();
    b
}

fn mock() -> Mock {
    let m = Mock::start();
    let versions: Vec<_> = [("25w02a", "snapshot"), (GAME, "release"), ("1.21.1", "release"), ("1.20.1", "release"), ("1.8.9", "release")].iter().map(|(id, k)| json!({"id": id, "type": k, "url": format!("https://piston-meta.mojang.com/{id}.json"), "sha1": "a".repeat(40), "releaseTime": "2024-12-03T10:12:57+00:00"})).collect();
    m.on("piston-meta.mojang.com/mc/game/version_manifest_v2.json", Canned::ok(json!({"latest": {"release": GAME, "snapshot": "25w02a"}, "versions": versions}).to_string()));
    m.on(&format!("meta.fabricmc.net/v2/versions/loader/{GAME}"), Canned::ok(r#"[{"loader":{"version":"0.16.9","stable":true}},{"loader":{"version":"0.16.8","stable":false}}]"#));
    let list = [("AAAAAAAA", "Lanternlight", "Softer light for caves and forests, with options for every light source.", "mirelle", 48_213_004u64, "MIT"), ("BBBBBBBB", "Quickstack", "Put matching items into nearby chests with one button. Works on servers that allow it.", "tobiasw", 9_120_455, "LGPL-3.0-only"), ("CCCCCCCC", "Driftwood Core", "Shared code for Driftwood mods.", "driftwood", 2_003_411, "Apache-2.0"), ("DDDDDDDD", "Meadow Sounds and a much longer project name that does not fit on one line", "Birds, wind and water.", "pim", 402, "LicenseRef-All-Rights-Reserved")];
    let hits: Vec<_> = list.iter().map(|(id, t, d, a, n, l)| json!({"project_id": id, "slug": id.to_lowercase(), "title": t, "description": d, "author": a, "categories": ["fabric"], "versions": if *id == "DDDDDDDD" { vec!["1.20.1"] } else { vec![GAME] }, "downloads": n, "license": l, "icon_url": null, "project_type": "mod"})).collect();
    m.on("api.modrinth.com/v2/search", Canned::ok(json!({"hits": hits, "offset": 0, "limit": 20, "total_hits": 57}).to_string()));
    let mut known = serde_json::Map::new();
    for (id, t, d, _, _, l) in &list {
        m.on(&format!("api.modrinth.com/v2/project/{id}"), Canned::ok(json!({"id": id, "slug": id.to_lowercase(), "title": t, "description": d, "project_type": "mod", "game_versions": ["1.20.1", GAME], "loaders": ["fabric"], "license": {"id": l, "name": l, "url": null}, "source_url": "https://example.org/source", "issues_url": null, "downloads": 1}).to_string()));
        let bytes = jar(&id.to_lowercase(), t, "2.1.0");
        let deps = if *id == "AAAAAAAA" { json!([{"project_id": "CCCCCCCC", "version_id": null, "file_name": null, "dependency_type": "required"}, {"project_id": "BBBBBBBB", "version_id": null, "file_name": null, "dependency_type": "optional"}]) } else { json!([]) };
        let v = json!([{"id": format!("VERS{}001", &id[..1]), "project_id": id, "name": format!("{t} 2.1.0"), "version_number": "2.1.0", "version_type": "release", "game_versions": [GAME], "loaders": ["fabric"], "date_published": "2025-01-10T00:00:00Z", "dependencies": deps,
            "files": [{"hashes": {"sha1": sha1(&bytes), "sha512": sha512(&bytes)}, "url": format!("https://cdn.modrinth.com/data/{id}/{}.jar", id.to_lowercase()), "filename": format!("{}-2.1.0.jar", id.to_lowercase()), "primary": true, "size": bytes.len()}]}]);
        known.insert(sha512(&bytes), v[0].clone());
        m.on(&format!("api.modrinth.com/v2/project/{id}/version"), Canned::ok(v.to_string()));
        m.on(&format!("api.modrinth.com/v2/version/{}", v[0]["id"].as_str().unwrap()), Canned::ok(v[0].to_string()));
        m.on(&format!("cdn.modrinth.com/data/{id}/{}.jar", id.to_lowercase()), Canned::ok(bytes));
    }
    let mut projects: Vec<_> = list.iter().take(2).map(|(id, t, d, _, n, l)| json!({"id": id, "slug": id.to_lowercase(), "title": t, "description": d, "project_type": "mod", "game_versions": [GAME], "loaders": ["fabric"], "license": {"id": l, "name": l, "url": null}, "downloads": n, "client_side": "required", "server_side": "unsupported", "team": "TEAM0001"})).collect();
    projects.push(json!({"id": "EEEEEEEE", "slug": "motion-blur", "title": "Motion Blur", "description": "Blurs what moves.", "project_type": "mod", "game_versions": [GAME], "loaders": ["fabric"], "license": {"id": "MIT", "name": "MIT", "url": null}, "downloads": 7, "client_side": "required", "server_side": "unsupported", "team": "TEAM0001"}));
    m.on("api.modrinth.com/v2/versions", Canned::ok(json!([{"id": "VERSE001", "project_id": "EEEEEEEE", "name": "", "version_number": "1", "date_published": "2026-12-01T00:00:00Z", "files": [], "dependencies": [{"project_id": "AibBIVmj", "version_id": null, "file_name": null, "dependency_type": "required"}]}]).to_string()));
    m.on("api.modrinth.com/v2/projects", Canned::ok(json!(projects).to_string()));
    m.on("api.modrinth.com/v2/teams", Canned::ok(json!([[{"team_id": "TEAM0001", "role": "Owner", "is_owner": true, "user": {"username": "mirelle"}}]]).to_string()));
    curated(&m);
    vulkanmod(&m);
    m.on("api.modrinth.com/v2/version_files/update", Canned::ok("{}"));
    m.on("api.modrinth.com/v2/version_files", Canned::ok(serde_json::Value::Object(known).to_string()));
    m
}

/// A small public list: three projects on Modrinth, one of them with OneClient's settings menu, one that is only on
/// GitHub, and PolyPlus, which must not be offered.
fn curated(m: &Mock) {
    let base = "data/oneclient/bundles/.mrpacks";
    let commit = "1".repeat(40);
    let files = [("Utility/mods/a.pw.toml", "name=\"Lanternlight\"\nside=\"client\"\n[update.modrinth]\nmod-id=\"AAAAAAAA\""), ("QoL/mods/b.pw.toml", "name=\"Quickstack\"\n[update.modrinth]\nmod-id=\"BBBBBBBB\""), ("QoL/mods/d.pw.toml", "name=\"Motion Blur\"\n[update.modrinth]\nmod-id=\"EEEEEEEE\"\nversion=\"VERSE001\""), ("HUD/mods/e.pw.toml", "name=\"PolyPlus\"\n[update.modrinth]\nmod-id=\"Iw9mZi4a\""), ("HUD/mods/c.pw.toml", "name=\"Side Notes\"\n[update.github]\nslug=\"a/b\"\ntag=\"1\"")];
    m.on("api.github.com/repos/Polyfrost/DataStorageV2/commits", Canned::ok(json!([{"sha": commit, "commit": {"committer": {"date": "2026-12-15T16:32:05Z"}}}]).to_string()));
    let sha = |t: &str| { let mut v = format!("blob {}\0", t.len()).into_bytes(); v.extend(t.bytes()); sha1(&v) };
    let tree: Vec<_> = files.iter().map(|(p, t)| json!({"path": format!("{base}/{GAME}-fabric/{p}"), "type": "blob", "sha": sha(t)})).collect();
    m.on(&format!("api.github.com/repos/Polyfrost/DataStorageV2/git/trees/{commit}"), Canned::ok(json!({"tree": tree, "truncated": false}).to_string()));
    for (p, t) in files { m.on(&format!("raw.githubusercontent.com/Polyfrost/DataStorageV2/{commit}/{base}/{GAME}-fabric/{p}"), Canned::ok(t)); }
}
fn vulkanmod(m: &Mock) {
    let id = northstar_core::renderer::VULKANMOD;
    let b = jar("vulkanmod", "VulkanMod", "0.9.9");
    m.on(&format!("api.modrinth.com/v2/project/{id}"), Canned::ok(json!({"id": id, "slug": "vulkanmod", "title": "VulkanMod", "description": "", "project_type": "mod", "game_versions": [GAME], "loaders": ["fabric"], "license": {"id": "LGPL-3.0-only", "name": "", "url": null}}).to_string()));
    let v = json!({"id": "VKVKVKVK", "project_id": id, "name": "0.9.9", "version_number": "0.9.9", "version_type": "release", "game_versions": [GAME], "loaders": ["fabric"], "date_published": "2026-06-14T00:00:00Z", "dependencies": [], "files": [{"hashes": {"sha1": sha1(&b), "sha512": sha512(&b)}, "url": "https://cdn.modrinth.com/data/vk/v.jar", "filename": "vulkanmod.jar", "primary": true, "size": b.len()}]});
    m.on(&format!("api.modrinth.com/v2/project/{id}/version"), Canned::ok(json!([v]).to_string()));
    m.on("api.modrinth.com/v2/version/VKVKVKVK", Canned::ok(v.to_string()));
    m.on("cdn.modrinth.com/data/vk/v.jar", Canned::ok(b));
}

/// Creating several GPU devices at once crashes the test renderer, so tests take turns.
static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn turn() -> std::sync::MutexGuard<'static, ()> { GPU.lock().unwrap_or_else(|e| e.into_inner()) }

fn start(t: &Temp, m: &Mock, size: [f32; 2], settings: Settings) -> Ui {
    start_with(t, m, size, settings, |h| h, Arc::new(MemorySecrets::default()))
}
fn start_with(t: &Temp, m: &Mock, size: [f32; 2], settings: Settings, http: impl FnOnce(Http) -> Http, secrets: Arc<MemorySecrets>) -> Ui {
    let privacy = Arc::new(RwLock::new(settings.privacy.clone()));
    let (be, rx) = Backend::new(t.paths(), http(Http::with_mock(privacy.clone(), m.base.clone())), privacy, secrets);
    Harness::builder().with_size(size).with_max_steps(40).wgpu().build_eframe(move |cc| App::new(&cc.egui_ctx, be, rx, settings, None))
}
/// Step until something is true. Background work answers through messages, so this waits in real time.
fn wait(h: &mut Ui, what: &str, f: impl Fn(&Ui) -> bool) {
    let t = Instant::now();
    while !f(h) {
        if t.elapsed() > Duration::from_secs(40) { shot(h, "timeout"); panic!("waited too long for: {what}"); }
        h.step();
        std::thread::sleep(Duration::from_millis(15));
    }
    h.run_steps(4);
}
fn wait_for(h: &mut Ui, label: &str) { wait(h, label, |h| h.query_all_by_label_contains(label).next().is_some()); }
/// Buttons further down a page are scrolled to first, as a person would.
fn click(h: &mut Ui, role: Role, label: &str) { h.get_by_role_and_label(role, label).scroll_to_me(); h.run_steps(20); h.get_by_role_and_label(role, label).click(); h.run_steps(4); }
fn shot(h: &mut Ui, name: &str) {
    let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/ui");
    std::fs::create_dir_all(&d).unwrap();
    h.render().expect("render").save(d.join(format!("{name}.png"))).unwrap();
}
/// Every control needs a name that a screen reader can say.
fn named(h: &Ui, at: &str) { let u = h.unnamed_widgets(); assert!(u.is_empty(), "{at}: controls without a name: {u:#?}"); }

fn new(name: &str, v: &str, kind: LoaderKind) -> NewProfile { NewProfile { name: name.into(), game_version: v.into(), snapshot: false, loader: Loader { kind, version: if kind == LoaderKind::Vanilla { String::new() } else { "0.16.9".into() } }, custom_dir: None, memory_mb: 4096, jvm_args: String::new(), window: (1280, 720), fullscreen: false } }

/// A made-up blocky landscape, for worlds, servers and screenshots. Painted by the launcher's own brush.
fn land(w: u32, h: u32, seed: u32) -> image::RgbImage {
    use northstar_ui::scene::{Kind, paint};
    let p = paint(seed as u64 * 7919, if w == h { Kind::Tile } else { Kind::Wide });
    let (pw, ph) = (p.width() as u32, p.height() as u32);
    let bytes: Vec<u8> = p.as_raw().chunks(4).flat_map(|c| c[..3].to_vec()).collect();
    let whole = image::RgbImage::from_raw(pw, ph, bytes).unwrap();
    let cut = (ph * w / h).min(pw);
    image::imageops::resize(&image::imageops::crop_imm(&whole, pw - cut, 0, cut, ph).to_image(), w, h, image::imageops::FilterType::Lanczos3)
}fn png(i: &image::RgbImage) -> Vec<u8> { let mut b = std::io::Cursor::new(vec![]); i.write_to(&mut b, image::ImageFormat::Png).unwrap(); b.into_inner() }
/// Minecraft's NBT: a name or text, and an entry.
fn text(t: &str) -> Vec<u8> { [&(t.len() as u16).to_be_bytes()[..], t.as_bytes()].concat() }
fn entry(kind: u8, name: &str, body: &[u8]) -> Vec<u8> { [&[kind][..], &text(name), body].concat() }
fn world(game: &std::path::Path, folder: &str, name: &str, played: i64, seed: u32) {
    let d = game.join("saves").join(folder);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("level.dat"), [entry(10, "", &[]), entry(10, "Data", &[]), entry(8, "LevelName", &text(name)), entry(4, "LastPlayed", &(played * 1000).to_be_bytes()), vec![0, 0]].concat()).unwrap();
    std::fs::write(d.join("icon.png"), png(&land(64, 64, seed))).unwrap();
}
fn servers(game: &std::path::Path, list: &[(&str, &str, Option<u32>)]) {
    use base64::Engine;
    let all: Vec<u8> = list.iter().flat_map(|(n, at, i)| [entry(8, "name", &text(n)), entry(8, "ip", &text(at)), i.map(|s| entry(8, "icon", &text(&base64::engine::general_purpose::STANDARD.encode(png(&land(64, 64, s)))))).unwrap_or_default(), vec![0]].concat()).collect();
    std::fs::write(game.join("servers.dat"), [entry(10, "", &[]), entry(9, "servers", &[&[10][..], &(list.len() as u32).to_be_bytes(), &all].concat()), vec![0]].concat()).unwrap();
}

/// Three profiles with mods, a pack, worlds, a server, config files, logs and one account.
fn furnish(t: &Temp) -> uuid::Uuid {
    let p = t.paths();
    let mut all = vec![];
    for n in [new("Quiet valley", GAME, LoaderKind::Fabric), new("Building with friends on the Saturday server", "1.21.1", LoaderKind::Quilt), new("Old times", "1.8.9", LoaderKind::Vanilla)] { let x = profile::create(&p, &all, n).unwrap(); all.push(x); }
    let mut a = all[0].clone();
    a.last_played = Some(northstar_core::paths::now_unix() - 7300);
    a.play_seconds = 48_000;
    profile::save(&p, &a).unwrap();
    let g = a.game_dir(&p);
    for d in ["mods", "config", "logs", "resourcepacks"] { std::fs::create_dir_all(g.join(d)).unwrap(); }
    for (f, id, n) in [("lantern.jar", "lantern", "Lanternlight"), ("quick.jar.disabled", "quick", "Quickstack")] { std::fs::write(g.join("mods").join(f), jar(id, n, "2.1.0")).unwrap(); }
    for n in ["Woodcut", "Paper sky"] { zip(&g.join("resourcepacks").join(format!("{n}.zip")), &[("pack.mcmeta", br#"{"pack":{"pack_format":46,"description":"Hand-drawn textures"}}"#), ("assets/minecraft/a.png", b"x")]); }
    std::fs::write(g.join("options.txt"), "version:4189\nrenderDistance:12\nfov:0.0\nkey_key.forward:key.keyboard.w\nkey_key.jump:key.keyboard.w\nresourcePacks:[\"vanilla\",\"file/Woodcut.zip\",\"file/Paper sky.zip\"]\n").unwrap();
    std::fs::write(g.join("config/lantern.toml"), "# How far light reaches, in blocks.\n# Range: 4 ~ 32\nradius = 12\n# Show the light level next to the cursor.\noverlay = false\n\n[colors]\ncampfire = \"warm\"\n").unwrap();
    std::fs::write(g.join("logs/latest.log"), "[12:00:01] [main/INFO]: Loading Minecraft 1.21.4 with Fabric Loader 0.16.9\n[12:00:02] [main/INFO]: --accessToken abcdefghijklmnopqrstuvwxyz0123456789\n[12:00:09] [Render thread/INFO]: Connecting to 203.0.113.9, 25565\n").unwrap();
    let now = northstar_core::paths::now_unix();
    world(&g, "New World", "Harbour", now - 7400, 1);
    world(&g, "Meadow", "Meadow with a name that is far too long for one line of a card", now - 400_000, 2);
    servers(&g, &[("Saturday server", "play.example.org", Some(3))]);
    std::fs::create_dir_all(g.join("screenshots")).unwrap();
    for i in 0..3 { land(640, 360, i + 4).save(g.join(format!("screenshots/2026-12-{}.png", 10 + i))).unwrap(); }
    let mut acc = northstar_core::account::Accounts::default();
    acc.upsert(Account { uuid: "0123456789abcdef0123456789abcdef".into(), name: "Wren_Ashby".into(), added: 0, last_verified: northstar_core::paths::now_unix() - 90_000 });
    acc.save(&p).unwrap();
    a.id
}
fn loaded(h: &mut Ui, id: uuid::Uuid) {
    wait(h, "start-up", move |h| { let a = h.state(); a.manifest.ready().is_some() && a.javas.is_some() && !a.items(id).is_empty() });
}

#[test]
fn create_find_install_and_switch_a_mod() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let mut h = start(&t, &m, [1180.0, 760.0], Settings::default());
    wait(&mut h, "version list", |h| h.state().manifest.ready().is_some());
    shot(&mut h, "01-first-start");
    named(&h, "first start");
    click(&mut h, Role::Button, "New profile");
    assert!(h.get_by_label("Name").is_focused(), "the first field has the focus");
    h.get_by_label("Name").type_text("Test valley");
    h.run_steps(3);
    click(&mut h, Role::Button, "Fabric");
    wait_for(&mut h, "Fabric version");
    shot(&mut h, "02-new-profile");
    named(&h, "new profile");
    click(&mut h, Role::Button, "Create profile");
    wait(&mut h, "profile", |h| h.state().profiles.len() == 1);
    let p = h.state().profiles[0].clone();
    assert_eq!((p.name.as_str(), p.game_version.as_str(), p.loader.version.as_str()), ("Test valley", GAME, "0.16.9"));

    // Playing without an account asks for a sign-in and starts nothing.
    h.get_by_role_and_label(Role::Button, "Play").click();
    h.run_steps(4);
    wait_for(&mut h, "Sign in to play");
    shot(&mut h, "03-sign-in-first");
    assert!(h.state().jobs.is_empty());
    click(&mut h, Role::Button, "Cancel");

    click(&mut h, Role::Tab, "Discover");
    wait_for(&mut h, "57 results");
    shot(&mut h, "04-discover");
    named(&h, "discover");
    h.query_all_by_label_contains("Lanternlight by").next().unwrap().click();
    h.run_steps(3);
    wait_for(&mut h, "Review install");
    shot(&mut h, "05-project");
    named(&h, "project");
    click(&mut h, Role::Button, "Review install");
    wait_for(&mut h, "Required by Lanternlight");
    shot(&mut h, "06-plan");
    named(&h, "plan");
    assert_eq!(m.hits("cdn.modrinth.com"), 0, "nothing is downloaded before the player agrees");
    // Optional extras are off until ticked; ticking one resolves the plan again.
    let opt = h.query_all_by_label_contains("Quickstack (suggested").next().unwrap();
    opt.click();
    h.run_steps(3);
    wait(&mut h, "both chosen mods", |h| h.query_all_by_label_contains("Chosen by you").count() == 2);
    // The dialog has grown, so its buttons move once more.
    h.run_steps(20);
    h.query_all_by_label_contains("Install (").next().unwrap().click();
    h.run_steps(3);
    let id = p.id;
    wait(&mut h, "three installed mods", move |h| h.state().items(id).len() == 3);
    let mods = p.game_dir(&t.paths()).join("mods");
    assert!(mods.join("aaaaaaaa-2.1.0.jar").is_file() && mods.join("cccccccc-2.1.0.jar").is_file());

    h.state_mut().open_profile(id, Tab::Mods);
    h.run_steps(4);
    // Update checks wait for the player unless they were switched on in Privacy.
    assert_eq!(m.hits("version_files/update"), 0);
    click(&mut h, Role::Button, "Check for updates");
    wait_for(&mut h, "up to date");
    h.get_by_label("Quickstack enabled").click();
    h.run_steps(3);
    wait(&mut h, "mod switched off", move |h| h.state().mod_count(id) == 2);
    assert!(mods.join("bbbbbbbb-2.1.0.jar.disabled").is_file());
    shot(&mut h, "07-mods");
    named(&h, "mods");
    h.state_mut().screen = Screen::Downloads;
    h.run_steps(4);
    shot(&mut h, "08-downloads");
    named(&h, "downloads");
}

#[test]
fn the_discord_status_is_on_until_it_is_switched_off() {
    let _turn = turn();
    let saved = |t: &Temp| -> Settings { serde_json::from_slice(&std::fs::read(t.paths().settings()).unwrap()).unwrap() };
    for offered in [true, false] {
        let (t, m) = (Temp::new(), mock());
        let id = furnish(&t);
        let mut h = start_with(&t, &m, [1180.0, 760.0], Settings::default(), |h| if offered { h.with_discord("123456789012345678", "northstar-ui-test-") } else { h }, Arc::new(MemorySecrets::default()));
        loaded(&mut h, id);
        click(&mut h, Role::Tab, "Settings");
        click(&mut h, Role::Tab, "Privacy");
        // A build without an application at Discord does not offer it.
        assert_eq!(h.query_by_role_and_label(Role::CheckBox, "Discord status").is_some(), offered);
        if !offered { continue; }
        assert!(h.state().settings.privacy.discord);
        h.get_by_label_contains("only the Discord app on this computer").scroll_to_me();
        h.run_steps(20);
        shot(&mut h, "32-discord-privacy");
        in_bounds(&h, "discord");
        h.get_by_role_and_label(Role::CheckBox, "Discord status").click();
        h.run_steps(4);
        assert!(!saved(&t).privacy.discord);
        h.get_by_role_and_label(Role::CheckBox, "Discord status").click();
        h.run_steps(4);
        assert!(saved(&t).privacy.discord);
        click(&mut h, Role::Button, "Disable all optional services");
        assert!(!saved(&t).privacy.discord);
    }
}

#[test]
fn privacy_switch_stops_the_catalogue_and_is_saved() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    let mut h = start(&t, &m, [1180.0, 760.0], Settings::default());
    loaded(&mut h, id);
    click(&mut h, Role::Tab, "Settings");
    click(&mut h, Role::Tab, "Privacy");
    shot(&mut h, "09-privacy");
    named(&h, "privacy");
    click(&mut h, Role::Button, "Disable all optional services");
    h.run_steps(4);
    let saved: Settings = serde_json::from_slice(&std::fs::read(t.paths().settings()).unwrap()).unwrap();
    assert!(!saved.privacy.modrinth && !saved.privacy.images && !saved.privacy.auto_mod_updates && !saved.privacy.update_checks);
    click(&mut h, Role::Tab, "Discover");
    wait_for(&mut h, "The catalogue is switched off");
    for _ in 0..30 { h.step(); std::thread::sleep(Duration::from_millis(15)); }
    assert_eq!(m.hits("modrinth"), 0);
}

#[test]
fn new_versions_are_offered_after_a_yes() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use ed25519_dalek::{Signer, SigningKey};
    let _turn = turn();
    let k = SigningKey::from_bytes(&[7; 32]);
    let key = STANDARD.encode(k.verifying_key().to_bytes());
    let r = northstar_core::updates::Release { version: "9.9.9".into(), notes: "\u{2022} Star badges next to the names of NorthstarClient players.\n\u{2022} Fixes for Minecraft 26.4.".into(), file_name: "a.zip".into(), url: "https://github.com/x/a.zip".into(), size: 1, sha256: "0".repeat(64) };
    let payload = serde_json::to_string(&r).unwrap();
    let signature = STANDARD.encode(k.sign(payload.as_bytes()).to_bytes());
    let file = serde_json::to_string(&northstar_core::updates::Envelope { payload, signature }).unwrap();
    let saved = |t: &Temp| -> Settings { serde_json::from_slice(&std::fs::read(t.paths().settings()).unwrap()).unwrap() };
    let (ask, news, feed) = ("Tell you about new versions?", "NorthstarClient 9.9.9 is available", "northstarclient.web.app/release.json");
    for yes in [false, true] {
        let (t, m) = (Temp::new(), mock());
        m.on(feed, Canned::ok(file.clone()));
        let id = furnish(&t);
        let open = |s: Settings| { let mut h = start_with(&t, &m, [1180.0, 760.0], s, |h| h.with_release_key(&key), Arc::new(MemorySecrets::default())); loaded(&mut h, id); h };
        let mut h = open(Settings::default());
        wait_for(&mut h, ask);
        assert_eq!(m.hits(feed), 0, "nothing is asked before the answer");
        if yes { shot(&mut h, "32-update-question"); named(&h, "update question"); in_bounds(&h, "update question"); }
        click(&mut h, Role::Button, if yes { "Yes, tell me" } else { "No thanks" });
        assert_eq!((saved(&t).update_asked, saved(&t).privacy.update_checks), (true, yes));
        if yes {
            wait_for(&mut h, news);
            shot(&mut h, "33-update-found");
            in_bounds(&h, "update found");
        }
        drop(h);
        // The next start remembers the answer.
        let mut h = open(saved(&t));
        assert!(h.query_by_label(ask).is_none(), "it is asked once");
        if !yes { assert_eq!(m.hits(feed), 0); continue; }
        wait_for(&mut h, news);
        // The download fails here. That is said, and the offer stays.
        click(&mut h, Role::Button, "Update now");
        wait_for(&mut h, "NorthstarClient 9.9.9:");
        wait_for(&mut h, news);
        click(&mut h, Role::Button, "Not now");
        assert!(h.query_by_label(news).is_none() && saved(&t).deferred_update.as_deref() == Some("9.9.9"));
    }
}
/// With the real program: it takes the place of the old one, unless it is damaged or not what the project signed.
#[test]
fn an_update_replaces_the_program() {
    use northstar_core::{error::Error, jobs::JobCtx, net::hash_file, updates::{self, Release}};
    use std::io::Write;
    let _turn = turn();
    let t = Temp::new();
    let program = std::fs::read(env!("CARGO_BIN_EXE_NorthstarClient")).unwrap();
    let dir = t.0.join("My launcher \u{e4}");
    std::fs::create_dir_all(dir.join("docs")).unwrap();
    let (exe, old, new) = (dir.join("NorthstarClient.exe"), dir.join("NorthstarClient.old.exe"), dir.join("NorthstarClient.new.exe"));
    let make = |version: &str, sep: &str, exe: &[u8]| {
        let name = format!("NorthstarClient-{version}-windows-x64");
        let f = t.0.join(format!("{name}.zip"));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&f).unwrap());
        for (n, b) in [("NorthstarClient.exe", exe), ("README.md", b"new".as_slice()), ("THIRD_PARTY_LICENSES.txt", b"NorthstarClient includes new"), ("docs/A.md", b"new")] {
            z.start_file(format!("{name}{sep}{}", n.replace('/', sep)), zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(b).unwrap();
        }
        z.finish().unwrap();
        let (size, h) = hash_file(&f).unwrap();
        (f, Release { version: version.into(), notes: String::new(), file_name: format!("{name}.zip"), url: String::new(), size, sha256: h.sha256 })
    };
    let go = |(f, r): &(std::path::PathBuf, Release)| updates::install(&t.paths(), f, r, &exe, &JobCtx::default());
    let same = || std::fs::read(&exe).unwrap() == b"old" && !old.exists() && !new.exists() && std::fs::read(dir.join("README.md")).unwrap() == b"old";
    for f in [exe.clone(), dir.join("README.md"), dir.join("docs/A.md")] { std::fs::write(f, "old").unwrap(); }
    std::fs::write(dir.join("THIRD_PARTY_LICENSES.txt"), "NorthstarClient includes old").unwrap();

    // A program that is no program, one with another version, and a file that changed after the download.
    assert!(matches!(go(&make(northstar_core::VERSION, "/", b"junk")), Err(Error::Setup(_))) && same());
    assert!(matches!(go(&make("9.9.9", "/", &program)), Err(Error::Integrity(_))) && same());
    let good = make(northstar_core::VERSION, "\\", &program);
    let mut bytes = std::fs::read(&good.0).unwrap();
    bytes[100] ^= 1;
    std::fs::write(&good.0, &bytes).unwrap();
    assert!(matches!(go(&good), Err(Error::Integrity(_))) && same());

    go(&make(northstar_core::VERSION, "\\", &program)).unwrap();
    assert!(std::fs::read(&exe).unwrap() == program && std::fs::read(&old).unwrap() == b"old" && !new.exists() && !good.0.exists());
    assert_eq!(std::fs::read(dir.join("docs/A.md")).unwrap(), b"new");
    updates::tidy(&exe);
    assert!(!old.exists());
    // Next to files of somebody else, only the program is touched.
    std::fs::write(dir.join("THIRD_PARTY_LICENSES.txt"), "mine").unwrap();
    std::fs::write(dir.join("README.md"), "mine").unwrap();
    go(&make(northstar_core::VERSION, "/", &program)).unwrap();
    assert_eq!(std::fs::read(dir.join("README.md")).unwrap(), b"mine");
}
#[test]
fn an_installed_update_waits_for_other_work() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    // Without a profile, too.
    let mut h = start_with(&t, &m, [1180.0, 760.0], Settings::default(), |h| h.with_release_key("x"), Arc::new(MemorySecrets::default()));
    wait_for(&mut h, "Create your first profile");
    h.state().be.send(northstar_ui::backend::Msg::Updated("9.9.9".into()));
    wait_for(&mut h, "NorthstarClient 9.9.9 is installed");
    drop(h);
    let id = furnish(&t);
    let mut h = start_with(&t, &m, [1180.0, 760.0], Settings::default(), |h| h.with_release_key("x"), Arc::new(MemorySecrets::default()));
    loaded(&mut h, id);
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let d = done.clone();
    h.state().be.jobs.spawn(northstar_core::jobs::JobKind::Content, None, "A mod", false, move |_| { while !d.load(std::sync::atomic::Ordering::SeqCst) { std::thread::sleep(std::time::Duration::from_millis(20)); } Ok(()) });
    h.state().be.send(northstar_ui::backend::Msg::Updated("9.9.9".into()));
    wait_for(&mut h, "NorthstarClient 9.9.9 is installed");
    wait_for(&mut h, "once the other downloads are finished");
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    wait_for(&mut h, "A running game stays open");
    shot(&mut h, "34-update-installed"); named(&h, "update installed"); in_bounds(&h, "update installed");
    click(&mut h, Role::Button, "Restart now");
    // There is no program to start in this test, and that is said.
    wait_for(&mut h, "does not know where its own program is");
}
#[test]
fn the_badge_is_on_and_says_so_once() {
    let _turn = turn();
    let saved = |t: &Temp| -> Settings { serde_json::from_slice(&std::fs::read(t.paths().settings()).unwrap()).unwrap() };
    for (answer, on) in [("Switch it off", false), ("Got it", true)] {
        let (t, m) = (Temp::new(), mock());
        let id = furnish(&t);
        let mut h = start_with(&t, &m, [1180.0, 760.0], Settings::default(), |h| h.with_badges("https://badges.example.test"), Arc::new(MemorySecrets::default()));
        loaded(&mut h, id);
        assert!(h.state().settings.privacy.badges, "on from the start");
        wait_for(&mut h, "Your star badge is on");
        if on { shot(&mut h, "30-badge-question"); named(&h, "badge question"); in_bounds(&h, "badge question"); }
        click(&mut h, Role::Button, answer);
        assert!(h.query_by_label("Your star badge is on").is_none(), "it is said once");
        assert_eq!((saved(&t).badge_asked, saved(&t).privacy.badges), (true, on));
        if !on { continue; }
        // The same switch, with what it sends, is on the privacy page.
        click(&mut h, Role::Tab, "Settings");
        click(&mut h, Role::Tab, "Privacy");
        h.get_by_label_contains("your player ID and a proof").scroll_to_me();
        h.run_steps(20);
        shot(&mut h, "31-badge-privacy");
        click(&mut h, Role::Button, "Disable all optional services");
        assert!(!saved(&t).privacy.badges);
        assert_eq!(m.hits("badges.example.test"), 0, "the launcher itself never asks");
    }
    // Without a list, nothing is offered.
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    let mut h = start(&t, &m, [1180.0, 760.0], Settings::default());
    loaded(&mut h, id);
    assert!(h.query_by_label("Your star badge is on").is_none());
    // Only the player sees their own badge then, and the switch says so.
    click(&mut h, Role::Tab, "Settings");
    click(&mut h, Role::Tab, "Privacy");
    h.get_by_label_contains("Only you see it so far");
    click(&mut h, Role::CheckBox, "Player badge");
    assert_eq!((saved(&t).badge_asked, saved(&t).privacy.badges), (true, false));
    click(&mut h, Role::CheckBox, "Player badge");
    assert_eq!((saved(&t).badge_asked, saved(&t).privacy.badges), (false, true), "a list that comes later is announced");
}
#[test]
fn keyboard_only_navigation_and_key_binds() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    let mut h = start(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), ..Default::default() });
    loaded(&mut h, id);
    for (k, s) in [(egui::Key::Num2, Screen::Discover), (egui::Key::Num3, Screen::Downloads), (egui::Key::Num4, Screen::Performance), (egui::Key::Num5, Screen::Settings), (egui::Key::Num1, Screen::Library)] {
        h.key_press_modifiers(egui::Modifiers::CTRL, k);
        h.run_steps(3);
        assert_eq!(h.state().screen, s);
    }
    // Tab reaches the navigation and Enter activates it.
    let mut reached = false;
    for _ in 0..30 {
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
        if h.get_by_role_and_label(Role::Tab, "Discover").is_focused() { reached = true; break; }
    }
    assert!(reached, "Tab never reached Discover");
    shot(&mut h, "10-focus");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(h.state().screen, Screen::Discover);
    // A dialog closes with Escape.
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::N);
    h.run_steps(4);
    assert!(h.state().dialog.is_some());
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    assert!(h.state().dialog.is_none());

    // Rebind jump, which clashes with forward in the fixture.
    click(&mut h, Role::Tab, "Settings");
    click(&mut h, Role::Tab, "Controls");
    shot(&mut h, "11-controls");
    named(&h, "controls");
    h.get_by_label("Jump: W").scroll_to_me();
    h.run_steps(20);
    h.get_by_label("Jump: W").click();
    h.run_steps(3);
    h.key_press(egui::Key::J);
    h.run_steps(4);
    let o = std::fs::read_to_string(h.state().profile(id).unwrap().game_dir(&t.paths()).join("options.txt")).unwrap();
    assert!(o.contains("key_key.jump:key.keyboard.j"), "{o}");
}

#[test]
fn curated_mods_install_from_modrinth() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    let mut h = start(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), ..Default::default() });
    loaded(&mut h, id);
    click(&mut h, Role::Tab, "Discover");
    assert!(h.query_all_by_label_contains("CurseForge").next().is_none());
    click(&mut h, Role::Button, "OneClient Curated");
    wait_for(&mut h, "not affiliated with or endorsed by");
    wait_for(&mut h, "Lanternlight by mirelle");
    assert!(h.query_all_by_label_contains("PolyPlus").next().is_none() && h.query_all_by_label_contains("modpack page").next().is_none(), "nothing here leads to OneClient itself");
    assert!(h.query_all_by_label_contains("Motion Blur by mirelle").next().is_some() && h.query_all_by_label_contains("1 of these are marked").next().is_some());
    shot(&mut h, "12-curated-list");
    assert!(h.query_by_label("Open official source of Side Notes").is_some(), "an entry without a Modrinth project only links to its source");
    h.query_all_by_label_contains("Lanternlight by").next().unwrap().click();
    wait_for(&mut h, "Review install");
    shot(&mut h, "12-curated");
    click(&mut h, Role::Button, "Review install");
    wait_for(&mut h, "Required by Lanternlight");
    assert_eq!(m.hits("cdn.modrinth.com"), 0);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
}

#[test]
fn speed_mods_and_costly_settings_have_one_button_each() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    // Two of the six exist for this version. The others can't be found, and that must not stop the two.
    for s in &northstar_core::speed::MODS[..2] {
        let (id, b) = (s.project, jar(s.mod_id, s.title, "1.0.0"));
        m.on(&format!("api.modrinth.com/v2/project/{id}"), Canned::ok(json!({"id": id, "slug": s.mod_id, "title": s.title, "description": "", "project_type": "mod", "game_versions": [GAME], "loaders": ["fabric"], "license": {"id": "MIT", "name": "", "url": null}}).to_string()));
        let v = json!({"id": format!("V{}", &id[1..]), "project_id": id, "name": "1.0.0", "version_number": "1.0.0", "version_type": "release", "game_versions": [GAME], "loaders": ["fabric"], "date_published": "2026-06-14T00:00:00Z", "dependencies": [], "files": [{"hashes": {"sha1": sha1(&b), "sha512": sha512(&b)}, "url": format!("https://cdn.modrinth.com/data/{id}/{}.jar", s.mod_id), "filename": format!("{}.jar", s.mod_id), "primary": true, "size": b.len()}]});
        m.on(&format!("api.modrinth.com/v2/project/{id}/version"), Canned::ok(json!([v]).to_string()));
        m.on(&format!("cdn.modrinth.com/data/{id}/{}.jar", s.mod_id), Canned::ok(b));
    }
    let id = furnish(&t);
    let game = profile::load_all(&t.paths()).0.into_iter().find(|p| p.id == id).map(|mut p| { p.stars = true; profile::save(&t.paths(), &p).unwrap(); p.game_dir(&t.paths()) }).unwrap();
    let options = std::fs::read_to_string(game.join("options.txt")).unwrap().replace("renderDistance:12", "renderDistance:32\nsimulationDistance:32");
    std::fs::write(game.join("options.txt"), options).unwrap();
    let mut h = start(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), ..Default::default() });
    loaded(&mut h, id);
    click(&mut h, Role::Tab, "Performance");
    wait_for(&mut h, "Sodium: Missing");
    shot(&mut h, "15-speed");
    named(&h, "speed");
    for b in ["Set to 10. Simulation distance is 32", "Set to 16. View distance is 32", "Switch off. See the stars is on"] { click(&mut h, Role::Button, b); }
    wait_for(&mut h, "Nothing here is set unusually high");
    let now = std::fs::read_to_string(game.join("options.txt")).unwrap();
    assert!(now.contains("simulationDistance:10\n") && now.contains("renderDistance:16\n") && now.contains("key_key.jump:key.keyboard.w"), "{now}");
    assert!(!profile::load_all(&t.paths()).0.iter().find(|p| p.id == id).unwrap().stars);
    // The list is shown first, and nothing is there before the player agrees.
    click(&mut h, Role::Button, "Add the 6 missing mods");
    wait_for(&mut h, "Needs attention, will not be installed");
    shot(&mut h, "16-speed-review");
    assert!(!game.join("mods/sodium.jar").exists());
    h.query_all_by_label_contains("Install (").next().unwrap().click();
    let there = game.join("mods/lithium.jar");
    wait(&mut h, "the installation", move |h| there.is_file() && h.state().job_for(id).is_none());
    click(&mut h, Role::Tab, "Performance");
    wait_for(&mut h, "Sodium: In this profile");
    assert!(game.join("mods/sodium.jar").is_file() && game.join("mods/lithium.jar").is_file() && game.join("mods/lantern.jar").is_file());
    wait_for(&mut h, "Add the 4 missing mods");
    shot(&mut h, "17-speed-after");
}

#[test]
fn vulkanmod_is_reviewed_installed_and_undone() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    let mut h = start(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), ..Default::default() });
    loaded(&mut h, id);
    let dir = h.state().profile(id).unwrap().game_dir(&t.paths()).join("mods");
    click(&mut h, Role::Tab, "Performance");
    click(&mut h, Role::Tab, "Renderer");
    wait_for(&mut h, "Not verified: Lanternlight");
    click(&mut h, Role::Button, "Review change");
    wait_for(&mut h, "Experimental. The game may run faster, slower");
    shot(&mut h, "13-vulkan-review");
    named(&h, "vulkan review");
    assert!(!dir.join("vulkanmod.jar").exists());
    // Without the recommended copy, the change happens here and can be undone.
    h.query_all_by_label_contains("Work on a copy").next().unwrap().click();
    h.run_steps(3);
    click(&mut h, Role::Button, "Switch to VulkanMod");
    wait_for(&mut h, "Go back to the previous renderer");
    wait(&mut h, "the new renderer", move |h| h.state().renderer_of(id) == "VulkanMod 0.9.9");
    assert!(dir.join("vulkanmod.jar").is_file());
    assert_eq!(h.state().profiles.len(), 3);
    // A crash right away names the renderer and offers the way back.
    let p = h.state().profile(id).unwrap().clone();
    let d = northstar_core::crash::diagnose(&t.paths(), &p, 1, None);
    assert!(d.can_undo);
    h.state_mut().crash = Some((id, d));
    h.state_mut().screen = Screen::Crash;
    wait_for(&mut h, "Renderer: VulkanMod 0.9.9");
    shot(&mut h, "14-vulkan-crash");
    named(&h, "vulkan crash");
    click(&mut h, Role::Button, "Go back to the previous renderer");
    wait(&mut h, "the old renderer", move |h| h.state().profile(id).unwrap().renderer_trial.is_none() && h.state().job_for(id).is_none());
    assert!(!dir.join("vulkanmod.jar").exists() && dir.join("lantern.jar").is_file());
}

#[test]
fn backup_restore_and_cache() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    let mut h = start(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), ..Default::default() });
    loaded(&mut h, id);
    h.get_all_by_label("More actions for Quiet valley").next().unwrap().click();
    h.run_steps(4);
    click(&mut h, Role::Button, "Back up");
    click(&mut h, Role::Button, "Create backup");
    wait_for(&mut h, "backup of Quiet valley is complete");
    click(&mut h, Role::Button, "Dismiss notification");
    click(&mut h, Role::Tab, "Settings");
    click(&mut h, Role::Tab, "Storage");
    wait_for(&mut h, "Restore Quiet valley");
    shot(&mut h, "15-storage");
    named(&h, "storage");
    click(&mut h, Role::Button, "Restore Quiet valley");
    wait_for(&mut h, "Restore this backup?");
    click(&mut h, Role::Button, "Restore");
    wait(&mut h, "the restored profile", |h| h.state().profiles.iter().any(|p| p.name == "Quiet valley (2)"));
    assert_eq!(h.state().profiles.len(), 4);
    h.state_mut().go(Screen::Settings);
    wait(&mut h, "the cache size", |h| h.state().usage.is_some_and(|u| u.cache > 0));
    click(&mut h, Role::Button, "Clear cache");
    wait(&mut h, "an empty cache", |h| h.state().usage.is_some_and(|u| u.cache == 0));
    assert_eq!(profile::load_all(&t.paths()).0.len(), 4);
}

/// The picture of the library at the end of the film on the website, at twice the usual sharpness.
#[test]
#[ignore = "makes a picture for tools/film"]
fn picture_for_the_film() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    let settings = Settings { selected_profile: Some(id), msa_client_id: "01234567-89ab-cdef-0123-456789abcdef".into(), ..Default::default() };
    let privacy = Arc::new(RwLock::new(settings.privacy.clone()));
    let (be, rx) = Backend::new(t.paths(), Http::with_mock(privacy.clone(), m.base.clone()), privacy, Arc::new(MemorySecrets::default()));
    let mut h: Ui = Harness::builder().with_size([1180.0, 720.0]).with_pixels_per_point(2.0).with_max_steps(40).wgpu().build_eframe(move |cc| App::new(&cc.egui_ctx, be, rx, settings, None));
    loaded(&mut h, id);
    h.run_steps(10);
    shot(&mut h, "film-library");
}

/// Fuller example profiles for the pictures on the website. `cargo run -p northstar --example site_images` turns them into WebP files.
#[test]
#[ignore = "makes pictures for the website"]
fn pictures_for_the_website() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    let paths = t.paths();
    let now = northstar_core::paths::now_unix();
    let mut p = profile::load_all(&paths).0.into_iter().find(|p| p.id == id).unwrap();
    let g = p.game_dir(&paths);
    for f in std::fs::read_dir(g.join("mods")).unwrap().flatten() { std::fs::remove_file(f.path()).unwrap(); }
    for (i, n) in ["Lanternlight", "Quickstack", "Driftwood Core", "Hearthside", "Tidy Chests", "Cloud Shapes", "Footpaths", "Slow Rivers", "Bell Tower"].iter().enumerate() {
        let k = n.to_lowercase().replace(' ', "");
        std::fs::write(g.join("mods").join(format!("{k}.jar{}", if i == 5 { ".disabled" } else { "" })), { let mut b = jar(&k, n, ["2.1.0", "1.4.2", "0.9.8"][i % 3]); b.splice(0..0, vec![0u8; 90_000 + i * i * 41_000]); b }).unwrap();
    }
    std::fs::remove_dir_all(g.join("saves/Meadow")).unwrap();
    for (f, n, ago, s) in [("Island", "Long island", 190_000, 2), ("Winter", "Winter keep", 900_000, 0), ("Tests", "Redstone tests", 2_000_000, 5)] { world(&g, f, n, now - ago, s); }
    servers(&g, &[("Saturday server", "play.example.org", Some(3)), ("Quiet builders", "build.example.org", Some(6))]);
    northstar_core::spots::remember(&paths, id, &northstar_core::launch::Place::Server("play.example.org".into())).unwrap();
    std::fs::write(paths.profile(id).join("joined.json"), json!({"play.example.org": now - 90_000}).to_string()).unwrap();
    land(640, 360, 7).save(g.join("screenshots/2026-12-14.png")).unwrap();
    p.last_played = Some(now - 7300);
    profile::save(&paths, &p).unwrap();
    let mut n = 0;
    for x in profile::load_all(&paths).0.into_iter().filter(|x| x.id != id) { n += 1; profile::save(&paths, &profile::Profile { last_played: Some(now - 200_000 * n), play_seconds: 9_000 * n as u64, ..x }).unwrap(); }
    let settings = Settings { selected_profile: Some(id), msa_client_id: "01234567-89ab-cdef-0123-456789abcdef".into(), ..Default::default() };
    let privacy = Arc::new(RwLock::new(settings.privacy.clone()));
    let (be, rx) = Backend::new(t.paths(), Http::with_mock(privacy.clone(), m.base.clone()), privacy, Arc::new(MemorySecrets::default()));
    let home = t.0.join("roaming");
    let write = |f: &str, b: &[u8]| { let f = home.join(f); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, b).unwrap(); };
    for (d, n, mods) in [("a", "Harbour town", 14), ("b", "Autumn pack", 38), ("c", "Snapshot corner", 0)] {
        write(&format!("PrismLauncher/instances/{d}/instance.cfg"), format!("name={n}\n").as_bytes());
        write(&format!("PrismLauncher/instances/{d}/mmc-pack.json"), json!({"components": [{"uid": "net.minecraft", "version": GAME}, {"uid": "net.fabricmc.fabric-loader", "version": "0.16.9"}]}).to_string().as_bytes());
        write(&format!("PrismLauncher/instances/{d}/minecraft/options.txt"), b"renderDistance:9\n");
        write(&format!("PrismLauncher/instances/{d}/minecraft/saves/Bay/level.dat"), &[0; 9_000_000]);
        for i in 0..mods { write(&format!("PrismLauncher/instances/{d}/minecraft/mods/m{i}.jar"), &[7; 90_000]); }
    }
    *be.appdata.lock().unwrap() = Some(home);
    let mut h: Ui = Harness::builder().with_size([1180.0, 760.0]).with_pixels_per_point(1.5).with_max_steps(40).wgpu().build_eframe(move |cc| App::new(&cc.egui_ctx, be, rx, settings, None));
    loaded(&mut h, id);
    // The real game files are not here, so the check for Java is answered by hand.
    h.state_mut().java_reqs.insert(GAME.into(), northstar_ui::Load::Ready(northstar_core::mojang::JavaReq { component: "java-runtime-delta".into(), major_version: 21 }));
    h.state_mut().javas = Some(vec![northstar_core::java::JavaInstall { home: "C:\\Java".into(), major: 21, version: "21.0.7".into(), x64: true, managed: true }]);
    let settle = |h: &mut Ui| { let t = Instant::now(); while t.elapsed() < Duration::from_millis(900) { h.step(); std::thread::sleep(Duration::from_millis(15)); } };
    settle(&mut h);
    shot(&mut h, "site-library");
    h.state_mut().open_profile(id, Tab::Overview);
    settle(&mut h);
    shot(&mut h, "site-overview");
    h.state_mut().open_profile(id, Tab::Mods);
    settle(&mut h);
    shot(&mut h, "site-profile");
    h.state_mut().screen = Screen::Library;
    settle(&mut h);
    click(&mut h, Role::Button, "Import");
    wait(&mut h, "the list", |h| h.query_by_role_and_label(Role::CheckBox, "Harbour town from Prism Launcher").is_some());
    click(&mut h, Role::CheckBox, "Harbour town from Prism Launcher");
    settle(&mut h);
    shot(&mut h, "site-import");
    click(&mut h, Role::Button, "Cancel");
    h.state_mut().go(Screen::Performance);
    h.run_steps(3);
    click(&mut h, Role::Tab, "Renderer");
    wait_for(&mut h, "Review change");
    settle(&mut h);
    shot(&mut h, "site-performance");
    h.state_mut().screen = Screen::Settings;
    h.run_steps(3);
    click(&mut h, Role::Tab, "Privacy");
    settle(&mut h);
    shot(&mut h, "site-privacy");
    // Nothing of the example is in the catalogue yet, so that the pictures show a fresh choice.
    for f in std::fs::read_dir(g.join("mods")).unwrap().flatten() { std::fs::remove_file(f.path()).unwrap(); }
    h.state_mut().refresh_content(&p);
    h.state_mut().go(Screen::Discover);
    wait_for(&mut h, "57 results");
    click(&mut h, Role::CheckBox, "Select Lanternlight");
    click(&mut h, Role::CheckBox, "Select Quickstack");
    settle(&mut h);
    shot(&mut h, "site-discover");
}

/// One click goes back to the last world, and every world and server is listed. Without an account nothing starts.
#[test]
fn worlds_and_servers_are_one_click_away() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    northstar_core::account::Accounts::default().save(&t.paths()).unwrap();
    let g = profile::load_all(&t.paths()).0.into_iter().find(|p| p.id == id).unwrap().game_dir(&t.paths());
    for i in 0..5 { world(&g, &format!("w{i}"), &format!("Extra {i}"), 1000 + i, i as u32); }
    let mut h = start(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), ..Default::default() });
    loaded(&mut h, id);
    wait_for(&mut h, "Continue “Harbour”");
    h.state_mut().open_profile(id, Tab::Overview);
    wait_for(&mut h, "Play in the world Harbour");
    // The never joined server comes last, behind the button.
    assert!(h.query_all_by_label("Join the server Saturday server").next().is_none());
    click(&mut h, Role::Button, "Show all 8");
    assert!(h.query_all_by_label("Join the server Saturday server").next().is_some());
    shot(&mut h, "53-jump-back-in");
    named(&h, "jump back in");
    click(&mut h, Role::Button, "Play in the world Harbour");
    wait_for(&mut h, "Sign in to play");
    assert!(h.state().jobs.is_empty());
    click(&mut h, Role::Button, "Cancel");
    // While the game runs, nothing can be started twice.
    h.state_mut().running.insert(id, Monitor { memory: 2100, since: northstar_core::paths::now_unix(), ..Default::default() });
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Play in the world Harbour").click();
    h.run_steps(4);
    assert!(h.state().dialog.is_none());
}

/// With many profiles, the library can be filtered, and the last one played is first.
#[test]
fn many_profiles_can_be_filtered() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    for i in 0..5 { let all = profile::load_all(&t.paths()).0; profile::create(&t.paths(), &all, new(&format!("Extra {i}"), "1.20.1", LoaderKind::Fabric)).unwrap(); }
    let mut h = start(&t, &m, [1180.0, 760.0], Settings::default());
    loaded(&mut h, id);
    let rows = |h: &Ui| h.query_all_by_role(Role::ListItem).map(|n| n.accesskit_node().label().unwrap_or_default().split(',').next().unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!((rows(&h).len(), rows(&h)[0].as_str()), (8, "Quiet valley"));
    h.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::F);
    h.run_steps(4);
    assert!(h.get_by_label("Filter profiles").is_focused());
    h.get_by_label("Filter profiles").type_text("1.8.9");
    h.run_steps(4);
    assert_eq!(rows(&h), ["Old times"]);
    shot(&mut h, "54-filter-profiles");
    named(&h, "filter profiles");
}

#[test]
fn every_screen_renders_named_and_in_bounds() {
    let _turn = turn();
    for (tag, size, contrast, scale) in [("normal", [1180.0, 760.0], Contrast::Standard, 1.0), ("small", [760.0, 520.0], Contrast::Standard, 1.0), ("contrast", [1180.0, 760.0], Contrast::High, 1.0), ("large-text", [1366.0, 768.0], Contrast::Standard, 1.6), ("wide", [2560.0, 1440.0], Contrast::Standard, 1.0)] {
        let (t, m) = (Temp::new(), mock());
        let id = furnish(&t);
        let mut h = start(&t, &m, size, Settings { contrast, text_scale: scale, selected_profile: Some(id), msa_client_id: "01234567-89ab-cdef-0123-456789abcdef".into(), ..Default::default() });
        loaded(&mut h, id);
        let look = |h: &mut Ui, n: &str| { h.run_steps(6); shot(h, &format!("{tag}-{n}")); named(h, &format!("{tag} {n}")); in_bounds(h, &format!("{tag} {n}")); };
        look(&mut h, "library");
        for (tab, n) in [(Tab::Overview, "overview"), (Tab::Mods, "mods"), (Tab::Packs, "packs"), (Tab::Shaders, "shaders"), (Tab::Settings, "profile-settings"), (Tab::Config, "configs"), (Tab::Rescue, "rescue"), (Tab::Files, "files"), (Tab::Logs, "logs")] {
            h.state_mut().open_profile(id, tab);
            match tab { Tab::Config => wait_for(&mut h, "Radius"), Tab::Logs => wait(&mut h, "log text", |h| matches!(h.state().details.log, Some((_, Some(Ok(_)))))), _ => h.run_steps(6) }
            look(&mut h, n);
        }
        if let Some((_, Some(Ok(text)))) = &h.state().details.log { assert!(!text.contains("abcdefghijklmnop") && !text.contains("203.0.113.9"), "{text}"); }
        h.state_mut().go(Screen::Discover);
        wait_for(&mut h, "57 results");
        look(&mut h, "discover");
        click(&mut h, Role::Button, "OneClient Curated");
        wait_for(&mut h, "List refreshed");
        look(&mut h, "discover-OneClient Curated");
        click(&mut h, Role::Button, "Modrinth");
        h.state_mut().go(Screen::Performance);
        wait_for(&mut h, "Add the 6 missing mods");
        look(&mut h, "performance-speed");
        click(&mut h, Role::Tab, "Renderer");
        wait_for(&mut h, "Review change");
        look(&mut h, "performance");
        for c in ["Graphics", "Memory and start", "Benchmark"] { click(&mut h, Role::Tab, c); look(&mut h, &format!("performance-{c}")); }
        h.state_mut().screen = Screen::Settings;
        h.run_steps(3);
        for c in ["Game", "Controls", "Interface", "Audio", "Accounts", "Privacy", "Storage", "Updates", "Diagnostics"] { click(&mut h, Role::Tab, c); look(&mut h, &format!("settings-{c}")); }
        h.state_mut().screen = Screen::Downloads;
        look(&mut h, "downloads-empty");
        let d = northstar_core::crash::explain("java.lang.OutOfMemoryError: Java heap space\n\tat a.b.C.d(C.java:1)\n\tat a.b.C.e(C.java:2)\n", 1);
        h.state_mut().crash = Some((id, d));
        h.state_mut().screen = Screen::Crash;
        look(&mut h, "crash");
        // Menus and dialogs opened from the profile menu.
        h.state_mut().screen = Screen::Library;
        h.run_steps(3);
        for item in ["Start in Safe Mode", "Rename", "Duplicate", "Export", "Back up", "Delete"] {
            h.get_all_by_label("More actions for Quiet valley").next().unwrap().click();
            h.run_steps(4);
            if item == "Duplicate" { shot(&mut h, &format!("{tag}-menu")); }
            click(&mut h, Role::Button, item);
            look(&mut h, &format!("dialog-{item}"));
            h.key_press(egui::Key::Escape);
            h.run_steps(3);
            assert!(h.state().dialog.is_none());
        }
        // A running game with the monitor.
        h.state_mut().running.insert(id, Monitor { memory: 2100, cpu: 14.0, since: northstar_core::paths::now_unix(), history: (0..60).map(|i| 1500 + (i % 9) * 80).collect(), ..Default::default() });
        h.state_mut().open_profile(id, Tab::Overview);
        look(&mut h, "running");
        assert!(h.state().content.contains_key(&id) && h.state().items(id).iter().any(|i| i.kind == ContentKind::ResourcePack));
    }
}
/// No control may be cut off by the side of the window.
fn in_bounds(h: &Ui, at: &str) {
    let w = h.ctx.content_rect().width();
    let bad: Vec<_> = h.root().children_recursive().filter(|n| matches!(n.accesskit_node().role(), Role::Button | Role::TextInput | Role::ComboBox | Role::CheckBox | Role::Slider | Role::Switch | Role::Tab)).map(|n| (format!("{:?} {:?}", n.accesskit_node().role(), n.accesskit_node().label()), n.rect())).filter(|(_, r)| r.right() > w + 1.0 || r.left() < -1.0).collect();
    assert!(bad.is_empty(), "{at}: outside the window ({w}): {bad:#?}");
}

/// Uses the real Mojang and Modrinth services and existing data. Run it by hand:
/// `NORTHSTAR_LIVE_DATA=<data folder> cargo test -p northstar --test ui -- --ignored live`
#[test]
#[ignore = "needs the internet and a prepared data folder"]
fn live_services() {
    let _turn = turn();
    let paths = northstar_core::paths::Paths::at(std::env::var("NORTHSTAR_LIVE_DATA").unwrap().into()).unwrap();
    let id = profile::load_all(&paths).0.iter().find(|p| northstar_core::content::list(&paths, p).is_ok_and(|v| v.iter().any(|i| i.project_id().is_some()))).expect("a profile with mods from Modrinth").id;
    let s = Settings { selected_profile: Some(id), ..Default::default() };
    let privacy = Arc::new(RwLock::new(s.privacy.clone()));
    let (be, rx) = Backend::new(paths, Http::new(privacy.clone()), privacy, Arc::new(MemorySecrets::default()));
    let mut h: Ui = Harness::builder().with_size([1180.0, 760.0]).with_max_steps(40).wgpu().build_eframe(move |cc| App::new(&cc.egui_ctx, be, rx, s, None));
    loaded(&mut h, id);
    h.state_mut().go(Screen::Discover);
    wait_for(&mut h, "results on Modrinth");
    wait(&mut h, "project images", |h| h.state().images.values().filter(|i| i.is_some()).count() >= 5);
    shot(&mut h, "live-discover");
    h.query_all_by_label_contains(" by ").nth(1).unwrap().click();
    h.run_steps(3);
    wait_for(&mut h, "Minecraft ");
    wait_for(&mut h, "Licence");
    shot(&mut h, "live-project");
    h.state_mut().open_profile(id, Tab::Mods);
    h.run_steps(4);
    click(&mut h, Role::Button, "Check for updates");
    wait(&mut h, "update check", |h| h.state().details.updates.is_some());
    assert!(matches!(h.state().details.updates, Some(Ok(_))));
    shot(&mut h, "live-mods");
    h.state_mut().open_profile(id, Tab::Config);
    wait(&mut h, "configs", |h| h.state().details.configs.is_some());
    shot(&mut h, "live-configs");
    h.state_mut().open_profile(id, Tab::Overview);
    wait_for(&mut h, "is ready");
    shot(&mut h, "live-overview");
    h.state_mut().open_profile(id, Tab::Logs);
    wait(&mut h, "log text", |h| matches!(h.state().details.log, Some((_, Some(Ok(_))))));
    shot(&mut h, "live-logs");
}

/// Give a control the focus with the Tab key alone.
fn tab_to(h: &mut Ui, label: &str) {
    for _ in 0..120 { if h.query_by_label(label).is_some_and(|n| n.is_focused()) { return; } h.key_press(egui::Key::Tab); h.run_steps(2); }
    panic!("Tab never reached {label}");
}

#[test]
fn selections_survive_searches_and_install_or_delete_together() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = { let p = t.paths(); profile::create(&p, &[], new("Empty valley", GAME, LoaderKind::Fabric)).unwrap().id };
    let mut h = start(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), ..Default::default() });
    wait(&mut h, "version list", |h| h.state().manifest.ready().is_some());
    click(&mut h, Role::Tab, "Discover");
    wait_for(&mut h, "57 results");
    // The box selects and does not open the project. It also works with the keyboard alone.
    tab_to(&mut h, "Select Lanternlight");
    h.key_press(egui::Key::Space);
    h.run_steps(3);
    wait_for(&mut h, "1 selected: 1 from Modrinth");
    assert!(h.query_by_label("Review install").is_none());
    // Another search with other results.
    m.on("api.modrinth.com/v2/search", Canned::ok(json!({"hits": [{"project_id": "DDDDDDDD", "slug": "d", "title": "Meadow Sounds", "description": "", "author": "pim", "categories": ["fabric"], "versions": ["1.20.1"], "downloads": 1, "license": "MIT", "project_type": "mod"}], "offset": 0, "limit": 20, "total_hits": 1}).to_string()));
    m.on("api.modrinth.com/v2/project/DDDDDDDD/version", Canned::ok("[]"));
    h.get_by_label("Search the catalogue").focus();
    h.run_steps(2);
    h.get_by_label("Search the catalogue").type_text("meadow");
    wait_for(&mut h, "1 results");
    assert!(h.query_by_label("Select Lanternlight").is_none());
    click(&mut h, Role::CheckBox, "Select Meadow Sounds");
    wait_for(&mut h, "2 selected: 2 from Modrinth");
    // And another source, with a cleared search.
    h.get_by_label("Search the catalogue").focus();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.key_press(egui::Key::Backspace);
    h.run_steps(3);
    click(&mut h, Role::Button, "OneClient Curated");
    wait_for(&mut h, "Lanternlight by mirelle");
    click(&mut h, Role::Button, "Select all visible");
    // Lanternlight was ticked before, Quickstack and Side Notes are new, and Motion Blur would bring OneClient's menu.
    wait_for(&mut h, "4 selected: 2 from Modrinth, 2 from OneClient Curated");
    assert!(!h.state().discover.picked.iter().any(|x| x.choice.title == "Motion Blur"));
    shot(&mut h, "16-selection");
    named(&h, "selection");
    click(&mut h, Role::Button, "Download selected");
    wait_for(&mut h, "Required by Lanternlight");
    shot(&mut h, "17-batch-review");
    assert!(h.query_all_by_label_contains("Meadow Sounds (from Modrinth):").next().is_some() && h.query_all_by_label_contains("Side Notes (from OneClient Curated):").next().is_some());
    assert!(h.query_by_label("Selected in OneClient Curated").is_some());
    shot(&mut h, "17-batch-review");
    named(&h, "batch review");
    assert_eq!(m.hits("cdn.modrinth.com"), 0);
    h.query_all_by_label_contains("Install (").next().unwrap().click();
    h.run_steps(3);
    wait(&mut h, "three mods", move |h| h.state().items(id).len() == 3);
    wait_for(&mut h, "Quickstack: Installed");
    shot(&mut h, "18-batch-done");
    assert!(h.state().discover.picked.is_empty(), "a finished batch is no longer selected");

    h.state_mut().open_profile(id, Tab::Mods);
    h.run_steps(4);
    click(&mut h, Role::CheckBox, "Select Quickstack");
    h.get_by_label("Filter this list").focus();
    h.run_steps(2);
    h.get_by_label("Filter this list").type_text("lantern");
    h.run_steps(4);
    click(&mut h, Role::Button, "Select all visible");
    wait_for(&mut h, "2 selected");
    shot(&mut h, "19-installed-selection");
    named(&h, "installed selection");
    click(&mut h, Role::Button, "Delete selected");
    wait_for(&mut h, "Delete 2 selected items?");
    assert!(h.query_by_label("• Quickstack 2.1.0").is_some() && h.query_by_label("• Lanternlight 2.1.0").is_some());
    shot(&mut h, "20-delete-selected");
    assert_eq!(h.state().items(id).len(), 3, "nothing happens before the answer");
    let b = h.query_all_by_role_and_label(Role::Button, "Delete selected").last().unwrap();
    b.click();
    h.run_steps(3);
    wait(&mut h, "one mod left", move |h| h.state().items(id).len() == 1);
    assert!(h.state().items(id)[0].title == "Driftwood Core");
}

/// The real access service behind the mock server, with a mailbox in memory.
#[derive(Clone, Default)]
struct Mailbox(Arc<std::sync::Mutex<Vec<northstar_access::mail::Mail>>>);
impl northstar_access::mail::Mailer for Mailbox {
    fn kind(&self) -> &'static str { "smtp" }
    fn send(&self, m: &northstar_access::mail::Mail) -> Result<(), String> { self.0.lock().unwrap().push(m.clone()); Ok(()) }
}
impl Mailbox { fn after(&self, to: &str, mark: &str) -> String { self.0.lock().unwrap().iter().rev().find(|m| m.to == to).and_then(|m| m.text.split(mark).nth(1).map(str::to_owned)).unwrap_or_else(|| panic!("no mail to {to}")) } }

#[test]
fn an_address_is_confirmed_corrected_and_approved() {
    let _turn = turn();
    let (t, m, mail) = (Temp::new(), mock(), Mailbox::default());
    let cfg = northstar_access::config::Config { bind: String::new(), public_url: "https://access.example.org".into(), data: t.0.join("service"), from: "northstar@example.org".into(), admin: "admin@example.org".into(), delivery: northstar_access::config::Delivery::Preview, trust_proxy: false };
    let service = Arc::new(northstar_access::Service::new(cfg, Box::new(mail.clone()), Box::new(northstar_core::paths::now_unix)).unwrap());
    let ask = |s: &northstar_access::Service, path: &str, body: &str| { let r = s.handle(&northstar_access::Request { method: "POST", path, body: body.as_bytes(), ip: "192.0.2.1", cookie: None, origin: None }); Canned::status(r.status, r.body) };
    for p in ["/api/request", "/api/verify", "/api/status", "/api/forget"] { let s = service.clone(); m.on_fn(&format!("access.example.org{p}"), move |b| ask(&s, p, b)); }
    let id = profile::create(&t.paths(), &[], new("Quiet valley", GAME, LoaderKind::Vanilla)).unwrap().id;
    let secrets = Arc::new(MemorySecrets::default());
    let open = |h: &mut Ui| { wait(h, "version list", |h| h.state().manifest.ready().is_some()); click(h, Role::Tab, "Settings"); click(h, Role::Tab, "Accounts"); h.get_by_label("Launcher access (optional)").scroll_to_me(); h.run_steps(20); };
    let mut h = start_with(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), ..Default::default() }, |h| h.with_access("https://access.example.org"), secrets.clone());
    open(&mut h);
    assert_eq!(m.hits("access.example.org"), 0, "nothing is contacted before a button is pressed");
    h.get_by_label("Email address").focus();
    h.run_steps(2);
    h.get_by_label("Email address").type_text("wern@example.org");
    h.run_steps(3);
    click(&mut h, Role::Button, "Send code");
    wait_for(&mut h, "a code arrives within a few minutes");
    shot(&mut h, "21-access-code");
    named(&h, "access code");
    click(&mut h, Role::Button, "Correct the address");
    h.get_by_label("Email address").focus();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(2);
    h.get_by_label("Email address").type_text("wren@example.org");
    h.run_steps(3);
    click(&mut h, Role::Button, "Send code");
    wait_for(&mut h, "If wren@example.org can receive mail");
    let code = mail.after("wren@example.org", "Your code is ")[..6].to_owned();
    h.get_by_label("Code").focus();
    h.run_steps(2);
    h.get_by_label("Code").type_text(if code == "000000" { "111111" } else { "000000" });
    h.run_steps(3);
    click(&mut h, Role::Button, "Confirm address");
    wait_for(&mut h, "This code is not right");
    h.get_by_label("Code").focus();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(2);
    h.get_by_label("Code").type_text(&code);
    h.run_steps(3);
    click(&mut h, Role::Button, "Confirm address");
    wait_for(&mut h, "An administrator still has to decide");
    shot(&mut h, "22-access-pending");
    let link = mail.after("admin@example.org", "/review#").lines().next().unwrap().to_owned();
    assert_eq!(ask(&service, "/api/decide", &json!({"token": link, "approve": true}).to_string()).status, 200);
    drop(h);

    // After a restart the confirmation is still there.
    let mut h = start_with(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), ..Default::default() }, |h| h.with_access("https://access.example.org"), secrets.clone());
    open(&mut h);
    wait_for(&mut h, "Pending");
    click(&mut h, Role::Button, "Check status");
    wait_for(&mut h, "The project approved your request.");
    shot(&mut h, "23-access-approved");
    // Approval is no Minecraft account: playing still asks for the Microsoft sign-in.
    h.state_mut().launch(id);
    h.run_steps(4);
    assert!(h.query_by_role_and_label(Role::Button, "Sign in with Microsoft").is_some() || h.query_all_by_label_contains("sign in").next().is_some());
    assert!(h.state().accounts.current().is_none() && h.state().jobs.is_empty(), "no game was started");
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    click(&mut h, Role::Button, "Delete my address");
    wait(&mut h, "the empty form", |h| h.query_by_label("Email address").is_some());
    assert!(northstar_core::access::load(&*secrets).is_none());
    assert!(!std::fs::read_to_string(t.0.join("service/access.json")).unwrap().contains("wren@"));
    // Switched off: the form is gone.
    h.state_mut().settings.privacy.access = false;
    h.run_steps(4);
    assert!(h.query_by_label("Email address").is_none());
    for f in walk(&t.0) { if f.extension().is_some_and(|e| e == "json" || e == "log" || e == "txt") { let s = std::fs::read_to_string(&f).unwrap_or_default(); assert!(!s.contains("wren@example.org") && !s.contains(&code), "{}", f.display()); } }
}
fn walk(d: &std::path::Path) -> Vec<std::path::PathBuf> { std::fs::read_dir(d).unwrap().flatten().flat_map(|e| if e.path().is_dir() { walk(&e.path()) } else { vec![e.path()] }).collect() }

#[test]
fn changes_wait_while_the_game_runs_and_apply_when_it_closes() {
    use std::os::windows::process::CommandExt;
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    let (p, paths) = (profile::load_all(&t.paths()).0.into_iter().find(|p| p.id == id).unwrap(), t.paths());
    // A stand-in for the game: a quiet program with Java's file name, registered as the launcher does it.
    let exe = t.0.join("java.exe");
    std::fs::copy(std::path::Path::new(&std::env::var("SystemRoot").unwrap()).join("System32/ping.exe"), &exe).unwrap();
    let mut game = std::process::Command::new(&exe).args(["-n", "120", "127.0.0.1"]).stdout(std::process::Stdio::null()).creation_flags(0x0800_0000).spawn().unwrap();
    let created = northstar_core::sys::sample_process(game.id()).unwrap().created;
    std::fs::write(paths.profile(id).join("running.json"), json!({"pid": game.id(), "created": created}).to_string()).unwrap();
    assert_eq!(northstar_core::launch::running_pid(&paths, id), Some(game.id()));

    let mut h = start(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), ..Default::default() });
    loaded(&mut h, id);
    h.state_mut().open_profile(id, Tab::Mods);
    h.run_steps(6);
    click(&mut h, Role::CheckBox, "Select Lanternlight");
    click(&mut h, Role::Button, "Delete selected");
    wait_for(&mut h, "Queue removal");
    shot(&mut h, "30-queue-removal");
    named(&h, "queue removal");
    click(&mut h, Role::Button, "Queue removal");
    wait_for(&mut h, "1 pending change");
    let jar = p.game_dir(&paths).join("mods/lantern.jar");
    assert!(jar.is_file(), "the file stays while the game has it open");
    // Add one too.
    click(&mut h, Role::Tab, "Discover");
    wait_for(&mut h, "57 results");
    click(&mut h, Role::CheckBox, "Select Quickstack");
    click(&mut h, Role::CheckBox, "Select Lanternlight");
    click(&mut h, Role::Button, "Download selected");
    wait_for(&mut h, "Minecraft is running.");
    shot(&mut h, "31-download-for-restart");
    h.query_all_by_label_contains("Download for restart (").next().unwrap().click();
    h.run_steps(3);
    let pp = paths.clone(); let q = p.clone();
    wait(&mut h, "queued downloads", move |_| northstar_core::pending::load(&pp, &q).is_ok_and(|q| !q.add.is_empty()));
    h.state_mut().open_profile(id, Tab::Mods);
    h.run_steps(6);
    wait_for(&mut h, "Applied after Minecraft closes");
    h.state().be.set_place(id, Some(northstar_core::launch::Place::World("Saturday".into())));
    h.run_steps(4);
    assert!(h.query_by_label_contains("goes back to your world").is_some());
    // The stand-in has no window that could be closed. That is said, and the game is left alone.
    click(&mut h, Role::Button, "Restart Minecraft now");
    wait_for(&mut h, "Windows could not ask the game to close");
    assert!(game.try_wait().unwrap().is_none());
    // As the in-game button does it.
    h.state().be.plan_restart(id).unwrap();
    shot(&mut h, "32-pending");
    named(&h, "pending");
    assert!(jar.is_file() && !p.game_dir(&paths).join("mods/aaaaaaaa-2.1.0.jar").exists());
    // The game closes.
    game.kill().unwrap();
    game.wait().unwrap();
    let new = p.game_dir(&paths).join("mods/aaaaaaaa-2.1.0.jar");
    wait(&mut h, "applied changes", move |_| new.is_file());
    wait(&mut h, "an empty queue", |h| h.query_by_label("Cancel all pending changes").is_none());
    assert!(!jar.exists());
    wait(&mut h, "the next start", |h| h.state().jobs.iter().any(|j| j.title.starts_with("Launch ")));
    shot(&mut h, "33-applied");
    // The switch is there, and says why it can't be used with this version.
    h.state_mut().open_profile(id, Tab::Settings);
    h.run_steps(4);
    h.get_by_role_and_label(Role::CheckBox, "NorthstarClient menu background");
    h.get_by_role_and_label(Role::CheckBox, "See the stars");
    h.get_by_role_and_label(Role::CheckBox, "In-game mod screen").scroll_to_me();
    h.run_steps(20);
    shot(&mut h, "34-companion-switch");
    named(&h, "companion switch");
}
#[test]
fn the_far_view_brings_its_memory() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    let now = || profile::load_all(&t.paths()).0.into_iter().find(|p| p.id == id).unwrap();
    let mut p = now();
    (p.game_version, p.memory_mb) = ("1.21.11".into(), 2048);
    profile::save(&t.paths(), &p).unwrap();
    let mut h = start(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), ..Default::default() });
    loaded(&mut h, id);
    h.state_mut().open_profile(id, Tab::Settings);
    h.run_steps(4);
    h.get_by_role_and_label(Role::CheckBox, "See the stars").scroll_to_me();
    h.run_steps(20);
    let most = northstar_core::settings::max_memory_mb(northstar_core::sys::total_memory_mb());
    let want = northstar_core::companion::FAR_MB.min(most);
    if want == northstar_core::companion::FAR_MB { assert!(h.query_by_label_contains("raises the memory limit").is_some()); }
    assert!(h.query_by_label_contains("Needs See the stars").is_some());
    click(&mut h, Role::CheckBox, "See the stars");
    h.run_steps(4);
    assert!(h.query_by_label_contains("Needs See the stars").is_none());
    click(&mut h, Role::CheckBox, "Keep visited land in view");
    h.run_steps(4);
    click(&mut h, Role::CheckBox, "Practice times");
    h.run_steps(4);
    shot(&mut h, "35-see-the-stars");
    named(&h, "see the stars");
    assert!(!now().stars && now().practice, "nothing is saved yet, and the practice times are on from the start");
    click(&mut h, Role::Button, "Save changes");
    wait(&mut h, "the saved profile", |_| now().stars && now().keep_land && !now().practice);
    assert_eq!(now().memory_mb, want.max(2048));
}
#[test]
fn a_broken_profile_is_rescued() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    let (p, paths) = (profile::load_all(&t.paths()).0.into_iter().find(|p| p.id == id).unwrap(), t.paths());
    let mods = p.game_dir(&paths).join("mods");
    std::fs::create_dir_all(p.game_dir(&paths).join("saves/World")).unwrap();
    // An update that broke the game.
    northstar_core::restore::create(&paths, &p, "Update Lanternlight").unwrap();
    std::fs::remove_file(mods.join("lantern.jar")).unwrap();
    std::fs::write(mods.join("lantern-3.jar"), jar("lantern", "Lanternlight", "3.0.0")).unwrap();
    std::fs::write(mods.join("extra.jar"), jar("extra", "Extra sounds", "1.0")).unwrap();
    northstar_core::restore::after_exit(&paths, &p, &northstar_core::launch::Exit { code: 1, seconds: 4, crash_report: None }, false).unwrap();

    let mut h = start(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), msa_client_id: "01234567-89ab-cdef-0123-456789abcdef".into(), ..Default::default() });
    loaded(&mut h, id);
    wait_for(&mut h, "The last start failed");
    shot(&mut h, "40-failed-library");
    named(&h, "failed start");
    h.state_mut().crash = Some((id, northstar_core::crash::explain("MixinApplyError: lantern.mixins.json", 1)));
    h.state_mut().screen = Screen::Crash;
    h.run_steps(4);
    wait_for(&mut h, "Lanternlight: 3.0.0 back to 2.1.0");
    shot(&mut h, "41-crash-go-back");
    named(&h, "crash with a way back");
    click(&mut h, Role::Button, "Go back to before “Update Lanternlight”");
    let (a, b) = (mods.join("lantern.jar"), mods.join("extra.jar"));
    wait(&mut h, "the earlier mod list", move |_| a.is_file() && !b.exists());
    wait(&mut h, "no more warning", |h| h.query_by_label("The last start failed").is_none());

    // The points and their explanation.
    h.state_mut().open_profile(id, Tab::Rescue);
    wait_for(&mut h, "2 differences");
    wait_for(&mut h, "Before “Return to an earlier state”");
    shot(&mut h, "42-rescue");
    named(&h, "rescue");
    // The button stays off until the first way back has finished completely.
    wait(&mut h, "Go back can be pressed", |h| h.query_all_by_label_contains("Go back to before Return").next().is_some_and(|n| !n.accesskit_node().is_disabled()));
    h.query_all_by_label_contains("Go back to before Return").next().unwrap().click();
    h.run_steps(5);
    wait_for(&mut h, "Put back Extra sounds 1.0");
    shot(&mut h, "43-go-back");
    named(&h, "go back");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);

    // Safe Mode says what it does to worlds before it starts.
    click(&mut h, Role::Button, "Start in Safe Mode");
    wait_for(&mut h, "modded blocks");
    shot(&mut h, "44-safe-mode");
    named(&h, "safe mode");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);

    // Review: nothing is ticked without a reason, and the original list stays until the player decides.
    click(&mut h, Role::Button, "Review mods");
    wait_for(&mut h, "Tick the mods");
    click(&mut h, Role::CheckBox, "Lanternlight 2.1.0");
    shot(&mut h, "45-review");
    named(&h, "review");
    click(&mut h, Role::Button, "Switch off and start");
    let off = mods.join("lantern.jar.disabled");
    wait(&mut h, "a mod that is off", move |_| off.is_file());
    h.state_mut().open_profile(id, Tab::Rescue);
    wait_for(&mut h, "Keep this mod list?");
    shot(&mut h, "46-keep");
    named(&h, "keep or put back");
    click(&mut h, Role::Button, "Put the original list back");
    let on = mods.join("lantern.jar");
    wait(&mut h, "the original list", move |_| on.is_file());

    // A cheat client is named, can't be allowed, and is switched off on request.
    let f = t.0.join("c.jar");
    zip(&f, &[("fabric.mod.json", br#"{"schemaVersion":1,"id":"helper","version":"1","name":"Helper"}"#), ("dev/zprestige/prestige/Main.class", b"x")]);
    std::fs::copy(&f, mods.join("helper.jar")).unwrap();
    wait(&mut h, "the jobs to finish", |h| h.state().jobs.iter().all(|j| !j.running()));
    h.state_mut().open_profile(id, Tab::Rescue);
    h.run_steps(6);
    click(&mut h, Role::Button, "Check the mods now");
    wait_for(&mut h, "A cheat client is in this profile");
    shot(&mut h, "47-cheat-client");
    named(&h, "cheat client");
    assert!(h.query_by_label("Allow helper.jar").is_none());
    click(&mut h, Role::Button, "Switch off");
    let (x, y) = (mods.join("helper.jar"), mods.join("helper.jar.disabled"));
    wait(&mut h, "the client to be off", move |_| !x.exists() && y.is_file());
    // Adding one by hand is refused with its name.
    let be = h.state().be.clone();
    be.inspect_local(p.clone(), f, ContentKind::Mod);
    wait_for(&mut h, "Prestige Client");
    shot(&mut h, "48-refused");
}

#[test]
fn a_pack_is_checked_before_it_becomes_a_profile() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    let (good, bad) = (jar("aaaaaaaa", "Lanternlight", "2.1.0"), t.0.join("bad.jar"));
    zip(&bad, &[("fabric.mod.json", br#"{"schemaVersion":1,"id":"helper","version":"1","name":"Helper"}"#), ("dev/zprestige/prestige/Main.class", b"x")]);
    let file = |n: &str, b: &[u8], u: &str| json!({"path": format!("mods/{n}.jar"), "hashes": {"sha1": sha1(b), "sha512": sha512(b)}, "downloads": [u], "fileSize": b.len()});
    let idx = json!({"formatVersion": 1, "game": "minecraft", "versionId": "1", "name": "Shared valley", "dependencies": {"minecraft": GAME, "fabric-loader": "0.16.9"}, "files": [file("lantern", &good, "https://cdn.modrinth.com/data/AAAAAAAA/aaaaaaaa.jar"), file("removed", b"old", "https://cdn.modrinth.com/data/ZZZZZZZZ/z.jar"), file("elsewhere", b"x", "https://files.example/x.jar")]}).to_string();
    let own = json!({"format": 1, "settings": {"memory_mb": 3072, "window": [1600, 900], "fullscreen": false, "jvm_args": "-XX:+UseZGC"}, "items": [{"kind": "mod", "title": "Old lamps", "version": "1.4", "path": "mods/removed.jar"}], "active_packs": []}).to_string();
    let pack = t.0.join("valley.mrpack");
    zip(&pack, &[("modrinth.index.json", idx.as_bytes()), ("northstar.profile.json", own.as_bytes()), ("overrides/mods/own.jar", &jar("own", "Own mod", "1.0")), ("overrides/mods/helper.jar", &std::fs::read(&bad).unwrap()), ("overrides/config/a.json", b"{}")]);
    let mut h = start(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), ..Default::default() });
    loaded(&mut h, id);
    let be = h.state().be.clone();
    be.inspect_pack(pack);
    wait_for(&mut h, "Not available, left out");
    shot(&mut h, "50-import-check");
    named(&h, "import check");
    for w in ["Old lamps 1.4", "outside Modrinth", "Prestige Client", "Memory limit 3.00 GB"] { assert!(h.query_all_by_label_contains(w).next().is_some(), "{w}"); }
    // The library behind the dialog has a button of the same name.
    h.run_steps(20);
    h.query_all_by_role_and_label(Role::Button, "Import").last().unwrap().click();
    h.run_steps(4);
    wait(&mut h, "the new profile", |h| h.state().profiles.iter().any(|p| p.name == "Shared valley"));
    let p = h.state().profiles.iter().find(|p| p.name == "Shared valley").unwrap().clone();
    assert_eq!((p.memory_mb, p.window), (3072, (1600, 900)));
    let mut v: Vec<_> = std::fs::read_dir(p.game_dir(&t.paths()).join("mods")).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    assert_eq!(v, ["lantern.jar", "own.jar"]);
}

#[test]
fn an_instance_of_another_launcher_becomes_a_profile() {
    let _turn = turn();
    let (t, m) = (Temp::new(), mock());
    let id = furnish(&t);
    let home = t.0.join("roaming");
    let write = |f: &str, b: &[u8]| { let f = home.join(f); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, b).unwrap(); };
    write("PrismLauncher/instances/a/instance.cfg", b"name=Harbour town\nOverrideMemory=true\nMaxMemAlloc=3072\n");
    write("PrismLauncher/instances/a/mmc-pack.json", json!({"components": [{"uid": "net.minecraft", "version": GAME}, {"uid": "net.fabricmc.fabric-loader", "version": "0.16.9"}]}).to_string().as_bytes());
    write("PrismLauncher/instances/a/minecraft/mods/lantern.jar", &jar("aaaaaaaa", "Lanternlight", "2.1.0"));
    write("PrismLauncher/instances/a/minecraft/options.txt", b"renderDistance:9\n");
    write("PrismLauncher/instances/a/minecraft/saves/Bay/level.dat", &[0; 4_000_000]);
    write("PrismLauncher/instances/b/mmc-pack.json", json!({"components": [{"uid": "net.minecraft", "version": "1.20.1"}, {"uid": "net.neoforged", "version": "47.1.106"}]}).to_string().as_bytes());
    write("PrismLauncher/instances/b/minecraft/options.txt", b"x");
    zip(&home.join("PrismLauncher/instances/a/minecraft/mods/helper.jar"), &[("fabric.mod.json", br#"{"schemaVersion":1,"id":"helper","version":"1","name":"Helper"}"#), ("dev/zprestige/prestige/Main.class", b"x")]);
    let mut h = start(&t, &m, [1180.0, 760.0], Settings { selected_profile: Some(id), ..Default::default() });
    *h.state().be.appdata.lock().unwrap() = Some(home);
    loaded(&mut h, id);
    click(&mut h, Role::Button, "Import");
    wait(&mut h, "the list", |h| h.query_by_role_and_label(Role::CheckBox, "Harbour town from Prism Launcher").is_some());
    click(&mut h, Role::CheckBox, "Harbour town from Prism Launcher");
    h.run_steps(20);
    assert!(h.query_all_by_label_contains("needs NeoForge").next().is_some());
    shot(&mut h, "51-other-launchers");
    named(&h, "other launchers");
    h.query_all_by_role_and_label(Role::Button, "Import").last().unwrap().click();
    h.run_steps(4);
    wait_for(&mut h, "Imported, with some differences");
    h.run_steps(20);
    shot(&mut h, "52-imported");
    named(&h, "imported");
    assert!(h.query_all_by_label_contains("Prestige Client").next().is_some());
    let p = h.state().profiles.iter().find(|p| p.name == "Harbour town").unwrap().clone();
    assert_eq!((p.memory_mb, p.loader.version.as_str()), (3072, "0.16.9"));
    let g = p.game_dir(&t.paths());
    assert!(g.join("mods/lantern.jar").is_file() && !g.join("mods/helper.jar").exists() && g.join("saves/Bay/level.dat").is_file());
    assert_eq!(std::fs::read_to_string(g.join("options.txt")).unwrap(), "renderDistance:9\n");
    click(&mut h, Role::Button, "OK");
}