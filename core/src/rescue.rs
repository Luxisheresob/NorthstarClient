//! Starting a profile without its mods, and finding the mod that keeps it from starting.
use crate::content::{ContentItem, ContentKind, Fit};
use crate::crash;
use crate::error::{Error, Result};
use crate::paths::{Paths, atomic_write, read_json, write_json};
use crate::profile::Profile;
use crate::restore::{self, Point};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

/// The profile as Safe Mode starts it: the plain game without a mod loader, so that no mod file is even opened, with
/// the recommended Java settings. Nothing of this is saved.
pub fn safe(p: &Profile) -> Profile { Profile { loader: Default::default(), companion: false, menu: false, stars: false, keep_land: false, practice: false, java: Default::default(), jvm_args: String::new(), ..p.clone() } }

#[derive(Serialize, Deserialize)]
struct Kept { options: Option<String> }
fn kept_file(paths: &Paths, p: &Profile) -> PathBuf { p.dir(paths).join("safe-mode.json") }
/// The plain game forgets key binds and packs it does not know, so its options file is put aside first.
pub fn begin(paths: &Paths, p: &Profile) -> Result<()> {
    end(paths, p)?;
    let options = match fs::read(p.options_file(paths)) {
        Ok(b) => Some(String::from_utf8_lossy(&b).into_owned()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(Error::io("Could not read the game options", e)),
    };
    write_json(&kept_file(paths, p), &Kept { options })
}
/// Put the options back after Safe Mode has closed. Also covers a launcher that was closed in between.
pub fn end(paths: &Paths, p: &Profile) -> Result<()> {
    let f = kept_file(paths, p);
    if !f.exists() || crate::launch::running_pid(paths, p.id).is_some() { return Ok(()); }
    match read_json::<Kept>(&f)?.options { Some(o) => atomic_write(&p.options_file(paths), o.as_bytes())?, None => { let _ = fs::remove_file(p.options_file(paths)); } }
    fs::remove_file(&f).map_err(|e| Error::io("Could not finish Safe Mode", e))
}
/// Whether the running game was started in Safe Mode, or its options still have to be put back.
pub fn in_safe_mode(paths: &Paths, p: &Profile) -> bool { kept_file(paths, p).exists() }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suspect { pub id: Uuid, pub title: String, pub version: String, pub why: Vec<String> }
/// Mods that are switched on, with every reason to look at them. The likeliest come first. A guess, not a verdict.
pub fn suspects(paths: &Paths, p: &Profile, items: &[ContentItem]) -> Vec<Suspect> {
    let fresh = restore::changed(paths, p, items);
    let log = if restore::state(paths, p).failed { crash::recent(paths, p) } else { String::new() };
    // The log also lists every mod that was loaded, so only lines about a problem count.
    let hints = ["xception", "rror", "provided by", "ixin", "requires", "onflict", "breaks", "ncompatible", "from mod"];
    let lines: Vec<&str> = log.lines().filter(|l| hints.iter().any(|h| l.contains(h))).collect();
    let mut v: Vec<(usize, Suspect)> = items.iter().filter(|i| i.kind == ContentKind::Mod && i.enabled && i.present).map(|i| {
        let (mut n, mut why) = (0, vec![]);
        if let Some(id) = i.mod_id.as_deref().filter(|id| id.len() > 1) {
            let marks = [format!("'{id}'"), format!("({id})"), format!("({id} "), format!("{id}.mixins.json"), format!("from mod {id}")];
            if lines.iter().any(|l| marks.iter().any(|m| l.contains(m.as_str()))) { n += 4; why.push("Named in the last error".into()); }
        }
        if let Some(t) = fresh.get(&i.id) { n += 3; why.push(t.clone()); }
        if let Fit::No(w) = &i.fit { n += 2; why.push(w.clone()); }
        if let Some(c) = i.conflicts.first() { n += 2; why.push(c.clone()); }
        (n, Suspect { id: i.id, title: i.title.clone(), version: i.version.clone(), why })
    }).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    v.into_iter().map(|x| x.1).collect()
}

/// Everything the rescue page shows.
#[derive(Clone, Debug, Default)]
pub struct View {
    /// Restore points, newest first, with what going back to each would change.
    pub points: Vec<(Point, Vec<String>)>,
    pub state: restore::State,
    pub mods: Vec<Suspect>,
}
impl View {
    fn find(&self, id: &Option<String>) -> Option<&(Point, Vec<String>)> { let id = id.as_ref()?; self.points.iter().find(|p| &p.0.id == id) }
    /// The way back to before the changes that no working start has proven yet.
    pub fn undo(&self) -> Option<&(Point, Vec<String>)> { self.find(&self.state.untested).filter(|p| !p.1.is_empty()) }
    pub fn review(&self) -> Option<&(Point, Vec<String>)> { self.find(&self.state.review) }
}
/// `items`: the content of the profile as it is now.
pub fn view(paths: &Paths, p: &Profile, items: &[ContentItem]) -> View {
    let points = restore::list(paths, p).into_iter().map(|x| { let d = restore::diff(p, &x, items); (x, d) }).collect();
    View { points, state: restore::state(paths, p), mods: suspects(paths, p, items) }
}
