//! Changes that wait for a restart. While Minecraft runs, its mod files are never touched: new files are downloaded
//! and checked in a staging folder, removals are only written down. Everything is applied as one unit after the game
//! has closed and before it starts again, and put back if any step or the check afterwards fails.
use crate::archive::{self, Limits};
use crate::content::{self, ContentItem, ContentKind, Staged};
use crate::error::{Error, Result};
use crate::jobs::JobCtx;
use crate::loaders::LoaderKind;
use crate::modrinth::{Plan, Reason};
use crate::net::{Http, hash_file};
use crate::paths::{Paths, check_file_name, copy_tree, now_unix, read_json, write_json};
use crate::profile::Profile;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use uuid::Uuid;

/// An installed item that is going away, is being replaced, or is being switched on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Existing { pub id: Uuid, pub kind: ContentKind, pub title: String, pub version: String, pub file_name: String }
impl From<&ContentItem> for Existing { fn from(i: &ContentItem) -> Self { Existing { id: i.id, kind: i.kind, title: i.title.clone(), version: i.version.clone(), file_name: i.file_name.clone() } } }

/// A downloaded and checked file that waits in the staging folder. Its ID is the one it keeps once installed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Add { pub item: ContentItem, /// New versions of a mod that is switched off stay off.
    pub on: bool, pub why: String, pub replaces: Option<Existing> }

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Queue {
    pub schema: u32,
    /// What the files were chosen for. A profile that changed since then is not touched.
    pub game: String, pub loader: LoaderKind,
    pub add: Vec<Add>, pub remove: Vec<Existing>, pub enable: Vec<Existing>,
    /// Why the last attempt was undone. It is not tried again until the player asks for it or changes the queue.
    #[serde(default)] pub failed: Option<String>,
}
impl Queue {
    fn new(p: &Profile) -> Self { Queue { schema: 1, game: p.game_version.clone(), loader: p.loader.kind, add: vec![], remove: vec![], enable: vec![], failed: None } }
    pub fn len(&self) -> usize { self.add.len() + self.remove.len() + self.enable.len() }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
}

/// What happened the last time the queue was applied.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome { pub at: i64, pub added: Vec<String>, pub removed: Vec<String>, pub error: Option<String>, /// Folder in the profile's backups with everything that was taken out.
    pub backup: Option<String> }

