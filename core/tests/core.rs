mod common;
use common::*;
use northstar_core::archive::{self, Kind, Limits};
use northstar_core::content::{self, ContentKind, Source};
use northstar_core::jobs::{Cancel, JobCtx};
use northstar_core::loaders::{Loader, LoaderKind};
use northstar_core::modrinth::{self, Catalogue, Project, Reason, Request, Target, Version};
use northstar_core::mojang::{self, Env, Manifest, VersionJson, VersionKind};
use northstar_core::net::{Expect, Service};
use northstar_core::paths::{self, Paths, check_file_name, join_inside, safe_relative};
use northstar_core::profile::{self, NewProfile, Profile};
use northstar_core::settings::Settings;
use northstar_core::sys::{MemorySecrets, SecretStore};
use northstar_core::{Error, account, install, options, pack};
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn new(name: &str, game: &str, kind: LoaderKind) -> NewProfile {
    NewProfile { name: name.into(), game_version: game.into(), snapshot: false, loader: Loader { kind, version: if kind == LoaderKind::Vanilla { String::new() } else { "0.16.0".into() } }, custom_dir: None, memory_mb: 2048, jvm_args: String::new(), window: (1280, 720), fullscreen: false }
}
fn make(p: &Paths, all: &[Profile], name: &str, kind: LoaderKind) -> Profile { profile::create(p, all, new(name, "1.21.1", kind)).unwrap() }

// ---------- version metadata ----------

#[test]
fn manifest_drops_unsafe_entries() {
    let h = "a".repeat(40);
    let v = |id: &str, t: &str, url: &str, sha: &str| json!({"id": id, "type": t, "url": url, "sha1": sha, "releaseTime": "2026-01-01T00:00:00+00:00", "time": ""});
    let good = "https://piston-meta.mojang.com/v1/packages/x/y.json";
    let m = Manifest::parse(json!({"latest": {"release": "26.4", "snapshot": "x"}, "versions": [
        v("26.4", "release", good, &h), v("26w50a", "snapshot", good, &h), v("b1.7", "old_beta", good, &h), v("new-kind", "april_fools", good, &h),
        v("..\\evil", "release", good, &h), v("1.0", "release", "https://evil.example/x.json", &h), v("1.1", "release", good, "nothex"),
    ]}).to_string().as_bytes()).unwrap();
    assert_eq!(m.listed(false).map(|v| v.id.as_str()).collect::<Vec<_>>(), ["26.4"]);
    assert_eq!(m.listed(true).map(|v| v.id.as_str()).collect::<Vec<_>>(), ["26.4", "26w50a"]);
    assert_eq!(m.find("new-kind").unwrap().kind, VersionKind::Other);
    assert!(Manifest::parse(b"{\"latest\":{\"release\":\"\",\"snapshot\":\"\"},\"versions\":[]}").is_err());
    assert!(Manifest::parse(b"<html>").is_err());
}

#[test]
fn rules_arguments_and_library_selection() {
    let sha = "b".repeat(40);
    let art = |p: &str| json!({"artifact": {"path": p, "sha1": sha, "size": 1, "url": format!("https://libraries.minecraft.net/{p}")}});
    let v = VersionJson::parse(json!({
        "id": "26.4", "type": "release", "mainClass": "net.minecraft.client.main.Main",
        "downloads": {"client": {"sha1": sha, "size": 1, "url": "https://piston-data.mojang.com/c.jar"}},
        "assetIndex": {"id": "1", "sha1": sha, "size": 1, "url": "https://piston-meta.mojang.com/a.json"},
        "arguments": {"game": ["--x", {"rules": [{"action": "allow", "features": {"is_demo_user": true}}], "value": "--demo"}],
            "jvm": [{"rules": [{"action": "allow", "os": {"name": "osx"}}], "value": ["-XstartOnFirstThread"]}, {"rules": [{"action": "allow", "os": {"name": "windows", "versionRange": {"min": "10.0.17134"}}}], "value": ["-XX:+UseZGC"]}, {"rules": [{"action": "allow", "os": {"name": "windows", "versionRange": {"max": "10.0.17134"}}}], "value": "-XX:+UseG1GC"}]},
        "libraries": [
            {"name": "org.ow2.asm:asm:9.0", "downloads": art("org/ow2/asm/asm/9.0/asm-9.0.jar")},
            {"name": "mac:only:1", "downloads": art("mac/only/1/only-1.jar"), "rules": [{"action": "allow", "os": {"name": "osx"}}]},
            {"name": "org.lwjgl:lwjgl:3:natives-windows", "downloads": art("l/w.jar"), "rules": [{"action": "allow", "os": {"name": "windows"}}]},
            {"name": "org.lwjgl:lwjgl:3:natives-windows-arm64", "downloads": art("l/a.jar"), "rules": [{"action": "allow", "os": {"name": "windows"}}]},
            {"name": "old:natives:1", "natives": {"windows": "natives-windows-${arch}"}, "downloads": {"classifiers": {"natives-windows-64": {"path": "o/n.jar", "sha1": sha, "size": 1, "url": "https://libraries.minecraft.net/o/n.jar"}}}},
        ]}).to_string().as_bytes()).unwrap();
    let env = Env { os_version: "10.0.26300".into(), arch: "x86_64", features: vec![] };
    let a = v.arguments.as_ref().unwrap();
    assert_eq!(mojang::expand(&a.jvm, &env), ["-XX:+UseZGC"]);
    assert_eq!(mojang::expand(&a.game, &env), ["--x"]);
    let loader = VersionJson::parse(json!({"id": "fabric-loader-0.16.0-26.4", "inheritsFrom": "26.4", "type": "release", "mainClass": "net.fabricmc.Knot", "arguments": {"game": [], "jvm": ["-DFabric= x "]},
        "libraries": [{"name": "org.ow2.asm:asm:9.10", "url": "https://maven.fabricmc.net/"}]}).to_string().as_bytes()).unwrap();
    let mut wrong = loader.clone();
    wrong.inherits_from = Some("1.0".into());
    assert!(v.clone().merged_with(wrong).is_err());
    let m = v.merged_with(loader).unwrap();
    assert_eq!(m.main_class, "net.fabricmc.Knot");
    let files = m.library_files(&env).unwrap();
    let rel: Vec<_> = files.iter().map(|f| f.rel.to_string_lossy().replace('\\', "/")).collect();
    assert_eq!(rel, ["org/ow2/asm/asm/9.10/asm-9.10.jar", "l/w.jar", "o/n.jar"], "loader library wins, foreign platforms are skipped");
    assert!(files[2].unpack.is_some());
    assert!(mojang::maven_path("a:..:c").is_err() && mojang::maven_path("nope").is_err());
}

