//! Restore points: the mods, packs and mod settings of one profile before a change, and the way back to them.
//! Mod and pack files are linked, not copied, where the drive allows it, so a point needs almost no space.
use crate::crash;
use crate::content::{self, ContentItem, ContentKind, Manifest};
use crate::error::{Error, Result};
use crate::launch::Exit;
use crate::loaders::Loader;
use crate::options;
use crate::paths::{Paths, check_file_name, now_unix, read_json, write_json};
use crate::profile::{self, Profile};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Older points are cleared away when a new one is made.
pub const KEEP: usize = 10;
const FOLDERS: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];
const CONFIG: &str = "config";
/// Larger config folders are left out, so that a point stays quick to make.
const CONFIG_MAX: u64 = 300 << 20;
/// Game options that belong to the packs and the renderer. All others stay as they are.
const KEYS: [&str; 3] = ["resourcePacks", "incompatibleResourcePacks", crate::renderer::GraphicsApi::KEY];
/// A start that lasts this long counts as working, even when the game crashes later.
const WORKS_AFTER: u64 = 180;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry { pub kind: ContentKind, pub title: String, pub version: String, pub file: String, pub on: bool }
impl From<&ContentItem> for Entry { fn from(i: &ContentItem) -> Self { Entry { kind: i.kind, title: i.title.clone(), version: i.version.clone(), file: i.file_name.clone(), on: i.enabled } } }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Point {
    pub id: String,
    pub created: i64,
    /// What was about to happen, for example "Update 3 mods".
    pub reason: String,
    pub game: String,
    #[serde(default)] pub snapshot: bool,
    pub loader: Loader,
    pub items: Vec<Entry>,
    /// Whether the config folder is part of it.
    pub config: bool,
    manifest: Manifest,
    options: Vec<(String, Option<String>)>,
    trial: Option<crate::renderer::Trial>,
    /// Size and change date of every linked file, so that a file that was rewritten in place is noticed.
    files: Vec<(String, u64, i64)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct State {
    /// The profile as it was before the first change that has not been proven by a working start.
    #[serde(default)] pub untested: Option<String>,
    /// Mods were switched off to find a fault, and the player has not decided yet.
    #[serde(default)] pub review: Option<String>,
    /// The last start of the profile with its mods failed.
    #[serde(default)] pub failed: bool,
    /// What was installed at the last start that worked.
    #[serde(default)] pub good: Option<(i64, Vec<Entry>)>,
    /// A rollback that has not finished, and whether it includes the config folder.
    #[serde(default)] restoring: Option<(String, bool)>,
}

fn state_file(paths: &Paths, p: &Profile) -> PathBuf { p.dir(paths).join("rescue.json") }
pub fn state(paths: &Paths, p: &Profile) -> State { read_json(&state_file(paths, p)).unwrap_or_default() }
fn set(paths: &Paths, p: &Profile, s: &State) -> Result<()> { write_json(&state_file(paths, p), s) }
fn folder(paths: &Paths, p: &Profile, id: &str) -> Result<PathBuf> { Ok(p.backups(paths).join(check_file_name(id)?)) }
fn entries(paths: &Paths, p: &Profile) -> Result<Vec<Entry>> { Ok(content::list(paths, p)?.iter().filter(|i| i.present).map(Entry::from).collect()) }
fn time_of(m: &fs::Metadata) -> i64 { m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0) }

pub fn point(paths: &Paths, p: &Profile, id: &str) -> Result<Point> { read_json(&folder(paths, p, id)?.join("point.json")) }
/// All points of a profile, newest first.
pub fn list(paths: &Paths, p: &Profile) -> Vec<Point> {
    let mut v: Vec<Point> = fs::read_dir(p.backups(paths)).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("restore-")).filter_map(|n| point(paths, p, &n).ok()).collect();
    v.sort_by(|a, b| b.id.cmp(&a.id));
    v
}

