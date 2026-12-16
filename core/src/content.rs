//! The mods, resource packs and shader packs of one profile: tracked in `content.json`, changed transactionally.
use crate::archive::{self, Kind, Limits, Report};
use crate::error::{Error, Result};
use crate::jobs::{JobCtx, Part, parallel};
use crate::loaders::LoaderKind;
use crate::modrinth::{DepKind, Plan};
use crate::net::{Expect, Http, Service, hash_file};
use crate::options;
use crate::paths::{Paths, check_file_name, now_unix, read_json, write_json};
use crate::profile::Profile;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentKind { Mod, ResourcePack, Shader, /// Only browsed: importing one creates a new profile.
    Modpack }
impl ContentKind {
    /// Everything a profile can contain.
    pub const IN_PROFILE: [ContentKind; 3] = [ContentKind::Mod, ContentKind::ResourcePack, ContentKind::Shader];
    pub fn folder(self) -> &'static str { match self { ContentKind::Mod => "mods", ContentKind::ResourcePack => "resourcepacks", ContentKind::Shader => "shaderpacks", ContentKind::Modpack => "modpacks" } }
    pub fn extension(self) -> &'static str { match self { ContentKind::Mod => ".jar", ContentKind::Modpack => ".mrpack", _ => ".zip" } }
    pub fn modrinth(self) -> &'static str { match self { ContentKind::Mod => "mod", ContentKind::ResourcePack => "resourcepack", ContentKind::Shader => "shader", ContentKind::Modpack => "modpack" } }
    pub fn archive(self) -> Kind { match self { ContentKind::Mod => Kind::Mod, ContentKind::ResourcePack => Kind::ResourcePack, ContentKind::Shader => Kind::Shader, ContentKind::Modpack => Kind::Modpack } }
}

/// Catalogues that files can be installed from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Provider { #[default] Modrinth }
impl Provider {
    pub fn name(self) -> &'static str { match self { Provider::Modrinth => "Modrinth" } }
    pub fn service(self) -> Service { match self { Provider::Modrinth => Service::Modrinth } }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "provider", rename_all = "lowercase")]
pub enum Source {
    Modrinth { project_id: String, version_id: String, file_url: String, page: String },
    /// A file without a catalogue. Lists written by 0.2.0 may name CurseForge, which is no longer a source:
    /// those mods stay installed as ordinary local files, and nobody is contacted about them.
    #[serde(alias = "curseforge")] Local { #[serde(default)] original_name: String },
    /// Found in the folder; put there by the player or another program.
    Untracked,
}
impl Source {
    pub fn provider(&self) -> Option<Provider> { match self { Source::Modrinth { .. } => Some(Provider::Modrinth), _ => None } }
    pub fn label(&self) -> &'static str { match self { Source::Modrinth { .. } => "Modrinth", Source::Local { .. } => "Added by you", Source::Untracked => "Found in the folder" } }
    pub fn page(&self) -> Option<&str> { match self { Source::Modrinth { page, .. } if page.starts_with("https://") => Some(page), _ => None } }
}

/// Whether an installed item suits the profile as it is now.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Fit { /// The provider lists this exact Minecraft version and loader.
    Fits, #[default] Unverified, No(String) }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContentItem {
    pub id: Uuid,
    pub kind: ContentKind,
    /// File name without the `.disabled` suffix.
    pub file_name: String,
    #[serde(skip, default = "yes")] pub enabled: bool,
    #[serde(skip, default = "yes")] pub present: bool,
    pub title: String,
    #[serde(default)] pub version: String,
    pub source: Source,
    #[serde(default)] pub license: String,
    #[serde(default)] pub sha512: String,
    #[serde(default)] pub size: u64,
    #[serde(default)] pub installed_at: i64,
    #[serde(default)] pub mod_id: Option<String>,
    #[serde(default)] pub dependency: bool,
    #[serde(default)] pub requires: Vec<String>,
    #[serde(default)] pub incompatible: Vec<String>,
    /// Resource packs: the range of pack formats it declares.
    #[serde(default)] pub formats: Option<(u32, u32)>,
    /// Minecraft versions and loaders the provider lists for this file.
    #[serde(default)] pub game_versions: Vec<String>,
    #[serde(default)] pub loaders: Vec<String>,
    #[serde(skip)] pub fit: Fit,
    /// Conflicts that a mod's author declared and that apply to this profile.
    #[serde(skip)] pub conflicts: Vec<String>,
}
fn yes() -> bool { true }
impl ContentItem {
    pub fn project_id(&self) -> Option<&str> { match &self.source { Source::Modrinth { project_id, .. } => Some(project_id), _ => None } }
    pub fn version_id(&self) -> Option<&str> { match &self.source { Source::Modrinth { version_id, .. } => Some(version_id), _ => None } }
    pub fn is_from(&self, p: Provider, project: &str) -> bool { self.source.provider() == Some(p) && self.project_id() == Some(project) }
}

