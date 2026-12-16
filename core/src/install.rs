//! Brings the game files for a profile onto the disk: version files, libraries and assets.
//! These files are immutable and checksum-verified, so profiles can share them safely.
use crate::error::{Error, Result};
use crate::jobs::{Cancel, JobCtx, parallel};
use crate::loaders::{self, Loader, LoaderKind};
use crate::mojang::{AssetIndex, Env, LibFile, MANIFEST_URL, Manifest, RESOURCES, VersionJson};
use crate::net::{Expect, Http, Service, already_valid, check_url};
use crate::paths::{Paths, atomic_write, check_file_name, join_inside, now_unix};
use std::fs;
use std::path::{Path, PathBuf};

pub fn need_space(at: &Path, bytes: u64) -> Result<()> {
    const MARGIN: u64 = 512 << 20;
    match crate::sys::free_space(at) {
        Some(free) if free < bytes + MARGIN => Err(Error::DiskFull(format!("Not enough space: {} MB needed, {} MB free", (bytes + MARGIN) >> 20, free >> 20))),
        _ => Ok(()),
    }
}

/// Mojang's version list. Uses the cached copy when it is fresh, or when the network is unavailable.
pub fn manifest(http: &Http, paths: &Paths, force: bool, cancel: &Cancel) -> Result<(Manifest, bool)> {
    let cache = paths.cache().join("version_manifest_v2.json");
    let age = fs::metadata(&cache).ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok());
    let cached = || fs::read(&cache).ok().and_then(|b| Manifest::parse(&b).ok());
    if !force && age.is_some_and(|a| a.as_secs() < 3600) {
        if let Some(m) = cached() { return Ok((m, true)); }
    }
    match http.get_bytes(Service::Mojang, MANIFEST_URL, 16 << 20, cancel).and_then(|b| { let m = Manifest::parse(&b)?; atomic_write(&cache, &b)?; Ok(m) }) {
        Ok(m) => Ok((m, true)),
        Err(Error::Cancelled) => Err(Error::Cancelled),
        // `false` tells the UI that the list may be out of date.
        Err(e) => cached().map(|m| (m, false)).ok_or(e),
    }
}

/// Everything the launch step needs to know.
pub struct Installed { pub version: VersionJson, pub game_version: String, pub libs: Vec<LibFile>, pub client_jar: PathBuf, pub assets: AssetIndex, pub asset_index_id: String, pub log_config: Option<(String, PathBuf)> }

fn version_json(http: &Http, paths: &Paths, game: &str, cancel: &Cancel) -> Result<VersionJson> {
    check_file_name(game)?;
    let file = paths.versions().join(game).join(format!("{game}.json"));
    let (m, _) = manifest(http, paths, false, cancel)?;
    let r = match m.find(game) { Some(r) => r.clone(), None => manifest(http, paths, true, cancel)?.0.find(game).cloned().ok_or_else(|| Error::invalid(format!("Minecraft {game} is not in Mojang's version list")))? };
    let expect = Expect::sha1(&r.sha1, None);
    if !already_valid(&file, &expect, true) {
        let st = paths.new_staging()?;
        http.download(Service::Mojang, &r.url, &file, &st.dir, &expect, &JobCtx::with_cancel(cancel))?;
    }
    let v = VersionJson::parse(&fs::read(&file).map_err(|e| Error::io("Could not read the version file", e))?)?;
    if v.id != game { return Err(Error::invalid("The version file describes a different version")); }
    Ok(v)
}
fn loader_json(http: &Http, paths: &Paths, game: &str, loader: &Loader, cancel: &Cancel) -> Result<VersionJson> {
    let dir = format!("{}-{}-{game}", loader.kind.name().to_lowercase(), loader.version);
    check_file_name(&dir)?;
    let file = paths.versions().join(&dir).join("profile.json");
    if let Ok(v) = fs::read(&file).map_err(|_| ()).and_then(|b| VersionJson::parse(&b).map_err(|_| ())) { return Ok(v); }
    let (b, v) = loaders::profile_json(http, loader, game, cancel)?;
    atomic_write(&file, &b)?;
    Ok(v)
}
/// Resolved metadata only (small downloads). Used to learn the Java requirement before installing.
pub fn resolve(http: &Http, paths: &Paths, game: &str, loader: &Loader, cancel: &Cancel) -> Result<VersionJson> {
    let base = version_json(http, paths, game, cancel)?;
    if loader.kind == LoaderKind::Vanilla { Ok(base) } else { base.merged_with(loader_json(http, paths, game, loader, cancel)?) }
}

fn service_of(url: &str) -> Result<Service> {
    [Service::Mojang, Service::Loaders].into_iter().find(|s| check_url(*s, url).is_ok()).ok_or_else(|| Error::Blocked(format!("a game file points to an unapproved address ({})", url::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default())))
}

struct Want { service: Service, url: String, dest: PathBuf, expect: Expect }