/// `copy`: real copies, for files that programs change in place.
fn tree(from: &Path, to: &Path, copy: bool) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    if !from.exists() { return Ok(()); }
    for e in fs::read_dir(from)? {
        let e = e?;
        let (d, t) = (to.join(e.file_name()), e.file_type()?);
        if t.is_dir() { tree(&e.path(), &d, true)?; } else if t.is_file() && (copy || fs::hard_link(e.path(), &d).is_err()) { fs::copy(e.path(), &d)?; }
    }
    Ok(())
}
fn stamps(d: &Path) -> Vec<(String, u64, i64)> {
    let mut v = vec![];
    for f in FOLDERS { for e in fs::read_dir(d.join(f)).into_iter().flatten().flatten() { if let Some(m) = fs::metadata(e.path()).ok().filter(|m| m.is_file()) { v.push((format!("{f}/{}", e.file_name().to_string_lossy()), m.len(), time_of(&m))); } } }
    v
}
fn weigh(d: &Path) -> u64 { fs::read_dir(d).into_iter().flatten().flatten().map(|e| match e.file_type() { Ok(t) if t.is_dir() => weigh(&e.path()), Ok(t) if t.is_file() => e.metadata().map(|m| m.len()).unwrap_or(0), _ => 0 }).sum() }

/// Keep the profile as it is now. Call it right before mods or packs change.
pub fn create(paths: &Paths, p: &Profile, reason: &str) -> Result<Point> {
    let pt = save(paths, p, reason)?;
    let mut s = state(paths, p);
    if s.untested.is_none() { s.untested = Some(pt.id.clone()); }
    set(paths, p, &s)?;
    tidy(paths, p, &s);
    Ok(pt)
}
fn save(paths: &Paths, p: &Profile, reason: &str) -> Result<Point> {
    content::idle(paths, p)?;
    let (game, io) = (p.game_dir(paths), |e| Error::io("Could not make a restore point, so nothing was changed", e));
    fs::create_dir_all(p.backups(paths)).map_err(io)?;
    let mut n = time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000;
    while p.backups(paths).join(format!("restore-{n}")).exists() { n += 1; }
    let id = format!("restore-{n}");
    let (dir, config) = (p.backups(paths).join(&id), weigh(&game.join(CONFIG)) <= CONFIG_MAX);
    let res = (|| {
        for f in FOLDERS { tree(&game.join(f), &dir.join(f), false).map_err(io)?; }
        if config { tree(&game.join(CONFIG), &dir.join(CONFIG), true).map_err(io)?; }
        let o = options::load(paths, p);
        let pt = Point {
            id: id.clone(), created: now_unix(), reason: reason.into(), game: p.game_version.clone(), snapshot: p.snapshot, loader: p.loader.clone(), items: entries(paths, p)?, config, manifest: content::manifest(paths, p)?,
            options: KEYS.iter().map(|k| (k.to_string(), o.get(k).map(str::to_owned))).collect(), trial: p.renderer_trial.clone(), files: stamps(&dir),
        };
        // Written last: a point without this file does not count.
        write_json(&dir.join("point.json"), &pt)?;
        Ok(pt)
    })();
    if res.is_err() { let _ = fs::remove_dir_all(&dir); }
    res
}
fn tidy(paths: &Paths, p: &Profile, s: &State) {
    let used = |id: &String| s.untested.as_ref() == Some(id) || s.review.as_ref() == Some(id) || s.restoring.as_ref().is_some_and(|r| &r.0 == id);
    for old in list(paths, p).iter().skip(KEEP).filter(|x| !used(&x.id)) { if let Ok(d) = folder(paths, p, &old.id) { let _ = fs::remove_dir_all(d); } }
}

