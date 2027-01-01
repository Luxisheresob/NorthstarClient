//! Answers the in-game mod screen. The screen only draws and asks; every lookup, check and file operation happens
//! here, for the one profile that the game was started from. Requests arrive through `ipc`.
use crate::archive::clean;
use crate::badges::{self, Shown};
use crate::content::{self, ContentItem, ContentKind, Fit, Provider};
use crate::curated;
use crate::error::{Error, Result};
use crate::jobs::{Cancel, JobCtx, JobKind, JobStatus, Jobs, Part};
use crate::launch::Place;
use crate::modrinth::{self, Catalogue, Choice, DepKind, Modrinth, Plan, Project, Query, Request, Sort, Target, side_label};
use crate::net::{Http, Service};
use crate::paths::{Paths, atomic_write};
use crate::pending::{self, Removal};
use crate::profile::{self, Profile};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// The Fabric mod with the menu background and the in-game screen, built from `companion/`: one file for each Minecraft version it was tried
/// with. It is not offered for others.
const JARS: [(&str, &[u8]); 3] = [("26.4", include_bytes!("../assets/northstar-companion-26.4.jar")), ("26.3", include_bytes!("../assets/northstar-companion-26.3.jar")), ("1.21.11", include_bytes!("../assets/northstar-companion-1.21.11.jar"))];
fn jar(game: &str) -> Option<&'static [u8]> { JARS.iter().find(|j| j.0 == game).map(|j| j.1) }

/// Why the in-game mod can't be used with a profile, or `None` when it can.
pub fn unsupported(p: &Profile) -> Option<String> {
    if p.loader.kind != crate::loaders::LoaderKind::Fabric { return Some("This needs a small Fabric mod by NorthstarClient, so the profile has to use Fabric.".into()); }
    jar(&p.game_version).is_none().then(|| format!("This works with Minecraft 26.4, 26.3 and 1.21.11 so far. This profile uses {}.", p.game_version))
}
/// Whether the game starts with the mod: for the menu background, the screen, the far view, the practice times, or the badge.
pub fn wanted(p: &Profile, badge: Shown) -> bool { (p.menu || p.companion || p.stars || p.practice || badge != Shown::Nobody) && unsupported(p).is_none() }
/// Memory limit in MB for a view of 64 and of 48 chunks ("See the stars"). Every chunk in sight stays in memory. Measured with
/// `NORTHSTAR_FAR` in `core/examples/live_companion.rs`, with room for mods.
pub const FAR_MB: u32 = 8192;
const HALF_MB: u32 = 6144;
/// How many chunks are shown with this memory limit. Minecraft's own most is 32.
pub fn reach(memory_mb: u32) -> u32 { if memory_mb >= FAR_MB { 64 } else if memory_mb >= HALF_MB { 48 } else { 32 } }
/// What the mod shows, told to the game through its environment.
pub fn env(p: &Profile, badge: Shown) -> Vec<(String, String)> {
    let mut v = vec![("NORTHSTAR_MODS".into(), if p.companion { "on" } else { "off" }.into()), ("NORTHSTAR_STARS".into(), format!("{} {} {}", if p.stars { "on" } else { "off" }, reach(p.memory_mb), if p.keep_land { "on" } else { "off" }))];
    if p.menu { v.push(("NORTHSTAR_MENU".into(), if p.menu_plain { "minecraft" } else { "northstar" }.into())); }
    if badge != Shown::Nobody { v.push(("NORTHSTAR_BADGE".into(), if badge == Shown::Everybody { "on" } else { "own" }.into())); }
    if p.practice { v.push(("NORTHSTAR_PRACTICE".into(), "on".into())); }
    v
}
/// Put the mod next to the other shared files and return the argument that makes Fabric load it. It is never copied
/// into a profile's mods folder.
pub fn install(paths: &Paths, game: &str) -> Result<Vec<String>> {
    let b = jar(game).ok_or_else(|| Error::invalid(format!("There is no in-game mod for Minecraft {game}")))?;
    let f: PathBuf = paths.shared().join("companion").join(format!("northstar-companion-{}-{game}.jar", crate::VERSION));
    if std::fs::read(&f).ok().as_deref() != Some(b) { atomic_write(&f, b)?; }
    Ok(vec![format!("-Dfabric.addMods={}", f.display())])
}

