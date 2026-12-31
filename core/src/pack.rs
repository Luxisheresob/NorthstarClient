//! Export and import of profiles in Modrinth's documented `.mrpack` format. NorthstarClient adds one file of its own with the
//! settings and the full list of mods and packs; other launchers ignore it.
use crate::archive::{self, Kind, Limits};
use crate::content::{self, ContentItem, ContentKind, Source};
use crate::error::{Error, Result};
use crate::guard::{self, Level};
use crate::jobs::{Cancel, JobCtx, parallel};
use crate::loaders::{Loader, LoaderKind};
use crate::modrinth::{Modrinth, Target};
use crate::net::{Expect, Http, Service, check_url};
use crate::options;
use crate::paths::{Paths, check_file_name, join_inside, now_unix, safe_relative, write_json};
use crate::profile::{self, Profile};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Index { pub format_version: u32, pub game: String, pub version_id: String, pub name: String, #[serde(default)] pub summary: Option<String>, pub files: Vec<PackFile>, pub dependencies: BTreeMap<String, String> }
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PackFile { pub path: String, pub hashes: BTreeMap<String, String>, #[serde(default, skip_serializing_if = "Option::is_none")] pub env: Option<BTreeMap<String, String>>, pub downloads: Vec<String>, pub file_size: u64 }

#[derive(Clone, Copy, Debug)]
pub struct ExportOptions { pub settings: bool, pub configs: bool, pub options: bool, pub local_files: bool, pub worlds: bool }
impl Default for ExportOptions { fn default() -> Self { ExportOptions { settings: true, configs: true, options: false, local_files: true, worlds: false } } }

const OWN: &str = "northstar.profile.json";
/// What the Modrinth format has no place for. Accounts, folders on this computer and play times are not part of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Portable { pub format: u32, #[serde(default)] pub settings: Option<PackSettings>, #[serde(default)] pub items: Vec<PackItem>, /// Resource packs in use, in game order.
    #[serde(default)] pub active_packs: Vec<String>, #[serde(default)] pub shader: Option<String> }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PackSettings { pub memory_mb: u32, pub window: (u32, u32), pub fullscreen: bool, #[serde(default)] pub jvm_args: String }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PackItem { pub kind: ContentKind, pub title: String, #[serde(default)] pub version: String, /// Path in the profile, with the ending of mods that are switched off.
    pub path: String, #[serde(default)] pub source: String, /// Neither linked nor part of the pack.
    #[serde(default)] pub missing: bool }

/// Worlds only on request. Screenshots, logs, server lists and accounts are never part of an export.
pub fn export(paths: &Paths, p: &Profile, dest: &Path, o: ExportOptions, ctx: &JobCtx) -> Result<()> {
    ctx.stage("Collecting files", 0, 0);
    let game = p.game_dir(paths);
    let mut files = vec![];
    let mut local: Vec<(PathBuf, String)> = vec![];
    let mut own = Portable { format: 1, active_packs: options::active_packs(paths, p), shader: crate::shaders::active(paths, p), ..Default::default() };
    // Java arguments that look like they contain a secret stay here.
    if o.settings { own.settings = Some(PackSettings { memory_mb: p.memory_mb, window: p.window, fullscreen: p.fullscreen, jvm_args: if crate::redact::redact(&p.jvm_args) == p.jvm_args { p.jvm_args.clone() } else { String::new() } }); }
    for i in content::list(paths, p)?.into_iter().filter(|i| i.present) {
        // A switched-off mod keeps its state through the file name, like in the profile itself.
        let disk = content::path_of(paths, p, &i);
        let name = format!("{}/{}", i.kind.folder(), disk.file_name().unwrap_or_default().to_string_lossy());
        let had = files.len() + local.len();
        match &i.source {
            Source::Modrinth { file_url, .. } => {
                let (n, h) = crate::net::hash_file(&disk)?;
                if h.sha512 == i.sha512 { files.push(PackFile { path: name.clone(), hashes: [("sha1".into(), h.sha1), ("sha512".into(), h.sha512)].into(), env: None, downloads: vec![file_url.clone()], file_size: n }); } else if o.local_files { local.push((disk, name.clone())); }
            }
            _ if o.local_files && disk.is_file() => local.push((disk, name.clone())),
            _ if o.local_files && disk.is_dir() => walk(&disk, &name, &mut local)?,
            _ => {}
        }
        own.items.push(PackItem { kind: i.kind, title: i.title.clone(), version: i.version.clone(), path: name, source: i.source.label().into(), missing: files.len() + local.len() == had });
    }
    if o.configs && game.join("config").is_dir() { walk(&game.join("config"), "config", &mut local)?; }
    if o.options && game.join("options.txt").is_file() { local.push((game.join("options.txt"), "options.txt".into())); }
    if o.worlds && game.join("saves").is_dir() {
        if crate::launch::running_pid(paths, p.id).is_some() { return Err(Error::invalid("Close Minecraft first, so that the worlds are complete.")); }
        walk(&game.join("saves"), "saves", &mut local)?;
        local.retain(|l| !l.1.ends_with("/session.lock"));
    }
    // A pack that is larger than this could not be imported again.
    if local.iter().filter_map(|l| fs::metadata(&l.0).ok()).map(|m| m.len()).sum::<u64>() > Limits::pack().total { return Err(Error::invalid("This is too much for one pack (4 GB). Leave out the worlds and use a backup for them.")); }
    let mut dependencies: BTreeMap<String, String> = [("minecraft".into(), p.game_version.clone())].into();
    match p.loader.kind { LoaderKind::Fabric => { dependencies.insert("fabric-loader".into(), p.loader.version.clone()); } LoaderKind::Quilt => { dependencies.insert("quilt-loader".into(), p.loader.version.clone()); } LoaderKind::Vanilla => {} }
    let idx = Index { format_version: 1, game: "minecraft".into(), version_id: "1".into(), name: p.name.clone(), summary: None, files, dependencies };

    let tmp = dest.with_extension("mrpack.part");
    let res = (|| {
        let io = |e| Error::io("Could not write the export", e);
        let mut z = zip::ZipWriter::new(fs::File::create(&tmp).map_err(io)?);
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        z.start_file("modrinth.index.json", opt)?;
        z.write_all(&serde_json::to_vec_pretty(&idx)?).map_err(io)?;
        z.start_file(OWN, opt)?;
        z.write_all(&serde_json::to_vec_pretty(&own)?).map_err(io)?;
        ctx.stage("Packing", 0, local.len() as u64);
        for (disk, name) in &local {
            ctx.check()?;
            z.start_file(format!("overrides/{name}"), opt.large_file(fs::metadata(disk).is_ok_and(|m| m.len() > 3 << 30)))?;
            std::io::copy(&mut fs::File::open(disk).map_err(io)?, &mut z).map_err(io)?;
            ctx.add_item();
        }
        z.finish()?.sync_all().map_err(io)?;
        fs::rename(&tmp, dest).map_err(io)
    })();
    if res.is_err() { let _ = fs::remove_file(&tmp); }
    res
}
fn walk(d: &Path, rel: &str, out: &mut Vec<(PathBuf, String)>) -> Result<()> {
    for e in fs::read_dir(d).map_err(|e| Error::io("Could not read a profile folder", e))?.flatten() {
        let (t, name) = (e.file_type(), format!("{rel}/{}", e.file_name().to_string_lossy()));
        match t { Ok(t) if t.is_dir() => walk(&e.path(), &name, out)?, Ok(t) if t.is_file() => out.push((e.path(), name)), _ => {} }
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Preview { /// Settings and list from NorthstarClient, if it made the pack.
    pub own: Option<Portable>, pub source: PathBuf, pub index: Index, pub loader: Loader, pub game: String, pub download_size: u64, pub overrides: usize, pub optional: usize }

/// Read and validate a pack without changing anything.
pub fn inspect(file: &Path) -> Result<Preview> {
    let r = archive::inspect(file, Kind::Modpack, &Limits::pack())?;
    let index: Index = serde_json::from_str(&archive::read_text(file, "modrinth.index.json", 16 << 20)?)?;
    if index.format_version != 1 || index.game != "minecraft" { return Err(Error::invalid("This pack uses a format NorthstarClient does not support")); }
    let game = index.dependencies.get("minecraft").cloned().ok_or_else(|| Error::invalid("The pack does not name a Minecraft version"))?;
    check_file_name(&game)?;
    let loader = match (index.dependencies.get("fabric-loader"), index.dependencies.get("quilt-loader")) { (Some(v), _) => Loader { kind: LoaderKind::Fabric, version: v.clone() }, (_, Some(v)) => Loader { kind: LoaderKind::Quilt, version: v.clone() }, _ => Loader::default() };
    if let Some(l) = ["forge", "neoforge"].iter().find(|l| index.dependencies.contains_key(**l)) { return Err(Error::invalid(format!("This pack needs {l}, which NorthstarClient does not support"))); }
    if !loader.version.is_empty() { check_file_name(&loader.version)?; }
    for f in &index.files {
        safe_relative(&f.path)?;
    }
    let mut own = match archive::read_text(file, OWN, 4 << 20) { Ok(t) => serde_json::from_str::<Portable>(&t).ok().filter(|p| p.format == 1), Err(_) => None };
    let extra = usize::from(own.is_some());
    if let Some(s) = own.as_mut().and_then(|o| o.settings.as_mut()) {
        s.memory_mb = crate::settings::clamp_memory(s.memory_mb, crate::sys::total_memory_mb());
        s.window = (s.window.0.clamp(640, 7680), s.window.1.clamp(480, 4320));
        if crate::settings::validate_jvm_args(&s.jvm_args).is_err() { s.jvm_args.clear(); }
    }
    let wanted = index.files.iter().filter(|f| side(f) != "unsupported");
    Ok(Preview { source: file.into(), download_size: wanted.clone().map(|f| f.file_size).sum(), optional: wanted.filter(|f| side(f) == "optional").count(), overrides: r.files - 1 - extra, own, loader, game, index })
}
fn side(f: &PackFile) -> &str { f.env.as_ref().and_then(|e| e.get("client")).map(String::as_str).unwrap_or("required") }

/// Whether an item of a pack can be used in the new profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State { /// Modrinth offers the file, and lists it for this version and loader.
    Ready, /// Part of the pack itself, so nobody has confirmed anything about it.
    Bundled, /// It can be had, but is meant for something else.
    Incompatible(String), /// It can't be fetched. It is left out.
    Unavailable(String), /// Refused by NorthstarClient. It is left out.
    Refused(String) }
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked { pub path: String, pub title: String, pub state: State }

fn kind_of(path: &str) -> Option<ContentKind> { ContentKind::IN_PROFILE.into_iter().find(|k| path.strip_prefix(k.folder()).is_some_and(|r| r.starts_with('/'))) }
fn url_of(f: &PackFile) -> Option<&String> { f.downloads.iter().find(|u| check_url(Service::Modrinth, u).is_ok()) }
/// Ask the provider about every file of the pack, and look at the files inside it. Nothing is installed.
pub fn check(http: &Http, paths: &Paths, v: &Preview, cancel: &Cancel) -> Result<Vec<Checked>> {
    let mut out: Vec<Checked> = vec![];
    let title = |path: &str| v.own.as_ref().and_then(|o| o.items.iter().find(|i| i.path == path)).map(|i| archive::clean(&format!("{} {}", i.title, i.version))).filter(|t| !t.is_empty());
    let name = |path: &str| archive::clean(path.rsplit('/').next().unwrap_or(path));
    let files: Vec<&PackFile> = v.index.files.iter().filter(|f| side(f) != "unsupported").collect();
    let hash = |f: &PackFile| f.hashes.get("sha512").filter(|h| h.len() == 128).map(|h| h.to_ascii_lowercase());
    let known = Modrinth { http, cancel }.known(&files.iter().filter(|f| url_of(f).is_some()).filter_map(|f| hash(f)).collect::<Vec<_>>())?;
    for f in files {
        let ver = hash(f).and_then(|h| known.get(&h));
        let state = if url_of(f).is_none() { State::Unavailable("It is hosted outside Modrinth, and NorthstarClient downloads only from there".into()) }
            else if hash(f).is_none() { State::Unavailable("The pack gives no checksum for it, so a download could not be verified".into()) }
            else { match (ver, kind_of(&f.path)) {
                (None, _) => State::Unavailable("Modrinth does not offer this file any more".into()),
                (Some(x), Some(kind)) => { let t = Target { kind, game: v.game.clone(), loader: v.loader.kind }; if t.fits(x) { State::Ready } else { State::Incompatible(format!("Made for {} on Minecraft {}", x.loaders.join(", "), x.game_versions.join(", ").chars().take(80).collect::<String>())) } }
                _ => State::Ready,
            } };
        let t = title(&f.path).or_else(|| ver.map(|x| archive::clean(&x.name))).filter(|t| !t.is_empty()).unwrap_or_else(|| name(&f.path));
        out.push(Checked { path: f.path.clone(), title: t, state });
    }
    // Files inside the pack. They are unpacked to a temporary folder to be read.
    let st = paths.new_staging()?;
    for d in ["overrides/", "client-overrides/"] {
        let dir = st.dir.join(d.trim_end_matches('/'));
        archive::extract(&v.source, &dir, &Limits::pack(), |n| !cancel.is_cancelled() && n.strip_prefix(d).and_then(kind_of).is_some())?;
        cancel.check()?;
        let mut found = vec![];
        for k in ContentKind::IN_PROFILE {
            for e in fs::read_dir(dir.join(d).join(k.folder())).into_iter().flatten().flatten().filter(|e| e.path().is_file()) {
                let raw = e.file_name().to_string_lossy().into_owned();
                let path = format!("{}/{raw}", k.folder());
                if !raw.trim_end_matches(".disabled").to_ascii_lowercase().ends_with(k.extension()) { continue; }
                let state = match guard::scan(&e.path()).filter(|_| k == ContentKind::Mod) {
                    Some(f) if f.level == Level::Known => State::Refused(format!("It is a cheat client ({})", f.name)),
                    Some(f) => State::Refused(format!("It may be a cheat client. {}", f.why)),
                    None => match archive::inspect(&e.path(), k.archive(), &Limits::pack()) {
                        Err(x) => State::Refused(x.to_string()),
                        Ok(r) => match (r.mod_meta, r.other_loader) {
                            (Some(m), _) if m.loader == "Quilt" && v.loader.kind != LoaderKind::Quilt => State::Incompatible("It is a Quilt mod".into()),
                            (Some(m), _) if m.minecraft.as_ref().is_some_and(|r| !content::range_allows(r, &v.game)) => State::Incompatible(format!("Its author asks for Minecraft {}", m.minecraft.unwrap_or_default())),
                            (None, Some(l)) => State::Incompatible(format!("It is a {l} mod")),
                            _ => State::Bundled,
                        },
                    },
                };
                found.push(Checked { title: title(&path).unwrap_or_else(|| name(&path)), path, state });
            }
        }
        found.sort_by(|a, b| a.path.cmp(&b.path));
        out.extend(found);
    }
    // Items the other computer could not put into the pack.
    for i in v.own.iter().flat_map(|o| &o.items).filter(|i| i.missing) { out.push(Checked { path: i.path.clone(), title: title(&i.path).unwrap_or_else(|| name(&i.path)), state: State::Unavailable("It was a file on the other computer and was left out of the pack. Ask for it, or find it again".into()) }); }
    Ok(out)
}

/// What the player decided after the check.
#[derive(Clone, Debug, Default)]
pub struct ImportOptions { pub memory_mb: u32, /// Use the settings from the pack.
    pub settings: bool, /// Paths of items to leave out.
    pub skip: HashSet<String> }

/// Build the new profile completely in staging, then move it into place.
pub fn import(http: &Http, paths: &Paths, all: &[Profile], v: &Preview, o: &ImportOptions, threads: usize, ctx: &JobCtx) -> Result<Profile> {
    let st = paths.new_staging()?;
    let new = st.dir.join("new");
    let game = new.join("game");
    fs::create_dir_all(&game).map_err(|e| Error::io("Could not create the profile", e))?;
    let files: Vec<&PackFile> = v.index.files.iter().filter(|f| side(f) != "unsupported" && !o.skip.contains(&f.path)).collect();
    for f in &files {
        if url_of(f).is_none() { return Err(Error::Blocked(format!("{} is hosted outside Modrinth", f.path.escape_debug()))); }
        if f.hashes.get("sha512").is_none_or(|h| h.len() != 128) { return Err(Error::Integrity(format!("no checksum is given for {}", f.path.escape_debug()))); }
    }
    crate::install::need_space(&paths.root, files.iter().map(|f| f.file_size).sum())?;
    ctx.stage("Downloading pack contents", v.download_size, files.len() as u64);
    parallel(ctx, &files, threads.min(6), |f| {
        let url = url_of(f).ok_or_else(|| Error::Blocked("the file is hosted outside Modrinth".into()))?;
        http.download(Service::Modrinth, url, &join_inside(&game, &f.path)?, &st.dir, &Expect { size: Some(f.file_size), sha1: f.hashes.get("sha1").cloned(), sha256: None, sha512: f.hashes.get("sha512").cloned() }, ctx).map(drop)
    })?;
    ctx.stage("Unpacking settings", 0, 0);
    let raw = st.dir.join("raw");
    archive::extract(&v.source, &raw, &Limits::pack(), |n| n.starts_with("overrides/") || n.starts_with("client-overrides/"))?;
    for d in ["overrides", "client-overrides"] { for s in &o.skip { if let Ok(f) = join_inside(&raw.join(d), s) { if f.is_file() { fs::remove_file(&f).map_err(|e| Error::io("Could not leave a file out", e))?; } } } if raw.join(d).is_dir() { crate::paths::copy_tree(&raw.join(d), &game)?; } }
    for d in ["mods", "config", "resourcepacks"] { let _ = fs::create_dir_all(game.join(d)); }

    ctx.stage("Checking files", 0, 0);
    let mut items = vec![];
    for kind in ContentKind::IN_PROFILE {
        for e in fs::read_dir(game.join(kind.folder())).into_iter().flatten().flatten().filter(|e| e.path().is_file()) {
            ctx.check()?;
            let raw = e.file_name().to_string_lossy().into_owned();
            let name = raw.strip_suffix(".disabled").unwrap_or(&raw).to_owned();
            if !name.to_ascii_lowercase().ends_with(kind.extension()) { continue; }
            let r = archive::inspect(&e.path(), kind.archive(), &Limits::pack()).map_err(|x| Error::Invalid(format!("{name}: {x}")))?;
            if kind == ContentKind::Mod { guard::refuse(&e.path())?; }
            let (size, h) = crate::net::hash_file(&e.path())?;
            let from = files.iter().find(|f| f.path == format!("{}/{raw}", kind.folder()));
            let source = match from.and_then(|f| f.downloads.iter().find_map(|u| ids(u).map(|i| (u, i)))) {
                Some((u, (p, v))) => Source::Modrinth { page: content::page_url(kind, &p), project_id: p, version_id: v, file_url: u.clone() },
                None => Source::Local { original_name: format!("{} (from pack)", name) },
            };
            let (title, version, mod_id) = r.mod_meta.map(|m| (m.name, m.version, Some(m.id))).unwrap_or((name.clone(), String::new(), None));
            items.push(ContentItem { id: Uuid::new_v4(), kind, file_name: name, enabled: true, present: true, title, version, source, license: String::new(), sha512: h.sha512, size, installed_at: now_unix(), mod_id, dependency: false, requires: vec![], incompatible: vec![], formats: r.pack_meta.map(|m| (m.min_format, m.max_format)), game_versions: vec![], loaders: vec![], fit: Default::default(), conflicts: vec![] });
        }
    }
    let d = crate::settings::Settings::default();
    let set = v.own.as_ref().and_then(|x| x.settings.clone()).filter(|_| o.settings).unwrap_or(PackSettings { memory_mb: o.memory_mb, window: d.window, fullscreen: false, jvm_args: String::new() });
    let mut p = Profile { schema: 1, id: Uuid::new_v4(), name: profile::unique_name(all, &profile::check_name(&archive::clean(&v.index.name).chars().take(60).collect::<String>())?), game_version: v.game.clone(), snapshot: false, loader: v.loader.clone(), custom_dir: None, java: Default::default(), memory_mb: set.memory_mb, jvm_args: set.jvm_args, window: set.window, fullscreen: set.fullscreen, created: now_unix(), last_played: None, play_seconds: 0, pending_options: BTreeMap::new(), renderer_trial: None, companion: false, menu: true, menu_plain: false, stars: false, keep_land: false, practice: true };
    write_json(&new.join("content.json"), &content::Manifest { schema: 1, items })?;
    write_json(&new.join("profile.json"), &p)?;
    ctx.check()?;
    fs::rename(&new, p.dir(paths)).map_err(|e| Error::io("Could not finish the import", e))?;
    // The order of the packs, unless the options of the other computer came along and already say it.
    if let Some(own) = &v.own {
        let game = p.game_dir(paths);
        let dir = |k: ContentKind, n: &String| check_file_name(n).is_ok() && game.join(k.folder()).join(n).exists();
        let packs: Vec<String> = own.active_packs.iter().filter(|n| dir(ContentKind::ResourcePack, n)).cloned().collect();
        if !packs.is_empty() && !options::exists(paths, &p) { options::set_active_packs(paths, &mut p, &packs, &[])?; }
        if let Some(s) = own.shader.as_ref().filter(|s| dir(ContentKind::Shader, s) && crate::shaders::active(paths, &p).as_ref() != Some(s)) { crate::shaders::set(paths, &p, Some(s))?; }
    }
    Ok(p)
}
/// `https://cdn.modrinth.com/data/<project>/versions/<version>/<file>`
fn ids(url: &str) -> Option<(String, String)> { let p: Vec<_> = url.strip_prefix("https://cdn.modrinth.com/data/")?.split('/').collect(); (p.len() == 4 && p[1] == "versions").then(|| (p[0].into(), p[2].into())) }