/// Reports of archives that were already examined, keyed by path, size and change date, so that a refresh
/// only opens files that are new.
type Seen = std::collections::HashMap<(PathBuf, u64, Option<std::time::SystemTime>), Option<Report>>;
static SEEN: std::sync::LazyLock<std::sync::Mutex<Seen>> = std::sync::LazyLock::new(Default::default);
pub(crate) fn report_of(file: &Path, kind: ContentKind) -> Option<Report> {
    let m = fs::metadata(file).ok()?;
    let key = (file.to_path_buf(), m.len(), m.modified().ok());
    if let Some(r) = SEEN.lock().unwrap_or_else(|e| e.into_inner()).get(&key) { return r.clone(); }
    let r = archive::inspect(file, kind.archive(), &Limits::pack()).ok();
    let mut s = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if s.len() > 4000 { s.clear(); }
    s.insert(key, r.clone());
    r
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Manifest { #[serde(default)] pub schema: u32, #[serde(default)] pub items: Vec<ContentItem> }

fn manifest_file(paths: &Paths, p: &Profile) -> PathBuf { p.dir(paths).join("content.json") }
pub(crate) fn manifest(paths: &Paths, p: &Profile) -> Result<Manifest> { load(paths, p) }
pub(crate) fn save_manifest(paths: &Paths, p: &Profile, m: &Manifest) -> Result<()> { save(paths, p, m) }
fn load(paths: &Paths, p: &Profile) -> Result<Manifest> { let f = manifest_file(paths, p); if f.exists() { read_json(&f) } else { Ok(Manifest { schema: 1, items: vec![] }) } }
fn save(paths: &Paths, p: &Profile, m: &Manifest) -> Result<()> { write_json(&manifest_file(paths, p), m) }
const OFF: &str = ".disabled";

pub fn path_of(paths: &Paths, p: &Profile, i: &ContentItem) -> PathBuf {
    let d = p.game_dir(paths).join(i.kind.folder());
    if i.kind == ContentKind::Mod && !i.enabled { d.join(format!("{}{OFF}", i.file_name)) } else { d.join(&i.file_name) }
}

/// The tracked list combined with what is really in the folders.
pub fn list(paths: &Paths, p: &Profile) -> Result<Vec<ContentItem>> {
    let mut items = load(paths, p)?.items;
    let game = p.game_dir(paths);
    for i in &mut items {
        let f = game.join(i.kind.folder());
        match i.kind {
            ContentKind::Mod => { i.enabled = f.join(&i.file_name).is_file(); i.present = i.enabled || f.join(format!("{}{OFF}", i.file_name)).is_file(); }
            _ => i.present = f.join(&i.file_name).is_file(),
        }
    }
    for kind in ContentKind::IN_PROFILE {
        for e in fs::read_dir(game.join(kind.folder())).into_iter().flatten().flatten() {
            let raw = e.file_name().to_string_lossy().into_owned();
            let name = raw.strip_suffix(OFF).unwrap_or(&raw).to_owned();
            let usable = name.to_ascii_lowercase().ends_with(kind.extension()) && e.path().is_file() || kind == ContentKind::Shader && e.path().join("shaders").is_dir() || kind == ContentKind::ResourcePack && e.path().join("pack.mcmeta").is_file();
            if !usable || items.iter().any(|i| i.kind == kind && i.file_name.eq_ignore_ascii_case(&name)) { continue; }
            // A stable ID derived from the name keeps selections valid between refreshes.
            let id = Uuid::from_bytes(sha16(&format!("{}/{name}", kind.folder())));
            // Names come from the file itself when it can be read; nothing in it is run.
            let r = report_of(&e.path(), kind).unwrap_or_default();
            let m = r.mod_meta;
            let title = m.as_ref().map(|m| m.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| name.clone());
            items.push(ContentItem { id, kind, title, enabled: !raw.ends_with(OFF), present: true, size: e.metadata().map(|m| m.len()).unwrap_or(0), file_name: name, version: m.as_ref().map(|m| m.version.clone()).unwrap_or_default(), source: Source::Untracked, license: String::new(), sha512: String::new(), installed_at: 0, mod_id: m.map(|m| m.id), dependency: false, requires: vec![], incompatible: vec![], formats: r.pack_meta.map(|m| (m.min_format, m.max_format)), game_versions: vec![], loaders: vec![], fit: Fit::Unverified, conflicts: vec![] });
        }
    }
    let active = options::active_packs(paths, p);
    for i in items.iter_mut().filter(|i| i.kind == ContentKind::ResourcePack) { i.enabled = active.contains(&i.file_name); }
    let shader = crate::shaders::active(paths, p);
    for i in items.iter_mut().filter(|i| i.kind == ContentKind::Shader) { i.enabled = shader.as_ref() == Some(&i.file_name); }
    judge(paths, p, &mut items);
    items.sort_by_key(|i| i.title.to_lowercase());
    Ok(items)
}
/// Compare every item with the profile and with what mod authors declared. Reads files, runs nothing.
fn judge(paths: &Paths, p: &Profile, items: &mut [ContentItem]) {
    let format = pack_format(paths, p);
    let metas: Vec<Option<archive::ModMeta>> = items.iter().map(|i| if i.kind == ContentKind::Mod && i.present { report_of(&path_of(paths, p, i), i.kind).and_then(|r| r.mod_meta) } else { None }).collect();
    for (i, m) in items.iter_mut().zip(&metas) {
        if i.mod_id.is_none() { i.mod_id = m.as_ref().map(|m| m.id.clone()); }
        let t = crate::modrinth::Target { kind: i.kind, game: p.game_version.clone(), loader: p.loader.kind };
        i.fit = match i.kind {
            ContentKind::Mod if p.loader.kind == LoaderKind::Vanilla => Fit::No("This profile has no mod loader".into()),
            ContentKind::ResourcePack => match (i.formats, format) { (Some(_), Some(_)) if pack_fits(i, format) => Fit::Fits, (Some(_), Some(_)) => Fit::No("Made for a different Minecraft version. Textures may be missing or wrong.".into()), _ => Fit::Unverified },
            _ if !i.game_versions.is_empty() => if i.game_versions.contains(&t.game) && i.loaders.iter().any(|l| t.tags().contains(&l.as_str())) { Fit::Fits } else { Fit::No(format!("Made for {} on Minecraft {}", i.loaders.join(", "), i.game_versions.join(", ").chars().take(60).collect::<String>())) },
            _ => match m.as_ref().and_then(|m| m.minecraft.as_ref()) { Some(r) if !range_allows(r, &p.game_version) => Fit::No(format!("Its author asks for Minecraft {r}")), _ => Fit::Unverified },
        };
    }
    let on: Vec<usize> = (0..items.len()).filter(|n| metas[*n].is_some() && items[*n].enabled).collect();
    for &a in &on {
        let ma = metas[a].as_ref().unwrap();
        for &b in on.iter().filter(|b| **b != a) {
            let mb = metas[b].as_ref().unwrap();
            for (_, t) in declared(ma, mb) { for n in [a, b] { if !items[n].conflicts.contains(&t) { items[n].conflicts.push(t.clone()); } } }
            if a < b && ma.renderer && mb.renderer { let t = format!("{} and {} both replace the renderer. Only one of them can be on.", ma.name, mb.name); for n in [a, b] { items[n].conflicts.push(t.clone()); } }
        }
    }
}
/// What the author of `a` says about running next to `b`, and whether it certainly applies to this version.
pub(crate) fn declared(a: &archive::ModMeta, b: &archive::ModMeta) -> Vec<(bool, String)> {
    a.breaks.iter().filter(|(id, _)| *id == b.id).filter_map(|(_, range)| {
        let sure = range.trim() == "*" || version_in(range, &b.version) == Some(true);
        if !sure && version_in(range, &b.version) == Some(false) { return None; }
        Some((sure, format!("{} {} {}", a.name, if sure { "does not run with" } else { "may not run with" }, if sure { format!("{} {}", b.name, b.version) } else { format!("some versions of {} ({range})", b.name) })))
    }).collect()
}
/// Is a plain numeric version inside a range? `None` when either is written in a way we can't compare.
pub(crate) fn version_in(range: &str, version: &str) -> Option<bool> {
    let v = version.split(['+', '-']).next()?.trim_start_matches('v');
    let plain = |s: &str| !s.is_empty() && s.split('.').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    if !plain(v) || version.contains('-') { return None; }
    let ok = range.split("||").flat_map(str::split_whitespace).all(|t| t == "*" || plain(t.trim_start_matches(['>', '<', '=', '~', '^']).trim_end_matches(".x").split('+').next().unwrap_or("")));
    ok.then(|| range_allows(range, v))
}
fn sha16(s: &str) -> [u8; 16] { use sha2::Digest; sha2::Sha256::digest(s.as_bytes())[..16].try_into().unwrap() }

pub(crate) fn idle(paths: &Paths, p: &Profile) -> Result<()> { if crate::launch::running_pid(paths, p.id).is_some() { Err(Error::invalid("Close Minecraft first. It has these files open.")) } else { Ok(()) } }

pub fn set_enabled(paths: &Paths, p: &mut Profile, id: Uuid, on: bool) -> Result<()> {
    idle(paths, p)?;
    let i = list(paths, p)?.into_iter().find(|i| i.id == id).ok_or_else(|| Error::invalid("That item is no longer in the profile"))?;
    if i.enabled == on { return Ok(()); }
    match i.kind {
        ContentKind::Mod => {
            let mut to = i.clone();
            to.enabled = on;
            fs::rename(path_of(paths, p, &i), path_of(paths, p, &to)).map_err(|e| Error::io(format!("Could not switch {}", i.title), e))
        }
        ContentKind::ResourcePack => {
            let mut v = options::active_packs(paths, p);
            if on { v.push(i.file_name.clone()) } else { v.retain(|n| n != &i.file_name) }
            let force: Vec<String> = list(paths, p)?.into_iter().filter(|x| x.kind == ContentKind::ResourcePack && x.formats.is_some() && !pack_fits(x, pack_format(paths, p))).map(|x| x.file_name).collect();
            options::set_active_packs(paths, p, &v, &force)
        }
        // Iris uses one shader pack at a time, so switching one on switches the other off.
        ContentKind::Shader => crate::shaders::set(paths, p, on.then_some(i.file_name.as_str())),
        ContentKind::Modpack => Ok(()),
    }
}

/// Resource-pack format the profile's Minecraft version expects, if known.
pub fn pack_format(paths: &Paths, p: &Profile) -> Option<u32> {
    let jar = paths.versions().join(&p.game_version).join(format!("{}.jar", p.game_version));
    crate::install::jar_info(&jar).and_then(|i| i.1).or_else(|| crate::mojang::known_resource_format(&p.game_version))
}
pub fn pack_fits(i: &ContentItem, format: Option<u32>) -> bool { match (i.formats, format) { (Some((lo, hi)), Some(f)) => (lo..=hi).contains(&f), _ => true } }

/// Move an item to the recycle bin (or the profile's backup folder when that is not possible).
pub fn remove(paths: &Paths, p: &mut Profile, id: Uuid) -> Result<()> {
    idle(paths, p)?;
    let i = list(paths, p)?.into_iter().find(|i| i.id == id).ok_or_else(|| Error::invalid("That item is no longer in the profile"))?;
    if i.kind != ContentKind::Mod && i.enabled { set_enabled(paths, p, id, false)?; }
    let f = path_of(paths, p, &i);
    if i.present && (trash::delete(&f).is_err() || f.exists()) {
        let b = p.backups(paths).join(format!("removed-{}", now_unix()));
        fs::create_dir_all(&b).and_then(|_| fs::rename(&f, b.join(&i.file_name))).map_err(|e| Error::io(format!("Could not remove {}", i.title), e))?;
    }
    let mut m = load(paths, p)?;
    m.items.retain(|x| x.id != id);
    save(paths, p, &m)
}

/// Remove several items and nothing else. Returns the ones that stayed, with the reason.
pub fn remove_many(paths: &Paths, p: &mut Profile, ids: &[Uuid], ctx: &JobCtx) -> Result<Vec<(String, Error)>> {
    idle(paths, p)?;
    let names: std::collections::HashMap<Uuid, String> = list(paths, p)?.into_iter().map(|i| (i.id, i.title)).collect();
    ctx.stage("Moving to the recycle bin", 0, ids.len() as u64);
    let mut left = vec![];
    for id in ids {
        ctx.check()?;
        if let Some(n) = names.get(id) { if let Err(e) = remove(paths, p, *id) { left.push((n.clone(), e)); } }
        ctx.add_item();
    }
    Ok(left)
}

pub(crate) struct Staged { pub item: ContentItem, pub file: PathBuf, pub replaces: Option<ContentItem> }

/// Move verified files into the profile. If any step fails, everything is put back.
fn commit(paths: &Paths, p: &Profile, staged: Vec<Staged>) -> Result<()> {
    idle(paths, p)?;
    let mut m = load(paths, p)?;
    let before = m.clone();
    let backup = p.backups(paths).join(format!("content-{}", time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000));
    let mut undo: Vec<(PathBuf, PathBuf)> = vec![];
    let mut added: Vec<PathBuf> = vec![];
    let res = (|| {
        for s in &staged {
            if let Some(old) = &s.replaces {
                let from = path_of(paths, p, old);
                if from.exists() {
                    fs::create_dir_all(&backup).map_err(|e| Error::io("Could not create a backup", e))?;
                    let to = backup.join(from.file_name().unwrap());
                    fs::rename(&from, &to).map_err(|e| Error::io(format!("Could not back up {}", old.title), e))?;
                    undo.push((to, from));
                }
                m.items.retain(|i| i.id != old.id);
            }
            let dest = path_of(paths, p, &s.item);
            fs::create_dir_all(dest.parent().unwrap()).map_err(|e| Error::io("Could not create the folder", e))?;
            if dest.exists() { return Err(Error::invalid(format!("{} already exists in this profile", s.item.file_name))); }
            fs::rename(&s.file, &dest).or_else(|_| fs::copy(&s.file, &dest).map(drop)).map_err(|e| Error::io(format!("Could not install {}", s.item.title), e))?;
            added.push(dest);
            m.items.push(s.item.clone());
        }
        save(paths, p, &m)
    })();
    if res.is_err() {
        for a in added { let _ = fs::remove_file(a); }
        for (from, to) in undo.into_iter().rev() { let _ = fs::rename(from, to); }
        let _ = save(paths, p, &before);
    }
    res
}

/// Download, verify and scan everything in a reviewed plan into `dir`. Nothing in the profile changes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fetch(http: &Http, paths: &Paths, p: &Profile, plan: &Plan, installed: &[ContentItem], dir: &Path, threads: usize, ctx: &JobCtx) -> Result<Vec<Staged>> {
    if !plan.problems.is_empty() { return Err(Error::Invalid(plan.problems.join(" "))); }
    if (plan.target.game.as_str(), plan.target.loader) != (p.game_version.as_str(), p.loader.kind) { return Err(Error::invalid("The profile changed since this list was made. Open the project again.")); }
    crate::install::need_space(&p.game_dir(paths), plan.download_size())?;
    let sums: std::sync::Mutex<std::collections::HashMap<String, String>> = Default::default();
    ctx.stage("Downloading", plan.download_size(), plan.install.len() as u64);
    ctx.parts(plan.install.iter().map(|i| i.project.title.clone()));
    let places: Vec<usize> = (0..plan.install.len()).collect();
    parallel(ctx, &places, threads.min(4), |&n| { let i = &plan.install[n]; ctx.part(n, Part::Busy); let r = (|| {
        check_file_name(&i.file.filename)?;
        let e = Expect { size: Some(i.file.size), sha1: (i.file.hashes.sha1.len() == 40).then(|| i.file.hashes.sha1.clone()), sha256: None, sha512: (i.file.hashes.sha512.len() == 128).then(|| i.file.hashes.sha512.clone()) };
        if !e.has_hash() { return Err(Error::Integrity(format!("no checksum is published for {}", i.file.filename))); }
        let h = http.download(plan.from.service(), &i.file.url, &dir.join(&i.file.filename), dir, &e, ctx)?;
        sums.lock().unwrap_or_else(|e| e.into_inner()).insert(i.file.filename.clone(), h.sha512);
        Ok(())
    })(); ctx.part(n, match &r { Ok(()) => Part::Ready, Err(Error::Cancelled) => Part::Waiting, Err(e) => Part::Failed(e.to_string()) }); r })?;
    ctx.stage("Checking files", 0, plan.install.len() as u64);
    let sums = sums.into_inner().unwrap_or_else(|e| e.into_inner());
    let mut staged: Vec<Staged> = vec![];
    for (n, i) in plan.install.iter().enumerate() {
        ctx.check()?;
        let file = dir.join(&i.file.filename);
        let r = archive::inspect(&file, plan.target.kind.archive(), &Limits::pack()).inspect_err(|e| ctx.part(n, Part::Failed(e.to_string())))?;
        if plan.target.kind == ContentKind::Mod { crate::guard::refuse(&file).inspect_err(|e| ctx.part(n, Part::Failed(e.to_string())))?; }
        let replaces = i.replaces.as_ref().and_then(|(id, _)| installed.iter().find(|x| x.id == *id).cloned());
        if let Some(m) = &r.mod_meta {
            let twin = installed.iter().find(|x| x.enabled && x.mod_id.as_deref() == Some(&m.id) && Some(x.id) != replaces.as_ref().map(|r| r.id) && !plan.disable.iter().any(|d| d.0 == x.id));
            if let Some(t) = twin { return Err(Error::Invalid(format!("{} is already in this profile ({}). Remove that copy first: the game does not start with two.", t.title, t.source.label()))); }
            if staged.iter().any(|s| s.item.mod_id.as_deref() == Some(&m.id)) { return Err(Error::Invalid(format!("Two of these files contain the same mod ({})", m.name))); }
        }
        let deps = |k: DepKind| i.version.dependencies.iter().filter(|d| d.dependency_type == k).filter_map(|d| d.project_id.clone()).collect();
        staged.push(Staged {
            file,
            item: ContentItem {
                id: Uuid::new_v4(), kind: plan.target.kind, file_name: i.file.filename.clone(),
                // An updated mod keeps its on/off state.
                enabled: replaces.as_ref().is_none_or(|r| r.enabled) || plan.target.kind != ContentKind::Mod,
                present: true, title: archive::clean(&i.project.title), version: i.version.version_number.clone(),
                source: Source::Modrinth { project_id: i.project.id.clone(), version_id: i.version.id.clone(), file_url: i.file.url.clone(), page: i.project.page(plan.target.kind) },
                license: i.project.license.id.clone(), sha512: sums.get(&i.file.filename).cloned().unwrap_or_default(), size: i.file.size, installed_at: now_unix(),
                mod_id: r.mod_meta.map(|m| m.id), dependency: i.reason != crate::modrinth::Reason::Requested && replaces.as_ref().is_none_or(|r| r.dependency),
                requires: deps(DepKind::Required), incompatible: deps(DepKind::Incompatible), formats: r.pack_meta.map(|m| (m.min_format, m.max_format)), game_versions: i.version.game_versions.clone(), loaders: i.version.loaders.clone(), fit: Fit::Fits, conflicts: vec![],
            },
            replaces,
        });
        ctx.add_item();
    }
    Ok(staged)
}

/// Fetch a reviewed plan, then install it as one unit.
pub fn apply_plan(http: &Http, paths: &Paths, p: &mut Profile, plan: &Plan, threads: usize, ctx: &JobCtx) -> Result<()> {
    idle(paths, p)?;
    let st = paths.new_staging()?;
    let staged = fetch(http, paths, p, plan, &list(paths, p)?, &st.dir, threads, ctx)?;
    let swaps: Vec<(String, Option<String>, bool)> = staged.iter().filter_map(|s| s.replaces.as_ref().map(|r| (r.file_name.clone(), Some(s.item.file_name.clone()), r.enabled))).collect();
    ctx.stage("Installing", 0, 0);
    commit(paths, p, staged)?;
    for n in 0..plan.install.len() { ctx.part(n, Part::Installed); }
    follow(paths, p, plan.target.kind, &swaps)?;
    for (id, _) in &plan.disable { set_enabled(paths, p, *id, false)?; }
    for (id, _) in &plan.enable { set_enabled(paths, p, *id, true)?; }
    Ok(())
}
/// Keep the selected packs in step with their files. Each entry is the old name, the new one, and whether it was in use.
pub(crate) fn follow(paths: &Paths, p: &mut Profile, kind: ContentKind, swaps: &[(String, Option<String>, bool)]) -> Result<()> {
    if !swaps.iter().any(|s| s.2) { return Ok(()); }
    match kind {
        ContentKind::ResourcePack => {
            let v: Vec<String> = options::active_packs(paths, p).into_iter().filter_map(|n| match swaps.iter().find(|s| s.0 == n) { Some(s) => s.1.clone(), None => Some(n) }).collect();
            options::set_active_packs(paths, p, &v, &[])
        }
        ContentKind::Shader => match swaps.iter().find(|s| s.2) { Some(s) => crate::shaders::set(paths, p, s.1.as_deref()), None => Ok(()) },
        _ => Ok(()),
    }
}
pub fn page_url(kind: ContentKind, slug: &str) -> String { format!("https://modrinth.com/{}/{}", kind.modrinth(), url::form_urlencoded::byte_serialize(slug.as_bytes()).collect::<String>()) }

/// Result of looking at a local file before the player decides to install it.
#[derive(Clone, Debug)]
pub struct LocalFile { pub source: PathBuf, pub kind: ContentKind, pub file_name: String, pub destination: PathBuf, pub size: u64, pub sha512: String, pub title: String, pub version: String, pub report: Report, pub warnings: Vec<String> }

pub fn inspect_local(paths: &Paths, p: &Profile, file: &Path, kind: ContentKind) -> Result<LocalFile> {
    let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned();
    check_file_name(&name)?;
    let want = kind.extension();
    if !name.to_ascii_lowercase().ends_with(want) { return Err(Error::invalid(format!("{} have to be {want} files", match kind { ContentKind::Mod => "Mods", ContentKind::Shader => "Shader packs", _ => "Resource packs" }))); }
    let report = archive::inspect(file, kind.archive(), &Limits::pack())?;
    let destination = p.game_dir(paths).join(kind.folder()).join(&name);
    let mut warnings = vec![];
    if kind == ContentKind::Mod {
        crate::guard::refuse(file)?;
        if let Some(f) = crate::guard::scan(file) { warnings.push(format!("This may be a cheat client. {}. NorthstarClient will not start the game with it unless you allow it.", f.why)); }
    }
    let (mut title, mut version) = (name.clone(), String::new());
    if kind == ContentKind::Mod {
        if p.loader.kind == LoaderKind::Vanilla { return Err(Error::invalid("This profile has no mod loader. Edit it and choose Fabric or Quilt first.")); }
        match (&report.mod_meta, report.other_loader) {
            (Some(m), _) => {
                title = m.name.clone();
                version = m.version.clone();
                if m.loader == "Quilt" && p.loader.kind == LoaderKind::Fabric { return Err(Error::invalid("This is a Quilt mod. It does not run on Fabric.")); }
                if let Some(r) = &m.minecraft { if !range_allows(r, &p.game_version) { warnings.push(format!("The mod asks for Minecraft {r}, but this profile uses {}. The game may refuse to start.", p.game_version)); } }
            }
            (None, Some(l)) => return Err(Error::invalid(format!("This is a {l} mod. It does not run on {}.", p.loader.kind.name()))),
            (None, None) => return Err(Error::invalid("This JAR is not a Fabric or Quilt mod: it has no mod description file.")),
        }
        if report.native_code { warnings.push("It contains native code (DLL files), which some mods need for audio or rendering. Only continue if you trust the source.".into()); }
        warnings.push("Mods can run any code on your computer. NorthstarClient checks the file's structure, not what the mod does.".into());
    } else if let (Some(m), Some(f)) = (&report.pack_meta, pack_format(paths, p)) {
        if !(m.min_format..=m.max_format).contains(&f) { warnings.push(format!("Made for a different Minecraft version (pack format {}, this profile uses {f}). Textures may be missing or wrong.", if m.min_format == m.max_format { m.min_format.to_string() } else { format!("{}–{}", m.min_format, m.max_format) })); }
    }
    let (size, h) = hash_file(file)?;
    let existing = list(paths, p)?;
    if existing.iter().any(|i| i.kind == kind && i.file_name.eq_ignore_ascii_case(&name)) { return Err(Error::invalid(format!("{name} is already in this profile. Remove it first if you want to replace it."))); }
    if let Some(m) = &report.mod_meta { if let Some(o) = existing.iter().find(|i| i.enabled && i.mod_id.as_deref() == Some(&m.id)) { warnings.push(format!("{} is already installed. Two copies of the same mod stop the game from starting.", o.title)); } }
    Ok(LocalFile { source: file.into(), kind, file_name: name, destination, size, sha512: h.sha512, title, version, report, warnings })
}

/// Copy a reviewed local file into the profile. Refuses if the file changed since it was inspected.
pub fn install_local(paths: &Paths, p: &Profile, l: &LocalFile) -> Result<()> {
    let st = paths.new_staging()?;
    let tmp = st.dir.join(&l.file_name);
    fs::copy(&l.source, &tmp).map_err(|e| Error::io("Could not copy the file", e))?;
    if hash_file(&tmp)?.1.sha512 != l.sha512 { return Err(Error::Integrity("the file changed after it was checked".into())); }
    let item = ContentItem {
        id: Uuid::new_v4(), kind: l.kind, file_name: l.file_name.clone(), enabled: true, present: true, title: l.title.clone(), version: l.version.clone(),
        source: Source::Local { original_name: l.file_name.clone() }, license: String::new(), sha512: l.sha512.clone(), size: l.size, installed_at: now_unix(),
        mod_id: l.report.mod_meta.as_ref().map(|m| m.id.clone()), dependency: false, requires: vec![], incompatible: vec![], formats: l.report.pack_meta.as_ref().map(|m| (m.min_format, m.max_format)), game_versions: vec![], loaders: vec![], fit: Fit::Unverified, conflicts: vec![],
    };
    commit(paths, p, vec![Staged { item, file: tmp, replaces: None }])
}

/// Evaluate the simple version ranges used in fabric.mod.json. Unknown syntax counts as allowed, because
/// the loader itself makes the final decision.
pub fn range_allows(range: &str, game: &str) -> bool {
    let nums = |s: &str| -> Option<Vec<u32>> { s.trim_end_matches('-').split('.').map(|p| p.parse().ok()).collect() };
    let Some(g) = nums(game) else { return true };
    let pad = |mut v: Vec<u32>| { v.resize(4, 0); v };
    let one = |t: &str| -> bool {
        if t == "*" { return true; }
        let (op, v) = [">=", "<=", "~", "^", ">", "<", "="].iter().find_map(|o| t.strip_prefix(o).map(|r| (*o, r))).unwrap_or(("=", t));
        let exclusive_pre = v.ends_with('-');
        let v = v.split(['+', '-']).next().unwrap_or(v);
        if let Some(prefix) = v.strip_suffix(".x").or(v.strip_suffix(".*")) { return nums(prefix).is_none_or(|p| g.starts_with(&p)); }
        let Some(n) = nums(v) else { return true };
        let (a, b) = (pad(g.clone()), pad(n.clone()));
        match op { ">=" => a >= b, "<=" => a <= b, ">" => a > b, "<" => a < b || exclusive_pre && a < b, "~" => a >= b && g.iter().take(2.min(n.len())).eq(n.iter().take(2)), "^" => a >= b && a[0] == b[0], _ => a == b }
    };
    range.split(" or ").flat_map(|r| r.split("||")).any(|alt| alt.split_whitespace().all(one))
}

#[cfg(test)]
mod tests {
    use super::{range_allows as ok, version_in};
    #[test]
    fn declared_conflicts_need_comparable_versions() {
        assert_eq!(version_in("<=0.8.11", "0.8.7+mc26.4"), Some(true));
        assert_eq!(version_in("<0.8", "0.8.7"), Some(false));
        assert_eq!((version_in("<1.0", "1.0-beta.2"), version_in("what", "1.0"), version_in("<1.0", "r12")), (None, None, None));
    }
    #[test]
    fn minecraft_ranges() {
        assert!(ok(">=1.21 <1.21.2", "1.21.1") && !ok(">=1.21 <1.21.2", "1.21.4"));
        assert!(ok("~1.21", "1.21.11") && !ok("~1.21", "1.20.1"));
        assert!(ok("1.20.x", "1.20.4") && ok("1.21 or 1.21.1", "1.21.1") && !ok("1.21", "26.4"));
        assert!(ok("*", "26.4") && ok(">=26.1-", "26.4") && ok("something odd", "26.4"));
    }
}