/// What the desk needs from the launcher around it.
pub trait Host: Send + Sync {
    fn jobs(&self) -> &Jobs;
    /// Small square picture as width, height and RGBA bytes.
    fn icon(&self, url: &str) -> Option<(u32, u32, Vec<u8>)>;
    /// The queue or the files of the profile changed.
    fn changed(&self, profile: Uuid);
    /// The player chose another menu background in the game.
    fn look(&self, _: &Profile) {}
    /// Where the player is now. It is kept in memory while the game runs, for a restart, and goes nowhere else.
    fn place(&self, _: Uuid, _: Option<Place>) {}
    /// The game closes itself now. Start it again with the changes, at the place it reported last.
    fn restart(&self, _: Uuid) -> Result<()> { Err(Error::invalid("The launcher can't restart the game")) }
}

enum Draft { Install(Box<Plan>), Remove(Removal) }
#[derive(Default)]
struct Memory { drafts: Vec<(u64, Draft)>, next: u64, job: Option<u64>, icons: HashSet<String>, curated: Option<(curated::Listing, HashMap<String, Project>, Option<String>)>, badge: Option<String> }
pub struct Desk { paths: Paths, http: Http, id: Uuid, threads: usize, host: Arc<dyn Host>, mem: Mutex<Memory>, menu_only: bool }

fn kind(v: &Value) -> Result<ContentKind> { match v.as_str() { Some("mod") => Ok(ContentKind::Mod), Some("resource_pack") => Ok(ContentKind::ResourcePack), Some("shader") => Ok(ContentKind::Shader), _ => Err(Error::invalid("Unknown kind of content")) } }
fn kind_name(k: ContentKind) -> &'static str { match k { ContentKind::Mod => "mod", ContentKind::ResourcePack => "resource_pack", ContentKind::Shader => "shader", ContentKind::Modpack => "modpack" } }
fn ids(v: &Value) -> Vec<Uuid> { v.as_array().into_iter().flatten().filter_map(|x| x.as_str()?.parse().ok()).collect() }
const PAGE: usize = 20;

impl Desk {
    pub fn new(paths: Paths, http: Http, id: Uuid, threads: usize, host: Arc<dyn Host>) -> Arc<Self> { Arc::new(Desk { paths, http, id, threads, host, mem: Mutex::default(), menu_only: false }) }
    /// For a game without the mod screen: it can save its menu background, use the badge, and ask for nothing else.
    pub fn menu_only(paths: Paths, http: Http, id: Uuid, host: Arc<dyn Host>) -> Arc<Self> { Arc::new(Desk { paths, http, id, threads: 1, host, mem: Mutex::default(), menu_only: true }) }
    fn mem(&self) -> std::sync::MutexGuard<'_, Memory> { self.mem.lock().unwrap_or_else(|e| e.into_inner()) }
    fn profile(&self) -> Result<Profile> { profile::load_all(&self.paths).0.into_iter().find(|p| p.id == self.id).ok_or_else(|| Error::invalid("The profile no longer exists")) }
    fn target(p: &Profile, kind: ContentKind) -> Target { Target { kind, game: p.game_version.clone(), loader: p.loader.kind } }

