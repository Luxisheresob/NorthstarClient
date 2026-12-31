//! Modrinth's documented v2 API, and the resolver that turns "install this" into a reviewable plan.
//! The public curated list uses the same shapes, because its mods are installed from Modrinth.
use crate::content::{ContentItem, ContentKind, Provider};
use crate::error::{Error, Result};
use crate::jobs::Cancel;
use crate::loaders::LoaderKind;
use crate::net::{Http, Service, check_url};
use crate::paths::check_file_name;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, VecDeque};
use uuid::Uuid;

const API: &str = "https://api.modrinth.com/v2";

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Hit { pub project_id: String, pub slug: String, pub title: String, pub description: String, pub author: String, pub organization: Option<String>, pub categories: Vec<String>, pub versions: Vec<String>, pub downloads: u64, pub icon_url: Option<String>, pub license: String, pub date_modified: String, pub client_side: String, pub server_side: String }
#[derive(Clone, Debug, Default, Deserialize)]
pub struct SearchPage { pub hits: Vec<Hit>, pub offset: u32, pub total_hits: u32 }
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct License { pub id: String, pub name: String, pub url: Option<String> }
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Project { pub id: String, pub slug: String, pub title: String, pub description: String, pub project_type: String, pub game_versions: Vec<String>, pub loaders: Vec<String>, pub license: License, pub source_url: Option<String>, pub issues_url: Option<String>, pub icon_url: Option<String>, pub downloads: u64, pub client_side: String, pub server_side: String, pub team: String, #[serde(skip)] pub author: String }
impl Project {
    /// Where the project lives on its provider's site.
    pub fn page(&self, kind: ContentKind) -> String { crate::content::page_url(kind, if self.slug.is_empty() { &self.id } else { &self.slug }) }
}
/// Plain words for Modrinth's client and server fields.
pub fn side_label(client: &str, server: &str) -> &'static str {
    let on = |s: &str| matches!(s, "required" | "optional");
    match (on(client), on(server)) { (true, true) => "Client and server", (true, false) => "Client only", (false, true) => "Server only", _ => "Side not stated" }
}
#[derive(Clone, Debug, Default, Deserialize)]
pub struct FileHashes { #[serde(default)] pub sha1: String, #[serde(default)] pub sha512: String }
#[derive(Clone, Debug, Deserialize)]
pub struct ModFile { pub hashes: FileHashes, pub url: String, pub filename: String, #[serde(default)] pub primary: bool, pub size: u64 }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DepKind { Required, Optional, Incompatible, Embedded, #[serde(other)] Unknown }
#[derive(Clone, Debug, Deserialize)]
pub struct Dep { pub version_id: Option<String>, pub project_id: Option<String>, pub file_name: Option<String>, pub dependency_type: DepKind }
#[derive(Clone, Debug, Deserialize)]
pub struct Version { pub id: String, pub project_id: String, pub name: String, pub version_number: String, #[serde(default)] pub game_versions: Vec<String>, #[serde(default)] pub loaders: Vec<String>, #[serde(default)] pub version_type: String, pub date_published: String, pub files: Vec<ModFile>, #[serde(default)] pub dependencies: Vec<Dep>, #[serde(default)] pub changelog: Option<String> }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target { pub kind: ContentKind, pub game: String, pub loader: LoaderKind }
impl Target {
    pub fn tags(&self) -> &'static [&'static str] { match self.kind { ContentKind::Mod | ContentKind::Modpack => self.loader.mod_tags(), ContentKind::ResourcePack => &["minecraft"], ContentKind::Shader => &["iris"] } }
    pub fn fits(&self, v: &Version) -> bool { v.game_versions.contains(&self.game) && v.loaders.iter().any(|l| self.tags().contains(&l.as_str())) }
    pub fn label(&self) -> String { if self.kind == ContentKind::Mod { format!("{} on Minecraft {}", self.loader.name(), self.game) } else { format!("Minecraft {}", self.game) } }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Sort { #[default] Relevance, Downloads, Updated, Newest }
impl Sort {
    pub const ALL: [Sort; 4] = [Sort::Relevance, Sort::Downloads, Sort::Updated, Sort::Newest];
    pub fn label(self) -> &'static str { match self { Sort::Relevance => "Best match", Sort::Downloads => "Most downloaded", Sort::Updated => "Recently updated", Sort::Newest => "Newest" } }
    fn key(self) -> &'static str { match self { Sort::Relevance => "relevance", Sort::Downloads => "downloads", Sort::Updated => "updated", Sort::Newest => "newest" } }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Env { #[default] Any, Client, Server, Both }
impl Env {
    pub const ALL: [Env; 4] = [Env::Any, Env::Client, Env::Server, Env::Both];
    pub fn label(self) -> &'static str { match self { Env::Any => "Any environment", Env::Client => "Client", Env::Server => "Server", Env::Both => "Client and server" } }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query { pub from: Provider, pub env: Env, pub text: String, pub target: Target, pub category: Option<String>, pub sort: Sort, pub only_compatible: bool, pub offset: u32 }
pub const PAGE: u32 = 20;

fn valid_id(s: &str) -> Result<&str> { if !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_!@$()`.+,\"'".contains(&b)) && !s.contains("..") { Ok(s) } else { Err(Error::Blocked("the catalogue returned a malformed project ID".into())) } }

pub fn search_url(q: &Query) -> String {
    let mut facets = vec![vec![format!("project_type:{}", q.target.kind.modrinth())]];
    if q.only_compatible {
        facets.push(vec![format!("versions:{}", q.target.game)]);
        if !q.target.tags().is_empty() && q.target.kind != ContentKind::ResourcePack { facets.push(q.target.tags().iter().map(|t| format!("categories:{t}")).collect()); }
    }
    if let Some(c) = &q.category { facets.push(vec![format!("categories:{c}")]); }
    let side = |s: &str, v: &[&str]| v.iter().map(|x| format!("{s}_side:{x}")).collect::<Vec<_>>();
    match q.env {
        Env::Any => {}
        Env::Client => facets.extend([side("client", &["required", "optional"]), side("server", &["optional", "unsupported"])]),
        Env::Server => facets.extend([side("server", &["required", "optional"]), side("client", &["optional", "unsupported"])]),
        Env::Both => facets.extend([side("client", &["required"]), side("server", &["required"])]),
    }
    let mut u = url::Url::parse(&format!("{API}/search")).unwrap();
    u.query_pairs_mut().append_pair("query", q.text.trim()).append_pair("facets", &serde_json::to_string(&facets).unwrap()).append_pair("index", q.sort.key()).append_pair("offset", &q.offset.to_string()).append_pair("limit", &PAGE.to_string());
    u.into()
}

/// What the resolver needs from a catalogue; tests provide a fake one.
pub trait Catalogue {
    fn provider(&self) -> Provider { Provider::Modrinth }
    fn project(&self, id: &str) -> Result<Project>;
    /// All versions matching the target.
    fn versions(&self, id: &str, t: &Target) -> Result<Vec<Version>>;
    fn version(&self, id: &str) -> Result<Version>;
}

pub struct Modrinth<'a> { pub http: &'a Http, pub cancel: &'a Cancel }
impl Modrinth<'_> {
    pub fn search(&self, q: &Query) -> Result<SearchPage> { self.http.get_json(Service::Modrinth, &search_url(q), self.cancel) }
    pub fn projects(&self, ids: &[String]) -> Result<Vec<Project>> {
        if ids.is_empty() { return Ok(vec![]); }
        for i in ids { valid_id(i)?; }
        let mut u = url::Url::parse(&format!("{API}/projects")).unwrap();
        u.query_pairs_mut().append_pair("ids", &serde_json::to_string(ids).unwrap());
        self.http.get_json(Service::Modrinth, u.as_str(), self.cancel)
    }
    /// Many versions at once, without their change notes.
    pub fn releases(&self, ids: &[String]) -> Result<Vec<Version>> {
        if ids.is_empty() { return Ok(vec![]); }
        for i in ids { valid_id(i)?; }
        let mut u = url::Url::parse(&format!("{API}/versions")).unwrap();
        u.query_pairs_mut().append_pair("ids", &serde_json::to_string(ids).unwrap()).append_pair("include_changelog", "false");
        self.http.get_json(Service::Modrinth, u.as_str(), self.cancel)
    }
    /// Owners of many projects at once, by team ID.
    pub fn owners(&self, teams: &[String]) -> Result<HashMap<String, String>> {
        #[derive(Deserialize)]
        struct User { username: String }
        #[derive(Deserialize)]
        struct Member { team_id: String, user: User, #[serde(default)] is_owner: bool, #[serde(default)] role: String }
        if teams.is_empty() { return Ok(HashMap::new()); }
        for i in teams { valid_id(i)?; }
        let mut u = url::Url::parse(&format!("{API}/teams")).unwrap();
        u.query_pairs_mut().append_pair("ids", &serde_json::to_string(teams).unwrap());
        let all: Vec<Vec<Member>> = self.http.get_json(Service::Modrinth, u.as_str(), self.cancel)?;
        Ok(all.into_iter().filter_map(|t| { let i = t.iter().position(|m| m.is_owner || m.role == "Owner").unwrap_or(0); t.into_iter().nth(i) }).map(|m| (m.team_id, m.user.username)).collect())
    }
    /// The published version behind each file, by SHA-512. Files that Modrinth does not know are missing from the answer.
    pub fn known(&self, hashes: &[String]) -> Result<HashMap<String, Version>> {
        let mut all = HashMap::new();
        for part in hashes.chunks(400) {
            self.cancel.check()?;
            let r = self.http.post(Service::Modrinth, &format!("{API}/version_files"), "application/json", serde_json::json!({ "hashes": part, "algorithm": "sha512" }).to_string().as_bytes())?;
            if r.status != 200 { return Err(Error::Http { status: r.status, host: "api.modrinth.com".into() }); }
            all.extend(serde_json::from_slice::<HashMap<String, Version>>(&r.body)?);
        }
        Ok(all)
    }
    /// Newest compatible versions for files identified by SHA-512. Only checksums leave the computer.
    pub fn updates(&self, hashes: &[String], t: &Target) -> Result<Updates> {
        if hashes.is_empty() { return Ok(Updates::default()); }
        let ask = |path: &str, types: Option<&str>| -> Result<HashMap<String, Version>> {
            let mut body = serde_json::json!({ "hashes": hashes, "algorithm": "sha512" });
            if path.ends_with("update") { body["loaders"] = serde_json::json!(t.tags()); body["game_versions"] = serde_json::json!([t.game]); }
            if let Some(x) = types { body["version_types"] = serde_json::json!([x]); }
            let r = self.http.post(Service::Modrinth, &format!("{API}/{path}"), "application/json", body.to_string().as_bytes())?;
            if r.status != 200 { return Err(Error::Http { status: r.status, host: "api.modrinth.com".into() }); }
            Ok(serde_json::from_slice(&r.body)?)
        };
        let (have, stable, any) = (ask("version_files", None)?, ask("version_files/update", Some("release"))?, ask("version_files/update", None)?);
        Ok(Updates { new: hashes.iter().filter_map(|h| Some((h.clone(), newer(have.get(h), stable.get(h), any.get(h), t)?.clone()))).collect(), gone: hashes.iter().filter(|h| !have.contains_key(*h)).cloned().collect() })
    }
}
/// `gone`: files that Modrinth no longer knows, because the version or the whole project was removed.
#[derive(Clone, Debug, Default)]
pub struct Updates { pub new: HashMap<String, Version>, pub gone: Vec<String> }
/// A player on a stable version is only offered stable versions, and nobody is offered an older one.
/// Both rules give way when the installed version does not fit the profile at all.
pub fn newer<'a>(have: Option<&Version>, stable: Option<&'a Version>, any: Option<&'a Version>, t: &Target) -> Option<&'a Version> {
    let stable = stable.filter(|v| v.version_type == "release" && t.fits(v));
    let any = any.filter(|v| t.fits(v));
    let Some(h) = have.filter(|h| t.fits(h)) else { return stable.or(any) };
    let v = if h.version_type == "release" { stable } else { any }?;
    (v.id != h.id && v.date_published > h.date_published).then_some(v)
}

impl Catalogue for Modrinth<'_> {
    fn project(&self, id: &str) -> Result<Project> { self.http.get_json(Service::Modrinth, &format!("{API}/project/{}", valid_id(id)?), self.cancel) }
    fn versions(&self, id: &str, t: &Target) -> Result<Vec<Version>> {
        let mut u = url::Url::parse(&format!("{API}/project/{}/version", valid_id(id)?)).unwrap();
        u.query_pairs_mut().append_pair("loaders", &serde_json::to_string(t.tags()).unwrap()).append_pair("game_versions", &serde_json::to_string(&[&t.game]).unwrap());
        self.http.get_json(Service::Modrinth, u.as_str(), self.cancel)
    }
    fn version(&self, id: &str) -> Result<Version> { self.http.get_json(Service::Modrinth, &format!("{API}/version/{}", valid_id(id)?), self.cancel) }
}

/// Prefer releases over betas over alphas, then the loader's own build, then the newest date.
pub fn best<'a>(versions: &'a [Version], t: &Target) -> Option<&'a Version> {
    let channel = |v: &Version| match v.version_type.as_str() { "release" => 2, "beta" => 1, _ => 0 };
    let native = |v: &Version| t.tags().first().is_some_and(|f| v.loaders.iter().any(|l| l == f));
    versions.iter().filter(|v| t.fits(v)).max_by(|a, b| (channel(a), native(a), &a.date_published).cmp(&(channel(b), native(b), &b.date_published)))
}
pub fn main_file(from: Provider, v: &Version, kind: ContentKind) -> Result<&ModFile> {
    let ext = kind.extension();
    let ok = |f: &&ModFile| f.filename.to_ascii_lowercase().ends_with(ext);
    let f = v.files.iter().filter(ok).find(|f| f.primary).or(v.files.iter().find(ok)).ok_or_else(|| Error::Invalid(format!("{} {} has no {ext} file", v.name, v.version_number)))?;
    check_file_name(&f.filename)?;
    check_url(from.service(), &f.url)?;
    if f.hashes.sha512.len() != 128 { return Err(Error::Integrity(format!("no checksum is published for {}", f.filename))); }
    Ok(f)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason { Requested, RequiredBy(String), OptionalFor(String) }
#[derive(Clone, Debug)]
pub struct PlanItem { pub project: Project, pub version: Version, pub file: ModFile, pub reason: Reason, pub replaces: Option<(Uuid, String)> }
#[derive(Clone, Debug)]
pub struct Plan {
    pub from: Provider,
    pub target: Target,
    pub install: Vec<PlanItem>,
    /// Suggestions the player may tick. Never installed on their own.
    pub optional: Vec<(Project, String)>,
    /// Installed but switched off, and needed by something in this plan.
    pub enable: Vec<(Uuid, String)>,
    /// Switched off in the same step, because it can't run next to what is being installed.
    pub disable: Vec<(Uuid, String)>,
    pub satisfied: Vec<String>,
    /// Anything here blocks the installation.
    pub problems: Vec<String>,
    /// Left out of a batch: what it is, and why it needs a look.
    pub attention: Vec<(String, String)>,
}
impl Plan { pub fn download_size(&self) -> u64 { self.install.iter().map(|i| i.file.size).sum() } }

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request { pub project: String, pub version: Option<String> }

pub fn resolve(cat: &dyn Catalogue, target: &Target, installed: &[ContentItem], requests: &[Request], cancel: &Cancel) -> Result<Plan> {
    let from = cat.provider();
    let mut plan = Plan { from, target: target.clone(), install: vec![], optional: vec![], enable: vec![], disable: vec![], satisfied: vec![], problems: vec![], attention: vec![] };
    if target.kind == ContentKind::Mod && target.loader == LoaderKind::Vanilla {
        plan.problems.push("This profile has no mod loader. Edit the profile and choose Fabric or Quilt to use mods.".into());
        return Ok(plan);
    }
    let have: BTreeMap<&str, &ContentItem> = installed.iter().filter(|i| i.source.provider() == Some(from)).filter_map(|i| Some((i.project_id()?, i))).collect();
    let mut queue: VecDeque<(String, Option<String>, Reason)> = requests.iter().map(|r| (r.project.clone(), r.version.clone(), Reason::Requested)).collect();
    let mut seen: Vec<String> = vec![];
    let mut clashes: Vec<(String, String)> = vec![];
    while let Some((pid, pinned, reason)) = queue.pop_front() {
        cancel.check()?;
        if seen.len() > 200 { return Err(Error::invalid("The dependency list is unreasonably long")); }
        let who = match &reason { Reason::RequiredBy(w) => format!("{w} needs"), _ => "You asked for".into() };
        if let (Reason::RequiredBy(_), Some(i)) = (&reason, have.get(pid.as_str())) {
            if seen.contains(&pid) { continue; }
            seen.push(pid);
            if i.enabled { plan.satisfied.push(i.title.clone()) } else { plan.enable.push((i.id, i.title.clone())) }
            continue;
        }
        // The same project may be listed under its slug or its ID.
        if seen.contains(&pid) { continue; }
        let project = match cat.project(&pid) {
            Ok(p) => p,
            Err(Error::Http { status: 404, .. }) => { plan.problems.push(format!("{who} a project that is no longer available on {} ({pid})", from.name())); seen.push(pid); continue; }
            Err(e) => return Err(e),
        };
        if seen.contains(&project.id) { continue; }
        seen.extend([pid.clone(), project.id.clone()]);
        // A library that is already here from another source is not installed a second time.
        if let (Reason::RequiredBy(_), Some(i)) = (&reason, installed.iter().find(|i| i.kind == target.kind && i.source.provider() != Some(from) && i.mod_id.as_deref().is_some_and(|m| same_id(m, &project.slug)))) {
            if i.enabled { plan.satisfied.push(format!("{} ({})", i.title, i.source.label())) } else { plan.enable.push((i.id, i.title.clone())) }
            continue;
        }
        if target.kind == ContentKind::Mod && project.project_type != "mod" && reason != Reason::Requested { plan.problems.push(format!("{who} {}, which is not a mod", project.title)); continue; }
        let pinned_v = match &pinned { Some(v) => match cat.version(v) { Ok(v) => Some(v), Err(Error::Http { status: 404, .. }) => None, Err(e) => return Err(e) }, None => None };
        let version = match pinned_v {
            Some(v) if v.project_id != project.id => return Err(Error::Blocked("the catalogue returned a version of a different project".into())),
            Some(v) if target.fits(&v) => v,
            Some(v) if reason == Reason::Requested => { plan.problems.push(format!("{} {} is not made for {}", project.title, v.version_number, target.label())); continue; }
            _ => match best(&cat.versions(&project.id, target)?, target) { Some(v) => v.clone(), None => { plan.problems.push(format!("{who} {}, which has no version for {}", project.title, target.label())); continue; } },
        };
        let file = match main_file(from, &version, target.kind) { Ok(f) => f.clone(), Err(e) => { plan.problems.push(format!("{}: {e}", project.title)); continue; } };
        for d in &version.dependencies {
            match (d.dependency_type, &d.project_id) {
                (DepKind::Required, Some(p)) => queue.push_back((p.clone(), d.version_id.clone(), Reason::RequiredBy(project.title.clone()))),
                (DepKind::Required, None) => match &d.version_id {
                    Some(v) => { let v = cat.version(v)?; queue.push_back((v.project_id.clone(), Some(v.id), Reason::RequiredBy(project.title.clone()))) }
                    None => plan.problems.push(format!("{} needs “{}”, which is not available on {}. Install it yourself first.", project.title, d.file_name.as_deref().unwrap_or("an unnamed file"), from.name())),
                },
                (DepKind::Optional, Some(p)) if !have.contains_key(p.as_str()) => if let Ok(o) = cat.project(p) { if !plan.optional.iter().any(|(x, _)| x.id == o.id) { plan.optional.push((o, project.title.clone())) } },
                (DepKind::Incompatible, Some(p)) => clashes.push((p.clone(), project.title.clone())),
                _ => {}
            }
        }
        if let Some(i) = have.get(project.id.as_str()) {
            if i.sha512 == file.hashes.sha512 || i.version_id() == Some(&version.id) { plan.satisfied.push(project.title.clone()); continue; }
        }
        let replaces = have.get(project.id.as_str()).map(|i| (i.id, i.version.clone()));
        plan.install.push(PlanItem { project, version, file, reason, replaces });
    }
    for (pid, by) in &clashes {
        let other = have.get(pid.as_str()).filter(|i| i.enabled).map(|i| i.title.clone()).or(plan.install.iter().find(|i| &i.project.id == pid).map(|i| i.project.title.clone()));
        if let Some(o) = other { plan.problems.push(format!("{by} does not work together with {o}")); }
    }
    for i in installed.iter().filter(|i| i.enabled) {
        for p in plan.install.iter().filter(|p| i.incompatible.contains(&p.project.id)) { plan.problems.push(format!("{} (already installed) does not work together with {}", i.title, p.project.title)); }
    }
    let mut names = std::collections::HashSet::new();
    for i in &plan.install {
        if !names.insert(i.file.filename.to_lowercase()) { plan.problems.push(format!("Two items use the file name {}", i.file.filename)); }
        let clash = installed.iter().find(|x| x.file_name.eq_ignore_ascii_case(&i.file.filename) && Some(x.id) != i.replaces.as_ref().map(|r| r.0));
        if let Some(c) = clash { plan.problems.push(format!("{} is already used by {}", i.file.filename, c.title)); }
    }
    plan.optional.retain(|(p, _)| !plan.install.iter().any(|i| i.project.id == p.id));
    plan.problems.dedup();
    Ok(plan)
}

/// One ticked search result. `project` is empty for list entries that Modrinth does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice { pub title: String, pub project: Option<String> }

/// Plan several projects at once. Whatever can't be installed as it is goes to `attention` with the reason,
/// and the rest forms one plan without problems. `extra` are optional mods the player ticked.
pub fn resolve_many(cat: &(dyn Catalogue + Sync), target: &Target, installed: &[ContentItem], choices: &[Choice], extra: &[Request], cancel: &Cancel) -> Result<Plan> {
    let ask = |c: &Choice| -> std::result::Result<Request, String> {
        let Some(id) = &c.project else { return Err("It is not on Modrinth, so NorthstarClient can't check or download it. Get it from its official source.".into()) };
        if let Some(i) = installed.iter().find(|i| i.is_from(cat.provider(), id)) { return Err(if i.enabled { "Already in this profile.".into() } else { "Already in this profile, but switched off.".into() }); }
        let r = Request { project: id.clone(), version: None };
        match resolve(cat, target, installed, std::slice::from_ref(&r), cancel) { Ok(p) if p.problems.is_empty() => Ok(r), Ok(p) => Err(format!("{}.", p.problems.join(". ").trim_end_matches('.'))), Err(e) => Err(format!("It could not be checked: {e}.")) }
    };
    // Each one is checked alone first, so that a problem can be told apart from its neighbours.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new(BTreeMap::new());
    std::thread::scope(|s| for _ in 0..choices.len().min(4) { s.spawn(|| loop {
        let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(c) = choices.get(n).filter(|_| !cancel.is_cancelled()) else { break };
        let r = ask(c);
        found.lock().unwrap_or_else(|e| e.into_inner()).insert(n, r);
    }); });
    cancel.check()?;
    let (mut good, mut attention) = (vec![], vec![]);
    for (n, r) in found.into_inner().unwrap_or_else(|e| e.into_inner()) { match r { Ok(r) => good.push((choices[n].title.clone(), r)), Err(w) => attention.push((choices[n].title.clone(), w)) } }
    let all = |g: &[(String, Request)]| -> Result<Plan> { resolve(cat, target, installed, &g.iter().map(|x| x.1.clone()).chain(extra.iter().cloned()).collect::<Vec<_>>(), cancel) };
    let mut plan = all(&good)?;
    if !plan.problems.is_empty() && good.len() > 1 {
        // They clash with each other. Keep the ones ticked first and name the others.
        let mut kept: Vec<(String, Request)> = vec![];
        for g in good {
            kept.push(g);
            let p = all(&kept)?;
            if !p.problems.is_empty() { let (t, _) = kept.pop().unwrap(); attention.push((t, format!("{}.", p.problems.join(". ").trim_end_matches('.')))); }
        }
        plan = all(&kept)?;
    }
    plan.attention = attention;
    Ok(plan)
}

/// `fabric-api` and `fabric_api` name the same mod.
fn same_id(a: &str, b: &str) -> bool { let n = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect::<String>(); !a.is_empty() && n(a) == n(b) }

/// Change notes arrive as HTML or Markdown. Tags are dropped, never interpreted.
pub fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let Some(e) = rest[i..].find('>') else { rest = &rest[i..]; break };
        let tag = rest[i + 1..i + e].trim_start_matches('/').to_ascii_lowercase();
        if ["br", "p", "li", "div", "h1", "h2", "h3", "h4", "ul", "tr"].iter().any(|t| tag == *t || tag.starts_with(&format!("{t} ")) || tag == format!("{t}/")) && !out.ends_with('\n') { out.push('\n'); }
        if tag == "li" && rest.as_bytes().get(i + 1) != Some(&b'/') { out.push_str("• "); }
        rest = &rest[i + e + 1..];
    }
    out.push_str(rest);
    for (a, b) in [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")] { out = out.replace(a, b); }
    let mut lines: Vec<String> = vec![];
    for l in out.lines() {
        let l: String = l.trim_end().trim_start_matches('#').replace("**", "").chars().filter(|c| !c.is_control()).collect();
        let l = l.trim().to_owned();
        if !(l.is_empty() && lines.last().is_none_or(|p| p.is_empty())) { lines.push(match l.strip_prefix("- ").or(l.strip_prefix("* ")) { Some(x) => format!("• {x}"), None => l }); }
    }
    lines.join("\n").trim().chars().take(8000).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn change_notes_become_plain_text() {
        assert_eq!(plain("<p>Hello <b>you</b> &amp; me</p><ul><li>One</li><li>Two</li></ul><script>x</script>"), "Hello you & me\n• One\n• Two\nx");
        assert_eq!(plain("## 1.2\r\n- **Fixed** a thing\n\n\n\n* More"), "1.2\n• Fixed a thing\n\n• More");
    }
    #[test]
    fn updates_keep_the_channel_and_never_go_back() {
        let v = |id: &str, kind: &str, day: u32, game: &str| -> Version { serde_json::from_value(serde_json::json!({"id": id, "project_id": "p", "name": id, "version_number": id, "version_type": kind, "game_versions": [game], "loaders": ["fabric"], "date_published": format!("2026-12-{day:02}T00:00:00Z"), "dependencies": [], "files": []})).unwrap() };
        let t = Target { kind: ContentKind::Mod, game: "26.4".into(), loader: LoaderKind::Fabric };
        let (r1, b2, r3, old) = (v("r1", "release", 1, "26.4"), v("b2", "beta", 2, "26.4"), v("r3", "release", 3, "26.4"), v("old", "release", 9, "1.21"));
        let id = |x: Option<&Version>| x.map(|v| v.id.clone());
        assert_eq!(id(newer(Some(&r1), Some(&r1), Some(&b2), &t)), None, "a stable player is not offered a beta");
        assert_eq!(id(newer(Some(&r1), Some(&r3), Some(&r3), &t)).as_deref(), Some("r3"));
        assert_eq!(id(newer(Some(&b2), Some(&r1), Some(&b2), &t)), None, "a beta player is not sent back");
        assert_eq!(id(newer(Some(&b2), Some(&r3), Some(&r3), &t)).as_deref(), Some("r3"));
        assert_eq!(id(newer(Some(&old), Some(&r1), Some(&b2), &t)).as_deref(), Some("r1"), "after changing the profile's version");
        assert_eq!(id(newer(None, None, Some(&b2), &t)).as_deref(), Some("b2"));
    }
}