/// What going back to this point would change, one line per item.
pub fn diff(p: &Profile, pt: &Point, items: &[ContentItem]) -> Vec<String> {
    let now: Vec<Entry> = items.iter().filter(|i| i.present).map(Entry::from).collect();
    let mut v = vec![];
    if (&pt.game, &pt.loader) != (&p.game_version, &p.loader) { v.push(format!("Use Minecraft {} with {} again, instead of {} with {}", pt.game, pt.loader.label(), p.game_version, p.loader.label())); }
    let label = |e: &Entry| format!("{} {}", e.title, e.version).trim().to_owned();
    let back = |o: &Entry, n: &Entry| if n.version != o.version && !n.version.is_empty() && !o.version.is_empty() { format!("{}: {} back to {}", o.title, n.version, o.version) } else { format!("{} back to {}", n.file, o.file) };
    let (mut left, mut rest): (Vec<&Entry>, Vec<&Entry>) = (now.iter().collect(), vec![]);
    for o in &pt.items {
        let Some(i) = left.iter().position(|n| n.kind == o.kind && n.file == o.file) else { rest.push(o); continue };
        let n = left.remove(i);
        if n.version != o.version { v.push(back(o, n)); } else if n.on != o.on { v.push(format!("Switch {} {}", if o.on { "on" } else { "off" }, label(o))); }
    }
    // The same mod under a new file name is an update, not two changes.
    for o in rest { match left.iter().position(|n| n.kind == o.kind && n.title == o.title) { Some(i) => v.push(back(o, left.remove(i))), None => v.push(format!("Put back {}", label(o))) } }
    v.extend(left.iter().map(|n| format!("Take out {}", label(n))));
    v
}

/// Go back to a point. The state before that is kept as a new point, so this can be undone too.
pub fn roll_back(paths: &Paths, p: &mut Profile, id: &str, config: bool) -> Result<()> {
    let _g = crate::pending::hold();
    content::idle(paths, p)?;
    recover(paths, p)?;
    let pt = point(paths, p, id)?;
    intact(&folder(paths, p, id)?, &pt)?;
    let before = save(paths, p, "Return to an earlier state")?;
    let config = config && pt.config && before.config;
    let mut s = state(paths, p);
    s.restoring = Some((pt.id.clone(), config));
    set(paths, p, &s)?;
    if let Err(e) = put_back(paths, p, &pt, config) {
        // Nothing moved, or everything was moved back.
        s.restoring = None;
        set(paths, p, &s)?;
        return Err(e);
    }
    finish(paths, p)?;
    tidy(paths, p, &state(paths, p));
    Ok(())
}
fn finish(paths: &Paths, p: &Profile) -> Result<()> { let mut s = state(paths, p); (s.restoring, s.untested, s.review, s.failed) = (None, None, None, false); set(paths, p, &s) }
pub fn interrupted(paths: &Paths, p: &Profile) -> bool { state(paths, p).restoring.is_some() }
/// Finish a rollback that was cut off, for example by a power failure.
pub fn recover(paths: &Paths, p: &mut Profile) -> Result<()> {
    let Some((id, config)) = state(paths, p).restoring else { return Ok(()) };
    let pt = point(paths, p, &id)?;
    put_back(paths, p, &pt, config)?;
    finish(paths, p)
}
fn intact(dir: &Path, pt: &Point) -> Result<()> {
    let now: HashMap<String, (u64, i64)> = stamps(dir).into_iter().map(|s| (s.0, (s.1, s.2))).collect();
    match pt.files.iter().find(|f| now.get(&f.0) != Some(&(f.1, f.2))) { Some(f) => Err(Error::Integrity(format!("{} was changed or removed after the restore point was made", f.0))), None => Ok(()) }
}
/// Swap whole folders, so that a program that has one file open stops the change before it starts.
fn put_back(paths: &Paths, p: &mut Profile, pt: &Point, config: bool) -> Result<()> {
    let (dir, game) = (folder(paths, p, &pt.id)?, p.game_dir(paths));
    let busy = |e| Error::io("Could not put the files back. Close programs that use the profile's folders", e);
    let all: Vec<&str> = FOLDERS.into_iter().chain(config.then_some(CONFIG)).collect();
    let (fresh, old) = (|f: &str| game.join(format!(".northstar-new-{f}")), |f: &str| game.join(format!(".northstar-old-{f}")));
    for f in &all {
        if fresh(f).exists() { fs::remove_dir_all(fresh(f)).map_err(busy)?; }
        tree(&dir.join(f), &fresh(f), *f == CONFIG).map_err(busy)?;
    }
    let swap = |f: &str| -> std::io::Result<()> {
        let cur = game.join(f);
        if cur.exists() {
            if old(f).exists() { fs::remove_dir_all(old(f))?; }
            fs::rename(&cur, old(f))?;
        }
        fs::rename(fresh(f), &cur).inspect_err(|_| if old(f).exists() { let _ = fs::rename(old(f), &cur); })
    };
    for (n, f) in all.iter().enumerate() {
        let Err(e) = swap(f) else { continue };
        for d in &all[..n] { let _ = fs::remove_dir_all(game.join(d)); if old(d).exists() { let _ = fs::rename(old(d), game.join(d)); } }
        for f in &all { let _ = fs::remove_dir_all(fresh(f)); }
        return Err(busy(e));
    }
    content::save_manifest(paths, p, &pt.manifest)?;
    (p.game_version, p.snapshot, p.loader, p.renderer_trial) = (pt.game.clone(), pt.snapshot, pt.loader.clone(), pt.trial.clone());
    profile::save(paths, p)?;
    let now = options::load(paths, p);
    let edits: Vec<_> = pt.options.iter().filter(|(k, v)| now.get(k) != v.as_deref()).cloned().collect();
    if !edits.is_empty() { options::change(paths, p, &edits)?; }
    for f in &all { let _ = fs::remove_dir_all(old(f)); }
    Ok(())
}