    pub fn handler(self: &Arc<Self>) -> crate::ipc::Handler { let d = self.clone(); Arc::new(move |r| d.answer(r)) }
    /// Never panics on odd input: whatever can't be understood is answered with an error.
    pub fn answer(self: &Arc<Self>, r: &Value) -> Value {
        let a = match r["op"].as_str().unwrap_or("") {
            "menu" => self.menu(r),
            "stars" => self.stars(r, |p| &mut p.stars),
            "land" => self.stars(r, |p| &mut p.keep_land),
            "place" => { self.host.place(self.id, Place::read(r)); Ok(json!({})) }
            "badge_share" | "badge_look" | "badge_leave" => self.badge(r),
            _ if self.menu_only => Err(Error::invalid("The in-game mod screen is switched off for this profile")),
            "state" => self.state(),
            "search" => self.search(r),
            "details" => self.details(r),
            "check_install" => self.check_install(r),
            "check_remove" => self.check_remove(r),
            "queue" => self.queue(r),
            "cancel" => self.profile().and_then(|p| { let n = pending::cancel(&self.paths, &p, &ids(&r["ids"]))?; self.host.changed(self.id); Ok(json!({ "cancelled": n })) }),
            "cancel_all" => self.profile().and_then(|p| { pending::cancel_all(&self.paths, &p)?; self.host.changed(self.id); Ok(json!({})) }),
            "stop_download" => { if let Some(j) = self.mem().job { self.host.jobs().cancel(j); } Ok(json!({})) }
            "retry" => self.profile().and_then(|p| { pending::retry(&self.paths, &p)?; self.host.changed(self.id); Ok(json!({})) }),
            "apply_now" => self.apply_now(r),
            "restart" => self.restart(r),
            "icon" => self.icon(r),
            _ => Err(Error::invalid("The launcher does not know this request")),
        };
        match a { Ok(mut v) => { v["ok"] = true.into(); v } Err(e) => json!({ "ok": false, "error": e.to_string() }) }
    }

    fn menu(&self, r: &Value) -> Result<Value> {
        let plain = r["plain"].as_bool().ok_or_else(|| Error::invalid("Unknown menu background"))?;
        let mut p = self.profile()?;
        if p.menu_plain != plain { p.menu_plain = plain; profile::save(&self.paths, &p)?; self.host.look(&p); }
        Ok(json!({}))
    }
    /// The switches for the far view and for visited land.
    fn stars(&self, r: &Value, which: fn(&mut Profile) -> &mut bool) -> Result<Value> {
        let on = r["on"].as_bool().ok_or_else(|| Error::invalid("Unknown view distance"))?;
        let mut p = self.profile()?;
        if std::mem::replace(which(&mut p), on) != on { profile::save(&self.paths, &p)?; self.host.look(&p); }
        Ok(json!({}))
    }
    /// The badge next to names on a server. The game asks often, so a switch that was turned off is noticed here.
    fn badge(&self, r: &Value) -> Result<Value> {
        if !badges::on(&self.http) || r["op"] == "badge_leave" {
            let Some(id) = self.mem().badge.take() else { return if r["op"] == "badge_leave" { Ok(json!({})) } else { Err(Error::invalid("The player badge is switched off")) } };
            return badges::withdraw(&self.http, &id).map(|_| json!({}));
        }
        if r["op"] == "badge_look" { return Ok(json!({ "found": badges::look(&self.http, r["ids"].as_array().into_iter().flatten().filter_map(Value::as_str))? })); }
        let id = r["id"].as_str().unwrap_or("");
        badges::share(&self.http, id, r)?;
        self.mem().badge = Some(id.into());
        Ok(json!({}))
    }
    fn state(&self) -> Result<Value> {
        let p = self.profile()?;
        let (now, q) = (content::list(&self.paths, &p)?, pending::load(&self.paths, &p)?);
        let queued = |i: &ContentItem| if q.remove.iter().any(|r| r.id == i.id) { "remove" } else if q.add.iter().any(|a| a.replaces.as_ref().is_some_and(|r| r.id == i.id)) { "replace" } else if q.enable.iter().any(|e| e.id == i.id) { "enable" } else { "" };
        let installed: Vec<Value> = now.iter().filter(|i| i.present).map(|i| {
            let (fit, note) = match &i.fit { Fit::Fits => ("yes", String::new()), Fit::Unverified => ("unknown", String::new()), Fit::No(w) => ("no", w.clone()) };
            json!({ "id": i.id, "kind": kind_name(i.kind), "title": i.title, "version": i.version, "file": i.file_name, "source": i.source.label(), "project": i.project_id(), "enabled": i.enabled, "dependency": i.dependency, "fit": fit, "note": note, "conflicts": i.conflicts, "size": i.size, "queued": queued(i) })
        }).collect();
        let old = |e: &pending::Existing| json!({ "id": e.id, "kind": kind_name(e.kind), "title": e.title, "version": e.version, "file": e.file_name });
        let add: Vec<Value> = q.add.iter().map(|a| json!({ "id": a.item.id, "project": a.item.project_id(), "kind": kind_name(a.item.kind), "title": a.item.title, "version": a.item.version, "file": a.item.file_name, "size": a.item.size, "why": a.why, "replaces": a.replaces.as_ref().map(|r| format!("{} {}", r.title, r.version)), "now": pending::can_apply_now(a) })).collect();
        let s = self.http.privacy();
        Ok(json!({
            "profile": { "name": p.name, "game": p.game_version, "loader": p.loader.label() },
            "installed": installed,
            "pending": { "add": add, "remove": q.remove.iter().map(old).collect::<Vec<_>>(), "enable": q.enable.iter().map(old).collect::<Vec<_>>(), "failed": q.failed },
            "last": pending::last(&self.paths, &p),
            "job": self.job(),
            "services": { "modrinth": Service::Modrinth.enabled(&s), "curated": Service::CuratedList.enabled(&s), "images": Service::ModrinthImages.enabled(&s) },
        }))
    }
    fn job(&self) -> Value {
        let Some(j) = self.mem().job.and_then(|id| self.host.jobs().snapshot().into_iter().find(|j| j.id == id)) else { return Value::Null };
        let (status, error) = match &j.status { JobStatus::Running => ("running", String::new()), JobStatus::Done => ("done", String::new()), JobStatus::Cancelled => ("cancelled", String::new()), JobStatus::Failed(e) => ("failed", e.to_string()) };
        let parts: Vec<Value> = j.parts.iter().map(|(n, s)| { let (s, e) = match s { Part::Waiting => ("waiting", ""), Part::Busy => ("busy", ""), Part::Ready => ("checked", ""), Part::Installed => ("queued", ""), Part::Failed(e) => ("failed", e.as_str()) }; json!({ "title": n, "state": s, "error": e }) }).collect();
        json!({ "id": j.id, "title": j.title, "status": status, "error": error, "stage": j.stage, "done": j.bytes.0, "total": j.bytes.1, "files_done": j.items.0, "files": j.items.1, "fraction": j.fraction(), "parts": parts })
    }