fn fetch(http: &Http, paths: &Paths, ctx: &JobCtx, title: &str, wants: Vec<Want>, threads: usize, full: bool) -> Result<()> {
    ctx.stage(format!("Checking {title}"), 0, wants.len() as u64);
    let missing = std::sync::Mutex::new(vec![]);
    parallel(ctx, &wants, threads, |w| { if !already_valid(&w.dest, &w.expect, full) { missing.lock().unwrap().push((w.service, w.url.clone(), w.dest.clone(), w.expect.clone())); } Ok(()) })?;
    let missing = missing.into_inner().unwrap();
    if missing.is_empty() { return Ok(()); }
    let total: u64 = missing.iter().filter_map(|m| m.3.size).sum();
    need_space(&paths.root, total)?;
    let st = paths.new_staging()?;
    ctx.stage(format!("Downloading {title}"), total, missing.len() as u64);
    parallel(ctx, &missing, threads, |(s, url, dest, expect)| http.download(*s, url, dest, &st.dir, expect, ctx).map(drop))
}

/// Download whatever is missing. `repair` re-computes every checksum instead of trusting file sizes.
pub fn install(http: &Http, paths: &Paths, game: &str, loader: &Loader, threads: usize, repair: bool, ctx: &JobCtx) -> Result<Installed> {
    ctx.stage("Reading version information", 0, 0);
    let version = resolve(http, paths, game, loader, &ctx.cancel)?;
    let env = Env::current();
    let mut libs = version.library_files(&env)?;

    // Loader libraries sometimes come without a checksum; their Maven repository publishes one next to the file.
    for l in libs.iter_mut().filter(|l| !l.expect.has_hash()) {
        ctx.check()?;
        let side = join_inside(&paths.libraries(), &format!("{}.sha1", l.rel.to_string_lossy()))?;
        let text = match fs::read_to_string(&side) {
            Ok(t) => t,
            Err(_) => {
                let t = String::from_utf8_lossy(&http.get_bytes(service_of(&l.url)?, &format!("{}.sha1", l.url), 1024, &ctx.cancel)?).into_owned();
                atomic_write(&side, t.trim().as_bytes())?;
                t
            }
        };
        let h = text.split_whitespace().next().unwrap_or("");
        if h.len() != 40 { return Err(Error::Integrity(format!("no usable checksum is published for {}", l.key))); }
        l.expect.sha1 = Some(h.to_ascii_lowercase());
    }

    let client = version.downloads.get("client").ok_or_else(|| Error::invalid("This version has no client download"))?;
    let client_jar = paths.versions().join(game).join(format!("{game}.jar"));
    let mut wants = vec![Want { service: service_of(&client.url)?, url: client.url.clone(), dest: client_jar.clone(), expect: Expect::sha1(&client.sha1, Some(client.size)) }];
    for l in &libs {
        wants.push(Want { service: service_of(&l.url)?, url: l.url.clone(), dest: join_inside(&paths.libraries(), &l.rel.to_string_lossy())?, expect: l.expect.clone() });
    }
    let mut log_config = None;
    if let Some(lc) = version.logging.as_ref().and_then(|l| l.client.as_ref()) {
        check_file_name(&lc.file.id)?;
        let dest = paths.assets().join("log_configs").join(&lc.file.id);
        wants.push(Want { service: service_of(&lc.file.url)?, url: lc.file.url.clone(), dest: dest.clone(), expect: Expect::sha1(&lc.file.sha1, Some(lc.file.size)) });
        log_config = Some((lc.argument.clone(), dest));
    }
    let ai = version.asset_index.as_ref().ok_or_else(|| Error::invalid("This version has no asset list"))?;
    check_file_name(&ai.id)?;
    let idx = paths.assets().join("indexes").join(format!("{}.json", ai.id));
    wants.push(Want { service: service_of(&ai.url)?, url: ai.url.clone(), dest: idx.clone(), expect: Expect::sha1(&ai.sha1, Some(ai.size)) });
    // Programs and libraries are always fully verified: they are what gets executed.
    fetch(http, paths, ctx, "game files", wants, threads, true)?;

    let assets = AssetIndex::parse(&fs::read(&idx).map_err(|e| Error::io("Could not read the asset list", e))?)?;
    let mut objs: Vec<_> = assets.objects.values().map(|o| (o.hash.to_ascii_lowercase(), o.size)).collect();
    objs.sort();
    objs.dedup();
    let wants = objs.into_iter().map(|(h, size)| Want { service: Service::Mojang, url: format!("{RESOURCES}/{}/{h}", &h[..2]), dest: paths.assets().join("objects").join(&h[..2]).join(&h), expect: Expect::sha1(&h, Some(size)) }).collect();
    fetch(http, paths, ctx, "sounds and textures", wants, threads, repair)?;
    let _ = fs::write(paths.versions().join(game).join(".verified"), now_unix().to_string());
    Ok(Installed { asset_index_id: ai.id.clone(), version, game_version: game.into(), libs, client_jar, assets, log_config })
}

/// `version.json` inside modern client jars: (data version, resource pack format).
pub fn jar_info(client_jar: &Path) -> Option<(u32, Option<u32>)> {
    let mut z = zip::ZipArchive::new(fs::File::open(client_jar).ok()?).ok()?;
    let v: serde_json::Value = serde_json::from_reader(z.by_name("version.json").ok()?).ok()?;
    let p = &v["pack_version"];
    let fmt = p.as_u64().or(p["resource"].as_u64()).or(p["resource_major"].as_u64());
    Some((v["world_version"].as_u64()? as u32, fmt.map(|f| f as u32)))
}