/// Note how a normal start ended. A player who force-closed the game has proven nothing.
pub fn after_exit(paths: &Paths, p: &Profile, e: &Exit, forced: bool) -> Result<()> {
    let mut s = state(paths, p);
    if !e.crashed() || e.seconds >= WORKS_AFTER && !crash::before_start(paths, p) { (s.untested, s.failed, s.good) = (None, false, Some((now_unix(), entries(paths, p)?))); } else if !forced { s.failed = true; } else { return Ok(()); }
    set(paths, p, &s)
}
/// Mods that were added, updated or switched on since the last start that worked.
pub fn changed(paths: &Paths, p: &Profile, items: &[ContentItem]) -> HashMap<Uuid, String> {
    let s = state(paths, p);
    // Without a working start, the state before the first untested change is the best comparison.
    let Some(old) = s.good.map(|g| g.1).or_else(|| s.untested.and_then(|id| point(paths, p, &id).ok()).map(|p| p.items)) else { return HashMap::new() };
    items.iter().filter(|i| i.kind == ContentKind::Mod && i.present && i.enabled).filter_map(|i| {
        let was = old.iter().find(|o| o.kind == i.kind && o.file == i.file_name).or_else(|| old.iter().find(|o| o.kind == i.kind && o.title == i.title));
        let t = match was {
            None => "Added since the last start that worked".into(),
            Some(o) if o.version != i.version => format!("Changed from {} to {} since the last start that worked", o.version, i.version),
            Some(o) if !o.on => "Switched on since the last start that worked".into(),
            _ => return None,
        };
        Some((i.id, t))
    }).collect()
}
/// Switch some mods off to find a fault. The list from before stays until the player decides.
pub fn switch_off(paths: &Paths, p: &mut Profile, ids: &[Uuid]) -> Result<()> {
    let _g = crate::pending::hold();
    content::idle(paths, p)?;
    let pt = create(paths, p, &format!("Switch off {} mod{} for a test", ids.len(), if ids.len() == 1 { "" } else { "s" }))?;
    for (n, id) in ids.iter().enumerate() {
        if let Err(e) = content::set_enabled(paths, p, *id, false) { for id in &ids[..n] { let _ = content::set_enabled(paths, p, *id, true); } return Err(e); }
    }
    let mut s = state(paths, p);
    if s.review.is_none() { s.review = Some(pt.id); }
    s.failed = false;
    set(paths, p, &s)
}
/// The player keeps the changed list. The point stays available.
pub fn keep(paths: &Paths, p: &Profile) -> Result<()> { let mut s = state(paths, p); s.review = None; set(paths, p, &s) }