#[test]
fn installs_a_version_from_mocked_servers_and_repairs_it() {
    let (t, m) = (Temp::new(), Mock::start());
    let p = t.paths();
    let (jar, lib, asset) = (b"client".to_vec(), b"library".to_vec(), b"sound".to_vec());
    let idx = json!({"objects": {"minecraft/a.ogg": {"hash": sha1(&asset), "size": asset.len()}}}).to_string().into_bytes();
    let ver = json!({"id": "1.21.1", "type": "release", "mainClass": "net.minecraft.client.main.Main",
        "downloads": {"client": {"sha1": sha1(&jar), "size": jar.len(), "url": "https://piston-data.mojang.com/c.jar"}},
        "assetIndex": {"id": "17", "sha1": sha1(&idx), "size": idx.len(), "url": "https://piston-meta.mojang.com/17.json"},
        "libraries": [], "arguments": {"game": ["--version", "${version_name}"], "jvm": ["-cp", "${classpath}"]}}).to_string().into_bytes();
    m.on("piston-meta.mojang.com/mc/game/version_manifest_v2.json", Canned::ok(json!({"latest": {"release": "1.21.1", "snapshot": "1.21.1"}, "versions": [{"id": "1.21.1", "type": "release", "url": "https://piston-meta.mojang.com/v.json", "sha1": sha1(&ver), "releaseTime": ""}]}).to_string()));
    m.on("piston-meta.mojang.com/v.json", Canned::ok(ver));
    m.on("piston-data.mojang.com/c.jar", Canned::ok(jar));
    m.on("piston-meta.mojang.com/17.json", Canned::ok(idx));
    let h = sha1(&asset);
    m.on(&format!("resources.download.minecraft.net/{}/{h}", &h[..2]), Canned::ok(asset));
    m.on("meta.fabricmc.net/v2/versions/loader/1.21.1/0.16.0/profile/json", Canned::ok(json!({"id": "fabric", "inheritsFrom": "1.21.1", "mainClass": "Knot", "libraries": [{"name": "net.fabricmc:fabric-loader:0.16.0", "url": "https://maven.fabricmc.net/"}]}).to_string()));
    let lp = "maven.fabricmc.net/net/fabricmc/fabric-loader/0.16.0/fabric-loader-0.16.0.jar";
    m.on(lp, Canned::ok(lib.clone()));
    m.on(&format!("{lp}.sha1"), Canned::ok(sha1(&lib)));
    let loader = Loader { kind: LoaderKind::Fabric, version: "0.16.0".into() };
    let i = install::install(&m.http(), &p, "1.21.1", &loader, 4, false, &JobCtx::default()).unwrap();
    assert_eq!((i.version.main_class.as_str(), i.libs.len()), ("Knot", 1));
    assert_eq!(fs::read(&i.client_jar).unwrap(), b"client");
    assert_eq!(fs::read_dir(p.staging()).unwrap().count(), 0, "staging is cleaned up");

    // Same size, wrong content: program files are re-verified on every launch.
    fs::write(&i.client_jar, b"CLIENT").unwrap();
    install::install(&m.http(), &p, "1.21.1", &loader, 4, false, &JobCtx::default()).unwrap();
    assert_eq!(fs::read(&i.client_jar).unwrap(), b"client");

    // With everything on disk, no server is needed any more.
    m.routes.lock().unwrap().log.clear();
    install::install(&m.http(), &p, "1.21.1", &loader, 4, false, &JobCtx::default()).unwrap();
    assert_eq!(m.hits(""), 0);
}

// ---------- downloads ----------