    fn remember_icons<'a>(&self, urls: impl Iterator<Item = &'a String>) { let mut m = self.mem(); if m.icons.len() > 5000 { m.icons.clear(); } m.icons.extend(urls.cloned()); }
    fn search(&self, r: &Value) -> Result<Value> {
        let (p, k) = (self.profile()?, kind(&r["kind"])?);
        let (text, page) = (r["text"].as_str().unwrap_or("").chars().take(100).collect::<String>(), r["page"].as_u64().unwrap_or(0).min(500) as usize);
        let category = r["category"].as_str().filter(|c| !c.is_empty());
        let after = pending::after(&self.paths, &p)?;
        let now = content::list(&self.paths, &p)?;
        let status = |project: &str| { let has = |l: &[ContentItem]| l.iter().any(|i| i.is_from(Provider::Modrinth, project)); match (has(&now), has(&after)) { (true, true) => "installed", (false, true) => "queued", (true, false) => "removing", _ => "" } };
        let label = Self::target(&p, k).label();
        let cancel = Cancel::default();
        let m = Modrinth { http: &self.http, cancel: &cancel };
        match r["source"].as_str() {
            Some("modrinth") => {
                let sort = match r["sort"].as_str() { Some("downloads") => Sort::Downloads, Some("updated") => Sort::Updated, Some("newest") => Sort::Newest, _ => Sort::Relevance };
                let known = |c: &str| c.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
                let s = m.search(&Query { from: Provider::Modrinth, env: modrinth::Env::Any, text, target: Self::target(&p, k), category: category.filter(|c| known(c)).map(str::to_owned), sort, only_compatible: true, offset: (page * PAGE) as u32 })?;
                self.remember_icons(s.hits.iter().filter_map(|h| h.icon_url.as_ref()));
                let hits: Vec<Value> = s.hits.iter().map(|h| json!({ "project": h.project_id, "title": clean(&h.title), "author": clean(h.organization.as_deref().unwrap_or(&h.author)), "text": clean(&h.description), "icon": h.icon_url, "source": "Modrinth", "downloads": h.downloads, "side": side_label(&h.client_side, &h.server_side), "status": status(&h.project_id), "fit": label })).collect();
                Ok(json!({ "hits": hits, "page": page, "pages": (s.total_hits as usize).div_ceil(PAGE), "total": s.total_hits, "note": "" }))
            }
            Some("curated") => {
                let force = r["refresh"] == true;
                if force || self.mem().curated.as_ref().is_none_or(|c| c.0.game != p.game_version) {
                    let c = curated::load_with_projects(&self.http, &self.paths, &p.game_version, force, &JobCtx::default())?;
                    self.mem().curated = Some(c);
                }
                let c = self.mem().curated.clone();
                let Some((list, projects, note)) = c else { return Err(Error::invalid("The curated list is not available")) };
                let words: Vec<String> = text.to_lowercase().split_whitespace().map(str::to_owned).collect();
                let mine: Vec<_> = list.entries.iter().filter(|e| !e.hidden && e.kind == k).collect();
                let mut categories: Vec<&String> = mine.iter().flat_map(|e| &e.categories).collect();
                categories.sort();
                categories.dedup();
                let found: Vec<_> = mine.iter().filter(|e| category.is_none_or(|c| e.categories.iter().any(|x| x == c))).filter_map(|e| {
                    let pr = e.modrinth.as_ref().and_then(|id| projects.get(id));
                    let d = e.description.clone().or(pr.map(|p| clean(&p.description))).unwrap_or_default();
                    let hay = format!("{} {d} {}", e.name, e.categories.join(" ")).to_lowercase();
                    words.iter().all(|w| hay.contains(w)).then_some((*e, pr, d))
                }).collect();
                self.remember_icons(found.iter().filter_map(|f| f.1?.icon_url.as_ref()));
                let hits: Vec<Value> = found.iter().skip(page * PAGE).take(PAGE).map(|(e, pr, d)| json!({
                    "project": e.modrinth, "title": e.name, "author": e.authors.clone().or(pr.map(|p| clean(&p.author))).unwrap_or_default(), "text": d, "icon": pr.and_then(|p| p.icon_url.clone()), "source": "OneClient Curated", "downloads": pr.map(|p| p.downloads),
                    "side": pr.map(|p| side_label(&p.client_side, &p.server_side)).unwrap_or(""), "status": e.modrinth.as_deref().map(status).unwrap_or(""), "fit": if e.modrinth.is_some() { label.clone() } else { "Not on Modrinth".into() } })).collect();
                let note = if !list.games.contains(&p.game_version) { format!("The curated list has no entries for Minecraft {}.", p.game_version) } else { list.stale.clone().map(|s| format!("Showing the saved copy: {s}")).or(note.clone()).unwrap_or_default() };
                Ok(json!({ "hits": hits, "page": page, "pages": found.len().div_ceil(PAGE), "total": found.len(), "note": note, "categories": categories }))
            }
            _ => Err(Error::invalid("Unknown source")),
        }
    }

    fn details(&self, r: &Value) -> Result<Value> {
        let (p, k) = (self.profile()?, kind(&r["kind"])?);
        let (t, id, cancel) = (Self::target(&p, k), r["project"].as_str().unwrap_or(""), Cancel::default());
        let m = Modrinth { http: &self.http, cancel: &cancel };
        let pr = m.project(id)?;
        let mut versions = m.versions(id, &t)?;
        versions.retain(|v| t.fits(v));
        let best = modrinth::best(&versions, &t).map(|v| v.id.clone());
        let deps: Vec<(String, DepKind)> = versions.iter().find(|v| Some(&v.id) == best.as_ref()).map(|v| v.dependencies.iter().filter_map(|d| Some((d.project_id.clone()?, d.dependency_type))).collect()).unwrap_or_default();
        let names: HashMap<String, String> = m.projects(&deps.iter().map(|d| d.0.clone()).collect::<Vec<_>>()).unwrap_or_default().into_iter().map(|p| (p.id, clean(&p.title))).collect();
        let author = m.owners(std::slice::from_ref(&pr.team)).ok().and_then(|o| o.into_values().next()).unwrap_or_default();
        self.remember_icons(pr.icon_url.iter());
        let have = content::list(&self.paths, &p)?.into_iter().find(|i| i.is_from(Provider::Modrinth, &pr.id));
        let list: Vec<Value> = versions.iter().take(30).map(|v| json!({ "id": v.id, "number": clean(&v.version_number), "type": v.version_type, "date": v.date_published.chars().take(10).collect::<String>(), "size": modrinth::main_file(Provider::Modrinth, v, k).map(|f| f.size).ok(), "best": Some(&v.id) == best.as_ref(), "installed": have.as_ref().is_some_and(|h| h.version_id() == Some(&v.id)) })).collect();
        let need: Vec<Value> = deps.iter().filter(|d| matches!(d.1, DepKind::Required | DepKind::Optional | DepKind::Incompatible)).map(|(id, d)| json!({ "title": names.get(id).unwrap_or(id), "kind": match d { DepKind::Required => "Needs", DepKind::Optional => "Works with", _ => "Does not run with" } })).collect();
        Ok(json!({ "project": pr.id, "title": clean(&pr.title), "author": clean(&author), "text": clean(&pr.description), "icon": pr.icon_url, "license": if pr.license.name.is_empty() { pr.license.id.clone() } else { clean(&pr.license.name) }, "side": side_label(&pr.client_side, &pr.server_side), "downloads": pr.downloads, "page": pr.page(k), "fit": t.label(), "versions": list, "depends": need, "installed": have.map(|h| h.version) }))
    }

    fn draft(&self, d: Draft) -> u64 { let mut m = self.mem(); m.next += 1; let n = m.next; m.drafts.push((n, d)); if m.drafts.len() > 8 { m.drafts.remove(0); } n }
    /// Work out what a choice means. Nothing is downloaded yet.
    fn check_install(&self, r: &Value) -> Result<Value> {
        let (p, k, cancel) = (self.profile()?, kind(&r["kind"])?, Cancel::default());
        let (t, after, m) = (Self::target(&p, k), pending::after(&self.paths, &p)?, Modrinth { http: &self.http, cancel: &cancel });
        let picks: Vec<Choice> = r["picks"].as_array().into_iter().flatten().take(100).map(|c| Choice { title: clean(c["title"].as_str().unwrap_or("")), project: c["project"].as_str().map(str::to_owned) }).collect();
        let extra: Vec<Request> = r["extra"].as_array().into_iter().flatten().filter_map(|x| Some(Request { project: x.as_str()?.into(), version: None })).take(50).collect();
        // One exact version can replace an installed one. Several projects at once never replace anything.
        let plan = match (r["version"].as_str(), picks.as_slice()) {
            (Some(v), [Choice { project: Some(id), .. }]) => modrinth::resolve(&m, &t, &after, &std::iter::once(Request { project: id.clone(), version: Some(v.into()) }).chain(extra).collect::<Vec<_>>(), &cancel)?,
            (_, []) => return Err(Error::invalid("Nothing is selected")),
            _ => modrinth::resolve_many(&m, &t, &after, &picks, &extra, &cancel)?,
        };
        let installs: Vec<Value> = plan.install.iter().map(|i| json!({ "title": clean(&i.project.title), "version": clean(&i.version.version_number), "type": i.version.version_type, "file": i.file.filename, "size": i.file.size, "license": i.project.license.id, "why": match &i.reason { modrinth::Reason::Requested => "You chose it".into(), modrinth::Reason::RequiredBy(w) => format!("{} needs it", clean(w)), modrinth::Reason::OptionalFor(w) => format!("Optional for {}", clean(w)) }, "replaces": i.replaces.as_ref().map(|r| r.1.clone()) })).collect();
        let pairs = |v: &[(String, String)]| v.iter().map(|(t, w)| json!({ "title": t, "why": w })).collect::<Vec<_>>();
        let mut v = json!({ "install": installs, "enable": plan.enable.iter().map(|e| e.1.clone()).collect::<Vec<_>>(), "satisfied": plan.satisfied, "optional": plan.optional.iter().map(|(p, w)| json!({ "project": p.id, "title": clean(&p.title), "for": clean(w) })).collect::<Vec<_>>(), "problems": plan.problems, "attention": pairs(&plan.attention), "size": plan.download_size(), "fit": t.label(), "restart": k == ContentKind::Mod });
        v["plan"] = self.draft(Draft::Install(Box::new(plan))).into();
        Ok(v)
    }
    fn check_remove(&self, r: &Value) -> Result<Value> {
        let p = self.profile()?;
        let d = pending::plan_removal(&self.paths, &p, &ids(&r["ids"]))?;
        if d.items.is_empty() { return Err(Error::invalid("These are already in the pending changes")); }
        let old = |e: &pending::Existing| json!({ "id": e.id, "title": e.title, "version": e.version, "file": e.file_name });
        let mut v = json!({ "remove": d.items.iter().map(old).collect::<Vec<_>>(), "warnings": d.warnings, "unused": d.unused.iter().map(old).collect::<Vec<_>>() });
        v["plan"] = self.draft(Draft::Remove(d)).into();
        Ok(v)
    }
    /// Only something that was shown before can be queued.
    fn queue(self: &Arc<Self>, r: &Value) -> Result<Value> {
        let n = r["plan"].as_u64().unwrap_or(0);
        let p = self.profile()?;
        let mut m = self.mem();
        let i = m.drafts.iter().position(|d| d.0 == n).ok_or_else(|| Error::invalid("This list is out of date. Open it again."))?;
        if matches!(m.drafts[i].1, Draft::Install(_)) && m.job.is_some_and(|id| self.host.jobs().snapshot().iter().any(|j| j.id == id && j.running())) { return Err(Error::invalid("Another download is still running. Wait for it, or stop it first.")); }
        match m.drafts.remove(i).1 {
            Draft::Remove(d) => { drop(m); pending::queue_removal(&self.paths, &p, &d.items)?; self.host.changed(self.id); Ok(json!({ "queued": d.items.len() })) }
            Draft::Install(plan) => {
                if !plan.problems.is_empty() { return Err(Error::Invalid(plan.problems.join(" "))); }
                let d = self.clone();
                let title = match plan.install.as_slice() { [] => format!("Change for {}", p.name), [i] => format!("{} for {} (from the game)", clean(&i.project.title), p.name), v => format!("{} and {} more for {} (from the game)", clean(&v[0].project.title), v.len() - 1, p.name) };
                m.job = Some(self.host.jobs().spawn(JobKind::Content, Some(self.id), title, false, move |ctx| { let r = pending::queue_install(&d.http, &d.paths, &d.profile()?, &plan, d.threads, ctx); d.host.changed(d.id); r }));
                Ok(json!({ "started": true }))
            }
        }
    }
    fn apply_now(&self, r: &Value) -> Result<Value> {
        let (p, id) = (self.profile()?, r["id"].as_str().and_then(|s| s.parse().ok()).unwrap_or_default());
        let k = pending::load(&self.paths, &p)?.add.iter().find(|a| a.item.id == id).map(|a| a.item.kind);
        let f = pending::apply_now(&self.paths, &p, id)?;
        self.host.changed(self.id);
        Ok(json!({ "file": f, "kind": k.map(kind_name) }))
    }
    /// The player wants the changes now. After a good answer, the game closes itself.
    fn restart(&self, r: &Value) -> Result<Value> {
        let p = self.profile()?;
        if self.mem().job.is_some_and(|id| self.host.jobs().snapshot().iter().any(|j| j.id == id && j.running())) { return Err(Error::invalid("A download is still running. Wait for it, or stop it first.")); }
        if !pending::any(&self.paths, &p) { return Err(Error::invalid("Nothing is waiting for a restart.")); }
        self.host.place(self.id, Place::read(r));
        self.host.restart(self.id)?;
        Ok(json!({}))
    }
    /// Only pictures that belong to something the launcher has listed before.
    fn icon(&self, r: &Value) -> Result<Value> {
        use base64::Engine;
        let u = r["url"].as_str().unwrap_or("");
        if !self.mem().icons.contains(u) { return Err(Error::invalid("Unknown picture")); }
        let (w, h, b) = self.host.icon(u).ok_or_else(|| Error::invalid("The picture could not be loaded"))?;
        Ok(json!({ "width": w, "height": h, "rgba": base64::engine::general_purpose::STANDARD.encode(b) }))
    }
}