static LOCK: Mutex<()> = Mutex::new(());
/// Held while the queue or the files it talks about change, and while a game starts.
pub struct Held(#[allow(dead_code)] MutexGuard<'static, ()>);
pub fn hold() -> Held { Held(LOCK.lock().unwrap_or_else(|e| e.into_inner())) }

fn dir(paths: &Paths, p: &Profile) -> PathBuf { p.dir(paths).join("pending") }
fn queue_file(paths: &Paths, p: &Profile) -> PathBuf { dir(paths, p).join("queue.json") }
fn staged_file(paths: &Paths, p: &Profile, a: &Add) -> PathBuf { dir(paths, p).join("files").join(format!("{}{}", a.item.id, a.item.kind.extension())) }

/// Whether there is anything to apply or to finish.
pub fn any(paths: &Paths, p: &Profile) -> bool { queue_file(paths, p).exists() || dir(paths, p).join("applying.json").exists() }
pub fn load(paths: &Paths, p: &Profile) -> Result<Queue> { let f = queue_file(paths, p); if f.exists() { read_json(&f) } else { Ok(Queue::new(p)) } }
pub fn last(paths: &Paths, p: &Profile) -> Option<Outcome> { read_json(&dir(paths, p).join("last.json")).ok() }
fn save(paths: &Paths, p: &Profile, q: &Queue) -> Result<()> {
    let files = dir(paths, p).join("files");
    if q.is_empty() { let _ = fs::remove_file(queue_file(paths, p)); let _ = fs::remove_dir_all(&files); return Ok(()); }
    write_json(&queue_file(paths, p), q)?;
    // Files that nothing refers to any more.
    let keep: Vec<PathBuf> = q.add.iter().map(|a| staged_file(paths, p, a)).collect();
    for e in fs::read_dir(&files).into_iter().flatten().flatten() { if !keep.contains(&e.path()) { let _ = fs::remove_file(e.path()); } }
    Ok(())
}

/// The profile as it will be after the next restart. New choices are resolved against this.
pub fn after(paths: &Paths, p: &Profile) -> Result<Vec<ContentItem>> { Ok(merged(content::list(paths, p)?, &load(paths, p)?)) }
fn merged(mut now: Vec<ContentItem>, q: &Queue) -> Vec<ContentItem> {
    now.retain(|i| !q.remove.iter().chain(q.add.iter().filter_map(|a| a.replaces.as_ref())).any(|r| r.id == i.id));
    for i in &mut now { if q.enable.iter().any(|e| e.id == i.id) { i.enabled = true; } }
    now.extend(q.add.iter().map(|a| { let mut i = a.item.clone(); (i.enabled, i.present) = (a.on, true); i }));
    now
}

/// Reasons why this set can't be used together. `adds` are the queued items to look at.
fn clashes(all: &[ContentItem], adds: &[Add]) -> Vec<String> {
    let mut v = vec![];
    for a in adds.iter().map(|a| &a.item) {
        for o in all.iter().filter(|o| o.id != a.id && o.kind == a.kind) {
            if o.file_name.eq_ignore_ascii_case(&a.file_name) { v.push(format!("{} and {} use the same file name ({})", a.title, o.title, a.file_name)); }
            else if o.enabled && a.mod_id.is_some() && a.mod_id == o.mod_id { v.push(format!("{} is in this profile twice ({} and {})", a.title, o.file_name, a.file_name)); }
            else if o.enabled && [(a, o), (o, a)].iter().any(|(x, y)| y.project_id().is_some_and(|id| x.incompatible.iter().any(|i| i == id))) { v.push(format!("{} does not work together with {}", a.title, o.title)); }
        }
        for need in &a.requires { if !all.iter().any(|o| o.enabled && o.project_id() == Some(need)) && !covered(all, a) { v.push(format!("{} needs another mod that would be missing", a.title)); } }
    }
    v.sort();
    v.dedup();
    v
}
/// A requirement can also be met by a file from another source, which carries no project ID.
fn covered(all: &[ContentItem], a: &ContentItem) -> bool { a.kind != ContentKind::Mod || all.iter().any(|o| o.enabled && o.id != a.id && o.kind == ContentKind::Mod && o.project_id().is_none()) }

/// Download and check the files of a plan the player has agreed to, and queue them. The profile itself stays as it is.
pub fn queue_install(http: &Http, paths: &Paths, p: &Profile, plan: &Plan, threads: usize, ctx: &JobCtx) -> Result<()> {
    if plan.install.is_empty() && plan.enable.is_empty() { return Err(Error::invalid("There is nothing to download")); }
    let st = paths.new_staging()?;
    let staged: Vec<Staged> = content::fetch(http, paths, p, plan, &after(paths, p)?, &st.dir, threads, ctx)?;
    ctx.stage("Adding to pending changes", 0, 0);
    let _g = hold();
    let mut q = load(paths, p)?;
    if (q.game.as_str(), q.loader) != (p.game_version.as_str(), p.loader.kind) { return Err(Error::invalid("The pending changes were made for another Minecraft version. Cancel them first.")); }
    let now = content::list(paths, p)?;
    let mut fresh = vec![];
    for (s, i) in staged.iter().zip(&plan.install) {
        let same = q.add.iter().find(|a| a.item.project_id() == s.item.project_id() && a.item.kind == s.item.kind);
        if let Some(a) = same { return Err(Error::Invalid(format!("{} {} is already in the pending changes. Cancel it first to choose another version.", a.item.title, a.item.version))); }
        // What it replaces has to be a real file, not something that is only queued.
        let replaces = match &s.replaces { Some(r) => Some(Existing::from(now.iter().find(|x| x.id == r.id).ok_or_else(|| Error::invalid(format!("{} changed in the meantime. Look at it again.", r.title)))?)), None => None };
        let why = match &i.reason { Reason::Requested => "You chose it".into(), Reason::RequiredBy(w) => format!("{w} needs it"), Reason::OptionalFor(w) => format!("Optional for {w}") };
        fresh.push(Add { on: s.item.enabled, item: s.item.clone(), why, replaces });
    }
    q.add.extend(fresh.iter().cloned());
    for (id, t) in &plan.enable { if let Some(i) = now.iter().find(|i| i.id == *id && !i.enabled) { if !q.enable.iter().any(|e| e.id == *id) { q.enable.push(i.into()); } } else { return Err(Error::Invalid(format!("{t} changed in the meantime. Look at it again."))); } }
    if let Some(c) = clashes(&merged(now.clone(), &q), &fresh).first() { return Err(Error::Invalid(format!("{c}."))); }
    // What the authors say inside the files is only known now that they are here.
    let left = merged(now, &q);
    let metas: Vec<(bool, archive::ModMeta)> = left.iter().filter(|i| i.enabled && i.kind == ContentKind::Mod).filter_map(|i| {
        let fresh_file = staged.iter().find(|s| s.item.id == i.id).map(|s| s.file.clone());
        let f = fresh_file.clone().or_else(|| q.add.iter().find(|a| a.item.id == i.id).map(|a| staged_file(paths, p, a))).unwrap_or_else(|| content::path_of(paths, p, i));
        Some((fresh_file.is_some(), content::report_of(&f, i.kind)?.mod_meta?))
    }).collect();
    for (na, a) in &metas { for (nb, b) in &metas { if (*na || *nb) && a.id != b.id {
        if a.renderer && b.renderer { return Err(Error::Invalid(format!("{} and {} both replace the renderer. Only one of them can be on.", a.name, b.name))); }
        if let Some((_, t)) = content::declared(a, b).into_iter().find(|d| d.0) { return Err(Error::Invalid(format!("{t}. Remove that one first if you want this one."))); }
    } } }
    let files = dir(paths, p).join("files");
    fs::create_dir_all(&files).map_err(|e| Error::io("Could not create the staging folder", e))?;
    for (s, a) in staged.iter().zip(&fresh) { let to = staged_file(paths, p, a); fs::rename(&s.file, &to).or_else(|_| fs::copy(&s.file, &to).map(drop)).map_err(|e| Error::io(format!("Could not keep {}", s.item.title), e))?; }
    q.failed = None;
    save(paths, p, &q)?;
    for n in 0..plan.install.len() { ctx.part(n, crate::jobs::Part::Installed); }
    Ok(())
}

/// What removing some items means, shown before anything is queued.
#[derive(Clone, Debug, Default)]
pub struct Removal { pub items: Vec<Existing>, /// Things that stay behind and may stop working.
    pub warnings: Vec<String>, /// Libraries that nothing else uses afterwards. They stay unless the player adds them.
    pub unused: Vec<Existing> }
pub fn plan_removal(paths: &Paths, p: &Profile, ids: &[Uuid]) -> Result<Removal> {
    let (now, q) = (content::list(paths, p)?, load(paths, p)?);
    let mut r = Removal::default();
    for id in ids {
        let i = now.iter().find(|i| i.id == *id).ok_or_else(|| Error::invalid("That item is not installed any more"))?;
        if let Some(a) = q.add.iter().find(|a| a.replaces.as_ref().is_some_and(|r| r.id == *id)) { return Err(Error::Invalid(format!("{} is about to be replaced by {}. Cancel that first.", i.title, a.item.version))); }
        if !q.remove.iter().any(|x| x.id == *id) && !r.items.iter().any(|x| x.id == *id) { r.items.push(i.into()); }
    }
    let gone: Vec<&ContentItem> = now.iter().filter(|i| r.items.iter().any(|x| x.id == i.id)).collect();
    let mut then = q.clone();
    then.remove.extend(r.items.iter().cloned());
    then.enable.retain(|e| !ids.contains(&e.id));
    let left = merged(now.clone(), &then);
    let needs = |o: &ContentItem, g: &ContentItem| o.kind == g.kind && (g.project_id().is_some_and(|id| o.requires.iter().any(|r| r == id)) || g.mod_id.as_ref().is_some_and(|id| depends(paths, p, o).contains(id)));
    for g in &gone { for o in left.iter().filter(|o| o.enabled && needs(o, g)) { r.warnings.push(format!("{} needs {}. Minecraft may not start without it.", o.title, g.title)); } }
    r.unused = left.iter().filter(|l| l.dependency && gone.iter().any(|g| needs(g, l)) && !left.iter().any(|o| o.id != l.id && needs(o, l))).map(Existing::from).collect();
    r.unused.retain(|u| now.iter().any(|i| i.id == u.id));
    Ok(r)
}
/// Mod IDs that the file itself asks for.
fn depends(paths: &Paths, p: &Profile, i: &ContentItem) -> Vec<String> { if i.kind != ContentKind::Mod { return vec![]; } content::report_of(&content::path_of(paths, p, i), i.kind).and_then(|r| r.mod_meta).map(|m| m.depends).unwrap_or_default() }

pub fn queue_removal(paths: &Paths, p: &Profile, items: &[Existing]) -> Result<()> {
    let _g = hold();
    let (mut q, now) = (load(paths, p)?, content::list(paths, p)?);
    for i in items {
        if !now.iter().any(|x| x.id == i.id && x.file_name == i.file_name) { return Err(Error::Invalid(format!("{} changed in the meantime. Look at it again.", i.title))); }
        if q.add.iter().any(|a| a.replaces.as_ref().is_some_and(|r| r.id == i.id)) { return Err(Error::Invalid(format!("{} is about to be replaced. Cancel that first.", i.title))); }
        if !q.remove.iter().any(|x| x.id == i.id) { q.remove.push(i.clone()); }
        q.enable.retain(|e| e.id != i.id);
    }
    if let Some(c) = clashes(&merged(now, &q), &q.add).first() { return Err(Error::Invalid(format!("{c}, and it is in the pending changes."))); }
    q.failed = None;
    save(paths, p, &q)
}

/// Take items out of the queue. Queued files that can't do without them, and libraries that were only queued for
/// them, go too. Returns the names of everything that was cancelled.
pub fn cancel(paths: &Paths, p: &Profile, ids: &[Uuid]) -> Result<Vec<String>> {
    let _g = hold();
    let mut q = load(paths, p)?;
    let mut out: Vec<String> = q.remove.iter().chain(&q.enable).filter(|e| ids.contains(&e.id)).map(|e| e.title.clone()).collect();
    q.remove.retain(|e| !ids.contains(&e.id));
    q.enable.retain(|e| !ids.contains(&e.id));
    let mut drop: Vec<Uuid> = q.add.iter().filter(|a| ids.contains(&a.item.id)).map(|a| a.item.id).collect();
    loop {
        let before = drop.len();
        let gone: Vec<&Add> = q.add.iter().filter(|a| drop.contains(&a.item.id)).collect();
        let needs = |a: &Add, b: &Add| b.item.project_id().is_some_and(|id| a.item.requires.iter().any(|r| r == id));
        let more: Vec<Uuid> = q.add.iter().filter(|a| !drop.contains(&a.item.id)).filter(|a| {
            gone.iter().any(|g| needs(a, g)) || a.item.dependency && gone.iter().any(|g| needs(g, a)) && !q.add.iter().any(|o| !drop.contains(&o.item.id) && needs(o, a))
        }).map(|a| a.item.id).collect();
        drop.extend(more);
        if drop.len() == before { break; }
    }
    out.extend(q.add.iter().filter(|a| drop.contains(&a.item.id)).map(|a| a.item.title.clone()));
    q.add.retain(|a| !drop.contains(&a.item.id));
    if q.add.is_empty() { q.enable.clear(); }
    if let Some(c) = clashes(&merged(content::list(paths, p)?, &q), &q.add).first() { return Err(Error::Invalid(format!("{c}. Cancel that one too."))); }
    q.failed = None;
    save(paths, p, &q)?;
    Ok(out)
}
pub fn cancel_all(paths: &Paths, p: &Profile) -> Result<()> { let _g = hold(); save(paths, p, &Queue::new(p)) }
/// Try a queue again that was put back after a failure.
pub fn retry(paths: &Paths, p: &Profile) -> Result<()> { let _g = hold(); let mut q = load(paths, p)?; q.failed = None; save(paths, p, &q) }

// ---- applying ----

/// Written before the first file moves, so that an interrupted change can be undone later.
#[derive(Default, Serialize, Deserialize)]
struct Journal { backup: String, done: bool, /// Real file names, per kind.
    moved: Vec<(ContentKind, String)>, added: Vec<(ContentKind, String)>, enabled: Vec<String> }
const OFF: &str = ".disabled";

fn shift(from: &Path, to: &Path) -> std::io::Result<()> {
    if let Some(d) = to.parent() { fs::create_dir_all(d)?; }
    if fs::rename(from, to).is_ok() { return Ok(()); }
    // Another drive, or a folder that can't be moved in one piece.
    let r = if from.is_dir() { copy_tree(from, to).map_err(|e| std::io::Error::other(e.to_string())).and_then(|_| fs::remove_dir_all(from)) } else { fs::copy(from, to).and_then(|_| fs::remove_file(from)) };
    if r.is_err() && from.exists() { let _ = if to.is_dir() { fs::remove_dir_all(to) } else { fs::remove_file(to) }; }
    r
}

/// Finish or undo what a previous run left half done.
fn recover(paths: &Paths, p: &Profile) -> Result<()> {
    let f = dir(paths, p).join("applying.json");
    if !f.exists() { return Ok(()); }
    let j: Journal = read_json(&f)?;
    if j.done { save(paths, p, &Queue::new(p))?; } else { undo(paths, p, &j)?; }
    fs::remove_file(&f).map_err(|e| Error::io("Could not finish the pending changes", e))
}
fn undo(paths: &Paths, p: &Profile, j: &Journal) -> Result<()> {
    let (game, back) = (p.game_dir(paths), p.backups(paths).join(check_file_name(&j.backup)?));
    let mut bad = None;
    for (k, n) in &j.added { let f = game.join(k.folder()).join(check_file_name(n)?); if f.is_file() { if let Err(e) = fs::remove_file(&f) { bad = Some(e); } } }
    for n in &j.enabled { let f = game.join("mods").join(check_file_name(n)?); let off = f.with_file_name(format!("{n}{OFF}")); if f.is_file() && !off.exists() { if let Err(e) = fs::rename(&f, &off) { bad = Some(e); } } }
    for (k, n) in &j.moved { let (b, to) = (back.join(k.folder()).join(check_file_name(n)?), game.join(k.folder()).join(n)); if b.exists() && !to.exists() { if let Err(e) = shift(&b, &to) { bad = Some(e); } } }
    for (n, to) in [("content.json", p.dir(paths).join("content.json")), ("options.txt", p.options_file(paths))] { let b = back.join(n); if b.is_file() { if let Err(e) = fs::copy(&b, &to) { bad = Some(e); } } }
    match bad { Some(e) => Err(Error::io("Some files could not be put back. They are in the profile's backups folder", e)), None => Ok(()) }
}

/// Apply the queue if the game is closed. `None` when there was nothing to do, or when the last attempt failed and the
/// player has not decided yet. A failure leaves the profile as it was and is reported in the outcome.
pub fn apply(paths: &Paths, p: &mut Profile) -> Result<Option<Outcome>> { apply_held(&hold(), paths, p) }
pub fn apply_held(_: &Held, paths: &Paths, p: &mut Profile) -> Result<Option<Outcome>> {
    content::idle(paths, p)?;
    crate::restore::recover(paths, p)?;
    recover(paths, p)?;
    let mut q = load(paths, p)?;
    if q.is_empty() || q.failed.is_some() { return Ok(None); }
    let name = format!("pending-{}", time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000);
    crate::restore::create(paths, p, &format!("Apply {} pending change{}", q.len(), if q.len() == 1 { "" } else { "s" }))?;
    let mut out = Outcome { at: now_unix(), backup: Some(name.clone()), ..Default::default() };
    match change(paths, p, &q, &name) {
        Ok(()) => {
            out.added = q.add.iter().map(|a| format!("{} {}", a.item.title, a.item.version).trim().to_owned()).chain(q.enable.iter().map(|e| format!("{} (switched on)", e.title))).collect();
            out.removed = q.remove.iter().map(|r| r.title.clone()).collect();
            save(paths, p, &Queue::new(p))?;
            let _ = fs::remove_file(dir(paths, p).join("applying.json"));
        }
        Err(e) => {
            recover(paths, p)?;
            (out.error, out.backup) = (Some(e.to_string()), None);
            q.failed = out.error.clone();
            save(paths, p, &q)?;
        }
    }
    let _ = write_json(&dir(paths, p).join("last.json"), &out);
    Ok(Some(out))
}

fn change(paths: &Paths, p: &mut Profile, q: &Queue, name: &str) -> Result<()> {
    if (q.game.as_str(), q.loader) != (p.game_version.as_str(), p.loader.kind) { return Err(Error::Invalid(format!("These files were chosen for {} on Minecraft {}, but the profile has changed", q.loader.name(), q.game))); }
    // Everything that can be checked is checked before the first file moves.
    let now = content::list(paths, p)?;
    let find = |e: &Existing| now.iter().find(|i| i.id == e.id);
    for a in &q.add {
        let f = staged_file(paths, p, a);
        check_file_name(&a.item.file_name)?;
        if !f.is_file() || hash_file(&f)?.1.sha512 != a.item.sha512 { return Err(Error::Integrity(format!("the waiting file of {} is missing or was changed", a.item.title))); }
        archive::inspect(&f, a.item.kind.archive(), &Limits::pack())?;
        if let Some(r) = &a.replaces { if find(r).is_none() { return Err(Error::Invalid(format!("{} {}, which was to be replaced, is not there any more", r.title, r.version))); } }
    }
    if let Some(c) = clashes(&merged(now.clone(), q), &q.add).first() { return Err(Error::Invalid(c.clone())); }
    let out: Vec<&ContentItem> = q.remove.iter().chain(q.add.iter().filter_map(|a| a.replaces.as_ref())).filter_map(find).collect();
    let raw = |i: &ContentItem| content::path_of(paths, p, i);
    let file = |f: &Path| f.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut j = Journal { backup: name.into(), ..Default::default() };
    j.moved = out.iter().filter(|i| i.present).map(|i| (i.kind, file(&raw(i)))).collect();
    let placed = |a: &Add| if a.item.kind == ContentKind::Mod && !a.on { format!("{}{OFF}", a.item.file_name) } else { a.item.file_name.clone() };
    j.added = q.add.iter().map(|a| (a.item.kind, placed(a))).collect();
    j.enabled = q.enable.iter().filter(|e| find(e).is_some_and(|i| !i.enabled && i.present)).map(|e| e.file_name.clone()).collect();
    let (game, back) = (p.game_dir(paths), p.backups(paths).join(name));
    for (k, n) in &j.added { if game.join(k.folder()).join(n).exists() && !j.moved.contains(&(*k, n.clone())) { return Err(Error::Invalid(format!("{n} already exists in this profile"))); } }
    fs::create_dir_all(&back).map_err(|e| Error::io("Could not create a backup", e))?;
    let mut m = content::manifest(paths, p)?;
    content::save_manifest(paths, p, &m)?;
    for (f, n) in [(p.dir(paths).join("content.json"), "content.json"), (p.options_file(paths), "options.txt")] { if f.is_file() { fs::copy(&f, back.join(n)).map_err(|e| Error::io("Could not create a backup", e))?; } }
    write_json(&dir(paths, p).join("applying.json"), &j)?;

    for (k, n) in &j.moved { shift(&game.join(k.folder()).join(n), &back.join(k.folder()).join(n)).map_err(|e| Error::io(format!("Could not move {n} to the backup. Another program may have it open"), e))?; }
    for n in &j.enabled { let f = game.join("mods").join(n); fs::rename(f.with_file_name(format!("{n}{OFF}")), &f).map_err(|e| Error::io(format!("Could not switch on {n}"), e))?; }
    for (a, (k, n)) in q.add.iter().zip(&j.added) {
        let to = game.join(k.folder()).join(n);
        fs::create_dir_all(to.parent().unwrap()).and_then(|_| fs::copy(staged_file(paths, p, a), &to)).map_err(|e| Error::io(format!("Could not install {}", a.item.title), e))?;
    }
    m.items.retain(|i| !out.iter().any(|o| o.id == i.id));
    m.items.extend(q.add.iter().map(|a| a.item.clone()));
    content::save_manifest(paths, p, &m)?;
    for kind in [ContentKind::ResourcePack, ContentKind::Shader] {
        let swaps: Vec<(String, Option<String>, bool)> = out.iter().filter(|o| o.kind == kind).map(|o| (o.file_name.clone(), q.add.iter().find(|a| a.replaces.as_ref().is_some_and(|r| r.id == o.id)).map(|a| a.item.file_name.clone()), o.enabled)).collect();
        content::follow(paths, p, kind, &swaps)?;
    }
    verify(paths, p, q)?;
    j.done = true;
    write_json(&dir(paths, p).join("applying.json"), &j)
}

/// Look at the result the way the game will find it.
fn verify(paths: &Paths, p: &Profile, q: &Queue) -> Result<()> {
    let now = content::list(paths, p)?;
    for a in &q.add {
        let i = now.iter().find(|i| i.id == a.item.id && i.present).ok_or_else(|| Error::Invalid(format!("{} is not where it should be", a.item.title)))?;
        if hash_file(&content::path_of(paths, p, i))?.1.sha512 != a.item.sha512 { return Err(Error::Integrity(format!("{} was not copied correctly", a.item.title))); }
        if i.kind == ContentKind::Mod && i.enabled { if let Some(c) = i.conflicts.iter().find(|c| c.contains("does not run with") || c.contains("Only one of them")) { return Err(Error::Invalid(c.clone())); } }
    }
    for r in &q.remove { if now.iter().any(|i| i.id == r.id || i.kind == r.kind && i.file_name == r.file_name && !q.add.iter().any(|a| a.item.id == i.id)) { return Err(Error::Invalid(format!("{} is still there", r.title))); } }
    Ok(())
}

/// Whether a queued file can be used without a restart. Minecraft reloads resource packs by itself and Iris looks for
/// shader packs whenever its menu opens. Mods are never loaded into a running game.
pub fn can_apply_now(a: &Add) -> bool { a.replaces.is_none() && matches!(a.item.kind, ContentKind::ResourcePack | ContentKind::Shader) }
/// Put a queued pack into its folder while the game runs. The game still has to be asked to load it.
pub fn apply_now(paths: &Paths, p: &Profile, id: Uuid) -> Result<String> {
    let _g = hold();
    let mut q = load(paths, p)?;
    let a = q.add.iter().find(|a| a.item.id == id).cloned().ok_or_else(|| Error::invalid("That is not in the pending changes any more"))?;
    if !can_apply_now(&a) { return Err(Error::invalid("This change needs a restart of Minecraft")); }
    let (from, to) = (staged_file(paths, p, &a), p.game_dir(paths).join(a.item.kind.folder()).join(check_file_name(&a.item.file_name)?));
    if to.exists() { return Err(Error::Invalid(format!("{} already exists in this profile", a.item.file_name))); }
    if hash_file(&from)?.1.sha512 != a.item.sha512 { return Err(Error::Integrity(format!("the waiting file of {} was changed", a.item.title))); }
    archive::inspect(&from, a.item.kind.archive(), &Limits::pack())?;
    // Under another name first, so that the game never sees half a file.
    let tmp = to.with_file_name(format!("{}.part", a.item.id));
    let io = |e| Error::io(format!("Could not add {}", a.item.title), e);
    fs::create_dir_all(to.parent().unwrap()).map_err(io)?;
    fs::copy(&from, &tmp).and_then(|_| fs::rename(&tmp, &to)).map_err(|e| { let _ = fs::remove_file(&tmp); io(e) })?;
    let mut m = content::manifest(paths, p)?;
    m.items.push(a.item.clone());
    if let Err(e) = content::save_manifest(paths, p, &m) { let _ = fs::remove_file(&to); return Err(e); }
    q.add.retain(|x| x.item.id != id);
    save(paths, p, &q)?;
    Ok(a.item.file_name)
}