/// A release file as tools/site.ps1 writes it, signed with a made-up key.
fn release(key: u8, version: &str, url: &str, zip: &[u8]) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use ed25519_dalek::{Signer, SigningKey};
    let r = northstar_core::updates::Release { version: version.into(), notes: "Fixes".into(), file_name: format!("NorthstarClient-{version}-windows-x64.zip"), url: url.into(), size: zip.len() as u64, sha256: sha256(zip) };
    let payload = serde_json::to_string(&r).unwrap();
    let signature = STANDARD.encode(SigningKey::from_bytes(&[key; 32]).sign(payload.as_bytes()).to_bytes());
    serde_json::to_string(&northstar_core::updates::Envelope { payload, signature }).unwrap()
}
fn sha256(b: &[u8]) -> String { use sha2::Digest; hex::encode(sha2::Sha256::digest(b)) }
#[test]
fn a_launcher_update_is_found_checked_and_saved() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use northstar_core::{error::Error, jobs::JobCtx, net::Http, settings::Privacy, updates};
    let (t, m) = (Temp::new(), Mock::start());
    let key = STANDARD.encode(ed25519_dalek::SigningKey::from_bytes(&[7; 32]).verifying_key().to_bytes());
    let http = |on| Http::with_mock(std::sync::Arc::new(std::sync::RwLock::new(Privacy { update_checks: on, ..Default::default() })), m.base.clone());
    let (h, ctx) = (http(true).with_release_key(&key), JobCtx::default());
    let (feed, zip, at) = ("northstarclient.web.app/release.json", b"the new version".to_vec(), "https://github.com/x/y/releases/download/v9.9.9/a.zip");
    let file = t.paths().root.join("updates").join("NorthstarClient-9.9.9-windows-x64.zip");
    // Switched off, or a build without a key: nothing is asked.
    assert!(updates::check(&http(false).with_release_key(&key), &ctx).is_err() && updates::check(&http(true), &ctx).is_err());
    assert_eq!(m.hits(feed), 0);

    m.on(feed, Canned::ok(release(7, "9.9.9", at, &zip)));
    let r = updates::check(&h, &ctx).unwrap().unwrap();
    assert_eq!((r.version.as_str(), r.notes.as_str()), ("9.9.9", "Fixes"));
    // GitHub hands the download over to its file server. Anywhere else is refused, and so is a changed file.
    let to = |u: &str| Canned { location: Some(u.into()), ..Canned::status(302, "") };
    m.on("github.com/x/y/releases/download/v9.9.9/a.zip", to("https://evil.example/a.zip"));
    assert!(matches!(updates::download(&h, &t.paths(), &r, &ctx), Err(Error::Blocked(_))) && !file.exists());
    m.on("github.com/x/y/releases/download/v9.9.9/a.zip", to("https://release-assets.githubusercontent.com/a?sig=1"));
    m.on("release-assets.githubusercontent.com/a", Canned::ok(b"the bad version".to_vec()));
    assert!(matches!(updates::download(&h, &t.paths(), &r, &ctx), Err(Error::Integrity(_))) && !file.exists());
    m.on("release-assets.githubusercontent.com/a", Canned::ok(zip.clone()));
    assert_eq!(updates::download(&h, &t.paths(), &r, &ctx).unwrap(), file);
    assert_eq!(std::fs::read(&file).unwrap(), zip);

    // The same version is no news, another key is refused, and a signed file can't send the launcher elsewhere.
    m.on(feed, Canned::ok(release(7, northstar_core::VERSION, at, &zip)));
    assert_eq!(updates::check(&h, &ctx).unwrap(), None);
    m.on(feed, Canned::ok(release(8, "9.9.9", at, &zip)));
    assert!(matches!(updates::check(&h, &ctx), Err(Error::Integrity(_))));
    m.on(feed, Canned::ok(release(7, "9.9.9", "https://evil.example/a.zip", &zip)));
    assert!(matches!(updates::check(&h, &ctx), Err(Error::Blocked(_))));
}
/// What players get has to be able to find the next version.
#[test]
fn this_build_looks_for_updates() {
    let h = northstar_core::net::Http::new(Default::default());
    assert!(northstar_core::updates::configured(&h));
    assert!(matches!(northstar_core::updates::open(release(7, "9.9.9", "https://github.com/a.zip", b"z").as_bytes(), h.release_key().unwrap()), Err(northstar_core::error::Error::Integrity(_))));
}
#[test]
fn corrupt_truncated_and_redirected_downloads() {
    let (t, m) = (Temp::new(), Mock::start());
    let dest = t.0.join("out/file.jar");
    let data = vec![7u8; 5000];
    let get = |url: &str, e: &Expect| m.http().download(Service::Modrinth, url, &dest, &t.0.join("st"), e, &JobCtx::default());
    let good = Expect { size: Some(5000), sha512: Some(sha512(&data)), ..Default::default() };
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::write(&dest, "previous").unwrap();

    m.on("cdn.modrinth.com/a.jar", Canned::ok(vec![8u8; 5000]));
    assert!(matches!(get("https://cdn.modrinth.com/a.jar", &good), Err(Error::Integrity(_))));
    m.on("cdn.modrinth.com/a.jar", Canned { truncate: true, ..Canned::ok(data.clone()) });
    assert!(get("https://cdn.modrinth.com/a.jar", &good).is_err());
    m.on("cdn.modrinth.com/r.jar", Canned { location: Some("https://evil.example/a.jar".into()), ..Canned::status(302, "") });
    assert!(matches!(get("https://cdn.modrinth.com/r.jar", &good), Err(Error::Blocked(_))));
    assert_eq!(fs::read(&dest).unwrap(), b"previous", "a failed download never touches the old file");
    assert_eq!(fs::read_dir(t.0.join("st")).unwrap().count(), 0, "no partial files are left");
    assert_eq!(m.hits("evil"), 0);

    let mut n = 0;
    let d = data.clone();
    m.on_fn("cdn.modrinth.com/flaky.jar", move |_| { n += 1; if n < 3 { Canned::status(503, "") } else { Canned::ok(d.clone()) } });
    get("https://cdn.modrinth.com/flaky.jar", &good).unwrap();
    assert_eq!(fs::read(&dest).unwrap(), data);
}

#[test]
fn download_cancellation_is_quick_and_clean() {
    let (t, m) = (Temp::new(), Mock::start());
    m.on("cdn.modrinth.com/big.jar", Canned { slow: true, ..Canned::ok(vec![1u8; 4 << 20]) });
    let ctx = Arc::new(JobCtx::default());
    let (c2, http, st, dest) = (ctx.clone(), m.http(), t.0.join("st"), t.0.join("big.jar"));
    let d2 = dest.clone();
    let th = std::thread::spawn(move || http.download(Service::Modrinth, "https://cdn.modrinth.com/big.jar", &d2, &st, &Expect::default(), &c2));
    std::thread::sleep(Duration::from_millis(400));
    let at = Instant::now();
    ctx.cancel.cancel();
    assert_eq!(th.join().unwrap().unwrap_err(), Error::Cancelled);
    assert!(at.elapsed() < Duration::from_secs(2));
    assert!(!dest.exists());
    assert_eq!(fs::read_dir(t.0.join("st")).unwrap().count(), 0);
}