/// The game has closed.
impl Drop for Desk {
    fn drop(&mut self) {
        let Some(id) = self.mem().badge.take() else { return };
        let http = self.http.clone();
        // Nobody should wait for this. If it fails, the entry stops counting by itself.
        std::thread::spawn(move || badges::withdraw(&http, &id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_build_names_its_minecraft_version_and_this_release() {
        for (game, b) in JARS {
            let mut z = zip::ZipArchive::new(std::io::Cursor::new(b)).unwrap();
            let m: Value = serde_json::from_reader(z.by_name("fabric.mod.json").unwrap()).unwrap();
            assert_eq!((m["depends"]["minecraft"].as_str(), m["version"].as_str()), (Some(game), Some(crate::VERSION)), "run tools/companion.ps1");
            assert!(z.by_name("dev/northstar/companion/ModScreen.class").is_ok() && z.by_name("dev/northstar/driver/Driver.class").is_err());
            assert!(z.by_name("dev/northstar/companion/Backdrop.class").is_ok() && ["menu.jpg", "glare.png", "stars.txt", "font/badge.json", "textures/font/badge.png"].iter().all(|f| z.by_name(&format!("assets/northstar_companion/{f}")).is_ok()));
        }
    }
    #[test]
    fn the_game_is_told_only_what_is_switched_on() {
        // As saved by an earlier release, without the new settings.
        let mut p: Profile = serde_json::from_value(json!({"schema": 1, "id": Uuid::new_v4(), "name": "Old", "game_version": "26.4", "loader": {"kind": "fabric", "version": "0.20.1"}, "memory_mb": 2048})).unwrap();
        let told = |p: &Profile| env(p, Shown::Nobody).into_iter().map(|e| format!("{}={}", e.0, e.1)).collect::<Vec<_>>().join(" ");
        assert!(wanted(&p, Shown::Nobody));
        assert_eq!(told(&p), "NORTHSTAR_MODS=off NORTHSTAR_STARS=off 32 off NORTHSTAR_MENU=northstar NORTHSTAR_PRACTICE=on");
        p.practice = false;
        (p.companion, p.menu_plain) = (true, true);
        assert_eq!(told(&p), "NORTHSTAR_MODS=on NORTHSTAR_STARS=off 32 off NORTHSTAR_MENU=minecraft");
        p.menu = false;
        assert!(wanted(&p, Shown::Nobody) && told(&p) == "NORTHSTAR_MODS=on NORTHSTAR_STARS=off 32 off");
        p.companion = false;
        (p.stars, p.memory_mb) = (true, FAR_MB);
        assert!(wanted(&p, Shown::Nobody) && told(&p) == "NORTHSTAR_MODS=off NORTHSTAR_STARS=on 64 off");
        p.keep_land = true;
        assert_eq!(told(&p), "NORTHSTAR_MODS=off NORTHSTAR_STARS=on 64 on");
        assert_eq!([HALF_MB - 1, HALF_MB, FAR_MB - 1, FAR_MB].map(reach), [32, 48, 48, 64]);
        assert!(!wanted(&crate::rescue::safe(&p), Shown::Nobody));
        p.stars = false;
        assert!(!wanted(&p, Shown::Nobody), "visited land alone starts nothing");
        assert!(!wanted(&p, Shown::Nobody), "without both, the game starts without the mod");
        p.practice = true;
        assert!(wanted(&p, Shown::Nobody) && told(&p).ends_with(" NORTHSTAR_PRACTICE=on"), "the practice times alone need it too");
        assert!(!wanted(&crate::rescue::safe(&p), Shown::Nobody));
        p.practice = false;
        assert!(wanted(&p, Shown::Everybody) && env(&p, Shown::Everybody).contains(&("NORTHSTAR_BADGE".into(), "on".into())), "the badge alone needs it too");
        assert!(wanted(&p, Shown::Own) && env(&p, Shown::Own).contains(&("NORTHSTAR_BADGE".into(), "own".into())), "also without a list");
        p.menu = true;
        assert!(!wanted(&crate::rescue::safe(&p), Shown::Everybody), "Safe Mode has no mods, ours included");
        p.game_version = "1.20.1".into();
        assert!(!wanted(&p, Shown::Everybody) && unsupported(&p).unwrap().contains("1.20.1"));
    }
}