#[test]
fn switched_off_services_are_never_contacted() {
    let m = Mock::start();
    let http = northstar_core::net::Http::with_mock(Arc::new(std::sync::RwLock::new(northstar_core::settings::Privacy::all_off())), m.base.clone());
    for (s, u) in [(Service::Modrinth, "https://api.modrinth.com/v2/search"), (Service::ModrinthImages, "https://cdn.modrinth.com/i.png")] {
        assert!(matches!(http.get_bytes(s, u, 10, &Cancel::default()), Err(Error::Setup(_))));
    }
    assert_eq!(m.hits(""), 0);
}

// ---------- paths and archives ----------

#[test]
fn path_validation() {
    for bad in ["../x", "a/../../x", "/abs", "\\\\srv\\share", "C:\\x", "a/C:/x", "a/b:stream", "con", "a/NUL.txt", "a/trailing. ", "a/b.", "a/\u{0}b", "", "a//b", ".."] {
        assert!(safe_relative(bad).is_err(), "{bad:?} must be refused");
    }
    assert!(safe_relative("mods/a b+1.jar").is_ok() && safe_relative("./config/x/").is_ok());
    assert!(check_file_name("a/b").is_err() && check_file_name("ok.jar").is_ok());
    let t = Temp::new();
    let (base, outside) = (t.0.join("base"), t.0.join("outside"));
    fs::create_dir_all(&base).unwrap();
    fs::create_dir_all(&outside).unwrap();
    // A directory junction needs no administrator rights.
    let ok = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(base.join("link")).arg(&outside).output().unwrap().status.success();
    assert!(ok, "junction for the test could not be created");
    assert!(matches!(join_inside(&base, "link/x.txt"), Err(Error::Blocked(_))));
    assert!(join_inside(&base, "new/dir/x.txt").is_ok());
}

#[test]
fn archives_are_checked_before_and_during_extraction() {
    let t = Temp::new();
    let f = |n: &str| t.0.join(n);
    let fabric: &[u8] = br#"{"schemaVersion":1,"id":"demo","version":"1.0","name":"Demo","depends":{"minecraft":">=1.21"}}"#;
    zip(&f("slip.jar"), &[("fabric.mod.json", fabric), ("../../evil.txt", b"x")]);
    assert!(matches!(archive::inspect(&f("slip.jar"), Kind::Mod, &Limits::pack()), Err(Error::Blocked(_))));
    assert!(archive::extract(&f("slip.jar"), &f("out"), &Limits::pack(), |_| true).is_err());
    assert!(!t.0.join("evil.txt").exists() && !t.0.parent().unwrap().join("evil.txt").exists());
    zip(&f("exe.jar"), &[("fabric.mod.json", fabric), ("bin/Setup.EXE", b"MZ")]);
    assert!(matches!(archive::inspect(&f("exe.jar"), Kind::Mod, &Limits::pack()), Err(Error::Blocked(_))));
    zip(&f("case.jar"), &[("fabric.mod.json", fabric), ("A.txt", b"1"), ("a.txt", b"2")]);
    assert!(archive::inspect(&f("case.jar"), Kind::Mod, &Limits::pack()).is_err());
    fs::write(f("broken.jar"), b"PK\x03\x04 not really").unwrap();
    assert!(matches!(archive::inspect(&f("broken.jar"), Kind::Mod, &Limits::pack()), Err(Error::Invalid(_))));
    zip(&f("bomb.zip"), &[("pack.mcmeta", br#"{"pack":{"pack_format":34,"description":"x"}}"#), ("assets/x", &vec![0u8; 12 << 20])]);
    assert!(matches!(archive::inspect(&f("bomb.zip"), Kind::ResourcePack, &Limits::pack()), Err(Error::Blocked(_))), "12 MB of zeroes compresses suspiciously well");
    let tight = Limits { entries: 10, total: 100, file: 100, ratio: 10 };
    assert!(matches!(archive::extract(&f("bomb.zip"), &f("out2"), &tight, |_| true), Err(Error::Blocked(_))));
    zip(&f("good.jar"), &[("fabric.mod.json", fabric), ("a/B.class", b"x")]);
    let r = archive::inspect(&f("good.jar"), Kind::Mod, &Limits::pack()).unwrap();
    assert_eq!(r.mod_meta.unwrap().minecraft.as_deref(), Some(">=1.21"));
    zip(&f("nested.zip"), &[("Pack/pack.mcmeta", b"{}"), ("Pack/assets/a", b"")]);
    assert!(archive::inspect(&f("nested.zip"), Kind::ResourcePack, &Limits::pack()).unwrap_err().to_string().contains("extra folder"));
}

#[test]
fn pack_format_styles() {
    let m = |v: serde_json::Value| { let m = archive::pack_meta(&json!({ "pack": v })).unwrap(); (m.min_format, m.max_format) };
    assert_eq!(m(json!({"pack_format": 34, "description": "§aHi"})), (34, 34));
    assert_eq!(m(json!({"pack_format": 34, "supported_formats": {"min_inclusive": 34, "max_inclusive": 46}})), (34, 46));
    assert_eq!(m(json!({"pack_format": 15, "supported_formats": [15, 22]})), (15, 22));
    assert_eq!(m(json!({"min_format": [75, 0], "max_format": 80})), (75, 80));
    assert!(archive::pack_meta(&json!({"pack": {}})).is_err());
}

// ---------- profiles and settings ----------

#[test]
fn profiles_stay_isolated() {
    let t = Temp::new();
    let p = t.paths();
    let mut a = make(&p, &[], "One", LoaderKind::Fabric);
    let b = make(&p, &[a.clone()], "one", LoaderKind::Fabric);
    assert_eq!(b.name, "one (2)");
    let fabric: &[u8] = br#"{"schemaVersion":1,"id":"demo","version":"1.0","name":"Demo"}"#;
    zip(&t.0.join("demo.jar"), &[("fabric.mod.json", fabric)]);
    let l = content::inspect_local(&p, &a, &t.0.join("demo.jar"), ContentKind::Mod).unwrap();
    assert!(l.destination.starts_with(a.game_dir(&p)));
    content::install_local(&p, &a, &l).unwrap();
    assert!(content::install_local(&p, &a, &l).is_err(), "the same file is not installed twice");
    options::change(&p, &mut a, &[("renderDistance".into(), Some("9".into()))]).unwrap();
    fs::write(a.game_dir(&p).join("screenshots/s.png"), "x").unwrap();
    assert!(content::list(&p, &b).unwrap().is_empty());
    assert!(options::load(&p, &b).get("renderDistance").is_none());

    let id = content::list(&p, &a).unwrap()[0].id;
    content::set_enabled(&p, &mut a, id, false).unwrap();
    assert!(a.game_dir(&p).join("mods/demo.jar.disabled").is_file());
    let c = profile::duplicate(&p, &[a.clone(), b], &a, "One", false).unwrap();
    assert_eq!(c.name, "One (3)");
    assert_eq!(c.pending_options, a.pending_options);
    assert!(!c.game_dir(&p).join("screenshots/s.png").exists());
    assert!(!content::list(&p, &c).unwrap()[0].enabled);
    let cid = content::list(&p, &c).unwrap()[0].id;
    let mut c = c;
    content::set_enabled(&p, &mut c, cid, true).unwrap();
    assert!(!content::list(&p, &a).unwrap()[0].enabled, "changing the copy leaves the original alone");

    assert!(profile::check_custom_dir(&p, &[a.clone()], &a.game_dir(&p), None).is_err());
    assert!(profile::check_custom_dir(&p, &[], &t.0, None).is_err(), "a parent of the data folder overlaps it");
    assert!(profile::check_custom_dir(&p, &[], std::path::Path::new("C:\\"), None).is_err());
}

#[test]
fn settings_survive_reload_and_damage() {
    let t = Temp::new();
    let p = t.paths();
    let mut s = Settings { text_scale: 1.2, jvm_args: "-XX:+UseZGC".into(), ..Default::default() };
    s.privacy.images = false;
    paths::write_json(&p.settings(), &s).unwrap();
    let (r, w) = paths::read_json_or_recover::<Settings>(&p.settings());
    assert!(r == s && w.is_none());
    fs::write(p.settings(), r#"{"memory_mb": 1, "text_scale": 99, "unknown": 1, "jvm_args": "-javaagent:x"}"#).unwrap();
    let mut r = paths::read_json_or_recover::<Settings>(&p.settings()).0;
    r.sanitize();
    assert!(r.memory_mb == 1024 && r.text_scale == 1.6 && r.jvm_args.is_empty());
    fs::write(p.settings(), "{half").unwrap();
    let (r, w) = paths::read_json_or_recover::<Settings>(&p.settings());
    assert_eq!(r, Settings::default());
    assert!(w.unwrap().contains("damaged"));
    assert!(fs::read_dir(&p.root).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("damaged")));

    // A damaged profile falls back to its backup copy.
    let mut a = make(&p, &[], "A", LoaderKind::Vanilla);
    a.memory_mb = 3000;
    profile::save(&p, &a).unwrap();
    fs::write(a.dir(&p).join("profile.json"), "").unwrap();
    let (all, bad) = profile::load_all(&p);
    assert!(all.len() == 1 && bad.is_empty());
}

#[test]
fn options_edit_backup_and_seed() {
    let t = Temp::new();
    let p = t.paths();
    let mut a = make(&p, &[], "A", LoaderKind::Vanilla);
    options::set_active_packs(&p, &mut a, &["b.zip".into(), "a.zip".into()], &["a.zip".into()]).unwrap();
    assert!(!options::exists(&p, &a));
    options::seed(&p, &mut a, Some(3955)).unwrap();
    let text = fs::read_to_string(a.options_file(&p)).unwrap();
    assert!(text.starts_with("version:3955\n") && text.contains(r#"resourcePacks:["file/b.zip","file/a.zip"]"#) && text.contains(r#"incompatibleResourcePacks:["file/a.zip"]"#));
    fs::write(a.options_file(&p), "version:3955\nresourcePacks:[\"vanilla\",\"fabric\",\"file/a.zip\"]\nlastServer:mc:25565\n").unwrap();
    assert_eq!(options::active_packs(&p, &a), ["a.zip"]);
    options::set_active_packs(&p, &mut a, &["c.zip".into()], &[]).unwrap();
    options::change(&p, &mut a, &[("fov".into(), Some("0.5".into()))]).unwrap();
    let text = fs::read_to_string(a.options_file(&p)).unwrap();
    assert!(text.contains(r#"["vanilla","fabric","file/c.zip"]"#) && text.contains("lastServer:mc:25565") && text.contains("fov:0.5"));
    assert!(fs::read_dir(a.backups(&p)).unwrap().count() >= 2);
    assert!(options::change(&p, &mut a, &[("x".into(), Some("a\nb:c".into()))]).is_err());
    assert!(!text.contains("graphicsPreset"));
    options::change(&p, &mut a, &[("renderDistance".into(), Some("7".into()))]).unwrap();
    assert_eq!(options::load(&p, &a).get("graphicsPreset"), Some("\"custom\""), "otherwise new versions reset the view distance");
    let o = options::Options::parse("key_key.jump:key.keyboard.w\nkey_key.mymod.zoom:key.keyboard.e\n");
    let c = options::key_conflicts(&o);
    assert_eq!(c["key.keyboard.w"], ["Walk forward", "Jump"]);
    assert!(c["key.keyboard.e"].contains(&"key.mymod.zoom".to_string()));
}

// ---------- compatibility and dependencies ----------

#[derive(Default)]
struct Fake { projects: HashMap<String, Project>, versions: Vec<Version> }
impl Fake {
    fn add(mut self, id: &str, versions: &[(&str, &str, &str, &str, serde_json::Value)]) -> Self {
        self.projects.insert(id.into(), Project { id: id.into(), slug: id.into(), title: id.to_uppercase(), project_type: "mod".into(), ..Default::default() });
        for (num, game, loader, channel, deps) in versions {
            self.versions.push(serde_json::from_value(json!({"id": format!("{id}-{num}"), "project_id": id, "name": id, "version_number": num, "game_versions": [game], "loaders": [loader], "version_type": channel, "date_published": num,
                "files": [{"hashes": {"sha1": "", "sha512": "c".repeat(128)}, "url": format!("https://cdn.modrinth.com/data/{id}/versions/{num}/{id}.jar"), "filename": format!("{id}-{num}.jar"), "primary": true, "size": 1}], "dependencies": deps})).unwrap());
        }
        self
    }
}
impl Catalogue for Fake {
    fn project(&self, id: &str) -> northstar_core::Result<Project> { self.projects.get(id).cloned().ok_or(Error::Http { status: 404, host: "x".into() }) }
    fn versions(&self, id: &str, t: &Target) -> northstar_core::Result<Vec<Version>> { Ok(self.versions.iter().filter(|v| v.project_id == id && t.fits(v)).cloned().collect()) }
    fn version(&self, id: &str) -> northstar_core::Result<Version> { self.versions.iter().find(|v| v.id == id).cloned().ok_or(Error::Http { status: 404, host: "x".into() }) }
}
fn dep(id: &str, kind: &str) -> serde_json::Value { json!({"project_id": id, "version_id": null, "file_name": null, "dependency_type": kind}) }
fn req(id: &str) -> Vec<Request> { vec![Request { project: id.into(), version: None }] }

#[test]
fn compatibility_selection() {
    let f = Fake::default().add("a", &[("1", "1.21.1", "fabric", "release", json!([])), ("2", "1.21.1", "fabric", "beta", json!([])), ("3", "1.21.4", "fabric", "release", json!([])), ("4", "1.21.1", "neoforge", "release", json!([])), ("0", "1.21.1", "quilt", "release", json!([]))]);
    let t = |l| Target { kind: ContentKind::Mod, game: "1.21.1".into(), loader: l };
    let pick = |l| { let t = t(l); modrinth::best(&f.versions, &t).map(|v| v.version_number.clone()) };
    assert_eq!(pick(LoaderKind::Fabric).as_deref(), Some("1"), "a stable build beats a newer beta, other loaders and versions are ignored");
    assert_eq!(pick(LoaderKind::Quilt).as_deref(), Some("0"), "a native Quilt build beats a Fabric one");
    assert_eq!(pick(LoaderKind::Vanilla), None);
}

#[test]
fn dependencies_are_explicit() {
    let f = Fake::default()
        .add("a", &[("1", "1.21.1", "fabric", "release", json!([dep("lib", "required"), dep("extra", "optional"), dep("inside", "embedded")]))])
        .add("lib", &[("5", "1.21.1", "fabric", "release", json!([dep("a", "required")]))])
        .add("extra", &[("1", "1.21.1", "fabric", "release", json!([]))])
        .add("needs-old", &[("1", "1.21.1", "fabric", "release", json!([dep("old", "required")]))])
        .add("old", &[("1", "1.20.1", "fabric", "release", json!([]))])
        .add("hater", &[("1", "1.21.1", "fabric", "release", json!([dep("lib", "incompatible"), dep("a", "required")]))]);
    let t = Target { kind: ContentKind::Mod, game: "1.21.1".into(), loader: LoaderKind::Fabric };
    let run = |r: &[Request]| modrinth::resolve(&f, &t, &[], r, &Cancel::default()).unwrap();
    let p = run(&req("a"));
    assert_eq!(p.install.iter().map(|i| i.project.id.as_str()).collect::<Vec<_>>(), ["a", "lib"], "circular requirements end");
    assert_eq!(p.install[1].reason, Reason::RequiredBy("A".into()));
    assert_eq!(p.optional[0].0.id, "extra");
    assert!(p.problems.is_empty());
    assert!(run(&req("needs-old")).problems[0].contains("no version for Fabric on Minecraft 1.21.1"));
    assert!(run(&req("hater")).problems.iter().any(|p| p.contains("does not work together with LIB")));
    assert!(!run(&req("gone")).problems.is_empty());
    let vanilla = Target { loader: LoaderKind::Vanilla, ..t.clone() };
    assert!(modrinth::resolve(&f, &vanilla, &[], &req("a"), &Cancel::default()).unwrap().problems[0].contains("no mod loader"));
}

#[test]
fn plan_install_update_rollback_and_pack_round_trip() {
    let (t, m) = (Temp::new(), Mock::start());
    let p = t.paths();
    let mut a = make(&p, &[], "Mods", LoaderKind::Fabric);
    let jar = |v: &str| { let f = t.0.join(format!("{v}.jar")); zip(&f, &[("fabric.mod.json", format!(r#"{{"id":"a","version":"{v}","name":"A"}}"#).as_bytes())]); fs::read(f).unwrap() };
    let build = |num: &str, bytes: &[u8]| {
        let mut f = Fake::default().add("a", &[(num, "1.21.1", "fabric", "release", json!([]))]);
        f.versions[0].files[0].hashes.sha512 = sha512(bytes);
        f.versions[0].files[0].size = bytes.len() as u64;
        m.on(&format!("cdn.modrinth.com/data/a/versions/{num}/a.jar"), Canned::ok(bytes));
        f
    };
    let target = Target { kind: ContentKind::Mod, game: "1.21.1".into(), loader: LoaderKind::Fabric };
    let mut go = |num: &str| {
        let f = build(num, &jar(num));
        let plan = modrinth::resolve(&f, &target, &content::list(&p, &a).unwrap(), &req("a"), &Cancel::default()).unwrap();
        let r = content::apply_plan(&m.http(), &p, &mut a, &plan, 2, &JobCtx::default());
        (plan, r, a.clone())
    };
    go("1").1.unwrap();
    let (plan, r, a) = go("2");
    r.unwrap();
    assert_eq!(plan.install[0].replaces.as_ref().unwrap().1, "1");
    let l = content::list(&p, &a).unwrap();
    assert!(l.len() == 1 && l[0].version == "2" && matches!(&l[0].source, Source::Modrinth { page, .. } if page == "https://modrinth.com/mod/a"));
    assert!(fs::read_dir(a.backups(&p)).unwrap().flatten().any(|e| e.path().join("a-1.jar").is_file()), "the replaced file is kept");

    // A file that appears in the way makes the update fail and everything is restored.
    let f = build("3", &jar("3"));
    let plan = modrinth::resolve(&f, &target, &l, &req("a"), &Cancel::default()).unwrap();
    fs::write(a.game_dir(&p).join("mods/a-3.jar"), "in the way").unwrap();
    assert!(content::apply_plan(&m.http(), &p, &mut a.clone(), &plan, 2, &JobCtx::default()).is_err());
    assert!(a.game_dir(&p).join("mods/a-2.jar").is_file());
    fs::remove_file(a.game_dir(&p).join("mods/a-3.jar")).unwrap();
    assert_eq!(content::list(&p, &a).unwrap()[0].version, "2");

    fs::write(a.game_dir(&p).join("config/a.json"), "{}").unwrap();
    fs::create_dir_all(a.game_dir(&p).join("saves/World")).unwrap();
    fs::write(a.game_dir(&p).join("saves/World/level.dat"), "w").unwrap();
    let out = t.0.join("x.mrpack");
    pack::export(&p, &a, &out, pack::ExportOptions { options: true, ..Default::default() }, &JobCtx::default()).unwrap();
    let v = pack::inspect(&out).unwrap();
    assert_eq!((v.index.files.len(), v.loader.version.as_str(), v.game.as_str()), (1, "0.16.0", "1.21.1"));
    let b = pack::import(&m.http(), &p, std::slice::from_ref(&a), &v, &pack::ImportOptions { memory_mb: 2048, ..Default::default() }, 2, &JobCtx::default()).unwrap();
    assert_eq!(b.name, "Mods (2)");
    let lb = content::list(&p, &b).unwrap();
    assert!(lb.len() == 1 && lb[0].project_id() == Some("a"));
    assert!(b.game_dir(&p).join("config/a.json").is_file() && !b.game_dir(&p).join("saves").exists());

    let idx = archive::read_text(&out, "modrinth.index.json", 1 << 20).unwrap();
    zip(&t.0.join("evil.mrpack"), &[("modrinth.index.json", idx.replace("mods/a-2.jar", "../../a-2.jar").as_bytes())]);
    assert!(matches!(pack::inspect(&t.0.join("evil.mrpack")), Err(Error::Blocked(_))));
    zip(&t.0.join("host.mrpack"), &[("modrinth.index.json", idx.replace("cdn.modrinth.com", "evil.example").as_bytes())]);
    let v = pack::inspect(&t.0.join("host.mrpack")).unwrap();
    assert!(matches!(pack::import(&m.http(), &p, &[], &v, &pack::ImportOptions { memory_mb: 2048, ..Default::default() }, 2, &JobCtx::default()), Err(Error::Blocked(_))), "another host is never contacted");
}

#[test]
fn search_urls_filter_by_profile() {
    let q = modrinth::Query { from: Default::default(), env: Default::default(), text: "a&b=c".into(), target: Target { kind: ContentKind::Mod, game: "1.21.1".into(), loader: LoaderKind::Quilt }, category: None, sort: Default::default(), only_compatible: true, offset: 20 };
    let u = url::Url::parse(&modrinth::search_url(&q)).unwrap();
    let get = |k: &str| u.query_pairs().find(|p| p.0 == k).unwrap().1.into_owned();
    assert_eq!(get("query"), "a&b=c");
    assert_eq!(get("facets"), r#"[["project_type:mod"],["versions:1.21.1"],["categories:quilt","categories:fabric"]]"#);
}

// ---------- accounts and crashes ----------

const ID: &str = "11111111-2222-3333-4444-555555555555";
fn auth_mock(m: &Mock, owns: bool) {
    m.on("login.microsoftonline.com/consumers/oauth2/v2.0/devicecode", Canned::ok(json!({"device_code": "dc", "user_code": "ABCD", "verification_uri": "https://www.microsoft.com/link", "expires_in": 60, "interval": 1}).to_string()));
    let mut n = 0;
    m.on_fn("login.microsoftonline.com/consumers/oauth2/v2.0/token", move |b| { n += 1; if n == 1 && b.contains("device_code") { Canned::status(400, r#"{"error":"authorization_pending"}"#) } else { Canned::ok(r#"{"access_token":"ms","refresh_token":"refresh-secret"}"#) } });
    m.on("user.auth.xboxlive.com/user/authenticate", Canned::ok(r#"{"Token":"xbl"}"#));
    m.on("xsts.auth.xboxlive.com/xsts/authorize", Canned::ok(r#"{"Token":"xsts","DisplayClaims":{"xui":[{"uhs":"u"}]}}"#));
    m.on("api.minecraftservices.com/authentication/login_with_xbox", Canned::ok(r#"{"access_token":"mc","expires_in":86400}"#));
    m.on("api.minecraftservices.com/entitlements/mcstore", Canned::ok(if owns { r#"{"items":[{"name":"game_minecraft"}]}"# } else { r#"{"items":[]}"# }));
    m.on("api.minecraftservices.com/minecraft/profile", if owns { Canned::ok(format!(r#"{{"id":"{}","name":"Alex"}}"#, ID.replace('-', ""))) } else { Canned::status(404, "{}") });
}

#[test]
fn device_sign_in_and_refresh() {
    let (m, s, ctx) = (Mock::start(), MemorySecrets::default(), JobCtx::default());
    auth_mock(&m, true);
    assert!(matches!(account::begin(&m.http(), ""), Err(Error::Setup(e)) if e.contains("client) ID")));
    assert!(account::begin(&m.http(), "not-a-guid").is_err());
    let d = account::begin(&m.http(), ID).unwrap();
    assert_eq!(d.user_code, "ABCD");
    let (a, session, _) = account::complete(&m.http(), &s, ID, &d, &ctx).unwrap();
    assert_eq!((a.name.as_str(), session.access_token.as_str()), ("Alex", "mc"));
    assert_eq!(s.get(&a.uuid).unwrap().as_deref(), Some("refresh-secret"));
    assert!(!serde_json::to_string(&a).unwrap().contains("secret"), "account metadata holds no secrets");
    account::refresh(&m.http(), &s, ID, &a.uuid, &ctx).unwrap();
    s.delete(&a.uuid).unwrap();
    assert!(matches!(account::refresh(&m.http(), &s, ID, &a.uuid, &ctx), Err(Error::Auth(_))));
}

#[test]
fn sign_in_problems_are_explained() {
    let (m, s, ctx) = (Mock::start(), MemorySecrets::default(), JobCtx::default());
    auth_mock(&m, false);
    let go = || { let d = account::begin(&m.http(), ID).unwrap(); account::complete(&m.http(), &s, ID, &d, &ctx).map(|_| ()).unwrap_err().to_string() };
    assert!(go().contains("does not own"));
    m.on("api.minecraftservices.com/authentication/login_with_xbox", Canned::status(403, "{}"));
    assert!(go().contains("Mojang has to approve"));
    m.on("xsts.auth.xboxlive.com/xsts/authorize", Canned::status(401, r#"{"XErr":2148916233}"#));
    assert!(go().contains("no Xbox profile"));
    m.on("login.microsoftonline.com/consumers/oauth2/v2.0/devicecode", Canned::ok(json!({"device_code": "dc", "user_code": "A", "verification_uri": "https://evil.example/link", "expires_in": 60}).to_string()));
    assert!(matches!(account::begin(&m.http(), ID), Err(Error::Blocked(_))));
}

#[test]
fn crash_explanations_are_redacted() {
    let d = northstar_core::crash::explain("a\n--accessToken supersecret\njava.lang.OutOfMemoryError: Java heap space\n at C:\\Users\\Sam\\x", 1);
    assert_eq!(d.title, "Minecraft ran out of memory");
    assert!(!d.excerpt.contains("supersecret") && !d.excerpt.contains("Sam") && d.excerpt.contains("OutOfMemoryError"));
    assert!(northstar_core::crash::explain("nothing known", 7).summary.contains("code 7"));
}

#[test]
fn loader_versions_are_sorted_and_stable_is_preferred() {
    let j = r#"[{"loader":{"version":"0.20.0-beta.9"}},{"loader":{"version":"0.24.0"}},{"loader":{"version":"0.30.0-beta.2"}},{"loader":{"version":"0.29.2"}},{"loader":{"version":"0.30.0-beta.10"}},{"loader":{"version":"..\\x"}}]"#;
    let v = northstar_core::loaders::parse_versions(j.as_bytes()).unwrap();
    assert_eq!(v.iter().map(|l| l.version.as_str()).collect::<Vec<_>>(), ["0.30.0-beta.10", "0.30.0-beta.2", "0.29.2", "0.24.0", "0.20.0-beta.9"]);
    assert_eq!(northstar_core::loaders::recommended(&v).unwrap().version, "0.29.2");
}

#[test]
fn deleted_profiles_can_be_restored_from_the_recycle_bin() {
    let t = Temp::new();
    let p = t.paths();
    let a = make(&p, &[], "Recycled", LoaderKind::Vanilla);
    let dir = a.dir(&p);
    std::fs::create_dir_all(a.game_dir(&p).join("saves/World")).unwrap();
    std::fs::write(a.game_dir(&p).join("saves/World/level.dat"), b"world").unwrap();
    assert!(matches!(profile::delete(&p, &a).unwrap(), profile::Removed::RecycleBin));
    assert!(!dir.exists());
    // By the folder's unique name: Windows may know the path before it in a long and a short form (RUNNER~1).
    let mine: Vec<_> = trash::os_limited::list().unwrap().into_iter().filter(|i| i.original_path().file_name() == dir.file_name()).collect();
    assert_eq!(mine.len(), 1);
    trash::os_limited::restore_all(mine).unwrap();
    assert_eq!(std::fs::read(a.game_dir(&p).join("saves/World/level.dat")).unwrap(), b"world");
}

#[test]
fn private_files_are_encrypted_and_older_plain_ones_are_converted() {
    use northstar_core::paths::{read_private, write_json, write_private};
    let t = Temp::new();
    let f = t.paths().accounts();
    let v = json!({"name": "Wren_Ashby"});
    let hidden = |f: &std::path::Path| !String::from_utf8_lossy(&std::fs::read(f).unwrap()).contains("Wren_Ashby");
    write_json(&f, &v).unwrap();
    assert!(!hidden(&f));
    assert_eq!(read_private::<serde_json::Value>(&f).unwrap(), v);
    assert!(hidden(&f), "reading an older file encrypts it");
    assert_eq!(read_private::<serde_json::Value>(&f).unwrap(), v);
    write_private(&f, &json!({"name": "Wren_Ashby", "n": 2})).unwrap();
    assert!(hidden(&f) && read_private::<serde_json::Value>(&f).unwrap()["n"] == 2);
    let mut b = std::fs::read(&f).unwrap();
    *b.last_mut().unwrap() ^= 1;
    std::fs::write(&f, b).unwrap();
    assert!(read_private::<serde_json::Value>(&f).is_err(), "a changed file is refused");
}
